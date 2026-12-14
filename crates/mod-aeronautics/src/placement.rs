//! Directional placement for optional imported blocks. The importer groups blocks
//! by their actual property domains, so a missing pack registers no concrete keys.
use create_kinetics::{
    Axis, Dir,
    rules::{deployer, funnel},
};
use mod_api::{
    BlockPart, BlockState, ClientHost, CrosshairTarget, EquipmentSlot, HostBlockStates, LevelHost,
    Registrar, StateForPlacementEvent, SubmitCustomGeometryEvent, WorldDepth, WorldLine, WorldQuad,
};

#[derive(Clone, Copy)]
enum Mount {
    Facing,
    Horizontal,
    Axis,
    HorizontalAxis,
    DirectionalAxis,
    Sail,
}

pub fn register(r: &mut dyn Registrar) {
    for ns in ["aeronautics", "simulated", "offroad"] {
        for (name, kind) in [
            ("facing", Mount::Facing),
            ("horizontal", Mount::Horizontal),
            ("axis", Mount::Axis),
            ("horizontal_axis", Mount::HorizontalAxis),
            ("directional_axis", Mount::DirectionalAxis),
        ] {
            r.block_part_tag(&format!("{ns}:tachyon_placement/{name}"), kind);
        }
    }
    r.block_part_tag("simulated:symmetric_sails", Mount::Sail);
}

fn sail_normal(yaw: f32, pitch: f32) -> Dir {
    funnel::nearest_looking(yaw, pitch)[0]
}

fn destination(pos: [i32; 3], face: Dir, replaceable: bool) -> Option<[i32; 3]> {
    if replaceable {
        return Some(pos);
    }
    let mut dest = pos;
    let axis = face.axis().index();
    dest[axis] = dest[axis].checked_add(face.sign())?;
    Some(dest)
}

/// A read-only preview. The normal is the very same one used by the placement hook,
/// including the look angles delivered by touch aiming.
fn sail_ghost(pos: [i32; 3], normal: Dir) -> (Vec<WorldQuad>, Vec<WorldLine>) {
    let axis = normal.axis().index();
    let center = pos.map(|x| f64::from(x) + 0.5);
    let mut half = [0.5; 3];
    half[axis] = 2. / 16.;
    let mut faces = Vec::with_capacity(6);
    let mut lines = Vec::with_capacity(17);
    for i in 0..3 {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        let corner = |x: f64, y: f64, z: f64| {
            let mut p = center;
            p[i] += x * half[i];
            p[j] += y * half[j];
            p[k] += z * half[k];
            p
        };
        for side in [-1., 1.] {
            let points = [
                corner(side, -1., -side),
                corner(side, 1., -side),
                corner(side, 1., side),
                corner(side, -1., side),
            ];
            faces.push(WorldQuad::new(points, 0x5854_e9ed, WorldDepth::Tested));
            for edge in [-1., 1.] {
                lines.push(WorldLine::new(
                    corner(-1., side, edge),
                    corner(1., side, edge),
                    0xe578_ffff,
                    1.7,
                    WorldDepth::Tested,
                ));
            }
        }
    }
    let arrow = |length: f64| {
        let mut p = center;
        p[axis] += length * f64::from(normal.sign());
        p
    };
    let tip = arrow(0.47);
    let mut segment = |point| {
        lines.push(WorldLine::new(
            point,
            tip,
            0xffff_d359,
            2.8,
            WorldDepth::Tested,
        ))
    };
    segment(arrow(-0.42));
    for i in [(axis + 1) % 3, (axis + 2) % 3] {
        for sign in [-1., 1.] {
            let mut point = arrow(0.29);
            point[i] += sign * 0.115;
            segment(point);
        }
    }
    (faces, lines)
}

pub(crate) fn draw(host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
    let Some(player) = host.local_player() else {
        return;
    };
    let Some(stack) = host
        .living(player.entity())
        .and_then(|p| p.equipment(host, EquipmentSlot::MainHand))
    else {
        return;
    };
    let id = stack.item().id(host);
    if !id.starts_with("simulated:") || !id.ends_with("_symmetric_sail") {
        return;
    }
    let Some(CrosshairTarget::Block { pos, state, hit }) = host.crosshair_target() else {
        return;
    };
    let Some(face) = Dir::from_normal(hit.face) else {
        return;
    };
    let Some([yaw, pitch]) = player.entity().rotation(host) else {
        return;
    };
    let Some(replaceable) = host.block_states().replaceable(state) else {
        return;
    };
    let Some(target) = destination([pos.x, pos.y, pos.z], face, replaceable) else {
        return;
    };
    if !replaceable
        && !host
            .level(host.dimension())
            .and_then(|l| l.block_state(host, target))
            .and_then(|s| host.block_states().replaceable(s))
            .unwrap_or(false)
    {
        return;
    }
    let (faces, lines) = sail_ghost(target, sail_normal(yaw, pitch));
    let _ = event.draw.quads(&faces);
    let _ = event.draw.lines(&lines);
}

