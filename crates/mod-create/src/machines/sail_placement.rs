//! `SailBlock.PlacementHelper` and Catnip's placement ghost: the nearest free side of the clicked
//! sail, with its facing copied to the new block. The preview uses the active resource-pack blockstate model for the selected sail state,
//! with hand-authored atlas quads as the fallback.

use std::sync::{Mutex, MutexGuard, PoisonError};

use create_kinetics::rules::{cog_placement as ghost, funnel, windmill};
use create_kinetics::{Dir, Pos};

use mod_api::HostBlockStates;

const FRAME: &str = "create:sail_frame";
const FRAME_PIPELINE: &str = "create:sail_frame_preview";
const CANVAS_SHADER: &str = "create:sail_frame_preview";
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Target {
    pos: Pos,
    facing: Dir,
    canvas_color: Option<&'static str>,
}

#[derive(Default)]
struct Shown {
    target: Option<Target>,
    animation: i32,
}

static SHOWN: Mutex<Shown> = Mutex::new(Shown {
    target: None,
    animation: 0,
});

fn lock() -> MutexGuard<'static, Shown> {
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn pipeline(id: &str, shader: &str, sprite: &str) -> mod_api::RenderPipeline {
    mod_api::RenderPipeline::new(
        mod_api::Identifier::parse(id).expect("static Create pipeline id"),
        mod_api::Identifier::parse(shader).expect("static Create shader id"),
        mod_api::PipelineBlend::Translucent,
        mod_api::WorldDepth::Tested,
    )
    .textured(mod_api::PipelineTexture::Sprite(
        mod_api::Identifier::parse(sprite).expect("static Create sprite id"),
    ))
    .optional()
}

pub(crate) fn register_render_pipelines(event: &mut mod_api::RegisterRenderPipelinesEvent<'_>) {
    event.pipelines.push(pipeline(
        FRAME_PIPELINE,
        FRAME_PIPELINE,
        "create:block/sail/frame",
    ));
    for color in SAIL_COLORS {
        let pipeline_id = canvas_pipeline_id(color);
        let sprite = format!("create:block/sail/canvas_{color}");
        event
            .pipelines
            .push(pipeline(&pipeline_id, CANVAS_SHADER, &sprite));
    }
}

fn canvas_color(id: &str) -> Option<&'static str> {
    let color = id.strip_prefix("create:")?.strip_suffix("_sail")?;
    SAIL_COLORS
        .iter()
        .copied()
        .find(|candidate| *candidate == color)
}

fn canvas_pipeline_id(color: &str) -> String {
    format!("create:sail_canvas_{color}_preview")
}

fn preview_block_id(canvas_color: Option<&str>) -> String {
    canvas_color.map_or_else(|| FRAME.to_owned(), |color| format!("create:{color}_sail"))
}

struct Reader<'a> {
    host: &'a dyn mod_api::ClientHost,
    level: mod_api::LevelRef,
}

impl Reader<'_> {
    fn replaceable(&self, pos: Pos) -> bool {
        self.level
            .block_state(self.host, pos)
            .and_then(|state| self.host.block_states().replaceable(state))
            .unwrap_or(false)
    }
}

