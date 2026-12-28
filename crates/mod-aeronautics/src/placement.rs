//! Directional placement for optional imported blocks. The importer groups blocks
//! by their actual property domains, so a missing pack registers no concrete keys.
pub(crate) mod auger;

use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::{guide, interact, solid};
use aeronautics_physics::math::{quat_rotate_inv, v_dot, v_len, v_sub};
use create_kinetics::{
    Axis, Dir,
    rules::{cog_placement as ghost, deployer, funnel, windmill},
};
use mod_api::{
    BlockMetadata, BlockPart, BlockState, ClientHost, CrosshairTarget, EquipmentSlot,
    HostBlockStates, Identifier, InteractionResult, LevelHost, PipelineBlend, PipelineQuad,
    PipelineTexture, Registrar, RenderPipeline, RightClickBlockEvent, ServerHost,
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
    mod_create::register_sail_guide(sail_guide);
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
    r.block_part_tag("simulated:tachyon_placement/sail", Mount::Sail);
}

fn sail_normal(yaw: f32, pitch: f32) -> Dir {
    funnel::nearest_looking(yaw, pitch)[0]
}

pub(crate) fn destination(pos: [i32; 3], face: Dir, replaceable: bool) -> Option<[i32; 3]> {
    if replaceable {
        return Some(pos);
    }
    let mut dest = pos;
    let axis = face.axis().index();
    dest[axis] = dest[axis].checked_add(face.sign())?;
    Some(dest)
}

pub(crate) fn sail_color(item: &str) -> Option<&'static str> {
    let color = item
        .strip_prefix("simulated:")?
        .strip_suffix("_symmetric_sail")?;
    SAIL_COLORS.iter().copied().find(|known| *known == color)
}

fn axis_normal(axis: Axis) -> Dir {
    match axis {
        Axis::X => Dir::East,
        Axis::Y => Dir::Up,
        Axis::Z => Dir::South,
    }
}

/// The Create sail helper picks the nearest replaceable neighbour on the sail's own plane.
fn sail_row_target(
    axis: Axis,
    pos: [i32; 3],
    hit: [f64; 3],
    replaceable: &dyn Fn([i32; 3]) -> bool,
) -> Option<[i32; 3]> {
    let from_centre = [
        hit[0] - f64::from(pos[0]) - 0.5,
        hit[1] - f64::from(pos[1]) - 0.5,
        hit[2] - f64::from(pos[2]) - 0.5,
    ];
    windmill::row_offset(axis_normal(axis), pos, from_centre, replaceable).map(|(target, _)| target)
}

/// On a propeller bearing's front the canvas must span the rotation plane.
/// Side placements and deliberate sneak-placement retain the player's view.
fn bearing_axis(clicked: &str, facing: Dir, face: Dir, sneak: bool) -> Option<Axis> {
    (!sneak && aeronautics_physics::aero::propeller_bearing(clicked) && face == facing)
        .then_some(facing.axis())
}

fn directional_sail(item: &str) -> bool {
    item == windmill::FRAME
        || item
            .strip_prefix("create:")
            .and_then(|s| s.strip_suffix("_sail"))
            .is_some_and(|dye| SAIL_COLORS.contains(&dye))
}

/// Shared with the server. Directions, surface hit and view are in the
/// vessel's coordinate frame. Extending a row inherits its orientation.
#[allow(clippy::too_many_arguments)]
pub(crate) fn vessel_sail_target(
    item: &str,
    clicked: &str,
    facing: Dir,
    pos: [i32; 3],
    face: Dir,
    hit: [f64; 3],
    local_look: [f64; 3],
    sneak: bool,
    free: &dyn Fn([i32; 3]) -> bool,
) -> Option<([i32; 3], Dir)> {
    let symmetric = sail_color(item).is_some();
    if !symmetric && !directional_sail(item) {
        return None;
    }
    let extend = if symmetric {
        sail_color(clicked).is_some()
    } else {
        directional_sail(clicked)
    };
    if !sneak && extend {
        let normal = if symmetric {
            axis_normal(facing.axis())
        } else {
            facing
        };
        let rel = v_sub(hit, pos.map(|v| f64::from(v) + 0.5));
        return windmill::row_offset(normal, pos, rel, free);
    }
    let dest = destination(pos, face, false)?;
    if !free(dest) || !local_look.iter().all(|v| v.is_finite()) || v_len(local_look) < 1e-6 {
        return None;
    }
    let dot = |d: &Dir| v_dot(local_look, d.normal().map(f64::from));
    let nearest = Dir::ALL
        .into_iter()
        .min_by(|a, b| dot(b).total_cmp(&dot(a)))?;
    let normal = if symmetric {
        axis_normal(bearing_axis(clicked, facing, face, sneak).unwrap_or(nearest.axis()))
    } else {
        windmill::placement_facing(nearest)
    };
    // The moving grid permits only attachments to the rotating front.
    // A rear or misaligned preview would be refused by the placement action.
    if aeronautics_physics::aero::propeller_bearing(clicked)
        && (face != facing || normal.axis() != facing.axis())
    {
        return None;
    }
    Some((dest, normal))
}

