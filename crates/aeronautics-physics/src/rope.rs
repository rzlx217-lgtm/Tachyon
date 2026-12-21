//! One tension constraint between two rope holders. No force while slack.
use crate::RigidContraption;
use crate::math::{
    Vec3, quat_rotate, quat_rotate_inv, v_add, v_cross, v_dot, v_len, v_scale, v_sub,
};

pub const RANGE: f64 = 40.0;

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
    let impulse = (speed + (0.2 * (distance - length) / dt).min(10.)) / (inv_a + inv_b);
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
