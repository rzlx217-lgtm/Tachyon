//! Powered docking magnets. Both anchors stay in their own grid, including after locking.
use crate::RigidContraption;
use crate::math::{Facing, Pos, Quat, Vec3, v_add, v_scale};
use rapier3d_f64::glamx::{DPose3, DRot3, DVec3};
use rapier3d_f64::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub const CONNECTOR: &str = "simulated:docking_connector";

/// Interpolate the logical stroke before easing it, as the block and renderer do.
pub fn extension(step: f32) -> f64 {
    let t = step.clamp(0., 10.) / 10.;
    f64::from(t * t * (3. - 2. * t))
}

/// Only the protruding part, relative to the front cell on either grid.
fn protrusion(face: Facing, step: u8) -> [f64; 6] {
    let length = extension(f32::from(step));
    let mut b = [0., 0., 0., 1., 1., 1.];
    for (k, axis) in face.unit().into_iter().enumerate() {
        if axis < 0. {
            b[k] = 1. - length;
        } else if axis > 0. {
            b[k + 3] = length;
        }
    }
    b
}

/// One logical tick advances the piston by a tenth. The tip and the magnet
/// use the previous tick's full extension and the current power/clearance.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Travel {
    pub step: u8,
    pub extending: bool,
    #[serde(default)]
    pub head: bool,
}

impl Travel {
    pub fn settled(extended: bool) -> Self {
        Self {
            step: if extended { 10 } else { 0 },
            extending: extended,
            head: extended,
        }
    }

    pub fn advance(&mut self, target: bool) {
        self.head = target && self.step == 10;
        self.extending = target;
        self.step = if target {
            self.step.saturating_add(1).min(10)
        } else {
            self.step.min(10).saturating_sub(1)
        };
    }
}

/// The world is grid zero. Assembled vessels have distinct nonzero IDs.
pub type Address = (u64, Pos);
/// Only the endpoints persist. Joint frames are reconstructed from the current hulls.
pub type Locks = BTreeSet<[Address; 2]>;

#[derive(Default)]
pub struct Docks {
    world: BTreeMap<Pos, Facing>,
    ground_motion: HashMap<Pos, Vec<[f64; 6]>>,
    readings: BTreeMap<Address, u8>,
    pistons: HashMap<u64, Vec<(Vec3, Vec3)>>,
    moving: HashSet<u64>,
    pub locks: Locks,
    // One-step constraints have no magnetic ports, readings or saved dock locks.
    fixed: Vec<([u64; 2], [DPose3; 2])>,
}

#[derive(Clone, Copy)]
struct Port {
    address: Address,
    body: Option<usize>,
    anchor: DPose3,
    world: DPose3,
}

impl Port {
    fn new(pos: Pos, face: Facing, owner: Option<(usize, &RigidContraption)>) -> Self {
        let tip = v_add(pos.map(|x| f64::from(x) + 0.5), v_scale(face.unit(), 1.5));
        let axis = DVec3::from_array(face.unit());
        let rotation = DRot3::from_rotation_arc(DVec3::Y, axis);
        let mut anchor = DPose3::from_parts(DVec3::from_array(tip), rotation);
        let mut world = anchor;
        if let Some((_, v)) = owner {
            anchor.translation -= DVec3::from_array(v.mass.center_of_mass);
            let [w, x, y, z] = v.orientation;
            world = DPose3::from_parts(
                DVec3::from_array(v.local_to_world(tip)),
                DRot3::from_xyzw(x, y, z, w) * rotation,
            );
        }
        Self {
            address: (owner.map_or(0, |(_, v)| v.id), pos),
            body: owner.map(|(i, _)| i),
            anchor,
            world,
        }
    }

    fn normal(self) -> DVec3 {
        self.world.rotation * DVec3::Y
    }
    fn magnet(self) -> DVec3 {
        self.world.translation - self.normal() * 0.1
    }
    fn bucket(self) -> Pos {
        self.magnet().to_array().map(|v| (v / 4.).floor() as i32)
    }

    // Opposite faces can mate at any of four quarter-turns about the piston.
    fn align(self, other: Self) -> Connection {
        let turn = DRot3::from_rotation_x(std::f64::consts::PI);
        let mut best = (0., turn);
        for i in 0..4 {
            let rot = turn * DRot3::from_rotation_y(f64::from(i) * std::f64::consts::FRAC_PI_2);
            let fit = self.world.rotation.dot(other.world.rotation * rot).abs();
            if fit > best.0 {
                best = (fit, rot);
            }
        }
        let mut second = other.anchor;
        second.rotation *= best.1;
        let locked = self
            .world
            .translation
            .distance_squared(other.world.translation)
            < 0.25
            && best.0 > 10_f64.to_radians().cos();
        Connection {
            bodies: [self.body, other.body],
            frames: [self.anchor, second],
            locked,
        }
    }
}

