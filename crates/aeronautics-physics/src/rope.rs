//! Endpoint rope physics and segmented cable geometry. No tension while slack.
use crate::RigidContraption;
use crate::math::{
    Vec3, quat_rotate, quat_rotate_inv, v_add, v_cross, v_dot, v_len, v_scale, v_sub,
};

pub mod routing;

pub const RANGE: f64 = 40.0;
/// ServerRopeStrand.SEGMENT_LENGTH. Only the piece at the winch is fractional.
pub const SEGMENT_LENGTH: f64 = 1.0;
/// Finer arc samples for line rendering, independent of the model joints.
const CURVE_SPACING: f64 = 0.125;

/// Loaded endpoints for a single Rapier step. Points are in vessel grid coordinates
/// for moving holders and in world coordinates for fixed holders.
#[derive(Clone, Copy, Debug)]
pub struct Tether {
    pub bodies: [Option<u64>; 2],
    pub points: [Vec3; 2],
    /// First and last support when two moving ends share the free length.
    pub via: Option<[Vec3; 2]>,
    /// Free span(s). Fixed spans along the supports have already been deducted.
    pub length: f64,
    /// Paid-out length at the start of the tick, before motor travel.
    pub previous_length: f64,
}

// Tension is applied as a pending impulse before Rapier steps the hull. This
// keeps a restored or very fast vessel from receiving an unbounded velocity
// jump while still allowing a taut cable to pull hard on ordinary ticks.
const MAX_ENDPOINT_VELOCITY_CHANGE: f64 = 18.0;
/// Sable's free-rope constraint configures a linear velocity motor with this damping.
pub const LINEAR_MOTOR_DAMPING: f64 = 0.25;
/// Sable's free-rope constraint configures angular velocity motors with this damping.
pub const ANGULAR_MOTOR_DAMPING: f64 = 1.3;

/// The winch stops winding in and starts creaking at the same strain.
pub fn overstretched(length: f64, distance: f64) -> bool {
    distance > length * 1.25
}

/// Create converts RPM to blocks per server tick. A stretched cable can still pay out.
pub fn wind(length: f64, distance: f64, rpm: f32) -> f64 {
    if !rpm.is_finite() || !distance.is_finite() || !length.is_finite() {
        return length;
    }
    let delta = (f64::from(rpm) / 512.).clamp(-0.49, 0.49);
    if (delta < 0. && overstretched(length, distance)) || (delta > 0. && distance > RANGE) {
        return length;
    }
    (length + delta).clamp(1., RANGE)
}

/// The world position and velocity of a point in a world or vessel grid.
#[derive(Clone, Copy)]
pub struct Point<'a> {
    body: Option<&'a RigidContraption>,
    arm: Vec3,
    pub position: Vec3,
    velocity: Vec3,
}

impl<'a> Point<'a> {
    pub fn new(body: Option<&'a RigidContraption>, point: Vec3) -> Self {
        if let Some(b) = body {
            let arm = v_sub(point, b.mass.center_of_mass);
            Self {
                body,
                arm,
                position: b.local_to_world(point),
                velocity: v_add(
                    b.velocity,
                    quat_rotate(b.orientation, v_cross(b.angular_velocity, arm)),
                ),
            }
        } else {
            Self {
                body,
                arm: [0.; 3],
                position: point,
                velocity: [0.; 3],
            }
        }
    }

    pub(crate) fn moving(mut self, linear: Vec3, spin: Vec3) -> Self {
        if let Some(body) = self.body {
            self.velocity = v_add(
                linear,
                v_cross(spin, quat_rotate(body.orientation, self.arm)),
            );
        }
        self
    }

    // Rapier receives world linear impulses and body-local angular impulses.
    // Use the same mass and inertia floors as step_vessels_with_drives.
    fn response(self, axis: Vec3) -> (f64, Vec3) {
        let Some(b) = self.body else {
            return (0., [0.; 3]);
        };
        let torque = v_cross(self.arm, quat_rotate_inv(b.orientation, axis));
        let inv = 1. / b.mass.total_mass.max(10.) + v_dot(torque, b.mass.angular_response(torque));
        (inv, torque)
    }
}

