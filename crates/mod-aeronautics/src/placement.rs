//! Directional placement for optional imported blocks. The importer groups blocks
//! by their actual property domains, so a missing pack registers no concrete keys.
use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::{
    Axis, Dir,
    rules::{cog_placement as ghost, deployer, funnel},
};
use mod_api::{
    BlockPart, BlockState, ClientHost, CrosshairTarget, EquipmentSlot, HostBlockStates, Identifier,
    LevelHost, PipelineBlend, PipelineQuad, PipelineTexture, Registrar, RenderPipeline,
    StateForPlacementEvent, SubmitCustomGeometryEvent, WorldDepth,
};

const SAIL_COLORS: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];
const SAIL_SHADER: &str = "tachyon_aeronautics:symmetric_sail_preview";
const SAIL_CANVAS_PIPELINE: &str = "tachyon_aeronautics:symmetric_sail_canvas_preview";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SailTarget {
    pos: [i32; 3],
    axis: Axis,
    color: &'static str,
}

#[derive(Default)]
struct ShownSail {
    target: Option<SailTarget>,
    animation_tick: i32,
}

static SHOWN_SAIL: Mutex<ShownSail> = Mutex::new(ShownSail {
    target: None,
    animation_tick: 0,
});

fn shown_sail() -> MutexGuard<'static, ShownSail> {
    SHOWN_SAIL.lock().unwrap_or_else(PoisonError::into_inner)
}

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

fn sail_color(item: &str) -> Option<&'static str> {
    let color = item.strip_prefix("simulated:")?.strip_suffix("_symmetric_sail")?;
    SAIL_COLORS.iter().copied().find(|known| *known == color)
}

fn side_pipeline_id(color: &str) -> String {
    format!("tachyon_aeronautics:symmetric_sail_{color}_preview")
}

fn sprite_pipeline(id: &str, texture: &str) -> RenderPipeline {
    RenderPipeline::new(
        Identifier::parse(id).expect("static sail preview pipeline id"),
        Identifier::parse(SAIL_SHADER).expect("static sail preview shader id"),
        PipelineBlend::Translucent,
        WorldDepth::Tested,
    )
    .textured(PipelineTexture::Sprite(
        Identifier::parse(texture).expect("static sail preview sprite id"),
    ))
    .optional()
}

pub(crate) fn register_pipelines(event: &mut mod_api::RegisterRenderPipelinesEvent<'_>) {
    for color in SAIL_COLORS {
        let id = side_pipeline_id(color);
        let sprite = format!("simulated:block/symmetric_sail/side_{color}");
        event.pipelines.push(sprite_pipeline(&id, &sprite));
    }
    event.pipelines.push(sprite_pipeline(
        SAIL_CANVAS_PIPELINE,
        "create:block/sail/canvas_white",
    ));
}

/// `symmetric_sail/block.json` with the `axis` blockstate variant's negative XYZ quarter-turns.
fn sail_model_point(axis: Axis, [x, y, z]: [f64; 3]) -> [f64; 3] {
    match axis {
        Axis::X => [y, z, x],
        Axis::Y => [x, y, z],
        Axis::Z => [16.0 - x, z, y],
    }
}

const FACE_CORNERS: [[[u8; 3]; 4]; 6] = [
    [[0, 0, 1], [0, 0, 0], [1, 0, 0], [1, 0, 1]],
    [[0, 1, 0], [0, 1, 1], [1, 1, 1], [1, 1, 0]],
    [[1, 1, 0], [1, 0, 0], [0, 0, 0], [0, 1, 0]],
    [[0, 1, 1], [0, 0, 1], [1, 0, 1], [1, 1, 1]],
    [[0, 1, 0], [0, 0, 0], [0, 0, 1], [0, 1, 1]],
    [[1, 1, 1], [1, 0, 1], [1, 0, 0], [1, 1, 0]],
];

fn sail_preview_quads(
    pos: [i32; 3],
    axis: Axis,
    color: u32,
) -> (Vec<PipelineQuad>, Vec<PipelineQuad>) {
    // Model from simulated:block/symmetric_sail/block: [0, 6, 0] to [16, 10, 16].
    let bounds = [0.0, 6.0, 0.0, 16.0, 10.0, 16.0];
    let origin = pos.map(f64::from);
    let (mut sides, mut canvas) = (Vec::with_capacity(4), Vec::with_capacity(2));
    for (face, selectors) in FACE_CORNERS.into_iter().enumerate() {
        let is_canvas = face < 2;
        let uv_bounds = if is_canvas { [0.0, 0.0, 16.0, 16.0] } else { [0.0, 0.0, 16.0, 4.0] };
        // The model rotates only the up face's canvas UVs by 180 degrees.
        let uv_rotation = usize::from(face == 1) * 2;
        let corners = selectors.map(|selector| {
            let point = std::array::from_fn(|i| bounds[i + usize::from(selector[i]) * 3]);
            let point = sail_model_point(axis, point).map(|value| value / 16.0);
            std::array::from_fn(|i| {
                origin[i] + 0.5 + (point[i] - 0.5) * ghost::GHOST_SCALE
            })
        });
        let uv = std::array::from_fn(|index| {
            let corner = (index + uv_rotation) % 4;
            [
                uv_bounds[if corner < 2 { 0 } else { 2 }] / 16.0,
                uv_bounds[if corner == 0 || corner == 3 { 1 } else { 3 }] / 16.0,
            ]
        });
        let quad = PipelineQuad::new(corners, uv, color);
        if is_canvas {
            canvas.push(quad);
        } else {
            sides.push(quad);
        }
    }
    (sides, canvas)
}