impl Docks {
    /// Bind two vessel-local points for one step. `relative` is the desired
    /// orientation of the second grid expressed in the first grid's frame.
    pub fn fix_vessels(&mut self, ids: [u64; 2], anchors: [Vec3; 2], relative: Quat) {
        let [w, x, y, z] = relative;
        let r = DRot3::from_xyzw(x, y, z, w);
        if ids[0] == ids[1]
            || !r.is_normalized()
            || !anchors.iter().flatten().all(|x| x.is_finite())
        {
            return;
        }
        self.fixed.push((
            ids,
            [
                DPose3::from_parts(anchors[0].into(), r),
                DPose3::from_parts(anchors[1].into(), DRot3::IDENTITY),
            ],
        ));
    }

    /// Supply only extended world connectors whose front cell was reserved successfully.
    pub fn extend(&mut self, position: Pos, facing: Facing) {
        self.world.insert(position, facing);
    }

    /// None for a retracted or obstructed piston, 0..14 on approach and 15 at lock.
    pub fn reading(&self, grid: u64, pos: Pos) -> Option<u8> {
        self.readings.get(&(grid, pos)).copied()
    }

    /// Local min/max corners of just the part outside each existing base cube.
    pub(crate) fn pistons(&self, grid: u64) -> &[(Vec3, Vec3)] {
        self.pistons.get(&grid).map_or(&[], Vec::as_slice)
    }

    /// Supply moving pistons separately from magnets. On the last step in,
    /// the empty cell still wakes a vessel that just lost its support.
    pub fn move_ground(&mut self, front: Pos, face: Facing, step: u8) {
        let boxes = self.ground_motion.entry(front).or_default();
        if step > 0 {
            boxes.push(protrusion(face, step));
        }
    }

    pub fn ground_shapes(&self) -> impl Iterator<Item = (Pos, &[[f64; 6]])> {
        self.ground_motion
            .iter()
            .map(|(&pos, boxes)| (pos, boxes.as_slice()))
    }

    pub(crate) fn moving(&self, grid: u64, (center, half): (Vec3, Vec3)) -> bool {
        self.moving.contains(&grid)
            || self.ground_motion.keys().any(|p| {
                (0..3).all(|k| (center[k] - (f64::from(p[k]) + 0.5)).abs() <= half[k] + 0.55)
            })
    }

