//! Simulated spring between two oriented attachment points.
use crate::math::{v_add, v_cross, v_dot, v_len_sq, v_norm, v_scale, v_sub};
use crate::{Facing, Pos, RigidContraption, Vec3, VesselDrive, quat_rotate, quat_rotate_inv};

// Spring forces are evaluated before Rapier integrates the vessel. A large
// spring on a very light contraption must not inject an unbounded velocity in
// one tick, especially when an endpoint was restored from an old save.
const MAX_LINEAR_ACCELERATION: f64 = 120.0;
const MAX_ANGULAR_ACCELERATION: f64 = 180.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    Small,
    Medium,
    Large,
}

/// A live spring. World anchors have no vessel ID. Coordinates and facing
/// stay in the mounting grid, so a moving support can be sampled mid-tick.
#[derive(Clone, Copy, Debug)]
pub struct Connection {
    pub bodies: [Option<u64>; 2],
    pub positions: [Pos; 2],
    pub facings: [Facing; 2],
    pub length: f64,
    pub size: Size,
}

/// A spring endpoint expressed in world coordinates with body-local velocity arms.
#[derive(Clone, Copy)]
pub struct End<'a> {
    body: Option<&'a RigidContraption>,
    block_center: Vec3,
    eye: Vec3,
    normal: Vec3,
    arm: Vec3,
    velocity: Vec3,
    spin: Vec3,
}

impl<'a> End<'a> {
    /// `pos` is in the body's local grid, or in world coordinates for a fixed endpoint.
    pub fn new(body: Option<&'a RigidContraption>, pos: Pos, facing: Facing) -> Self {
        let local_center = pos.map(|x| f64::from(x) + 0.5);
        let local_normal = facing.unit();
        let Some(body) = body else {
            return Self {
                body,
                block_center: local_center,
                eye: v_sub(local_center, v_scale(local_normal, 0.25)),
                normal: local_normal,
                arm: [0.0; 3],
                velocity: [0.0; 3],
                spin: [0.0; 3],
            };
        };

        let block_center = body.local_to_world(local_center);
        let normal = quat_rotate(body.orientation, local_normal);
        let arm = v_sub(
            v_sub(local_center, body.mass.center_of_mass),
            v_scale(local_normal, 0.25),
        );
        let eye = v_sub(block_center, v_scale(normal, 0.25));
        let velocity = v_add(
            body.velocity,
            quat_rotate(body.orientation, v_cross(body.angular_velocity, arm)),
        );
        Self {
            body: Some(body),
            block_center,
            eye,
            normal,
            arm,
            velocity,
            spin: quat_rotate(body.orientation, body.angular_velocity),
        }
    }

    /// World-space block center, used to locate the far spring attachment.
    pub fn center(self) -> Vec3 {
        self.block_center
    }

    /// World-space recessed spring eye.
    pub fn eye(self) -> Vec3 {
        self.eye
    }

    /// World-space spring-facing normal.
    pub fn normal(self) -> Vec3 {
        self.normal
    }

