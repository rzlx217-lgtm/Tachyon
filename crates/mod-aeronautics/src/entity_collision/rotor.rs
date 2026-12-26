//! Blade contacts in the moving bearing's frame. Only the extra poses between
//! ticks share a budget. The current pose of every rotor is always checked.
use super::*;

const MAX_EXTRA_BOXES: usize = 8192;
const MAX_SUBSTEPS: usize = 16;

fn samples(rotor: &BladeHull, pivot: Vec3, turn: f32, budget: &mut usize) -> usize {
    if turn == 0. {
        return 1;
    }
    let bounds = rotor.hull.bounds;
    let radial = [0, 1, 2].map(|i| {
        (1. - rotor.axis[i].abs())
            * (bounds.min[i] - pivot[i])
                .abs()
                .max((bounds.max[i] - pivot[i]).abs())
    });
    // Aim for at most a quarter block at the tip between tests. A giant
    // contraption may exhaust this allowance but still gets its final pose.
    let desired = (4. * v_len(radial) * f64::from(turn.abs())).ceil() as usize;
    let boxes = rotor.hull.list.len().max(1);
    let extra = desired
        .clamp(1, MAX_SUBSTEPS)
        .saturating_sub(1)
        .min(*budget / boxes);
    *budget -= extra * boxes;
    1 + extra
}

pub(crate) fn collide_rotors(
    hull: &Hull,
    snap: &VesselSnapshot,
    rotation: impl Fn(usize, Pos) -> (f32, f32, Option<Vec3>),
    actor: &mut EntityBody,
    allowed: &mut dyn FnMut(Vec3, &Aabb) -> Vec3,
) -> bool {
    let mut contacted = false;
    let mut budget = MAX_EXTRA_BOXES;
    for rotor in &hull.rotors {
        let pivot = rotor.socket.map(|n| f64::from(n) + 0.5);
        let center = to_world(snap.position, snap.orientation, snap.center_of_mass, pivot);
        let (angle, rpm, axis) = rotation(rotor.index, rotor.socket);
        // Subtract the signed angular travel directly, including a 2π wrap.
        let turn = rpm * std::f32::consts::TAU / 1200.;
        let count = samples(rotor, pivot, turn, &mut budget);
        let fast = rpm.abs() > 32.;
        let initial = actor.motion;
        for i in 0..count {
            let angle = angle - turn * i as f32 / count as f32;
            let q = gyro::rotation(rotor.axis, angle, axis);
            let pose = (v_sub(center, pivot), quat_mul(snap.orientation, q));
            // The upstream collider scales the *terrain-clipped* correction,
            // retaining three quarters of the incoming velocity at high RPM.
            // Unlike a deck, a spinning sail must never transport the rider.
            let mut clip = |delta, bb: &Aabb| {
                let clipped = allowed(delta, bb);
                if fast { v_scale(clipped, 0.2) } else { clipped }
            };
            if collide_at(&rotor.hull, pose, pivot, pose, actor, &mut clip).is_some() {
                if fast {
                    actor.motion = v_add(initial, v_scale(v_sub(actor.motion, initial), 0.25));
                }
                contacted = true;
                // Apply at most one contact per shaft, independent of samples.
                break;
            }
        }
    }
    contacted
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::snapshot_from;
    use aeronautics_physics::{BlockCell, Facing, RigidContraption, StepTelemetry};

    fn vessel(n: i32) -> (VesselSnapshot, Hull) {
        let mut cells = vec![BlockCell::new(
            [0; 3],
            "aeronautics:gyroscopic_propeller_bearing",
            Facing::Up,
        )];
        for x in 0..=n {
            let mut cell = BlockCell::new([x, 1, 0], "simulated:white_symmetric_sail", Facing::Up);
            cell.shape = Some(vec![[0., 0.375, 0., 1., 0.625, 1.]]);
            cells.push(cell);
        }
        let body = RigidContraption::from_blocks(1, [0., 40., 0.], cells);
        let snap = snapshot_from(&body, "minecraft:overworld", None, StepTelemetry::default());
        let hull = Hull::new(&snap);
        (snap, hull)
    }

    #[test]
    fn fast_canvas_softens_clipped_push_and_velocity_strictly_above_32_rpm() {
        let (snap, hull) = vessel(2);
        let test = |rpm| {
            let point = [2.5, 41.58, 0.5];
            let mut actor = EntityBody::new(point, 0.25, 0.25);
            actor.motion = [0., -0.2, 0.];
            let mut contacts = 0;
            assert!(collide_rotors(
                &hull,
                &snap,
                |_, _| (0., rpm, None),
                &mut actor,
                &mut |m, _| {
                    contacts += 1;
                    [m[0], m[1].min(0.01), m[2]]
                }
            ));
            assert_eq!(contacts, 1);
            (actor.position[1] - point[1], actor.motion[1])
        };
        for sign in [-1., 1.] {
            let (push, vy) = test(sign * 32.);
            assert!((push - 0.01).abs() < 1e-6 && vy.abs() < 1e-6);
            let (push, vy) = test(sign * 32.01);
            assert!((push - 0.002).abs() < 1e-6 && (vy + 0.15).abs() < 1e-6);
        }
    }

    #[test]
    fn tip_crossing_between_ticks_uses_signed_rpm_and_gyro_tilt() {
        let (snap, hull) = vessel(8);
        let angle = 0.6_f32;
        let axis = [0.15, (1.0_f64 - 0.15 * 0.15).sqrt(), 0.];
        let pivot = [0.5, 40.5, 0.5];
        let point = v_add(
            pivot,
            quat_rotate(gyro::rotation([0., 1., 0.], 0., Some(axis)), [8., 1., 0.]),
        );
        let test = |angle, rpm, axis| {
            let mut actor = EntityBody::new(point, 0.25, 0.25);
            actor.motion = [0., -0.2, 0.];
            collide_rotors(
                &hull,
                &snap,
                |_, _| (angle, rpm, axis),
                &mut actor,
                &mut |m, _| m,
            )
        };
        for sign in [-1., 1.] {
            let end = (sign * angle).rem_euclid(std::f32::consts::TAU);
            assert!(!test(end, 0., Some(axis)));
            assert!(!test(end, -sign * 230., Some(axis)));
            assert!(!test(end, sign * 230., None));
            assert!(test(end, sign * 230., Some(axis)));
        }
        let mut budget = 17;
        let count = samples(&hull.rotors[0], [0.5; 3], 1.2, &mut budget);
        assert_eq!((count, budget), (2, 8));
        assert_eq!(samples(&hull.rotors[0], [0.5; 3], 1.2, &mut budget), 1);
    }
}
