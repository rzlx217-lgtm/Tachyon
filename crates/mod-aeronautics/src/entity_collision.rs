//! Create's continuous OBB collider, with the vessel's full rotation about its centre of mass.
use crate::net::VesselSnapshot;
use crate::solid::{to_local, to_world};
use aeronautics_physics::math::{
    Quat, Vec3, quat_rotate, quat_rotate_inv, v_add, v_dot, v_len, v_scale, v_sub,
};
use create_kinetics::rules::collider::{
    EntityBody, StructurePose, can_collide_with, save_client_player_from_clipping,
};
use create_kinetics::rules::collider_obb::{
    Aabb, CollisionList, Matrix3d, OrientedBB, collide_many,
};
use create_kinetics::rules::solid::{collide_bounding_box, entity_facts, ray_boxes};
use mod_api::{LevelRef, ServerHost};

#[derive(Debug)]
pub(crate) struct Hull {
    list: CollisionList,
    bounds: Aabb,
}

impl Hull {
    pub fn new(snap: &VesselSnapshot) -> Self {
        let mut list = CollisionList::new();
        let mut bounds = Aabb::new([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for block in &snap.blocks {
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
        Self { list, bounds }
    }

    pub(crate) fn world_bounds(&self, (position, orientation): (Vec3, Quat), com: Vec3) -> Aabb {
        let c = to_world(position, orientation, com, self.bounds.center());
        let half = v_scale(v_sub(self.bounds.max, self.bounds.min), 0.5);
        let axes = inverse_rotation(orientation).m;
        let extent = [0, 1, 2].map(|i| (0..3).map(|j| axes[j][i].abs() * half[j]).sum());
        Aabb::new(v_sub(c, extent), v_add(c, extent))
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
    if hull.list.is_empty() {
        return None;
    }
    let current = (snap.position, snap.orientation);
    let com = snap.center_of_mass;
    let rotation = inverse_rotation(snap.orientation);
    let old_local = to_local(previous.0, previous.1, com, actor.position);
    let mut carry = v_sub(
        to_world(snap.position, snap.orientation, com, old_local),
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
    obb.center = to_local(snap.position, snap.orientation, com, obb.center);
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
    server_pass_with_hull(host, level, &hull, snap, previous);
}

pub(crate) fn server_pass_with_hull(
    host: &mut dyn ServerHost,
    level: LevelRef,
    hull: &Hull,
    snap: &VesselSnapshot,
    previous: (Vec3, Quat),
) {
    if hull.list.is_empty() {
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
        if collide(&hull, snap, previous, &mut actor, &mut |motion, bb| {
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
        })
        .is_some()
        {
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
