//! Official `rapier3d-f64` (Apache-2.0) 6-DOF rigid-body, voxel, compound, and CCD physics step.

use std::cell::RefCell;
use std::collections::HashSet;

use rapier3d_f64::glamx::{DPose3, DRot3, DVec3, I64Vec3};
use rapier3d_f64::prelude::*;

use crate::aero::{self, PilotInput};
use crate::body::{RigidContraption, StepTelemetry};
use crate::buoyancy;
use crate::catalog::BlockRole;
use crate::math::{
    GRAVITY, IDENTITY_QUAT, Pos, Vec3, quat_canonical, quat_normalize, quat_rotate,
    quat_rotate_inv, quat_to_yaw_pitch_roll, v_add, v_cross, v_len, v_scale, v_sub,
};
use crate::wheels;

const MAX_LINEAR_SPEED: f64 = 45.0;
const MAX_ANGULAR_SPEED: f64 = 4.0;
const LINEAR_SLOP: f64 = 1e-7;
const MAX_WORLD_HORIZ: f64 = 30_000_000.0;
const MIN_WORLD_Y: f64 = -512.0;
const MAX_WORLD_Y: f64 = 4096.0;

/// Target point and local anchor for Creative Physics Staff dragging.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrabTarget {
    pub target_world: Vec3,
    pub grab_local: Vec3,
}

/// The first cargo block turns about a fixed world anchor. Both speeds use
/// Create's positive-axis convention, even on a negative-facing bearing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwivelDrive {
    pub pivot: Vec3,
    pub facing: crate::Facing,
    pub cog_rpm: f32,
    pub unlocked: bool,
    /// Independent rear shaft speed and remaining stress units.
    pub shaft: Option<(f32, f32)>,
}

impl SwivelDrive {
    fn axis(self) -> Vec3 {
        self.facing.unit().map(f64::abs)
    }

    fn target(self) -> f64 {
        f64::from(self.cog_rpm.clamp(-256.0, 256.0)) * std::f64::consts::TAU / 60.0
    }

    // Remove solver drift after contacts. Only rotation about the pin is
    // admissible. Keep the COM velocity tangent to the resulting arc.
    fn constrain(self, body: &mut RigidContraption, previous: [f64; 4]) {
        let axis = self.axis();
        let k = axis.iter().position(|&v| v == 1.0).unwrap();
        let mut twist = [body.orientation[0], 0.0, 0.0, 0.0];
        twist[1 + k] = body.orientation[1 + k];
        let mut omega = body.angular_velocity[k];
        if !self.unlocked && self.cog_rpm == 0.0 {
            twist[0] = previous[0];
            twist[1 + k] = previous[1 + k];
            omega = 0.0;
        }
        body.orientation = quat_canonical(quat_normalize(twist));
        body.angular_velocity = v_scale(axis, omega);
        let arm = quat_rotate(body.orientation, v_sub(body.mass.center_of_mass, [0.5; 3]));
        body.position = v_sub(v_add(self.pivot, arm), body.mass.center_of_mass);
        body.velocity = v_cross(body.angular_velocity, arm);
    }
}

/// Per-vessel external drive passed to `step_vessels_with_drives`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VesselDrive {
    pub input: PilotInput,
    pub swivel: Option<SwivelDrive>,
    pub grab: Option<GrabTarget>,
    pub impulse_linear: Vec3,
    pub impulse_angular: Vec3,
}

impl VesselDrive {
    fn angular_limit(self) -> f64 {
        self.swivel
            .map_or(MAX_ANGULAR_SPEED, |_| 256.0 * std::f64::consts::TAU / 60.0)
    }
}

thread_local! {
    static THREAD_PIPELINE: RefCell<PhysicsPipeline> = RefCell::new(PhysicsPipeline::new());
}

fn vec_finite(v: &[f64]) -> bool {
    v.iter().all(|x| x.is_finite())
}

fn sanitize_pose(body: &mut RigidContraption) {
    if !vec_finite(&body.position) {
        body.position = [0.0, 64.0, 0.0];
    }
    body.position[0] = body.position[0].clamp(-MAX_WORLD_HORIZ, MAX_WORLD_HORIZ);
    body.position[1] = body.position[1].clamp(MIN_WORLD_Y, MAX_WORLD_Y);
    body.position[2] = body.position[2].clamp(-MAX_WORLD_HORIZ, MAX_WORLD_HORIZ);
    body.orientation = if vec_finite(&body.orientation) {
        quat_normalize(body.orientation)
    } else {
        IDENTITY_QUAT
    };
    if !vec_finite(&body.velocity) {
        body.velocity = [0.0; 3];
    }
    if !vec_finite(&body.angular_velocity) {
        body.angular_velocity = [0.0; 3];
    }
}

fn to_dvec(v: Vec3) -> DVec3 {
    DVec3::new(v[0], v[1], v[2])
}

fn from_dvec(v: DVec3) -> Vec3 {
    [v.x, v.y, v.z]
}

fn to_drot(q: [f64; 4]) -> DRot3 {
    let q = quat_normalize(q);
    DRot3::from_xyzw(q[1], q[2], q[3], q[0]).normalize()
}

fn from_drot(q: DRot3) -> [f64; 4] {
    quat_canonical([q.w, q.x, q.y, q.z])
}

fn clamp_vec(v: Vec3, max_len: f64) -> Vec3 {
    let l = v_len(v);
    if l > max_len && l.is_finite() {
        v_scale(v, max_len / l)
    } else if vec_finite(&v) {
        v
    } else {
        [0.0; 3]
    }
}

fn body_world_bounds(body: &RigidContraption) -> (Vec3, Vec3) {
    let lo = body.mass.bounds_min;
    let hi = body.mass.bounds_max;
    let center = body.local_to_world(v_scale(v_add(lo, hi), 0.5));
    let half = v_scale(v_sub(hi, lo), 0.5);
    let axes = [
        quat_rotate(body.orientation, [1.0, 0.0, 0.0]),
        quat_rotate(body.orientation, [0.0, 1.0, 0.0]),
        quat_rotate(body.orientation, [0.0, 0.0, 1.0]),
    ];
    let ext = [0, 1, 2].map(|i| (0..3).map(|j| axes[j][i].abs() * half[j]).sum::<f64>());
    (center, ext)
}

fn drive_is_neutral(drive: &VesselDrive) -> bool {
    let i = drive.input.clamped();
    drive.swivel.is_none()
        && drive.grab.is_none()
        && v_len(drive.impulse_linear) < 1e-6
        && v_len(drive.impulse_angular) < 1e-6
        && i.throttle.abs() < 1e-3
        && i.pitch.abs() < 1e-3
        && i.yaw.abs() < 1e-3
        && i.roll.abs() < 1e-3
        && i.vertical.abs() < 1e-3
}

fn has_active_lift_or_thrust(
    body: &RigidContraption,
    net: &crate::onboard::OnboardNetworkState,
) -> bool {
    if body.burner_heat > 0
        || body.balloons.iter().any(|p| p.gas_fill > 1e-6)
        || net.redstone_burner_heat > 0
        || !net.powered_steam_vents.is_empty()
        || body.blade_rpms.iter().any(|(_, rpm)| *rpm != 0.)
        || net.has_kinetic_drivetrain
        || net.analog_throttle_trim.abs() > 1e-3
    {
        return true;
    }
    body.blocks.iter().any(|b| {
        let info = crate::catalog::classify(&b.id);
        matches!(info.role, BlockRole::Levitite)
            || (matches!(info.role, BlockRole::SteamVent) && b.powered)
    })
}