fn find_target(host: &dyn mod_api::ClientHost) -> Option<Target> {
    let mod_api::CrosshairTarget::Block { pos, state, hit } = host.crosshair_target()? else {
        return None;
    };
    let block = state.block().id(host);

    let entity = host.camera_entity()?;
    let extend = !entity.is_shift_key_down(host).unwrap_or(false)
        && (block == FRAME || canvas_color(&block).is_some());
    let living = host.living(entity)?;
    let metadata = host.block_states();
    let level = host.level(host.dimension())?;
    let reader = Reader { host, level };
    let clicked = [pos.x, pos.y, pos.z];
    let from_centre = [
        hit.point[0] - f64::from(pos.x) - 0.5,
        hit.point[1] - f64::from(pos.y) - 0.5,
        hit.point[2] - f64::from(pos.z) - 0.5,
    ];

    for slot in [
        mod_api::EquipmentSlot::MainHand,
        mod_api::EquipmentSlot::OffHand,
    ] {
        let Some(stack) = living.equipment(host, slot) else {
            continue;
        };
        let item = stack.item().id(host);
        let canvas_color = match item.as_str() {
            FRAME => None,
            _ if canvas_color(&item).is_some() => canvas_color(&item),
            _ => continue,
        };
        let (pos, facing) = if extend {
            let facing = state
                .property(&metadata, "facing")
                .ok()
                .flatten()
                .and_then(Dir::from_name)?;
            windmill::row_offset(facing, clicked, from_centre, &|pos| reader.replaceable(pos))?
        } else {
            let mut pos = clicked;
            if !reader.replaceable(pos) {
                let face = Dir::from_normal(hit.face)?;
                let index = face.axis().index();
                pos[index] = pos[index].checked_add(face.sign())?;
                if !reader.replaceable(pos) {
                    return None;
                }
            }
            let [yaw, pitch] = entity.rotation(host)?;
            (
                pos,
                windmill::placement_facing(funnel::nearest_looking(yaw, pitch)[0]),
            )
        };
        return Some(Target {
            pos,
            facing,
            canvas_color,
        });
    }
    None
}

/// A sublevel can hide the terrain under the reticle. The optional provider
/// tests the interpolated hull on the frame being rendered.
static OBSCURED: std::sync::OnceLock<fn(&dyn mod_api::ClientHost, f64) -> bool> =
    std::sync::OnceLock::new();

pub fn register_sail_occlusion(test: fn(&dyn mod_api::ClientHost, f64) -> bool) {
    let _ = OBSCURED.set(test);
}

pub(crate) fn client_tick(host: &dyn mod_api::ClientHost) {
    let target = host.playing().then(|| find_target(host)).flatten();
    let mut shown = lock();
    shown.animation = ghost::animation_step(shown.animation, target.is_some());
    shown.target = target;
}

/// A single normal for directional canvas. Symmetric fabric has no front,
/// so both ends of its axis carry an arrow. All points stay in the block's
/// frame until the last transform, including the four fins on each tip.
pub fn sail_arrows(
    pos: Pos,
    facing: Dir,
    symmetric: bool,
    world: impl Fn([f64; 3]) -> [f64; 3],
) -> Vec<mod_api::WorldLine> {
    let mut lines = Vec::with_capacity(if symmetric { 10 } else { 5 });
    for dir in [facing, facing.opposite()]
        .into_iter()
        .take(if symmetric { 2 } else { 1 })
    {
        let axis = dir.axis().index();
        let point = |distance: f64, offset: usize, radius: f64| {
            let mut p = pos.map(|v| f64::from(v) + 0.5);
            p[axis] += distance * f64::from(dir.sign());
            p[offset] += radius;
            world(p)
        };
        let tip = point(0.49, axis, 0.);
        let color = if symmetric { 0xFF79EAE9 } else { 0xFFFFDD7D };
        let mut edge = |from| {
            lines.push(mod_api::WorldLine::new(
                from,
                tip,
                color,
                2.5,
                mod_api::WorldDepth::Tested,
            ))
        };
        edge(point(0.125, axis, 0.));
        for other in [(axis + 1) % 3, (axis + 2) % 3] {
            for radius in [-0.085, 0.085] {
                edge(point(0.37, other, radius));
            }
        }
    }
    lines
}

#[derive(Clone, Copy)]
struct SailElement {
    bounds: [u8; 6],
    uv: [[u8; 4]; 6],
    frame_faces: u8,
    canvas_sail_faces: u8,
    rotation: [u8; 6],
}