    pub(crate) fn solve(&mut self, bodies: &mut [&mut RigidContraption]) -> Vec<Connection> {
        self.readings.clear();
        self.pistons.clear();
        self.moving.clear();
        let prior = std::mem::take(&mut self.locks);
        let mut ports: Vec<_> = self
            .world
            .iter()
            .map(|(&p, &f)| Port::new(p, f, None))
            .collect();
        for (index, v) in bodies.iter_mut().enumerate() {
            let mut occupied = None;
            for i in 0..v.blocks.len() {
                let cell = &v.blocks[i];
                if cell.id != CONNECTOR {
                    continue;
                }
                let (local, facing) = (cell.local, cell.facing);
                let dir = facing.unit();
                let front = [0, 1, 2].map(|k| local[k] + dir[k] as i32);
                let target = v.onboard.signals.contains_key(&local)
                    && occupied
                        .get_or_insert_with(|| {
                            v.blocks.iter().map(|b| b.local).collect::<HashSet<_>>()
                        })
                        .insert(front);
                let travel = v.blocks[i].dock.get_or_insert_default();
                let before = travel.step;
                travel.advance(target);
                if travel.step != before {
                    self.moving.insert(v.id);
                }
                if travel.step != 0 {
                    let b = protrusion(facing, travel.step);
                    let lo = [0, 1, 2].map(|k| f64::from(front[k]) + b[k]);
                    let hi = [0, 1, 2].map(|k| f64::from(front[k]) + b[k + 3]);
                    self.pistons.entry(v.id).or_default().push((lo, hi));
                }
                if travel.head {
                    ports.push(Port::new(local, facing, Some((index, v))));
                }
            }
        }
        ports.sort_unstable_by_key(|p| p.address);
        let mut buckets = HashMap::<Pos, Vec<usize>>::new();
        let mut candidates = Vec::new();
        for (i, &a) in ports.iter().enumerate() {
            self.readings.insert(a.address, 0);
            let [x, y, z] = a.bucket();
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let Some(nearby) = buckets.get(&[x + dx, y + dy, z + dz]) else {
                            continue;
                        };
                        for &j in nearby {
                            let b = ports[j];
                            let distance = a.magnet().distance_squared(b.magnet());
                            if distance >= 16. || a.normal().dot(b.normal()) >= 0. {
                                continue;
                            }
                            // Within one grid only exact head-to-head neighbours can meet.
                            if a.body == b.body
                                && a.world.translation.distance_squared(b.world.translation) > 1e-12
                            {
                                continue;
                            }
                            let existing = prior.contains(&[b.address, a.address]);
                            candidates.push((!existing, distance, j, i));
                        }
                    }
                }
            }
            buckets.entry([x, y, z]).or_default().push(i);
        }
        // Select a unique partner independently of hash order and vessel iteration order.
        candidates.sort_unstable_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.total_cmp(&b.1))
                .then_with(|| (a.2, a.3).cmp(&(b.2, b.3)))
        });
        let mut taken = vec![false; ports.len()];
        let mut connections = Vec::new();
        for (new, distance, i, j) in candidates {
            if taken[i] || taken[j] {
                continue;
            }
            let (a, b) = (ports[i], ports[j]);
            let mut pair = a.align(b);
            // Capture tolerances govern entry. A powered pair under load retains priority
            // over a closer newcomer while it is still in range and facing its mate.
            pair.locked |= !new;
            let value = if pair.locked {
                self.locks.insert([a.address, b.address]);
                15
            } else {
                14 - (14. * distance.sqrt() / 4.) as u8
            };
            for k in [i, j] {
                taken[k] = true;
                self.readings.insert(ports[k].address, value);
            }
            if a.body != b.body {
                connections.push(pair);
            }
        }
        if !self.fixed.is_empty() {
            let indices: HashMap<_, _> = bodies
                .iter()
                .enumerate()
                .map(|(i, body)| (body.id, i))
                .collect();
            for (ids, mut frames) in self.fixed.drain(..) {
                // Missing endpoints are unloaded, never fixed points in terrain.
                let [Some(&a), Some(&b)] = ids.map(|id| indices.get(&id)) else {
                    continue;
                };
                for (frame, i) in frames.iter_mut().zip([a, b]) {
                    frame.translation -= DVec3::from_array(bodies[i].mass.center_of_mass);
                }
                connections.push(Connection {
                    bodies: [Some(a), Some(b)],
                    frames,
                    locked: true,
                });
            }
        }
        connections
    }
}

pub(crate) struct Connection {
    pub(crate) bodies: [Option<usize>; 2],
    frames: [DPose3; 2],
    locked: bool,
}

