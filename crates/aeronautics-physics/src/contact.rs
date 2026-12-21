//! Separating-axis tests between a rotated block and a world-aligned box.
#![cfg_attr(not(test), allow(dead_code))]
use crate::RigidContraption;
use crate::mass::BlockCell;
use crate::math::{
    Pos, Quat, Vec3, quat_conj, quat_mul, quat_rotate, quat_rotate_inv, v_add, v_cross, v_dot,
    v_len, v_scale, v_sub,
};
use std::collections::HashMap;

const BASIS: [Vec3; 3] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];

pub struct BoxFrame {
    axes: [Vec3; 3],
    // Block basis, world basis, and the non-degenerate edge cross products.
    tests: Vec<(Vec3, Vec3)>,
}

impl BoxFrame {
    pub fn new(orientation: Quat) -> Self {
        let axes = BASIS.map(|v| quat_rotate(orientation, v));
        let mut tests: Vec<(Vec3, Vec3)> = Vec::with_capacity(15);
        for axis in BASIS
            .into_iter()
            .chain(axes)
            .chain(axes.into_iter().flat_map(|a| BASIS.map(|b| v_cross(a, b))))
        {
            let length = v_len(axis);
            if length < 1e-8 {
                continue;
            }
            let n = v_scale(axis, 1.0 / length);
            if tests
                .iter()
                .any(|(old, _)| v_dot(*old, n).abs() > 1.0 - 1e-10)
            {
                continue;
            }
            tests.push((n, axes.map(|v| v_dot(v, n).abs())));
        }
        Self { axes, tests }
    }

    pub fn extent(&self, half: Vec3) -> Vec3 {
        [0, 1, 2].map(|i| (0..3).map(|j| self.axes[j][i].abs() * half[j]).sum())
    }

    /// Outward normal (from the fixed box toward the rotated one) and penetration.
    pub fn contact(&self, delta: Vec3, half: Vec3, fixed_half: Vec3) -> Option<(Vec3, f64)> {
        let mut best = ([0.; 3], f64::INFINITY);
        for &(n, projections) in &self.tests {
            let distance = v_dot(delta, n);
            let overlap =
                v_dot(projections, half) + v_dot(n.map(f64::abs), fixed_half) - distance.abs();
            if overlap <= 0. {
                return None;
            }
            if overlap < best.1 {
                best = (v_scale(n, if distance < 0. { -1. } else { 1. }), overlap);
            }
        }
        Some(best)
    }
}

fn arm_local(body: &RigidContraption, point: Vec3) -> Vec3 {
    v_sub(body.world_to_local(point), body.mass.center_of_mass)
}

fn contact_velocity(body: &RigidContraption, point: Vec3) -> Vec3 {
    v_add(
        body.velocity,
        quat_rotate(
            body.orientation,
            v_cross(body.angular_velocity, arm_local(body, point)),
        ),
    )
}

fn inverse_mass(body: &RigidContraption, point: Vec3, direction: Vec3) -> f64 {
    let torque = v_cross(
        arm_local(body, point),
        quat_rotate_inv(body.orientation, direction),
    );
    1. / body.mass.total_mass
        + (0..3)
            .map(|i| torque[i].powi(2) / body.mass.inertia_diag[i])
            .sum::<f64>()
}

fn apply_impulse(body: &mut RigidContraption, point: Vec3, impulse: Vec3) {
    body.velocity = v_add(body.velocity, v_scale(impulse, 1. / body.mass.total_mass));
    let torque = v_cross(
        arm_local(body, point),
        quat_rotate_inv(body.orientation, impulse),
    );
    for (i, t) in torque.into_iter().enumerate() {
        body.angular_velocity[i] += t / body.mass.inertia_diag[i];
    }
}

fn center_half(offset: Pos, b: [f64; 6]) -> (Vec3, Vec3) {
    (
        [0, 1, 2].map(|i| f64::from(offset[i]) + (b[i] + b[i + 3]) * 0.5),
        [0, 1, 2].map(|i| (b[i + 3] - b[i]) * 0.5),
    )
}

const CUBE: [[f32; 6]; 1] = [[0., 0., 0., 1., 1., 1.]];

fn boxes(cell: &BlockCell) -> impl Iterator<Item = (Vec3, Vec3)> + '_ {
    cell.shape
        .as_deref()
        .unwrap_or(&CUBE)
        .iter()
        .map(|b| center_half(cell.local, b.map(f64::from)))
}

fn for_each_surface_box(body: &RigidContraption, mut f: impl FnMut(Vec3, Vec3)) {
    if body.surface_indices.is_empty() {
        for cell in &body.blocks {
            for (center, half) in boxes(cell) {
                f(center, half);
            }
        }
    } else {
        for &idx in &body.surface_indices {
            if let Some(cell) = body.blocks.get(idx) {
                for (center, half) in boxes(cell) {
                    f(center, half);
                }
            }
        }
    }
}