/// Gently aligns a braked grounded vessel upright and toward the nearest 90° cardinal yaw before landing.
pub fn soft_landing_alignment_torque(
    orientation: [f64; 4],
    angular_velocity: Vec3,
    inertia_diag: Vec3,
) -> Vec3 {
    let up_local = quat_rotate_inv(orientation, [0.0, 1.0, 0.0]);
    let level_axis = v_cross([0.0, 1.0, 0.0], up_local);
    let (yaw_deg, _, _) = quat_to_yaw_pitch_roll(orientation);
    let snap_yaw = (yaw_deg / 90.0).round() * 90.0;
    let mut yaw_err_deg = (snap_yaw - yaw_deg).rem_euclid(360.0);
    if yaw_err_deg > 180.0 {
        yaw_err_deg -= 360.0;
    }
    let yaw_err_rad = yaw_err_deg.to_radians();
    [
        inertia_diag[0] * (level_axis[0] * 18.0 - angular_velocity[0] * 5.0),
        inertia_diag[1] * (yaw_err_rad * 52.0 - angular_velocity[1] * 6.5),
        inertia_diag[2] * (level_axis[2] * 18.0 - angular_velocity[2] * 5.0),
    ]
}

fn needs_soft_alignment(
    body: &RigidContraption,
    drive: &VesselDrive,
    net: &crate::onboard::OnboardNetworkState,
) -> bool {
    if !body.grounded || drive.grab.is_some() || !(drive.input.brake || net.redstone_brake) {
        return false;
    }
    let (yaw_deg, pitch_deg, roll_deg) = quat_to_yaw_pitch_roll(body.orientation);
    let snap_yaw = (yaw_deg / 90.0).round() * 90.0;
    let mut yaw_err_deg = (snap_yaw - yaw_deg).rem_euclid(360.0);
    if yaw_err_deg > 180.0 {
        yaw_err_deg -= 360.0;
    }
    yaw_err_deg.abs() > 1.0 || pitch_deg.abs() > 1.0 || roll_deg.abs() > 1.0
}

fn has_floor_support<S: AsRef<[[f64; 6]]>>(
    body: &RigidContraption,
    shapes: &impl Fn(Pos) -> S,
) -> bool {
    let (center, ext) = body_world_bounds(body);
    let x0 = (center[0] - ext[0] + 0.05).floor() as i32;
    let x1 = (center[0] + ext[0] - 0.05).floor() as i32;
    let z0 = (center[2] - ext[2] + 0.05).floor() as i32;
    let z1 = (center[2] + ext[2] - 0.05).floor() as i32;
    let y_below = (center[1] - ext[1] - 0.15).floor() as i32;
    let y_max_wheel = body
        .blocks
        .iter()
        .filter_map(|b| b.tire.map(|t| t.rest_length()))
        .fold(0.0_f64, f64::max);
    let y_low = (center[1] - ext[1] - y_max_wheel - 0.25).floor() as i32;
    let dx = (x1 - x0 + 1).max(1);
    let dz = (z1 - z0 + 1).max(1);
    let stride = if dx * dz > 64 {
        ((dx.max(dz) / 8) as usize).max(1)
    } else {
        1
    };
    let mut x = x0;
    while x <= x1 {
        let mut z = z0;
        while z <= z1 {
            for y in y_low..=y_below {
                if !shapes([x, y, z]).as_ref().is_empty() {
                    return true;
                }
            }
            z += stride as i32;
        }
        x += stride as i32;
    }
    false
}

fn build_terrain_colliders<S: AsRef<[[f64; 6]]>>(
    bodies: &[&mut RigidContraption],
    active: &[bool],
    dt: f64,
    shapes: &impl Fn(Pos) -> S,
) -> (Vec<I64Vec3>, Vec<(DPose3, SharedShape)>) {
    let mut visited = HashSet::new();
    let mut voxels = Vec::new();
    let mut custom = Vec::new();

    for (idx, body) in bodies.iter().enumerate() {
        if !active[idx] {
            continue;
        }
        let (center, mut ext) = body_world_bounds(body);
        let pad = 1.0_f64;
        let step_v = [
            body.velocity[0] * dt,
            body.velocity[1] * dt,
            body.velocity[2] * dt,
        ];
        let ang_pad = (v_len(ext) * v_len(body.angular_velocity) * dt).min(8.0);
        for i in 0..3 {
            ext[i] = (ext[i] + pad + ang_pad).min(48.0);
        }

        let lo_x = (center[0] - ext[0] + step_v[0].min(0.0).max(-16.0)).floor() as i32;
        let hi_x = (center[0] + ext[0] + step_v[0].max(0.0).min(16.0)).ceil() as i32;
        let lo_y =
            ((center[1] - ext[1] + step_v[1].min(0.0).max(-16.0)).floor() as i32).saturating_sub(1);
        let hi_y = (center[1] + ext[1] + step_v[1].max(0.0).min(16.0)).ceil() as i32;
        let lo_z = (center[2] - ext[2] + step_v[2].min(0.0).max(-16.0)).floor() as i32;
        let hi_z = (center[2] + ext[2] + step_v[2].max(0.0).min(16.0)).ceil() as i32;

        for x in lo_x..=hi_x {
            for y in lo_y..=hi_y {
                for z in lo_z..=hi_z {
                    let pos = [x, y, z];
                    if !visited.insert(pos) {
                        continue;
                    }
                    let boxes = shapes(pos);
                    let slice = boxes.as_ref();
                    if slice.is_empty() {
                        continue;
                    }
                    if slice == [[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]] {
                        voxels.push(I64Vec3::new(i64::from(x), i64::from(y), i64::from(z)));
                    } else {
                        for b in slice {
                            let hx = (b[3] - b[0]) * 0.5;
                            let hy = (b[4] - b[1]) * 0.5;
                            let hz = (b[5] - b[2]) * 0.5;
                            if !hx.is_finite()
                                || !hy.is_finite()
                                || !hz.is_finite()
                                || hx <= 1e-6
                                || hy <= 1e-6
                                || hz <= 1e-6
                            {
                                continue;
                            }
                            let cx = f64::from(x) + (b[0] + b[3]) * 0.5;
                            let cy = f64::from(y) + (b[1] + b[4]) * 0.5;
                            let cz = f64::from(z) + (b[2] + b[5]) * 0.5;
                            if cx.is_finite() && cy.is_finite() && cz.is_finite() {
                                custom.push((
                                    DPose3::from_translation(DVec3::new(cx, cy, cz)),
                                    SharedShape::cuboid(hx, hy, hz),
                                ));
                            }
                        }
                    }
                }
            }
        }
    }

    (voxels, custom)
}

/// Reusable Rapier3D-f64 simulation pipeline & constraint sets (kept ready for Stage 3/4 joints).
pub struct RapierScene {
    pub pipeline: PhysicsPipeline,
    pub islands: IslandManager,
    pub broad_phase: BroadPhaseBvh,
    pub narrow_phase: NarrowPhase,
    pub impulse_joints: ImpulseJointSet,
    pub multibody_joints: MultibodyJointSet,
    pub soft_bodies: SoftBodySet,
    pub ccd_solver: CCDSolver,
}