    pub fn velocity(self) -> Vec3 {
        self.velocity
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Impulse {
    linear: Vec3,
    angular: Vec3,
}

impl Impulse {
    pub fn linear(self) -> Vec3 {
        self.linear
    }

    pub fn angular(self) -> Vec3 {
        self.angular
    }

    /// Accumulates this spring's impulse into the vessel's shared physics step.
    pub fn add_to(self, drive: &mut VesselDrive) {
        drive.spring.accumulate(self);
    }

    pub fn accumulate(&mut self, other: Self) {
        let linear = v_add(self.linear, other.linear);
        let angular = v_add(self.angular, other.angular);
        if finite(linear) {
            self.linear = linear;
        }
        if finite(angular) {
            self.angular = angular;
        }
    }
}

fn finite(v: Vec3) -> bool {
    v.into_iter().all(f64::is_finite)
}

fn impulse_cap(end: End<'_>, dt: f64) -> (f64, f64) {
    let Some(body) = end.body else {
        return (f64::INFINITY, f64::INFINITY);
    };
    let mass = body.mass.total_mass.max(10.0);
    let inertia = body
        .mass
        .moments()
        .into_iter()
        .map(|value| value.max(1.0))
        .fold(f64::INFINITY, f64::min);
    (
        mass * MAX_LINEAR_ACCELERATION * dt,
        inertia * MAX_ANGULAR_ACCELERATION * dt,
    )
}

// Keep equal-and-opposite spring impulses equal when a large correction has
// to be capped. Damping can still make the two final impulses differ before
// this shared safety limit is applied.
fn cap_pair(mut impulses: [Impulse; 2], a: End<'_>, b: End<'_>, dt: f64) -> [Impulse; 2] {
    let (linear_a, angular_a) = impulse_cap(a, dt);
    let (linear_b, angular_b) = impulse_cap(b, dt);
    let linear_limit = linear_a.min(linear_b);
    let angular_limit = angular_a.min(angular_b);
    let linear_peak = impulses
        .iter()
        .map(|impulse| v_len_sq(impulse.linear).sqrt())
        .fold(0.0, f64::max);
    let angular_peak = impulses
        .iter()
        .map(|impulse| v_len_sq(impulse.angular).sqrt())
        .fold(0.0, f64::max);
    if linear_peak > linear_limit && linear_limit.is_finite() {
        let scale = linear_limit / linear_peak;
        for impulse in &mut impulses {
            impulse.linear = v_scale(impulse.linear, scale);
        }
    }
    if angular_peak > angular_limit && angular_limit.is_finite() {
        let scale = angular_limit / angular_peak;
        for impulse in &mut impulses {
            impulse.angular = v_scale(impulse.angular, scale);
        }
    }
    impulses
}

fn valid_mass(body: &RigidContraption) -> bool {
    body.mass.total_mass.is_finite()
        && body.mass.total_mass > 0.0
        && finite(body.mass.center_of_mass)
        && body
            .mass
            .inertia_diag
            .into_iter()
            .all(|value| value.is_finite() && value > 0.0)
}

fn valid_end(end: End<'_>) -> bool {
    finite(end.block_center)
        && finite(end.eye)
        && finite(end.normal)
        && finite(end.arm)
        && finite(end.velocity)
        && finite(end.spin)
        && end.body.is_none_or(valid_mass)
}

// Clamp damping independently for linear and angular velocity so it cannot add energy.
fn damping(velocity: Vec3, change: Vec3) -> f64 {
    let loss = -v_dot(velocity, change);
    let speed_sq = v_len_sq(velocity);
    if !loss.is_finite() || !speed_sq.is_finite() {
        0.0
    } else if loss < 0.0 {
        0.0
    } else if 10.0 * loss < speed_sq {
        1.0
    } else if speed_sq < 1e-10 {
        speed_sq / (loss + 1e-10)
    } else {
        let ratio = loss / speed_sq;
        if ratio <= f64::EPSILON {
            1.0
        } else {
            -(-ratio).exp_m1() / ratio
        }
    }
}

impl End<'_> {
    fn impulse(self, force: Vec3, alignment: Vec3, drag: Vec3, twist: Vec3, dt: f64) -> Impulse {
        let Some(body) = self.body else {
            return Impulse::default();
        };
        let to_local = |v| quat_rotate_inv(body.orientation, v);
        let force_local = to_local(force);
        let drag_local = to_local(drag);
        let angular_drag = v_add(to_local(twist), v_cross(self.arm, drag_local));
        let angular_spring = v_add(to_local(alignment), v_cross(self.arm, force_local));
        let linear_velocity = to_local(body.velocity);
        let linear_change = v_scale(drag_local, dt / body.mass.total_mass);
        let angular_change = v_scale(body.mass.angular_response(angular_drag), dt);
        let linear_scale = damping(linear_velocity, linear_change);
        let angular_scale = damping(body.angular_velocity, angular_change);
        let damped_linear = quat_rotate(body.orientation, v_scale(drag_local, linear_scale * dt));
        let angular = v_add(angular_spring, v_scale(angular_drag, angular_scale));
        Impulse {
            linear: v_add(v_scale(force, dt), damped_linear),
            angular: v_scale(angular, dt),
        }
    }
}

/// Separation at which the spring warning saturates and the snap timer can start.
pub fn snap_limit(length: f64) -> f64 {
    length * 4. + 2.
}

/// The moving controller measures the far block's centre from its own eye.
pub fn beyond_snap_distance(a: End<'_>, b: End<'_>, length: f64) -> bool {
    let (controller, partner) = if a.body.is_none() { (b, a) } else { (a, b) };
    let distance_sq = v_len_sq(v_sub(partner.block_center, controller.eye));
    let limit = snap_limit(length);
    distance_sq.is_finite() && distance_sq > limit * limit
}

/// Evaluate once with the controller endpoint first when both ends move.
/// A world anchor may be passed first, in which case the moving endpoint controls the solve.
pub fn solve(a: End<'_>, b: End<'_>, length: f64, size: Size, dt: f64) -> ([Impulse; 2], bool) {
    if !length.is_finite()
        || !(1.0..=9.0).contains(&length)
        || !dt.is_finite()
        || dt <= 0.0
        || a.body.map(|body| body.id) == b.body.map(|body| body.id)
        || !valid_end(a)
        || !valid_end(b)
    {
        return (Default::default(), false);
    }

    let swapped = a.body.is_none() && b.body.is_some();
    let (controller, partner) = if swapped { (b, a) } else { (a, b) };
    if controller.body.is_none() {
        return (Default::default(), false);
    }
    // SpringBlockEntity$1 maps the switch cases to LARGE, MEDIUM, SMALL.
    let factor = match size {
        Size::Small => 0.5,
        Size::Medium => 1.0,
        Size::Large => 8.0,
    };
    // physicsTick transforms getCenter() for the controller (recessed by
    // 1/4 block), but atCenterOf(partnerPos) for the far end. Its cross
    // product negates the partner normal in place before the lerp. Keep
    // the shorter average for oblique mounts until projecting the twist.
    let span = v_sub(partner.block_center, controller.eye);
    let average_normal = v_scale(v_sub(controller.normal, partner.normal), 0.5);
    let error = v_sub(span, v_scale(average_normal, length - 0.75));
    let force = v_scale(error, 0.5 * 145.0 * factor);
    let alignment = v_scale(
        v_cross(controller.normal, v_scale(partner.normal, -1.0)),
        20.0 * factor,
    );
    let drag = v_scale(v_sub(partner.velocity, controller.velocity), 4.5 * factor);
    let normal_axis = v_norm(average_normal);
    let relative_spin = v_sub(controller.spin, partner.spin);
    let twist = v_scale(
        normal_axis,
        -2.0 * factor * v_dot(normal_axis, relative_spin),
    );

    let controller_impulse = controller.impulse(force, alignment, drag, twist, dt);
    let partner_impulse = partner.impulse(
        v_scale(force, -1.0),
        v_scale(alignment, -1.0),
        v_scale(drag, -1.0),
        v_scale(twist, -1.0),
        dt,
    );
    if !finite(controller_impulse.linear)
        || !finite(controller_impulse.angular)
        || !finite(partner_impulse.linear)
        || !finite(partner_impulse.angular)
    {
        return (Default::default(), false);
    }
    let snaps = beyond_snap_distance(controller, partner, length);
    let impulses = if swapped {
        [partner_impulse, controller_impulse]
    } else {
        [controller_impulse, partner_impulse]
    };
    let impulses = cap_pair(impulses, a, b, dt);
    (impulses, snaps)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LengthChangeError {
    InvalidInput,
    MinimumLength,
    MaximumLength,
    TooStretched,
    TooCompressed,
}

/// Applies Simulated's quarter-block length step and attachment-distance limits.
pub fn change_length(
    desired_length: f64,
    delta: f64,
    center_distance_squared: f64,
) -> Result<f64, LengthChangeError> {
    if !desired_length.is_finite()
        || !(1.0..=9.0).contains(&desired_length)
        || !delta.is_finite()
        || !center_distance_squared.is_finite()
        || center_distance_squared < 0.0
    {
        return Err(LengthChangeError::InvalidInput);
    }
    if delta > 0.0 && desired_length >= 9.0 {
        return Err(LengthChangeError::MaximumLength);
    }
    if delta < 0.0 && desired_length <= 1.0 {
        return Err(LengthChangeError::MinimumLength);
    }

    let next = ((desired_length + delta).clamp(1.0, 9.0) * 4.0).round() / 4.0;
    let distance_sq = center_distance_squared + 1.0;
    if delta < 0.0 && distance_sq > 4.0 * next * next {
        return Err(LengthChangeError::TooStretched);
    }
    if delta > 0.0 && distance_sq < next * next / 4.0 {
        return Err(LengthChangeError::TooCompressed);
    }
    Ok(next)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SnapTimer {
    elapsed: f64,
}

impl SnapTimer {
    /// Returns true after the spring remains beyond its snap distance for 0.75 seconds.
    pub fn tick(&mut self, beyond_snap_distance: bool, dt: f64) -> bool {
        if !beyond_snap_distance {
            self.elapsed = 0.0;
            return false;
        }
        if !dt.is_finite() || dt <= 0.0 {
            return false;
        }
        self.elapsed = (self.elapsed + dt).min(0.751);
        // Fifteen 50 ms ticks sum to 0.7500000000000001 in binary64.
        self.elapsed > 0.75 + f64::EPSILON
    }

    pub fn elapsed(self) -> f64 {
        self.elapsed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BlockCell, step_vessels_with_drives};

    fn hull(id: u64, x: f64) -> RigidContraption {
        RigidContraption::from_blocks(
            id,
            [x, 64.0, 0.0],
            vec![BlockCell::new([0; 3], "simulated:spring", Facing::East)],
        )
    }

    fn offset_hull(id: u64, x: f64) -> RigidContraption {
        RigidContraption::from_blocks(
            id,
            [x, 64.0, 0.0],
            vec![
                BlockCell::new([0, 0, 0], "simulated:spring", Facing::East),
                BlockCell::new([0, 2, 0], "minecraft:iron_block", Facing::North),
            ],
        )
    }

    #[test]
    fn falling_load_reacts_to_spring_motion_during_the_first_server_tick() {
        // Initially stationary, vertical spring at rest. For the first tick
        // no aerodynamic drag is sampled. The exact damped oscillator has
        // v(t) = -g exp(-gamma t) sin(omega t) / omega.
        let mut load = hull(1, 0.);
        let spring = Connection {
            bodies: [None, Some(1)],
            positions: [[0, 67, 0], [0; 3]],
            facings: [Facing::Down, Facing::Up],
            length: 4.,
            size: Size::Large,
        };
        let dt = 0.05;
        let gamma = 36.0_f64 / (2. * 80.);
        let omega = (580. / 80. - gamma * gamma).sqrt();
        let expected = -9.81 * (-gamma * dt).exp() * (omega * dt).sin() / omega;
        crate::rapier_world::step_with_constraints(
            &mut [&mut load],
            &[],
            &mut Default::default(),
            &[],
            &[spring],
            dt,
            &|_| [],
        );
        assert!(
            (load.velocity[1] - expected).abs() < 0.0025,
            "actual {} expected {expected}",
            load.velocity[1]
        );
        // A missing second vessel must not turn into a world pin.
        let mut free = hull(1, 0.);
        let missing = Connection {
            bodies: [Some(2), Some(1)],
            length: 1.,
            ..spring
        };
        crate::rapier_world::step_with_constraints(
            &mut [&mut free],
            &[],
            &mut Default::default(),
            &[],
            &[missing],
            dt,
            &|_| [],
        );
        assert!((free.velocity[1] + 9.81 * dt).abs() < 0.0001);
    }

    #[test]
    fn live_suspension_and_twin_winch_share_time_but_not_travel() {
        let mut suspended = hull(1, 0.);
        let mut hoisted = hull(2, 6.);
        hoisted.velocity[1] = -8.;
        let spring = Connection {
            bodies: [None, Some(1)],
            positions: [[0, 67, 0], [0; 3]],
            facings: [Facing::Down, Facing::Up],
            length: 4.,
            size: Size::Large,
        };
        let mut cables = [0.25, 0.75].map(|x| crate::rope::Tether {
            via: None,
            bodies: [Some(2), None],
            points: [[x, 0.5, 0.5], [6. + x, 72.5, 0.5]],
            previous_length: 8.,
            length: 8.,
        });
        for tick in 0..480 {
            for cable in &mut cables {
                cable.previous_length = cable.length;
                if (1..=16).contains(&tick) {
                    cable.length -= 0.125;
                }
            }
            crate::rapier_world::step_with_constraints(
                &mut [&mut suspended, &mut hoisted],
                &[],
                &mut Default::default(),
                &cables,
                &[spring],
                0.05,
                &|_| [],
            );
            if tick <= 16 || tick > 40 {
                let y = 64. + f64::from(tick.min(16)) * 0.125;
                assert!(
                    (hoisted.position[1] - y).abs() < 0.005,
                    "{tick} {:?}",
                    hoisted.position
                );
                assert!(v_len_sq(hoisted.angular_velocity) < 0.0001);
            }
            if tick >= 440 {
                assert!((suspended.position[1] - (64. - 80. * 9.81 / 580.)).abs() < 0.01);
                assert!(suspended.velocity[1].abs() < 0.025);
            }
        }
    }

    #[test]
    fn two_falling_hulls_oscillate_about_their_shared_center() {
        let (mut a, mut b) = (hull(1, 0.), hull(2, 4.));
        let spring = Connection {
            bodies: [Some(1), Some(2)],
            positions: [[0; 3]; 2],
            facings: [Facing::East, Facing::West],
            length: 4.,
            size: Size::Large,
        };
        let mut compressed = false;
        let mut rebounded = false;
        for _ in 0..48 {
            crate::rapier_world::step_with_constraints(
                &mut [&mut a, &mut b],
                &[],
                &mut Default::default(),
                &[],
                &[spring],
                0.05,
                &|_| [],
            );
            let gap = b.position[0] - a.position[0];
            compressed |= gap < 2.6;
            rebounded |= compressed && gap > 3.2;
            assert!((a.position[0] + b.position[0] - 4.).abs() < 1e-6);
            assert!((a.position[1] - b.position[1]).abs() < 1e-6);
        }
        assert!(rebounded);
    }

    #[test]
    fn suspended_load_oscillates_and_settles_at_the_weighted_extension() {
        let mut body = hull(1, 0.);
        let mount = End::new(None, [0, 67, 0], Facing::Down);
        // Four blocks at rest put the controller at y=64. An 80 kg load
        // extends a large (580 N/m) spring by about 1.35 blocks.
        let equilibrium = 64. - 80. * 9.81 / 580.;
        let mut low = 64.0_f64;
        let mut rebound = false;
        for tick in 0..480 {
            let moving = End::new(Some(&body), [0; 3], Facing::Up);
            let ([_, impulse], snap) = solve(mount, moving, 4., Size::Large, 0.05);
            assert!(!snap);
            let mut drive = VesselDrive::default();
            impulse.add_to(&mut drive);
            step_vessels_with_drives(&mut [&mut body], &[drive], 0.05, &|_| []);
            low = low.min(body.position[1]);
            rebound |= low < equilibrium - 0.5 && body.position[1] > equilibrium;
            if tick >= 440 {
                assert!((body.position[1] - equilibrium).abs() < 0.01);
                assert!(body.velocity[1].abs() < 0.025);
            }
        }
        assert!(rebound);
    }

    #[test]
    fn target_length_and_size_set_force_in_each_direction() {
        let body = hull(1, 0.0);
        let a = End::new(Some(&body), [0, 0, 0], Facing::East);
        let b = End::new(None, [3, 64, 0], Facing::West);
        for (size, factor) in [(Size::Small, 0.5), (Size::Medium, 1.0), (Size::Large, 8.0)] {
            for (length, expected) in [(3.0, 3.625), (4.0, 0.0), (5.0, -3.625)] {
                let ([impulse, fixed], _) = solve(a, b, length, size, 0.05);
                assert_eq!(impulse.linear, [expected * factor, 0.0, 0.0]);
                assert_eq!(fixed.linear, [0.0; 3]);
            }
        }
    }

    #[test]
    fn endpoint_facing_supports_all_six_block_directions() {
        let directions = [
            (Facing::East, [1, 0, 0]),
            (Facing::West, [-1, 0, 0]),
            (Facing::Up, [0, 1, 0]),
            (Facing::Down, [0, -1, 0]),
            (Facing::South, [0, 0, 1]),
            (Facing::North, [0, 0, -1]),
        ];
        for (facing, direction) in directions {
            let opposite = directions
                .into_iter()
                .find(|(_, d)| *d == direction.map(|x| -x))
                .unwrap()
                .0;
            let body = hull(1, 0.0);
            let partner = [3 * direction[0], 64 + 3 * direction[1], 3 * direction[2]];
            let ([impulse, _], _) = solve(
                End::new(Some(&body), [0, 0, 0], facing),
                End::new(None, partner, opposite),
                3.0,
                Size::Medium,
                0.05,
            );
            assert_eq!(
                impulse.linear,
                [
                    direction[0] as f64 * 3.625,
                    direction[1] as f64 * 3.625,
                    direction[2] as f64 * 3.625
                ],
                "{facing:?}"
            );
        }
    }

    #[test]
    fn diagonal_attachment_normals_keep_the_raw_average_for_offset() {
        let body = hull(1, 0.0);
        let ([impulse, _], _) = solve(
            End::new(Some(&body), [0, 0, 0], Facing::East),
            End::new(None, [0, 64, 0], Facing::North),
            3.0,
            Size::Medium,
            0.05,
        );
        let expected = [-3.171875, 0.0, -4.078125];
        for (actual, expected) in impulse.linear.into_iter().zip(expected) {
            assert!((actual - expected).abs() < 1e-10, "{actual} != {expected}");
        }
    }

    #[test]
    fn world_anchor_first_still_applies_the_impulse_to_the_vessel() {
        let body = hull(1, 0.0);
        let anchor = End::new(None, [3, 64, 0], Facing::West);
        let moving = End::new(Some(&body), [0, 0, 0], Facing::East);
        let ([fixed, impulse], _) = solve(anchor, moving, 3.0, Size::Medium, 0.05);
        assert_eq!(fixed, Impulse::default());
        assert_eq!(impulse.linear, [3.625, 0.0, 0.0]);
    }

    #[test]
    fn paired_vessels_exchange_opposite_impulses_in_rapier() {
        let mut a = offset_hull(1, 0.0);
        let mut b = offset_hull(2, 4.0);
        let (pair, _) = solve(
            End::new(Some(&a), [0, 0, 0], Facing::East),
            End::new(Some(&b), [0, 0, 0], Facing::West),
            4.0,
            Size::Medium,
            0.05,
        );
        assert_eq!(pair[0].linear, [3.625, 0.0, 0.0]);
        assert_eq!(pair[1].linear, [-3.625, 0.0, 0.0]);
        assert!(pair[0].angular[2] > 0.0);
        assert!(pair[1].angular[2] < 0.0);
        assert!((pair[0].angular[2] + pair[1].angular[2]).abs() < 1e-12);

        let mut drives = [VesselDrive::default(); 2];
        for (impulse, drive) in pair.into_iter().zip(&mut drives) {
            impulse.add_to(drive);
        }
        step_vessels_with_drives(&mut [&mut a, &mut b], &drives, 0.05, &|_| {
            Vec::<[f64; 6]>::new()
        });
        let momentum_a = a.velocity[0] * a.mass.total_mass;
        let momentum_b = b.velocity[0] * b.mass.total_mass;
        assert!(momentum_a > 0.0 && momentum_b < 0.0);
        assert!((momentum_a + momentum_b).abs() < 1e-6);
    }

    #[test]
    fn linear_and_angular_damping_are_clamped_per_body() {
        let mut a = hull(1, 0.0);
        let mut b = hull(2, 3.0);
        a.velocity = [2.0, 0.0, 0.0];
        b.velocity = [1.0, 0.0, 0.0];
        a.angular_velocity = [1.0, 0.0, 0.0];
        let ([i, j], _) = solve(
            End::new(Some(&a), [0, 0, 0], Facing::East),
            End::new(Some(&b), [0, 0, 0], Facing::West),
            4.0,
            Size::Medium,
            0.05,
        );
        assert_eq!(i.linear, [-0.225, 0.0, 0.0]);
        assert_eq!(j.linear, [0.0, 0.0, 0.0]);
        assert_eq!(i.angular, [-0.1, 0.0, 0.0]);
        assert_eq!(j.angular, [0.0; 3]);
    }

    #[test]
    fn invalid_or_same_vessel_endpoints_produce_no_impulses() {
        let a = hull(1, 0.0);
        let b = hull(1, 3.0);
        let moving = End::new(Some(&a), [0, 0, 0], Facing::East);
        let fixed = End::new(None, [3, 0, 0], Facing::East);
        for (length, dt) in [
            (0.0, 0.05),
            (10.0, 0.05),
            (f64::NAN, 0.05),
            (3.0, 0.0),
            (3.0, f64::INFINITY),
        ] {
            assert_eq!(
                solve(moving, fixed, length, Size::Medium, dt),
                ([Impulse::default(); 2], false)
            );
        }
        let same = solve(
            moving,
            End::new(Some(&b), [0, 0, 0], Facing::East),
            3.0,
            Size::Medium,
            0.05,
        );
        assert_eq!(same, ([Impulse::default(); 2], false));
        assert_eq!(
            solve(
                fixed,
                End::new(None, [8, 0, 0], Facing::West),
                3.0,
                Size::Medium,
                0.05
            ),
            ([Impulse::default(); 2], false)
        );
    }

    #[test]
    fn snap_threshold_uses_the_controller_eye_and_target_block_center() {
        let body = hull(1, 0.0);
        let controller = End::new(Some(&body), [0, 0, 0], Facing::East);
        let nearby = End::new(None, [13, 64, 0], Facing::West);
        let distant = End::new(None, [14, 64, 0], Facing::West);
        assert!(!solve(controller, nearby, 3.0, Size::Medium, 0.05).1);
        assert!(solve(controller, distant, 3.0, Size::Medium, 0.05).1);
    }

    #[test]
    fn snap_timer_requires_continuous_stretch_and_resets_when_recovered() {
        let mut timer = SnapTimer::default();
        for _ in 0..7 {
            assert!(!timer.tick(true, 0.1));
        }
        assert!(!timer.tick(false, 0.1));
        assert_eq!(timer.elapsed(), 0.0);
        for _ in 0..7 {
            assert!(!timer.tick(true, 0.1));
        }
        assert!(timer.tick(true, 0.1));
        assert!(timer.tick(true, f64::MAX));
        assert!(!timer.tick(true, f64::NAN));
    }

    #[test]
    fn desired_length_changes_use_quarter_steps_and_reject_invalid_stretch() {
        assert_eq!(change_length(4.0, 0.13, 10.0), Ok(4.25));
        assert_eq!(change_length(4.0, -0.13, 10.0), Ok(3.75));
        assert_eq!(
            change_length(4.0, -0.25, 100.0),
            Err(LengthChangeError::TooStretched)
        );
        assert_eq!(
            change_length(4.0, 0.25, 0.0),
            Err(LengthChangeError::TooCompressed)
        );
        assert_eq!(
            change_length(9.0, 0.25, 100.0),
            Err(LengthChangeError::MaximumLength)
        );
        assert_eq!(
            change_length(1.0, -0.25, 100.0),
            Err(LengthChangeError::MinimumLength)
        );
        assert_eq!(
            change_length(4.0, f64::INFINITY, 1.0),
            Err(LengthChangeError::InvalidInput)
        );
    }

    #[test]
    fn spring_tracks_rotated_attachment_axis_and_opposing_facings() {
        let mut body = hull(1, 0.0);
        body.orientation = crate::math::quat_from_euler(std::f64::consts::FRAC_PI_2, 0.0, 0.0);
        let fixed = End::new(None, [0, 64, -3], Facing::South);
        let moving = End::new(Some(&body), [0, 0, 0], Facing::East);
        let ([impulse, _], snaps) = solve(moving, fixed, 3.0, Size::Medium, 0.05);
        assert!(!snaps);
        assert!((impulse.linear[2] + 3.625).abs() < 1e-12);
        assert!(impulse.linear[0].abs() < 1e-12);
        assert!(impulse.linear[1].abs() < 1e-12);

        let ([rest, _], _) = solve(moving, fixed, 4.0, Size::Medium, 0.05);
        assert!(rest.linear.into_iter().all(|value| value.abs() < 1e-12));
    }

    #[test]
    fn attachment_velocity_damping_includes_rotation_about_offset_com() {
        let mut a = offset_hull(1, 0.0);
        let mut b = offset_hull(2, 3.0);
        a.angular_velocity = [0.0, 0.0, 0.5];
        b.angular_velocity = [0.0, 0.0, -0.25];
        let ea = End::new(Some(&a), [0, 0, 0], Facing::East);
        let eb = End::new(Some(&b), [0, 0, 0], Facing::West);
        assert!(ea.velocity()[1] < 0.0);
        assert!(eb.velocity()[1] < 0.0);

        let ([ia, ib], _) = solve(ea, eb, 4.0, Size::Medium, 0.05);
        assert!(ia.linear.into_iter().all(f64::is_finite));
        assert!(ib.linear.into_iter().all(f64::is_finite));
        assert!(ia.angular.into_iter().all(f64::is_finite));
        assert!(ib.angular.into_iter().all(f64::is_finite));
    }

    #[test]
    fn non_finite_state_and_overflow_never_produce_drive_impulses() {
        let mut body = hull(1, 0.0);
        body.velocity[0] = f64::MAX;
        let moving = End::new(Some(&body), [0, 0, 0], Facing::East);
        let fixed = End::new(None, [3, 64, 0], Facing::West);
        let (impulses, _) = solve(moving, fixed, 3.0, Size::Medium, 0.05);
        assert_eq!(impulses, [Impulse::default(); 2]);

        body.velocity = [f64::NAN, 0.0, 0.0];
        let moving = End::new(Some(&body), [0, 0, 0], Facing::East);
        assert_eq!(
            solve(moving, fixed, 3.0, Size::Medium, 0.05),
            ([Impulse::default(); 2], false)
        );

        let mut drive = VesselDrive::default();
        drive.spring.angular = [f64::MAX, 0.0, 0.0];
        Impulse {
            linear: [0.0; 3],
            angular: [f64::MAX, 0.0, 0.0],
        }
        .add_to(&mut drive);
        assert_eq!(drive.spring.angular, [f64::MAX, 0.0, 0.0]);
    }

    #[test]
    fn large_spring_correction_is_capped_for_a_light_vessel() {
        let body = hull(1, 0.0);
        let anchor = End::new(None, [30, 64, 0], Facing::West);
        let ([impulse, fixed], _) = solve(
            End::new(Some(&body), [0, 0, 0], Facing::East),
            anchor,
            1.0,
            Size::Large,
            0.05,
        );
        let linear_limit = body.mass.total_mass.max(10.0) * MAX_LINEAR_ACCELERATION * 0.05;
        let angular_limit = body
            .mass
            .inertia_diag
            .into_iter()
            .map(|v| v.max(1.0))
            .fold(f64::INFINITY, f64::min)
            * MAX_ANGULAR_ACCELERATION
            * 0.05;
        assert!(v_len_sq(impulse.linear).sqrt() <= linear_limit + 1e-9);
        assert!(v_len_sq(impulse.angular).sqrt() <= angular_limit + 1e-9);
        assert_eq!(fixed, Impulse::default());
    }
}
