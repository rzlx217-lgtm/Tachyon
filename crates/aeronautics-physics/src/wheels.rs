//! Offroad raycast wheel suspension, traction drive, steering, and lateral grip friction.

use crate::aero::PilotInput;
use crate::catalog::TireKind;
use crate::mass::{BlockCell, MassProperties};
use crate::math::{Pos, Quat, Vec3, quat_rotate, quat_rotate_inv, v_add, v_cross, v_dot, v_scale};

/// Per-wheel suspension, steering, and spin state for client animation & FX.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelVisualState {
    pub local: Pos,
    pub compression: f32,
    pub rest_length: f32,
    pub steer_rad: f32,
    pub spin_rad: f32,
    pub grounded: bool,
}

/// Result of one ground-wheel suspension & drive evaluation step.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WheelSummary {
    pub grounded_wheels: usize,
    pub total_wheels: usize,
    pub force_world: Vec3,
    pub torque_local: Vec3,
    pub wheel_states: Vec<WheelVisualState>,
}

/// Evaluates every mounted wheel on the contraption against world terrain via `is_solid`.
pub fn step_wheels(
    body_pos: Vec3,
    body_vel: Vec3,
    orientation: Quat,
    omega_local: Vec3,
    mass: &MassProperties,
    blocks: &[BlockCell],
    input: PilotInput,
    is_solid: &dyn Fn(Vec3) -> bool,
) -> WheelSummary {
    step_with_raycast(
        body_pos,
        body_vel,
        orientation,
        omega_local,
        mass,
        blocks,
        input,
        0.05,
        &[],
        &crate::onboard::evaluate_onboard(
            blocks,
            body_pos[1] + mass.center_of_mass[1],
            crate::math::v_len(body_vel),
        ),
        |origin, down, length| raycast_ground(origin, down, length, is_solid),
    )
}