fn support_point(
    center: Vec3,
    axes: &[Vec3; 3],
    half: Vec3,
    n: Vec3,
    fixed: Vec3,
    fixed_half: Vec3,
) -> Vec3 {
    let mut pt = center;
    for j in 0..3 {
        let d = v_dot(axes[j], n);
        if d > 1e-6 {
            pt = v_sub(pt, v_scale(axes[j], half[j]));
        } else if d < -1e-6 {
            pt = v_add(pt, v_scale(axes[j], half[j]));
        }
    }
    [0, 1, 2].map(|i| pt[i].clamp(fixed[i] - fixed_half[i], fixed[i] + fixed_half[i]))
}

fn accumulate_push(pos: &mut Vec3, neg: &mut Vec3, normal: Vec3, depth: f64) {
    for i in 0..3 {
        let p = normal[i] * depth;
        if p > 0.0 {
            pos[i] = pos[i].max(p);
        } else if p < 0.0 {
            neg[i] = neg[i].min(p);
        }
    }
}

pub(crate) fn resolve_terrain<S: AsRef<[[f64; 6]]>>(
    body: &mut RigidContraption,
    shapes: &impl Fn(Pos) -> S,
) -> bool {
    struct Contact {
        point: Vec3,
        normal: Vec3,
        depth: f64,
        effective_mass: f64,
        normal_impulse: f64,
    }
    let frame = BoxFrame::new(body.orientation);
    let mut contacts = Vec::new();
    for_each_surface_box(body, |local, half| {
        let extent = frame.extent(half);
        let center = body.local_to_world(local);
        let low = v_sub(center, extent).map(|v| v.floor() as i32);
        let high = v_add(center, extent).map(|v| v.ceil() as i32);
        // Walls and fences extend half a block above their owner cell.
        for y in low[1].saturating_sub(1)..high[1] {
            for x in low[0]..high[0] {
                for z in low[2]..high[2] {
                    for b in shapes([x, y, z]).as_ref() {
                        let (obstacle, fixed_half) = center_half([x, y, z], *b);
                        if let Some((n, depth)) =
                            frame.contact(v_sub(center, obstacle), half, fixed_half)
                        {
                            let point =
                                support_point(center, &frame.axes, half, n, obstacle, fixed_half);
                            contacts.push(Contact {
                                point,
                                normal: n,
                                depth,
                                effective_mass: 1. / inverse_mass(body, point, n),
                                normal_impulse: 0.,
                            });
                        }
                    }
                }
            }
        }
    });
    // Resolve every contact from the same pose. Moving the hull on the first
    // hit would erase the other supports and make a level parked craft roll.
    for _ in 0..6 {
        let mut largest_change: f64 = 0.;
        for c in &mut contacts {
            let vn = v_dot(contact_velocity(body, c.point), c.normal);
            let next = (c.normal_impulse - vn * c.effective_mass).max(0.);
            let change = next - c.normal_impulse;
            c.normal_impulse = next;
            if change != 0. {
                apply_impulse(body, c.point, v_scale(c.normal, change));
                largest_change = largest_change.max(change.abs());
            }
        }
        if largest_change < 1e-8 {
            break;
        }
    }

    let mut pos_push = [0.; 3];
    let mut neg_push = [0.; 3];
    let mut grounded = false;
    for c in contacts {
        let v = contact_velocity(body, c.point);
        let tangent = v_sub(v, v_scale(c.normal, v_dot(v, c.normal)));
        let speed = v_len(tangent);
        if speed > 1e-8 && c.normal_impulse > 0. {
            let direction = v_scale(tangent, 1. / speed);
            let friction =
                (speed / inverse_mass(body, c.point, direction)).min(0.5 * c.normal_impulse);
            apply_impulse(body, c.point, v_scale(direction, -friction));
        }
        accumulate_push(&mut pos_push, &mut neg_push, c.normal, c.depth);
        grounded |= c.normal[1] > 0.5;
    }
    body.position = v_add(body.position, v_add(pos_push, neg_push));
    grounded
}

