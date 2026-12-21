//! Replicate endpoints and paid-out length. Vessel poses already arrive separately.
use crate::{
    solid::{self, RenderVessel},
    spring::Anchor,
};
use aeronautics_physics::math::{Vec3, v_add, v_len, v_len_sq, v_scale, v_sub};
use aeronautics_physics::rope::RANGE;
use mod_api::{ClientHost, EquipmentSlot, SubmitCustomGeometryEvent, WorldDepth, WorldLine};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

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

#[derive(Default)]
struct Client {
    links: HashMap<String, HashMap<Anchor, ([Holder; 2], f64)>>,
    start: Option<Start>,
}

impl Client {
    fn view(&self, dim: &str) -> (Option<Holder>, Vec<([Holder; 2], f64)>) {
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
            .collect();
        (start, links)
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
                links.insert(first, (link.ends, link.length));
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

// Parabolic slack, with the ends fixed even for near-vertical spans.
fn cable(lines: &mut Vec<WorldLine>, limit: usize, a: Vec3, b: Vec3, length: f64, color: u32) {
    let delta = v_sub(b, a);
    let distance = v_len(delta);
    if !(0.0001..=128.).contains(&distance) || lines.len() >= limit {
        return;
    }
    let sag = 0.5 * (length * length - distance * distance).max(0.).sqrt();
    let segments = if sag > 0.01 && limit - lines.len() >= 16 {
        16
    } else {
        1
    };
    let mut prev = a;
    for i in 1..=segments {
        let t = f64::from(i) / f64::from(segments);
        let mut point = v_add(a, v_scale(delta, t));
        point[1] -= 4. * sag * t * (1. - t);
        lines.push(WorldLine::new(prev, point, color, 3., WorldDepth::Tested));
        prev = point;
    }
}

pub(crate) fn draw(
    host: &dyn ClientHost,
    event: &mut SubmitCustomGeometryEvent<'_>,
    vessels: &[RenderVessel],
) {
    let usage = event.draw.usage();
    let limit = usage.line_capacity.saturating_sub(usage.lines) as usize;
    if limit == 0 {
        return;
    }
    let dim = host.dimension();
    let (start, links) = CLIENT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .view(dim);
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
        if lines.len() >= limit {
            break;
        }
        let [Some(a), Some(b)] = ends.map(|h| h.world(vessels)) else {
            continue;
        };
        if v_len_sq(v_sub(a, camera)).min(v_len_sq(v_sub(b, camera))) > 96. * 96. {
            continue;
        }
        let ink = if v_len(v_sub(b, a)) > 1.25 * length {
            0xffef7547
        } else {
            0xffbe9558
        };
        cable(&mut lines, limit, a, b, length, ink);
    }
    if !lines.is_empty() {
        let _ = event.draw.lines(&lines);
    }
}

#[cfg(test)]
mod tests;
