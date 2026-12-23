//! Spring replication and client geometry. Each committed edit replaces one pair.
//! Vessel poses already travel independently, including for two moving endpoints.
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use aeronautics_physics::math::{
    Vec3, quat_rotate, v_add, v_cross, v_dot, v_len, v_len_sq, v_norm, v_scale, v_sub,
};
use aeronautics_physics::{Facing, Pos, spring::Size};
use create_kinetics::Dir;
use mod_api::{
    ClientHost, HostBlockStates, Identifier, PipelineBlend, PipelineQuad, PipelineTexture,
    RenderPipeline, SubmitCustomGeometryEvent, WorldDepth, WorldLine, WorldQuad,
};
use serde::{Deserialize, Serialize};

use crate::solid::RenderVessel;
use crate::{
    guide::{Aim, Tip},
    solid,
};

mod geometry;
mod sleeve;
use geometry::Mesh;
use sleeve::Material;

pub(crate) const BLOCK: &str = "simulated:spring";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Anchor {
    pub(crate) vessel: Option<u64>,
    pub(crate) pos: Pos,
    pub(crate) facing: Facing,
}

impl Anchor {
    pub(crate) fn on_face(vessel: Option<u64>, base: Pos, dir: Dir) -> Option<Self> {
        let [x, y, z] = dir.normal();
        Some(Self {
            vessel,
            pos: [
                base[0].checked_add(x)?,
                base[1].checked_add(y)?,
                base[2].checked_add(z)?,
            ],
            facing: Facing::from_name(dir.name())?,
        })
    }

    pub(crate) fn dir(self) -> Dir {
        Dir::from_name(self.facing.as_str()).unwrap()
    }

    pub(crate) fn support(self) -> Option<Pos> {
        Some(Self::on_face(self.vessel, self.pos, self.dir().opposite())?.pos)
    }