struct VesselAim {
    vessel: solid::RenderVessel,
    hit: interact::VesselHit,
    rotor: Option<solid::RotorTransform>,
    look: [f64; 3],
    sneaking: bool,
    item: String,
}

fn vessel_aim(host: &dyn ClientHost, partial: f64) -> Option<VesselAim> {
    if !host.playing() || !solid::has_vessels_in(host.dimension()) {
        return None;
    }
    let player = host.local_player()?;
    let entity = player.entity();
    let item = host
        .living(entity)?
        .equipment(host, EquipmentSlot::MainHand)?
        .item()
        .id(host);
    if !directional_sail(&item) && sail_color(&item).is_none() {
        return None;
    }
    let vessels = solid::render_vessels(host.dimension(), partial);
    let (eye, look) = interact::client_eye_and_look(host, player, &vessels)?;
    let reach: f64 = if player.is_creative(host) == Some(true) {
        5.
    } else {
        4.5
    };
    let reach = match host.crosshair_target() {
        Some(CrosshairTarget::Block { hit, .. }) => reach.min(v_len(v_sub(hit.point, eye))),
        Some(CrosshairTarget::Entity { point, .. }) => reach.min(v_len(v_sub(point, eye))),
        _ => reach,
    };
    let (hit, rotor) = guide::aboard_at(&vessels, eye, look, reach, partial as f32)?;
    let vessel = vessels.into_iter().find(|v| v.id == hit.vessel_id)?;
    let look = quat_rotate_inv(vessel.orientation, look);
    Some(VesselAim {
        vessel,
        hit,
        rotor,
        look,
        sneaking: entity.is_shift_key_down(host).unwrap_or(false),
        item,
    })
}

/// The HUD and ghost both use the centre of the same transformed sail plane.
struct MovingSail {
    centre: [f64; 3],
    corners: [[f64; 3]; 4],
    canvas: bool,
}

fn moving_sail(aim: VesselAim) -> Option<MovingSail> {
    let VesselAim {
        vessel,
        hit,
        rotor,
        look,
        sneaking,
        item,
    } = aim;
    if hit.on_piston() {
        return None;
    }
    let block = vessel.blocks.get(hit.block_index)?;
    let facing = Dir::from_name(block.facing.as_str())?;
    let (pos, normal) = vessel_sail_target(
        &item,
        &hit.block_id,
        facing,
        hit.local,
        hit.face(facing),
        hit.local_point,
        solid::rotor_look(rotor, look),
        sneaking,
        &|pos| {
            !vessel.blocks.iter().any(|b| {
                b.local == pos
                    || (b.block_id == aeronautics_physics::docking::CONNECTOR
                        && b.shape.is_some()
                        && crate::server::dock::in_front(b.local, b.facing, pos))
            })
        },
    )?;
    let world = |p| {
        solid::to_world(
            vessel.position,
            vessel.orientation,
            vessel.center_of_mass,
            solid::rotor_point(rotor, p),
        )
    };
    let axis = normal.axis().index();
    let corner = |i: usize| {
        let mut p = pos.map(|v| f64::from(v) + 0.5);
        p[(axis + 1) % 3] += if i == 0 || i == 1 { -0.45 } else { 0.45 };
        p[(axis + 2) % 3] += if i == 0 || i == 3 { -0.45 } else { 0.45 };
        world(p)
    };
    Some(MovingSail {
        centre: world(pos.map(|v| f64::from(v) + 0.5)),
        corners: std::array::from_fn(corner),
        canvas: item != windmill::FRAME,
    })
}

fn sail_guide(host: &dyn ClientHost, partial: f64) -> Option<mod_create::SailGuide> {
    if let Some(aim) = vessel_aim(host, partial) {
        return Some(mod_create::SailGuide::Vessel(
            moving_sail(aim).map(|preview| preview.centre),
        ));
    }
    let shown = shown_sail();
    Some(mod_create::SailGuide::Ground {
        pos: shown.target?.pos,
        animation: shown.animation_tick,
    })
}

