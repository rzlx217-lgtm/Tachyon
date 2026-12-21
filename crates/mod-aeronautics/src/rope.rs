//! Replicate endpoints and paid-out length. Vessel poses already arrive separately.
use crate::{
    solid::{self, RenderVessel},
    spring::Anchor,
};
use aeronautics_physics::math::{Vec3, v_add, v_cross, v_len, v_len_sq, v_norm, v_scale, v_sub};
use aeronautics_physics::rope::{RANGE, rope_points};
use mod_api::{
    ClientHost, EquipmentSlot, ModelInstance, ModelRef, SubmitCustomGeometryEvent, WorldDepth,
    WorldLine,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

pub(crate) const MODEL: &str = "simulated:block/rope/rope";
pub(crate) const WINCH: &str = "simulated:rope_winch";
pub(crate) const CONNECTOR: &str = "simulated:rope_connector";
pub(crate) const COUPLING: &str = "simulated:rope_coupling";

pub(crate) fn holder(id: &str) -> bool {
    matches!(id, WINCH | CONNECTOR)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Holder {
    pub(crate) anchor: Anchor,
    pub(crate) winch: bool,
}

impl Holder {
    pub(crate) fn point(self, visual: bool) -> Vec3 {
        let center = self.anchor.pos.map(|n| f64::from(n) + 0.5);
        let inset = if self.winch {
            0.
        } else if visual {
            0.25
        } else {
            0.1875
        };
        v_sub(center, v_scale(self.anchor.facing.unit(), inset))
    }

    fn world(self, vessels: &[RenderVessel]) -> Option<Vec3> {
        let local = self.point(true);
        let Some(id) = self.anchor.vessel else {
            return Some(local);
        };
        let v = vessels.iter().find(|v| v.id == id)?;
        let p = solid::to_world(v.position, v.orientation, v.center_of_mass, local);
        p.iter().all(|n| n.is_finite()).then_some(p)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Start {
    pub(crate) dimension: String,
    pub(crate) holder: Holder,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub(crate) dimension: String,
    // A winch always owns the first end. Two plain connectors make a fixed-length rope.
    pub(crate) ends: [Holder; 2],
    pub(crate) length: f64,
}

fn dimension_ok(dim: &str) -> bool {
    (1..=255).contains(&dim.len()) && !dim.contains(char::is_control)
}

impl Link {
    pub(crate) fn valid(&self) -> bool {
        let [a, b] = self.ends.map(|h| h.anchor);
        dimension_ok(&self.dimension)
            && a.valid()
            && b.valid()
            && (a.vessel, a.pos) != (b.vessel, b.pos)
            && !self.ends[1].winch
            && (1.0..=RANGE).contains(&self.length)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Update {
    Reset,
    Select(Option<Start>),
    Put { previous: Anchor, link: Link },
    Remove { dimension: String, first: Anchor },
}

impl Update {
    pub(crate) fn valid(&self) -> bool {
        match self {
            Self::Reset | Self::Select(None) => true,
            Self::Select(Some(s)) => dimension_ok(&s.dimension) && s.holder.anchor.valid(),
            Self::Put { previous, link } => previous.valid() && link.valid(),
            Self::Remove { dimension, first } => dimension_ok(dimension) && first.valid(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct VisualLink {
    ends: [Holder; 2],
    previous_length: f64,
    render_length: f64,
    target_length: f64,
}

impl VisualLink {
    fn new(ends: [Holder; 2], length: f64) -> Self {
        Self {
            ends,
            previous_length: length,
            render_length: length,
            target_length: length,
        }
    }

    fn length_at(self, partial: f64) -> f64 {
        let t = partial.clamp(0.0, 1.0);
        self.previous_length + (self.render_length - self.previous_length) * t
    }
}

#[derive(Default)]
struct Client {
    links: HashMap<String, HashMap<Anchor, VisualLink>>,
    start: Option<Start>,
}

impl Client {
    #[cfg(test)]
    fn view(&self, dim: &str) -> (Option<Holder>, Vec<([Holder; 2], f64)>) {
        self.view_at(dim, 1.0)
    }

    fn view_at(&self, dim: &str, partial: f64) -> (Option<Holder>, Vec<([Holder; 2], f64)>) {
        let start = self
            .start
            .as_ref()
            .filter(|s| s.dimension == dim)
            .map(|s| s.holder);
        let links = self
            .links
            .get(dim)
            .into_iter()
            .flat_map(|m| m.values().copied())
            .map(|link| (link.ends, link.length_at(partial)))
            .collect();
        (start, links)
    }

    fn client_tick(&mut self) {
        for links in self.links.values_mut() {
            for link in links.values_mut() {
                link.previous_length = link.render_length;
                link.render_length = link.target_length;
            }
        }
    }

    fn apply(&mut self, update: Update) {
        match update {
            Update::Reset => *self = Self::default(),
            Update::Select(start) => self.start = start,
            Update::Put { previous, link } => {
                let links = self.links.entry(link.dimension).or_default();
                let first = link.ends[0].anchor;
                if first != previous {
                    links.remove(&previous);
                }
                match links.get_mut(&first) {
                    Some(old) if old.ends == link.ends => {
                        old.target_length = link.length;
                    }
                    _ => {
                        links.insert(first, VisualLink::new(link.ends, link.length));
                    }
                }
            }
            Update::Remove { dimension, first } => {
                if let Some(links) = self.links.get_mut(&dimension) {
                    links.remove(&first);
                    if links.is_empty() {
                        self.links.remove(&dimension);
                    }
                }
            }
        }
    }
}

static CLIENT: LazyLock<Mutex<Client>> = LazyLock::new(Mutex::default);
pub(crate) fn apply(update: Update) {
    CLIENT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .apply(update);
}

pub(crate) fn client_tick() {
    CLIENT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .client_tick();
}

// Slack rope geometry follows the same catenary used by the physics helper.
// It keeps both eyes fixed and becomes straight for a vertical span.
fn cable(lines: &mut Vec<WorldLine>, limit: usize, a: Vec3, b: Vec3, length: f64, color: u32) {
    let available = limit.saturating_sub(lines.len());
    if available == 0 {
        return;
    }
    let points = rope_points(a, b, length, available);
    for pair in points.windows(2).take(available) {
        let [from, to] = pair else {
            continue;
        };
        lines.push(WorldLine::new(*from, *to, color, 3., WorldDepth::Tested));
    }
}

// The pack's strand runs along +Y between the centers of its bottom and
// top faces. Stretch just that axis so the model defines the thickness.
fn strand(a: Vec3, b: Vec3, tint: u32) -> Option<ModelInstance> {
    let delta = v_sub(b, a);
    if v_len_sq(delta) < 1e-14 {
        return None;
    }
    let mut right = v_norm(v_cross([0., 1., 0.], delta));
    if v_len_sq(right) < 0.5 {
        right = [1., 0., 0.];
    }
    let front = v_norm(v_cross(right, delta));
    let mut copy = ModelInstance::at(a, tint);
    for (i, row) in copy.transform.chunks_exact_mut(4).enumerate() {
        row.copy_from_slice(&[
            right[i] as f32,
            delta[i] as f32,
            front[i] as f32,
            (-0.5 * (right[i] + front[i])) as f32,
        ]);
    }
    Some(copy)
}

fn strand_copies(a: Vec3, b: Vec3, length: f64, tint: u32) -> Vec<ModelInstance> {
    let points = rope_points(a, b, length, 320);
    let mut copies = Vec::new();
    for pair in points.windows(2) {
        // A taut cable only has two curve points. Tile its material along
        // the span rather than stretching one texture over the entire rope.
        let span = v_sub(pair[1], pair[0]);
        let count = v_len(span).ceil().clamp(1., 40.) as usize;
        let mut from = pair[0];
        for n in 1..=count {
            let to = v_add(pair[0], v_scale(span, n as f64 / count as f64));
            if let Some(copy) = strand(from, to, tint) {
                copies.push(copy);
            }
            from = to;
        }
    }
    copies
}

pub(crate) fn draw(
    host: &dyn ClientHost,
    event: &mut SubmitCustomGeometryEvent<'_>,
    vessels: &[RenderVessel],
    model: Option<ModelRef>,
) {
    let usage = event.draw.usage();
    let limit = usage.line_capacity.saturating_sub(usage.lines) as usize;
    if limit == 0 && model.is_none() {
        return;
    }
    let dim = host.dimension();
    let partial = f64::from(event.view.partial_tick).clamp(0.0, 1.0);
    let (start, links) = CLIENT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .view_at(dim, partial);
    let mut lines = Vec::new();
    if let Some(a) = start.and_then(|h| h.world(vessels))
        && let Some(player) = host.local_player()
        && host
            .living(player.entity())
            .and_then(|p| p.equipment(host, EquipmentSlot::MainHand))
            .is_some_and(|s| s.item().id(host) == COUPLING)
        && let Some((eye, look)) = crate::interact::player_eye_and_look(host, player)
    {
        let mut hand = v_add(eye, v_scale(look, 0.65));
        hand[1] -= 0.25;
        let color = if v_len(v_sub(a, hand)) < RANGE {
            0xffefbd63
        } else {
            0xffec6144
        };
        cable(&mut lines, limit, a, hand, 0., color);
    }
    let camera = event.view.camera;
    for (ends, length) in links {
        if lines.len() >= limit && model.is_none() {
            break;
        }
        let [Some(a), Some(b)] = ends.map(|h| h.world(vessels)) else {
            continue;
        };
        if v_len_sq(v_sub(a, camera)).min(v_len_sq(v_sub(b, camera))) > 96. * 96. {
            continue;
        }
        let stretched = v_len(v_sub(b, a)) > 1.25 * length;
        if let Some(model) = model {
            let tint = if stretched { 0xffff9c74 } else { 0xffffffff };
            let copies = strand_copies(a, b, length, tint);
            if !copies.is_empty() && event.draw.draw_model_instances(model, &copies).is_ok() {
                continue;
            }
        }
        let ink = if stretched { 0xffef7547 } else { 0xffbe9558 };
        cable(&mut lines, limit, a, b, length, ink);
    }
    if !lines.is_empty() {
        let _ = event.draw.lines(&lines);
    }
}

#[cfg(test)]
mod tests;