    pub(crate) fn valid(self) -> bool {
        self.vessel != Some(0) && self.pos.iter().all(|n| n.unsigned_abs() <= 30_000_000)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Start {
    pub(crate) dimension: String,
    pub(crate) anchor: Anchor,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Coil {
    pub(crate) ends: [Anchor; 2],
    pub(crate) length: f64,
    pub(crate) size: Size,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Update {
    Reset,
    Select(Option<Start>),
    // The first anchor uniquely identifies a pair. It can change on lift or landing.
    Put {
        dimension: String,
        previous: Anchor,
        coil: Coil,
    },
    Remove {
        dimension: String,
        first: Anchor,
    },
}

impl Update {
    pub(crate) fn valid(&self) -> bool {
        let dimension_ok = |s: &str| (1..=255).contains(&s.len()) && !s.contains(char::is_control);
        match self {
            Self::Reset | Self::Select(None) => true,
            Self::Select(Some(s)) => dimension_ok(&s.dimension) && s.anchor.valid(),
            Self::Remove { dimension, first } => dimension_ok(dimension) && first.valid(),
            Self::Put {
                dimension,
                previous,
                coil,
            } => {
                let [a, b] = coil.ends;
                dimension_ok(dimension)
                    && previous.valid()
                    && a.valid()
                    && b.valid()
                    && (a.vessel, a.pos) != (b.vessel, b.pos)
                    && (1.0..=9.0).contains(&coil.length)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct VisualCoil {
    coil: Coil,
    previous_length: f64,
    render_length: f64,
}

impl VisualCoil {
    fn new(coil: Coil) -> Self {
        Self {
            previous_length: coil.length,
            render_length: coil.length,
            coil,
        }
    }

    fn controller_span(self, [a, b]: [Mount; 2]) -> f64 {
        // Follow the physics controller even if the world anchor was placed
        // first. The far eye is recessed, but the solver uses its block centre.
        let [first, second] = self.coil.ends;
        if first.vessel == second.vessel {
            0.
        } else if first.vessel.is_some() {
            v_len(v_sub(b.center, a.eye()))
        } else {
            v_len(v_sub(a.center, b.eye()))
        }
    }

    fn stress(self, ends: [Mount; 2], shown: f64, time: f64) -> u32 {
        sleeve::stress(self.controller_span(ends), shown, self.coil.length, time)
    }

    fn length_at(self, partial: f64) -> f64 {
        let partial = partial.clamp(0.0, 1.0);
        self.previous_length + (self.render_length - self.previous_length) * partial
    }
}

type VisualLinks = HashMap<Anchor, VisualCoil>;

#[derive(Default)]
struct Client {
    visual_links: HashMap<String, Arc<VisualLinks>>,
    selection: Option<Start>,
}

impl Client {
    fn apply(&mut self, update: Update) {
        match update {
            Update::Reset => *self = Self::default(),
            Update::Select(start) => self.selection = start,
            Update::Put {
                dimension,
                previous,
                coil,
            } => {
                let visuals = Arc::make_mut(self.visual_links.entry(dimension).or_default());
                if previous != coil.ends[0] {
                    visuals.remove(&previous);
                }
                match visuals.get_mut(&coil.ends[0]) {
                    Some(old) if old.coil.ends == coil.ends => {
                        old.coil = coil;
                    }
                    _ => {
                        visuals.insert(coil.ends[0], VisualCoil::new(coil));
                    }
                }
            }
            Update::Remove { dimension, first } => {
                if let Some(visuals) = self.visual_links.get_mut(&dimension) {
                    Arc::make_mut(visuals).remove(&first);
                    if visuals.is_empty() {
                        self.visual_links.remove(&dimension);
                    }
                }
            }
        }
    }

    fn view(&self, dimension: &str) -> (Option<Arc<VisualLinks>>, Option<Anchor>) {
        let start = self.selection.as_ref().filter(|s| s.dimension == dimension);
        (
            self.visual_links.get(dimension).cloned(),
            start.map(|s| s.anchor),
        )
    }

    fn client_tick(&mut self) {
        for visuals in self.visual_links.values_mut() {
            let visuals = Arc::make_mut(visuals);
            for visual in visuals.values_mut() {
                visual.previous_length = visual.render_length;
                // Create's LerpedFloat uses an exponential chaser with a 0.2
                // rate. This keeps quarter-block edits smooth without lagging
                // behind a sequence of fast server updates.
                visual.render_length += (visual.coil.length - visual.render_length) * 0.2;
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

#[derive(Clone, Copy)]
struct Mount {
    center: Vec3,
    normal: Vec3,
    right: Vec3,
}

impl Mount {
    fn eye(self) -> Vec3 {
        v_sub(self.center, v_scale(self.normal, 0.25))
    }
}

impl Anchor {
    fn mount(self, vessels: &[RenderVessel]) -> Option<Mount> {
        let mut center = self.pos.map(|n| f64::from(n) + 0.5);
        let mut normal = self.facing.unit();
        // Pick a radial direction in the support grid so the winding follows roll.
        let mut right = geometry::perpendicular(normal);
        if let Some(id) = self.vessel {
            let v = vessels.iter().find(|v| v.id == id)?;
            center = solid::to_world(v.position, v.orientation, v.center_of_mass, center);
            normal = quat_rotate(v.orientation, normal);
            right = quat_rotate(v.orientation, right);
        }
        center
            .into_iter()
            .chain(normal)
            .chain(right)
            .all(f64::is_finite)
            .then_some(Mount {
                center,
                normal,
                right,
            })
    }

    fn open(self, host: &dyn ClientHost, vessels: &[RenderVessel], slots: usize) -> bool {
        let Some(base) = self.support() else {
            return false;
        };
        if let Some(id) = self.vessel {
            return vessels.iter().find(|v| v.id == id).is_some_and(|v| {
                v.blocks.len() + slots <= crate::server::MAX_BLOCKS
                    && !v.blocks.iter().any(|b| b.local == self.pos)
                    && v.blocks
                        .iter()
                        .any(|b| b.local == base && b.block_id != BLOCK && b.shape.is_none())
            });
        }
        let Some(level) = host.level(host.dimension()) else {
            return false;
        };
        // Face sturdiness is a server-only query. Recheck both supports on commit.
        let replaceable = |p| host.block_states().replaceable(level.block_state(host, p)?);
        replaceable(self.pos) == Some(true) && replaceable(base) == Some(false)
    }
}

const GOOD: u32 = 0xdc55ffb2;
const BAD: u32 = 0xeaff604e;
const PIN: u32 = 0xf0ffcf55;

fn inspect(
    visual: VisualCoil,
    vessels: &[RenderVessel],
    wrench: bool,
    selected: bool,
) -> Option<Tip> {
    let [a, b] = visual.coil.ends.map(|a| a.mount(vessels));
    let ends = [a?, b?];
    let coil = visual.coil;
    let span_sq = v_len_sq(v_sub(ends[0].center, ends[1].center));
    let risk = visual.controller_span(ends) > aeronautics_physics::spring::snap_limit(coil.length);
    let title = match coil.size {
        Size::Small => "small",
        Size::Medium => "medium",
        Size::Large => "large",
    };
    let detail = if risk {
        "snap"
    } else if wrench {
        "resize"
    } else if selected {
        "cancel"
    } else {
        let allowed =
            |delta| aeronautics_physics::spring::change_length(coil.length, delta, span_sq).is_ok();
        match (allowed(0.25), allowed(-0.25)) {
            (true, true) => "adjust",
            (true, false) => "lengthen",
            (false, true) => "shorten",
            (false, false) => "limit",
        }
    };
    Some(
        Tip::new(title, detail, risk)
            .measure(coil.length)
            .measure(span_sq.sqrt()),
    )
}

fn preview(
    host: &dyn ClientHost,
    vessels: &[RenderVessel],
    start: Option<Anchor>,
    links: Option<&VisualLinks>,
    aim: Option<Aim>,
    mesh: &mut Mesh,
) -> Option<Tip> {
    let Aim::Spring {
        target,
        existing,
        wrench,
    } = aim?
    else {
        return None;
    };
    if let Some((id, pos)) = existing {
        let visual = links?.values().find(|link| {
            link.coil
                .ends
                .iter()
                .any(|e| e.vessel == id && e.pos == pos)
        })?;
        return inspect(*visual, vessels, wrench, start.is_some());
    }
    if wrench {
        return None;
    }
    let first = start.and_then(|a| a.mount(vessels));
    if let Some(a) = first {
        mesh.marker(a, PIN);
    } else if start.is_some() {
        return Some(Tip::new("spring", "lost", true));
    }
    let Some(target) = target else {
        return start.map(|_| Tip::new("spring_second", "cancel", false));
    };
    let end = target.mount(vessels)?;
    let slots = if start.is_some_and(|a| a.vessel == target.vessel) {
        2
    } else {
        1
    };
    let free =
        target.open(host, vessels, slots) && start.is_none_or(|a| a.open(host, vessels, slots));
    let distance = first.map(|a| v_len(v_sub(a.center, end.center)));
    let length = distance.and_then(placement_length);
    let valid = free && (start.is_none() || length.is_some());
    let color = if valid { GOOD } else { BAD };
    mesh.marker(end, color);
    if let Some(a) = first {
        if let Some(length) = length {
            mesh.coil(
                [a, end],
                Size::Medium,
                length,
                geometry::Ink::Preview(color),
            );
        } else if v_len_sq(v_sub(a.eye(), end.eye())) <= 64.0 * 64.0 {
            mesh.line(a.eye(), end.eye(), BAD, 2.0);
        }
    }
    Some(match (distance, length) {
        (Some(d), Some(l)) if free => Tip::new("spring_span", "place", false)
            .measure(d)
            .measure(l),
        (Some(d), None) => Tip::new(
            "spring_range",
            if d == 0. { "same" } else { "closer" },
            true,
        )
        .measure(d),
        _ if !free => Tip::new("spring", "obstructed", true),
        _ => Tip::new("spring", "support", false),
    })
}

pub(crate) fn placement_length(d: f64) -> Option<f64> {
    (d > 0. && d <= 9.).then_some((d + 1.).min(9.))
}

pub(crate) fn register_pipelines(event: &mut mod_api::RegisterRenderPipelinesEvent<'_>) {
    for size in [Size::Small, Size::Medium, Size::Large] {
        let material = Material::for_size(size);
        event.pipelines.push(
            RenderPipeline::new(
                material.id(),
                Identifier::parse("tachyon_aeronautics:spring").expect("spring shader"),
                PipelineBlend::Translucent,
                WorldDepth::Tested,
            )
            .textured(PipelineTexture::Sprite(
                Identifier::parse(material.sprite).expect("spring sprite"),
            ))
            .optional(),
        );
    }
}

pub(crate) fn draw(
    host: &dyn ClientHost,
    event: &mut SubmitCustomGeometryEvent<'_>,
    vessels: &[RenderVessel],
    aim: Option<Aim>,
) -> Option<Tip> {
    let dim = host.dimension();
    let (visual_links, start) = CLIENT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .view(dim);
    let usage = event.draw.usage();
    let camera = event.view.camera;
    let mut mesh = Mesh::new(
        camera,
        usage.line_capacity.saturating_sub(usage.lines) as usize,
        usage.quad_capacity.saturating_sub(usage.quads) as usize,
    );
    let tip = preview(
        host,
        vessels,
        start,
        visual_links.as_deref(),
        aim,
        &mut mesh,
    );
    if let Some(visual_links) = visual_links {
        let partial = f64::from(event.view.partial_tick).clamp(0.0, 1.0);
        let mut visible = Vec::new();
        for visual in visual_links.values() {
            let [Some(a), Some(b)] = visual.coil.ends.map(|e| e.mount(vessels)) else {
                continue;
            };
            let distance = v_len_sq(v_sub(camera, a.center)).min(v_len_sq(v_sub(camera, b.center)));
            if distance <= 96. * 96. {
                visible.push((distance, [a, b], *visual));
            }
        }
        visible.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut quads = Vec::new();
        let time = event.view.game_time as f64 + partial;
        for (_, ends, visual) in visible {
            let size = visual.coil.size;
            let length = visual.length_at(partial);
            let material = Material::for_size(size);
            let stress = visual.stress(ends, length, time);
            if let Ok(pipeline) = host.render_assets().render_pipeline(&material.id()) {
                quads.clear();
                sleeve::build(&mut quads, ends, material, length, camera, stress);
                if !quads.is_empty()
                    && mesh.reserve_textured(quads.len(), || {
                        event.draw.pipeline_quads(pipeline, &quads).is_ok()
                    })
                {
                    continue;
                }
            }
            mesh.coil(ends, size, length, geometry::Ink::Metal(stress));
        }
    }
    if !mesh.quads.is_empty() {
        let _ = event.draw.quads(&mesh.quads);
    }
    if !mesh.lines.is_empty() {
        let _ = event.draw.lines(&mesh.lines);
    }
    tip
}

#[cfg(test)]
mod tests;
