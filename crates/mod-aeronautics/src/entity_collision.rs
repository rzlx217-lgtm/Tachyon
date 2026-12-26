//! Create's continuous OBB collider, with the vessel's full rotation about its centre of mass.
use crate::net::{RenderBlock, VesselSnapshot};
use crate::solid::{to_local, to_world};
use aeronautics_physics::math::{
    Quat, Vec3, quat_rotate, quat_rotate_inv, v_add, v_dot, v_len, v_scale, v_sub,
};
use aeronautics_physics::{Pos, aero::sail_rotors, gyro, math::quat_mul};
use create_kinetics::rules::collider::{
    EntityBody, StructurePose, can_collide_with, save_client_player_from_clipping,
};
use create_kinetics::rules::collider_obb::{
    Aabb, CollisionList, Matrix3d, OrientedBB, collide_many,
};
use create_kinetics::rules::solid::{collide_bounding_box, entity_facts, ray_boxes};
use mod_api::{LevelRef, ServerHost};
use std::{collections::HashMap, sync::OnceLock};

// Keep the gameplay collider in its original order. Only a large vessel that
// actually meets a slack strand needs the secondary, local-space index.
#[derive(Debug, Default)]
struct KnotGrid {
    bins: HashMap<[i32; 3], Vec<usize>>,
    reach: f64,
}

impl KnotGrid {
    fn bin(p: Vec3) -> [i32; 3] {
        p.map(|x| (x / 4.).floor() as i32)
    }

    fn build(list: &CollisionList) -> Self {
        let mut grid = Self::default();
        for (index, &center) in list.center.iter().enumerate() {
            grid.bins.entry(Self::bin(center)).or_default().push(index);
            grid.reach = list.extents[index].into_iter().fold(grid.reach, f64::max);
        }
        grid
    }
}

#[derive(Debug)]
pub(crate) struct Hull {
    list: CollisionList,
    bounds: Aabb,
    knots: OnceLock<KnotGrid>,
    rotors: Vec<BladeHull>,
}

#[derive(Debug)]
struct BladeHull {
    socket: Pos,
    index: usize,
    axis: Vec3,
    hull: Hull,
}

impl Hull {
    pub fn new(snap: &VesselSnapshot) -> Self {
        let grid = snap
            .blocks
            .iter()
            .enumerate()
            .map(|(i, b)| (i, b.local, b.block_id.as_str(), b.facing));
        let cutters = aeronautics_physics::aero::borehead::cutting_faces(grid.clone());
        let groups = sail_rotors(grid);
        if groups.is_empty() && cutters.is_empty() {
            return Self::boxes(snap.blocks.iter());
        }
        let mut rotating = vec![false; snap.blocks.len()];
        // Moving cutters must not leave a second solid deck at their rest pose.
        for (_, members) in cutters {
            for index in members {
                rotating[index] = true;
            }
        }
        let mut rotors = Vec::with_capacity(groups.len());
        for (index, members) in groups {
            let bearing = &snap.blocks[index];
            let hull = Self::boxes(members.into_iter().map(|i| {
                rotating[i] = true;
                &snap.blocks[i]
            }));
            if !hull.list.is_empty() {
                rotors.push(BladeHull {
                    socket: bearing.local,
                    index,
                    axis: bearing.facing.unit(),
                    hull,
                });
            }
        }
        let mut result = Self::boxes(
            snap.blocks
                .iter()
                .zip(rotating)
                .filter_map(|(b, moving)| (!moving).then_some(b)),
        );
        for rotor in &rotors {
            let pivot = rotor.socket.map(|n| f64::from(n) + 0.5);
            let (lo, hi) = gyro::bounds(
                pivot,
                rotor.axis,
                rotor.hull.bounds.min,
                rotor.hull.bounds.max,
                snap.blocks[rotor.index].block_id == gyro::BEARING,
            );
            for i in 0..3 {
                result.bounds.min[i] = result.bounds.min[i].min(lo[i]);
                result.bounds.max[i] = result.bounds.max[i].max(hi[i]);
            }
        }
        result.rotors = rotors;
        result
    }

