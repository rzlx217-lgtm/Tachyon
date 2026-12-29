//! Offroad raycast wheel suspension, traction drive, steering, and lateral grip friction.

use crate::aero::PilotInput;
use crate::catalog::{DEFAULT_BLOCK_MASS_KG, TireKind};
use crate::mass::{BlockCell, MassProperties};
use crate::math::{Pos, Quat, Vec3, quat_rotate, quat_rotate_inv, v_add, v_cross, v_dot, v_scale};

pub const STRENGTH: std::ops::RangeInclusive<i32> = 5..=180;
pub const DEFAULT_STRENGTH: i32 = 10;

/// WheelMountBlock.hasShaftTowards exposes only the rear axle. Use the
/// same Create stress load for a mounted wheel in either network.
pub fn mount_node(facing: create_kinetics::Dir) -> create_kinetics::Node {
    create_kinetics::Node {
        impact: 4.,
        ..create_kinetics::Node::passive(create_kinetics::Kind::shafts(&[facing.opposite()]))
    }
}

/// Old vessel saves store a multiplier. Keep that representation while the
/// block entity and Create's board use integral suspension strength.
pub fn strength(cell: &BlockCell) -> i32 {
    let multiplier = cell.suspension_stiffness;
    if multiplier.is_finite() && multiplier > 0. {
        ((multiplier * DEFAULT_STRENGTH as f32).round() as i32)
            .clamp(*STRENGTH.start(), *STRENGTH.end())
    } else {
        DEFAULT_STRENGTH
    }
}

// Sable MassData.getInverseNormalMass at the hub. The impulse acts along
// vessel up, even when the terrain face used for the final force is tilted.
fn wheel_load(mass: &MassProperties, arm: Vec3, cell: &BlockCell) -> f64 {
    let moment = v_cross(arm, [0., 1., 0.]);
    let inv_mass = mass.total_mass.recip() + v_dot(moment, mass.angular_response(moment));
    inv_mass
        .recip()
        .min(f64::from(strength(cell)) * DEFAULT_BLOCK_MASS_KG)
}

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

/// Transient server state. Only the integrated angle goes onto the wire.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelMotion {
    pub local: Pos,
    pub contact: Option<Vec3>,
    rate: f32,
}

/// Result of one ground-wheel suspension & drive evaluation step.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WheelSummary {
    pub grounded_wheels: usize,
    pub total_wheels: usize,
    pub force_world: Vec3,
    pub torque_local: Vec3,
    pub wheel_states: Vec<WheelVisualState>,
    pub motion: Vec<WheelMotion>,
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
        &[],
        &crate::onboard::evaluate_onboard(
            blocks,
            body_pos[1] + mass.center_of_mass[1],
            crate::math::v_len(body_vel),
        ),
        |origin, down, length| raycast_ground(origin, down, length, is_solid),
    )
}

/// Friction comes from the block that owns the selected collision shape.
/// The simple solid-block probe has no surface data and assumes normal grip.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WheelContact {
    pub distance: f64,
    pub friction: f64,
    pub normal: Option<Vec3>,
}

impl From<f64> for WheelContact {
    fn from(distance: f64) -> Self {
        Self {
            distance,
            friction: 1.,
            normal: None,
        }
    }
}

impl WheelContact {
    fn grip(self) -> f64 {
        // Offroad's fudgeFriction retains some traction even on ice. All
        // ten bundled tires specify a minimum friction of zero.
        match self.friction {
            f if !f.is_finite() || f < 0. => 1.,
            f if f < 1. => 0.1 + 0.9 * f,
            f => f,
        }
    }
}