pub(crate) fn step_with_raycast(
    body_pos: Vec3,
    body_vel: Vec3,
    orientation: Quat,
    omega_local: Vec3,
    mass: &MassProperties,
    blocks: &[BlockCell],
    input: PilotInput,
    dt: f64,
    prev_visuals: &[WheelVisualState],
    net: &crate::onboard::OnboardNetworkState,
    cast: impl Fn(Vec3, Vec3, f64) -> Option<f64>,
) -> WheelSummary {
    let input = input.clamped();
    let down_world = quat_rotate(orientation, [0.0, -1.0, 0.0]);
    let mut grounded_wheels = 0_usize;
    let mut force_world = [0.0_f64; 3];
    let mut torque_local = [0.0_f64; 3];

    let wheels: Vec<(&BlockCell, TireKind)> = blocks
        .iter()
        .filter_map(|c| c.tire.map(|t| (c, t)))
        .collect();
    let total_wheels = wheels.len();
    if total_wheels == 0 {
        return WheelSummary::default();
    }

    let max_steer_rad = blocks
        .iter()
        .filter(|c| c.id == "simulated:steering_wheel" && c.steering_limit_deg > 0.0)
        .map(|c| ((c.steering_limit_deg / 45.0) * 0.45).clamp(0.15, 0.78))
        .fold(0.45_f32, f32::max);
    let drive_scale = 1.0 / (total_wheels.max(1) as f64).sqrt();
    let has_front_back_split = wheels
        .iter()
        .any(|(c, _)| (f64::from(c.local[2]) + 0.5 - mass.center_of_mass[2]).abs() > 0.05);
    let mut wheel_states = Vec::with_capacity(total_wheels);
    let omega_world = quat_rotate(orientation, omega_local);
    let tau = std::f32::consts::TAU;

    for (cell, tire) in wheels {
        let local_center = [
            f64::from(cell.local[0]) + 0.5,
            f64::from(cell.local[1]) + 0.5,
            f64::from(cell.local[2]) + 0.5,
        ];
        let r_local = [
            local_center[0] - mass.center_of_mass[0],
            local_center[1] - mass.center_of_mass[1],
            local_center[2] - mass.center_of_mass[2],
        ];
        let r_world = quat_rotate(orientation, r_local);
        let hub_world = v_add(v_add(body_pos, mass.center_of_mass), r_world);
        let rest_len = tire.rest_length();

        let is_front = !has_front_back_split || r_local[2] < -0.05;
        let steer_rad = if is_front {
            input.yaw * max_steer_rad
        } else {
            0.0
        };
        let prev_spin = prev_visuals
            .iter()
            .find(|w| w.local == cell.local)
            .map_or(0.0, |w| w.spin_rad);

        // Velocity at wheel contact patch = v_cm + R * (omega x r)
        let patch_vel = v_add(body_vel, v_cross(omega_world, r_world));
        let vel_local = quat_rotate_inv(orientation, patch_vel);

        let rpm = net.drives.get(&cell.local).copied();
        let driven_spin = rpm.map(|r| {
            if input.brake || net.redstone_brake {
                0.0
            } else {
                r * tau / 60.0
            }
        });
        let Some(hit_dist) = cast(hub_world, down_world, rest_len) else {
            let air_spin_rate =
                driven_spin.unwrap_or((-vel_local[2] / tire.radius()) as f32 * 0.25);
            let spin_rad = (prev_spin + air_spin_rate * dt as f32).rem_euclid(tau);
            wheel_states.push(WheelVisualState {
                local: cell.local,
                compression: 0.0,
                rest_length: rest_len as f32,
                steer_rad,
                spin_rad,
                grounded: false,
            });
            continue;
        };

        grounded_wheels += 1;
        let compression = (rest_len - hit_dist).clamp(0.0, rest_len);
        let spin_rate = driven_spin.unwrap_or((-vel_local[2] / tire.radius()) as f32);
        let spin_rad = (prev_spin + spin_rate * dt as f32).rem_euclid(tau);
        wheel_states.push(WheelVisualState {
            local: cell.local,
            compression: compression as f32,
            rest_length: rest_len as f32,
            steer_rad,
            spin_rad,
            grounded: true,
        });

        // Spring + vertical damping force along local +Y (respects ValueBox suspension stiffness).
        let stiffness_mult = if cell.suspension_stiffness > 0.0 {
            f64::from(cell.suspension_stiffness).clamp(0.25, 3.0)
        } else {
            1.0
        };
        let up_vel = vel_local[1];
        let spring_f = (compression * tire.stiffness() * stiffness_mult
            - up_vel * tire.damping() * stiffness_mult.sqrt())
        .max(0.0);

        // Longitudinal traction along contraption facing (`-Z` forward or cell's horizontal forward).
        let braking = input.brake || net.redstone_brake;
        let drive = if braking {
            0.0
        } else {
            rpm.map_or(input.throttle, |r| r / 64.0)
        };
        let drive_force = f64::from(drive) * tire.max_drive_force() * drive_scale;
        let rolling_drag = -vel_local[2] * if braking { 2_400.0 } else { 140.0 };
        let forward_f = -drive_force + rolling_drag;

        // Lateral tire grip eliminates unrealistic ice-skating sideways drift.
        let lateral_f = -vel_local[0] * 1_650.0;

        let wheel_force_local = [lateral_f, spring_f, forward_f];
        let wheel_force_world = quat_rotate(orientation, wheel_force_local);
        force_world = v_add(force_world, wheel_force_world);

        // Suspension pitch/roll torque around CoM; damp excessive drive pitch-up.
        let raw_torque = v_cross(r_local, wheel_force_local);
        torque_local = v_add(
            torque_local,
            [
                raw_torque[0] * 0.45,
                raw_torque[1] * 0.15,
                raw_torque[2] * 0.45,
            ],
        );
    }

    // Grounded Ackerman-style steering yaw torque proportional to pilot yaw input and wheel limit.
    if grounded_wheels > 0 && input.yaw.abs() > 0.01 {
        let vel_local = quat_rotate_inv(orientation, body_vel);
        let speed_factor = (0.45 + v_dot(vel_local, vel_local).sqrt() * 0.12).clamp(0.45, 1.5);
        let steer_authority = f64::from(max_steer_rad / 0.45);
        let yaw = f64::from(input.yaw) * 2.2 * speed_factor * steer_authority;
        torque_local = v_add(torque_local, mass.torque_for_acceleration([0., yaw, 0.]));
    }

    WheelSummary {
        grounded_wheels,
        total_wheels,
        force_world,
        torque_local,
        wheel_states,
    }
}

