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
    ClientHost, CrosshairTarget, EquipmentSlot, HostBlockStates, SubmitCustomGeometryEvent,
    WorldDepth, WorldLine, WorldQuad,
};
use serde::{Deserialize, Serialize};

use crate::solid::RenderVessel;
use crate::{interact, solid};

mod geometry;
use geometry::Mesh;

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

type Links = HashMap<Anchor, Coil>;

#[derive(Default)]
struct Client {
    links: HashMap<String, Arc<Links>>,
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
                let links = Arc::make_mut(self.links.entry(dimension).or_default());
                if previous != coil.ends[0] {
                    links.remove(&previous);
                }
                links.insert(coil.ends[0], coil);
            }
            Update::Remove { dimension, first } => {
                if let Some(links) = self.links.get_mut(&dimension) {
                    Arc::make_mut(links).remove(&first);
                    if links.is_empty() {
                        self.links.remove(&dimension);
                    }
                }
            }
        }
    }

    fn view(&self, dimension: &str) -> (Option<Arc<Links>>, Option<Anchor>) {
        let start = self.selection.as_ref().filter(|s| s.dimension == dimension);
        (self.links.get(dimension).cloned(), start.map(|s| s.anchor))
    }
}

static CLIENT: LazyLock<Mutex<Client>> = LazyLock::new(Mutex::default);

pub(crate) fn apply(update: Update) {
    CLIENT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .apply(update);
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

fn aboard(
    vessels: &[RenderVessel],
    eye: Vec3,
    look: Vec3,
    reach: f64,
) -> Option<interact::VesselHit> {
    if !reach.is_finite() || reach <= 0.0 {
        return None;
    }
    let far = v_add(eye, v_scale(look, reach));
    let mut best = None;
    for v in vessels {
        let local = |p| solid::to_local(v.position, v.orientation, v.center_of_mass, p);
        let blocks = v
            .blocks
            .iter()
            .map(|b| (b.local, b.block_id.as_str(), b.shape.as_deref()));
        interact::raycast_grid(&mut best, v.id, local(eye), local(far), reach, blocks);
    }
    best
}

fn candidate(
    host: &dyn ClientHost,
    vessels: &[RenderVessel],
    player: mod_api::PlayerRef,
) -> Option<Anchor> {
    let (eye, look) = interact::player_eye_and_look(host, player)?;
    let mut reach: f64 = if player.is_creative(host) == Some(true) {
        5.0
    } else {
        4.5
    };
    let mut world = None;
    let target = host.crosshair_target();
    if let Some(CrosshairTarget::Entity { point, .. }) = target {
        reach = reach.min(v_len(v_sub(point, eye)));
    }
    if let Some(CrosshairTarget::Block { pos, state, hit }) = target {
        let distance = v_len(v_sub(hit.point, eye));
        if distance <= reach {
            reach = distance;
            if host.block_state_string(state)?.split('[').next() != Some(BLOCK) {
                world = Anchor::on_face(None, [pos.x, pos.y, pos.z], Dir::from_normal(hit.face)?);
            }
        }
    }
    if let Some(hit) = aboard(vessels, eye, look, reach) {
        if hit.block_id == BLOCK {
            return None;
        }
        return Anchor::on_face(Some(hit.vessel_id), hit.local, hit.cube_face()?);
    }
    world
}

const GOOD: u32 = 0xdc55ffb2;
const BAD: u32 = 0xeaff604e;
const PIN: u32 = 0xf0ffcf55;

fn preview(
    host: &dyn ClientHost,
    vessels: &[RenderVessel],
    start: Option<Anchor>,
    mesh: &mut Mesh,
) {
    let Some(player) = host.local_player() else {
        return;
    };
    let stack = host
        .living(player.entity())
        .and_then(|p| p.equipment(host, EquipmentSlot::MainHand));
    if !stack.is_some_and(|s| s.item().id(host) == BLOCK) {
        return;
    }
    let first = start.and_then(|a| a.mount(vessels));
    if let Some(a) = first {
        mesh.marker(a, PIN);
    }
    let Some(target) = candidate(host, vessels, player) else {
        return;
    };
    let Some(end) = target.mount(vessels) else {
        return;
    };
    let slots = if start.is_some_and(|a| a.vessel == target.vessel) {
        2
    } else {
        1
    };
    let free =
        target.open(host, vessels, slots) && start.is_none_or(|a| a.open(host, vessels, slots));
    let length = first.and_then(|a| placement_length(v_len(v_sub(a.center, end.center))));
    let valid = free && (start.is_none() || length.is_some());
    let color = if valid { GOOD } else { BAD };
    mesh.marker(end, color);
    if let Some(a) = first {
        if let Some(length) = length {
            mesh.coil([a, end], Size::Medium, length, Some(color));
        } else if v_len_sq(v_sub(a.eye(), end.eye())) <= 64.0 * 64.0 {
            mesh.line(a.eye(), end.eye(), BAD, 2.0);
        }
    }
}

pub(crate) fn placement_length(d: f64) -> Option<f64> {
    (d > 0. && d <= 9.).then_some((d + 1.).min(9.))
}

pub(crate) fn draw(
    host: &dyn ClientHost,
    event: &mut SubmitCustomGeometryEvent<'_>,
    vessels: &[RenderVessel],
) {
    let dim = host.dimension();
    let (links, start) = CLIENT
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
    preview(host, vessels, start, &mut mesh);
    if let Some(links) = links {
        let mut visible = Vec::new();
        for coil in links.values() {
            let [Some(a), Some(b)] = coil.ends.map(|e| e.mount(vessels)) else {
                continue;
            };
            let distance = v_len_sq(v_sub(camera, a.center)).min(v_len_sq(v_sub(camera, b.center)));
            if distance <= 96. * 96. {
                visible.push((distance, [a, b], coil));
            }
        }
        visible.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        for (_, ends, coil) in visible {
            mesh.coil(ends, coil.size, coil.length, None);
        }
    }
    if !mesh.quads.is_empty() {
        let _ = event.draw.quads(&mesh.quads);
    }
    if !mesh.lines.is_empty() {
        let _ = event.draw.lines(&mesh.lines);
    }
}

#[cfg(test)]
mod tests;