// Cast in Offroad's order, from the negative to the positive rolling axis.
// The shortest valid distance controls extension. WheelMountBlockEntity uses
// the last accepted ray's face and material, even when another ray is shorter.
fn terrain_contact<C: Into<WheelContact>>(
    hub: Vec3,
    rolling_axis: Vec3,
    down: Vec3,
    reach: f64,
    cast: &impl Fn(Vec3, Vec3, f64) -> Option<C>,
) -> Option<(WheelContact, Vec3)> {
    let mut selected = None;
    let mut point = hub;
    let mut nearest = 5.0_f64;
    for offset in [-1., 0., 1.] {
        let origin = v_add(hub, v_scale(rolling_axis, offset));
        let Some(mut hit) = cast(origin, down, 5.).map(Into::into) else {
            continue;
        };
        if !(0.05..=5.).contains(&hit.distance) || hit.normal.is_some_and(|n| v_dot(n, down) > -0.5)
        {
            continue;
        }
        // On flat ground prefer the middle ray. A ledge may only be under
        // one of the outer rays, so keep its hit independently of material.
        if selected.is_none() || hit.distance < nearest || (hit.distance == nearest && offset == 0.)
        {
            nearest = hit.distance;
            point = v_add(origin, v_scale(down, nearest));
        }
        hit.distance = nearest;
        selected = Some(hit);
    }
    selected
        .filter(|hit| hit.distance <= reach + 0.25)
        .map(|hit| (hit, point))
}

pub(crate) fn step_with_raycast<C: Into<WheelContact>>(
    body_pos: Vec3,
    body_vel: Vec3,
    orientation: Quat,
    omega_local: Vec3,
    mass: &MassProperties,
    blocks: &[BlockCell],
    input: PilotInput,
    dt: f64,
    prev_visuals: &[WheelVisualState],
    prev_motion: &[WheelMotion],
    net: &crate::onboard::OnboardNetworkState,
    cast: impl Fn(Vec3, Vec3, f64) -> Option<C>,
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
    let mut motion = Vec::with_capacity(total_wheels);
    let omega_world = quat_rotate(orientation, omega_local);
    let tau = std::f32::consts::TAU;

    for (index, (cell, tire)) in wheels.into_iter().enumerate() {
        // WheelMountBlockEntity applies both suspension and tire forces at
        // the centre of the cell in front of the mount, in the vessel frame.
        let local_center = v_add(cell.local.map(|n| f64::from(n) + 0.5), cell.facing.unit());
        let r_local = [
            local_center[0] - mass.center_of_mass[0],
            local_center[1] - mass.center_of_mass[1],
            local_center[2] - mass.center_of_mass[2],
        ];
        let r_world = quat_rotate(orientation, r_local);
        let hub_world = v_add(v_add(body_pos, mass.center_of_mass), r_world);
        let rest_len = tire.rest_length();

        let is_front = !has_front_back_split || r_local[2] < -0.05;
        let prev = prev_visuals
            .get(index)
            .filter(|w| w.local == cell.local)
            .or_else(|| prev_visuals.iter().find(|w| w.local == cell.local));
        let prev_rate = prev_motion
            .get(index)
            .filter(|w| w.local == cell.local)
            .or_else(|| prev_motion.iter().find(|w| w.local == cell.local))
            .map_or(0., |w| w.rate);
        let prev_spin = prev.map_or(0., |w| w.spin_rad);
        let prev_yaw = prev.map_or(0., |w| w.steer_rad);
        let (signal, brake) = net
            .wheel_inputs
            .get(&cell.local)
            .copied()
            .unwrap_or_default();
        let target = if signal != 0 {
            -f32::from(signal) / 15. * std::f32::consts::FRAC_PI_6
        } else if is_front {
            input.yaw * max_steer_rad
        } else {
            0.
        };
        // A 40% interpolation at 20 TPS, independent of physics substeps.
        let steer_rad = target + (prev_yaw - target) * 0.6_f32.powf((20. * dt) as f32);
        let brake = if input.brake || net.redstone_brake {
            1.
        } else {
            f32::from(brake) / 15.
        };
        let (s, c) = f64::from(steer_rad).sin_cos();
        let forward = if cell.facing.unit()[0] != 0. {
            [-s, 0., -c]
        } else {
            [c, 0., -s]
        };
        let across = [-forward[2], 0., forward[0]];

        // Velocity at wheel contact patch = v_cm + R * (omega x r)
        let patch_vel = v_add(body_vel, v_cross(omega_world, r_world));
        let vel_local = quat_rotate_inv(orientation, patch_vel);

        let rpm = net.drives.get(&cell.local).copied();
        let rolling_speed = v_dot(vel_local, forward);
        let axle_x = cell.facing.unit()[0] != 0.;
        let rolling_axis = if axle_x {
            v_scale(forward, -1.)
        } else {
            forward
        };
        let terrain = terrain_contact(
            hub_world,
            quat_rotate(orientation, rolling_axis),
            down_world,
            rest_len,
            &cast,
        );
        // Offroad's animation drops contact at full extension. Forces have
        // an additional quarter block of reach, which must not raise dust.
        let touching = terrain.filter(|(hit, _)| hit.distance <= rest_len);
        let compression = touching.map_or(0., |(hit, _)| rest_len - hit.distance);
        let shaft_rpm = rpm.unwrap_or(0.) * if axle_x { -1. } else { 1. };
        let shaft_rate = shaft_rpm * tau / 60. * (1. - brake);
        let coast = shaft_rate + (prev_rate - shaft_rate) * 0.8_f32.powf((20. * dt) as f32);
        let rate = touching.map_or(coast, |(hit, _)| {
            let rolling = (-v_dot(vel_local, rolling_axis) / tire.radius()) as f32;
            let grip = hit.grip().min(1.) as f32;
            (1. - grip) * coast + grip * rolling
        });
        motion.push(WheelMotion {
            local: cell.local,
            contact: touching.map(|(_, point)| point),
            rate,
        });
        wheel_states.push(WheelVisualState {
            local: cell.local,
            compression: compression as f32,
            rest_length: rest_len as f32,
            steer_rad,
            spin_rad: (prev_spin + rate * dt as f32).rem_euclid(tau),
            grounded: touching.is_some(),
        });
        let Some((contact, _)) = terrain else {
            continue;
        };
        grounded_wheels += 1;

        // Offroad offsets the measured gap by a sixth of the stroke before
        // clamping. Damping still acts during rebound and in the contact margin.
        let stroke = (compression - TireKind::TRAVEL / 6.).clamp(0., TireKind::TRAVEL);
        let scale = 10. * wheel_load(mass, r_local, cell);
        let spring_f = (40. * stroke - vel_local[1]) * scale;

        // A positive X shaft drives along +Z, a positive Z shaft along -X.
        // Pilot-only rovers retain Tachyon's independent throttle control.
        let drive_force = if let Some(rpm) = rpm {
            -f64::from(rpm) * 1.75 * DEFAULT_BLOCK_MASS_KG
        } else {
            f64::from(input.throttle) * tire.max_drive_force() * drive_scale
        };
        let brake = f64::from(brake);
        let rolling_drag = -rolling_speed * (0.075 + 0.3 * brake) * 2. * scale;
        let grip = contact.grip();
        let lateral_f = -v_dot(vel_local, across) * 1.2 * scale * grip;
        let traction = v_add(
            v_scale(across, lateral_f),
            v_scale(
                forward,
                (drive_force * (1. - brake) + rolling_drag) * grip.min(1.),
            ),
        );
        let support = contact
            .normal
            .map_or([0., 1., 0.], |normal| quat_rotate_inv(orientation, normal));
        let wheel_force_local = v_add(traction, v_scale(support, spring_f));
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
        motion,
    }
}