fn finite_vector(value: Vec3) -> bool {
    value.into_iter().all(f64::is_finite)
}

fn valid_point(point: Point<'_>) -> bool {
    finite_vector(point.position)
        && finite_vector(point.velocity)
        && finite_vector(point.arm)
        && point.body.is_none_or(|body| {
            finite_vector(body.velocity)
                && finite_vector(body.angular_velocity)
                && finite_vector(body.mass.center_of_mass)
                && body.orientation.into_iter().all(f64::is_finite)
                && body.mass.total_mass.is_finite()
                && body.mass.total_mass > 0.0
                && body
                    .mass
                    .inertia_diag
                    .into_iter()
                    .all(|value| value.is_finite() && value > 0.0)
        })
}

/// Returns points for a slack rope between two eyes.
///
/// The curve is a catenary in the plane of the eyes and gravity. A nearly
/// vertical span stays straight, which prevents a horizontal rope sag from
/// appearing when a winch hangs below its connector. The returned points are
/// ordered from `a` to `b` and always include both endpoints.
pub fn rope_points(a: Vec3, b: Vec3, length: f64, max_segments: usize) -> Vec<Vec3> {
    if !finite_vector(a) || !finite_vector(b) || !length.is_finite() || max_segments == 0 {
        return Vec::new();
    }
    let delta = v_sub(b, a);
    let distance = v_len(delta);
    if !distance.is_finite() || distance <= 1e-9 || length <= distance * (1.0 + 1e-9) {
        return vec![a, b];
    }

    // Solve in the vertical plane, with world gravity pointing down. For
    // unequal eye heights the low point moves toward the lower socket.
    // A rotated symmetric curve would bend back beyond that socket.
    let horizontal = delta[0].hypot(delta[2]);
    if horizontal <= 1e-9 {
        return vec![a, b];
    }
    let rise = delta[1];
    // Eliminate the unknown horizontal shift using the arc length and rise:
    // 2 * scale * sinh(u) = sqrt(L^2 - rise^2), u = horizontal / (2 * scale).
    let ratio = ((length - rise) * (length + rise)).sqrt() / horizontal;
    let mut low = 0.0;
    let mut high: f64 = 1.0;
    while high < 32.0 && high.sinh() / high < ratio {
        high *= 2.0;
    }
    for _ in 0..44 {
        let mid = (low + high) * 0.5;
        if mid.sinh() / mid < ratio {
            low = mid;
        } else {
            high = mid;
        }
    }
    let u = ((low + high) * 0.5).max(1e-8);
    let scale = horizontal / (2.0 * u);
    // Signed arc distance from the low point at the first eye.
    let start = (rise / u.tanh() - length) * 0.5;
    let start_x = (start / scale).asinh();
    let start_y = scale.hypot(start);
    let required = (length / CURVE_SPACING).ceil();
    let segments = required.clamp(1.0, max_segments as f64) as usize;

    (0..=segments)
        .map(|index| {
            if index == 0 {
                return a;
            }
            if index == segments {
                return b;
            }
            let arc = start + length * (index as f64 / segments as f64);
            let t = (((arc / scale).asinh() - start_x) / (2.0 * u)).clamp(0.0, 1.0);
            [
                a[0] + delta[0] * t,
                a[1] + (scale.hypot(arc) - start_y),
                a[2] + delta[2] * t,
            ]
        })
        .collect()
}

#[derive(Default, Debug, PartialEq, Copy, Clone)]
pub struct Pull {
    pub linear: Vec3,
    pub angular: Vec3,
}