impl Connection {
    pub(crate) fn attach(
        self,
        bodies: &mut RigidBodySet,
        joints: &mut ImpulseJointSet,
        handle: impl Fn(usize) -> Option<RigidBodyHandle>,
    ) {
        let [a, b] = self.bodies.map(|index| match index {
            Some(i) => handle(i),
            None => Some(bodies.insert(RigidBodyBuilder::fixed())),
        });
        let (Some(a), Some(b)) = (a, b) else { return };
        let [first, second] = self.frames;
        if self.locked {
            let fixed = FixedJointBuilder::new()
                .local_frame1(first)
                .local_frame2(second);
            joints.insert(a, b, fixed, true);
        } else {
            // Damped acceleration motors pull the actual tips together, including the
            // torque from the lever arm when a port is far from the centre of mass.
            let mut joint = GenericJointBuilder::new(JointAxesMask::empty())
                .local_frame1(first)
                .local_frame2(second);
            for axis in [JointAxis::LinX, JointAxis::LinY, JointAxis::LinZ] {
                joint = joint.motor_position(axis, 0., 120., 22.);
            }
            for axis in [JointAxis::AngX, JointAxis::AngY, JointAxis::AngZ] {
                joint = joint.motor_position(axis, 0., 60., 16.);
            }
            joints.insert(a, b, joint, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BlockCell, math::v_len, math::v_sub, rapier_world::step_with_docks};

    fn extended(face: Facing) -> BlockCell {
        let mut cell = BlockCell::new([0; 3], CONNECTOR, face);
        cell.dock = Some(Travel::settled(true));
        cell
    }
    fn hull(id: u64, x: f64, face: Facing) -> RigidContraption {
        let mut lever = BlockCell::new([0, 0, 1], "minecraft:lever", Facing::Up);
        lever.powered = true;
        RigidContraption::from_blocks(id, [x, 64., 0.], vec![extended(face), lever])
    }
    fn step(docks: &mut Docks, bodies: &mut [&mut RigidContraption]) {
        step_with_docks(bodies, &[], docks, 0.05, &|_| Vec::<[f64; 6]>::new());
    }
    #[test]
    fn moving_ports_extend_collision_before_the_head_and_magnet_make_contact() {
        let mut docks = Docks::default();
        let mut a = hull(2, 0., Facing::East);
        let mut b = hull(3, 3., Facing::West);
        for v in [&mut a, &mut b] {
            v.blocks[0].dock = None;
            v.onboard.signals.insert([0; 3], 15);
        }
        a.blocks
            .push(BlockCell::new([1, 0, 0], "minecraft:stone", Facing::Up));
        for _ in 0..3 {
            assert!(docks.solve(&mut [&mut a, &mut b]).is_empty());
            assert!(docks.pistons(2).is_empty());
        }
        a.blocks.pop();
        for tick in 1..=10 {
            assert!(docks.solve(&mut [&mut a, &mut b]).is_empty());
            assert!(!a.blocks[0].dock.unwrap().head);
            if tick == 2 {
                assert!((docks.pistons(3)[0].0[0] + 0.5).abs() < 1e-6);
            }
            if tick == 5 {
                assert_eq!(docks.pistons(2), &[([1., 0., 0.], [1.5, 1., 1.])]);
            }
            assert_eq!(docks.reading(2, [0; 3]), None);
        }
        assert_eq!(docks.pistons(3), &[([-1., 0., 0.], [0., 1., 1.])]);
        assert!(b.blocks[0].dock.unwrap().head);
        assert_eq!(docks.solve(&mut [&mut a, &mut b]).len(), 1);
        assert_eq!(docks.reading(2, [0; 3]), Some(15));
        a.onboard.signals.clear();
        assert!(docks.solve(&mut [&mut a, &mut b]).is_empty());
        assert!(!a.blocks[0].dock.unwrap().head);
        assert!((docks.pistons(2)[0].1[0] - 1.972).abs() < 1e-6);
        a.onboard.signals.insert([0; 3], 15);
        assert!(docks.solve(&mut [&mut a, &mut b]).is_empty());
        assert_eq!(docks.solve(&mut [&mut a, &mut b]).len(), 1);
    }
    #[test]
    fn magnet_approaches_anchors_an_offset_load_and_releases_without_power() {
        let mut docks = Docks::default();
        docks.extend([0, 64, 0], Facing::East);
        let mut hull = hull(1, 4.6, Facing::West);
        step(&mut docks, &mut [&mut hull]);
        assert_eq!(docks.reading(0, [0, 64, 0]), Some(8));
        assert!(hull.velocity[0] < 0.);
        for _ in 0..80 {
            step(&mut docks, &mut [&mut hull]);
        }
        assert_eq!(
            docks.reading(1, [0; 3]),
            Some(15),
            "{:?} {:?}",
            hull.position,
            hull.orientation
        );
        assert!(
            v_len(v_sub(hull.position, [3., 64., 0.])) < 0.02,
            "{:?}",
            hull.position
        );
        hull.blocks[1].powered = false;
        step(&mut docks, &mut [&mut hull]);
        assert_eq!(docks.reading(0, [0, 64, 0]), Some(0));
        assert_eq!(docks.reading(1, [0; 3]), None);
        assert!(hull.velocity[1] < -0.2);
    }
    #[test]
    fn two_free_hulls_move_together_under_an_asymmetric_impulse() {
        let mut docks = Docks::default();
        let mut a = hull(2, 0., Facing::East);
        let mut b = hull(3, 3., Facing::West);
        a.velocity = [5., 0., 0.];
        for _ in 0..12 {
            step(&mut docks, &mut [&mut b, &mut a]);
        }
        assert_eq!(docks.reading(2, [0; 3]), Some(15));
        assert_eq!(docks.reading(3, [0; 3]), Some(15));
        assert!((b.position[0] - a.position[0] - 3.).abs() < 0.01);
        assert!(b.position[0] > 4. && a.position[1] < 63.);
    }
    #[test]
    fn a_downward_head_supports_the_hull_until_it_retracts_without_changing_mass() {
        let mut lever = BlockCell::new([0, 1, 0], "minecraft:lever", Facing::Up);
        lever.powered = true;
        let mut vessel =
            RigidContraption::from_blocks(7, [0., 65., 0.], vec![extended(Facing::Down), lever]);
        let com = vessel.mass.center_of_mass;
        let mut docks = Docks::default();
        let floor = |p: Pos| {
            if p[1] == 63 {
                vec![[0., 0., 0., 1., 1., 1.]]
            } else {
                Vec::new()
            }
        };
        for _ in 0..30 {
            step_with_docks(&mut [&mut vessel], &[], &mut docks, 0.05, &floor);
        }
        assert!(
            (vessel.position[1] - 65.).abs() < 0.02,
            "{:?}",
            vessel.position
        );
        assert_eq!(vessel.mass.center_of_mass, com);
        vessel.blocks[1].powered = false;
        for _ in 0..30 {
            step_with_docks(&mut [&mut vessel], &[], &mut docks, 0.05, &floor);
        }
        assert!(
            (vessel.position[1] - 64.).abs() < 0.02,
            "{:?}",
            vessel.position
        );
        assert_eq!(vessel.mass.center_of_mass, com);
        // A sleeping vessel must rise on the moving piston before the magnet starts.
        vessel.blocks[1].powered = true;
        for _ in 0..8 {
            step_with_docks(&mut [&mut vessel], &[], &mut docks, 0.05, &floor);
        }
        assert!(vessel.position[1] > 64.3, "{:?}", vessel.position);
        assert_eq!(docks.reading(7, [0; 3]), None);
    }

    #[test]
    fn rotation_between_quarter_turns_prevents_premature_lock() {
        let a = Port::new([0, 64, 0], Facing::East, None);
        let mut b = Port::new([3, 64, 0], Facing::West, None);
        let base = b.world.rotation;
        for (degrees, expected) in [
            (0., true),
            (22., false),
            (45., false),
            (73., true),
            (90., true),
        ] {
            b.world.rotation = DRot3::from_rotation_x(f64::to_radians(degrees)) * base;
            assert_eq!(a.align(b).locked, expected);
        }
    }
    #[test]
    fn only_one_opposing_partner_in_range_wins_regardless_of_input_order() {
        let mut docks = Docks::default();
        docks.extend([0, 64, 0], Facing::East);
        let mut a = hull(1, 3., Facing::West);
        let mut b = hull(2, 3.2, Facing::West);
        for v in [&mut a, &mut b] {
            v.onboard.signals.insert([0; 3], 15);
        }
        assert_eq!(docks.solve(&mut [&mut b, &mut a]).len(), 1);
        assert_eq!(docks.reading(1, [0; 3]), Some(15));
        assert_eq!(docks.reading(2, [0; 3]), Some(0));
        b.position[0] = 7.;
        a.blocks[0].facing = Facing::East;
        assert!(docks.solve(&mut [&mut b]).is_empty());
        assert!(docks.solve(&mut [&mut a]).is_empty());
    }
    #[test]
    fn a_closer_arrival_cannot_steal_an_occupied_dock_until_release() {
        let mut docks = Docks::default();
        docks.extend([0, 64, 0], Facing::East);
        let mut a = hull(1, 3., Facing::West);
        let mut b = hull(2, 2.8, Facing::West);
        a.onboard.signals.insert([0; 3], 15);
        b.onboard.signals.insert([0; 3], 15);
        docks.solve(&mut [&mut a]);
        docks.solve(&mut [&mut b, &mut a]);
        assert_eq!(docks.reading(1, [0; 3]), Some(15));
        assert_eq!(docks.reading(2, [0; 3]), Some(0));
        a.onboard.signals.clear();
        docks.solve(&mut [&mut a, &mut b]);
        assert_eq!(docks.reading(2, [0; 3]), Some(15));
        assert_eq!(docks.reading(1, [0; 3]), None);
    }

    #[test]
    fn matching_stationary_ports_only_lock_three_cells_apart() {
        let mut docks = Docks::default();
        docks.extend([0, 64, 0], Facing::Up);
        docks.extend([0, 68, 0], Facing::Down);
        step(&mut docks, &mut []);
        assert_eq!(docks.reading(0, [0, 64, 0]), Some(0));
        docks.extend([0, 67, 0], Facing::Down);
        step(&mut docks, &mut []);
        assert_eq!(docks.reading(0, [0, 64, 0]), Some(15));
        assert_eq!(docks.reading(0, [0, 67, 0]), Some(15));
    }
}
