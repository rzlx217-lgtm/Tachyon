//! Aviate's local coordinates use pixels, Horizon's tables use blocks.
use serde_json::{Value, json};
type Bounds = [f64; 6];
const HORIZONTAL: [&str; 4] = ["north", "east", "south", "west"];
const DIRECTIONS: [&str; 6] = ["north", "east", "south", "west", "up", "down"];
fn rotate([x, y, z, u, v, w]: Bounds, side: &str) -> Bounds {
    match side {
        "east" => [16. - w, y, x, 16. - z, v, u],
        "south" => [16. - u, y, 16. - w, 16. - x, v, 16. - z],
        "west" => [z, y, 16. - u, w, v, 16. - x],
        "up" => [x, 16. - w, y, u, 16. - z, v],
        "down" => [x, z, 16. - v, u, w, 16. - y],
        _ => [x, y, z, u, v, w],
    }
}
fn boxes(parts: &[Bounds], side: &str) -> Vec<Bounds> {
    parts
        .iter()
        .map(|b| rotate(*b, side).map(|n| n / 16.))
        .collect()
}
fn fixed(b: Bounds) -> Value {
    json!({"default":boxes(&[b],"north")})
}
fn facing(sides: &[&str], parts: &[Bounds]) -> Value {
    let mut table = json!({"properties":["facing"]});
    for side in sides {
        table["values"][*side] = json!(boxes(parts, side));
    }
    table
}
fn seat() -> Value {
    let mut table = json!({"properties":["facing","lift"]});
    for lift in 0..=6 {
        let y = 2. * f64::from(lift - 2);
        let parts = [
            [2., y, 2., 14., 3. + y, 13.],
            [2., 3. + y, 9.75, 14., 16. + y, 12.75],
        ];
        for side in HORIZONTAL {
            table["values"][format!("{side},{lift}")] = json!(boxes(&parts, side));
        }
    }
    table
}
fn wing() -> Value {
    let mut table = json!({"properties":["axis","thickness"]});
    for (i, axis) in ["x", "y", "z"].into_iter().enumerate() {
        for thickness in 1..=7 {
            let mut b = [0., 0., 0., 16., 16., 16.];
            b[i] = 8. - f64::from(thickness);
            b[i + 3] = 8. + f64::from(thickness);
            table["values"][format!("{axis},{thickness}")] = json!(boxes(&[b], "north"));
        }
    }
    table
}
fn radiator() -> Value {
    let mut table = json!({"properties":["facing","stack"]});
    for (stack, height) in [("single", 13.5), ("bottom", 16.), ("top", 7.5)] {
        for side in HORIZONTAL {
            table["values"][format!("{side},{stack}")] =
                json!(boxes(&[[1., 0., 6.5, 15., height, 9.6]], side));
        }
    }
    table
}
pub(super) fn apply(id: &str, block: &mut Value) {
    let shapes = match id {
        "pilot_seat" => seat(),
        "reinforced_wing"
        | "symmetric_wing"
        | "copycat_reinforced_wing"
        | "copycat_symmetric_wing" => wing(),
        "radiator" => radiator(),
        "cargo_parachute" => fixed([2., 0., 2., 14., 8., 14.]),
        "castor_plant" => {
            block["collision_shapes"] = json!({"default":[]});
            let mut table = json!({"properties":["age"]});
            for age in 0..4 {
                let inset = if age < 2 { 2. } else { 1. };
                table["values"][age.to_string()] = json!(boxes(
                    &[[
                        inset,
                        0.,
                        inset,
                        16. - inset,
                        4. * f64::from(age + 1),
                        16. - inset
                    ]],
                    "north"
                ));
            }
            table
        }
        "fuel_drum" => fixed([1., 0., 1., 15., 21., 15.]),
        "fuel_can" => facing(&HORIZONTAL, &[[5., 0., 2., 12., 15., 13.]]),
        "oil_can" => fixed([4., 0., 4., 12., 9., 12.]),
        "landing_gear" => fixed([5., 4., 5., 11., 16., 11.]),
        "stiff_landing_gear" => fixed([4., 6., 4., 12., 12., 12.]),
        "landing_gear_wheel" => facing(&HORIZONTAL, &[[5., 0., 2., 11., 13., 14.]]),
        "flight_data_recorder" => facing(&HORIZONTAL, &[[5., 0., 0., 11., 8., 12.]]),
        "paper_plane" => facing(&HORIZONTAL, &[[4., 0., 0., 12., 2., 8.]]),
        "wing_radiator" => fixed([0., 5., 0., 16., 11., 16.]),
        "propeller_mount" => facing(&DIRECTIONS, &[[4.5, 4.5, 10.5, 11.5, 11.5, 16.]]),
        "large_propeller_hub" => facing(
            &DIRECTIONS,
            &[
                [1.5, 1.5, 9., 14.5, 14.5, 16.],
                [2.5, 2.5, 2.75, 13.5, 13.5, 9.],
            ],
        ),
        _ => return,
    };
    block["shapes"] = shapes;
}