    pub(crate) fn has_rotors(&self) -> bool {
        !self.rotors.is_empty()
    }

    fn boxes<'a>(blocks: impl Iterator<Item = &'a RenderBlock>) -> Self {
        let mut list = CollisionList::new();
        let mut bounds = Aabb::new([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for block in blocks {
            for b in block
                .shape
                .as_deref()
                .unwrap_or(&[[0., 0., 0., 1., 1., 1.]])
            {
                let min = [0, 1, 2].map(|i| f64::from(b[i]));
                let max = [0, 1, 2].map(|i| f64::from(b[i + 3]));
                list.append_box(block.local, min, max);
                for i in 0..3 {
                    bounds.min[i] = bounds.min[i].min(f64::from(block.local[i]) + min[i]);
                    bounds.max[i] = bounds.max[i].max(f64::from(block.local[i]) + max[i]);
                }
            }
        }
        Self {
            list,
            bounds,
            knots: OnceLock::new(),
            rotors: Vec::new(),
        }
    }

    pub(crate) fn world_bounds(&self, (position, orientation): (Vec3, Quat), com: Vec3) -> Aabb {
        let c = to_world(position, orientation, com, self.bounds.center());
        let half = v_scale(v_sub(self.bounds.max, self.bounds.min), 0.5);
        let axes = inverse_rotation(orientation).m;
        let extent = [0, 1, 2].map(|i| (0..3).map(|j| axes[j][i].abs() * half[j]).sum());
        Aabb::new(v_sub(c, extent), v_add(c, extent))
    }

    fn knot_candidates(&self, sweep: Aabb, out: &mut Vec<Aabb>) {
        out.clear();
        let mut visit = |i: usize| {
            let center = self.list.center[i];
            let ext = self.list.extents[i];
            let b = Aabb::new(v_sub(center, ext), v_add(center, ext));
            if sweep.intersects(&b) {
                out.push(b);
            }
        };
        if self.list.len() > 64 {
            let grid = self.knots.get_or_init(|| KnotGrid::build(&self.list));
            // Index each shape only once, including protruding block shapes.
            let area = sweep.inflate(grid.reach);
            let lo = KnotGrid::bin(area.min);
            let hi = KnotGrid::bin(area.max);
            // Bound work on a long sweep after a teleport or sharp rotation.
            if (0..3).all(|i| hi[i].abs_diff(lo[i]) < 4) {
                for x in lo[0]..=hi[0] {
                    for y in lo[1]..=hi[1] {
                        for z in lo[2]..=hi[2] {
                            if let Some(indices) = grid.bins.get(&[x, y, z]) {
                                indices.iter().copied().for_each(&mut visit);
                            }
                        }
                    }
                }
                return;
            }
        }
        (0..self.list.len()).for_each(visit);
    }

    /// Sweep a knot in the vessel's local grid. Reuse the same partial
    /// block shapes and axis clipping rules as loose items on the deck.
    pub(crate) fn clip_knot(
        &self,
        from: Vec3,
        to: Vec3,
        radius: f64,
        scratch: &mut Vec<Aabb>,
    ) -> Option<Vec3> {
        let bb = Aabb::new(from, from).inflate(radius);
        let motion = v_sub(to, from);
        let sweep = bb.expand_towards(motion);
        if !self.bounds.intersects(&sweep) {
            return None;
        }
        self.knot_candidates(sweep, scratch);
        let allowed = collide_bounding_box(motion, &bb, scratch);
        let blocked = v_sub(motion, allowed);
        if v_dot(blocked, blocked) < 1e-14 {
            return None;
        }
        // Match the 20% tangential loss on terrain, in the moving deck's
        // frame. Static knots acquire some of the deck's lateral motion.
        let slide = [0, 1, 2].map(|i| {
            if blocked[i].abs() > 1e-7 {
                allowed[i]
            } else {
                0.8 * allowed[i]
            }
        });
        // Friction may shorten a slide just enough that the other axis no
        // longer clears a corner. Recheck against the same swept candidates.
        Some(v_add(from, collide_bounding_box(slide, &bb, scratch)))
    }

    /// Create's clipping lock follows the deck point the player was standing on.
    /// Trace against the actual tilted hull, then return the hit in the translating
    /// contact-point frame expected by Create's vertical rescue.
    pub fn rescue(
        &self,
        snap: &VesselSnapshot,
        previous: (Vec3, Quat),
        foot: Vec3,
        actor: &mut EntityBody,
        allowed: &mut dyn FnMut(Vec3, &Aabb) -> Vec3,
    ) -> bool {
        let com = snap.center_of_mass;
        let old = to_world(previous.0, previous.1, com, foot);
        let current = to_world(snap.position, snap.orientation, com, foot);
        let motion = v_sub(current, old);
        let pose = StructurePose::translating(current, old, motion);
        let local = |p| to_local(snap.position, snap.orientation, com, p);
        let decision = save_client_player_from_clipping(
            &pose,
            motion,
            &actor.bounding_box,
            actor.position,
            actor.motion,
            actor.max_up_step,
            false,
            0.,
            false,
            &mut 0,
            &mut |from, to| {
                let hit = ray_boxes(&self.list, local(from), local(to))?;
                Some(v_sub(
                    to_world(snap.position, snap.orientation, com, hit),
                    current,
                ))
            },
        );
        let Some(y) = decision.new_y else {
            return false;
        };
        let displacement = allowed([0., y - actor.position[1], 0.], &actor.bounding_box);
        actor.set_pos(v_add(actor.position, displacement));
        displacement != [0.; 3]
    }
}

fn inverse_rotation(q: Quat) -> Matrix3d {
    Matrix3d {
        m: Matrix3d::identity().m.map(|axis| quat_rotate(q, axis)),
    }
}

/// Motion is in blocks per game tick, as it is for the entity API. Limit the
/// correction/carry against terrain so the vessel can't push a rider through a wall.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Contact {
    Side,
    Support,
}

