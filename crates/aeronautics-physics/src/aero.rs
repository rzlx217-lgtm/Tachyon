//! Aerodynamic lift/drag, propeller & steam-vent propulsion, and pilot control torques.

use crate::catalog::{self, BlockRole};
use crate::mass::{BlockCell, MassProperties};
use crate::math::{
    Pos, Quat, Vec3, air_density, quat_rotate, quat_rotate_inv, v_add, v_cross, v_dot, v_len,
    v_scale,
};

/// Normalized pilot controls for airships, planes, and offroad rovers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PilotInput {
    /// Forward/reverse throttle (`-1.0..=1.0`).
    pub throttle: f32,
    /// Nose pitch up/down (`-1.0..=1.0`).
    pub pitch: f32,
    /// Steering / rudder yaw (`-1.0..=1.0`, positive = left / CCW).
    pub yaw: f32,
    /// Aileron roll (`-1.0..=1.0`, positive about local +Z lowers the left wing).
    pub roll: f32,
    /// Direct vertical lift trim (burner boost / vertical thrusters, `-1.0..=1.0`).
    pub vertical: f32,
    /// Handbrake / air-anchor brake.
    pub brake: bool,
}

impl PilotInput {
    pub(crate) fn with_onboard_controls(self, net: &crate::onboard::OnboardNetworkState) -> Self {
        let mut input = self.clamped();
        input.brake |= net.redstone_brake;
        // Cruise trim must not re-engage the auxiliary motor while braking.
        // A separately powered shaft still follows its own kinetic network.
        if input.brake {
            input.throttle = 0.;
        } else if input.throttle.abs() < 1e-3 && net.analog_throttle_trim.abs() > 1e-3 {
            input.throttle = net.analog_throttle_trim.clamp(-1., 1.);
        }
        input
    }

    pub fn clamped(self) -> Self {
        Self {
            throttle: self.throttle.clamp(-1.0, 1.0),
            pitch: self.pitch.clamp(-1.0, 1.0),
            yaw: self.yaw.clamp(-1.0, 1.0),
            roll: self.roll.clamp(-1.0, 1.0),
            vertical: self.vertical.clamp(-1.0, 1.0),
            brake: self.brake,
        }
    }
}

/// Result of one aerodynamic & propulsion evaluation step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AeroResult {
    pub force_world: Vec3,
    pub torque_local: Vec3,
    pub total_thrust_n: f64,
    pub wing_lift_n: f64,
    pub active_propellers: usize,
}

/// Computes target propeller RPM from attached portable engines / motors and throttle.
pub fn compute_propeller_rpm(engines: usize, base_rpm: f32, throttle: f32) -> f32 {
    let drive = if engines > 0 {
        64.0 + (engines.min(8) as f32 - 1.0) * 24.0
    } else {
        base_rpm.max(32.0)
    };
    drive * throttle.clamp(-1.0, 1.0)
}

/// Evaluates propeller thrust, steam vents, sail wing lift, quadratic drag, and control torques.
pub fn step_aero(
    world_y: f64,
    velocity_world: Vec3,
    orientation: Quat,
    omega_local: Vec3,
    mass: &MassProperties,
    blocks: &[BlockCell],
    input: PilotInput,
) -> AeroResult {
    let net = crate::onboard::evaluate_onboard(blocks, world_y, v_len(velocity_world));
    step_driven(
        world_y,
        velocity_world,
        orientation,
        omega_local,
        mass,
        blocks,
        input.with_onboard_controls(&net),
        &net,
        None,
    )
}

