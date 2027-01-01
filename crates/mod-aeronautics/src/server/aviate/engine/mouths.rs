//! Where each engine layout lets its fire out. The values are rounded
//! positions observed on the beta's assembled engines, in block units from the
//! centre of the engine block: x right, y up, z aft. This is a layout rule per
//! family, not the mod's per-model table.
use super::*;
use std::f64::consts::TAU;

/// Inline and Boxer engines gather every cylinder into one outlet per side.
/// Banked engines and radials keep one mouth per cylinder.
pub(super) fn count(id: &str, cylinders: u8) -> u8 {
    match id.strip_prefix("create_aviate:") {
        Some("inline_engine" | "boxer_engine") => 2,
        _ => cylinders,
    }
}

/// Position and unit direction of mouth `index` in the engine's own frame.
fn local(id: &str, cylinders: u8, index: u8) -> (Vec3, Vec3) {
    let side = if index % 2 == 0 { -1. } else { 1. };
    let family = id.strip_prefix("create_aviate:").unwrap_or_default();
    let (at, toward) = match family {
        "inline_engine" => {
            let long = f64::from((cylinders / 2).saturating_sub(2));
            let y = if long == 0. { 0.2 } else { 0.64 };
            (
                [side * 0.34, y, 0.44 + 0.92 * long],
                [side * 0.67, -0.21, 0.71],
            )
        }
        "boxer_engine" => {
            let long = f64::from((cylinders / 2).saturating_sub(1));
            ([side * 0.56, -0.3, 0.39 + 0.9 * long], [0., 0., 1.])
        }
        "a_bank_engine" | "v_bank_engine" => {
            let z = -0.06 + 0.22 * f64::from(index / 2);
            if family == "a_bank_engine" {
                ([side * 0.88, -0.18, z], [side * 0.85, 0.37, 0.37])
            } else {
                ([side * 0.88, 0.2, z], [side * 0.9, -0.22, 0.37])
            }
        }
        _ => {
            let rows = match cylinders {
                10 | 14 | 18 => 2,
                15 | 21 | 27 => 3,
                20 | 28 | 36 => 4,
                _ => 1,
            };
            let per = (cylinders / rows).max(1);
            let row = f64::from(index / per);
            // Alternate rows are staggered so every cylinder gets air.
            let (x, y) = (TAU * (f64::from(index % per) + row * 0.5) / f64::from(per)).sin_cos();
            match family {
                "large_radial_engine" => (
                    [x * 1.06, y * 1.06, 0.14 + 0.44 * row],
                    [x * 0.6, y * 0.6, 0.8],
                ),
                "rotary_engine" => ([x * 0.72, y * 0.72, -0.11 + 0.48 * row], [0., 0., 1.]),
                _ => ([x * 0.75, y * 0.75, -0.2 + 0.37 * row], [0., 0., 1.]),
            }
        }
    };
    let length = v_len(toward);
    (at, v_scale(toward, 1. / length))
}

/// The same mouth in grid axes, for an engine whose propeller faces `facing`.
pub(super) fn in_grid(id: &str, cylinders: u8, index: u8, facing: Vec3) -> (Vec3, Vec3) {
    // A vertical engine keeps the model's own roof to the south or north.
    let up = if facing[1] > 0.5 {
        [0., 0., 1.]
    } else if facing[1] < -0.5 {
        [0., 0., -1.]
    } else {
        [0., 1., 0.]
    };
    let [fx, fy, fz] = facing;
    let right = [
        fy * up[2] - fz * up[1],
        fz * up[0] - fx * up[2],
        fx * up[1] - fy * up[0],
    ];
    let turn = |v: Vec3| [0, 1, 2].map(|i| right[i] * v[0] + up[i] * v[1] - facing[i] * v[2]);
    let (at, toward) = local(id, cylinders, index);
    (turn(at), turn(toward))
}
