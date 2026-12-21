//! Transient motion of the slack between two replicated rope sockets. The
//! server solves the load at the sockets. No client impulse feeds back into it.
use super::*;
use create_kinetics::rules::collider_obb::Aabb;

#[derive(Default)]
struct Decks {
    hulls: Vec<solid::MovingHull>,
    scratch: Vec<Aabb>,
}

impl Decks {
    fn sweep(&mut self, from: Vec3, mut to: Vec3) -> Vec3 {
        for deck in &self.hulls {
            let (p0, q0) = deck.previous;
            let (p1, q1) = deck.current;
            let start = solid::to_local(p0, q0, deck.com, from);
            let target = solid::to_local(p1, q1, deck.com, to);
            if let Some(contact) = deck
                .hull
                .clip_knot(start, target, RADIUS, &mut self.scratch)
            {
                to = solid::to_world(p1, q1, deck.com, contact);
            }
        }
        to
    }
}

const DT: f64 = 1. / 20.;
// Half the width of the knot model, in blocks.
const RADIUS: f64 = 2. / 16.;

#[derive(Default, Clone, Copy)]
struct Node {
    previous: Vec3,
    point: Vec3,
    drift: Vec3,
}

#[derive(Default)]
pub(super) struct Strand {
    nodes: Vec<Node>,
    active: bool,
    length: f64,
    previous_length: f64,
    // The last knot is still visible until the interpolated spool reaches it.
    retracted: Option<Vec3>,
}

fn mix(a: Vec3, b: Vec3, t: f64) -> Vec3 {
    v_add(a, v_scale(v_sub(b, a), t))
}

impl Strand {
    // Index from the stationary end. Only the final piece changes length,
    // and crossing a whole block preserves the other knots and their velocity.
    #[cfg(test)]
    pub fn tick(
        &mut self,
        ends: [Vec3; 2],
        length: f64,
        clip: impl FnMut(Vec3, Vec3) -> Option<Vec3>,
    ) {
        self.advance(ends, length, &mut Decks::default(), clip);
    }

    fn advance(
        &mut self,
        [winch, far]: [Vec3; 2],
        length: f64,
        decks: &mut Decks,
        mut clip: impl FnMut(Vec3, Vec3) -> Option<Vec3>,
    ) {
        let segments = (length / SEGMENT_LENGTH).ceil() as usize;
        let last = self.nodes.len().saturating_sub(1);
        let reset = last == 0
            || last.abs_diff(segments) > 1
            || v_len_sq(v_sub(self.nodes[0].point, far)) > 16.
            || v_len_sq(v_sub(self.nodes[last].point, winch)) > 16.;
        let straight = v_len_sq(v_sub(far, winch)) >= length * length;
        self.previous_length = if reset || straight {
            length
        } else {
            self.length
        };
        self.retracted =
            (!reset && !straight && last == segments + 1).then(|| self.nodes[segments].point);
        self.length = length;
        if reset || straight {
            self.nodes.clear();
            self.nodes.extend((0..=segments).map(|i| {
                let point = mix(far, winch, (i as f64 * SEGMENT_LENGTH / length).min(1.));
                Node {
                    previous: point,
                    point,
                    drift: [0.; 3],
                }
            }));
            if straight {
                return;
            }
        }
        self.nodes.resize(
            segments + 1,
            Node {
                previous: winch,
                point: winch,
                drift: [0.; 3],
            },
        );
        let nodes = &mut self.nodes;
        for node in nodes.iter_mut() {
            node.previous = node.point;
        }
        nodes[0].point = far;
        nodes[segments].point = winch;
        for node in &mut nodes[1..segments] {
            node.point = v_add(node.point, v_scale(node.drift, 0.985));
            node.point[1] -= aeronautics_physics::GRAVITY * DT * DT;
        }
        // Project only excess distance. A short segment cannot push a neighbour.
        // Alternate direction to avoid a systematic tilt under symmetric loads.
        for pass in 0..12 {
            for i in 0..segments {
                let k = if pass % 2 == 0 { i } else { segments - 1 - i };
                let delta = v_sub(nodes[k + 1].point, nodes[k].point);
                let distance = v_len(delta);
                let rest = if k + 1 == segments {
                    length - k as f64 * SEGMENT_LENGTH
                } else {
                    SEGMENT_LENGTH
                };
                if distance <= rest {
                    continue;
                }
                let weight = if k == 0 || k + 1 == segments { 1. } else { 0.5 };
                let correction = v_scale(delta, weight * (1. - rest / distance));
                if k != 0 {
                    nodes[k].point = v_add(nodes[k].point, correction);
                }
                if k + 1 != segments {
                    nodes[k + 1].point = v_sub(nodes[k + 1].point, correction);
                }
            }
        }
        for node in &mut nodes[1..segments] {
            // Resolve deck motion before terrain so a moving hull cannot
            // drag a knot through a stationary floor or wall.
            node.point = decks.sweep(node.previous, node.point);
            let drift = v_sub(node.point, node.previous);
            // Sweep each moving axis to its leading edge. A single diagonal
            // cast shortens the vertical radius while sliding along a floor.
            let mut cursor = node.previous;
            let mut contact = false;
            for axis in [0, 2, 1] {
                if drift[axis].abs() > 1e-8 {
                    let edge = RADIUS.copysign(drift[axis]);
                    let mut to = cursor;
                    to[axis] = node.point[axis] + edge;
                    if let Some(hit) = clip(cursor, to) {
                        node.point[axis] = hit[axis] - edge;
                        contact = true;
                    }
                }
                cursor[axis] = node.point[axis];
            }
            node.drift = if contact {
                v_scale(v_sub(node.point, node.previous), 0.8)
            } else {
                drift
            };
        }
    }