/// A unilateral velocity constraint with gradual correction of existing stretch.
/// A fast approach releases tension, even before the cable becomes slack.
pub fn tension(points: [Point<'_>; 2], length: f64, dt: f64) -> [Pull; 2] {
    if length < 1. {
        return Default::default();
    }
    winding_tension(points, length, 0., dt)
}

pub(crate) fn winding_tension(
    [a, b]: [Point<'_>; 2],
    length: f64,
    winding: f64,
    dt: f64,
) -> [Pull; 2] {
    guided_tension([a, b], None, length, winding, dt, &mut CableStep::new(dt))
}

/// Correct existing stretch over a game tick. Velocity projection and
/// predicted forces spend the same allowance, including across substeps.
pub(crate) struct CableStep {
    tick_dt: f64,
    remaining: f64,
}

impl CableStep {
    pub(crate) fn new(tick_dt: f64) -> Self {
        Self {
            tick_dt,
            remaining: MAX_ENDPOINT_VELOCITY_CHANGE,
        }
    }
}

/// Frictionless world contacts carry the reaction between the two tangent
/// directions. Only the component of socket motion along its own span takes
/// up slack, with equal tension at the two ends even on unequal hulls.
pub(crate) fn guided_tension(
    [a, b]: [Point<'_>; 2],
    via: Option<[Vec3; 2]>,
    length: f64,
    winding: f64,
    dt: f64,
    step: &mut CableStep,
) -> [Pull; 2] {
    if step.remaining <= 0. {
        return Default::default();
    }
    let [start, end] = via.unwrap_or([b.position, a.position]);
    let distance = v_len(v_sub(start, a.position))
        + if via.is_some() {
            v_len(v_sub(end, b.position))
        } else {
            0.
        };
    if a.body.map(|b| b.id) == b.body.map(|b| b.id)
        || !valid_point(a)
        || !valid_point(b)
        || !(0.125..=RANGE).contains(&length)
        || !distance.is_finite()
        || distance <= 1e-9
        || !dt.is_finite()
        || dt <= 0.
    {
        return Default::default();
    }
    let axis_a = crate::math::v_norm(v_sub(start, a.position));
    let axis_b = crate::math::v_norm(v_sub(end, b.position));
    let (inv_a, torque_a) = a.response(axis_a);
    let (inv_b, torque_b) = b.response(axis_b);
    let speed = -v_dot(a.velocity, axis_a) - v_dot(b.velocity, axis_b);
    // Recover a fifth of the error per step, capped at ten blocks per second.
    let effective_inverse_mass = inv_a + inv_b;
    if !effective_inverse_mass.is_finite() || effective_inverse_mass <= 0.0 {
        return Default::default();
    }
    // A vessel can consume the remaining slack within this tick. Allow
    // precisely that much separation before constraining outward speed.
    let requested = if distance < length {
        speed - (length - distance) / dt
    } else {
        let taken_up = winding.min(distance - length);
        speed + (taken_up / dt + 0.2 * (distance - length - taken_up) / step.tick_dt).min(10.)
    };
    if !requested.is_finite() {
        return Default::default();
    }
    let change = requested.min(step.remaining);
    let impulse = change / effective_inverse_mass;
    if !impulse.is_finite() || impulse <= 0. {
        return Default::default();
    }
    let pulls = [(a, torque_a, axis_a), (b, torque_b, axis_b)].map(|(p, torque, axis)| {
        if p.body.is_none() {
            Pull::default()
        } else {
            Pull {
                linear: v_scale(axis, impulse),
                angular: v_scale(torque, impulse),
            }
        }
    });
    if pulls
        .iter()
        .any(|p| !p.linear.into_iter().chain(p.angular).all(f64::is_finite))
    {
        return Default::default();
    }
    step.remaining -= change;
    pulls
}

/// Damps relative endpoint translation and rotation like Aeronautics' free-rope motors.
///
/// This is independent of cable tension. Slack rope can still damp relative socket
/// motion, while fixed world endpoints never receive an impulse. Linear impulses
/// act at each socket, so an offset socket also receives its corresponding torque.
pub fn motor_damping([a, b]: [Point<'_>; 2], dt: f64) -> [Pull; 2] {
    if a.body.map(|body| body.id) == b.body.map(|body| body.id)
        || !valid_point(a)
        || !valid_point(b)
        || !dt.is_finite()
        || dt <= 0.0
    {
        return Default::default();
    }

    let linear = v_scale(v_sub(b.velocity, a.velocity), LINEAR_MOTOR_DAMPING * dt);
    let spin = |point: Point<'_>| {
        point.body.map_or([0.0; 3], |body| {
            quat_rotate(body.orientation, body.angular_velocity)
        })
    };
    let angular = v_scale(v_sub(spin(b), spin(a)), ANGULAR_MOTOR_DAMPING * dt);
    if !finite_vector(linear) || !finite_vector(angular) {
        return Default::default();
    }

    let impulse = |point: Point<'_>, sign: f64| {
        let Some(body) = point.body else {
            return Pull::default();
        };
        let linear = v_scale(linear, sign);
        let local_linear = quat_rotate_inv(body.orientation, linear);
        let local_angular = v_add(
            v_cross(point.arm, local_linear),
            quat_rotate_inv(body.orientation, v_scale(angular, sign)),
        );
        Pull {
            linear,
            angular: local_angular,
        }
    };
    let pulls = [impulse(a, 1.0), impulse(b, -1.0)];
    if pulls
        .iter()
        .any(|pull| !finite_vector(pull.linear) || !finite_vector(pull.angular))
    {
        return Default::default();
    }
    pulls
}

/// A plunger pulls even when the tether is short. The lighter point limits the
/// impulse. Approximate the free joint's velocity motors at the two sockets.
pub fn plunger_pull([a, b]: [Point<'_>; 2], dt: f64) -> [Pull; 2] {
    if a.body.map(|v| v.id) == b.body.map(|v| v.id)
        || !valid_point(a)
        || !valid_point(b)
        || !dt.is_finite()
        || dt <= 0.
    {
        return Default::default();
    }
    let delta = v_sub(b.position, a.position);
    let distance = v_len(delta);
    if !distance.is_finite() || distance > 64. {
        return Default::default();
    }
    let axis = crate::math::v_norm(delta);
    let inv = a.response(axis).0.max(b.response(axis).0);
    let pull = 40. * distance.min(12.) * 0.07 / inv;
    let damp = |v: Vec3| v.map(|c| c.clamp(-50., 50.));
    let linear = v_scale(
        v_add(v_scale(axis, pull), damp(v_sub(b.velocity, a.velocity))),
        dt,
    );
    let spin = |p: Point<'_>| {
        p.body
            .map_or([0.; 3], |v| quat_rotate(v.orientation, v.angular_velocity))
    };
    let angular = v_scale(damp(v_scale(v_sub(spin(b), spin(a)), 0.25)), dt);
    if !linear.into_iter().chain(angular).all(f64::is_finite) {
        return Default::default();
    }
    [(a, 1.), (b, -1.)].map(|(p, sign)| {
        let Some(body) = p.body else {
            return Pull::default();
        };
        let local = |v| quat_rotate_inv(body.orientation, v_scale(v, sign));
        Pull {
            linear: v_scale(linear, sign),
            angular: v_add(v_cross(p.arm, local(linear)), local(angular)),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BlockCell, Facing, evaluate_onboard};

    fn hull(id: u64, x: f64) -> RigidContraption {
        RigidContraption::from_blocks(
            id,
            [x, 0., 0.],
            vec![BlockCell::new(
                [0; 3],
                "simulated:rope_connector",
                Facing::Up,
            )],
        )
    }

    #[test]
    fn plungers_scale_by_mass_and_cap_the_pull_at_twelve_blocks() {
        let a = hull(1, 0.);
        let p = Point::new(Some(&a), [0.5; 3]);
        let pull = |d| plunger_pull([p, Point::new(None, v_add(p.position, [d, 0., 0.]))], 0.05);
        let mass = a.mass.total_mass.max(10.);
        assert!((pull(2.)[0].linear[0] / mass - 0.28).abs() < 1e-9);
        assert!((pull(40.)[0].linear[0] / mass - 1.68).abs() < 1e-9);
        assert_eq!(pull(40.)[1], Pull::default());
        assert_eq!(pull(65.), [Pull::default(); 2]);
    }

    #[test]
    fn plungers_twist_offset_bodies_and_damp_transverse_slip() {
        let a = hull(1, 0.);
        let mut b = hull(2, 3.);
        b.velocity = [0., 0., 10.];
        let p = Point::new(Some(&a), [0.5, 1.5, 0.5]);
        let q = Point::new(Some(&b), [0.5, 1.5, 0.5]);
        let [l, r] = plunger_pull([p, q], 0.05);
        assert!(l.linear[0] > 0. && l.angular[2] < 0. && r.angular[2] > 0.);
        assert_eq!(l.linear[2], 0.5);
        assert_eq!(v_add(l.linear, r.linear), [0.; 3]);
        assert_eq!(
            plunger_pull([p, Point::new(Some(&a), [0.; 3])], 0.05),
            [Pull::default(); 2]
        );
    }

    #[test]
    fn shaft_sign_clamp_and_limits_allow_recovery() {
        assert_eq!(wind(8., 10., -64.), 7.875);
        assert_eq!(wind(8., 10.01, -64.), 8.);
        assert_eq!(wind(8., 10.01, 64.), 8.125);
        assert_eq!(wind(8., 8., 256.), 8.49);
        assert_eq!(wind(8., 8., -256.), 7.51);
        assert_eq!(wind(1.1, 1., -128.), 1.);
        assert_eq!(wind(39.9, 38., 128.), 40.);
        assert_eq!(wind(39., 41., 128.), 39.);
        assert_eq!(wind(39., 41., -128.), 38.75);
        assert_eq!(wind(4., 4., f32::NAN), 4.);
    }

    #[test]
    fn catenary_points_sample_the_arc_evenly_when_capacity_allows() {
        let points = rope_points([0., 10., 0.], [0.5, 10., 0.], 1., 64);
        assert_eq!(points.len(), 9);
        assert_eq!(points.first().copied(), Some([0., 10., 0.]));
        assert_eq!(points.last().copied(), Some([0.5, 10., 0.]));
        let spans: Vec<_> = points
            .windows(2)
            .map(|pair| v_len(v_sub(pair[1], pair[0])))
            .collect();
        let shortest = spans.iter().copied().fold(f64::INFINITY, f64::min);
        let longest = spans.iter().copied().fold(0.0, f64::max);
        assert!(shortest > 0.125 * 0.95);
        assert!(longest - shortest < 0.125 * 0.05);
    }

    #[test]
    fn catenary_points_keep_endpoints_and_do_not_sag_a_vertical_span() {
        let points = rope_points([0.0, 10.0, 0.0], [6.0, 10.0, 0.0], 10.0, 64);
        assert_eq!(points.first().copied(), Some([0.0, 10.0, 0.0]));
        assert_eq!(points.last().copied(), Some([6.0, 10.0, 0.0]));
        assert!(points.iter().any(|point| point[1] < 9.0));
        assert!(
            points
                .windows(2)
                .all(|pair| v_len(v_sub(pair[1], pair[0])).is_finite())
        );

        let vertical = rope_points([2.0, 0.0, 3.0], [2.0, 10.0, 3.0], 12.0, 32);
        assert_eq!(vertical, vec![[2.0, 0.0, 3.0], [2.0, 10.0, 3.0]]);
    }

    #[test]
    fn sloped_rope_stays_between_eyes_and_hangs_under_world_gravity() {
        let a = [0., 0., 1.];
        let b = [2., 6., 1.];
        let points = rope_points(a, b, 9., 96);
        let reversed = rope_points(b, a, 9., 96);
        assert_eq!(points.len(), 73);
        assert!(points.iter().any(|p| p[1] < -1.));
        let mut length = 0.;
        for span in points.windows(2) {
            assert!(span[1][0] > span[0][0]);
            length += v_len(v_sub(span[1], span[0]));
        }
        assert!((length - 9.).abs() < 0.01);
        for (p, q) in points.iter().zip(reversed.iter().rev()) {
            assert!(v_len(v_sub(*p, *q)) < 1e-9);
        }
    }

    #[test]
    fn fast_vessel_uses_only_the_remaining_slack_before_tension_engages() {
        let mut body = hull(2, 3.75);
        let fixed = Point::new(None, [0.5; 3]);
        for (speed, expected) in [(-12., -12.), (4., 4.), (5., 5.), (12., 5.)] {
            body.velocity[0] = speed;
            let [world, pull] = tension([fixed, Point::new(Some(&body), [0.5; 3])], 4., 0.05);
            assert_eq!(world, Pull::default());
            let next = speed + pull.linear[0] / body.mass.total_mass.max(10.);
            assert!((next - expected).abs() < 1e-10);
        }
    }

    #[test]
    fn diagonal_strut_limits_spin_and_stops_socket_slip_at_the_correct_tension() {
        // The thin axis is (1,1,1). Along that axis the stabilised inertia
        // is M/2. Perpendicular to it, two unit cubes at +/- (1,1,1) give
        // I = M * (3 + 1/6). Pulling along Z at (1,-1,0) gives torque
        // (-1,-1,0), with squared projections 4/3 and 2/3 respectively.
        let mut body = RigidContraption::from_blocks(
            9,
            [0.; 3],
            [[-1; 3], [1; 3]]
                .map(|p| BlockCell::new(p, "minecraft:stone", Facing::Up))
                .into(),
        );
        body.velocity[2] = -3.;
        let eye = Point::new(Some(&body), [1.5, -0.5, 0.5]);
        let fixed = Point::new(None, [1.5, -0.5, 4.5]);
        let [pull, _] = tension([eye, fixed], 4., 0.05);
        let expected = 3. * body.mass.total_mass / (1. + 8. / 3. + 4. / 19.);
        assert!(
            (pull.linear[2] - expected).abs() < 1e-6,
            "{pull:?} vs {expected}"
        );
        body.velocity[2] += pull.linear[2] / body.mass.total_mass;
        body.angular_velocity = body.mass.angular_response(pull.angular);
        let stopped = Point::new(Some(&body), [1.5, -0.5, 0.5]);
        assert!(stopped.velocity[2].abs() < 1e-9);
    }

    #[test]
    fn offset_tension_exchanges_momentum_and_twists_only_the_offset_body() {
        let a = hull(1, 0.);
        let b = hull(2, 4.);
        let near = Point::new(Some(&a), [0.5, 1.5, 0.5]);
        let far = Point::new(Some(&b), [0.5; 3]);
        let [left, right] = tension([near, far], 3., 0.05);
        assert!(left.linear[0] > 0. && left.angular[2] < 0.);
        assert_eq!(v_add(left.linear, right.linear), [0.; 3]);
        assert_eq!(right.angular, [0.; 3]);
        assert_eq!(tension([near, far], 5., 0.05), [Pull::default(); 2]);
        assert_eq!(
            tension([near, Point::new(Some(&a), [5.; 3])], 1., 0.05),
            [Pull::default(); 2]
        );
    }

    #[test]
    fn rope_motor_damping_opposes_socket_slip_and_spin_with_offset_torque() {
        let a = hull(1, 0.0);
        let mut b = hull(2, 4.0);
        b.velocity = [0.0, 0.0, 2.0];
        b.angular_velocity = [0.0, 1.0, 0.0];
        let left = Point::new(Some(&a), [0.5, 1.5, 0.5]);
        let right = Point::new(Some(&b), [0.5, 1.5, 0.5]);

        let [pull_left, pull_right] = motor_damping([left, right], 0.05);
        assert_eq!(pull_left.linear, [0.0, 0.0, 0.025]);
        assert_eq!(pull_right.linear, [0.0, 0.0, -0.025]);
        assert_eq!(v_add(pull_left.linear, pull_right.linear), [0.0; 3]);
        assert_eq!(pull_left.angular, [0.025, 0.065, 0.0]);
        assert_eq!(pull_right.angular, [-0.025, -0.065, 0.0]);
    }

    #[test]
    fn fixed_rope_endpoint_stays_still_while_the_vessel_is_damped() {
        let mut body = hull(2, 4.0);
        body.velocity = [3.0, 0.0, 0.0];
        let fixed = Point::new(None, [0.5; 3]);
        let moving = Point::new(Some(&body), [0.5; 3]);
        let [world, vessel] = motor_damping([fixed, moving], 0.05);
        assert_eq!(world, Pull::default());
        assert!((vessel.linear[0] + 0.0375).abs() < 1e-12);
        assert_eq!(vessel.linear[1..], [0.0, 0.0]);
        assert_eq!(
            motor_damping([fixed, moving], f64::NAN),
            [Pull::default(); 2]
        );
        body.velocity[0] = f64::INFINITY;
        assert_eq!(
            motor_damping([fixed, Point::new(Some(&body), [0.5; 3])], 0.05),
            [Pull::default(); 2]
        );
    }

    #[test]
    fn slack_rope_has_no_tension_but_keeps_its_joint_damping() {
        let a = hull(1, 0.0);
        let mut b = hull(2, 4.0);
        b.velocity = [0.0, 0.0, 1.0];
        let left = Point::new(Some(&a), [0.5; 3]);
        let right = Point::new(Some(&b), [0.5; 3]);
        assert_eq!(tension([left, right], 8.0, 0.05), [Pull::default(); 2]);
        let [pull_left, pull_right] = motor_damping([left, right], 0.05);
        assert_eq!(pull_left.linear, [0.0, 0.0, 0.0125]);
        assert_eq!(pull_right.linear, [0.0, 0.0, -0.0125]);
    }

    #[test]
    fn fixed_holder_resists_separation_without_pushing_an_approaching_vessel() {
        let mut b = hull(2, 4.);
        let fixed = Point::new(None, [0.5; 3]);
        let solve =
            |b: &RigidContraption, len| tension([fixed, Point::new(Some(b), [0.5; 3])], len, 0.05);
        b.velocity[0] = 2.;
        let [world, boat] = solve(&b, 4.);
        assert_eq!(world, Pull::default());
        assert!(boat.linear[0] < 0.);
        b.velocity[0] = -6.;
        assert_eq!(solve(&b, 3.), [Pull::default(); 2]);
        b.velocity[0] = f64::INFINITY;
        assert_eq!(solve(&b, 3.), [Pull::default(); 2]);
    }

    #[test]
    fn taut_rope_caps_the_velocity_change_of_a_fast_vessel() {
        let mut b = hull(2, 4.);
        b.velocity[0] = 45.;
        let fixed = Point::new(None, [0.5; 3]);
        let [world, boat] = tension([fixed, Point::new(Some(&b), [0.5; 3])], 1., 0.05);
        assert_eq!(world, Pull::default());
        let inverse_mass = 1. / b.mass.total_mass.max(10.);
        assert!(boat.linear[0] < 0.);
        assert!(boat.linear[0].abs() * inverse_mass <= MAX_ENDPOINT_VELOCITY_CHANGE + 1e-9);
    }

    #[test]
    fn onboard_winch_transmits_only_through_its_axle() {
        let motor = BlockCell::new([0; 3], "create:creative_motor", Facing::East);
        let mut winch = BlockCell::new([1, 0, 0], "simulated:rope_winch", Facing::Up);
        let shaft = BlockCell::new([2, 0, 0], "create:shaft", Facing::East);
        let solve = |w: BlockCell| {
            evaluate_onboard(&[motor.clone(), w, shaft.clone()], 64., 0.)
                .solution
                .speeds
        };
        assert_eq!(solve(winch.clone())[&[1, 0, 0]], 0.);
        let mut machine = crate::mass::Machine::default();
        machine
            .properties
            .push(("axis_along_first".into(), "true".into()));
        winch.machine = Some(Box::new(machine));
        let driven = solve(winch);
        assert_eq!(driven[&[1, 0, 0]], 16.);
        assert_eq!(driven[&[2, 0, 0]], 16.);
    }
}