const DOWN: u8 = 1 << 0;
const UP: u8 = 1 << 1;
const NORTH: u8 = 1 << 2;
const SOUTH: u8 = 1 << 3;
const WEST: u8 = 1 << 4;
const EAST: u8 = 1 << 5;
const ALL_FACES: u8 = DOWN | UP | NORTH | SOUTH | WEST | EAST;
// Model elements and face UVs from Create's sail_frame.json and white_sail.json.
// Face/UV order follows horizon-assets' block-model baker: down, up, north, south, west, east.
const SAIL_FRAME_ELEMENTS: [SailElement; 8] = [
    SailElement {
        bounds: [0, 5, 13, 3, 9, 16],
        uv: [
            [13, 13, 16, 16],
            [0, 0, 3, 3],
            [5, 9, 8, 13],
            [8, 9, 11, 13],
            [11, 9, 14, 13],
            [2, 9, 5, 13],
        ],
        frame_faces: ALL_FACES,
        canvas_sail_faces: ALL_FACES ^ UP,
        rotation: [2, 0, 0, 0, 0, 0],
    },
    SailElement {
        bounds: [0, 5, 0, 3, 9, 3],
        uv: [
            [13, 0, 16, 3],
            [0, 0, 3, 3],
            [11, 9, 14, 13],
            [2, 9, 5, 13],
            [8, 9, 11, 13],
            [5, 9, 8, 13],
        ],
        frame_faces: ALL_FACES,
        canvas_sail_faces: ALL_FACES ^ UP,
        rotation: [2, 0, 0, 0, 0, 0],
    },
    SailElement {
        bounds: [13, 5, 13, 16, 9, 16],
        uv: [
            [0, 13, 3, 16],
            [0, 0, 3, 3],
            [2, 9, 5, 13],
            [11, 9, 14, 13],
            [5, 9, 8, 13],
            [8, 9, 11, 13],
        ],
        frame_faces: ALL_FACES,
        canvas_sail_faces: ALL_FACES ^ UP,
        rotation: [2, 0, 0, 0, 0, 0],
    },
    SailElement {
        bounds: [13, 5, 0, 16, 9, 3],
        uv: [
            [0, 0, 3, 3],
            [0, 0, 3, 3],
            [8, 9, 11, 13],
            [5, 9, 8, 13],
            [2, 9, 5, 13],
            [11, 9, 14, 13],
        ],
        frame_faces: ALL_FACES,
        canvas_sail_faces: ALL_FACES ^ UP,
        rotation: [2, 0, 0, 0, 0, 0],
    },
    SailElement {
        bounds: [3, 6, 14, 13, 9, 16],
        uv: [
            [3, 14, 13, 16],
            [3, 14, 13, 16],
            [3, 6, 13, 9],
            [3, 3, 13, 6],
            [0, 0, 3, 2],
            [0, 0, 3, 2],
        ],
        frame_faces: ALL_FACES,
        canvas_sail_faces: DOWN | NORTH | SOUTH,
        rotation: [2, 0, 0, 0, 3, 1],
    },
    SailElement {
        bounds: [0, 6, 3, 2, 9, 13],
        uv: [
            [14, 3, 16, 13],
            [0, 3, 2, 13],
            [0, 0, 3, 2],
            [0, 0, 3, 2],
            [3, 3, 13, 6],
            [3, 6, 13, 9],
        ],
        frame_faces: ALL_FACES,
        canvas_sail_faces: DOWN | WEST | EAST,
        rotation: [2, 0, 3, 1, 0, 0],
    },
    SailElement {
        bounds: [3, 6, 0, 13, 9, 2],
        uv: [
            [3, 0, 13, 2],
            [3, 0, 13, 2],
            [3, 3, 13, 6],
            [3, 6, 13, 9],
            [0, 0, 3, 2],
            [0, 0, 3, 2],
        ],
        frame_faces: ALL_FACES,
        canvas_sail_faces: DOWN | NORTH | SOUTH,
        rotation: [2, 0, 0, 0, 3, 1],
    },
    SailElement {
        bounds: [14, 6, 3, 16, 9, 13],
        uv: [
            [0, 3, 2, 13],
            [14, 3, 16, 13],
            [0, 0, 3, 2],
            [0, 0, 3, 2],
            [3, 6, 13, 9],
            [3, 3, 13, 6],
        ],
        frame_faces: ALL_FACES,
        canvas_sail_faces: DOWN | WEST | EAST,
        rotation: [2, 0, 3, 1, 0, 0],
    },
];

