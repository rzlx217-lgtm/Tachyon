//! Endpoint rope physics and segmented cable geometry. No force while slack.
use crate::RigidContraption;
use crate::math::{
    Vec3, quat_rotate, quat_rotate_inv, v_add, v_cross, v_dot, v_len, v_scale, v_sub,
};

pub const RANGE: f64 = 40.0;
/// Aeronautics stores rope points at one eighth of a block.
pub const SEGMENT_LENGTH: f64 = 0.125;

// Tension is applied as a pending impulse before Rapier steps the hull. This
// keeps a restored or very fast vessel from receiving an unbounded velocity
// jump while still allowing a taut cable to pull hard on ordinary ticks.
const MAX_ENDPOINT_VELOCITY_CHANGE: f64 = 18.0;

/// Create converts RPM to blocks per server tick. A stretched cable can still pay out.
pub fn wind(length: f64, distance: f64, rpm: f32) -> f64 {
    if !rpm.is_finite() || !distance.is_finite() || !length.is_finite() {
        return length;
    }
    let delta = (f64::from(rpm) / 512.).clamp(-0.49, 0.49);
    if (delta < 0. && distance > length * 1.25) || (delta > 0. && distance > RANGE) {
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

    // Rapier receives world linear impulses and body-local angular impulses.
    // Use the same mass and inertia floors as step_vessels_with_drives.
    fn response(self, axis: Vec3) -> (f64, Vec3) {
        let Some(b) = self.body else {
            return (0., [0.; 3]);
        };
        let torque = v_cross(self.arm, quat_rotate_inv(b.orientation, axis));
        let mut inv = 1. / b.mass.total_mass.max(10.);
        for (component, inertia) in torque.into_iter().zip(b.mass.inertia_diag) {
            inv += component * component / inertia.max(1.);
        }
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

    // Project gravity onto the plane perpendicular to the span. This is the
    // direction in which a hanging cable sags. When the span is vertical,
    // gravity has no such component and the cable remains straight.
    let chord = v_scale(delta, 1.0 / distance);
    let gravity = [0.0, -1.0, 0.0];
    let sag = v_sub(gravity, v_scale(chord, v_dot(gravity, chord)));
    let sag_length = v_len(sag);
    if !sag_length.is_finite() || sag_length <= 1e-9 {
        return vec![a, b];
    }
    let sag_direction = v_scale(sag, 1.0 / sag_length);

    // For a catenary y = a*cosh(x/a), L/d = sinh(u)/u where u is the
    // half-span measured in units of the catenary scale. Bisection is slower
    // than Newton here but remains stable for almost taut and very slack ropes.
    let ratio = length / distance;
    let ratio_at = |u: f64| if u <= 1e-8 { 1.0 } else { u.sinh() / u };
    let mut high = 1.0;
    while ratio_at(high) < ratio && high < 32.0 {
        high *= 2.0;
    }
    let mut low = 0.0;
    for _ in 0..64 {
        let mid = (low + high) * 0.5;
        if ratio_at(mid) < ratio {
            low = mid;
        } else {
            high = mid;
        }
    }
    let u = ((low + high) * 0.5).max(1e-8);
    let scale = distance / (2.0 * u);
    let endpoint_cosh = u.cosh();
    let endpoint_sinh = u.sinh();
    // ServerRopeStrand uses a point every eighth of a block.
    // spacing for the client curve, then respect the shared line budget.
    let required = (length / SEGMENT_LENGTH).ceil();
    let segments = required.clamp(1.0, max_segments as f64) as usize;

    (0..=segments)
        .map(|index| {
            // Sample equal arc lengths along the catenary. Uniformly sampling
            // its horizontal parameter bunches points near the low point and
            // leaves the end spans too long, which is visible at the rope's
            // one-eighth-block segment resolution.
            let fraction = index as f64 / segments as f64;
            let t = if u <= 1e-7 {
                fraction
            } else {
                let x = ((2.0 * fraction - 1.0) * endpoint_sinh).asinh();
                ((x / u) + 1.0) * 0.5
            };
            let along = v_scale(delta, t);
            let x = (2.0 * t - 1.0) * u;
            let profile = scale * (endpoint_cosh - x.cosh());
            v_add(v_add(a, along), v_scale(sag_direction, profile))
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
pub fn tension([a, b]: [Point<'_>; 2], length: f64, dt: f64) -> [Pull; 2] {
    let offset = v_sub(b.position, a.position);
    let distance = v_len(offset);
    if a.body.map(|b| b.id) == b.body.map(|b| b.id)
        || !valid_point(a)
        || !valid_point(b)
        || !(1.0..=RANGE).contains(&length)
        || !distance.is_finite()
        || distance < length
        || !dt.is_finite()
        || dt <= 0.
    {
        return Default::default();
    }
    let axis = v_scale(offset, 1. / distance);
    let (inv_a, torque_a) = a.response(axis);
    let (inv_b, torque_b) = b.response(axis);
    let speed = v_dot(v_sub(b.velocity, a.velocity), axis);
    // Recover a fifth of the error per step, capped at ten blocks per second.
    let effective_inverse_mass = inv_a + inv_b;
    if !effective_inverse_mass.is_finite() || effective_inverse_mass <= 0.0 {
        return Default::default();
    }
    let requested = speed + (0.2 * (distance - length) / dt).min(10.);
    if !requested.is_finite() {
        return Default::default();
    }
    let impulse = (requested / effective_inverse_mass)
        .min(MAX_ENDPOINT_VELOCITY_CHANGE / effective_inverse_mass);
    if !impulse.is_finite() || impulse <= 0. {
        return Default::default();
    }
    let pulls = [(a, torque_a, impulse), (b, torque_b, -impulse)].map(|(p, torque, amount)| {
        if p.body.is_none() {
            Pull::default()
        } else {
            Pull {
                linear: v_scale(axis, amount),
                angular: v_scale(torque, amount),
            }
        }
    });
    if pulls
        .iter()
        .any(|p| !p.linear.into_iter().chain(p.angular).all(f64::is_finite))
    {
        return Default::default();
    }
    pulls
}

/// A plunger pulls even when the tether is short. The lighter point limits the
/// impulse. Approximate the free joint's velocity motors at the two sockets.
pub fn plunger_pull([a, b]: [Point<'_>; 2], dt: f64) -> [Pull; 2] {
    if a.body.map(|v| v.id) == b.body.map(|v| v.id) || !dt.is_finite() || dt <= 0. {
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
    fn catenary_points_keep_reference_segment_spacing_when_capacity_allows() {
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
        assert!(shortest > SEGMENT_LENGTH * 0.95);
        assert!(longest - shortest < SEGMENT_LENGTH * 0.05);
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