pub(crate) fn collide(
    hull: &Hull,
    snap: &VesselSnapshot,
    previous: (Vec3, Quat),
    actor: &mut EntityBody,
    allowed: &mut dyn FnMut(Vec3, &Aabb) -> Vec3,
) -> Option<Contact> {
    collide_at(
        hull,
        (snap.position, snap.orientation),
        snap.center_of_mass,
        previous,
        actor,
        allowed,
    )
}

mod rotor;
pub(crate) use rotor::collide_rotors;

fn collide_at(
    hull: &Hull,
    current: (Vec3, Quat),
    com: Vec3,
    previous: (Vec3, Quat),
    actor: &mut EntityBody,
    allowed: &mut dyn FnMut(Vec3, &Aabb) -> Vec3,
) -> Option<Contact> {
    if hull.list.is_empty() {
        return None;
    }
    let (position, orientation) = current;
    let rotation = inverse_rotation(orientation);
    let old_local = to_local(previous.0, previous.1, com, actor.position);
    let mut carry = v_sub(
        to_world(position, orientation, com, old_local),
        actor.position,
    );
    // Sample the old deck before testing the new pose. At 40 blocks/s a rider
    // can be standing on a block that has moved entirely beyond their feet.
    let mut carried = None;
    if v_dot(carry, carry) > 1e-12
        && actor.motion[1] <= 0.
        && hull
            .world_bounds(previous, com)
            .inflate(0.1)
            .intersects(&actor.bounding_box)
    {
        let up = quat_rotate_inv(previous.1, [0., 0.1, 0.]);
        let from = v_add(old_local, up);
        if ray_boxes(&hull.list, from, v_sub(old_local, up)).is_some_and(|hit| hit != from) {
            let moved = allowed(carry, &actor.bounding_box);
            actor.set_pos(v_add(actor.position, moved));
            if v_len(v_sub(moved, carry)) < 1e-6 {
                actor.on_ground = true;
                actor.fall_distance = 0.;
                carried = Some(Contact::Support);
            } else if v_dot(moved, moved) > 0. {
                carried = Some(Contact::Side);
            }
            carry = [0.; 3];
        }
    }
    if !hull
        .world_bounds(current, com)
        .inflate(0.5)
        .intersects(&actor.bounding_box.expand_towards(actor.motion))
    {
        return carried;
    }
    let mut obb = OrientedBB::from_aabb(&actor.bounding_box.inflate(1e-7));
    obb.center = to_local(position, orientation, com, obb.center);
    obb.rotation = rotation;
    let relative = v_sub(actor.motion, carry);
    let hit = collide_many(
        &hull.list,
        &mut CollisionList::new(),
        &obb,
        rotation.transform(relative),
        actor.max_up_step,
        rotation.m[1][1] > 1. - 1e-8,
    );
    let correction = rotation.transform_transposed(hit.collision_response);
    let normal = rotation.transform_transposed(hit.normal);
    let depth = v_len(correction);
    if depth < 1e-12 && hit.temporal_response >= 1. {
        return carried;
    }
    let normal = if depth > 1e-8 {
        v_scale(correction, 1. / depth)
    } else if v_len(normal) > 1e-12 {
        v_scale(normal, 1. / v_len(normal))
    } else {
        return carried;
    };
    let inward = v_dot(relative, normal);
    if inward < 0. {
        let fraction = if depth > 1e-8 {
            1.
        } else {
            1. - hit.temporal_response
        };
        actor.motion = v_sub(actor.motion, v_scale(normal, inward * fraction));
    }
    let mut displacement = correction;
    let support = normal[1] > 0.55 && inward <= 1e-5;
    if support {
        actor.on_ground = true;
        actor.fall_distance = 0.;
        // Vertical lift is already included in depenetration. Carry the feet
        // horizontally (including motion around the vessel's pivot).
        displacement = v_add(displacement, [carry[0], 0., carry[2]]);
        if actor.is_item {
            actor.motion[0] *= 0.5;
            actor.motion[2] *= 0.5;
        }
    }
    let moved = allowed(displacement, &actor.bounding_box);
    actor.set_pos(v_add(actor.position, moved));
    Some(if support {
        Contact::Support
    } else {
        Contact::Side
    })
}