const CANVAS_ELEMENT: SailElement = SailElement {
    bounds: [0, 9, 0, 16, 10, 16],
    uv: [
        [0, 0, 16, 16],
        [16, 16, 0, 0],
        [0, 0, 16, 1],
        [0, 15, 16, 16],
        [0, 0, 1, 16],
        [15, 0, 16, 16],
    ],
    frame_faces: 0,
    canvas_sail_faces: ALL_FACES,
    rotation: [2, 0, 2, 0, 3, 1],
};

const FACE_CORNERS: [[[u8; 3]; 4]; 6] = [
    [[0, 0, 1], [0, 0, 0], [1, 0, 0], [1, 0, 1]],
    [[0, 1, 0], [0, 1, 1], [1, 1, 1], [1, 1, 0]],
    [[1, 1, 0], [1, 0, 0], [0, 0, 0], [0, 1, 0]],
    [[0, 1, 1], [0, 0, 1], [1, 0, 1], [1, 1, 1]],
    [[0, 1, 0], [0, 0, 0], [0, 0, 1], [0, 1, 1]],
    [[1, 1, 1], [1, 0, 1], [1, 0, 0], [1, 1, 0]],
];

fn element_quads(
    pos: Pos,
    facing: Dir,
    element: SailElement,
    use_canvas_faces: bool,
    alpha: u32,
) -> Vec<mod_api::PipelineQuad> {
    let face_mask = if use_canvas_faces {
        element.canvas_sail_faces
    } else {
        element.frame_faces
    };
    let origin = pos.map(f64::from);
    let mut quads = Vec::new();
    for face in 0..6 {
        if face_mask & (1 << face) == 0 {
            continue;
        }
        let corners = FACE_CORNERS[face].map(|selector| {
            let point = std::array::from_fn(|axis| {
                f64::from(element.bounds[axis + usize::from(selector[axis]) * 3])
            });
            let point = windmill::sail_model_point(facing, point).map(|value| value / 16.0);
            std::array::from_fn(|axis| {
                origin[axis] + 0.5 + (point[axis] - 0.5) * ghost::GHOST_SCALE
            })
        });
        let uv = std::array::from_fn(|index| {
            let corner = (index + usize::from(element.rotation[face])) % 4;
            [
                f32::from(element.uv[face][if corner < 2 { 0 } else { 2 }]) / 16.0,
                f32::from(element.uv[face][if corner == 0 || corner == 3 { 1 } else { 3 }]) / 16.0,
            ]
        });
        quads.push(mod_api::PipelineQuad::new(corners, uv, alpha));
    }
    quads
}

fn frame_quads(pos: Pos, facing: Dir, has_canvas: bool, alpha: u32) -> Vec<mod_api::PipelineQuad> {
    SAIL_FRAME_ELEMENTS
        .iter()
        .flat_map(|element| element_quads(pos, facing, *element, has_canvas, alpha))
        .collect()
}