/// First intersection along a suspension ray. Each axis clips the same distance
/// interval; this also catches a contact thinner than a wheel's sampling stride.
pub(crate) fn raycast_shapes<S: AsRef<[[f64; 6]]>>(
    origin: Vec3,
    down: Vec3,
    length: f64,
    shapes: &impl Fn(Pos) -> S,
) -> Option<f64> {
    let end = v_add(origin, v_scale(down, length));
    let lo = [0, 1, 2].map(|i| origin[i].min(end[i]).floor() as i32);
    let hi = [0, 1, 2].map(|i| origin[i].max(end[i]).floor() as i32);
    let mut nearest = None;
    // Walls and fence posts can extend into the cell above their owner.
    for y in lo[1].saturating_sub(1)..=hi[1] {
        for x in lo[0]..=hi[0] {
            for z in lo[2]..=hi[2] {
                let pos = [x, y, z];
                let start = [0, 1, 2].map(|i| origin[i] - f64::from(pos[i]));
                for b in shapes(pos).as_ref() {
                    if let Some(distance) = ray_box(start, down, nearest.unwrap_or(length), b) {
                        nearest = Some(distance);
                    }
                }
            }
        }
    }
    nearest
}

fn ray_box(start: Vec3, direction: Vec3, mut exit: f64, b: &[f64; 6]) -> Option<f64> {
    let mut entry = 0.0_f64;
    for i in 0..3 {
        if direction[i].abs() < 1e-12 {
            if start[i] < b[i] || start[i] >= b[i + 3] {
                return None;
            }
        } else {
            let a = (b[i] - start[i]) / direction[i];
            let b = (b[i + 3] - start[i]) / direction[i];
            entry = entry.max(a.min(b));
            exit = exit.min(a.max(b));
            if entry > exit {
                return None;
            }
        }
    }
    Some(entry)
}

fn raycast_ground(
    origin: Vec3,
    down: Vec3,
    max_dist: f64,
    is_solid: &dyn Fn(Vec3) -> bool,
) -> Option<f64> {
    let steps = 16;
    let step_len = max_dist / f64::from(steps);
    for i in 1..=steps {
        let d = f64::from(i) * step_len;
        let sample = v_add(origin, v_scale(down, d));
        if is_solid(sample) {
            return Some(d);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Facing;

    #[test]
    fn wheel_suspension_stiffness_multiplier_increases_support_force() {
        let mut soft = BlockCell::new([0, 0, 0], "offroad:wheel_mount", Facing::North);
        soft.tire = Some(TireKind::Standard);
        soft.suspension_stiffness = 0.5;
        let mut stiff = soft.clone();
        stiff.suspension_stiffness = 2.0;

        let mass_soft = crate::mass::compute_mass_properties(std::slice::from_ref(&soft));
        let mass_stiff = crate::mass::compute_mass_properties(std::slice::from_ref(&stiff));
        let ground = |_: Vec3, _: Vec3, len: f64| Some(len * 0.5);

        let res_soft = step_with_raycast(
            [0.0; 3],
            [0.0; 3],
            [1.0, 0.0, 0.0, 0.0],
            [0.0; 3],
            &mass_soft,
            &[soft],
            PilotInput::default(),
            0.05,
            &[],
            &Default::default(),
            ground,
        );
        let res_stiff = step_with_raycast(
            [0.0; 3],
            [0.0; 3],
            [1.0, 0.0, 0.0, 0.0],
            [0.0; 3],
            &mass_stiff,
            &[stiff],
            PilotInput::default(),
            0.05,
            &[],
            &Default::default(),
            ground,
        );
        assert!(res_stiff.force_world[1] > res_soft.force_world[1] * 3.0);
    }
}
