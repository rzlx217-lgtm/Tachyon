//! Local bounds in sixteenths of a block. The importer and the vessel grid use
//! the same transforms. Never clamp to the cell: the barrel and wheel overhang.
use create_kinetics::{Dir, rules::gauges::rotation_axis};

type Bounds = [f32; 6];
const CUBE: Bounds = [0., 0., 0., 16., 16., 16.];

// Each signed axis indicates the destination of a positive local axis. Rotate
// about the centre of the block, reflecting both endpoints on negative axes.
fn orient(b: Bounds, axes: [i8; 3]) -> Bounds {
    let mut out = [0.; 6];
    for (i, axis) in axes.into_iter().enumerate() {
        let j = usize::from(axis.unsigned_abs()) - 1;
        let (min, max) = if axis < 0 {
            (16. - b[i + 3], 16. - b[i])
        } else {
            (b[i], b[i + 3])
        };
        out[j] = min / 16.;
        out[j + 3] = max / 16.;
    }
    out
}

fn from_up(face: Dir) -> [i8; 3] {
    match face {
        Dir::Up => [1, 2, 3],
        Dir::Down => [1, -2, -3],
        Dir::North => [1, -3, 2],
        Dir::South => [-1, 3, 2],
        Dir::East => [3, 1, 2],
        Dir::West => [-3, -1, 2],
    }
}
fn from_north(face: Dir) -> [i8; 3] {
    match face {
        Dir::North => [1, 2, 3],
        Dir::South => [-1, 2, -3],
        Dir::East => [3, 2, -1],
        Dir::West => [-3, 2, 1],
        Dir::Up => [1, 3, -2],
        Dir::Down => [1, -3, 2],
    }
}

/// State fields which affect the static bounds. Ignore redstone, colour,
/// waterlogging, RPM, etc. when building the declaration's variant table.
pub fn shape_properties(name: &str) -> Option<&'static [&'static str]> {
    Some(match name {
        "smart_propeller" => &["ceiling"],
        "swivel_bearing" => &["facing", "assembled"],
        "steering_wheel" => &["facing", "on_floor"],
        "physics_assembler" | "altitude_sensor" | "throttle_lever" => &["facing", "face"],
        "optical_sensor" | "laser_sensor" => &["facing", "target"],
        "mounted_potato_cannon" => &["facing", "blocked"],
        "velocity_sensor" => &["facing", "axis_along_first"],
        "auger_shaft" | "auger_cog" => &["axis", "section", "encased"],
        "adjustable_burner" | "steam_vent" | "redstone_accumulator" | "gimbal_sensor" => &[],
        "propeller_bearing"
        | "gyroscopic_propeller_bearing"
        | "andesite_propeller"
        | "wooden_propeller"
        | "linked_typewriter"
        | "swivel_bearing_link_block"
        | "directional_linked_receiver"
        | "modulating_linked_receiver"
        | "paired_docking_connector"
        | "merging_glue"
        | "navigation_table"
        | "laser_pointer" => &["facing"],
        _ if name.ends_with("_handle") => &["facing", "axis_along_first"],
        _ if name.ends_with("_nameplate") || name.ends_with("_portable_engine") => &["facing"],
        _ => return None,
    })
}

/// `state` can be a registry string or the comma-separated properties alone.
/// Unknown blocks retain the shape supplied by the world, including custom packs.
pub fn block_boxes(id: &str, state: &str, collision: bool) -> Option<Vec<Bounds>> {
    oriented_boxes(id, state, collision, false)
}

/// Once assembled, the lever is latched at the far end of its arc.
pub fn vessel_outline(id: &str, state: &str) -> Option<Vec<Bounds>> {
    oriented_boxes(id, state, false, true)
}