pub(crate) fn submit_custom_geometry(
    host: &dyn mod_api::ClientHost,
    event: &mut mod_api::SubmitCustomGeometryEvent<'_>,
) {
    let (target, animation_tick) = {
        let shown = lock();
        let Some(target) = shown.target else {
            return;
        };
        (target, shown.animation)
    };
    if OBSCURED
        .get()
        .is_some_and(|test| test(host, f64::from(event.view.partial_tick)))
    {
        return;
    }
    let _ = event
        .draw
        .lines(&sail_arrows(target.pos, target.facing, false, |p| p));
    let millis = (event.view.game_time as f64 + f64::from(event.view.partial_tick)) * 50.0;
    let alpha =
        ghost::breathing_alpha(millis) * ghost::GHOST_ALPHA * ghost::current_alpha(animation_tick);
    let argb = ((alpha.clamp(0.0, 1.0) * 255.0) as u32) << 24 | 0x00FF_FFFF;
    let metadata = host.block_states();
    let state_for = |block: &str| {
        let state = host.block_state_id(block)?;
        state.with(&metadata, "facing", target.facing.name()).ok()
    };
    if let Some(state) = state_for(&preview_block_id(target.canvas_color)) {
        let preview = mod_api::BlockPreview::new(
            state,
            target.pos,
            ghost::GHOST_SCALE as f32,
            alpha.clamp(0.0, 1.0),
        );
        if event.draw.block_previews(&[preview]).is_ok() {
            return;
        }
    }
    let frame = mod_api::Identifier::parse(FRAME_PIPELINE).expect("static Create pipeline id");
    let Ok(frame_pipeline) = host.render_assets().render_pipeline(&frame) else {
        return;
    };
    let frame_quads = frame_quads(
        target.pos,
        target.facing,
        target.canvas_color.is_some(),
        argb,
    );
    let _ = event.draw.pipeline_quads(frame_pipeline, &frame_quads);

    if let Some(color) = target.canvas_color {
        let canvas = mod_api::Identifier::parse(&canvas_pipeline_id(color))
            .expect("static Create pipeline id");
        let Ok(canvas_pipeline) = host.render_assets().render_pipeline(&canvas) else {
            return;
        };
        let canvas_quads = element_quads(target.pos, target.facing, CANVAS_ELEMENT, true, argb);
        let _ = event.draw.pipeline_quads(canvas_pipeline, &canvas_quads);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normals_survive_rigid_rotation_and_only_symmetric_canvas_has_two_tips() {
        let world = |[x, y, z]: [f64; 3]| [5. - z, y - 3., x + 10.];
        for direction in Dir::ALL {
            for symmetric in [true, false] {
                let arrows = sail_arrows([0; 3], direction, symmetric, world);
                assert_eq!(arrows.len(), if symmetric { 10 } else { 5 });
                for (i, group) in arrows.chunks_exact(5).enumerate() {
                    let n = if i == 0 {
                        direction
                    } else {
                        direction.opposite()
                    };
                    let tip = world(n.normal().map(|v| 0.5 + f64::from(v) * 0.49));
                    assert!(group.iter().all(|line| line.to == tip && line.depth == mod_api::WorldDepth::Tested));
                    assert_eq!(
                        group[0].from,
                        world(n.normal().map(|v| 0.5 + f64::from(v) * 0.125))
                    );
                }
            }
        }
    }

    #[test]
    fn every_create_sail_color_selects_its_canvas_sprite() {
        for color in SAIL_COLORS {
            assert_eq!(canvas_color(&format!("create:{color}_sail")), Some(color));
            assert_eq!(
                canvas_pipeline_id(color),
                format!("create:sail_canvas_{color}_preview")
            );
        }
        assert_eq!(canvas_color(FRAME), None);
        assert_eq!(canvas_color("create:fake_sail"), None);
    }

    #[test]
    fn colored_sail_preview_uses_one_combined_model() {
        assert_eq!(preview_block_id(None), FRAME);
        assert_eq!(preview_block_id(Some("blue")), "create:blue_sail");
    }

    #[test]
    fn fallback_preview_keeps_create_face_selection_and_uvs() {
        let origin = [0, 0, 0];
        let frame = frame_quads(origin, Dir::Up, false, 0x80FF_FFFF);
        let sail_frame = frame_quads(origin, Dir::Up, true, 0x80FF_FFFF);
        let canvas = element_quads(origin, Dir::Up, CANVAS_ELEMENT, true, 0x80FF_FFFF);
        assert_eq!(frame.len(), 48);
        assert_eq!(sail_frame.len(), 32);
        assert_eq!(canvas.len(), 6);
        assert_eq!(
            canvas[0].uv,
            [[1.0, 1.0], [1.0, 0.0], [0.0, 0.0], [0.0, 1.0]]
        );
        assert_eq!(
            canvas[2].uv,
            [[1.0, 1.0 / 16.0], [1.0, 0.0], [0.0, 0.0], [0.0, 1.0 / 16.0]]
        );
        assert!(canvas.iter().all(|quad| quad.color == 0x80FF_FFFF));
    }
}