    pub fn points(&self, [winch, far]: [Vec3; 2], length: f64, partial: f64) -> Option<Vec<Vec3>> {
        let n = self.nodes.len().checked_sub(1)?;
        let count = (length / SEGMENT_LENGTH).ceil() as usize;
        let before = (self.previous_length / SEGMENT_LENGTH).ceil() as usize;
        if count < 2 || v_len(v_sub(winch, far)) >= length || (count != n && count != before) {
            return None;
        }
        let mut points = Vec::with_capacity(count + 1);
        points.push(winch);
        // During a whole-block crossing, interpolate the changing piece by
        // paid length. All other knots keep their actual collision trajectory.
        if count > n {
            let fraction = |l: f64| l - n as f64 * SEGMENT_LENGTH;
            let t = fraction(length) / fraction(self.previous_length);
            points.push(mix(winch, self.retracted?, t.clamp(0., 1.)));
        }
        for i in (1..count.min(n)).rev() {
            let node = self.nodes[i];
            if i == before && before < n {
                let fraction = |l: f64| l - i as f64 * SEGMENT_LENGTH;
                let t = fraction(length) / fraction(self.length);
                points.push(mix(winch, node.point, t.clamp(0., 1.)));
            } else {
                points.push(mix(node.previous, node.point, partial));
            }
        }
        points.push(far);
        Some(points)
    }
}

#[derive(Default)]
pub(super) struct Work {
    pub links: Vec<VisualLink>,
    near: Vec<(f64, VisualLink, [Vec3; 2])>,
    decks: Decks,
}

impl Work {
    // Sort only nearby slack cables. The most visible knots keep moving when
    // a busy dock exceeds the simulation budget. Distant cables use an arc.
    fn select(&mut self, eye: Vec3, dim: &str, mut budget: usize) {
        self.near.clear();
        for link in self.links.drain(..) {
            if link.render_length <= SEGMENT_LENGTH {
                continue;
            }
            let [Some(a), Some(b)] = link.ends.map(|h| {
                let p = h.point(true);
                match h.anchor.vessel {
                    Some(id) => solid::socket_position(dim, id, p),
                    None => Some(p),
                }
            }) else {
                continue;
            };
            let distance = v_len_sq(v_sub(a, eye)).min(v_len_sq(v_sub(b, eye)));
            if distance <= 48. * 48.
                && v_len_sq(v_sub(a, b)) < link.render_length * link.render_length
            {
                self.near.push((distance, link, [a, b]));
            }
        }
        self.near.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        self.near.retain(|(_, link, _)| {
            let count = (link.render_length / SEGMENT_LENGTH).ceil() as usize;
            if count > budget {
                return false;
            }
            budget -= count;
            true
        });
    }

