//! Replicate endpoints and paid-out length. Vessel poses already arrive separately.
use crate::{
    guide::{Aim, Tip},
    solid::{self, RenderVessel},
    spring::Anchor,
};
use aeronautics_physics::math::{Vec3, v_add, v_cross, v_len, v_len_sq, v_norm, v_scale, v_sub};
use aeronautics_physics::rope::{RANGE, SEGMENT_LENGTH, overstretched, rope_points, routing};
use mod_api::{
    ClientHost, ModelInstance, ModelRef, SubmitCustomGeometryEvent, WorldDepth, WorldLine,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

mod slack;

pub(crate) const MODEL: &str = "simulated:block/rope/rope";
pub(crate) const KNOT: &str = "simulated:block/rope/knot";
pub(crate) const WINCH: &str = "simulated:rope_winch";
pub(crate) const CONNECTOR: &str = "simulated:rope_connector";
pub(crate) const COUPLING: &str = "simulated:rope_coupling";

pub(crate) fn holder(id: &str) -> bool {
    matches!(id, WINCH | CONNECTOR)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Holder {
    pub(crate) anchor: Anchor,
    pub(crate) winch: bool,
}

pub(crate) fn placement_length(distance: f64) -> Option<f64> {
    (0.0..RANGE).contains(&distance).then_some(distance.max(1.))
}

impl Holder {
    pub(crate) fn from_block(
        vessel: Option<u64>,
        pos: [i32; 3],
        id: &str,
        facing: aeronautics_physics::Facing,
    ) -> Option<Self> {
        holder(id).then_some(Self {
            anchor: Anchor {
                vessel,
                pos,
                facing,
            },
            winch: id == WINCH,
        })
    }

    pub(crate) fn from_state(
        vessel: Option<u64>,
        pos: [i32; 3],
        state: &create_kinetics::rules::contraption::State,
    ) -> Option<Self> {
        Self::from_block(
            vessel,
            pos,
            &state.name,
            aeronautics_physics::Facing::from_name(state.get("facing")?)?,
        )
    }

    fn present(self, host: &dyn ClientHost, vessels: &[RenderVessel]) -> bool {
        let Anchor { vessel, pos, .. } = self.anchor;
        let found = if let Some(id) = vessel {
            vessels
                .iter()
                .find(|v| v.id == id)
                .and_then(|v| v.blocks.iter().find(|b| b.local == pos))
                .and_then(|b| Self::from_block(vessel, pos, &b.block_id, b.facing))
        } else {
            host.level(host.dimension())
                .and_then(|l| l.block_state(host, pos))
                .and_then(|state| host.block_state_string(state))
                .and_then(|text| {
                    Self::from_state(
                        None,
                        pos,
                        &create_kinetics::rules::contraption::State::parse(&text),
                    )
                })
        };
        found == Some(self)
    }

    fn same_pin(self, other: Self) -> bool {
        self.anchor.vessel == other.anchor.vessel && self.anchor.pos == other.anchor.pos
    }

    pub(crate) fn conflict(self, other: Self) -> Option<&'static str> {
        if self.same_pin(other) {
            Some("same")
        } else if self.winch && other.winch {
            Some("two_winches")
        } else {
            None
        }
    }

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

    // Draw to the recessed eye, but measure tension at the physical pin.
    // Both offsets must follow the same interpolated vessel pose.
    fn sockets(self, vessels: &[RenderVessel]) -> Option<[Vec3; 2]> {
        let local = [self.point(true), self.point(false)];
        let Some(id) = self.anchor.vessel else {
            return Some(local);
        };
        let v = vessels.iter().find(|v| v.id == id)?;
        let points = local.map(|p| solid::to_world(v.position, v.orientation, v.center_of_mass, p));
        points
            .iter()
            .flatten()
            .all(|n| n.is_finite())
            .then_some(points)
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
    // World-space contacts in socket order. Straight ropes keep the old
    // packet and save representation. Each contact is rechecked next tick.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) guides: Vec<Vec3>,
    // Owned by the connection, so moving a winch keeps its cooldown while
    // cutting or restoring the rope discards it. Never part of a packet.
    #[serde(skip)]
    pub(crate) stretch_timer: u16,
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
            && self.guides.len() <= routing::MAX_GUIDES
            && self.guides.iter().flatten().all(|x| x.abs() <= 30_000_001.)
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

#[derive(Clone, Debug, PartialEq)]
struct VisualLink {
    guides: Vec<Vec3>,
    ends: [Holder; 2],
    previous_length: f64,
    render_length: f64,
    target_length: f64,
}

impl VisualLink {
    fn new(ends: [Holder; 2], length: f64) -> Self {
        Self {
            ends,
            guides: Vec::new(),
            previous_length: length,
            render_length: length,
            target_length: length,
        }
    }

    fn length_at(&self, partial: f64) -> f64 {
        let t = partial.clamp(0.0, 1.0);
        self.previous_length + (self.render_length - self.previous_length) * t
    }
}

#[derive(Default)]
struct Client {
    links: HashMap<String, HashMap<Anchor, VisualLink>>,
    start: Option<Start>,
    strand_dimension: String,
    work: slack::Work,
    strands: HashMap<[Holder; 2], slack::Strand>,
}

impl Client {
    #[cfg(test)]
    fn view(&self, dim: &str) -> (Option<Holder>, Vec<([Holder; 2], f64)>) {
        self.view_at(dim, 1.0)
    }

    fn selection(&self, dim: &str) -> Option<Holder> {
        self.start
            .as_ref()
            .filter(|s| s.dimension == dim)
            .map(|s| s.holder)
    }

    fn in_dimension(&self, dim: &str) -> impl Iterator<Item = &VisualLink> {
        self.links.get(dim).into_iter().flat_map(|m| m.values())
    }

    #[cfg(test)]
    fn view_at(&self, dim: &str, partial: f64) -> (Option<Holder>, Vec<([Holder; 2], f64)>) {
        let start = self.selection(dim);
        let links = self
            .in_dimension(dim)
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
                        old.guides = link.guides;
                    }
                    _ => {
                        let mut visual = VisualLink::new(link.ends, link.length);
                        visual.guides = link.guides;
                        links.insert(first, visual);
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

pub(crate) fn client_tick(host: &dyn ClientHost) {
    let dim = host.dimension();
    let (mut work, mut strands) = {
        let mut client = CLIENT.lock().unwrap_or_else(PoisonError::into_inner);
        client.client_tick();
        if client.strand_dimension != dim {
            client.strands.clear();
            dim.clone_into(&mut client.strand_dimension);
        }
        let mut work = std::mem::take(&mut client.work);
        let previous = std::mem::take(&mut client.strands);
        let Some(links) = client.links.get(dim) else {
            return;
        };
        work.links.clear();
        work.links
            .extend(links.values().filter(|l| l.guides.is_empty()).cloned());
        (work, previous)
    };
    // Collision queries and vessel interpolation must run outside the rope lock.
    let Some(eye) = host.local_player().and_then(|p| p.entity().position(host)) else {
        return;
    };
    work.advance(host, &mut strands, eye);
    let mut client = CLIENT.lock().unwrap_or_else(PoisonError::into_inner);
    if client.strand_dimension == dim {
        client.strands = strands;
        client.work = work;
    }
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

// The knot is a 4/16 cube authored about the model center. Use the
// outgoing strand orientation, but never scale the knot with its length.
fn joint(copy: &ModelInstance) -> ModelInstance {
    let mut knot = *copy;
    let axis = v_norm([0, 1, 2].map(|i| f64::from(copy.transform[i * 4 + 1])));
    for (i, row) in knot.transform.chunks_exact_mut(4).enumerate() {
        row[1] = axis[i] as f32;
        row[3] -= 0.5 * row[1];
    }
    knot
}

fn strand_copies(a: Vec3, b: Vec3, length: f64, tint: u32) -> Vec<ModelInstance> {
    let points = rope_points(a, b, length, 320);
    if points.len() < 2 || !(1.0..=RANGE).contains(&length) {
        return Vec::new();
    }
    // Sample the arc from the far eye so reeling changes the first segment
    // without sliding every knot. A stretched cable keeps the same knot count.
    let count = (length / SEGMENT_LENGTH).ceil() as usize;
    let mut copies = Vec::with_capacity(count);
    let mut from = a;
    for remaining in (0..count).rev() {
        let to = if remaining == 0 {
            b
        } else {
            let t = 1.0 - remaining as f64 * SEGMENT_LENGTH / length;
            let u = t * (points.len() - 1) as f64;
            let i = (u.floor() as usize).min(points.len() - 2);
            v_add(
                points[i],
                v_scale(v_sub(points[i + 1], points[i]), u - i as f64),
            )
        };
        // RopeStrandRenderer skips the near-zero piece at a whole-block crossing.
        if remaining == count - 1 && remaining > 0 && v_len_sq(v_sub(to, from)) < 0.001 {
            continue;
        }
        if let Some(copy) = strand(from, to, tint) {
            copies.push(copy);
        }
        from = to;
    }
    copies
}

// Pin the visible line at the same world contacts used by the server.
// The line between edges rests on the obstacle. Only the unsupported
// spans can sag, so allocating slack never buries a knot inside the block.
fn routed_points(a: Vec3, guides: &[Vec3], b: Vec3, length: f64) -> Vec<Vec3> {
    let (Some(first), Some(last)) = (guides.first(), guides.last()) else {
        return rope_points(a, b, length, 320);
    };
    let distance = routing::distance(a, guides, b);
    if !distance.is_finite() || !(1.0..=RANGE).contains(&length) {
        return Vec::new();
    }
    let free = v_len(v_sub(*first, a)) + v_len(v_sub(b, *last));
    let slack = (length - distance).max(0.) / free.max(1e-9);
    // Measure knots along the entire path from the far socket. A corner
    // splits the mesh but must not restart the spacing at every edge.
    let spacing = SEGMENT_LENGTH * (distance / length).max(1.);
    let mut next = spacing;
    let mut travelled = 0.;
    let mut points = Vec::with_capacity(length.ceil() as usize + guides.len() + 1);
    points.push(b);
    let mut start = b;
    for (i, &end) in guides.iter().rev().chain([&a]).enumerate() {
        let span = v_len(v_sub(end, start));
        let paid = if i == 0 || i == guides.len() {
            span * (1. + slack)
        } else {
            span
        };
        let curve = rope_points(start, end, paid, 320);
        if curve.len() < 2 {
            return Vec::new();
        }
        while next < travelled + paid {
            let t = (next - travelled) / paid;
            let u = t * (curve.len() - 1) as f64;
            let j = (u.floor() as usize).min(curve.len() - 2);
            let p = v_add(
                curve[j],
                v_scale(v_sub(curve[j + 1], curve[j]), u - j as f64),
            );
            if v_len_sq(v_sub(p, start)).min(v_len_sq(v_sub(p, end))) >= 0.001 {
                points.push(p);
            }
            next += spacing;
        }
        points.push(end);
        travelled += paid;
        start = end;
    }
    points.reverse();
    points
}

// A full strand may exceed the remaining line budget on a crowded deck.
// Keep each terrain contact. Never draw a shortcut through a solid support.
fn path_lines(lines: &mut Vec<WorldLine>, limit: usize, path: &[Vec3], guides: &[Vec3], ink: u32) {
    let available = limit.saturating_sub(lines.len());
    if path.len() < 2 || available <= guides.len() {
        return;
    }
    let mut from = path[0];
    let mut segment = |to| {
        lines.push(WorldLine::new(from, to, ink, 3., WorldDepth::Tested));
        from = to;
    };
    if path.len() - 1 <= available {
        for &to in &path[1..] {
            segment(to);
        }
    } else if !guides.is_empty() {
        for &to in guides.iter().chain(path.last()) {
            segment(to);
        }
    } else {
        // Downsample the simulated strand instead of replacing its motion
        // and deck contacts with a new static catenary.
        for i in 1..=available {
            segment(path[(i * (path.len() - 1) + available / 2) / available]);
        }
    }
}

fn inspect(link: &VisualLink, vessels: &[RenderVessel], partial: f64, cut: bool) -> Option<Tip> {
    let [a, b] = link.ends.map(|h| h.sockets(vessels));
    let distance = routing::distance(a?[1], &link.guides, b?[1]);
    let length = link.length_at(partial);
    let winch = link.ends[0].winch;
    let stretched = overstretched(length, distance);
    let detail = if cut {
        "cut"
    } else if stretched && winch {
        "blocked_winch"
    } else if stretched {
        "stretched"
    } else if length > distance + 0.01 {
        "slack"
    } else {
        "taut"
    };
    Some(
        Tip::new(
            if winch { "winch" } else { "fixed" },
            detail,
            stretched || cut,
        )
        .measure(length)
        .measure(distance),
    )
}

fn preview(
    client: &Client,
    dim: &str,
    vessels: &[RenderVessel],
    aim: Option<Aim>,
    partial: f64,
    lines: &mut Vec<WorldLine>,
    limit: usize,
) -> Option<Tip> {
    let Aim::Rope { hand, target, cut } = aim? else {
        return None;
    };
    let selected = client.selection(dim).filter(|_| !cut);
    let occupied = |h: Holder| {
        client
            .in_dimension(dim)
            .find(|l| l.ends.iter().any(|x| x.same_pin(h)))
    };
    if let Some(t) = target
        && let Some(link) = occupied(t)
        && selected.is_none()
    {
        return inspect(link, vessels, partial, cut);
    }
    if cut {
        return None;
    }
    let Some(first) = selected else {
        return target.map(|_| Tip::new("rope", "first", false));
    };
    let Some([eye, pin]) = first.sockets(vessels) else {
        return Some(Tip::new("rope", "lost", true));
    };
    let Some(other) = target else {
        let distance = v_len(v_sub(pin, hand));
        if distance <= 64. {
            cable(
                lines,
                limit,
                eye,
                hand,
                0.,
                if distance < RANGE {
                    0xffefbd63
                } else {
                    0xffec6144
                },
            );
        }
        return Some(Tip::new("rope_second", "cancel", false));
    };
    let [end, other_pin] = other.sockets(vessels)?;
    let distance = v_len(v_sub(pin, other_pin));
    let problem = first
        .conflict(other)
        .or_else(|| (occupied(first).is_some() || occupied(other).is_some()).then_some("occupied"))
        .or_else(|| placement_length(distance).is_none().then_some("range"));
    if !first.same_pin(other) && distance <= 64. {
        cable(
            lines,
            limit,
            eye,
            end,
            0.,
            if problem.is_some() {
                0xffec6144
            } else {
                0xff55ffb2
            },
        );
    }
    let detail = problem.unwrap_or(if first.winch || other.winch {
        "connect_winch"
    } else {
        "connect_fixed"
    });
    Some(Tip::new("rope_span", detail, problem.is_some()).measure(distance))
}

pub(crate) fn draw(
    host: &dyn ClientHost,
    event: &mut SubmitCustomGeometryEvent<'_>,
    vessels: &[RenderVessel],
    model: Option<ModelRef>,
    knot: Option<ModelRef>,
    aim: Option<Aim>,
) -> Option<Tip> {
    let usage = event.draw.usage();
    let limit = usage.line_capacity.saturating_sub(usage.lines) as usize;
    if limit == 0 && model.is_none() && !matches!(aim, Some(Aim::Rope { .. })) {
        return None;
    }
    let dim = host.dimension();
    let partial = f64::from(event.view.partial_tick).clamp(0.0, 1.0);
    let camera = event.view.camera;
    struct VisibleRope {
        distance_sq: f64,
        eyes: [Vec3; 2],
        length: f64,
        guides: Vec<Vec3>,
        points: Option<Vec<Vec3>>,
        stretched: bool,
    }
    // Resolve world state outside the rope lock. A removed or turned first
    // holder must not leave a green preview pointing at an empty voxel.
    let missing = if matches!(aim, Some(Aim::Rope { cut: false, .. })) {
        let selected = CLIENT
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .selection(dim);
        selected.is_some_and(|h| !h.present(host, vessels))
    } else {
        false
    };
    let mut lines = Vec::new();
    let (tip, mut links) = {
        let client = CLIENT.lock().unwrap_or_else(PoisonError::into_inner);
        let visible = client
            .in_dimension(dim)
            .filter_map(|link| {
                let ends = link.ends;
                let [Some([a, pin_a]), Some([b, pin_b])] = ends.map(|h| h.sockets(vessels)) else {
                    return None;
                };
                let near = v_len_sq(v_sub(a, camera)).min(v_len_sq(v_sub(b, camera)));
                if near > 96. * 96. {
                    return None;
                }
                let length = link.length_at(partial);
                let points = (link.guides.is_empty() && client.strand_dimension == dim)
                    .then(|| client.strands.get(&ends))
                    .flatten()
                    .and_then(|s| s.points([a, b], length, partial));
                let stretched =
                    overstretched(length, routing::distance(pin_a, &link.guides, pin_b));
                Some(VisibleRope {
                    distance_sq: near,
                    eyes: [a, b],
                    length,
                    guides: link.guides.clone(),
                    points,
                    stretched,
                })
            })
            .collect::<Vec<_>>();
        let tip = if missing {
            Some(Tip::new("rope", "lost", true))
        } else {
            preview(&client, dim, vessels, aim, partial, &mut lines, limit)
        };
        (tip, visible)
    };
    links.sort_unstable_by(|a, b| a.distance_sq.total_cmp(&b.distance_sq));
    for VisibleRope {
        eyes: [a, b],
        length,
        guides,
        mut points,
        stretched,
        ..
    } in links
    {
        if lines.len() >= limit && model.is_none() {
            break;
        }
        if !guides.is_empty() {
            let path = routed_points(a, &guides, b, length);
            if path.len() < 2 {
                continue;
            }
            points = Some(path);
        }
        if let Some(model) = model {
            let tint = if stretched { 0xffff9c74 } else { 0xffffffff };
            let copies = if let Some(path) = &points {
                let mut start = a;
                let mut copies = Vec::with_capacity(path.len() - 1);
                for &end in &path[1..] {
                    if copies.is_empty() && end != b && v_len_sq(v_sub(end, start)) < 0.001 {
                        continue;
                    }
                    if let Some(copy) = strand(start, end, tint) {
                        copies.push(copy);
                    }
                    start = end;
                }
                copies
            } else {
                strand_copies(a, b, length, tint)
            };
            if !copies.is_empty() && event.draw.draw_model_instances(model, &copies).is_ok() {
                if let Some(knot) = knot
                    && copies.len() > 1
                {
                    let joints: Vec<_> = copies[1..].iter().map(joint).collect();
                    let _ = event.draw.draw_model_instances(knot, &joints);
                }
                continue;
            }
        }
        let ink = if stretched { 0xffef7547 } else { 0xffbe9558 };
        if let Some(path) = points {
            path_lines(&mut lines, limit, &path, &guides, ink);
        } else {
            cable(&mut lines, limit, a, b, length, ink);
        }
    }
    if !lines.is_empty() {
        let _ = event.draw.lines(&lines);
    }
    tip
}

#[cfg(test)]
mod tests;
