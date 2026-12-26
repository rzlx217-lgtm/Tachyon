//! Gyroscopic bearing in hull space. The bearing's shaft defines the rest
//! direction, while the rotor follows local anti-gravity within a 12° cone.
use crate::math::{
    Pos, Quat, Vec3, quat_mul, quat_normalize, v_add, v_cross, v_dot, v_len, v_norm, v_scale, v_sub,
};

pub const BEARING: &str = "aeronautics:gyroscopic_propeller_bearing";
const LIMIT: f64 = 12.0_f64.to_radians();

pub fn lookup(axes: &[(Pos, Vec3)], pos: Pos) -> Option<Vec3> {
    axes.binary_search_by_key(&pos, |(p, _)| *p)
        .ok()
        .map(|i| axes[i].1)
}

pub fn valid(normal: Vec3, axis: Vec3) -> bool {
    (v_dot(axis, axis) - 1.).abs() < 1e-5 && v_dot(normal, axis) >= LIMIT.cos() - 1e-5
}

/// A neighbour signal locks the plate to the shaft. At less than one RPM,
/// the moved rotor only travels a fraction of the distance to the target.
pub(crate) fn advance(
    normal: Vec3,
    up: Vec3,
    rpm: f64,
    powered: bool,
    prior: Option<(Vec3, f64)>,
) -> Vec3 {
    let target = if powered || rpm == 0. {
        normal
    } else {
        // The reference cone includes 1% slack in the squared length. Its
        // radial component stays finite for both parallel and antipodal axes.
        let dot = v_dot(up, normal);
        let axial = (1.01 - dot * dot).max(0.).sqrt() / LIMIT.tan();
        let clamped = v_norm(v_add(up, v_scale(normal, (axial - dot).max(0.))));
        v_add(normal, v_scale(v_sub(clamped, normal), rpm.abs().min(1.)))
    };
    let Some((prev, dt)) = prior else {
        return v_norm(target);
    };
    let start = if valid(normal, prev) { prev } else { normal };
    let delta = v_sub(target, start);
    let length = v_len(delta);
    // The reference moves by up to 0.05 unit-vector lengths per 20 Hz tick.
    if length > dt.max(0.) && length > 0. {
        v_norm(v_add(start, v_scale(delta, dt.max(0.) / length)))
    } else {
        v_norm(target)
    }
}

/// Tilt first in the hull frame, with spin about the bearing's rest normal
/// in the local frame. Used by collider boxes, blades and ray selection.
pub fn rotation(normal: Vec3, angle: f32, axis: Option<Vec3>) -> Quat {
    let spin = crate::aero::rotor_rotation(normal, angle);
    let Some(axis) = axis.filter(|&v| valid(normal, v)) else {
        return spin;
    };
    let [x, y, z] = v_cross(normal, axis);
    let tilt = quat_normalize([1. + v_dot(normal, axis), x, y, z]);
    quat_mul(tilt, spin)
}

/// A rotor tip can move out of the usual swept disc when the bearing tilts.
pub fn bounds(pivot: Vec3, normal: Vec3, lo: Vec3, hi: Vec3, gyroscopic: bool) -> (Vec3, Vec3) {
    let (min, max) = crate::aero::swept_rotor_bounds(pivot, normal, lo, hi);
    if !gyroscopic {
        return (min, max);
    }
    let radius = v_len([0, 1, 2].map(|k| (lo[k] - pivot[k]).abs().max((hi[k] - pivot[k]).abs())));
    let margin = 2. * (LIMIT * 0.5).sin() * radius;
    (min.map(|n| n - margin), max.map(|n| n + margin))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::quat_rotate;

    #[test]
    fn cone_rate_speed_and_redstone_limit_the_plate_even_on_inverted_mounts() {
        let up = [0., 1., 0.];
        let east = [1., 0., 0.];
        let target = advance(east, up, -32., false, None);
        let angle = target[1].atan2(target[0]).to_degrees();
        assert!((angle - 11.94216).abs() < 0.001, "{angle}");
        let fractional = advance(east, up, 0.5, false, None);
        assert!((fractional[1].atan2(fractional[0]).to_degrees() - angle / 2.).abs() < 1e-7);
        let mut current = east;
        for _ in 0..5 {
            let next = advance(east, up, 32., false, Some((current, 0.05)));
            assert!(v_len(v_sub(current, next)) <= 0.0501);
            current = next;
        }
        assert!(v_len(v_sub(current, target)) < 1e-9);
        for _ in 0..5 {
            current = advance(east, up, 32., true, Some((current, 0.05)));
        }
        assert_eq!(current, east);
        assert_eq!(advance(east, up, 0., false, None), east);
        assert_eq!(advance([0., -1., 0.], up, 32., false, None), [0., -1., 0.]);
        let q = rotation(east, std::f32::consts::FRAC_PI_2, Some(target));
        assert!(v_len(v_sub(quat_rotate(q, east), target)) < 1e-6);
        assert!(v_len(v_sub(quat_rotate(q, up), [0., 0., 1.])) < 1e-6);
    }
}