/// First intersection along a suspension ray. Each axis clips the same distance
/// interval; this also catches a contact thinner than a wheel's sampling stride.
pub(crate) fn raycast_shapes<S: AsRef<[[f64; 6]]>>(
    origin: Vec3,
    down: Vec3,
    length: f64,
    shapes: &impl Fn(Pos) -> S,
    friction: &dyn Fn(Pos) -> f64,
) -> Option<WheelContact> {
    let end = v_add(origin, v_scale(down, length));
    let lo = [0, 1, 2].map(|i| origin[i].min(end[i]).floor() as i32);
    let hi = [0, 1, 2].map(|i| origin[i].max(end[i]).floor() as i32);
    let mut nearest = None;
    let mut limit = length;
    // Walls and fence posts can extend into the cell above their owner.
    for y in lo[1].saturating_sub(1)..=hi[1] {
        for x in lo[0]..=hi[0] {
            for z in lo[2]..=hi[2] {
                let pos = [x, y, z];
                let start = [0, 1, 2].map(|i| origin[i] - f64::from(pos[i]));
                for b in shapes(pos).as_ref() {
                    if let Some((distance, normal)) = ray_box(start, down, limit, b) {
                        limit = distance;
                        nearest = Some((pos, normal));
                    }
                }
            }
        }
    }
    nearest.map(|(owner, normal)| WheelContact {
        distance: limit,
        friction: friction(owner),
        normal: Some(normal),
    })
}

