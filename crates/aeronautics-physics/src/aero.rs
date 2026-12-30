//! Aerodynamic lift/drag, propeller & steam-vent propulsion, and pilot control torques.

pub mod borehead;

use crate::catalog::{self, BlockRole};
use crate::mass::{BlockCell, MassProperties};
use crate::math::{
    Pos, Quat, Vec3, air_density, quat_rotate, quat_rotate_inv, v_add, v_cross, v_dot, v_len,
    v_scale, v_sub,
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
    /// Signed support along world up. Horizontal thrust never counts as lift.
    pub vertical_thrust_n: f64,
    /// World-up component of lift from ordinary sail canvas.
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

/// Rotation of a Smart Propeller relative to its mount, in hull coordinates.
/// Its hinge travels in either the XY or the ZY plane, even on a yawed vessel.
pub fn smart_tilt(up_local: Vec3, axis_x: bool, ceiling: bool) -> Quat {
    let horizontal = up_local[if axis_x { 0 } else { 2 }];
    // A vertical hinge pin has no preferred direction. Also avoid flipping
    // between stops on a perfectly inverted craft due to roundoff.
    if horizontal.abs() < 1e-10 {
        return crate::IDENTITY_QUAT;
    }
    let limit = std::f64::consts::FRAC_PI_4;
    let tilt = horizontal.atan2(up_local[1]).clamp(-limit, limit);
    let (s, c) = (tilt * if ceiling { -0.5 } else { 0.5 }).sin_cos();
    if axis_x {
        [c, 0., 0., -s]
    } else {
        [c, s, 0., 0.]
    }
}

/// A nose-mounted hinge compensates pitch in the plane of its shaft.
/// Project gravity onto the local horizontal direction to keep thrust level.
pub fn smart_mount_tilt(up: Vec3, facing: crate::Facing, axis_x: bool) -> Quat {
    use crate::Facing;
    if matches!(facing, Facing::Up | Facing::Down) {
        return smart_tilt(up, axis_x, facing == Facing::Down);
    }
    smart_tilt(up, matches!(facing, Facing::East | Facing::West), false)
}

/// Blade direction before applying the signed rotation rate, also used for wash.
pub fn propeller_axis(cell: &BlockCell, up_local: Vec3) -> Vec3 {
    let axis = cell.facing.unit();
    if cell.id != "aeronautics:smart_propeller" {
        return axis;
    }
    let axis_x = cell.machine.as_deref().and_then(|m| m.get("axis")) == Some("x");
    quat_rotate(smart_mount_tilt(up_local, cell.facing, axis_x), axis)
}

/// Local rotation of a secondary shaft, shared by selection and both collision paths.
pub fn rotor_rotation(axis: Vec3, angle: f32) -> Quat {
    let (s, c) = (f64::from(angle) * 0.5).sin_cos();
    let [x, y, z] = axis.map(|n| n * s);
    [c, x, y, z]
}

/// A conservative broad phase around the complete swept disc. Narrow phase
/// colliders retain their real canvas thickness and instantaneous orientation.
pub fn swept_rotor_bounds(pivot: Vec3, axis: Vec3, lo: Vec3, hi: Vec3) -> (Vec3, Vec3) {
    let radial = [0, 1, 2].map(|k| {
        if axis[k] == 0. {
            (lo[k] - pivot[k]).abs().max((hi[k] - pivot[k]).abs())
        } else {
            0.
        }
    });
    let radius = v_len(radial);
    (
        [0, 1, 2].map(|k| {
            if axis[k] == 0. {
                pivot[k] - radius
            } else {
                lo[k]
            }
        }),
        [0, 1, 2].map(|k| {
            if axis[k] == 0. {
                pivot[k] + radius
            } else {
                hi[k]
            }
        }),
    )
}

pub fn propeller_bearing(id: &str) -> bool {
    matches!(
        id,
        "aeronautics:propeller_bearing" | "aeronautics:gyroscopic_propeller_bearing"
    )
}

/// Discover only the front rotor plane. The shaft's rear, parallel wings,
/// diagonal contact and a second bearing never double-count a blade.
/// Indices refer to the original block array, shared by rendering and simulation.
pub fn sail_rotors<'a>(
    blocks: impl Iterator<Item = (usize, Pos, &'a str, crate::Facing)> + Clone,
) -> Vec<(usize, Vec<usize>)> {
    use std::collections::{HashMap, HashSet};
    let mut bearings = blocks
        .clone()
        .filter(|(_, _, id, _)| propeller_bearing(id))
        .peekable();
    if bearings.peek().is_none() {
        return Vec::new();
    }
    let mut canvas = HashMap::new();
    let mut hubs = HashSet::new();
    for (i, pos, id, facing) in blocks {
        if catalog::is_sail(id) || (id.starts_with("minecraft:") && id.ends_with("_wool")) {
            canvas.insert(pos, (i, facing, id.ends_with("_wool")));
        } else if create_kinetics::rules::chassis::is_chassis(id) {
            hubs.insert(pos);
        }
    }
    let mut rotors = Vec::new();
    for (i, origin, _, facing) in bearings {
        let axis = facing.unit().map(|n| n as i32);
        let root = [0, 1, 2].map(|k| origin[k].saturating_add(axis[k]));
        let mut members = Vec::new();
        let mut pending = vec![root];
        while let Some(p) = pending.pop() {
            if let Some(&(index, normal, wool)) = canvas.get(&p) {
                if !wool && v_dot(normal.unit(), facing.unit()) == 0. {
                    continue;
                }
                canvas.remove(&p);
                members.push(index);
            } else if p != root || !hubs.contains(&p) {
                continue;
            }
            for k in 0..3 {
                if axis[k] != 0 {
                    continue;
                }
                for sign in [-1, 1] {
                    let mut q = p;
                    q[k] = q[k].saturating_add(sign);
                    if canvas.contains_key(&q) {
                        pending.push(q);
                    }
                }
            }
        }
        if !members.is_empty() {
            rotors.push((i, members));
        }
    }
    rotors
}

const PRESSURE_SCALE: f64 = 55.;
const MAX_PRESSURE_SPEED: f64 = 18.;
const SYMMETRIC_DRAG: f64 = 1.75;

/// Integrate passive air loads separately from powered controls. Keeping their
/// resultant and moment together preserves the centre of pressure when limiting
/// a large drag impulse on a very light or rapidly rotating assembly.
#[derive(Default)]
struct SailLoads {
    force: Vec3,
    torque: Vec3,
    lift: Vec3,
}

impl SailLoads {
    fn add(&mut self, cell: &BlockCell, arm: Vec3, flow: Vec3, rho: f64) {
        let normal = cell.facing.unit();
        let through = v_dot(flow, normal);
        let pressure = PRESSURE_SCALE * rho * v_len(flow).min(MAX_PRESSURE_SPEED);
        let load = if cell.id.starts_with("simulated:") || crate::aviate::symmetric(&cell.id) {
            // SymmetricSailBlock has zero camber and a drag scalar of 1.75.
            // Its two faces are equivalent. Edge-on flow exerts no force.
            v_scale(normal, -SYMMETRIC_DRAG * pressure * through)
        } else {
            let across = v_sub(flow, v_scale(normal, through));
            let lift = 0.35 * v_len(across);
            self.lift = v_add(self.lift, v_scale(normal, pressure * lift));
            // Retain the level-flight calibration. Profile drag also prevents
            // camber from accelerating a climbing wing (0.35² < 4 * 1.6 * 0.04).
            v_add(
                v_scale(normal, pressure * (lift - 1.6 * through)),
                v_scale(across, -0.04 * pressure),
            )
        };
        self.force = v_add(self.force, load);
        self.torque = v_add(self.torque, v_cross(arm, load));
    }

    fn integrate(
        surfaces: &[(&BlockCell, Vec3)],
        peak_speed: f64,
        mass: &MassProperties,
        mut velocity: Vec3,
        mut omega: Vec3,
        rho: f64,
        dt: f64,
    ) -> Self {
        // Net power can hide an unstable roll mode: a heavy fuselage keeps
        // descending while its light wingtips overshoot in opposite directions.
        // Each sail contributes its own mass at the socket. Bound the fastest
        // damping rate there and sample only the canvas at this finer interval.
        let rate = SYMMETRIC_DRAG * PRESSURE_SCALE * rho * peak_speed.min(MAX_PRESSURE_SPEED)
            / catalog::SAIL_MASS_KG;
        let steps = (dt * rate / 0.7).ceil().clamp(1., 24.) as usize;
        let fraction = 1. / steps as f64;
        let h = dt * fraction;
        let mut mean = Self::default();
        for _ in 0..steps {
            let mut loads = Self::default();
            for &(cell, arm) in surfaces {
                loads.add(cell, arm, v_add(velocity, v_cross(omega, arm)), rho);
            }
            loads.limit(mass, velocity, omega, h);
            velocity = v_add(velocity, v_scale(loads.force, h / mass.total_mass));
            omega = v_add(omega, v_scale(mass.angular_response(loads.torque), h));
            mean.force = v_add(mean.force, v_scale(loads.force, fraction));
            mean.torque = v_add(mean.torque, v_scale(loads.torque, fraction));
            mean.lift = v_add(mean.lift, v_scale(loads.lift, fraction));
        }
        mean
    }

    fn limit(&mut self, mass: &MassProperties, velocity: Vec3, omega: Vec3, dt: f64) {
        // The derivative of kinetic energy along this wrench reaches zero at
        // -power / (F²/m + torque · I⁻¹ torque). Stop short of that point so
        // one explicit tick cannot reverse a light wing through its own drag.
        let loss = -v_dot(self.force, velocity) - v_dot(self.torque, omega);
        let rate = v_dot(self.force, self.force) / mass.total_mass
            + v_dot(self.torque, mass.angular_response(self.torque));
        if dt * rate > 0.7 * loss && rate > 0. {
            let scale = 0.7 * loss.max(0.) / (dt * rate);
            self.force = v_scale(self.force, scale);
            self.torque = v_scale(self.torque, scale);
            self.lift = v_scale(self.lift, scale);
        }
    }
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
    gyro_axes: Option<&mut Vec<(Pos, Vec3)>>,
) -> AeroResult {
    let input = input.clamped();
    let rho = air_density(world_y);
    let vel_local = quat_rotate_inv(orientation, velocity_world);
    let speed = v_len(vel_local);
    let up_local = quat_rotate_inv(orientation, [0., 1., 0.]);
    let dt = blades.as_ref().map_or(0.05, |(_, dt)| *dt);
    let mut surfaces = Vec::new();
    let mut peak_speed_sq = 0_f64;

    let mut force_local = [0.0_f64; 3];
    let mut torque_local = [0.0_f64; 3];

    let mut engines = 0_usize;
    let mut propellers = 0_usize;
    let mut next_gyros = Vec::new();
    let mut helms = 0_usize;
    let mut drag_area_total = 0.0_f64;

    for cell in blocks {
        let info = catalog::classify(&cell.id);
        // Canvas drag is resolved at each sail. Bare frames remain hull area.
        if info.role == BlockRole::Sail && cell.id != "create:sail_frame" {
            continue;
        }
        drag_area_total += info.drag_area;
        match info.role {
            BlockRole::Engine => engines += 1,
            BlockRole::Helm => helms += 1,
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
                if crate::aviate::hub_limit(&cell.id).is_some() {
                    // A modular hub has no auxiliary pilot drive. A stopped
                    // assembly still resists axial flow through installed blades.
                    let rotor = cell
                        .machine
                        .as_deref()
                        .and_then(|m| m.rotor)
                        .unwrap_or_default();
                    let target = net.drives.get(&cell.local).copied().unwrap_or(0.);
                    let rpm = if let Some((old, _)) = &blades {
                        let last = old
                            .iter()
                            .find(|(pos, _)| *pos == cell.local)
                            .map_or(0., |(_, rpm)| *rpm);
                        let change = (10. * dt * 20.) as f32;
                        let rpm = last + (target - last).clamp(-change, change);
                        next_blades.push((cell.local, rpm));
                        rpm
                    } else {
                        target
                    };
                    let axis = cell.facing.unit();
                    let flow = v_dot(v_add(vel_local, v_cross(omega_local, r)), axis);
                    let density = air_density(world_y + v_dot(up_local, r));
                    // Sable force units follow the same scale as block mass.
                    let thrust = rotor.thrust_per_rpm
                        * f64::from(rpm)
                        * catalog::DEFAULT_BLOCK_MASS_KG
                        * density;
                    let drag = rotor.drag * flow * density;
                    let force = v_scale(axis, thrust - drag);
                    force_local = v_add(force_local, force);
                    torque_local = v_add(torque_local, v_cross(r, force));
                    total_thrust_n += thrust.abs();
                    propellers += usize::from(thrust != 0.);
                    continue;
                }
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
                let count = net.rotor_sails.get(&cell.local).copied().unwrap_or(0);
                let bearing = propeller_bearing(&cell.id);
                // A gyro follows gravity only with assembled canvas. Redstone
                // recentres the joint without disconnecting its kinetic shaft.
                let axis = if role == BlockRole::GyroPropeller && count > 0 {
                    let normal = cell.facing.unit();
                    let prior = gyro_axes
                        .as_ref()
                        .map(|axes| (crate::gyro::lookup(axes, cell.local).unwrap_or(normal), dt));
                    let powered =
                        cell.powered || net.signals.get(&cell.local).copied().unwrap_or(0) > 0;
                    let axis = crate::gyro::advance(normal, up_local, drive * 64., powered, prior);
                    next_gyros.push((cell.local, axis));
                    axis
                } else {
                    propeller_axis(cell, up_local)
                };
                let response = if bearing && count > 0 {
                    // Match a 0.4 / sqrt(totalSailPower) blend at 20 TPS.
                    (1. - (1. - 0.4 / (count as f64).sqrt()).powf(dt * 20.)) as f32
                } else if bearing {
                    1.
                } else {
                    response
                };
                // BasePropellerBlockEntity approaches shaft speed by 15% per
                // tick. Large bearings have a different, sail-dependent law.
                if let Some((old, _)) = &blades
                    && (bearing
                        || matches!(
                            cell.id.as_str(),
                            "aeronautics:wooden_propeller"
                                | "aeronautics:andesite_propeller"
                                | "aeronautics:smart_propeller"
                        ))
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
                if bearing {
                    // Preserve the port's 5.2 kN reference at four sails while
                    // using getThrust's N^1.5 scaling. A bare shaft still spins.
                    drive *= (count as f64 / 4.).powf(1.5);
                }
                if drive == 0.0 {
                    continue;
                }
                propellers += 1;
                // Pressure is sampled at the motor, including its height
                // relative to the centre of mass when the craft banks.
                let mag = 5_200.0 * drive * air_density(world_y + v_dot(up_local, r));
                total_thrust_n += mag.abs();
                let f = v_scale(axis, mag);
                force_local = v_add(force_local, f);
                // Dampen off-center propeller torque by 75% so slightly asymmetric airships remain flyable.
                torque_local = v_add(torque_local, v_scale(v_cross(r, f), 0.25));
            }
            BlockRole::SteamVent => {
                let active = if let Some(&volume) = net.steam_volumes.get(&cell.local) {
                    (volume / crate::buoyancy::STEAM_VENT_CAPACITY as f64).clamp(0., 1.)
                } else if let Some(&level) = net.steam_signals.get(&cell.local) {
                    f64::from(level) / 15.
                } else if cell.powered || net.signals.contains_key(&cell.local) {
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
            BlockRole::Sail
                if cell.id != "create:sail_frame" && !net.rotating_canvas.contains(&cell.local) =>
            {
                // In a turn the outside wing moves faster than the hull centre.
                // Measure airflow at this surface before limiting its authority.
                let local_flow = v_add(vel_local, v_cross(omega_local, r));
                peak_speed_sq = peak_speed_sq.max(v_dot(local_flow, local_flow));
                surfaces.push((cell, r));
                let fwd_speed = (-local_flow[2]).clamp(0., 24.);
                if fwd_speed > 0.5 {
                    let lift_y = (-r[2] * f64::from(input.pitch) + r[0] * f64::from(input.roll))
                        * 42.0
                        * rho
                        * fwd_speed;
                    let rudder_x = r[2] * f64::from(input.yaw) * 32.0 * rho * fwd_speed;
                    let f = [
                        rudder_x.clamp(-3_500.0, 3_500.0) * cell.facing.unit()[0].abs(),
                        lift_y.clamp(-4_500.0, 4_500.0) * cell.facing.unit()[1].abs(),
                        0.0,
                    ];
                    torque_local = v_add(torque_local, v_scale(v_cross(r, f), 0.35));
                }
            }
            _ => {}
        }
    }

    if let Some(axes) = gyro_axes {
        next_gyros.sort_unstable_by_key(|(pos, _)| *pos);
        *axes = next_gyros;
    }
    if let Some((speeds, _)) = blades {
        next_blades.sort_unstable_by_key(|(pos, _)| *pos);
        *speeds = next_blades;
    }

    let vertical_thrust_n = v_dot(force_local, up_local);
    let mut wing_lift_n = 0.;
    if !surfaces.is_empty() {
        let sails = SailLoads::integrate(
            &surfaces,
            peak_speed_sq.sqrt(),
            mass,
            vel_local,
            omega_local,
            rho,
            dt,
        );
        force_local = v_add(force_local, sails.force);
        torque_local = v_add(torque_local, sails.torque);
        wing_lift_n = v_dot(sails.lift, up_local);
    }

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

    // Sail control torque already depends on speed, area and arm above.
    let authority = 1.0 + (helms as f64) * 0.35;
    let mut target = [
        f64::from(input.pitch) * 1.4 * authority,
        f64::from(input.yaw) * 1.6 * authority,
        f64::from(input.roll) * 1.3 * authority,
    ];

    // Upright righting spring + strong angular damping keeps vessels controllable without uncontrollable spin.
    let righting = v_cross([0.0, 1.0, 0.0], up_local);
    // Align body +Y back toward world +Y when pitch/roll aren't actively held.
    let righting_strength = if input.pitch.abs() < 0.05 && input.roll.abs() < 0.05 {
        2.6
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
        vertical_thrust_n,
        wing_lift_n,
        active_propellers: propellers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Facing;

    #[test]
    fn a_bearing_counts_only_front_connected_canvas_in_its_plane() {
        for facing in [
            Facing::East,
            Facing::West,
            Facing::Up,
            Facing::Down,
            Facing::North,
            Facing::South,
        ] {
            let axis = facing.unit().map(|v| v as i32);
            let k = axis.iter().position(|&v| v == 0).unwrap();
            let mut tip = axis;
            tip[k] += 1;
            let mut unrelated = tip;
            unrelated[k] += 2;
            let blocks = [
                (
                    0,
                    [0; 3],
                    "aeronautics:gyroscopic_propeller_bearing",
                    facing,
                ),
                (1, axis, "simulated:white_symmetric_sail", facing),
                (2, tip, "create:red_sail", facing),
                (3, axis.map(|v| v * 2), "create:sail_frame", facing),
                (
                    4,
                    axis.map(|v| -v),
                    "simulated:white_symmetric_sail",
                    facing,
                ),
                (5, unrelated, "minecraft:red_wool", facing),
            ];
            assert_eq!(sail_rotors(blocks.into_iter()), vec![(0, vec![1, 2])]);
        }
    }

    #[test]
    fn a_gyro_turns_its_thrust_towards_world_up_until_locked_or_detached() {
        let mut blocks = vec![
            BlockCell::new([0; 3], crate::gyro::BEARING, Facing::East),
            BlockCell::new([1, 0, 0], "simulated:white_symmetric_sail", Facing::East),
        ];
        let mut axes = Vec::new();
        let run = |blocks: &[BlockCell], powered: bool, axes: &mut Vec<_>| {
            let mass = crate::mass::compute_mass_properties(blocks);
            let mut net = crate::onboard::evaluate_onboard(blocks, 64., 0.);
            net.drives.insert([0; 3], 64.);
            if powered {
                net.signals.insert([0; 3], 1);
            }
            step_driven(
                64.,
                [0.; 3],
                crate::IDENTITY_QUAT,
                [0.; 3],
                &mass,
                blocks,
                PilotInput::default(),
                &net,
                None,
                Some(axes),
            )
        };
        let first = run(&blocks, false, &mut axes);
        assert!(
            first.vertical_thrust_n > 0. && first.vertical_thrust_n < 0.051 * first.total_thrust_n
        );
        for _ in 0..5 {
            run(&blocks, false, &mut axes);
        }
        let lift = run(&blocks, false, &mut axes);
        assert!((lift.vertical_thrust_n / lift.total_thrust_n - 0.206924).abs() < 1e-5);
        for _ in 0..5 {
            run(&blocks, true, &mut axes);
        }
        assert_eq!(run(&blocks, true, &mut axes).vertical_thrust_n, 0.);
        blocks.pop();
        assert_eq!(run(&blocks, false, &mut axes).active_propellers, 0);
        assert!(axes.is_empty());
    }

    #[test]
    fn rotor_push_and_spin_up_depend_on_canvas_but_an_empty_plate_only_spins() {
        for n in [0, 1, 4] {
            let mut blocks = vec![BlockCell::new(
                [0; 3],
                "aeronautics:propeller_bearing",
                Facing::Up,
            )];
            for x in 0..n {
                blocks.push(BlockCell::new(
                    [x, 1, 0],
                    "simulated:blue_symmetric_sail",
                    Facing::Up,
                ));
            }
            let mass = crate::mass::compute_mass_properties(&blocks);
            let mut net = crate::onboard::evaluate_onboard(&blocks, 64., 0.);
            assert_eq!(net.rotating_canvas.len(), n as usize);
            net.drives.insert([0; 3], 64.);
            let mut speeds = Vec::new();
            let result = step_driven(
                64. + mass.center_of_mass[1] - 0.5,
                [0.; 3],
                crate::IDENTITY_QUAT,
                [0.; 3],
                &mass,
                &blocks,
                PilotInput::default(),
                &net,
                Some((&mut speeds, 0.05)),
                None,
            );
            let blend = if n == 0 {
                1.
            } else {
                0.4 / f64::from(n).sqrt()
            };
            assert!((f64::from(speeds[0].1) - 64. * blend).abs() < 1e-5);
            assert_eq!(result.active_propellers, usize::from(n > 0));
            let expected = 5200. * blend * (f64::from(n) / 4.).powf(1.5);
            assert!((result.vertical_thrust_n - expected).abs() < 1e-3);
        }
    }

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
            // Keep the propeller socket at sea level as the brake rig changes mass.
            step_aero(
                64. + mass.center_of_mass[1] - 0.5,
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
            BlockCell::new([4, 0, 0], "simulated:white_symmetric_sail", Facing::Up),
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
            BlockCell::new([0, 0, 3], "simulated:white_symmetric_sail", Facing::Up),
            BlockCell::new([3, 0, 0], "simulated:white_symmetric_sail", Facing::Up),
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
        assert!(pitch_res.torque_local[0] > 0.0 && pitch_res.wing_lift_n == 0.0);
        assert!(roll_res.torque_local[2] > 0.0);
    }

    fn flight(
        blocks: &[BlockCell],
        velocity: Vec3,
        q: Quat,
        omega: Vec3,
        throttle: f32,
    ) -> AeroResult {
        step_aero(
            64.,
            velocity,
            q,
            omega,
            &crate::mass::compute_mass_properties(blocks),
            blocks,
            PilotInput {
                throttle,
                ..Default::default()
            },
        )
    }

    #[test]
    fn symmetric_sails_only_resist_motion_through_their_plane_on_each_axis() {
        for facing in [Facing::East, Facing::Up, Facing::North] {
            let sail = BlockCell::new([0; 3], "simulated:red_symmetric_sail", facing);
            let n = facing.unit();
            let evaluate = |v| {
                flight(
                    std::slice::from_ref(&sail),
                    v,
                    crate::IDENTITY_QUAT,
                    [0.; 3],
                    0.,
                )
            };
            let parallel = evaluate(v_cross(n, [5., 5., 5.]));
            assert_eq!(parallel.force_world, [0.; 3]);
            assert_eq!(parallel.wing_lift_n, 0.);
            let forward = evaluate(v_scale(n, 3.));
            let reverse = evaluate(v_scale(n, -3.));
            assert!(v_dot(forward.force_world, n) < 0.);
            assert_eq!(v_cross(forward.force_world, n), [0.; 3]);
            assert_eq!(reverse.force_world, v_scale(forward.force_world, -1.));
            assert_eq!(forward.wing_lift_n, 0.);
        }
    }

    #[test]
    fn bare_frames_do_not_generate_wing_lift_or_sail_steering() {
        let blocks = [BlockCell::new([0; 3], "create:sail_frame", Facing::Up)];
        let a = flight(&blocks, [0., 0., -8.], crate::IDENTITY_QUAT, [0.; 3], 0.);
        assert_eq!(a.wing_lift_n, 0.);
        assert_eq!(a.force_world[1], 0.);
        assert!(a.force_world[2] > 0.);
    }

    #[test]
    fn regular_sails_have_a_signed_lift_normal_and_a_centre_of_pressure() {
        let run = |x, facing, q| {
            let blocks = [
                BlockCell::new([0; 3], "minecraft:stone", Facing::North),
                BlockCell::new([x, 0, 0], "create:white_sail", facing),
            ];
            flight(&blocks, [0., 0., -8.], q, [0.; 3], 0.)
        };
        let right = run(3, Facing::Up, crate::IDENTITY_QUAT);
        let left = run(-3, Facing::Up, crate::IDENTITY_QUAT);
        let down = run(3, Facing::Down, crate::IDENTITY_QUAT);
        assert!(right.wing_lift_n > 0. && right.torque_local[2] > 0.);
        assert_eq!(right.force_world, left.force_world);
        assert_eq!(right.torque_local[2], -left.torque_local[2]);
        assert_eq!(right.wing_lift_n, -down.wing_lift_n);
        let fin = run(3, Facing::East, crate::IDENTITY_QUAT);
        assert!(fin.force_world[0] > 0. && fin.wing_lift_n.abs() < 1e-8);
        let inverted = run(
            3,
            Facing::Up,
            crate::quat_from_euler(0., 0., std::f64::consts::PI),
        );
        assert!((inverted.wing_lift_n + right.wing_lift_n).abs() < 1e-8);
    }

    #[test]
    fn control_surfaces_only_steer_in_their_plane_of_action_with_forward_flow() {
        let steering = |id: &str, facing, speed: f64| {
            let blocks = [
                BlockCell::new([0; 3], "minecraft:stone", Facing::North),
                BlockCell::new([0, 0, 4], id, facing),
            ];
            let mass = crate::mass::compute_mass_properties(&blocks);
            let response = |input| {
                let loads = step_aero(
                    64.,
                    [0., 0., -speed],
                    crate::IDENTITY_QUAT,
                    [0.; 3],
                    &mass,
                    &blocks,
                    input,
                );
                mass.angular_response(loads.torque_local)
            };
            v_sub(
                response(PilotInput {
                    pitch: 1.,
                    yaw: 1.,
                    ..Default::default()
                }),
                response(PilotInput::default()),
            )
        };
        let id = "simulated:red_symmetric_sail";
        let baseline = steering("create:sail_frame", Facing::Up, 10.);
        let pitch = steering(id, Facing::Up, 10.);
        let yaw = steering(id, Facing::West, 10.);
        assert!(pitch[0] > baseline[0] && yaw[1] > baseline[1]);
        assert_eq!(pitch[1], baseline[1]);
        assert_eq!(yaw[0], baseline[0]);
        assert_eq!(steering(id, Facing::North, 10.), baseline);
        for speed in [-10., 0., 0.5] {
            assert_eq!(steering(id, Facing::Up, speed), baseline);
            assert_eq!(steering(id, Facing::East, speed), baseline);
        }
    }

    #[test]
    fn regular_sails_oppose_a_steep_climb_and_cushion_descent() {
        let blocks = [
            BlockCell::new([0; 3], "minecraft:stone", Facing::North),
            BlockCell::new([-1, 0, 0], "create:yellow_sail", Facing::Up),
            BlockCell::new([1, 0, 0], "create:yellow_sail", Facing::Up),
        ];
        let force =
            |dy| flight(&blocks, [0., dy, -10.], crate::IDENTITY_QUAT, [0.; 3], 0.).force_world[1];
        assert!(force(-4.) > force(0.) && force(0.) > 0. && force(4.) < 0.);
    }

    #[test]
    fn symmetric_tips_damp_roll_even_with_a_stationary_centre() {
        let blocks =
            [-4, 4].map(|x| BlockCell::new([x, 0, 0], "simulated:blue_symmetric_sail", Facing::Up));
        let mass = crate::mass::compute_mass_properties(&blocks);
        for rate in [-2., 2.] {
            let a = flight(&blocks, [0.; 3], crate::IDENTITY_QUAT, [0., 0., rate], 0.);
            assert_eq!(a.force_world, [0.; 3]);
            let roll = mass.angular_response(a.torque_local)[2];
            assert!(
                roll / rate < -3.2,
                "sail drag should add to hull damping, got {roll}"
            );
        }
    }

    #[test]
    fn pressure_is_sampled_at_each_rotor_in_world_space() {
        let props = [-5, 5]
            .map(|x| BlockCell::new([x, 0, 0], "aeronautics:wooden_propeller", Facing::North));
        let q = crate::quat_from_euler(0., 0., std::f64::consts::FRAC_PI_2);
        let banked = flight(&props, [0.; 3], q, [0.; 3], 1.);
        let upright = flight(&props, [0.; 3], crate::IDENTITY_QUAT, [0.; 3], 1.);
        let base = upright.total_thrust_n * 0.5;
        assert_eq!(upright.torque_local[1], 0.);
        assert!(
            (banked.total_thrust_n - base * (air_density(59.) + air_density(69.))).abs() < 1e-8
        );
        assert!(
            (banked.torque_local[1] - 1.25 * base * (air_density(69.) - air_density(59.))).abs()
                < 1e-8
        );
    }

    #[test]
    fn sail_loads_cannot_add_energy_even_on_a_light_asymmetric_wing() {
        let blocks = [
            BlockCell::new([-6, 0, 2], "create:red_sail", Facing::Up),
            BlockCell::new([1, 2, -4], "simulated:white_symmetric_sail", Facing::East),
            BlockCell::new([3, -1, 1], "create:blue_sail", Facing::North),
        ];
        let mass = crate::mass::compute_mass_properties(&blocks);
        let omega = [2., -1., 0.2];
        for dy in [-16., 0., 3., 12.] {
            let velocity = [4., dy, -32.];
            let mut loads = SailLoads::default();
            for b in &blocks {
                let r = v_sub(b.local.map(|v| f64::from(v) + 0.5), mass.center_of_mass);
                loads.add(b, r, v_add(velocity, v_cross(omega, r)), 1.3);
            }
            let dt = 0.1;
            loads.limit(&mass, velocity, omega, dt);
            let energy =
                |v, w| mass.total_mass * v_dot(v, v) + v_dot(w, mass.torque_for_acceleration(w));
            let v = v_add(velocity, v_scale(loads.force, dt / mass.total_mass));
            let w = v_add(omega, v_scale(mass.angular_response(loads.torque), dt));
            assert!(energy(v, w) < energy(velocity, omega));
        }
    }

    #[test]
    fn a_smart_hinge_with_no_preferred_side_stays_neutral() {
        for axis_x in [false, true] {
            let mut vertical_pin = [0.; 3];
            vertical_pin[if axis_x { 2 } else { 0 }] = 1.;
            for up in [vertical_pin, [1e-15, -1., -1e-15]] {
                for ceiling in [false, true] {
                    assert_eq!(smart_tilt(up, axis_x, ceiling), crate::IDENTITY_QUAT);
                }
            }
        }
    }

    #[test]
    fn nose_rotor_tracks_the_horizon_without_turning_into_vertical_lift() {
        for face in [Facing::North, Facing::East, Facing::West, Facing::South] {
            let rotor = BlockCell::new([0; 3], "aeronautics:smart_propeller", face);
            assert_eq!(propeller_axis(&rotor, [0., 1., 0.]), face.unit());
            let up = v_add([0., 0.8, 0.], v_scale(face.unit(), 0.6));
            let axis = propeller_axis(&rotor, up);
            assert!(v_dot(axis, up).abs() < 1e-8 && v_dot(axis, face.unit()) > 0.79);
        }
    }

    #[test]
    fn smart_propeller_compensates_one_axis_with_a_forty_five_degree_stop() {
        let prop = |axis: &str, facing, pitch: f64, roll: f64, throttle| {
            let mut rotor = BlockCell::new([0; 3], "aeronautics:smart_propeller", facing);
            rotor.machine = Some(Box::new(crate::mass::Machine {
                properties: vec![("axis".into(), axis.into())],
                ..Default::default()
            }));
            let q = crate::quat_from_euler(0., pitch.to_radians(), roll.to_radians());
            let a = flight(&[rotor], [0.; 3], q, [0.; 3], throttle);
            v_scale(a.force_world, a.total_thrust_n.recip())
        };
        for (axis, pitch, roll) in [("x", 0., -30.), ("z", 30., 0.)] {
            assert!((prop(axis, Facing::Up, pitch, roll, 1.)[1] - 1.).abs() < 1e-9);
            assert!((prop(axis, Facing::Up, pitch, roll, -1.)[1] + 1.).abs() < 1e-9);
            assert!(
                (prop(axis, Facing::Up, roll, pitch, 1.)[1] - 30_f64.to_radians().cos()).abs()
                    < 1e-9
            );
            assert!(
                (prop(axis, Facing::Up, pitch * 2., roll * 2., 1.)[1] - 15_f64.to_radians().cos())
                    .abs()
                    < 1e-9
            );
            assert!((prop(axis, Facing::Down, pitch, roll, 1.)[1] + 0.5).abs() < 1e-9);
        }
    }
}