impl Default for RapierScene {
    fn default() -> Self {
        Self {
            pipeline: PhysicsPipeline::new(),
            islands: IslandManager::new(),
            broad_phase: BroadPhaseBvh::new(),
            narrow_phase: NarrowPhase::new(),
            impulse_joints: ImpulseJointSet::new(),
            multibody_joints: MultibodyJointSet::new(),
            soft_bodies: SoftBodySet::new(),
            ccd_solver: CCDSolver::new(),
        }
    }
}

/// Steps one or more vessels simultaneously through official `rapier3d-f64` with native voxel colliders and CCD.
pub fn step_vessels<S: AsRef<[[f64; 6]]>>(
    bodies: &mut [&mut RigidContraption],
    inputs: &[PilotInput],
    dt: f64,
    shapes: &impl Fn(Pos) -> S,
) -> Vec<StepTelemetry> {
    let drives: Vec<VesselDrive> = (0..bodies.len())
        .map(|i| VesselDrive {
            input: inputs.get(i).copied().unwrap_or_default(),
            ..VesselDrive::default()
        })
        .collect();
    step_vessels_with_drives(bodies, &drives, dt, shapes)
}

/// Steps one or more vessels simultaneously with pilot inputs, physics-staff grab targets, and impulses.
pub fn step_vessels_with_drives<S: AsRef<[[f64; 6]]>>(
    bodies: &mut [&mut RigidContraption],
    drives: &[VesselDrive],
    dt: f64,
    shapes: &impl Fn(Pos) -> S,
) -> Vec<StepTelemetry> {
    let mut docks = crate::docking::Docks::default();
    step_with_docks(bodies, drives, &mut docks, dt, shapes)
}