    pub fn advance(
        &mut self,
        host: &dyn ClientHost,
        strands: &mut HashMap<[Holder; 2], Strand>,
        eye: Vec3,
    ) {
        let dim = host.dimension();
        let Some(level) = host.level(dim) else {
            strands.clear();
            return;
        };
        self.select(eye, dim, 512);
        if !self.near.is_empty() {
            self.decks.hulls = solid::moving_hulls(dim);
        }
        for (_, link, ends) in self.near.drain(..) {
            let strand = strands.entry(link.ends).or_default();
            strand.active = true;
            strand.advance(ends, link.render_length, &mut self.decks, |from, to| {
                use mod_api::{ClipBlock, ClipFluid};
                let hit = level.clip(host, from, to, ClipBlock::Collider, ClipFluid::None)?;
                (!hit.miss && !hit.inside && !hit.world_border).then_some(hit.location)
            });
        }
        self.decks.hulls.clear();
        strands.retain(|_, strand| std::mem::take(&mut strand.active));
    }
}

#[cfg(test)]
#[test]
fn crowded_dock_keeps_the_nearest_slack_lines_within_budget() {
    use aeronautics_physics::Facing;
    let mut work = Work::default();
    for (z, length) in [(18, 7.), (0, 3.), (3, 5.), (60, 5.), (6, 7.), (9, 5.)] {
        let ends = [0, 4].map(|x| Holder {
            winch: false,
            anchor: Anchor {
                vessel: None,
                pos: [x, 0, z],
                facing: Facing::Up,
            },
        });
        work.links.push(VisualLink::new(ends, length));
    }
    work.select([0.; 3], "minecraft:overworld", 10);
    assert_eq!(
        work.near
            .iter()
            .map(|(_, l, _)| l.ends[0].anchor.pos[2])
            .collect::<Vec<_>>(),
        [3, 9]
    );
}

#[cfg(test)]
#[test]
fn slack_knots_ride_a_rising_tilted_slab_and_clear_its_empty_half() {
    use crate::entity_collision::Hull;
    use aeronautics_physics::{
        BlockCell, Facing, RigidContraption, StepTelemetry, math::quat_from_euler,
    };
    let mut cell = BlockCell::new([0; 3], "minecraft:stone_slab", Facing::Up);
    cell.shape = Some(vec![[0., 0., 0., 1., 0.5, 1.]]);
    let body = RigidContraption::from_blocks(1, [0., 40., 0.], vec![cell]);
    let snap =
        crate::net::snapshot_from(&body, "minecraft:overworld", None, StepTelemetry::default());
    let tilt = quat_from_euler(0., 0., std::f64::consts::FRAC_PI_4);
    let com = snap.center_of_mass;
    let mut decks = Decks::default();
    decks.hulls.push(solid::MovingHull {
        hull: Hull::new(&snap).into(),
        com,
        previous: (body.position, body.orientation),
        current: ([0., 40.2, 0.], tilt),
    });
    let at = |local| solid::to_world([0., 40.2, 0.], tilt, com, local);
    let lifted = decks.sweep([0.5, 40.625, 0.5], at([0.5, 0.2, 0.5]));
    assert!(v_len(v_sub(lifted, at([0.5, 0.625, 0.5]))) < 1e-8);
    let above = at([0.8, 0.85, 0.5]);
    assert_eq!(decks.sweep([0.2, 40.85, 0.5], above), above);
    let underside = decks.sweep([0.5, 39.5, 0.5], at([0.5, 0.25, 0.5]));
    assert!(v_len(v_sub(underside, at([0.5, -0.125, 0.5]))) < 1e-8);
}