impl Mount {
    fn properties(
        self,
        id: &str,
        face: Dir,
        yaw: f32,
        pitch: f32,
        upper: bool,
        sneak: bool,
        mut set: impl FnMut(&str, &str),
    ) {
        let horizontal = deployer::horizontal_direction(yaw);
        let orient = |d: Dir| if sneak { d.opposite() } else { d };
        let ceiling = face == Dir::Down || (face.axis() != Axis::Y && upper);
        match self {
            Self::Sail => set("axis", sail_normal(yaw, pitch).axis().name()),
            Self::Axis => set("axis", face.axis().name()),
            Self::Facing => set("facing", orient(face).name()),
            Self::HorizontalAxis => {
                let axis = if face.axis() == Axis::Y {
                    horizontal.axis()
                } else {
                    face.axis()
                };
                set("axis", axis.name());
                if id == "aeronautics:smart_propeller" {
                    set("ceiling", if ceiling { "true" } else { "false" });
                }
            }
            Self::DirectionalAxis => {
                let (dir, first) =
                    deployer::placement(funnel::nearest_looking(yaw, pitch)[0], horizontal, sneak);
                set("facing", dir.name());
                set("axis_along_first", if first { "true" } else { "false" });
            }
            Self::Horizontal => {
                let dir = if face.axis() == Axis::Y {
                    horizontal.opposite()
                } else {
                    face
                };
                set("facing", orient(dir).name());
                match id {
                    "simulated:steering_wheel" => {
                        set("on_floor", if ceiling { "false" } else { "true" })
                    }
                    "simulated:physics_assembler"
                    | "simulated:throttle_lever"
                    | "simulated:altitude_sensor" => {
                        set(
                            "face",
                            match face {
                                Dir::Up => "floor",
                                Dir::Down => "ceiling",
                                _ => "wall",
                            },
                        );
                    }
                    _ => {}
                }
            }
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for Mount {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let ctx = event.context;
        let face = Dir::from_normal(ctx.face.normal())?;
        let id = level.state_block(event.state)?;
        let mut state = event.state;
        self.properties(
            id,
            face,
            ctx.yaw,
            ctx.pitch,
            ctx.hit[1] > f64::from(ctx.hit_pos.y) + 0.5,
            ctx.sneaking,
            |key, value| {
                state = level
                    .state_with_property(state, key, value)
                    .unwrap_or(state);
            },
        );
        Some(Some(state))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn placed(kind: Mount, id: &str, side: Dir, yaw: f32, sneak: bool) -> BTreeMap<String, String> {
        let mut state = BTreeMap::from([
            ("reversed".into(), "true".into()),
            ("powered".into(), "true".into()),
        ]);
        kind.properties(id, side, yaw, 0., false, sneak, |k, v| {
            state.insert(k.to_owned(), v.to_owned());
        });
        state
    }

    #[test]
    fn sail_ghost_has_placed_thickness_and_points_along_all_six_look_directions() {
        let pos = [-12, 20, 4];
        for (yaw, pitch, dir) in [
            (0., 0., Dir::South),
            (180., 0., Dir::North),
            (-90., 0., Dir::East),
            (90., 0., Dir::West),
            (39., 68., Dir::Down),
            (70., -65., Dir::Up),
        ] {
            let n = sail_normal(yaw, pitch);
            assert_eq!(n, dir);
            let mut axis = String::new();
            Mount::Sail.properties(
                "simulated:white_symmetric_sail",
                Dir::Up,
                yaw,
                pitch,
                false,
                false,
                |key, val| {
                    assert_eq!(key, "axis");
                    axis = val.into();
                },
            );
            assert_eq!(axis, dir.axis().name());
            let (faces, lines) = sail_ghost(pos, n);
            assert_eq!((faces.len(), lines.len()), (6, 17));
            for i in 0..3 {
                let mid = f64::from(pos[i]) + 0.5;
                let half = if i == dir.axis().index() { 0.125 } else { 0.5 };
                for q in &faces {
                    for c in q.corners {
                        assert_eq!((c[i] - mid).abs(), half);
                    }
                }
                assert!(
                    (lines[12].to[i] - lines[12].from[i] - 0.89 * f64::from(n.normal()[i])).abs()
                        < 1e-8
                );
            }
            assert_eq!(destination(pos, dir, true), Some(pos));
            assert_eq!(
                destination(pos, dir, false),
                Some([0, 1, 2].map(|i| pos[i] + dir.normal()[i]))
            );
        }
        assert!(destination([i32::MAX, 0, 0], Dir::East, false).is_none());
    }

    #[test]
    fn wheel_and_smart_propeller_follow_each_heading_and_support() {
        for (yaw, dir) in [
            (0., Dir::North),
            (90., Dir::East),
            (180., Dir::South),
            (-90., Dir::West),
        ] {
            for side in [Dir::Up, Dir::Down] {
                let wheel = placed(
                    Mount::Horizontal,
                    "simulated:steering_wheel",
                    side,
                    yaw,
                    false,
                );
                assert_eq!(wheel["facing"], dir.name());
                assert_eq!(wheel["on_floor"], (side == Dir::Up).to_string());
                let smart = placed(
                    Mount::HorizontalAxis,
                    "aeronautics:smart_propeller",
                    side,
                    yaw,
                    false,
                );
                assert_eq!(smart["axis"], dir.axis().name());
                assert_eq!(smart["ceiling"], (side == Dir::Down).to_string());
                assert_eq!(smart["reversed"], "true");
            }
        }
    }

    #[test]
    fn six_faces_preserve_other_properties_and_allow_explicit_flip() {
        for side in Dir::ALL {
            for sneak in [false, true] {
                for id in [
                    "aeronautics:wooden_propeller",
                    "aeronautics:andesite_propeller",
                    "aeronautics:propeller_bearing",
                    "simulated:swivel_bearing",
                ] {
                    let state = placed(Mount::Facing, id, side, 0., sneak);
                    assert_eq!(
                        state["facing"],
                        if sneak { side.opposite() } else { side }.name()
                    );
                    assert_eq!(state["reversed"], "true");
                    assert_eq!(state["powered"], "true");
                }
            }
            let state = placed(
                Mount::Axis,
                "simulated:analog_transmission",
                side,
                0.,
                false,
            );
            assert_eq!(state["axis"], side.axis().name());
        }
    }
}