fn moving_sail_preview(aim: VesselAim, event: &mut SubmitCustomGeometryEvent<'_>) {
    let Some(MovingSail {
        corners, canvas, ..
    }) = moving_sail(aim)
    else {
        return;
    };
    let rim: [_; 4] = std::array::from_fn(|i| {
        mod_api::WorldLine::new(
            corners[i],
            corners[(i + 1) % 4],
            0xDDEEFFEE,
            1.5,
            WorldDepth::Tested,
        )
    });
    let _ = event.draw.lines(&rim);
    if canvas {
        let _ = event.draw.quads(&[mod_api::WorldQuad::new(
            corners,
            0x5879EAE9,
            WorldDepth::Tested,
        )]);
    }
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
        let uv_bounds = if is_canvas {
            [0.0, 0.0, 16.0, 16.0]
        } else {
            [0.0, 0.0, 16.0, 4.0]
        };
        // The model rotates only the up face's canvas UVs by 180 degrees.
        let uv_rotation = usize::from(face == 1) * 2;
        let corners = selectors.map(|selector| {
            let point = std::array::from_fn(|i| bounds[i + usize::from(selector[i]) * 3]);
            let point = sail_model_point(axis, point).map(|value| value / 16.0);
            std::array::from_fn(|i| origin[i] + 0.5 + (point[i] - 0.5) * ghost::GHOST_SCALE)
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
    let entity = host.camera_entity()?;
    let living = host.living(entity)?;
    let Some(CrosshairTarget::Block { pos, state, hit }) = host.crosshair_target() else {
        return None;
    };
    let clicked = [pos.x, pos.y, pos.z];
    let sneak = entity.is_shift_key_down(host).unwrap_or(false);
    let clicked_id = state.block().id(host);
    let helper_axis = if !sneak && sail_color(&clicked_id).is_some() {
        let metadata = host.block_states();
        Some(
            state
                .property(&metadata, "axis")
                .ok()
                .flatten()
                .and_then(Axis::from_name)?,
        )
    } else {
        None
    };
    let [yaw, pitch] = entity.rotation(host)?;
    let level = host.level(host.dimension())?;

    for slot in [EquipmentSlot::MainHand, EquipmentSlot::OffHand] {
        let Some(stack) = living.equipment(host, slot) else {
            continue;
        };
        let Some(color) = sail_color(&stack.item().id(host)) else {
            continue;
        };
        let target = if let Some(axis) = helper_axis {
            sail_row_target(axis, clicked, hit.point, &|candidate| {
                level
                    .block_state(host, candidate)
                    .and_then(|state| host.block_states().replaceable(state))
                    .unwrap_or(false)
            })
        } else {
            let face = Dir::from_normal(hit.face)?;
            let replaceable = host.block_states().replaceable(state)?;
            let target = destination(clicked, face, replaceable)?;
            (replaceable
                || level
                    .block_state(host, target)
                    .and_then(|state| host.block_states().replaceable(state))
                    .unwrap_or(false))
            .then_some(target)
        };
        if let Some(pos) = target {
            return Some(SailTarget {
                pos,
                axis: helper_axis
                    .or_else(|| {
                        let metadata = host.block_states();
                        let facing = state
                            .property(&metadata, "facing")
                            .ok()
                            .flatten()
                            .and_then(Dir::from_name)?;
                        bearing_axis(&clicked_id, facing, Dir::from_normal(hit.face)?, sneak)
                    })
                    .unwrap_or_else(|| sail_normal(yaw, pitch).axis()),
                color,
            });
        }
    }
    None
}

/// Handles Create's sail-row click on both sides, including its consume-on-failed-offset result.
pub(crate) fn right_click_sail_client(
    host: &dyn ClientHost,
    event: &mut RightClickBlockEvent<'_>,
) -> mod_api::Flow {
    let Some(stack) = event.click.stack else {
        return mod_api::Flow::Continue;
    };
    if sail_color(&stack.item().id(host)).is_none() {
        return mod_api::Flow::Continue;
    }
    let Some(entity) = host.camera_entity() else {
        return mod_api::Flow::Continue;
    };
    if entity.is_shift_key_down(host).unwrap_or(false) {
        return mod_api::Flow::Continue;
    }
    let Some(level) = host.level(host.dimension()) else {
        return mod_api::Flow::Continue;
    };
    let Some(state) = level.block_state(host, event.click.pos) else {
        return mod_api::Flow::Continue;
    };
    if sail_color(&state.block().id(host)).is_none() {
        return mod_api::Flow::Continue;
    }
    let metadata = host.block_states();
    if state
        .property(&metadata, "axis")
        .ok()
        .flatten()
        .and_then(Axis::from_name)
        .is_none()
    {
        return mod_api::Flow::Continue;
    }
    *event.cancellation_result = InteractionResult::Success;
    mod_api::Flow::Cancel
}

pub(crate) fn right_click_sail_server(
    host: &mut dyn ServerHost,
    event: &mut RightClickBlockEvent<'_>,
) -> mod_api::Flow {
    let click = event.click;
    let Some(stack) = click.stack else {
        return mod_api::Flow::Continue;
    };
    let item = stack.item().id(host);
    if sail_color(&item).is_none() {
        return mod_api::Flow::Continue;
    }
    let Some(player) = host.player(click.player) else {
        return mod_api::Flow::Continue;
    };
    if matches!(
        player.game_mode(&*host),
        Some(mod_api::GameMode::Adventure | mod_api::GameMode::Spectator)
    ) || player.is_secondary_use_active(&*host).unwrap_or(false)
    {
        return mod_api::Flow::Continue;
    }
    let Some(level) = host.level(host.dimension()) else {
        return mod_api::Flow::Continue;
    };
    let Some(clicked_state) = level.block_state(&*host, click.pos) else {
        return mod_api::Flow::Continue;
    };
    if sail_color(&clicked_state.block().id(&*host)).is_none() {
        return mod_api::Flow::Continue;
    }
    let metadata = host.block_states();
    let Some(axis) = clicked_state
        .property(&metadata, "axis")
        .ok()
        .flatten()
        .and_then(Axis::from_name)
    else {
        return mod_api::Flow::Continue;
    };
    let target = sail_row_target(axis, click.pos, click.hit.point, &|candidate| {
        level
            .block_state(&*host, candidate)
            .and_then(|state| host.block_states().replaceable(state))
            .unwrap_or(false)
    });

    *event.cancellation_result = InteractionResult::Success;
    if let Some(target) = target {
        let state = {
            let Some(default) = host.block_state_id(&item) else {
                return mod_api::Flow::Cancel;
            };
            let metadata = host.block_states();
            metadata
                .with(
                    mod_api::BlockStateRecord::from(&default),
                    "axis",
                    axis.name(),
                )
                .ok()
                .map(BlockState::from)
        };
        if let Some(state) = state
            && player.place_block(host, level, target, state, true).is_ok()
        {
            if let Some(sound) = host.block_states().sound(state) {
                let at = [
                    f64::from(target[0]) + 0.5,
                    f64::from(target[1]) + 0.5,
                    f64::from(target[2]) + 0.5,
                ];
                level.play_sound(
                    host,
                    &sound.place,
                    at,
                    mod_api::SoundSource::Blocks,
                    (sound.volume + 1.0) / 2.0,
                    sound.pitch * 0.8,
                );
            }
            if player.game_mode(&*host) != Some(mod_api::GameMode::Creative) {
                let slot = match click.hand {
                    mod_api::Hand::Main => EquipmentSlot::MainHand,
                    mod_api::Hand::Off => EquipmentSlot::OffHand,
                };
                if let Some(living) = host.living(player.entity()) {
                    let rest = living
                        .equipment(&*host, slot)
                        .and_then(|held| held.shrink(1));
                    let _ = living.set_equipment(host, slot, rest);
                }
            }
        }
    }
    mod_api::Flow::Cancel
}

pub(crate) fn client_tick(host: &dyn ClientHost) {
    let target = host.playing().then(|| find_sail_target(host)).flatten();
    let mut shown = shown_sail();
    shown.animation_tick = ghost::animation_step(shown.animation_tick, target.is_some());
    shown.target = target;
}

pub(crate) fn draw(host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
    if !host.playing() {
        return;
    }
    if let Some(aim) = vessel_aim(host, f64::from(event.view.partial_tick)) {
        return moving_sail_preview(aim, event);
    }
    let (target, animation_tick) = {
        let shown = shown_sail();
        let Some(target) = shown.target else {
            return;
        };
        (target, shown.animation_tick)
    };
    let side_id =
        Identifier::parse(&side_pipeline_id(target.color)).expect("static sail pipeline id");
    let canvas_id = Identifier::parse(SAIL_CANVAS_PIPELINE).expect("static sail pipeline id");
    let millis = (event.view.game_time as f64 + f64::from(event.view.partial_tick)) * 50.0;
    let alpha =
        ghost::breathing_alpha(millis) * ghost::GHOST_ALPHA * ghost::current_alpha(animation_tick);
    let argb = ((alpha.clamp(0.0, 1.0) * 255.0) as u32) << 24 | 0x00FF_FFFF;
    let (side_quads, canvas_quads) = sail_preview_quads(target.pos, target.axis, argb);
    if let Ok(pipeline) = host.render_assets().render_pipeline(&side_id) {
        let _ = event.draw.pipeline_quads(pipeline, &side_quads);
    }
    if let Ok(pipeline) = host.render_assets().render_pipeline(&canvas_id) {
        let _ = event.draw.pipeline_quads(pipeline, &canvas_quads);
    }
}

// Simulated first tries to connect the axle to a neighbouring shaft. Without
// a preference the player looks along the shaft and the left port is on the left.
fn gearshift_placement(
    look: Dir,
    horizontal: Dir,
    sneak: bool,
    preferred: Option<Axis>,
) -> (Dir, bool) {
    if !sneak && let Some(axis) = preferred.filter(|a| *a != look.axis()) {
        return (
            look,
            create_kinetics::rules::gauges::rotation_axis(look, true) == axis,
        );
    }
    let front = if look.axis() == Axis::Y {
        horizontal
    } else {
        look
    };
    let left = front.clockwise_about(Axis::Y).opposite();
    let first = create_kinetics::rules::gauges::rotation_axis(left, true) == look.axis();
    (if sneak { left.opposite() } else { left }, first)
}

fn nearby_block(
    level: &dyn LevelHost,
    pos: [i32; 3],
    side: Dir,
) -> Option<create_kinetics::rules::contraption::State> {
    let at = destination(pos, side, false)?;
    let text = level.state_string(level.block_state(at)?)?;
    Some(create_kinetics::rules::contraption::State::parse(&text))
}

fn nearby_axle(level: &dyn LevelHost, pos: [i32; 3]) -> Option<Axis> {
    preferred_axis(|side| nearby_block(level, pos, side))
}

pub(crate) fn preferred_axis(
    mut neighbour: impl FnMut(Dir) -> Option<create_kinetics::rules::contraption::State>,
) -> Option<Axis> {
    create_kinetics::generators::preferred_shaft(|side| shaft_kind(&neighbour(side)?))
        .map(Dir::axis)
}

/// Portable engines expose one horizontal shaft, pointing toward an available
/// neighbour. Sneaking bypasses alignment and reverses the player's heading.
pub(crate) fn engine_facing(
    yaw: f32,
    sneaking: bool,
    mut neighbour: impl FnMut(Dir) -> Option<create_kinetics::rules::contraption::State>,
) -> Dir {
    let look = deployer::horizontal_direction(yaw);
    if sneaking {
        return look.opposite();
    }
    create_kinetics::generators::preferred_shaft(|side| {
        if side.axis() == Axis::Y {
            return None;
        }
        shaft_kind(&neighbour(side)?)
    })
    .unwrap_or(look)
}

fn shaft_kind(block: &create_kinetics::rules::contraption::State) -> Option<create_kinetics::Kind> {
    use create_kinetics::state;
    if block.name.starts_with("minecraft:") {
        return None;
    }
    if crate::server::portable_engine::handles(&block.name) {
        return Some(create_kinetics::Kind::Motor(block.dir("facing")?));
    }
    if auger::is_auger(&block.name) || block.name == crate::server::analog::BLOCK {
        return Some(create_kinetics::Kind::Shaft(Axis::from_name(
            block.get("axis")?,
        )?));
    }
    if block.name == crate::server::gearshift::BLOCK {
        return Some(create_kinetics::rules::gearshift::directional(
            block.dir("facing")?,
            block.flag("axis_along_first"),
            (block.flag("left_powered"), block.flag("right_powered")),
        ));
    }
    state::kind(&block.name, |key| block.get(key), &state::Entity::default())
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
            Self::Facing
                if matches!(
                    id,
                    aeronautics_physics::docking::CONNECTOR | crate::server::magnet::BLOCK
                ) =>
            {
                let look = funnel::nearest_looking(yaw, pitch)[0];
                set("facing", orient(look.opposite()).name());
            }
            Self::Facing => set("facing", orient(face).name()),
            Self::HorizontalAxis => {
                let axis = if face.axis() == Axis::Y {
                    horizontal.axis()
                } else {
                    face.axis()
                };
                set("axis", axis.name());
                if id == "aeronautics:smart_propeller" {
                    let side = face.axis() != Axis::Y;
                    set("side", if side { "true" } else { "false" });
                    let negative = if side {
                        orient(face).sign() < 0
                    } else {
                        ceiling
                    };
                    set("ceiling", if negative { "true" } else { "false" });
                }
            }
            Self::DirectionalAxis if crate::rope::holder(id) => {
                set("facing", face.name());
                set(
                    "axis_along_first",
                    if horizontal.axis() == Axis::X {
                        "false"
                    } else {
                        "true"
                    },
                );
            }
            Self::DirectionalAxis => {
                let (dir, first) =
                    deployer::placement(funnel::nearest_looking(yaw, pitch)[0], horizontal, sneak);
                set("facing", dir.name());
                set("axis_along_first", if first { "true" } else { "false" });
            }
            Self::Horizontal
                if matches!(id, "simulated:optical_sensor" | "simulated:laser_sensor") =>
            {
                // Both eyes follow the look vector, even when placed against a side.
                // The vertical models use opposite rolls around the lens axis.
                let eye = orient(funnel::nearest_looking(yaw, pitch)[0].opposite());
                let (target, facing) = match eye {
                    Dir::Up | Dir::Down => {
                        let facing = if id == "simulated:optical_sensor" {
                            horizontal.opposite()
                        } else {
                            horizontal
                        };
                        (if eye == Dir::Up { "ceiling" } else { "floor" }, facing)
                    }
                    _ => ("wall", eye),
                };
                set("target", target);
                set("facing", facing.name());
                set("powered", "false");
            }
            // DiodeBlock has its input toward the player, even on a wall.
            Self::Horizontal if crate::server::inductor::timed(id) => {
                set("facing", horizontal.opposite().name());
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
        if auger::is_auger(id) {
            return Some(auger::place(level, state, ctx, face));
        }
        if id == crate::server::analog::BLOCK {
            return Some(auger::place_pillar(level, state, ctx, face));
        }
        if crate::server::portable_engine::handles(id) {
            let pos = [ctx.pos.x, ctx.pos.y, ctx.pos.z];
            let dir = engine_facing(ctx.yaw, ctx.sneaking, |side| nearby_block(level, pos, side));
            return Some(level.state_with_property(state, "facing", dir.name()));
        }
        if id == crate::server::gearshift::BLOCK {
            let preferred = (!ctx.sneaking)
                .then(|| nearby_axle(level, [ctx.pos.x, ctx.pos.y, ctx.pos.z]))
                .flatten();
            let (dir, first) = gearshift_placement(
                funnel::nearest_looking(ctx.yaw, ctx.pitch)[0],
                deployer::horizontal_direction(ctx.yaw),
                ctx.sneaking,
                preferred,
            );
            state = level.state_with_property(state, "facing", dir.name())?;
            return Some(level.state_with_property(
                state,
                "axis_along_first",
                if first { "true" } else { "false" },
            ));
        }
        if matches!(self, Self::Sail)
            && let Some(clicked) = level.block_state([ctx.hit_pos.x, ctx.hit_pos.y, ctx.hit_pos.z])
            && let Some(clicked_id) = level.state_block(clicked)
            && aeronautics_physics::aero::propeller_bearing(clicked_id)
            && let Some(text) = level.state_string(clicked)
            && let Some(facing) = create_kinetics::rules::contraption::State::parse(&text)
                .get("facing")
                .and_then(Dir::from_name)
            && let Some(axis) = bearing_axis(clicked_id, facing, face, ctx.sneaking)
        {
            return Some(level.state_with_property(state, "axis", axis.name()));
        }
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

    fn update_shape(
        &self,
        level: &mut dyn mod_api::LevelTicksHost,
        event: &mut mod_api::UpdateShapeEvent,
    ) -> Option<BlockState> {
        if !matches!(self, Self::Axis) || !auger::is_auger(level.state_block(event.state)?) {
            return None;
        }
        auger::update(level, event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn portable_engines_follow_a_horizontal_axle_or_the_players_heading() {
        use create_kinetics::rules::contraption::State;
        let axles = |side| match side {
            Dir::Up => Some(State::parse("create:shaft[axis=y]")),
            Dir::East => Some(State::parse("simulated:analog_transmission[axis=x]")),
            _ => None,
        };
        for (yaw, look) in [
            (0., Dir::South),
            (90., Dir::West),
            (180., Dir::North),
            (270., Dir::East),
        ] {
            assert_eq!(engine_facing(yaw, false, |_| None), look);
            assert_eq!(engine_facing(yaw, false, axles), Dir::East);
            assert_eq!(
                engine_facing(yaw, true, |_| panic!(
                    "sneak placement must not inspect neighbours"
                )),
                look.opposite()
            );
            assert_eq!(
                engine_facing(yaw, false, |side| {
                    if side == Dir::South {
                        Some(State::parse("simulated:auger_shaft[axis=z]"))
                    } else {
                        axles(side)
                    }
                }),
                look
            );
        }
    }

    #[test]
    fn gearshift_aligns_to_a_perpendicular_shaft_unless_sneaking() {
        use create_kinetics::rules::gauges::rotation_axis;
        for horizontal in [Dir::North, Dir::West, Dir::South, Dir::East] {
            for look in [horizontal, Dir::Up, Dir::Down] {
                let (face, first) = gearshift_placement(look, horizontal, false, None);
                assert_eq!(face.clockwise_about(Axis::Y), horizontal);
                assert_eq!(rotation_axis(face, first), look.axis());
                for axle in Axis::ALL {
                    let preferred = gearshift_placement(look, horizontal, false, Some(axle));
                    assert_eq!(rotation_axis(preferred.0, preferred.1), axle);
                    assert_eq!(preferred.0, if axle == look.axis() { face } else { look });
                    assert_eq!(
                        gearshift_placement(look, horizontal, true, Some(axle)),
                        (face.opposite(), first)
                    );
                }
            }
        }
    }

    #[test]
    fn docking_connector_and_magnet_face_the_player_unless_sneaking() {
        for id in [
            aeronautics_physics::docking::CONNECTOR,
            crate::server::magnet::BLOCK,
        ] {
            for (pitch, sneak, expected) in [
                (0., false, "north"),
                (0., true, "south"),
                (85., false, "up"),
                (-85., false, "down"),
            ] {
                let mut facing = String::new();
                Mount::Facing.properties(id, Dir::West, 0., pitch, false, sneak, |k, v| {
                    if k == "facing" {
                        facing = v.to_owned();
                    }
                });
                assert_eq!(facing, expected);
            }
        }
    }

    #[test]
    fn rope_holders_mount_to_the_clicked_face_and_use_horizontal_yaw_for_the_axle() {
        for id in [crate::rope::WINCH, crate::rope::CONNECTOR] {
            let wall = placed(Mount::DirectionalAxis, id, Dir::West, 0., true);
            assert_eq!(wall["facing"], "west");
            assert_eq!(wall["axis_along_first"], "true");
            let ceiling = placed(Mount::DirectionalAxis, id, Dir::Down, 90., false);
            assert_eq!(ceiling["facing"], "down");
            assert_eq!(ceiling["axis_along_first"], "false");
        }
    }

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
    fn onboard_sail_uses_local_view_or_inherits_the_row_and_checks_clearance() {
        let symmetric = "simulated:white_symmetric_sail";
        for item in [windmill::WHITE_SAIL, windmill::FRAME, symmetric] {
            for d in Dir::ALL {
                let target = |clicked: &str, sneak, avail| {
                    vessel_sail_target(
                        item,
                        clicked,
                        Dir::North,
                        [0; 3],
                        Dir::Up,
                        [0.95, 0.5, 0.5],
                        d.normal().map(f64::from),
                        sneak,
                        &|_| avail,
                    )
                };
                let n = if item == symmetric {
                    axis_normal(d.axis())
                } else {
                    d.opposite()
                };
                assert_eq!(target("minecraft:stone", false, true), Some(([0, 1, 0], n)));
                assert_eq!(target(item, true, true), Some(([0, 1, 0], n)));
                let row = if item == symmetric {
                    Dir::South
                } else {
                    Dir::North
                };
                assert_eq!(target(item, false, true), Some(([1, 0, 0], row)));
                assert_eq!(target(item, false, false), None);
                assert_eq!(target("minecraft:stone", false, false), None);
            }
        }
    }

    #[test]
    fn moving_sail_guide_matches_the_rendered_plane_between_ticks_on_a_banked_ship() {
        use aeronautics_physics::{BlockCell, Facing, math::quat_rotate, quat_from_euler};
        use std::sync::Arc;
        let item = "simulated:white_symmetric_sail";
        let blocks = crate::net::render_blocks_from(&[
            BlockCell::new([0; 3], "aeronautics:propeller_bearing", Facing::Up),
            BlockCell::new([0, 1, 0], item, Facing::Up),
            BlockCell::new([1, 1, 0], item, Facing::Up),
        ]);
        let vessel = solid::RenderVessel {
            id: 7,
            position: [4., 65., 15.],
            orientation: quat_from_euler(0.22, 0.14, -0.5),
            center_of_mass: [0.5; 3],
            drives: Arc::new(vec![crate::net::DriveReading {
                rpm: 600.,
                ..Default::default()
            }]),
            name: Arc::from(""),
            engine_rpm: 0.,
            burner_heat: 0,
            propeller_angle: 0.,
            wheel_visuals: vec![],
            cannons: Default::default(),
            blocks: Arc::new(blocks),
        };
        let world = |p| {
            solid::to_world(
                vessel.position,
                vessel.orientation,
                vessel.center_of_mass,
                p,
            )
        };
        // A quarter turn at half a tick moves the outer blade from +X to -Z.
        let eye = world([0.5, 3., -0.88]);
        let look = quat_rotate(vessel.orientation, [0., -1., 0.]);
        let cast =
            |partial| guide::aboard_at(std::slice::from_ref(&vessel), eye, look, 4., partial);
        assert!(cast(0.).is_none());
        let (hit, rotor) = cast(0.5).unwrap();
        assert_eq!(hit.local, [1, 1, 0]);
        let expected = world([0.5, 1.5, -1.5]);
        let preview = moving_sail(VesselAim {
            vessel,
            hit,
            rotor,
            look: [0., -1., 0.],
            sneaking: false,
            item: item.into(),
        })
        .unwrap();
        assert!(v_len(v_sub(preview.centre, expected)) < 1e-6);
        for k in 0..3 {
            let centre = preview.corners.iter().map(|p| p[k]).sum::<f64>() / 4.;
            assert!((centre - preview.centre[k]).abs() < 1e-8);
        }
    }

    #[test]
    fn first_symmetric_sail_tracks_the_bearing_axis_even_on_a_glancing_hit() {
        for bearing in [
            "aeronautics:propeller_bearing",
            "aeronautics:gyroscopic_propeller_bearing",
        ] {
            for facing in Dir::ALL {
                let look = if facing.axis() == Axis::Y {
                    Dir::East
                } else {
                    Dir::Up
                };
                let target = |sneak| {
                    vessel_sail_target(
                        "simulated:white_symmetric_sail",
                        bearing,
                        facing,
                        [0; 3],
                        facing,
                        [0.5; 3],
                        look.normal().map(f64::from),
                        sneak,
                        &|_| true,
                    )
                };
                assert_eq!(
                    target(false),
                    Some((facing.normal(), axis_normal(facing.axis())))
                );
                assert_eq!(target(true), None);
                assert_eq!(
                    bearing_axis(bearing, facing, facing.opposite(), false),
                    None
                );
            }
        }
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
    fn inductor_input_faces_the_player_regardless_of_support_or_sneaking() {
        for (yaw, back) in [
            (0., "north"),
            (90., "east"),
            (180., "south"),
            (-90., "west"),
        ] {
            for face in Dir::ALL {
                for sneak in [true, false] {
                    let state = placed(
                        Mount::Horizontal,
                        crate::server::inductor::BLOCK,
                        face,
                        yaw,
                        sneak,
                    );
                    assert_eq!(state["facing"], back);
                }
            }
        }
    }

    #[test]
    fn sensors_target_the_view_and_keep_their_vertical_roll_when_reversed() {
        for (yaw, forward) in [
            (0., Dir::South),
            (90., Dir::West),
            (180., Dir::North),
            (-90., Dir::East),
        ] {
            for (id, roll) in [
                ("simulated:optical_sensor", forward.opposite()),
                ("simulated:laser_sensor", forward),
            ] {
                for sneak in [false, true] {
                    let wall = placed(Mount::Horizontal, id, Dir::East, yaw, sneak);
                    assert_eq!(
                        wall["facing"],
                        if sneak { forward } else { forward.opposite() }.name()
                    );
                    assert_eq!(wall["target"], "wall");
                    assert_eq!(wall["powered"], "false");
                    for pitch in [-80., 80.] {
                        let mut props = BTreeMap::new();
                        Mount::Horizontal.properties(
                            id,
                            Dir::West,
                            yaw,
                            pitch,
                            false,
                            sneak,
                            |k, v| {
                                props.insert(k.to_owned(), v.to_owned());
                            },
                        );
                        assert_eq!(props["facing"], roll.name());
                        assert_eq!(
                            props["target"],
                            if (pitch > 0.) ^ sneak {
                                "ceiling"
                            } else {
                                "floor"
                            }
                        );
                    }
                }
            }
        }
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
    fn side_propeller_follows_face_even_on_the_upper_half_and_sneak_reverses_it() {
        for face in [Dir::North, Dir::South, Dir::East, Dir::West] {
            for sneak in [true, false] {
                for upper in [true, false] {
                    let mut props = BTreeMap::new();
                    Mount::HorizontalAxis.properties(
                        "aeronautics:smart_propeller",
                        face,
                        0.,
                        0.,
                        upper,
                        sneak,
                        |k, v| {
                            props.insert(k.to_owned(), v.to_owned());
                        },
                    );
                    assert_eq!(props["side"], "true");
                    assert_eq!(props["axis"], face.axis().name());
                    assert_eq!(props["ceiling"], ((face.sign() < 0) ^ sneak).to_string());
                }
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