/// Broad phase in world space; the per-block test runs in B's local frame,
/// where B is axis-aligned and A has the relative rotation of the two vessels.
pub fn resolve_pair(a: &mut RigidContraption, b: &mut RigidContraption) -> bool {
    struct PairContact {
        point: Vec3,
        normal: Vec3,
        depth: f64,
        effective_mass: f64,
        normal_impulse: f64,
    }
    let bounds = |body: &RigidContraption| {
        let lo = body.mass.bounds_min;
        let hi = body.mass.bounds_max;
        let center = body.local_to_world(v_scale(v_add(lo, hi), 0.5));
        let axes = BASIS.map(|v| quat_rotate(body.orientation, v));
        let half = v_scale(v_sub(hi, lo), 0.5);
        let extent: Vec3 =
            [0, 1, 2].map(|i| (0..3).map(|j| axes[j][i].abs() * (half[j] + 1.)).sum());
        (center, extent)
    };
    let (ca, ea) = bounds(a);
    let (cb, eb) = bounds(b);
    if (0..3).any(|i| (ca[i] - cb[i]).abs() >= ea[i] + eb[i]) {
        return false;
    }
    let grid: HashMap<_, _> = if b.surface_indices.is_empty() {
        b.blocks.iter().map(|c| (c.local, c)).collect()
    } else {
        b.surface_indices
            .iter()
            .filter_map(|&idx| b.blocks.get(idx).map(|c| (c.local, c)))
            .collect()
    };
    let frame = BoxFrame::new(quat_mul(quat_conj(b.orientation), a.orientation));
    let mut contacts = Vec::new();
    for_each_surface_box(a, |center, half| {
        let center = b.world_to_local(a.local_to_world(center));
        let extent = frame.extent(half);
        // Include neighbouring owners for shapes extending beyond their block, e.g. fences.
        let lo = v_sub(center, extent).map(|n| n.floor() as i32 - 1);
        let hi = v_add(center, extent).map(|n| n.ceil() as i32 + 1);
        for x in lo[0]..hi[0] {
            for y in lo[1]..hi[1] {
                for z in lo[2]..hi[2] {
                    let Some(cell) = grid.get(&[x, y, z]) else {
                        continue;
                    };
                    for (fixed, radius) in boxes(cell) {
                        if let Some((n, depth)) = frame.contact(v_sub(center, fixed), half, radius)
                        {
                            let normal = quat_rotate(b.orientation, n);
                            let local_pt =
                                support_point(center, &frame.axes, half, n, fixed, radius);
                            let point = b.local_to_world(local_pt);
                            let eff = 1.
                                / (inverse_mass(a, point, normal) + inverse_mass(b, point, normal));
                            contacts.push(PairContact {
                                point,
                                normal,
                                depth,
                                effective_mass: eff,
                                normal_impulse: 0.,
                            });
                        }
                    }
                }
            }
        }
    });
    if contacts.is_empty() {
        return false;
    }
    for _ in 0..6 {
        let mut largest_change: f64 = 0.;
        for c in &mut contacts {
            let rel_v = v_sub(contact_velocity(a, c.point), contact_velocity(b, c.point));
            let vn = v_dot(rel_v, c.normal);
            let next = (c.normal_impulse - vn * c.effective_mass).max(0.);
            let change = next - c.normal_impulse;
            c.normal_impulse = next;
            if change != 0. {
                let imp = v_scale(c.normal, change);
                apply_impulse(a, c.point, imp);
                apply_impulse(b, c.point, v_scale(imp, -1.));
                largest_change = largest_change.max(change.abs());
            }
        }
        if largest_change < 1e-8 {
            break;
        }
    }
    let mut pos_push = [0.; 3];
    let mut neg_push = [0.; 3];
    for c in contacts {
        let rel_v = v_sub(contact_velocity(a, c.point), contact_velocity(b, c.point));
        let tangent = v_sub(rel_v, v_scale(c.normal, v_dot(rel_v, c.normal)));
        let speed = v_len(tangent);
        if speed > 1e-8 && c.normal_impulse > 0. {
            let dir = v_scale(tangent, 1. / speed);
            let tangent_mass = 1. / (inverse_mass(a, c.point, dir) + inverse_mass(b, c.point, dir));
            let friction = (speed * tangent_mass).min(0.5 * c.normal_impulse);
            let imp = v_scale(dir, -friction);
            apply_impulse(a, c.point, imp);
            apply_impulse(b, c.point, v_scale(imp, -1.));
        }
        accumulate_push(&mut pos_push, &mut neg_push, c.normal, c.depth);
        a.grounded |= c.normal[1] > 0.55;
        b.grounded |= c.normal[1] < -0.55;
    }
    let correction = v_add(pos_push, neg_push);
    let share = b.mass.total_mass / (a.mass.total_mass + b.mass.total_mass);
    a.position = v_add(a.position, v_scale(correction, share));
    b.position = v_sub(b.position, v_scale(correction, 1. - share));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Facing, PilotInput};

    fn block_at(x: f64, y: f64) -> RigidContraption {
        let block = BlockCell::new([0; 3], "minecraft:iron_block", Facing::North);
        RigidContraption::from_blocks(1, [x, y, 0.], vec![block])
    }

    #[test]
    fn parked_hull_with_an_off_center_load_stays_on_its_footprint() {
        let mut body = RigidContraption::from_blocks(
            1,
            [0., 1., 0.],
            vec![
                BlockCell::new([0, 0, 0], "minecraft:oak_planks", Facing::North),
                BlockCell::new([1, 0, 0], "minecraft:chest", Facing::North),
                BlockCell::new([2, 0, 0], "minecraft:iron_block", Facing::North),
            ],
        );
        for _ in 0..200 {
            body.step(0.05, PilotInput::default(), |p| p[1] <= 0);
            assert!(
                v_len(v_sub(body.position, [0., 1., 0.])) < 0.02,
                "{:?}",
                body.position
            );
        }
    }

    #[test]
    fn partial_terrain_supports_the_actual_hull_at_the_shape_top() {
        for top in [0.5, 1.5] {
            let mut body = block_at(0., 2.5);
            body.blocks[0].shape = Some(vec![[0., 0.5, 0., 1., 1., 1.]]);
            let floor = [[0., 0., 0., 1., top, 1.]];
            for _ in 0..80 {
                body.step_with_shapes(0.05, PilotInput::default(), |pos| {
                    if pos == [0; 3] { &floor[..] } else { &[] }
                });
            }
            assert!(body.grounded);
            assert!(
                (body.position[1] + 0.5 - top).abs() < 1e-6,
                "{top}: {:?}",
                body.position
            );
        }
    }

    #[test]
    fn two_vessels_exchange_momentum_only_when_their_shapes_intersect() {
        let mut a = block_at(0., 4.5);
        let mut b = block_at(0.9, 4.);
        b.blocks[0].shape = Some(vec![[0., 0., 0., 1., 0.5, 1.]]);
        a.velocity[0] = 12.;
        b.velocity[0] = -4.;
        assert!(!resolve_pair(&mut a, &mut b));
        a.position[1] = 4.;
        assert!(resolve_pair(&mut a, &mut b));
        assert!(a.velocity[0] < 12. && b.velocity[0] > -4.);
        assert!((a.velocity[0] + b.velocity[0] - 8.).abs() < 1e-8);
        assert!(b.position[0] - a.position[0] >= 1. - 1e-8);
    }

    #[test]
    fn hull_between_parallel_walls_does_not_oscillate_or_overpush() {
        let mut hull = RigidContraption::from_blocks(
            1,
            [0.0, 5.0, 0.0],
            vec![BlockCell::new([0, 0, 0], "minecraft:stone", Facing::North)],
        );
        // Slightly overlapping both side walls at x = -1 and x = 1.
        let walls = |p: Pos| -> &[[f64; 6]] {
            if p == [-1, 5, 0] {
                &[[0.0, 0.0, 0.0, 1.04, 1.0, 1.0]]
            } else if p == [1, 5, 0] {
                &[[-0.04, 0.0, 0.0, 1.0, 1.0, 1.0]]
            } else {
                &[]
            }
        };
        assert!(resolve_terrain(&mut hull, &walls) || hull.position[0].abs() < 1e-9);
        assert!(
            hull.position[0].abs() < 1e-9,
            "opposing equal wall contacts should stay centered, got {:?}",
            hull.position
        );
    }

    #[test]
    fn vessel_parked_on_another_vessel_deck_stays_flat() {
        let mut deck_blocks = Vec::new();
        for x in -2..=2 {
            for z in -2..=2 {
                deck_blocks.push(BlockCell::new(
                    [x, 0, z],
                    "minecraft:iron_block",
                    Facing::North,
                ));
            }
        }
        let mut carrier = RigidContraption::from_blocks(1, [0.0, 64.0, 0.0], deck_blocks);
        let mut craft_blocks = Vec::new();
        for x in -1..=1 {
            for z in -1..=1 {
                craft_blocks.push(BlockCell::new(
                    [x, 0, z],
                    "minecraft:oak_planks",
                    Facing::North,
                ));
            }
        }
        let mut craft = RigidContraption::from_blocks(2, [0.0, 65.05, 0.0], craft_blocks);
        let floor = |p: Pos| p[1] <= 63;
        for _ in 0..40 {
            carrier.step(0.05, PilotInput::default(), floor);
            craft.step(0.05, PilotInput::default(), floor);
            resolve_pair(&mut craft, &mut carrier);
            resolve_terrain(&mut carrier, &|p: Pos| -> &[[f64; 6]] {
                if floor(p) {
                    &[[0., 0., 0., 1., 1., 1.]]
                } else {
                    &[]
                }
            });
        }
        assert!(craft.grounded);
        let (_, pitch, roll) = crate::math::quat_to_yaw_pitch_roll(craft.orientation);
        assert!(
            pitch.abs() < 0.5 && roll.abs() < 0.5,
            "parked craft on carrier deck tilted: pitch={pitch}, roll={roll}"
        );
        assert!(
            (craft.position[1] - 65.0).abs() < 0.15,
            "parked craft drifted off deck: y={}",
            craft.position[1]
        );
    }
}