fn oriented_boxes(id: &str, state: &str, collision: bool, aboard: bool) -> Option<Vec<Bounds>> {
    let (namespace, name) = id.split_once(':')?;
    if !matches!(namespace, "simulated" | "aeronautics" | "create") {
        return None;
    }
    let fields = state
        .split_once('[')
        .map_or(state, |(_, s)| s.trim_end_matches(']'));
    let get = |key: &str| {
        fields
            .split(',')
            .filter_map(|s| s.trim().split_once('='))
            .find_map(|(k, v)| (k == key).then_some(v))
    };
    let face = get("facing").and_then(Dir::from_name).unwrap_or(Dir::North);
    let along = get("axis_along_first") == Some("true");
    let axis = || match get("axis") {
        Some("x") => Dir::East,
        Some("z") => Dir::South,
        _ => Dir::Up,
    };
    let up = from_up(face);
    let flat = from_north(face);
    let world = [1, 2, 3];
    let boxes = |orientation, bounds: &[Bounds]| {
        Some(bounds.iter().map(|b| orient(*b, orientation)).collect())
    };
    if namespace == "create" {
        let inset = if collision { 6. } else { 5. };
        let shaft = [inset, 0., inset, 16. - inset, 16., 16. - inset];
        return match name {
            "sail_frame" => boxes(up, &[[0., 5., 0., 16., 9., 16.]]),
            "creative_motor" => boxes(up, &[[3., 0., 3., 13., 14., 13.]]),
            "shaft" => boxes(from_up(axis()), &[shaft]),
            "cogwheel" | "large_cogwheel" => {
                let r = if name == "cogwheel" { 2. } else { 0. };
                boxes(from_up(axis()), &[shaft, [r, 6., r, 16. - r, 10., 16. - r]])
            }
            _ if create_kinetics::rules::seat::colour_of_block(id).is_some() => boxes(
                world,
                &[[0., 0., 0., 16., if collision { 6. } else { 8. }, 16.]],
            ),
            _ if name
                .strip_suffix("_sail")
                .is_some_and(|s| create_kinetics::belt::DYE_COLORS.contains(&s)) =>
            {
                boxes(up, &[[0., 5., 0., 16., 10., 16.]])
            }
            _ => None,
        };
    }
    if let Some(b) =
        crate::attachment_boxes(name, face.name(), get("size").unwrap_or("medium"), along)
    {
        return Some(b);
    }
    let mount = match get("face") {
        Some("wall") => up,
        Some("ceiling") => [flat[0], -2, -flat[2]],
        _ => flat,
    };
    let axle = || {
        let y = face.axis().index();
        let z = rotation_axis(face, along).index();
        [(4 - y - z) as i8, up[1], (z + 1) as i8]
    };
    match name {
        "physics_assembler" if collision => boxes(
            mount,
            &[[0., 0., 0., 16., 3., 16.], [2., 3., 2., 14., 12., 14.]],
        ),
        "physics_assembler" => {
            let pieces = [
                [0., 0., 0., 16., 4., 16.],
                [2., 3., 2., 5., 13., 14.],
                [2., 3., 2., 14., 6., 14.],
                [11., 3., 2., 14., 13., 14.],
            ];
            // The handle is selectable through the gap between the rails. It
            // never enlarges the collision shape. Match the model's hinge at
            // [8,7,8] and split the diagonal shaft to leave the corners open.
            let handle = |lo: f32, hi: f32, r: f32| {
                let bounds = if aboard {
                    let k = std::f32::consts::FRAC_1_SQRT_2;
                    let a = (lo - 7. - r) * k;
                    let b = (hi - 7. + r) * k;
                    [8. - r, 7. + a, 8. + a, 8. + r, 7. + b, 8. + b]
                } else {
                    [8. - r, lo, 8. - r, 8. + r, hi, 8. + r]
                };
                // Ceiling variants have an extra half turn about Y.
                let axes = if get("face") == Some("ceiling") {
                    [-flat[0], -2, flat[2]]
                } else {
                    mount
                };
                orient(bounds, axes)
            };
            let mut outline = boxes(mount, &pieces)?;
            if aboard {
                for i in 8..15 {
                    outline.push(handle(i as f32, (i + 1) as f32, 1.));
                }
            } else {
                outline.push(handle(8., 15., 1.));
            }
            outline.push(handle(15., 18., 1.5));
            Some(outline)
        }
        "throttle_lever" => boxes(
            mount,
            &[[4., 0., 3., 12., 3., 13.], [4., 0., 6., 12., 5., 10.]],
        ),
        "altitude_sensor" => {
            let (bar, base, depth) = match get("face") {
                Some("ceiling") => (
                    [1., 6., 6., 15., 14., 10.],
                    [0., 14., 0., 16., 16., 16.],
                    13.,
                ),
                Some("wall") => (
                    [1., 6., 6., 15., 10., 14.],
                    [0., 0., 14., 16., 16., 16.],
                    14.,
                ),
                _ => ([1., 2., 6., 15., 10., 10.], [0., 0., 0., 16., 2., 16.], 13.),
            };
            boxes(
                flat,
                &[
                    bar,
                    [2., 2., 4., 14., 14., 9.],
                    [4., 4., 9., 12., 12., depth],
                    base,
                ],
            )
        }
        "steering_wheel" => {
            let base = [2., 2., 0., 14., 12., 16.];
            let start = if get("on_floor") == Some("false") {
                4.
            } else {
                -6.
            };
            if collision {
                boxes(up, &[base])
            } else {
                boxes(up, &[base, [-1., 13.5, start, 17., 15.5, start + 18.]])
            }
        }
        "swivel_bearing" if get("assembled") == Some("true") => {
            boxes(up, &[[0., 0., 0., 16., 11.9, 16.]])
        }
        "swivel_bearing" => boxes(world, &[CUBE]),
        "swivel_bearing_link_block" if collision => boxes(up, &[[3., 12., 3., 13., 16., 13.]]),
        "swivel_bearing_link_block" => boxes(up, &[[0., 12.1, 0., 16., 16., 16.]]),
        "propeller_bearing" | "gyroscopic_propeller_bearing" => boxes(
            up,
            &[
                [0., 12., 0., 16., 16., 16.],
                [5., 0., 0., 11., 12., 16.],
                [0., 0., 5., 5., 12., 11.],
                [11., 0., 5., 16., 12., 11.],
            ],
        ),
        "wooden_propeller" | "andesite_propeller" => boxes(
            up,
            &[[0., 0., 0., 16., 6., 16.], [4., 5., 4., 12., 12., 12.]],
        ),
        "smart_propeller" => boxes(
            if get("ceiling") == Some("true") {
                from_up(Dir::Down)
            } else {
                world
            },
            &[[0., 0., 0., 16., 4., 16.], [2., 4., 2., 14., 10., 14.]],
        ),
        "mounted_potato_cannon" => {
            // Two mount stages, a solid breech and four walls around the bore.
            let b = [
                [0., 0., 0., 16., 8., 16.],
                [1., 8., 1., 15., 12., 15.],
                [4., 12., 4., 12., 18., 12.],
                [4., 18., 4., 5., 28., 12.],
                [11., 18., 4., 12., 28., 12.],
                [5., 18., 4., 11., 28., 5.],
                [5., 18., 11., 11., 28., 12.],
            ];
            boxes(
                up,
                if get("blocked") == Some("true") {
                    &b[..2]
                } else {
                    &b[..]
                },
            )
        }
        "steam_vent" => boxes(
            world,
            &[[1., 0., 1., 15., 3., 15.], [3., 2., 3., 13., 16., 13.]],
        ),
        "adjustable_burner" => boxes(
            world,
            &[[0., 0., 0., 16., 8., 16.], [3., 8., 3., 13., 16., 13.]],
        ),
        "directional_linked_receiver" | "modulating_linked_receiver" => {
            boxes(up, &[[1., 0., 1., 15., 3., 15.]])
        }
        "linked_typewriter" => boxes(
            flat,
            &[[0., 0., 0., 16., 3., 7.], [0., 0., 7., 16., 7., 16.]],
        ),
        "paired_docking_connector" => boxes(up, &[[0., 0., 0., 16., 32., 16.]]),
        "merging_glue" if collision => Some(vec![]),
        "merging_glue" => boxes(up, &[[0., 0., 0., 16., 1., 16.]]),
        "navigation_table" => boxes(
            up,
            &[
                [0., 9., 0., 16., 13., 16.],
                [0., 0., 0., 16., 2., 16.],
                [2., 2., 2., 14., 9., 14.],
            ],
        ),
        // Both sensors inherit solid collision. Only the selection follows
        // the projecting optical lens and the recessed sides of the laser eye.
        "optical_sensor" | "laser_sensor" if collision => boxes(world, &[CUBE]),
        "optical_sensor" | "laser_sensor" => {
            let eye = match get("target") {
                Some("floor") => [flat[0], -flat[2], 2],
                Some("ceiling") => [flat[0], flat[2], -2],
                _ => flat,
            };
            let optical = [
                CUBE,
                [4., 4., -2., 12., 12., 0.],
                [1., 6., -2., 4., 10., 0.],
                [12., 6., -2., 15., 10., 0.],
            ];
            let laser = [
                [0., 0., 0., 16., 3., 16.],
                [0., 13., 0., 16., 16., 16.],
                [0., 3., 1., 16., 13., 16.],
                [3., 3., 0., 13., 13., 2.],
            ];
            boxes(
                eye,
                if name == "optical_sensor" {
                    &optical
                } else {
                    &laser
                },
            )
        }
        "laser_pointer" => boxes(
            up,
            &[[0., 0., 0., 16., 10., 16.], [1., 10., 1., 15., 12., 15.]],
        ),
        "velocity_sensor" => boxes(
            axle(),
            &[[0., 0., 0., 16., 2., 16.], [0., 2., 2., 16., 16., 14.]],
        ),
        "gimbal_sensor" => boxes(world, &[[0., 0., 0., 16., 10., 16.]]),
        "redstone_accumulator" => boxes(
            world,
            &[[0., 0., 0., 16., 2., 16.], [4., 2., 4., 12., 7., 12.]],
        ),
        // AugerCogBlock inherits AugerShaftBlock.getShape, including its
        // full casing and the two-voxel rim at each exposed end.
        "auger_shaft" | "auger_cog" => {
            let pole = [1., 0., 1., 15., 16., 15.];
            if get("encased") == Some("true") {
                return boxes(world, &[CUBE]);
            }
            match get("section") {
                Some("front" | "end") => {
                    let dir = if get("section") == Some("front") {
                        axis().opposite()
                    } else {
                        axis()
                    };
                    boxes(from_up(dir), &[pole, [0., 0., 0., 16., 2., 16.]])
                }
                Some("middle") => boxes(from_up(axis()), &[pole]),
                _ => boxes(world, &[CUBE]),
            }
        }
        _ if name.ends_with("_symmetric_sail") => {
            boxes(from_up(axis()), &[[0., 6., 0., 16., 10., 16.]])
        }
        _ if name.ends_with("_nameplate") => boxes(flat, &[[0., 3., 12., 16., 13., 16.]]),
        _ if name.ends_with("_portable_engine") => boxes(
            flat,
            &[[0., 0., 0., 16., 4., 16.], [3., 2., 1., 13., 14., 15.]],
        ),
        _ if name.ends_with("_handle") => boxes(axle(), &[[4., 0., 0., 12., 6., 16.]]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_simulated_handle_variant_uses_the_shared_oriented_shape() {
        for name in aeronautics_physics::handle::VARIANTS {
            let id = format!("simulated:{name}");
            let state = format!("{id}[facing=east,axis_along_first=true]");
            let properties = shape_properties(name).expect("handle shape properties");
            assert_eq!(properties.len(), 2);
            assert!(properties.contains(&"facing"));
            assert!(properties.contains(&"axis_along_first"));
            assert_eq!(
                block_boxes(&id, &state, true),
                block_boxes(&id, &state, false)
            );
            assert_eq!(block_boxes(&id, &state, true).unwrap().len(), 1, "{name}");
        }
    }

    #[test]
    fn auger_corner_rays_clear_the_pole_and_hit_only_the_exposed_end_or_casing() {
        use create_kinetics::rules::value_box::ray_boxes;
        for id in ["simulated:auger_shaft", "simulated:auger_cog"] {
            for axis in [Dir::East, Dir::Up, Dir::South] {
                let i = axis.axis().index();
                let look = axis.normal().map(f64::from);
                let mut corner = [0.5 / 16.; 3];
                corner[i] = -1.;
                let mut centre = [0.5; 3];
                centre[i] = -1.;
                for section in ["single", "front", "middle", "end"] {
                    for encased in [false, true] {
                        let state = format!(
                            "{id}[axis={},encased={encased},section={section}]",
                            axis.axis().name()
                        );
                        let outline = block_boxes(id, &state, false).unwrap();
                        assert_eq!(block_boxes(id, &state, true).unwrap(), outline);
                        let boxes: Vec<_> = outline.into_iter().map(|b| b.map(f64::from)).collect();
                        let hit = |origin| {
                            ray_boxes(&boxes, origin, look, 3.).map(|(p, side)| {
                                assert_eq!(side, axis.opposite());
                                p[i]
                            })
                        };
                        assert_eq!(hit(centre), Some(0.), "{state}");
                        let expected = match (section, encased) {
                            ("middle", false) => None,
                            ("front", false) => Some(14. / 16.),
                            _ => Some(0.),
                        };
                        assert_eq!(hit(corner), expected, "{state}");
                    }
                }
            }
        }
    }

    #[test]
    fn cog_shaft_clearance_glue_and_docking_extension_match_ground_shapes() {
        for axis in ["x", "y", "z"] {
            for id in ["create:shaft", "create:cogwheel", "create:large_cogwheel"] {
                let state = format!("axis={axis}");
                for (collision, inset) in [(true, 0.375), (false, 0.3125)] {
                    let b = block_boxes(id, &state, collision).unwrap()[0];
                    assert_eq!(b[..3].iter().filter(|&&v| v == inset).count(), 2);
                }
            }
        }
        for dir in Dir::ALL {
            let state = format!("facing={}", dir.name());
            assert!(
                block_boxes("simulated:merging_glue", &state, true)
                    .unwrap()
                    .is_empty()
            );
            assert_eq!(
                block_boxes("simulated:merging_glue", &state, false)
                    .unwrap()
                    .len(),
                1
            );
            let head = block_boxes("simulated:paired_docking_connector", &state, false).unwrap()[0];
            let k = dir.axis().index();
            assert_eq!(head[k + 3] - head[k], 2.);
            assert_eq!(head[k], if dir.sign() > 0 { 0. } else { -1. });
        }
    }

    #[test]
    fn bearing_corners_and_cannon_bore_are_empty_on_all_six_faces() {
        for dir in Dir::ALL {
            let state = format!("facing={}", dir.name());
            let contains = |block, p| {
                let point = orient(p, from_up(dir));
                block_boxes(block, &state, false)
                    .unwrap()
                    .iter()
                    .any(|b| (0..3).all(|i| b[i] <= point[i] && point[i] <= b[i + 3]))
            };
            let bearing = "aeronautics:propeller_bearing";
            assert!(!contains(bearing, [1., 1., 1., 1., 1., 1.]));
            assert!(contains(bearing, [1., 13., 1., 1., 13., 1.]));
            let cannon = "aeronautics:mounted_potato_cannon";
            assert!(!contains(cannon, [8., 22., 8., 8., 22., 8.]));
            assert!(contains(cannon, [4.5, 22., 8., 4.5, 22., 8.]));
            let blocked = block_boxes(cannon, &format!("{state},blocked=true"), true).unwrap();
            assert_eq!(blocked.len(), 2);
        }
    }

    #[test]
    fn sensor_lens_and_recess_turn_with_the_eye_but_leave_collision_solid() {
        for dir in Dir::ALL {
            let state = match dir {
                Dir::Up => "facing=north,target=ceiling".to_owned(),
                Dir::Down => "facing=north,target=floor".to_owned(),
                _ => format!("facing={},target=wall", dir.name()),
            };
            let optical = "simulated:optical_sensor";
            let laser = "simulated:laser_sensor";
            for id in [optical, laser] {
                assert_eq!(
                    block_boxes(id, &state, true).unwrap(),
                    [orient(CUBE, [1, 2, 3])]
                );
                assert_eq!(block_boxes(id, &state, false), vessel_outline(id, &state));
            }
            let inside = |id, p| {
                let point = orient(p, from_north(dir));
                vessel_outline(id, &state)
                    .unwrap()
                    .iter()
                    .any(|b| (0..3).all(|i| b[i] <= point[i] && point[i] <= b[i + 3]))
            };
            assert!(inside(optical, [8., 8., -1., 8., 8., -1.]));
            assert!(!inside(optical, [1., 1., -1., 1., 1., -1.]));
            assert!(!inside(laser, [1., 8., 0.5, 1., 8., 0.5]));
            assert!(inside(laser, [8., 8., 0.5, 8., 8., 0.5]));
        }
    }

    #[test]
    fn assembler_knob_can_be_picked_above_the_rails_without_a_solid_wall() {
        let id = "simulated:physics_assembler";
        let inside = |boxes: &[Bounds], point: [f32; 3]| {
            boxes
                .iter()
                .any(|b| (0..3).all(|i| b[i] <= point[i] / 16. && point[i] / 16. <= b[i + 3]))
        };
        for (state, ground, latched) in [
            (
                "face=floor,facing=north",
                [8., 16.5, 8.],
                [8., 13.72, 14.72],
            ),
            (
                "face=ceiling,facing=north",
                [8., -0.5, 8.],
                [8., 2.28, 14.72],
            ),
            ("face=wall,facing=east", [16.5, 8., 8.], [13.72, 14.72, 8.]),
        ] {
            let idle = block_boxes(id, state, false).unwrap();
            let active = vessel_outline(id, state).unwrap();
            assert!(inside(&idle, ground) && !inside(&idle, latched), "{state}");
            assert!(
                inside(&active, latched) && !inside(&active, ground),
                "{state}"
            );
            let collider = block_boxes(id, state, true).unwrap();
            assert!(!inside(&collider, ground) && !inside(&collider, latched));
        }
    }

    #[test]
    fn assembler_mount_is_on_the_support_face_and_wheel_rim_does_not_collide() {
        for (face, expected) in [
            ("floor", [0., 0., 0., 1., 0.25, 1.]),
            ("ceiling", [0., 0.75, 0., 1., 1., 1.]),
            ("wall", [0., 0., 0.75, 1., 1., 1.]),
        ] {
            let state = format!("simulated:physics_assembler[face={face},facing=north]");
            assert_eq!(
                block_boxes("simulated:physics_assembler", &state, false).unwrap()[0],
                expected
            );
            assert_eq!(
                block_boxes("simulated:physics_assembler", &state, true)
                    .unwrap()
                    .len(),
                2
            );
        }
        for collision in [true, false] {
            let wheel = block_boxes(
                "simulated:steering_wheel",
                "on_floor=false,facing=east",
                collision,
            )
            .unwrap();
            assert_eq!(wheel.len(), if collision { 1 } else { 2 });
            let seat = block_boxes("create:green_seat", "", collision).unwrap();
            assert_eq!(seat[0][4], if collision { 0.375 } else { 0.5 });
        }
        assert_eq!(block_boxes("other:green_seat", "", true), None);
    }
}