/// Collect powered vessel connectors from the same tick's redstone solve.
pub fn step_with_docks<S: AsRef<[[f64; 6]]>>(
    bodies: &mut [&mut RigidContraption],
    drives: &[VesselDrive],
    docks: &mut crate::docking::Docks,
    dt: f64,
    shapes: &impl Fn(Pos) -> S,
) -> Vec<StepTelemetry> {
    let dt = dt.clamp(0.001, 0.1);

    let mut backups = Vec::with_capacity(bodies.len());
    let mut resting = vec![false; bodies.len()];
    let mut bounds = Vec::with_capacity(bodies.len());
    for (idx, body) in bodies.iter_mut().enumerate() {
        sanitize_pose(body);
        body.ensure_caches();
        backups.push((
            body.position,
            body.orientation,
            body.velocity,
            body.angular_velocity,
        ));
        bounds.push(body_world_bounds(body));
        let cm_y = body.position[1] + body.mass.center_of_mass[1];
        let drive = drives.get(idx).copied().unwrap_or_default();
        let net = if body.has_onboard_sources == Some(false) && drive.swivel.is_none() {
            crate::onboard::OnboardNetworkState::default()
        } else {
            crate::onboard::evaluate_with_bearing(
                &body.blocks,
                cm_y,
                v_len(body.velocity),
                drive.swivel,
            )
        };
        if body.grounded
            && v_len(body.velocity) < 0.005
            && v_len(body.angular_velocity) < 0.005
            && drive_is_neutral(&drive)
            && !needs_soft_alignment(body, &drive, &net)
            && !has_active_lift_or_thrust(body, &net)
            && has_floor_support(body, shapes)
        {
            resting[idx] = true;
        }
        body.onboard = net;
    }

    let connections = docks.solve(bodies);
    for connection in &connections {
        for index in connection.bodies.iter().flatten() {
            resting[*index] = false;
        }
    }

    // Wake any resting vessel near a moving/active vessel so collisions stay responsive.
    loop {
        let mut woke_any = false;
        for i in 0..bodies.len() {
            if !resting[i] {
                continue;
            }
            let (ci, ei) = bounds[i];
            for j in 0..bodies.len() {
                if resting[j] {
                    continue;
                }
                let (cj, ej) = bounds[j];
                let near = (0..3).all(|k| (ci[k] - cj[k]).abs() <= ei[k] + ej[k] + 3.0);
                if near {
                    resting[i] = false;
                    woke_any = true;
                    break;
                }
            }
        }
        if !woke_any {
            break;
        }
    }

    let active: Vec<bool> = resting.iter().map(|&r| !r).collect();
    if !active.iter().any(|&a| a) {
        return bodies
            .iter_mut()
            .map(|body| {
                body.velocity = [0.0; 3];
                body.angular_velocity = [0.0; 3];
                body.engine_rpm = 0.0;
                let (yaw_deg, pitch_deg, roll_deg) = quat_to_yaw_pitch_roll(body.orientation);
                StepTelemetry {
                    altitude: body.position[1] + body.mass.center_of_mass[1],
                    speed_mps: 0.0,
                    vertical_speed: 0.0,
                    lift_ratio: 0.0,
                    throttle: 0.0,
                    yaw_deg,
                    pitch_deg,
                    roll_deg,
                    grounded: true,
                }
            })
            .collect();
    }

    let params = IntegrationParameters {
        dt,
        min_ccd_dt: dt / 32.0,
        normalized_allowed_linear_error: LINEAR_SLOP,
        normalized_max_corrective_velocity: 3.0,
        normalized_prediction_distance: 0.03,
        contact_softness: SpringCoefficients::new(200.0, 10.0),
        static_contact_softness: SpringCoefficients::new(600.0, 10.0),
        num_solver_iterations: 12,
        num_internal_pgs_iterations: 3,
        num_internal_stabilization_iterations: 1,
        max_ccd_substeps: 3,
        contact_recycling: false,
        friction_in_bias_pass: false,
        friction_model: FrictionModel::Coulomb,
        ..IntegrationParameters::default()
    };

    let mut islands = IslandManager::new();
    let mut broad_phase = BroadPhaseBvh::new();
    let mut narrow_phase = NarrowPhase::new();
    let mut impulse_joints = ImpulseJointSet::new();
    let mut multibody_joints = MultibodyJointSet::new();
    let mut soft_bodies = SoftBodySet::new();
    let mut ccd_solver = CCDSolver::new();

    let mut rb_set = RigidBodySet::new();
    let mut col_set = ColliderSet::new();

    let (terrain_voxels, terrain_custom) = build_terrain_colliders(bodies, &active, dt, shapes);
    if !terrain_voxels.is_empty() {
        col_set.insert(
            ColliderBuilder::new(SharedShape::voxels(DVec3::ONE, &terrain_voxels))
                .friction(0.5)
                .restitution(0.0)
                .build(),
        );
    }
    if !terrain_custom.is_empty() {
        col_set.insert(
            ColliderBuilder::new(SharedShape::compound(terrain_custom))
                .friction(0.5)
                .restitution(0.0)
                .build(),
        );
    }

    struct BodyMeta {
        rb_handle: Option<RigidBodyHandle>,
        colliders: Vec<ColliderHandle>,
        weight_n: f64,
        lift_n: f64,
        grounded_wheels: usize,
        throttle: f32,
        engine_rpm: f32,
        grabbed: bool,
    }

    let mut metas = Vec::with_capacity(bodies.len());
    for (idx, body) in bodies.iter_mut().enumerate() {
        let drive = drives.get(idx).copied().unwrap_or_default();
        let net = &body.onboard;
        let mut input = drive.input.clamped();
        if net.redstone_brake {
            input.brake = true;
        }
        if input.throttle.abs() < 1e-3 && net.analog_throttle_trim.abs() > 1e-3 {
            input.throttle = net.analog_throttle_trim.clamp(-1.0, 1.0);
        }
        body.throttle = input.throttle;

        if !active[idx] {
            body.velocity = [0.0; 3];
            body.angular_velocity = [0.0; 3];
            body.engine_rpm = 0.0;
            metas.push(BodyMeta {
                rb_handle: None,
                colliders: Vec::new(),
                weight_n: body.mass.total_mass * GRAVITY,
                lift_n: 0.0,
                grounded_wheels: 0,
                throttle: 0.0,
                engine_rpm: 0.0,
                grabbed: false,
            });
            continue;
        }

        let cm_world = v_add(body.position, body.mass.center_of_mass);
        let weight_n = body.mass.total_mass * GRAVITY;
        let gravity_force = [0.0, -weight_n, 0.0];

        // Zero is an explicit off setting, even if the burner was lit at assembly.
        let effective_burner = Some(body.burner_heat.max(net.redstone_burner_heat));
        for pocket in &mut body.balloons {
            if pocket.gas_type == buoyancy::LiftingGasType::Steam {
                // Steam output tracks this vent's signal / 15. A directly
                // powered vent supplies full flow even without a wire.
                let signal = net.signals.get(&pocket.burner_pos).copied().unwrap_or(0);
                let powered = body
                    .blocks
                    .iter()
                    .any(|b| b.local == pocket.burner_pos && b.powered);
                pocket.burner_heat = if powered { 15 } else { signal };
            }
        }
        buoyancy::step_balloon_gas(&mut body.balloons, effective_burner, input.vertical, dt);
        let buoy = buoyancy::solve_buoyancy(
            cm_world[1],
            body.orientation,
            body.mass.center_of_mass,
            &body.blocks,
            &body.balloons,
            effective_burner,
            input.vertical,
        );

        let aero = aero::step_driven(
            cm_world[1],
            body.velocity,
            body.orientation,
            body.angular_velocity,
            &body.mass,
            &body.blocks,
            input,
            net,
            Some((&mut body.blade_rpms, dt)),
        );

        let wheel_res = wheels::step_with_raycast(
            body.position,
            body.velocity,
            body.orientation,
            body.angular_velocity,
            &body.mass,
            &body.blocks,
            input,
            dt,
            &body.wheel_visuals,
            net,
            |origin, down, length| wheels::raycast_shapes(origin, down, length, shapes),
        );
        body.wheel_visuals = wheel_res.wheel_states;

        let mut total_force = v_add(
            v_add(gravity_force, buoy.force_world),
            v_add(aero.force_world, wheel_res.force_world),
        );
        let mut total_torque_local = v_add(
            buoy.torque_local,
            v_add(aero.torque_local, wheel_res.torque_local),
        );

        if body.grounded && input.brake && drive.grab.is_none() && v_len(body.velocity) < 1.5 {
            total_torque_local = v_add(
                total_torque_local,
                soft_landing_alignment_torque(
                    body.orientation,
                    body.angular_velocity,
                    body.mass.inertia_diag,
                ),
            );
        }

        let mut grabbed = false;
        if let Some(grab) = drive.grab
            && vec_finite(&grab.target_world)
            && vec_finite(&grab.grab_local)
        {
            grabbed = true;
            let grab_world = body.local_to_world(grab.grab_local);
            let err = clamp_vec(v_sub(grab.target_world, grab_world), 12.0);
            let desired_vel = clamp_vec(v_scale(err, 11.0), 20.0);
            let spring = v_add(
                v_scale(
                    v_sub(desired_vel, body.velocity),
                    body.mass.total_mass * 12.0,
                ),
                [0.0, weight_n, 0.0],
            );
            total_force = clamp_vec(v_add(total_force, spring), body.mass.total_mass * 240.0);
            // Smoothly damp tumble and gently level roll/pitch while held.
            let world_up_local = quat_rotate_inv(body.orientation, [0.0, 1.0, 0.0]);
            let level_axis = v_cross([0.0, 1.0, 0.0], world_up_local);
            for k in 0..3 {
                let damp = -body.mass.inertia_diag[k] * body.angular_velocity[k] * 7.0;
                let level = body.mass.inertia_diag[k] * level_axis[k] * 14.0;
                total_torque_local[k] += damp + level;
            }
        }

        let total_torque_world = quat_rotate(body.orientation, total_torque_local);

        let inv_mass = 1.0 / body.mass.total_mass.max(10.0);
        let lin_delta = if vec_finite(&drive.impulse_linear) {
            v_scale(drive.impulse_linear, inv_mass)
        } else {
            [0.0; 3]
        };
        let ang_delta = if vec_finite(&drive.impulse_angular) {
            [0, 1, 2].map(|k| drive.impulse_angular[k] / body.mass.inertia_diag[k].max(1.0))
        } else {
            [0.0; 3]
        };

        let init_vel = clamp_vec(v_add(body.velocity, lin_delta), MAX_LINEAR_SPEED);
        let init_angvel_world = quat_rotate(
            body.orientation,
            clamp_vec(
                v_add(body.angular_velocity, ang_delta),
                drive.angular_limit(),
            ),
        );

        let mprops = MassProperties::new(
            DVec3::ZERO,
            body.mass.total_mass.max(1e-6),
            DVec3::new(
                body.mass.inertia_diag[0].max(1e-6),
                body.mass.inertia_diag[1].max(1e-6),
                body.mass.inertia_diag[2].max(1e-6),
            ),
        );

        let use_ccd = v_len(init_vel) > 4.0 || grabbed;
        let rb = RigidBodyBuilder::dynamic()
            .pose(DPose3::from_parts(
                to_dvec(cm_world),
                to_drot(body.orientation),
            ))
            .linvel(to_dvec(init_vel))
            .angvel(to_dvec(init_angvel_world))
            .additional_mass_properties(mprops)
            .ccd_enabled(use_ccd)
            .can_sleep(false)
            .build();
        let rb_handle = rb_set.insert(rb);
        if let Some(pin) = drive.swivel {
            let base = rb_set.insert(RigidBodyBuilder::fixed().translation(to_dvec(pin.pivot)));
            let mut hinge = RevoluteJointBuilder::new(to_dvec(pin.axis()))
                .local_anchor2(to_dvec(v_sub([0.5; 3], body.mass.center_of_mass)));
            if !pin.unlocked {
                hinge = hinge.motor_velocity(pin.target(), 1.0e5);
            }
            impulse_joints.insert(base, rb_handle, hinge, true);
        }
        if let Some(rb_mut) = rb_set.get_mut(rb_handle) {
            if vec_finite(&total_force) {
                rb_mut.add_force(to_dvec(total_force), false);
            }
            if vec_finite(&total_torque_world) {
                rb_mut.add_torque(to_dvec(total_torque_world), false);
            }
        }

        let mut colliders = Vec::with_capacity(body.cached_colliders.len());
        let aligning =
            body.grounded && input.brake && drive.grab.is_none() && v_len(body.velocity) < 1.5;
        let friction = if grabbed {
            0.05
        } else if aligning {
            0.02
        } else {
            0.5
        };
        for &(offset, half) in &body.cached_colliders {
            let col = ColliderBuilder::new(SharedShape::cuboid(half[0], half[1], half[2]))
                .translation(to_dvec(offset))
                .density(0.0)
                .friction(friction)
                .restitution(0.0)
                .contact_skin(0.0)
                .build();
            colliders.push(col_set.insert_with_parent(col, rb_handle, &mut rb_set));
        }

        let engine_count = body
            .blocks
            .iter()
            .filter(|b| crate::catalog::is_engine(&b.id))
            .count();
        let pilot_rpm = aero::compute_propeller_rpm(engine_count, 48.0, input.throttle);
        let engine_rpm = if net.drives.is_empty() {
            pilot_rpm
        } else {
            net.kinetic_rpm
        };
        let angle_step = std::f32::consts::TAU / 60.0 * dt as f32;
        let old = std::mem::take(&mut body.rotor_angles);
        body.rotor_angles = net
            .solution
            .speeds
            .iter()
            .map(|(&pos, speed)| {
                let rpm = body
                    .blade_rpm(pos)
                    .unwrap_or_else(|| *net.drives.get(&pos).unwrap_or(speed));
                let angle = old
                    .binary_search_by_key(&pos, |(p, _)| *p)
                    .map_or(0., |i| old[i].1);
                (
                    pos,
                    (angle + rpm * angle_step).rem_euclid(std::f32::consts::TAU),
                )
            })
            .collect();
        // Auxiliary propellers can rotate even without a shaft network.
        let wired_count = body.rotor_angles.len();
        for &(pos, rpm) in &body.blade_rpms {
            if !net.solution.speeds.contains_key(&pos) {
                let angle = old
                    .binary_search_by_key(&pos, |(p, _)| *p)
                    .map_or(0., |i| old[i].1);
                body.rotor_angles.push((
                    pos,
                    (angle + rpm * angle_step).rem_euclid(std::f32::consts::TAU),
                ));
            }
        }
        if body.rotor_angles.len() != wired_count {
            body.rotor_angles.sort_unstable_by_key(|(pos, _)| *pos);
        }
        body.propeller_angle =
            (body.propeller_angle + engine_rpm * angle_step).rem_euclid(std::f32::consts::TAU);

        metas.push(BodyMeta {
            rb_handle: Some(rb_handle),
            colliders,
            weight_n,
            lift_n: buoy.hot_air_lift_n + buoy.levitite_lift_n + aero.wing_lift_n,
            grounded_wheels: wheel_res.grounded_wheels,
            throttle: input.throttle,
            engine_rpm,
            grabbed,
        });
    }

    for connection in connections {
        connection.attach(&mut rb_set, &mut impulse_joints, |i| metas[i].rb_handle);
    }

    THREAD_PIPELINE.with(|cell| {
        let mut pipeline = cell.borrow_mut();
        pipeline.step(
            DVec3::ZERO,
            &params,
            &mut islands,
            &mut broad_phase,
            &mut narrow_phase,
            &mut rb_set,
            &mut col_set,
            &mut impulse_joints,
            &mut multibody_joints,
            &mut soft_bodies,
            &mut ccd_solver,
            &(),
            &(),
        );
    });

    let mut telemetry = Vec::with_capacity(bodies.len());
    for (idx, ((body, meta), backup)) in bodies.iter_mut().zip(metas).zip(backups).enumerate() {
        let Some(rb_handle) = meta.rb_handle else {
            let (yaw_deg, pitch_deg, roll_deg) = quat_to_yaw_pitch_roll(body.orientation);
            telemetry.push(StepTelemetry {
                altitude: body.position[1] + body.mass.center_of_mass[1],
                speed_mps: 0.0,
                vertical_speed: 0.0,
                lift_ratio: 0.0,
                throttle: 0.0,
                yaw_deg,
                pitch_deg,
                roll_deg,
                grounded: body.grounded,
            });
            continue;
        };

        if let Some(rb) = rb_set.get(rb_handle) {
            let raw_ori = *rb.rotation();
            let raw_cm = from_dvec(rb.translation());
            let raw_vel = from_dvec(rb.linvel());
            let raw_ang = from_dvec(rb.angvel());
            let ori = if raw_ori.is_finite() {
                from_drot(raw_ori)
            } else {
                backup.1
            };
            if vec_finite(&raw_cm)
                && vec_finite(&ori)
                && vec_finite(&raw_vel)
                && vec_finite(&raw_ang)
            {
                body.position = v_sub(raw_cm, body.mass.center_of_mass);
                body.orientation = ori;
                body.velocity = clamp_vec(raw_vel, MAX_LINEAR_SPEED);
                body.angular_velocity = clamp_vec(
                    quat_rotate_inv(ori, raw_ang),
                    drives.get(idx).copied().unwrap_or_default().angular_limit(),
                );
            } else {
                body.position = backup.0;
                body.orientation = backup.1;
                body.velocity = [0.0; 3];
                body.angular_velocity = [0.0; 3];
            }
        }

        let mut hull_grounded = false;
        let mut pos_push = [0.0; 3];
        let mut neg_push = [0.0; 3];
        for &ch in &meta.colliders {
            for pair in narrow_phase.contact_pairs_with(ch) {
                let other = if pair.collider1 == ch {
                    pair.collider2
                } else {
                    pair.collider1
                };
                let is_static = col_set.get(other).and_then(|c| c.parent()).is_none();
                for m in pair.manifolds() {
                    let n_vec = if pair.collider1 == ch {
                        -m.data.normal
                    } else {
                        m.data.normal
                    };
                    let n = [n_vec.x, n_vec.y, n_vec.z];
                    if !vec_finite(&n) {
                        continue;
                    }
                    if n[1] > 0.5 && m.points.iter().any(|p| p.dist <= 0.005) {
                        hull_grounded = true;
                    }
                    if is_static && n[1] <= 0.5 && !m.points.is_empty() {
                        let min_dist = m
                            .points
                            .iter()
                            .map(|p| p.dist)
                            .fold(f64::INFINITY, f64::min);
                        if min_dist < 0.0 && min_dist.is_finite() {
                            let depth = (-min_dist).min(2.0);
                            for i in 0..3 {
                                let p = n[i] * depth;
                                if p > 0.0 {
                                    pos_push[i] = pos_push[i].max(p);
                                } else if p < 0.0 {
                                    neg_push[i] = neg_push[i].min(p);
                                }
                            }
                        }
                        if min_dist <= 1e-4 {
                            let vn = body.velocity[0] * n[0]
                                + body.velocity[1] * n[1]
                                + body.velocity[2] * n[2];
                            if vn < -0.5 {
                                body.velocity = v_sub(body.velocity, v_scale(n, vn));
                            }
                        }
                    }
                }
            }
        }
        let push = v_add(pos_push, neg_push);
        if let Some(pin) = drives.get(idx).and_then(|drive| drive.swivel) {
            pin.constrain(body, backup.1);
        } else if vec_finite(&push) {
            body.position = v_add(body.position, push);
        }
        sanitize_pose(body);

        body.grounded = !meta.grabbed && (hull_grounded || meta.grounded_wheels > 0);
        let neutral_drive = drives.get(idx).is_none_or(drive_is_neutral);
        if !meta.grabbed
            && neutral_drive
            && body.grounded
            && v_len(body.velocity) < 0.03
            && v_len(body.angular_velocity) < 0.03
        {
            body.velocity = [0.0; 3];
            body.angular_velocity = [0.0; 3];
        }
        body.engine_rpm = meta.engine_rpm;
        let (yaw_deg, pitch_deg, roll_deg) = quat_to_yaw_pitch_roll(body.orientation);
        telemetry.push(StepTelemetry {
            altitude: body.position[1] + body.mass.center_of_mass[1],
            speed_mps: v_len(body.velocity),
            vertical_speed: body.velocity[1],
            lift_ratio: meta.lift_n / meta.weight_n.max(1.0),
            throttle: meta.throttle,
            yaw_deg,
            pitch_deg,
            roll_deg,
            grounded: body.grounded,
        });
    }

    telemetry
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Facing;
    use crate::mass::BlockCell;

    #[test]
    fn blades_coast_with_thrust_after_the_shaft_stops_and_do_not_reverse_instantly() {
        let mut motor = BlockCell::new([0; 3], "create:creative_motor", Facing::East);
        motor.machine = Some(Box::new(crate::mass::Machine {
            target: Some(64),
            ..Default::default()
        }));
        let prop = [1, 0, 0];
        let mut ship = RigidContraption::from_blocks(
            1,
            [0., 64., 0.],
            vec![
                motor,
                BlockCell::new(prop, "aeronautics:wooden_propeller", Facing::East),
            ],
        );
        let mut split = ship.clone();
        for _ in 0..2 {
            split.step(0.025, PilotInput::default(), |_| false);
        }
        let tick = |v: &mut RigidContraption| {
            v.step(0.05, PilotInput::default(), |_| false);
        };
        tick(&mut ship);
        assert_eq!(ship.onboard.drives[&prop], 64.);
        assert!((ship.blade_rpm(prop).unwrap() - 9.6).abs() < 1e-5);
        assert!((split.blade_rpm(prop).unwrap() - 9.6).abs() < 1e-5);
        tick(&mut ship);
        let angle = ship
            .rotor_angles
            .iter()
            .find(|(p, _)| *p == prop)
            .unwrap()
            .1;
        ship.blocks[0].machine.as_mut().unwrap().target = Some(0);
        ship.velocity = [0.; 3];
        tick(&mut ship);
        assert_eq!(ship.onboard.drives[&prop], 0.);
        assert!((ship.blade_rpm(prop).unwrap() - 15.096).abs() < 1e-4);
        assert!(ship.velocity[0] > 0.);
        assert!(
            ship.rotor_angles
                .iter()
                .find(|(p, _)| *p == prop)
                .unwrap()
                .1
                > angle
        );
        ship.blocks[0].machine.as_mut().unwrap().target = Some(-64);
        tick(&mut ship);
        assert!(ship.blade_rpm(prop).unwrap() > 0.);
        tick(&mut ship);
        assert!(ship.blade_rpm(prop).unwrap() < 0.);
    }

    #[test]
    fn stationary_staff_grab_cancels_weight_once_and_releases_into_free_fall() {
        let mut body = RigidContraption::from_blocks(
            1,
            [0., 90., 0.],
            vec![BlockCell::new([0; 3], "minecraft:stone", Facing::North)],
        );
        let drive = VesselDrive {
            grab: Some(GrabTarget {
                grab_local: [0.5; 3],
                target_world: [0.5, 90.5, 0.5],
            }),
            ..Default::default()
        };
        step_vessels_with_drives(&mut [&mut body], &[drive], 0.05, &|_| {
            Vec::<[f64; 6]>::new()
        });
        assert!(body.velocity[1].abs() < 1e-8, "drift: {:?}", body.velocity);
        body.step(0.05, PilotInput::default(), |_| false);
        assert!((body.velocity[1] + GRAVITY * 0.05).abs() < 1e-6);
    }

    #[test]
    fn steam_supply_follows_its_own_analog_signal_after_assembly() {
        let mut lever = BlockCell::new([1, 0, 0], "create:analog_lever", Facing::Up);
        lever.machine = Some(Box::new(crate::mass::Machine {
            signal: 6,
            ..Default::default()
        }));
        let mut ship = RigidContraption::from_blocks(
            1,
            [0., 90., 0.],
            vec![
                BlockCell::new([0; 3], "aeronautics:steam_vent", Facing::Up),
                BlockCell::new([0, 2, 0], "aeronautics:white_envelope", Facing::North),
                lever,
            ],
        );
        assert_eq!(ship.balloons[0].gas_fill, 0.);
        ship.step(0.05, PilotInput::default(), |_| false);
        let fill = ship.balloons[0].gas_fill;
        assert_eq!(ship.balloons[0].burner_heat, 6);
        assert!(fill > 0.);
        ship.blocks[2].machine.as_mut().unwrap().signal = 0;
        ship.step(0.05, PilotInput::default(), |_| false);
        assert!(ship.balloons[0].gas_fill < fill);
    }

    #[test]
    fn structure_edits_conserve_gas_and_a_switched_off_burner_cools() {
        let mut burner = BlockCell::new([0; 3], "aeronautics:adjustable_burner", Facing::Up);
        burner.heat = 15;
        let mut ship = RigidContraption::from_blocks(
            1,
            [0., 90., 0.],
            vec![
                burner,
                BlockCell::new([0, 2, 0], "aeronautics:white_envelope", Facing::North),
            ],
        );
        ship.balloons[0].gas_fill = 0.4;
        ship.burner_heat = 0;
        ship.blocks.push(BlockCell::new(
            [1, 2, 0],
            "aeronautics:white_envelope",
            Facing::North,
        ));
        ship.refresh_structure();
        assert_eq!(ship.balloons[0].volume, 2);
        assert_eq!(ship.balloons[0].gas_fill, 0.2);
        ship.step(0.05, PilotInput::default(), |_| false);
        assert!(ship.balloons[0].gas_fill < 0.2);
    }

    #[test]
    fn swivel_drives_all_axes_and_holds_an_offset_mass_at_rest() {
        use Facing::*;
        for facing in [North, South, East, West, Up, Down] {
            for rpm in [-60., 60.] {
                let mut body = RigidContraption::from_blocks(
                    1,
                    [1., 64., 0.],
                    vec![
                        BlockCell::new([0; 3], "minecraft:stone", facing),
                        BlockCell::new([1, 1, 1], "minecraft:iron_block", facing),
                    ],
                );
                let mut pin = SwivelDrive {
                    pivot: [1.5, 64.5, 0.5],
                    facing,
                    cog_rpm: rpm,
                    unlocked: false,
                    shaft: None,
                };
                let tick = |b: &mut RigidContraption, p| {
                    let d = VesselDrive {
                        swivel: Some(p),
                        ..Default::default()
                    };
                    step_vessels_with_drives(&mut [b], &[d], 0.05, &|_| Vec::<[f64; 6]>::new());
                    assert!(v_len(v_sub(b.local_to_world([0.5; 3]), p.pivot)) < 1e-7);
                };
                for _ in 0..5 {
                    tick(&mut body, pin);
                }
                let actual = body.angular_velocity;
                assert!(
                    v_len(v_sub(actual, v_scale(pin.axis(), pin.target()))) < 0.15,
                    "{facing:?} at {rpm} RPM gave {actual:?}"
                );
                let at_rest = body.orientation;
                pin.cog_rpm = 0.;
                for _ in 0..10 {
                    tick(&mut body, pin);
                }
                assert_eq!(body.angular_velocity, [0.; 3]);
                assert!(
                    body.orientation
                        .iter()
                        .zip(at_rest)
                        .all(|(a, b)| (a - b).abs() < 1e-7)
                );
                pin.unlocked = true;
                body.angular_velocity = v_scale(pin.axis(), 1.0);
                tick(&mut body, pin);
                assert_ne!(at_rest, body.orientation);
            }
        }
    }

    #[test]
    fn swivel_back_shaft_has_independent_speed_and_limited_stress() {
        let cargo = [BlockCell::new(
            [0; 3],
            "aeronautics:wooden_propeller",
            Facing::North,
        )];
        let solve = |capacity| {
            crate::onboard::evaluate_with_bearing(
                &cargo,
                70.,
                0.,
                Some(SwivelDrive {
                    pivot: [0.5; 3],
                    facing: Facing::North,
                    cog_rpm: 16.,
                    unlocked: true,
                    shaft: Some((-64., capacity)),
                }),
            )
        };
        assert_eq!(solve(1024.).drives[&[0; 3]], 64.);
        assert_eq!(solve(20.).drives[&[0; 3]], 0.);
    }

    #[test]
    fn rapier_voxel_hull_slides_smoothly_across_flat_block_seams() {
        let mut hull = RigidContraption::from_blocks(
            1,
            [0.0, 64.0, 0.0],
            vec![
                BlockCell::new([0, 0, 0], "minecraft:iron_block", Facing::North),
                BlockCell::new([1, 0, 0], "minecraft:iron_block", Facing::North),
                BlockCell::new([0, 0, 1], "minecraft:iron_block", Facing::North),
                BlockCell::new([1, 0, 1], "minecraft:iron_block", Facing::North),
            ],
        );
        hull.velocity = [12.0, 0.0, 0.0];
        let floor = |p: Pos| -> &[[f64; 6]] {
            if p[1] == 63 {
                &[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]
            } else {
                &[]
            }
        };
        for _ in 0..25 {
            step_vessels(&mut [&mut hull], &[PilotInput::default()], 0.05, &floor);
        }
        assert!(
            hull.position[0] > 5.0,
            "slid across multiple voxel seams: x={}",
            hull.position[0]
        );
        let (_, pitch, roll) = quat_to_yaw_pitch_roll(hull.orientation);
        assert!(
            pitch.abs() < 1.0 && roll.abs() < 1.0,
            "snagged on seam: pitch={pitch} roll={roll}"
        );
    }

    #[test]
    fn rapier_ccd_stops_45_bps_hull_at_thin_wall() {
        let mut hull = RigidContraption::from_blocks(
            2,
            [0.0, 70.0, 0.0],
            vec![BlockCell::new([0, 0, 0], "minecraft:stone", Facing::North)],
        );
        hull.velocity = [45.0, 0.0, 0.0];
        let wall = |p: Pos| -> &[[f64; 6]] {
            if p[0] == 3 {
                &[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]
            } else {
                &[]
            }
        };
        for _ in 0..10 {
            step_vessels(&mut [&mut hull], &[PilotInput::default()], 0.05, &wall);
            for cx in [0.0, 1.0] {
                for cy in [0.0, 1.0] {
                    for cz in [0.0, 1.0] {
                        let pt = hull.local_to_world([cx, cy, cz]);
                        assert!(pt[0] <= 3.01, "tunneled at 45 b/s: {pt:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn rapier_two_vessels_stack_and_transfer_momentum() {
        let mut floor_blocks = Vec::new();
        for x in -2..=2 {
            for z in -2..=2 {
                floor_blocks.push(BlockCell::new(
                    [x, 0, z],
                    "minecraft:iron_block",
                    Facing::North,
                ));
            }
        }
        let mut carrier = RigidContraption::from_blocks(1, [0.0, 64.0, 0.0], floor_blocks);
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
        let mut craft = RigidContraption::from_blocks(2, [0.0, 65.1, 0.0], craft_blocks);
        let ground = |p: Pos| -> &[[f64; 6]] {
            if p[1] <= 63 {
                &[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]
            } else {
                &[]
            }
        };
        for _ in 0..40 {
            step_vessels(
                &mut [&mut carrier, &mut craft],
                &[PilotInput::default(), PilotInput::default()],
                0.05,
                &ground,
            );
        }
        assert!(carrier.grounded && craft.grounded);
        assert!(
            (craft.position[1] - 65.0).abs() < 0.08,
            "y={}",
            craft.position[1]
        );
        let (_, pitch, roll) = quat_to_yaw_pitch_roll(craft.orientation);
        assert!(
            pitch.abs() < 0.5 && roll.abs() < 0.5,
            "pitch={pitch} roll={roll}"
        );
    }

    #[test]
    fn parked_compound_chest_hull_stays_on_its_footprint() {
        let mut chest = BlockCell::new([1, 0, 0], "minecraft:chest", Facing::North);
        chest.shape = Some(vec![[0.0625, 0.0, 0.0625, 0.9375, 0.875, 0.9375]]);
        let mut hull = RigidContraption::from_blocks(
            3,
            [4.0, 80.0, 3.0],
            vec![
                BlockCell::new([0, 0, 0], "minecraft:oak_planks", Facing::North),
                chest,
                BlockCell::new([2, 0, 0], "minecraft:iron_block", Facing::North),
            ],
        );
        let floor = |p: Pos| -> &[[f64; 6]] {
            if p[1] <= 79 {
                &[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]
            } else {
                &[]
            }
        };
        for tick in 0..200 {
            step_vessels(&mut [&mut hull], &[PilotInput::default()], 0.05, &floor);
            assert!(
                v_len(v_sub(hull.position, [4.0, 80.0, 3.0])) < 0.02,
                "tick={tick} drifted to {:?} (anchor {:?})",
                hull.position,
                hull.landing_anchor(0)
            );
        }
        assert_eq!(hull.landing_anchor(0), [4, 80, 3]);
    }

    #[test]
    fn resting_vessel_fast_path_stays_grounded_and_wakes_when_floor_removed() {
        let mut hull = RigidContraption::from_blocks(
            10,
            [2.0, 64.0, 2.0],
            vec![BlockCell::new(
                [0, 0, 0],
                "minecraft:oak_planks",
                Facing::North,
            )],
        );
        let floor = |p: Pos| -> &[[f64; 6]] {
            if p[1] == 63 {
                &[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]
            } else {
                &[]
            }
        };
        for _ in 0..10 {
            step_vessels(&mut [&mut hull], &[PilotInput::default()], 0.05, &floor);
        }
        assert!(hull.grounded, "should be grounded after settling");
        let settled_y = hull.position[1];
        assert!((settled_y - 64.0).abs() < 0.02);

        let no_floor = |_: Pos| -> &[[f64; 6]] { &[] };
        for _ in 0..10 {
            step_vessels(&mut [&mut hull], &[PilotInput::default()], 0.05, &no_floor);
        }
        assert!(
            hull.position[1] < settled_y - 0.5,
            "vessel must wake and fall when floor disappears: y={}",
            hull.position[1]
        );
    }

    #[test]
    fn grab_target_lifts_and_moves_vessel_smoothly_without_tunneling() {
        let mut hull = RigidContraption::from_blocks(
            11,
            [0.0, 64.0, 0.0],
            vec![BlockCell::new(
                [0, 0, 0],
                "minecraft:oak_planks",
                Facing::North,
            )],
        );
        let floor_wall = |p: Pos| -> &[[f64; 6]] {
            if p[1] <= 63 || p[0] == 5 {
                &[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]
            } else {
                &[]
            }
        };
        let drive = VesselDrive {
            grab: Some(GrabTarget {
                target_world: [10.0, 68.0, 0.0],
                grab_local: [0.5, 0.5, 0.5],
            }),
            ..Default::default()
        };
        for _ in 0..40 {
            step_vessels_with_drives(&mut [&mut hull], &[drive], 0.05, &floor_wall);
        }
        assert!(
            hull.position[1] > 66.0,
            "must lift off ground: y={}",
            hull.position[1]
        );
        assert!(
            hull.position[0] <= 4.05,
            "grabbed block must not tunnel past wall at x=5: x={}",
            hull.position[0]
        );
    }

    #[test]
    fn empty_shape_vessel_gets_fallback_collider_and_does_not_fall_into_void() {
        let mut grass = BlockCell::new([0, 0, 0], "minecraft:short_grass", Facing::North);
        grass.shape = Some(Vec::new());
        let mut hull = RigidContraption::from_blocks(12, [0.0, 64.0, 0.0], vec![grass]);
        assert!(
            !hull.cached_colliders.is_empty(),
            "fallback collider must exist"
        );
        let floor = |p: Pos| -> &[[f64; 6]] {
            if p[1] <= 63 {
                &[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]
            } else {
                &[]
            }
        };
        for _ in 0..30 {
            step_vessels(&mut [&mut hull], &[PilotInput::default()], 0.05, &floor);
        }
        assert!(
            hull.position[1] >= 63.9,
            "must rest on floor instead of falling: y={}",
            hull.position[1]
        );
    }

    #[test]
    fn nan_pose_is_sanitized_without_panicking() {
        let mut hull = RigidContraption::from_blocks(
            13,
            [f64::NAN, f64::INFINITY, -f64::INFINITY],
            vec![BlockCell::new([0, 0, 0], "minecraft:stone", Facing::North)],
        );
        hull.velocity = [f64::NAN, 0.0, 0.0];
        hull.orientation = [f64::NAN; 4];
        let floor = |_: Pos| -> &[[f64; 6]] { &[] };
        let tel = step_vessels(&mut [&mut hull], &[PilotInput::default()], 0.05, &floor);
        assert_eq!(tel.len(), 1);
        assert!(hull.position.iter().all(|v| v.is_finite()));
        assert!(hull.velocity.iter().all(|v| v.is_finite()));
        assert!(hull.orientation.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn soft_landing_alignment_squares_yaw_and_levels_hull_under_brake() {
        let mut hull = RigidContraption::from_blocks(
            14,
            [0.0, 64.0, 0.0],
            vec![
                BlockCell::new([-1, 0, 0], "minecraft:oak_planks", Facing::North),
                BlockCell::new([1, 0, 0], "minecraft:oak_planks", Facing::North),
            ],
        );
        hull.orientation = crate::math::quat_from_euler(12.0_f64.to_radians(), 0.12, 0.08);
        hull.grounded = true;
        let floor = |p: Pos| -> &[[f64; 6]] {
            if p[1] <= 63 {
                &[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]
            } else {
                &[]
            }
        };
        let brake_drive = VesselDrive {
            input: PilotInput {
                brake: true,
                ..PilotInput::default()
            },
            ..VesselDrive::default()
        };
        for _ in 0..40 {
            step_vessels_with_drives(&mut [&mut hull], &[brake_drive], 0.05, &floor);
        }
        let (yaw, pitch, roll) = quat_to_yaw_pitch_roll(hull.orientation);
        assert!(yaw.abs() < 2.5, "yaw must settle near 0 mod 90: yaw={yaw}");
        assert!(
            pitch.abs() < 2.0 && roll.abs() < 2.0,
            "must level upright: p={pitch} r={roll}"
        );
    }

    #[test]
    #[ignore = "benchmark"]
    fn bench_parked_2048_and_eight_vessels() {
        let mut blocks = Vec::with_capacity(2048);
        for y in 0..8 {
            for x in 0..16 {
                for z in 0..16 {
                    blocks.push(BlockCell::new(
                        [x, y, z],
                        "minecraft:oak_planks",
                        Facing::North,
                    ));
                }
            }
        }
        let mut parked = RigidContraption::from_blocks(100, [0.0, 64.0, 0.0], blocks);
        let floor = |p: Pos| -> &[[f64; 6]] {
            if p[1] <= 63 {
                &[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]
            } else {
                &[]
            }
        };
        for _ in 0..20 {
            step_vessels(&mut [&mut parked], &[PilotInput::default()], 0.05, &floor);
        }
        let mut times_parked = Vec::with_capacity(100);
        for _ in 0..100 {
            let t0 = std::time::Instant::now();
            step_vessels(&mut [&mut parked], &[PilotInput::default()], 0.05, &floor);
            times_parked.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        times_parked.sort_by(f64::total_cmp);

        let mut eight: Vec<RigidContraption> = (0..8)
            .map(|i| {
                RigidContraption::from_blocks(
                    200 + i,
                    [(i as f64) * 3.0, 64.0, 0.0],
                    vec![BlockCell::new(
                        [0, 0, 0],
                        "minecraft:oak_planks",
                        Facing::North,
                    )],
                )
            })
            .collect();
        let mut drives = vec![VesselDrive::default(); 8];
        drives[0].grab = Some(GrabTarget {
            target_world: [0.5, 67.0, 0.5],
            grab_local: [0.5, 0.5, 0.5],
        });
        for _ in 0..20 {
            let mut refs: Vec<&mut RigidContraption> = eight.iter_mut().collect();
            step_vessels_with_drives(&mut refs, &drives, 0.05, &floor);
        }
        let mut times_eight = Vec::with_capacity(100);
        for _ in 0..100 {
            let t0 = std::time::Instant::now();
            let mut refs: Vec<&mut RigidContraption> = eight.iter_mut().collect();
            step_vessels_with_drives(&mut refs, &drives, 0.05, &floor);
            times_eight.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        times_eight.sort_by(f64::total_cmp);

        println!(
            "BENCH_2048_PARKED median={:.4}ms p95={:.4}ms | BENCH_8_WITH_GRAB median={:.4}ms p95={:.4}ms",
            times_parked[50], times_parked[95], times_eight[50], times_eight[95],
        );
    }
}