fn ray_box(start: Vec3, direction: Vec3, mut exit: f64, b: &[f64; 6]) -> Option<(f64, Vec3)> {
    let mut entry = 0.0_f64;
    let mut normal = [0.; 3];
    for i in 0..3 {
        if direction[i].abs() < 1e-12 {
            if start[i] < b[i] || start[i] >= b[i + 3] {
                return None;
            }
        } else {
            let a = (b[i] - start[i]) / direction[i];
            let b = (b[i + 3] - start[i]) / direction[i];
            if a.min(b) > entry {
                entry = a.min(b);
                normal = [0.; 3];
                normal[i] = -direction[i].signum();
            }
            exit = exit.min(a.max(b));
            if entry > exit {
                return None;
            }
        }
    }
    Some((entry, normal))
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
    fn tire_like_radii_and_extension_are_independent() {
        let radii = [0.75, 0.96875, 1.25, 2., 1., 1., 1.375, 2.4375, 0.8, 0.7];
        for (tire, radius) in TireKind::ALL.into_iter().zip(radii) {
            assert_eq!(tire.radius(), radius);
            assert_eq!(tire.rest_length(), radius + 0.65);
            assert!((tire.suspension_extension(0.) - 0.65).abs() < 1e-6);
            assert_eq!(tire.suspension_extension(3.), -0.45);
        }
        assert_eq!(TireKind::from_item_id("create:cogwheel"), None);
    }

    #[test]
    fn wheel_signal_steers_on_the_sides_and_brakes_on_top() {
        let mut wheel = BlockCell::new([0; 3], "offroad:wheel_mount", Facing::East);
        wheel.tire = Some(TireKind::Small);
        let signal = |p| BlockCell::new(p, "minecraft:redstone_block", Facing::North);
        let run = |blocks: &[BlockCell], dt, prev: &[WheelVisualState]| {
            let net = crate::onboard::evaluate_onboard(blocks, 64., 0.);
            step_with_raycast(
                [0.; 3],
                [0.; 3],
                crate::IDENTITY_QUAT,
                [0.; 3],
                &crate::mass::compute_mass_properties(blocks),
                blocks,
                PilotInput {
                    throttle: 1.,
                    ..Default::default()
                },
                dt,
                prev,
                &[],
                &net,
                |_, _, _| Some(0.75),
            )
        };
        let mut blocks = vec![wheel, signal([0, 0, 1])];
        let right = run(&blocks, 0.05, &[]);
        assert!((right.wheel_states[0].steer_rad.to_degrees() + 12.).abs() < 1e-4);
        assert!(right.force_world[0] > 0. && right.force_world[2] < 0.);
        let half = run(&blocks, 0.025, &[]);
        let both = run(&blocks, 0.025, &half.wheel_states);
        assert!((both.wheel_states[0].steer_rad - right.wheel_states[0].steer_rad).abs() < 1e-6);
        blocks.push(signal([0, 0, -1]));
        assert_eq!(run(&blocks, 0.05, &[]).wheel_states[0].steer_rad, 0.);
        blocks.remove(1);
        let left = run(&blocks, 0.05, &[]);
        assert_eq!(
            left.wheel_states[0].steer_rad,
            -right.wheel_states[0].steer_rad
        );
        assert!(left.force_world[0] < 0.);
        blocks.push(signal([0, 1, 0]));
        assert_eq!(run(&blocks, 0.05, &[]).force_world[2], 0.);
    }

    #[test]
    fn tire_grip_scales_drive_braking_and_side_slip_but_not_suspension() {
        let mut wheel = BlockCell::new([0; 3], "offroad:wheel_mount", Facing::East);
        wheel.tire = Some(TireKind::Standard);
        let blocks = [wheel];
        let mass = crate::mass::compute_mass_properties(&blocks);
        let run = |friction, brake| {
            step_with_raycast(
                [0.; 3],
                [1., 0., if brake { -2. } else { 0. }],
                crate::IDENTITY_QUAT,
                [0.; 3],
                &mass,
                &blocks,
                PilotInput {
                    throttle: 1.,
                    brake,
                    ..Default::default()
                },
                0.05,
                &[],
                &[],
                &Default::default(),
                |_, _, _| {
                    Some(WheelContact {
                        distance: 1.,
                        friction,
                        normal: None,
                    })
                },
            )
            .force_world
        };
        for brake in [false, true] {
            let stone = run(1., brake);
            assert!(stone[0] < 0. && stone[1] > 0.);
            assert_eq!(stone[2] > 0., brake);
            for (friction, lateral, longitudinal) in
                [(0., 0.1, 0.1), (0.25, 0.325, 0.325), (1.65, 1.65, 1.)]
            {
                let force = run(friction, brake);
                assert!((force[0] / stone[0] - lateral).abs() < 1e-9);
                assert_eq!(force[1], stone[1]);
                assert!((force[2] / stone[2] - longitudinal).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn shaft_drive_and_analog_braking_obey_both_axes_and_the_hub_load() {
        let mass = MassProperties::default();
        let run = |face, rpm, brake| {
            let mut mount = BlockCell::new([0; 3], "offroad:wheel_mount", face);
            mount.tire = Some(TireKind::Standard);
            let mut net = crate::onboard::OnboardNetworkState::default();
            net.drives.insert([0; 3], rpm);
            net.wheel_inputs.insert([0; 3], (0, brake));
            step_with_raycast(
                [0.; 3],
                [2., 0., 2.],
                crate::IDENTITY_QUAT,
                [0.; 3],
                &mass,
                &[mount],
                Default::default(),
                0.05,
                &[],
                &[],
                &net,
                |_, _, _| Some(1_f64),
            )
            .force_world
        };
        // At 50 kg effective mass the lateral reaction is -1200 N and
        // rolling resistance spans -150 to -750 N. 30 RPM supplies 4200 N.
        for (face, drive_axis, rpm) in [
            (Facing::East, 2, 30.),
            (Facing::West, 2, 30.),
            (Facing::South, 0, -30.),
            (Facing::North, 0, -30.),
        ] {
            for (brake, expected) in [(0, 4050.), (5, 2450.), (15, -750.)] {
                let force = run(face, rpm, brake);
                assert!((force[drive_axis] - expected).abs() < 0.001, "{force:?}");
                assert_eq!(force[2 - drive_axis], -1200.);
            }
            assert_eq!(run(face, -rpm, 0)[drive_axis], -4350.);
        }
    }

    #[test]
    fn wheel_spin_blends_braked_shaft_and_tread_motion_at_the_extension_limit() {
        let run = |face, brake, distance, friction, prev: &WheelSummary| {
            let mut wheel = BlockCell::new([0; 3], "offroad:wheel_mount", face);
            wheel.tire = Some(TireKind::WaterWheel);
            let blocks = [wheel];
            let mass = crate::mass::compute_mass_properties(&blocks);
            let mut net = crate::onboard::OnboardNetworkState::default();
            net.drives.insert([0; 3], 60.);
            net.wheel_inputs.insert([0; 3], (0, brake));
            step_with_raycast(
                [0.; 3],
                [-2., 0., 5.],
                crate::IDENTITY_QUAT,
                [0.; 3],
                &mass,
                &blocks,
                Default::default(),
                0.05,
                &prev.wheel_states,
                &prev.motion,
                &net,
                |_, _, _| {
                    Some(WheelContact {
                        distance,
                        friction,
                        normal: None,
                    })
                },
            )
        };
        let idle = WheelSummary::default();
        for (face, sign) in [
            (Facing::East, -1.),
            (Facing::West, -1.),
            (Facing::South, 1.),
            (Facing::North, 1.),
        ] {
            let lifted = run(face, 0, 1.75, 1., &idle);
            assert!(!lifted.wheel_states[0].grounded);
            assert_eq!(lifted.grounded_wheels, 1);
            assert!(lifted.motion[0].contact.is_none());
            let braking = run(face, 15, 3., 1., &lifted);
            // 60 RPM means 18 degrees per tick. First take 20%, then retain 80% when braking.
            for (state, deg) in [(&lifted, 3.6_f32), (&braking, 6.48)] {
                let expected = (sign * deg).rem_euclid(360.);
                assert!((state.wheel_states[0].spin_rad.to_degrees() - expected).abs() < 1e-4);
            }
        }
        let spin = |friction| run(Facing::North, 0, 1.65, friction, &idle).wheel_states[0].spin_rad;
        assert!((spin(1.) - 0.1).abs() < 1e-6);
        assert!((spin(1.65) - 0.1).abs() < 1e-6);
        assert!((spin(0.) - 0.06654867).abs() < 1e-6);
    }

    #[test]
    fn nearest_shape_supplies_friction_even_above_the_owning_block() {
        let shapes = |p: Pos| -> &[[f64; 6]] {
            match p {
                [0, 0, 0] => &[[0., 0., 0., 1., 1., 1.]],
                [0, 1, 0] => &[[0.375, 0., 0.375, 0.625, 1.5, 0.625]],
                _ => &[],
            }
        };
        let cast = |x| {
            raycast_shapes(
                [x, 3., 0.5],
                [0., -1., 0.],
                2.5,
                &shapes,
                &|owner| match owner {
                    [0, 1, 0] => 0.25,
                    [0, 0, 0] => 1.,
                    _ => panic!("unexpected owner {owner:?}"),
                },
            )
            .unwrap()
        };
        let post = cast(0.5);
        assert_eq!((post.distance, post.friction), (0.5, 0.25));
        let floor = cast(0.1);
        assert_eq!((floor.distance, floor.friction), (2., 1.));
    }

    #[test]
    fn steering_turns_the_leading_and_trailing_probes_with_the_vessel() {
        let mut wheel = BlockCell::new([0; 3], "offroad:wheel_mount", Facing::East);
        wheel.tire = Some(TireKind::Standard);
        let blocks = [wheel];
        let mut net = crate::onboard::OnboardNetworkState::default();
        net.wheel_inputs.insert([0; 3], (15, 0));
        let mass = crate::mass::compute_mass_properties(&blocks);
        // After a quarter turn the hub is at (0.5, 1.5, -0.5).
        // One tick of right steering rotates the two offsets by -12 degrees.
        let run = |side: f64| {
            step_with_raycast(
                [0., 1., 0.],
                [0.; 3],
                crate::math::quat_from_euler(std::f64::consts::FRAC_PI_2, 0., 0.),
                [0.; 3],
                &mass,
                &blocks,
                PilotInput::default(),
                0.05,
                &[],
                &[],
                &net,
                |origin, _, _| {
                    ((origin[0] - (0.5 + side * 0.978148)).abs() < 1e-5
                        && (origin[2] - (-0.5 + side * 0.207912)).abs() < 1e-5)
                        .then_some(1.)
                },
            )
        };
        for side in [-1., 1.] {
            let result = run(side);
            assert_eq!(result.grounded_wheels, 1);
            assert!((result.wheel_states[0].compression - 0.61875).abs() < 1e-5);
        }
    }

    #[test]
    fn three_ray_extension_uses_shortest_distance_but_last_valid_surface() {
        let cast = |p: Vec3, _, _| {
            Some(WheelContact {
                distance: if p[2] < 0. { 0.8 } else { 2. },
                friction: if p[2] > 0. { 0.25 } else { 1. },
                normal: Some([0., 1., 0.]),
            })
        };
        let (hit, point) =
            terrain_contact([0.; 3], [0., 0., 1.], [0., -1., 0.], 1.4, &cast).unwrap();
        assert_eq!((hit.distance, hit.friction), (0.8, 0.25));
        assert_eq!(point, [0., -0.8, -1.]);
    }

    #[test]
    fn suspension_rejects_grazing_walls_and_near_hits_and_observes_the_contact_margin() {
        let shapes = |p: Pos| -> &[[f64; 6]] {
            if p == [0; 3] {
                &[[0., 0., 0., 1., 1., 1.]]
            } else {
                &[]
            }
        };
        let run = |hub, down| {
            terrain_contact(hub, [0., 0., 1.], down, 1.5, &|o, d, len| {
                raycast_shapes(o, d, len, &shapes, &|_| 1.)
            })
        };
        let down = [0., -1., 0.];
        assert!(run([0.5, 1.04, 0.5], down).is_none());
        assert!(run([0.5, 1.06, 0.5], down).is_some());
        assert!(run([0.5, 2.75, 0.5], down).is_some());
        assert!(run([0.5, 2.751, 0.5], down).is_none());
        assert!(run([-0.1, 0.9, 0.5], [0.4, -0.84_f64.sqrt(), 0.]).is_none());
        let (wall, _) = run([-0.1, 0.9, 0.5], [0.6, -0.8, 0.]).unwrap();
        assert_eq!(wall.normal, Some([-1., 0., 0.]));
    }

    #[test]
    fn spring_has_free_travel_and_a_hard_stop_but_the_damper_works_both_ways() {
        let mut mount = BlockCell::new([0; 3], "offroad:wheel_mount", Facing::West);
        mount.tire = Some(TireKind::WaterWheel); // radius 1, full extension 1.65
        let blocks = [mount];
        let mass = crate::mass::compute_mass_properties(&blocks);
        let support = |distance: f64, vy| {
            step_with_raycast(
                [0.; 3],
                [0., vy, 0.],
                crate::IDENTITY_QUAT,
                [0.; 3],
                &mass,
                &blocks,
                Default::default(),
                0.05,
                &[],
                &[],
                &Default::default(),
                |_, _, _| Some(distance),
            )
            .force_world[1]
        };
        assert_eq!(support(1.55, 0.), 0.);
        let stop = support(0.89, 0.);
        assert!(stop > 0.);
        assert_eq!(support(0.1, 0.), stop);
        // A gap of one radius leaves five sixths of the stroke engaged.
        assert!((support(1., 0.) / stop - 5. / 6.).abs() < 1e-9);
        let landing = support(1.8, -2.);
        assert!(landing > 0.);
        assert_eq!(support(1.8, 2.), -landing);
        assert_eq!(support(1.91, -2.), 0.);
    }

    #[test]
    fn support_and_rebound_follow_hub_leverage_even_on_a_light_chassis() {
        let mut mass = MassProperties::default();
        mass.total_mass = 100.;
        mass.inertia_diag = [100.; 3];
        let support = |x, tire: TireKind, stiffness, vy| {
            let mut mount = BlockCell::new([x, 0, 0], "offroad:wheel_mount", Facing::East);
            mount.tire = Some(tire);
            mount.suspension_stiffness = stiffness;
            step_with_raycast(
                [0.; 3],
                [0., vy, 0.],
                crate::IDENTITY_QUAT,
                [0.; 3],
                &mass,
                &[mount],
                Default::default(),
                0.05,
                &[],
                &[],
                &Default::default(),
                |_, _, _| Some(0.2_f64),
            )
            .force_world[1]
        };
        // With arms 0, 1 and 2 the hub sees 100, 50 and 20 kg. At the
        // stop, acceleration is 260 m/s^2 minus ten times upward velocity.
        for (x, kg) in [(-1, 100.), (0, 50.), (1, 20.)] {
            for tire in [TireKind::Small, TireKind::Monstrous] {
                assert_eq!(support(x, tire, 0.5, 0.), 260. * kg);
                assert_eq!(support(x, tire, 2., 1.), 250. * kg);
            }
        }
    }

    #[test]
    fn wheel_suspension_stiffness_multiplier_increases_support_force() {
        let mut soft = BlockCell::new([0, 0, 0], "offroad:wheel_mount", Facing::North);
        soft.tire = Some(TireKind::Standard);
        soft.suspension_stiffness = 0.5;
        let mut stiff = soft.clone();
        stiff.suspension_stiffness = 2.0;

        // Both settings must be below the effective load to change support.
        let mut chassis = vec![soft.clone()];
        for x in -1..=1 {
            for z in -1..=1 {
                chassis.push(BlockCell::new(
                    [x, 1, z],
                    "minecraft:iron_block",
                    Facing::North,
                ));
            }
        }
        let mass = crate::mass::compute_mass_properties(&chassis);
        let ground = |_: Vec3, _: Vec3, _: f64| Some(0.8);

        let res_soft = step_with_raycast(
            [0.0; 3],
            [0.0; 3],
            [1.0, 0.0, 0.0, 0.0],
            [0.0; 3],
            &mass,
            &chassis,
            PilotInput::default(),
            0.05,
            &[],
            &[],
            &Default::default(),
            ground,
        );
        chassis[0] = stiff;
        let res_stiff = step_with_raycast(
            [0.0; 3],
            [0.0; 3],
            [1.0, 0.0, 0.0, 0.0],
            [0.0; 3],
            &mass,
            &chassis,
            PilotInput::default(),
            0.05,
            &[],
            &[],
            &Default::default(),
            ground,
        );
        assert!(res_stiff.force_world[1] > res_soft.force_world[1] * 3.0);
        assert_eq!(res_soft.force_world[1], 104_000.);
        assert_eq!(res_stiff.force_world[1], 416_000.);
    }
}