#[allow(dead_code)]
pub(crate) fn server_pass(
    host: &mut dyn ServerHost,
    level: LevelRef,
    snap: &VesselSnapshot,
    previous: (Vec3, Quat),
) {
    let hull = Hull::new(snap);
    server_pass_with_hull(host, level, &hull, snap, previous, &[], &[]);
}

pub(crate) fn server_pass_with_hull(
    host: &mut dyn ServerHost,
    level: LevelRef,
    hull: &Hull,
    snap: &VesselSnapshot,
    previous: (Vec3, Quat),
    rotor_angles: &[(Pos, f32, f32)],
    gyro_axes: &[(Pos, Vec3)],
) {
    if hull.list.is_empty() && !hull.has_rotors() {
        return;
    }
    let current = hull.world_bounds((snap.position, snap.orientation), snap.center_of_mass);
    let old = hull.world_bounds(previous, snap.center_of_mass);
    let area = Aabb::new(
        [0, 1, 2].map(|i| current.min[i].min(old.min[i])),
        [0, 1, 2].map(|i| current.max[i].max(old.max[i])),
    )
    .inflate(2.);
    let Some(entities) = level.entities_in(&*host, area.min, area.max) else {
        return;
    };
    for entity in entities {
        let Some(kind) = entity.kind(&*host) else {
            continue;
        };
        let facts = entity_facts(&kind.id(&*host));
        let mut flags = facts.collide;
        flags.no_physics = entity.no_physics(&*host).unwrap_or(false);
        flags.has_vehicle = entity.vehicle(&*host).is_some();
        if facts.is_player || !can_collide_with(&flags, false) {
            continue;
        }
        let Some([min, max]) = entity.bounding_box(&*host) else {
            continue;
        };
        let Some(position) = entity.position(&*host) else {
            continue;
        };
        let mut actor = EntityBody::new(position, 0., 0.);
        actor.bounding_box = Aabb::new(min, max);
        actor.motion = entity.velocity(&*host).unwrap_or_default();
        actor.is_item = facts.is_item;
        actor.max_up_step = if host.living(entity).is_some() {
            0.6
        } else {
            0.
        };
        let mut clip = |motion: Vec3, bb: &Aabb| {
            let area = bb.expand_towards(motion).inflate(0.001);
            let [x, y, z] = area.min;
            let [u, v, w] = area.max;
            let boxes = level
                .collision_boxes(&*host, [x, y, z, u, v, w])
                .unwrap_or_default();
            let boxes: Vec<_> = boxes
                .iter()
                .map(|b| Aabb::new([b[0], b[1], b[2]], [b[3], b[4], b[5]]))
                .collect();
            collide_bounding_box(motion, bb, &boxes)
        };
        let contact = collide(hull, snap, previous, &mut actor, &mut clip);
        let rotor = collide_rotors(
            hull,
            snap,
            |_, pos| {
                let (angle, rpm) = rotor_angles
                    .binary_search_by_key(&pos, |(p, _, _)| *p)
                    .map_or((snap.propeller_angle, 0.), |i| {
                        (rotor_angles[i].1, rotor_angles[i].2)
                    });
                (angle, rpm, gyro::lookup(gyro_axes, pos))
            },
            &mut actor,
            &mut clip,
        );
        if contact.is_some() || rotor {
            if v_len(v_sub(actor.position, position)) > 1e-6 {
                entity.teleport_to(host, actor.position, None);
            }
            entity.set_velocity(host, actor.motion);
            if actor.on_ground {
                entity.reset_fall_distance(host);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::snapshot_from;
    use aeronautics_physics::{BlockCell, Facing, RigidContraption, StepTelemetry};

    #[test]
    fn borehead_rest_pose_does_not_make_a_ghost_deck() {
        use aeronautics_physics::aero::borehead::{BEARING, WHEEL};
        let mut body = RigidContraption::from_blocks(
            1,
            [0.; 3],
            vec![
                BlockCell::new([0; 3], BEARING, Facing::South),
                BlockCell::new([0, 0, 1], WHEEL, Facing::South),
                BlockCell::new([2, 0, 1], WHEEL, Facing::South),
                BlockCell::new([0, 0, -1], "minecraft:barrel", Facing::Up),
            ],
        );
        let hull = |body: &RigidContraption| {
            Hull::new(&snapshot_from(
                body,
                "minecraft:overworld",
                None,
                StepTelemetry::default(),
            ))
        };
        let active = hull(&body);
        assert!(!active.has_rotors());
        assert_eq!(active.list.len(), 3);
        assert!(ray_boxes(&active.list, [0.5, 2., 1.5], [0.5, -1., 1.5]).is_none());
        assert!(ray_boxes(&active.list, [2.5, 2., 1.5], [2.5, -1., 1.5]).is_some());
        body.blocks.pop();
        let loose = hull(&body);
        assert!(ray_boxes(&loose.list, [0.5, 2., 1.5], [0.5, -1., 1.5]).is_some());
    }

    #[test]
    fn knot_friction_cannot_slide_through_a_corner_on_a_large_deck() {
        let mut blocks: Vec<_> = (-8..=0)
            .flat_map(|x| {
                (-4..=4).map(move |z| BlockCell::new([x, -1, z], "minecraft:stone", Facing::Up))
            })
            .collect();
        blocks.push(BlockCell::new([0, 0, 0], "minecraft:stone", Facing::Up));
        let body = RigidContraption::from_blocks(1, [0.; 3], blocks);
        let snap = snapshot_from(&body, "minecraft:overworld", None, StepTelemetry::default());
        let hull = Hull::new(&snap);
        let mut scratch = Vec::new();
        let contact = hull
            .clip_knot([-0.5, 0.17, 0.1], [0.5, -0.1, 1.3], 0.125, &mut scratch)
            .unwrap();
        assert_eq!(contact[0], -0.125);
        assert_eq!(contact[1], 0.125);
        assert!((contact[2] - 1.06).abs() < 1e-9);
        // The knot overlaps the neighbouring bin at x = -4, even though
        // its centre lies in the other bin. A fast fall takes the long path.
        for height in [0.4, 30.] {
            let at = hull
                .clip_knot([-4.05, height, 0.5], [-4.05, -1., 0.5], 0.125, &mut scratch)
                .unwrap();
            assert_eq!(at[1], 0.125);
            assert_eq!(scratch.len(), 2);
        }
    }

    #[test]
    fn rotating_tip_contacts_entities_only_at_the_current_angle() {
        let mut blocks = vec![BlockCell::new(
            [0; 3],
            "aeronautics:propeller_bearing",
            Facing::Up,
        )];
        for x in 0..3 {
            let mut b = BlockCell::new([x, 1, 0], "simulated:white_symmetric_sail", Facing::Up);
            b.shape = Some(vec![[0., 0.375, 0., 1., 0.625, 1.]]);
            blocks.push(b);
        }
        let body = RigidContraption::from_blocks(1, [0., 40., 0.], blocks);
        let snap = snapshot_from(&body, "minecraft:overworld", None, StepTelemetry::default());
        let hull = Hull::new(&snap);
        assert!(hull.has_rotors());
        assert_eq!(hull.list.len(), 1);
        let test = |point, angle| {
            let mut actor = EntityBody::new(point, 0.25, 0.25);
            actor.motion = [0., -0.2, 0.];
            collide_rotors(
                &hull,
                &snap,
                |_, _| (angle, 0., None),
                &mut actor,
                &mut |m, _| m,
            )
        };
        let tip = [2.5, 41.58, 0.5];
        let quarter = std::f32::consts::FRAC_PI_2;
        assert!(test(tip, 0.));
        assert!(!test(tip, quarter));
        assert!(test([0.5, 41.58, -1.5], quarter));
        assert!(!test([0.5, 42.1, -1.5], quarter));
    }

    #[test]
    fn rotated_slab_collides_at_the_side_and_underside_but_leaves_the_gap_open() {
        let mut block = BlockCell::new([2, 0, 0], "minecraft:stone_slab", Facing::North);
        block.shape = Some(vec![[0., 0., 0., 1., 0.5, 1.]]);
        let mut body = RigidContraption::from_blocks(1, [0., 40., 0.], vec![block]);
        body.orientation =
            aeronautics_physics::math::quat_from_euler(std::f64::consts::FRAC_PI_2, 0., 0.);
        let snap = snapshot_from(&body, "minecraft:overworld", None, StepTelemetry::default());
        let hull = Hull::new(&snap);
        let check = |actor: &mut EntityBody| {
            collide(
                &hull,
                &snap,
                (body.position, body.orientation),
                actor,
                &mut |m, _| m,
            )
        };
        let mut side = EntityBody::new([2.94, 40.1, 0.5], 0.25, 0.25);
        side.motion = [-0.2, 0., 0.];
        let mut walker = side.clone();
        assert!(check(&mut walker).is_some());
        assert!(walker.on_ground && (walker.position[1] - 40.5).abs() < 0.001);
        // A dropped item at the same face cannot step onto the slab.
        side.is_item = true;
        side.max_up_step = 0.;
        assert!(check(&mut side).is_some());
        assert!(
            side.position[0] >= 3.125 && side.motion[0].abs() < 1e-7,
            "position {:?}, motion {:?}",
            side.position,
            side.motion
        );
        let mut below = EntityBody::new([2.5, 39.8, 0.5], 0.25, 0.25);
        below.motion = [0., 0.2, 0.];
        assert!(check(&mut below).is_some());
        assert!(
            below.position[1] <= 39.75 && below.motion[1].abs() < 1e-7,
            "position {:?}, motion {:?}",
            below.position,
            below.motion
        );
        assert!(!below.on_ground);
        let mut above = EntityBody::new([2.5, 40.6, 0.5], 0.25, 0.25);
        assert!(check(&mut above).is_none());
    }
}