pub(crate) fn step_driven(
    world_y: f64,
    velocity_world: Vec3,
    orientation: Quat,
    omega_local: Vec3,
    mass: &MassProperties,
    blocks: &[BlockCell],
    input: PilotInput,
    net: &crate::onboard::OnboardNetworkState,
    // A stateless evaluation reports steady thrust. The simulation carries
    // blade speed between steps without changing the transmission solution.
    blades: Option<(&mut Vec<(Pos, f32)>, f64)>,
) -> AeroResult {
    let input = input.clamped();
    let rho = air_density(world_y);
    let vel_local = quat_rotate_inv(orientation, velocity_world);
    let speed = v_len(vel_local);

    let mut force_local = [0.0_f64; 3];
    let mut torque_local = [0.0_f64; 3];

    let mut engines = 0_usize;
    let mut propellers = 0_usize;
    let mut gyros = 0_usize;
    let mut helms = 0_usize;
    let mut sail_count = 0_usize;
    let mut drag_area_total = 0.0_f64;

    for cell in blocks {
        let info = catalog::classify(&cell.id);
        drag_area_total += info.drag_area;
        match info.role {
            BlockRole::Engine => engines += 1,
            BlockRole::GyroPropeller if net.drives.get(&cell.local) != Some(&0.0) => gyros += 1,
            BlockRole::Helm => helms += 1,
            BlockRole::Sail => sail_count += 1,
            _ => {}
        }
    }

    let engine_mult = if engines > 0 {
        1.0 + 0.35 * (engines.saturating_sub(1).min(6) as f64)
    } else {
        // Without a dedicated engine block, propellers still run at auxiliary speed when powered/piloted.
        0.7
    };

    let mut next_blades = Vec::new();
    let response = blades
        .as_ref()
        .map_or(1., |(_, dt)| 1. - 0.85_f64.powf(dt * 20.)) as f32;
    let mut total_thrust_n = 0.0_f64;
    for cell in blocks {
        let role = catalog::classify(&cell.id).role;
        let r = [
            f64::from(cell.local[0]) + 0.5 - mass.center_of_mass[0],
            f64::from(cell.local[1]) + 0.5 - mass.center_of_mass[1],
            f64::from(cell.local[2]) + 0.5 - mass.center_of_mass[2],
        ];
        match role {
            BlockRole::Propeller | BlockRole::GyroPropeller => {
                // Calibrate one 64 RPM prop to the original full-throttle thrust.
                let mut drive = net.drives.get(&cell.local).map_or_else(
                    || {
                        // The transmission already signs its RPM. Only the auxiliary
                        // drive needs to account for blade pitch here.
                        let reversed =
                            cell.machine.as_deref().and_then(|m| m.get("reversed")) == Some("true");
                        let speed = engine_mult * f64::from(input.throttle);
                        if reversed { -speed } else { speed }
                    },
                    |rpm| f64::from(*rpm) / 64.0,
                );
                // BasePropellerBlockEntity approaches shaft speed by 15% per
                // tick. Large bearings have a different, sail-dependent law.
                if let Some((old, _)) = &blades
                    && matches!(
                        cell.id.as_str(),
                        "aeronautics:wooden_propeller"
                            | "aeronautics:andesite_propeller"
                            | "aeronautics:smart_propeller"
                    )
                {
                    let last = old
                        .binary_search_by_key(&cell.local, |(p, _)| *p)
                        .map_or(0., |i| old[i].1);
                    let target = (drive * 64.) as f32;
                    let mut rpm = last + (target - last) * response;
                    if (rpm - target).abs() < 0.001 {
                        rpm = target;
                    }
                    next_blades.push((cell.local, rpm));
                    drive = f64::from(rpm) / 64.;
                }
                if drive == 0.0 {
                    continue;
                }
                propellers += 1;
                let mag = 5_200.0 * drive * (0.35 + 0.65 * rho);
                total_thrust_n += mag.abs();
                let dir = cell.facing.unit();
                let f = v_scale(dir, mag);
                force_local = v_add(force_local, f);
                // Dampen off-center propeller torque by 75% so slightly asymmetric airships remain flyable.
                torque_local = v_add(torque_local, v_scale(v_cross(r, f), 0.25));
            }
            BlockRole::SteamVent => {
                let active = if cell.powered || net.signals.contains_key(&cell.local) {
                    1.0
                } else {
                    f64::from(input.throttle.abs())
                };
                let mag = 3_600.0 * active * (0.4 + 0.6 * rho);
                total_thrust_n += mag;
                let dir = cell.facing.unit();
                let f = v_scale(dir, mag);
                force_local = v_add(force_local, f);
                torque_local = v_add(torque_local, v_scale(v_cross(r, f), 0.2));
            }
            BlockRole::Sail => {
                // In a turn the outside wing moves faster than the hull centre.
                // Measure airflow at this surface before limiting its authority.
                let local_flow = v_add(vel_local, v_cross(omega_local, r));
                let fwd_speed = (-local_flow[2]).clamp(0., 24.);
                if fwd_speed > 0.5 {
                    let lift_y = (-r[2] * f64::from(input.pitch) + r[0] * f64::from(input.roll))
                        * 42.0
                        * rho
                        * fwd_speed;
                    let rudder_x = r[2] * f64::from(input.yaw) * 32.0 * rho * fwd_speed;
                    let f = [
                        rudder_x.clamp(-3_500.0, 3_500.0),
                        lift_y.clamp(-4_500.0, 4_500.0),
                        0.0,
                    ];
                    torque_local = v_add(torque_local, v_scale(v_cross(r, f), 0.35));
                }
            }
            _ => {}
        }
    }

    if let Some((speeds, _)) = blades {
        next_blades.sort_unstable_by_key(|(pos, _)| *pos);
        *speeds = next_blades;
    }

    // Sail wing lift: proportional to sail area * horizontal airspeed * (base camber + small pitch angle).
    let horiz_speed = (vel_local[0] * vel_local[0] + vel_local[2] * vel_local[2]).sqrt();
    let wing_lift_n = if sail_count > 0 && horiz_speed > 0.25 {
        let aoa_factor = (0.35 - vel_local[1] / horiz_speed.max(1.0) * 1.6).clamp(-0.6, 1.4);
        (sail_count as f64) * 55.0 * rho * horiz_speed * horiz_speed.min(18.0) * aoa_factor
    } else {
        0.0
    };
    force_local[1] += wing_lift_n;

    // Aerodynamic quadratic + linear drag scaled cleanly by ship frontal area.
    let eff_area = drag_area_total.sqrt() * 2.2;
    if speed > 1e-4 {
        let drag_mag = rho * eff_area * (6.5 * speed + 1.8 * speed * speed);
        let drag_local = v_scale(vel_local, -drag_mag / speed);
        force_local = v_add(force_local, drag_local);
    }

    if input.brake {
        force_local = v_add(force_local, v_scale(vel_local, -mass.total_mass * 3.5));
    }

    // Pilot control torques from gyroscopic propellers + helm + aerodynamic control surfaces.
    let authority = 1.0 + (gyros as f64) * 0.7 + (helms as f64) * 0.35 + (sail_count as f64) * 0.08;
    let mut target = [
        f64::from(input.pitch) * 1.4 * authority,
        f64::from(input.yaw) * 1.6 * authority,
        f64::from(input.roll) * 1.3 * authority,
    ];

    // Upright righting spring + strong angular damping keeps vessels controllable without uncontrollable spin.
    let up_local = quat_rotate_inv(orientation, [0.0, 1.0, 0.0]);
    let righting = v_cross([0.0, 1.0, 0.0], up_local);
    // Align body +Y back toward world +Y when pitch/roll aren't actively held.
    let righting_strength = if input.pitch.abs() < 0.05 && input.roll.abs() < 0.05 {
        2.6 + (gyros as f64) * 1.2
    } else {
        0.7
    };
    // Only the controller requests an acceleration. Keep forces at actual
    // propeller and wing sockets free to twist an asymmetric hull.
    let damp = 3.2 + if input.brake { 4.0 } else { 0.0 };
    target[0] += righting[0] * righting_strength - omega_local[0] * damp;
    target[1] -= omega_local[1] * (damp * 0.85);
    target[2] += righting[2] * righting_strength - omega_local[2] * damp;
    torque_local = v_add(torque_local, mass.torque_for_acceleration(target));

    // Prevent NaN/Runaway in extreme angular velocity ticks.
    if v_dot(force_local, force_local).is_nan() {
        force_local = [0.0; 3];
    }

    AeroResult {
        force_world: quat_rotate(orientation, force_local),
        torque_local,
        total_thrust_n,
        wing_lift_n,
        active_propellers: propellers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Facing;

    #[test]
    fn redstone_brake_cuts_auxiliary_thrust_but_leaves_a_powered_shaft_running() {
        let mut lever = BlockCell::new([0; 3], "simulated:throttle_lever", Facing::North);
        lever.throttle_level = 0.5;
        let mut blocks = vec![
            lever,
            BlockCell::new([1, 0, 0], "aeronautics:wooden_propeller", Facing::East),
            BlockCell::new([0, 1, 0], "offroad:wheel_mount", Facing::East),
        ];
        let thrust = |blocks: &[BlockCell], throttle| {
            let mass = crate::mass::compute_mass_properties(blocks);
            step_aero(
                64.,
                [0.; 3],
                crate::IDENTITY_QUAT,
                [0.; 3],
                &mass,
                blocks,
                PilotInput {
                    throttle,
                    ..Default::default()
                },
            )
            .total_thrust_n
        };
        assert!(thrust(&blocks, 0.) > 0.);
        blocks.push(BlockCell::new(
            [0, 2, 0],
            "minecraft:redstone_block",
            Facing::North,
        ));
        assert_eq!(thrust(&blocks, 0.), 0.);
        assert_eq!(thrust(&blocks, 1.), 0.);
        let mut motor = BlockCell::new([0; 3], "create:creative_motor", Facing::East);
        motor.machine = Some(Box::new(crate::mass::Machine {
            target: Some(64),
            ..Default::default()
        }));
        blocks[0] = motor;
        assert_eq!(thrust(&blocks, 0.), 5200.);
    }

    #[test]
    fn off_center_vent_has_the_same_thrust_and_torque_on_wire_or_local_power() {
        let solve = |local, throttle| {
            let mut vent = BlockCell::new([1, 0, 0], "aeronautics:steam_vent", Facing::North);
            vent.powered = local;
            let blocks = [
                BlockCell::new([0; 3], "minecraft:redstone_block", Facing::Up),
                vent,
            ];
            let mass = crate::mass::compute_mass_properties(&blocks);
            step_aero(
                64.,
                [0.; 3],
                crate::IDENTITY_QUAT,
                [0.; 3],
                &mass,
                &blocks,
                PilotInput {
                    throttle,
                    ..Default::default()
                },
            )
        };
        let via_wire = solve(false, 0.);
        assert_eq!(via_wire.total_thrust_n, 3600.);
        assert!(via_wire.torque_local[1] > 0.);
        assert_eq!(solve(false, 0.35), via_wire);
        assert_eq!(solve(true, 1.), via_wire);
    }

    #[test]
    fn reverse_blades_once_for_auxiliary_and_transmission_drive() {
        let force = |reversed: bool, throttle, rpm| {
            let mut prop = BlockCell::new([0; 3], "aeronautics:wooden_propeller", Facing::East);
            prop.machine = Some(Box::new(crate::mass::Machine {
                properties: vec![("reversed".into(), reversed.to_string())],
                ..Default::default()
            }));
            let blocks = [prop];
            let mass = crate::mass::compute_mass_properties(&blocks);
            let mut net = crate::onboard::OnboardNetworkState::default();
            if let Some(speed) = rpm {
                net.drives.insert([0; 3], speed);
            }
            step_driven(
                80.,
                [0.; 3],
                [1., 0., 0., 0.],
                [0.; 3],
                &mass,
                &blocks,
                PilotInput {
                    throttle,
                    ..Default::default()
                },
                &net,
                None,
            )
            .force_world[0]
        };
        let forward = force(false, 1., None);
        assert!(forward > 0.);
        assert_eq!(force(true, 1., None), -forward);
        assert_eq!(force(true, -1., None), forward);
        let wired = force(false, 0., Some(64.));
        assert!(wired > 0.);
        assert_eq!(force(true, 1., Some(-64.)), -wired);
        assert_eq!(force(true, 1., Some(0.)), 0.);
    }

    #[test]
    fn turning_changes_control_authority_at_the_sail_not_at_the_hull_centre() {
        let blocks = [
            BlockCell::new([0; 3], "minecraft:oak_planks", Facing::North),
            BlockCell::new([4, 0, 0], "simulated:white_symmetric_sail", Facing::North),
        ];
        let mass = crate::mass::compute_mass_properties(&blocks);
        let arm = 4.5 - mass.center_of_mass[0];
        let roll_torque = |forward: f64, yaw_rate: f64| {
            step_aero(
                64.,
                [0., 0., -forward],
                crate::IDENTITY_QUAT,
                [0., yaw_rate, 0.],
                &mass,
                &blocks,
                PilotInput {
                    roll: 1.,
                    ..Default::default()
                },
            )
            .torque_local[2]
        };
        // At +/- 4 m/s of extra tip speed the same control must behave as
        // in straight flight at the corresponding airspeed, including stall.
        let straight = roll_torque(4., 0.);
        let inside = roll_torque(4., -4. / arm);
        let outside = roll_torque(4., 4. / arm);
        assert!(inside < straight && straight < outside);
        assert!((inside - roll_torque(0., 0.)).abs() < 1e-6);
        assert!((outside - roll_torque(8., 0.)).abs() < 1e-6);
        assert!((roll_torque(24., 4. / arm) - roll_torque(24., 0.)).abs() < 1e-6);
    }

    #[test]
    fn symmetric_sail_control_surfaces_generate_pitch_and_roll_torque_at_airspeed() {
        let blocks = vec![
            BlockCell::new([0, 0, 0], "minecraft:oak_planks", Facing::North),
            BlockCell::new([0, 0, 3], "simulated:white_symmetric_sail", Facing::North),
            BlockCell::new([3, 0, 0], "simulated:white_symmetric_sail", Facing::North),
        ];
        let mass = crate::mass::compute_mass_properties(&blocks);
        let pitch_res = step_aero(
            80.0,
            [0.0, 0.0, -12.0],
            [1.0, 0.0, 0.0, 0.0],
            [0.0; 3],
            &mass,
            &blocks,
            PilotInput {
                pitch: 1.0,
                ..Default::default()
            },
        );
        let roll_res = step_aero(
            80.0,
            [0.0, 0.0, -12.0],
            [1.0, 0.0, 0.0, 0.0],
            [0.0; 3],
            &mass,
            &blocks,
            PilotInput {
                roll: 1.0,
                ..Default::default()
            },
        );
        assert!(pitch_res.torque_local[0] > 0.0 && pitch_res.wing_lift_n > 0.0);
        assert!(roll_res.torque_local[2] > 0.0);
    }
}