fn find_sail_target(host: &dyn ClientHost) -> Option<SailTarget> {
    let player = host.local_player()?;
    let stack = host.living(player.entity())?.equipment(host, EquipmentSlot::MainHand)?;
    let color = sail_color(&stack.item().id(host))?;
    let Some(CrosshairTarget::Block { pos, state, hit }) = host.crosshair_target() else {
        return None;
    };
    let face = Dir::from_normal(hit.face)?;
    let [yaw, pitch] = player.entity().rotation(host)?;
    let replaceable = host.block_states().replaceable(state)?;
    let target = destination([pos.x, pos.y, pos.z], face, replaceable)?;
    if !replaceable
        && !host
            .level(host.dimension())
            .and_then(|level| level.block_state(host, target))
            .and_then(|state| host.block_states().replaceable(state))
            .unwrap_or(false)
    {
        return None;
    }
    Some(SailTarget {
        pos: target,
        axis: sail_normal(yaw, pitch).axis(),
        color,
    })
}

pub(crate) fn client_tick(host: &dyn ClientHost) {
    let target = find_sail_target(host);
    let mut shown = shown_sail();
    shown.animation_tick = ghost::animation_step(shown.animation_tick, target.is_some());
    shown.target = target;
}

pub(crate) fn draw(host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
    let (target, animation_tick) = {
        let shown = shown_sail();
        let Some(target) = shown.target else {
            return;
        };
        (target, shown.animation_tick)
    };
    let side_id = Identifier::parse(&side_pipeline_id(target.color)).expect("static sail pipeline id");
    let canvas_id = Identifier::parse(SAIL_CANVAS_PIPELINE).expect("static sail pipeline id");
    let millis = (event.view.game_time as f64 + f64::from(event.view.partial_tick)) * 50.0;
    let alpha = ghost::breathing_alpha(millis)
        * ghost::GHOST_ALPHA
        * ghost::current_alpha(animation_tick);
    let argb = ((alpha.clamp(0.0, 1.0) * 255.0) as u32) << 24 | 0x00FF_FFFF;
    let (side_quads, canvas_quads) = sail_preview_quads(target.pos, target.axis, argb);
    if let Ok(pipeline) = host.render_assets().render_pipeline(&side_id) {
        let _ = event.draw.pipeline_quads(pipeline, &side_quads);
    }
    if let Ok(pipeline) = host.render_assets().render_pipeline(&canvas_id) {
        let _ = event.draw.pipeline_quads(pipeline, &canvas_quads);
    }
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
    fn symmetric_sail_preview_matches_the_textured_model_on_all_three_axes() {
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
            let (sides, canvas) = sail_preview_quads(pos, n.axis(), 0x8854_E9ED);
            assert_eq!((sides.len(), canvas.len()), (4, 2));
            for i in 0..3 {
                let mid = f64::from(pos[i]) + 0.5;
                let half = if i == dir.axis().index() {
                    ghost::GHOST_SCALE * 2.0 / 16.0
                } else {
                    ghost::GHOST_SCALE * 0.5
                };
                for q in sides.iter().chain(&canvas) {
                    for c in q.corners {
                        assert!(((c[i] - mid).abs() - half).abs() < 1e-8);
                    }
                }
            }
            assert!(sides.iter().all(|quad| quad.color == 0x8854_E9ED));
            assert!(canvas.iter().all(|quad| quad.color == 0x8854_E9ED));
            for quad in &sides {
                let u = quad.uv.map(|uv| uv[0]);
                let v = quad.uv.map(|uv| uv[1]);
                assert!(u.iter().any(|value| *value == 0.0));
                assert!(u.iter().any(|value| *value == 1.0));
                assert!(v.iter().any(|value| *value == 0.0));
                assert!(v.iter().any(|value| *value == 0.25));
            }
            for quad in &canvas {
                let v = quad.uv.map(|uv| uv[1]);
                assert!(v.iter().any(|value| *value == 0.0));
                assert!(v.iter().any(|value| *value == 1.0));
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
    fn symmetric_sail_preview_uses_each_installed_side_sprite() {
        for color in SAIL_COLORS {
            let item = format!("simulated:{color}_symmetric_sail");
            assert_eq!(sail_color(&item), Some(color));
            assert_eq!(
                side_pipeline_id(color),
                format!("tachyon_aeronautics:symmetric_sail_{color}_preview")
            );
        }
        assert_eq!(sail_color("simulated:custom_sail"), None);
        assert_eq!(sail_color("create:white_symmetric_sail"), None);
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
