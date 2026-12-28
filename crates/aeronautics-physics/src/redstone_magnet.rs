//! Redstone-powered dipoles on separate vessels and stationary world anchors.

use crate::body::RigidContraption;
use crate::math::{
    Pos, Vec3, quat_rotate, quat_rotate_inv, v_add, v_cross, v_dot, v_len, v_norm, v_scale, v_sub,
};

pub const BLOCK_ID: &str = "simulated:redstone_magnet";
const RANGE: f64 = 8.0;
const MIN_SEPARATION: f64 = 0.25;
const FIELD_STRENGTH: f64 = 1000.0;
const MAX_LINEAR_ACCELERATION: f64 = 500.0;
const MAX_ANGULAR_ACCELERATION: f64 = 50.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Magnet {
    pub position: Vec3,
    pub axis: Vec3,
    pub signal: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PairInteraction {
    /// Force applied to the first magnet's vessel.
    pub force_first: Vec3,
    /// Dipole torque on the first magnet, excluding the force's lever arm.
    pub torque_first: Vec3,
    /// Dipole torque on the second magnet, excluding the force's lever arm.
    pub torque_second: Vec3,
}

/// Computes the reference dipole force and torque for an in-range powered pair.
///
/// The moment magnitude follows the redstone signal and the default field setting,
/// `sqrt(1000) * signal / 15`. A pair at or beyond eight blocks has no interaction.
pub fn pair_interaction(first: Magnet, second: Magnet) -> Option<PairInteraction> {
    let first_signal = first.signal.min(15);
    let second_signal = second.signal.min(15);
    if first_signal == 0 || second_signal == 0 {
        return None;
    }

    let r = v_sub(first.position, second.position);
    let r2 = v_dot(r, r);
    if !r2.is_finite() || r2 < MIN_SEPARATION * MIN_SEPARATION || r2 >= RANGE * RANGE {
        return None;
    }
    let distance = r2.sqrt();
    let moment_scale = FIELD_STRENGTH.sqrt() / 15.0;
    let m1 = v_scale(v_norm(first.axis), moment_scale * f64::from(first_signal));
    let m2 = v_scale(v_norm(second.axis), moment_scale * f64::from(second_signal));
    if v_len(m1) == 0.0 || v_len(m2) == 0.0 {
        return None;
    }

    let m1_r = v_dot(m1, r);
    let m2_r = v_dot(m2, r);
    let m1_m2 = v_dot(m1, m2);
    let numerator = v_add(
        v_add(v_scale(m2, m1_r), v_scale(m1, m2_r)),
        v_sub(v_scale(r, m1_m2), v_scale(r, 5.0 * m1_r * m2_r / r2)),
    );
    let force_distance_scale = if distance < 1.0 { 1.0 } else { 1.0 / (r2 * r2) };
    let force_first = v_scale(numerator, 0.5 * force_distance_scale);

    let torque_distance_scale = if distance < 1.0 { 1.0 } else { 1.0 / r2 };
    let field_at_first = v_sub(v_scale(r, 3.0 * m2_r / r2), m2);
    let field_at_second = v_sub(v_scale(r, 3.0 * m1_r / r2), m1);
    let torque_first = v_scale(v_cross(m1, field_at_first), torque_distance_scale / 6.0);
    let torque_second = v_scale(v_cross(m2, field_at_second), torque_distance_scale / 6.0);
    [force_first, torque_first, torque_second]
        .iter()
        .all(|v| v.iter().all(|component| component.is_finite()))
        .then_some(PairInteraction {
            force_first,
            torque_first,
            torque_second,
        })
}

#[derive(Clone, Copy)]
struct Endpoint {
    body: usize,
    magnet: Magnet,
}

/// Accumulates bounded impulses from onboard pairs and stationary world magnets.
/// The terrain takes the reaction force of a stationary anchor.
///
/// The returned vectors are impulses, with angular impulses expressed in each vessel's
/// local frame as required by `VesselDrive`.
pub(crate) fn vessel_pair_impulses(
    bodies: &[&RigidContraption],
    stationary: &[Magnet],
    dt: f64,
) -> Vec<(Vec3, Vec3)> {
    let mut endpoints = Vec::new();
    for (body_index, body) in bodies.iter().enumerate() {
        for cell in &body.blocks {
            if cell.id != BLOCK_ID {
                continue;
            }
            let signal = body
                .onboard
                .signals
                .get(&cell.local)
                .copied()
                .unwrap_or_default()
                .min(15);
            if signal == 0 {
                continue;
            }
            let local = cell.local.map(|axis| f64::from(axis) + 0.5);
            endpoints.push(Endpoint {
                body: body_index,
                magnet: Magnet {
                    position: body.local_to_world(local),
                    axis: quat_rotate(body.orientation, cell.facing.unit()),
                    signal,
                },
            });
        }
    }

    let mut force_by_body = vec![[0.0; 3]; bodies.len()];
    let mut torque_by_body = vec![[0.0; 3]; bodies.len()];
    let mut buckets = std::collections::HashMap::<Pos, Vec<usize>>::new();
    // Only insert moving endpoints. Each hull pair is counted once and stationary
    // anchors never spend work interacting with one another.
    let moving = endpoints.iter().map(|e| (Some(e.body), e.magnet));
    let anchors = stationary.iter().map(|m| (None, *m));
    for (second_index, (second_body, second)) in moving.chain(anchors).enumerate() {
        if second.signal == 0
            || !second
                .position
                .iter()
                .all(|c| c.is_finite() && c.abs() <= 1e9)
        {
            continue;
        }
        let [bx, by, bz] = second.position.map(|value| (value / RANGE).floor() as i32);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(previous) = buckets.get(&[bx + dx, by + dy, bz + dz]) else {
                        continue;
                    };
                    for &first_index in previous {
                        let first = endpoints[first_index];
                        if Some(first.body) == second_body {
                            continue;
                        }
                        let Some(pair) = pair_interaction(first.magnet, second) else {
                            continue;
                        };
                        let first_body = bodies[first.body];
                        force_by_body[first.body] =
                            v_add(force_by_body[first.body], pair.force_first);

                        let first_center =
                            v_add(first_body.position, first_body.mass.center_of_mass);
                        let first_arm = v_sub(first.magnet.position, first_center);
                        let first_torque_world =
                            v_add(v_cross(first_arm, pair.force_first), pair.torque_first);
                        torque_by_body[first.body] = v_add(
                            torque_by_body[first.body],
                            quat_rotate_inv(first_body.orientation, first_torque_world),
                        );

                        let Some(index) = second_body else { continue };
                        let second_body = bodies[index];
                        let second_force = v_scale(pair.force_first, -1.0);
                        force_by_body[index] = v_add(force_by_body[index], second_force);
                        let second_center =
                            v_add(second_body.position, second_body.mass.center_of_mass);
                        let second_arm = v_sub(second.position, second_center);
                        let second_torque_world =
                            v_add(v_cross(second_arm, second_force), pair.torque_second);
                        torque_by_body[index] = v_add(
                            torque_by_body[index],
                            quat_rotate_inv(second_body.orientation, second_torque_world),
                        );
                    }
                }
            }
        }
        if second_body.is_some() {
            buckets.entry([bx, by, bz]).or_default().push(second_index);
        }
    }

    let mut scale: f64 = 1.0;
    for (index, body) in bodies.iter().enumerate() {
        let mass = body.mass.total_mass.max(10.0);
        let acceleration = v_len(force_by_body[index]) / mass;
        if acceleration > MAX_LINEAR_ACCELERATION {
            scale = scale.min(MAX_LINEAR_ACCELERATION / acceleration);
        }
        let angular_acceleration = v_len(body.mass.angular_response(torque_by_body[index]));
        if angular_acceleration > MAX_ANGULAR_ACCELERATION {
            scale = scale.min(MAX_ANGULAR_ACCELERATION / angular_acceleration);
        }
    }
    let dt = dt.clamp(0.001, 0.1);
    force_by_body
        .into_iter()
        .zip(torque_by_body)
        .map(|(force, torque)| (v_scale(force, dt * scale), v_scale(torque, dt * scale)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Facing;

    fn magnet(x: f64, facing: Facing, signal: u8) -> Magnet {
        Magnet {
            position: [x, 0.0, 0.0],
            axis: facing.unit(),
            signal,
        }
    }

    #[test]
    fn parallel_dipoles_pull_with_signal_scaled_inverse_cube_force() {
        let full = pair_interaction(magnet(0.0, Facing::East, 15), magnet(3.0, Facing::East, 15))
            .expect("powered pair in range");
        assert!((full.force_first[0] - 1000.0 / 27.0).abs() < 1e-10);
        assert!(full.force_first[1].abs() < 1e-10);
        assert!(full.force_first[2].abs() < 1e-10);
        assert!(full.torque_first.iter().all(|value| value.abs() < 1e-10));

        let analog = pair_interaction(magnet(0.0, Facing::East, 15), magnet(3.0, Facing::East, 7))
            .expect("analog-powered pair in range");
        assert!((analog.force_first[0] / full.force_first[0] - 7.0 / 15.0).abs() < 1e-12);
    }

    #[test]
    fn reference_distance_scales_saturate_below_one_and_fall_off_above_one() {
        let force_at_one =
            pair_interaction(magnet(0.0, Facing::East, 15), magnet(1.0, Facing::East, 15))
                .expect("powered pair at one block");
        let force_at_half =
            pair_interaction(magnet(0.0, Facing::East, 15), magnet(0.5, Facing::East, 15))
                .expect("powered pair above the separation floor");
        assert!((force_at_half.force_first[0] / force_at_one.force_first[0] - 0.5).abs() < 1e-12);

        let torque_at = |distance| {
            pair_interaction(
                magnet(0.0, Facing::Up, 15),
                magnet(distance, Facing::North, 15),
            )
            .expect("non-collinear powered pair")
            .torque_first
            .iter()
            .map(|component| component * component)
            .sum::<f64>()
            .sqrt()
        };
        let at_one = torque_at(1.0);
        let at_two = torque_at(2.0);
        let at_half = torque_at(0.5);
        assert!((at_two / at_one - 0.25).abs() < 1e-12);
        assert!((at_half / at_one - 1.0).abs() < 1e-12);
    }

    #[test]
    fn opposite_poles_repel_and_unpowered_or_out_of_range_pairs_do_not_interact() {
        let repelling =
            pair_interaction(magnet(0.0, Facing::East, 15), magnet(3.0, Facing::West, 15))
                .expect("powered pair in range");
        assert!(repelling.force_first[0] < 0.0);

        assert!(
            pair_interaction(magnet(0.0, Facing::East, 15), magnet(8.0, Facing::East, 15))
                .is_none()
        );
        assert!(
            pair_interaction(magnet(0.0, Facing::East, 0), magnet(3.0, Facing::East, 15)).is_none()
        );
    }
}
