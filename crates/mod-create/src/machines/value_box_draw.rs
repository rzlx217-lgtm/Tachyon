//! What a player sees of value boxes (`ValueBox`, `ValueBoxRenderer`, `ScrollValueRenderer`, `FilteringRenderer`,
//! `ValueSettingsClient.render`): the filter item on its slot (always), and, while a block with boxes is looked at,
//! each box's content (its number, its option's name, its filter's amount), an outline on the box the crosshair is
//! on, and the label and hint at the bottom of the screen. The positions and what a box holds are the rules in
//! `create_kinetics::rules::value_box*`; this only reads the client's world and draws.
//!
//! Known differences from Create, for the README:
//! - Frames and filter checks are generated in the box pose. Options use their translated names.
//! - The filter item is drawn with the box's own pose as Create's renderer does (`ValueBoxRenderer`); the glint of an
//!   enchanted item is frozen and the hover fade of the hint is a plain on and off.

use crate::compat::{
    BlockEntitySubmitEvent, DisplayContext, Hooks, Host, HudEvent, ItemStack, NativeScreenKind,
    Text, WorldPrimitivesEvent,
};
use create_kinetics::rules::value_box::{self as geo, Pose, Props, Vec3};
use create_kinetics::rules::value_box_blocks::{self as table, BoxDef, Kind};
use create_kinetics::rules::value_box_board::{self as board, Behaviour, Values};
use create_kinetics::{Axis, Dir, Pos};

use super::value_box::{self as vb, Hit};

struct Draw;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Draw)
}

/// The block the crosshair is on, with where.
#[derive(Clone, Debug)]
pub struct Looked {
    pub pos: Pos,
    pub block: String,
    pub hit: Hit,
}

/// `mc.hitResult` of a block with value boxes, with the face and point worked out as the server does.
pub fn looked_at(host: &dyn Host) -> Option<Looked> {
    let client = host.client_state()?;
    if client.screen != NativeScreenKind::Playing {
        return None;
    }
    let hit = host.raycast(vb::REACH as f32)?;
    if !table::has_boxes(&hit.block)
        || (hit.block == table::swivel::BLOCK
            && host
                .equipment(crate::compat::EquipmentSlot::MainHand)
                .is_some_and(|stack| &*stack.item == crate::util::WRENCH))
    {
        return None;
    }
    let pos = [hit.block_x, hit.block_y, hit.block_z];
    let eye = client.eye_position?;
    let look = geo::view_vector(f64::from(client.yaw), f64::from(client.pitch));
    let at = [
        hit.x - f64::from(pos[0]),
        hit.y - f64::from(pos[1]),
        hit.z - f64::from(pos[2]),
    ];
    let guess = geo::nearest_face(at).normal();
    let hit_side = vb::hit_of(host, eye, look, pos, guess)?;
    Some(Looked {
        pos,
        block: hit.block,
        hit: hit_side,
    })
}

/// One box of the looked-at block as it is drawn.
pub struct Shown {
    pub def: &'static BoxDef,
    pub pose: Pose,
    /// The crosshair is on it.
    pub hovered: bool,
    pub values: Values,
    pub filter: Option<ItemStack>,
    /// `FilteringBehaviour.isCountVisible`.
    pub counts: bool,
}

/// All active panels of the looked-at block. Only the ray hit may own input.
pub fn shown(host: &dyn Host, looked: &Looked) -> Vec<Shown> {
    vb::with_props(host, looked.pos, &looked.block, |p, nbt| {
        // A fresh chunk can arrive before its first entity update. Only kinetic and angle
        // slots have a known safe default. Filters need the actual inventory.
        let empty = crate::compat::Compound::new();
        let mut out = Vec::new();
        for def in table::boxes(&looked.block) {
            if !(def.active)(p) {
                continue;
            }
            for side in def.slot.faces(p, looked.hit.side) {
                let Some(pose) = def.slot.pose(p, side) else {
                    continue;
                };
                let data = nbt.or_else(|| {
                    matches!(
                        def.behaviour(),
                        Some(Behaviour::Kinetic { .. } | Behaviour::Angle)
                    )
                    .then_some(&empty)
                });
                let Some(values) = vb::read_values(host, p, data, def, side) else {
                    continue;
                };
                out.push(Shown {
                    def,
                    pose,
                    hovered: side == looked.hit.side
                        && def.slot.test_hit(p, side, looked.hit.local),
                    counts: vb::takes_board(def, p, &values),
                    filter: nbt
                        .filter(|_| def.is_filter())
                        .and_then(|tag| vb::filter_item(tag, def, side)),
                    values,
                });
            }
        }
        out
    })
}

/// A language key in the player's language (the key itself where the package lacks it, as Minecraft shows it).
pub(super) fn say(host: &dyn Host, key: &str) -> String {
    host.translate(key)
        .unwrap_or_else(|| super::goggles::lang(host).translate(key, &[]))
}

// --- the world --------------------------------------------------------------------------------------------

const WHITE: u32 = 0xFF_FFFFFF;
const TEXT: u32 = 0xFF_EDEDED;

/// The matrix applied by `ValueBox.render` before a `TextValueBox` draws its contents. This is
/// Create's `getFontScale()` and the text box's centring/scaling, expressed as a few values so
/// rendering stays on the block entity pose stack instead of a camera-facing world label.
#[derive(Clone, Copy, Debug, PartialEq)]
struct TextValueLayout {
    number_scale: f32,
    at: [f32; 2],
}

fn text_value_layout(width: f32) -> TextValueLayout {
    let width = width.max(1.0);
    let mut number_scale = 9.0 / width;
    let single_digit = width < 10.0;
    if single_digit {
        number_scale *= 0.5;
    }
    let vertical_margin = (width - 9.0) * 0.5;
    TextValueLayout {
        number_scale,
        at: [
            if single_digit { width * 0.5 } else { 0.0 },
            if single_digit {
                -vertical_margin
            } else {
                vertical_margin
            },
        ],
    }
}

fn apply_pose(draw: &mut crate::compat::BlockEntityDraw, pose: &Pose) {
    draw.translate(pose.offset.map(|value| value as f32));
    for (axis, degrees) in &pose.rotations {
        let vector = match axis {
            Axis::X => [1.0, 0.0, 0.0],
            Axis::Y => [0.0, 1.0, 0.0],
            Axis::Z => [0.0, 0.0, 1.0],
        };
        draw.rotate_about(vector, *degrees as f32, [0.0; 3]);
    }
    draw.scale([pose.scale as f32; 3]);
}

// Text is measured in 1/64th of a slot. The motor casing rises above the
// default five-pixel text plane, and the empty filter's count can coincide
// exactly with the checkerboard. Keep both just in front of the frame base.
fn text_depth(slot: geo::Slot, depth: f32) -> f32 {
    depth.max(slot.frame_lift() as f32 * 64. + 0.5)
}

/// `ValueBox.TextValueBox.renderContents`, used by the Creative Motor and speed controller. The
/// API's block-entity text is in font pixels, so the same pose transforms as Create's 8x outline
/// are retained while its `fontScale`, three-times size and number centring are applied.
fn draw_value_text(
    host: &dyn Host,
    event: &mut BlockEntitySubmitEvent<'_>,
    item: &Shown,
    text: &str,
    tint: u32,
    outlined: bool,
) {
    if text.is_empty() {
        return;
    }
    let width = host.text_width(text);
    let layout = text_value_layout(width);
    let component = Text::literal(text.to_owned());
    event.draw.push();
    apply_pose(event.draw, &item.pose);
    event.draw.scale([-1.0 / 64.0; 3]);
    event.draw.scale([3.0, 3.0, 1.0]);
    event
        .draw
        .translate([-4.0, -3.75, text_depth(item.def.slot, 5.)]);
    event.draw.scale([layout.number_scale; 3]);
    event.draw.translate([layout.at[0], layout.at[1], 0.0]);
    host.draw_text(
        event.draw,
        &component,
        [0.0, 0.0],
        tint,
        true,
        if outlined { 0xFF333333 } else { 0 },
    );
    event.draw.pop();
}

/// `ValueBox.ItemValueBox.renderContents`, the amount shown beside a filter item. The item
/// itself continues to use `ValueBoxRenderer.renderItemIntoValueBox` below.
fn draw_filter_count(
    host: &dyn Host,
    event: &mut BlockEntitySubmitEvent<'_>,
    item: &Shown,
    label: &str,
) {
    if label.is_empty() {
        return;
    }
    let stack = item.filter.as_ref();
    let block_item = stack.is_some_and(|stack| host.default_state(&stack.item).is_some());
    let is_filter = stack.is_some_and(|stack| super::filter::is_filter_item(&stack.item));
    let is_empty = stack.is_none_or(ItemStack::is_empty);
    let mut layout = filter_count_layout(
        host.text_width(label),
        label,
        is_filter,
        is_empty,
        block_item,
    );
    layout.translate[2] = text_depth(item.def.slot, layout.translate[2]);
    let component = Text::literal(label.to_owned());

    event.draw.push();
    apply_pose(event.draw, &item.pose);
    event.draw.scale([-1.0 / 64.0; 3]);
    event.draw.translate(layout.translate);
    event.draw.scale([layout.scale; 3]);
    host.draw_text(
        event.draw,
        &component,
        [0.0, 0.0],
        layout.tint,
        true,
        0xFF333333,
    );
    event.draw.pop();
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct FilterCountLayout {
    translate: [f32; 3],
    scale: f32,
    tint: u32,
}

/// `ItemValueBox.renderContents` layout, including the count beside an empty filter slot.
fn filter_count_layout(
    width: f32,
    label: &str,
    is_filter: bool,
    is_empty: bool,
    block_item: bool,
) -> FilterCountLayout {
    let mut translate = [17.5 - width, -5.0, 7.0];
    let mut scale = 1.5;
    if is_filter {
        translate[0] -= 5.0;
        translate[1] += 8.0;
    } else if is_empty {
        translate[0] -= 15.0;
        translate[1] -= 1.0;
        translate[2] -= 2.75;
        scale = 1.65;
    } else {
        translate[0] -= 7.0;
        translate[1] += 10.0;
        if block_item {
            translate[2] += 10.25;
        }
    }
    if label == "*" {
        translate[0] -= 1.0;
        translate[1] += 3.0;
    }
    FilterCountLayout {
        translate,
        scale,
        tint: if is_filter { WHITE } else { TEXT },
    }
}

/// The same bevel surrounds terrain slots and moving sublevel panels.
/// Each ring shares its edge with the next one, so translucent faces never
/// overlap. Depth testing hides the far side of the block.
pub fn value_frame(
    pose: &Pose,
    slot: geo::Slot,
    hovered: bool,
    filter: bool,
    world: impl Fn(Vec3) -> Vec3,
) -> Vec<mod_api::WorldQuad> {
    let mut quads = Vec::with_capacity(if hovered && filter { 48 } else { 16 });
    let mut face = |points: [Vec3; 4], argb| {
        quads.push(mod_api::WorldQuad::new(
            points.map(&world),
            argb,
            mod_api::WorldDepth::Tested,
        ));
    };
    let lift = slot.frame_lift();
    let color = if hovered {
        [0xFF5D361F, 0xFFFFEEAB, 0xFFB67632, 0xFFEDB858, 0xFF704324]
    } else {
        [0xAD412C1D, 0xD8D9BC79, 0xBF8E6337, 0xBEB38648, 0xBE503626]
    };
    // The roller has two boxes only six voxels apart. Match its smaller
    // testHit radius so their borders and highlights never cross each other.
    let span = if matches!(slot, geo::Slot::Roller { .. }) {
        2. / 3.
    } else {
        1.
    };
    let rings = [
        pose.corners(0.5 * span, lift),
        pose.corners(0.5 * span, lift + 0.032),
        pose.corners(0.466 * span, lift + 0.062),
        pose.corners(0.432 * span, lift + 0.062),
        pose.corners(0.403 * span, lift),
    ];
    for (band, pair) in rings.windows(2).enumerate() {
        let [outer, inner] = pair else { unreachable!() };
        for i in 0..4 {
            let j = (i + 1) % 4;
            let tint = match band {
                0 => color[0],
                1 if i == 1 || i == 2 => color[1],
                1 => color[2],
                2 => color[3],
                _ => color[4],
            };
            face([outer[i], outer[j], inner[j], inner[i]], tint);
        }
    }
    if hovered && filter {
        let at = |x: i32, y: i32| {
            pose.apply([
                (x - 4) as f64 * 0.1 * span,
                (y - 4) as f64 * 0.1 * span,
                -lift,
            ])
        };
        for y in 0..8 {
            for x in (y % 2..8).step_by(2) {
                face(
                    [at(x, y), at(x + 1, y), at(x + 1, y + 1), at(x, y + 1)],
                    0x70FFF4C1,
                );
            }
        }
    }
    quads
}

impl Hooks for Draw {
    /// `ScrollValueRenderer.tick` and `FilteringRenderer.tick`: the box outlines of the block looked at.
    fn world_primitives(&self, host: &dyn Host, event: &mut WorldPrimitivesEvent<'_>) {
        if !host.window() || host.sneaking() {
            return;
        }
        let Some(looked) = looked_at(host) else {
            return;
        };
        let origin = [
            f64::from(looked.pos[0]),
            f64::from(looked.pos[1]),
            f64::from(looked.pos[2]),
        ];
        for item in shown(host, &looked) {
            // ValueBox and ItemValueBox contents are drawn in block_entity_submit below. Keeping
            // them out of this world-primitive pass avoids a second, camera-facing copy.
            event.primitives.quads.extend(value_frame(
                &item.pose,
                item.def.slot,
                item.hovered,
                item.def.is_filter(),
                |p| std::array::from_fn(|i| p[i] + origin[i]),
            ));
        }
    }

    /// `ValueSettingsClient.render`: the label of the box looked at and what to do with it.
    fn hud(&self, host: &mut dyn Host, event: &mut HudEvent<'_>) {
        if !host.window() || host.sneaking() {
            return;
        }
        let Some(client) = host.client_state() else {
            return;
        };
        if client.screen != NativeScreenKind::Playing || client.gui_hidden {
            return;
        }
        let Some(looked) = looked_at(&*host) else {
            return;
        };
        let Some(item) = shown(&*host, &looked).into_iter().find(|item| item.hovered) else {
            return;
        };
        let mut lines = vec![say(&*host, item.def.label())];
        if matches!(item.def.behaviour(), Some(Behaviour::Kinetic { .. })) {
            lines[0].push_str(&format!("  {} RPM", item.values.scroll));
        }
        // These Simulated parts use their own render paths. Keep the setting visible here.
        if matches!(item.def.slot, geo::Slot::Swivel | geo::Slot::Torsion)
            && let Some(behaviour) = item.def.behaviour()
        {
            lines.push(board::format(
                behaviour,
                item.values.max_stack,
                board::settings_of(behaviour, &item.values),
                &|key| say(host, key),
            ));
        }
        match item.def.kind {
            Kind::Value { .. } if item.def.slot == geo::Slot::Swivel => {
                lines.push(say(host, "tachyon_aeronautics.swivel.edit"));
            }
            Kind::Value { .. } => lines.push(say(&*host, "create.gui.value_settings.hold_to_edit")),
            Kind::Filter { .. } => {
                let tip = if item.filter.is_none() {
                    "create.logistics.filter.click_to_set"
                } else {
                    "create.logistics.filter.click_to_replace"
                };
                lines.push(say(&*host, tip));
                if item.counts {
                    lines.push(say(&*host, "create.logistics.filter.hold_to_set_amount"));
                }
            }
        }
        let (w, h) = (client.gui_size[0], client.gui_size[1]);
        let mut y = h - 75.0 - lines.len() as f32 * 12.0;
        for (i, line) in lines.iter().enumerate() {
            let width = host.text_width(line);
            let rgb = if i == 0 { 0xFB_DC7D } else { 0xFF_FFFF };
            host.text(event.batch, line, [(w - width) / 2.0, y], rgb, true);
            y += 12.0;
        }
    }

    /// `FilteringRenderer.renderOnBlockEntity`: the filter item on its slot, drawn with the slot's own pose.
    fn block_entity_submit(&self, host: &dyn Host, event: &mut BlockEntitySubmitEvent<'_>) {
        let defs = table::boxes(event.block);
        if defs.is_empty() {
            return;
        }
        let nbt = &event.entity.nbt;

        // `ScrollValueRenderer.tick` only puts Create's value box on the block under the
        // crosshair. Draw its contents in the block's own pose, just as `ValueBox.render` does.
        if !host.sneaking() {
            if let Some(looked) = looked_at(host)
                .filter(|looked| looked.pos == event.pos && looked.block == event.block)
            {
                for item in shown(host, &looked) {
                    match item.def.kind {
                        Kind::Value { behaviour, .. } => {
                            let (text, color) = match behaviour {
                                Behaviour::Angle => (
                                    board::format(
                                        behaviour,
                                        item.values.max_stack,
                                        board::settings_of(behaviour, &item.values),
                                        &|key| say(host, key),
                                    ),
                                    0xEDEDED,
                                ),
                                Behaviour::Options { options } => {
                                    let key = options
                                        .get(item.values.scroll.max(0) as usize)
                                        .copied()
                                        .unwrap_or("");
                                    (
                                        say(host, key),
                                        item.def.slot.override_color().unwrap_or(0xEDEDED),
                                    )
                                }
                                _ => (
                                    board::box_text(behaviour, &item.values),
                                    item.def.slot.override_color().unwrap_or(0xEDEDED),
                                ),
                            };
                            draw_value_text(
                                host,
                                event,
                                &item,
                                &text,
                                color,
                                item.def.slot.override_color().is_none(),
                            );
                        }
                        Kind::Filter { .. } => {
                            let label = board::count_label(item.counts, &item.values);
                            draw_filter_count(host, event, &item, &label);
                        }
                    }
                }
            }
        }

        if !defs.iter().any(BoxDef::is_filter) {
            return;
        }
        let mut drawn = false;
        for def in defs.iter().filter(|def| def.is_filter()) {
            let sides: &[Dir] = if def.slot.sided() {
                &Dir::ALL
            } else {
                &[Dir::Up]
            };
            for &side in sides {
                let Some(stack) = vb::filter_item(nbt, def, side) else {
                    continue;
                };
                let pose = vb::with_state_nbt(
                    host,
                    event.state,
                    event.pos,
                    event.block,
                    Some(nbt),
                    |p: &Props| {
                        if (def.active)(p) && def.slot.exists(p, side) {
                            def.slot.pose(p, side)
                        } else {
                            None
                        }
                    },
                );
                let Some(pose) = pose else {
                    continue;
                };
                if !drawn {
                    // Over the block's own drawing, which stays as it was.
                    event.draw.still();
                    drawn = true;
                }
                draw_filter(host, event, &pose, &stack);
            }
        }
    }
}

/// `ValueBoxRenderer.renderItemIntoValueBox`: the box's pose, then the item at a flat item's half size (a block item
/// at the box's size) nudged to the front for the few thin blocks Create names.
fn draw_filter(
    host: &dyn Host,
    event: &mut BlockEntitySubmitEvent<'_>,
    pose: &Pose,
    stack: &ItemStack,
) {
    let block_item = host.default_state(&stack.item).is_some();
    let scale = (if block_item { 1.0 } else { 0.5 }) + 1.0 / 64.0;
    let nudge = if nudged(&stack.item) { -0.1 } else { 0.0 };
    let z = (if block_item { 0.0 } else { -0.15 }) + nudge;
    let draw = &mut *event.draw;
    draw.push();
    draw.translate([
        pose.offset[0] as f32,
        pose.offset[1] as f32,
        pose.offset[2] as f32,
    ]);
    for (axis, degrees) in &pose.rotations {
        let vector = match axis {
            Axis::X => [1.0, 0.0, 0.0],
            Axis::Y => [0.0, 1.0, 0.0],
            Axis::Z => [0.0, 0.0, 1.0],
        };
        draw.rotate_about(vector, *degrees as f32, [0.0; 3]);
    }
    draw.scale([pose.scale as f32; 3]);
    draw.scale([scale as f32; 3]);
    draw.translate([0.0, 0.0, z as f32]);
    host.draw_item(draw, stack, DisplayContext::Fixed, None, 0);
    draw.pop();
}

/// `ValueBoxRenderer.customZOffset`: the block items Create pulls a tenth forward (shafts, fences, buttons, end rods).
fn nudged(item: &str) -> bool {
    let name = item.strip_prefix("minecraft:").unwrap_or(item);
    item == "create:shaft"
        || item == "create:powered_shaft"
        || name.ends_with("_fence")
        || name.ends_with("_button")
        || name == "end_rod"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motor_numbers_and_empty_filter_counts_clear_the_panel_on_every_valid_face() {
        for facing in Dir::ALL {
            let get = |key: &str| (key == "facing").then(|| facing.name().to_owned());
            let p = Props::new("create:creative_motor", &get);
            for (slot, depth) in [(geo::Slot::Motor, 5.), (geo::Slot::SmartChute, 4.25)] {
                for side in slot.faces(&p, facing) {
                    let pose = slot.pose(&p, side).unwrap();
                    let base = pose.front(slot.frame_lift());
                    let text = pose.front(f64::from(text_depth(slot, depth)) / 64.);
                    let normal = side.normal().map(f64::from);
                    let lift: f64 = (0..3).map(|i| (text[i] - base[i]) * normal[i]).sum();
                    assert!(lift > 0. && lift < pose.scale * 0.062);
                }
            }
        }
        assert_eq!(text_depth(geo::Slot::SmartChute, 17.25), 17.25);
    }

    #[test]
    fn roller_bevel_and_filter_highlight_stay_on_their_own_half_of_the_top_face() {
        for facing in [Dir::East, Dir::West, Dir::South, Dir::North] {
            let get = |key: &str| (key == "facing").then(|| facing.name().to_owned());
            let props = Props::new("create:mechanical_roller", &get);
            let cross = if facing.axis() == Axis::X { 2 } else { 0 };
            for def in table::boxes(props.block) {
                let pose = def.slot.pose(&props, Dir::Up).unwrap();
                let side = pose.offset[cross] - 0.5;
                let quads = value_frame(&pose, def.slot, true, def.is_filter(), |p| p);
                assert!(
                    quads
                        .iter()
                        .flat_map(|q| q.corners)
                        .all(|p| (p[cross] - 0.5) * side > 0.)
                );
            }
        }
    }

    #[test]
    fn bevel_has_depth_and_the_checker_only_appears_on_the_targeted_filter() {
        let pose = Pose {
            offset: [0.; 3],
            rotations: vec![],
            scale: 0.5,
        };
        for (hovered, filter, count) in [(false, true, 16), (true, false, 16), (true, true, 48)] {
            let faces = value_frame(&pose, geo::Slot::Motor, hovered, filter, |p| p);
            assert_eq!(faces.len(), count);
            assert_ne!(faces[0].corners[0][2], faces[0].corners[3][2]);
            assert_eq!(faces[0].corners[3], faces[4].corners[0]);
            assert!(faces.iter().all(|q| q.depth == mod_api::WorldDepth::Tested));
        }
    }

    #[test]
    fn text_value_layout_matches_create_number_scaling_and_single_digit_alignment() {
        assert_eq!(
            text_value_layout(5.0),
            TextValueLayout {
                number_scale: 0.9,
                at: [2.5, 2.0]
            }
        );
        assert_eq!(
            text_value_layout(10.0),
            TextValueLayout {
                number_scale: 0.9,
                at: [0.0, 0.5]
            }
        );
        assert_eq!(
            text_value_layout(18.0),
            TextValueLayout {
                number_scale: 0.5,
                at: [0.0, 4.5]
            }
        );
    }

    #[test]
    fn the_thin_blocks_are_nudged() {
        assert!(nudged("create:shaft"));
        assert!(nudged("minecraft:oak_fence"));
        assert!(nudged("minecraft:stone_button"));
        assert!(nudged("minecraft:end_rod"));
        assert!(!nudged("minecraft:stone"));
    }

    #[test]
    fn empty_filter_slots_still_place_their_count_label() {
        assert_eq!(
            filter_count_layout(7.0, "*", false, true, false),
            FilterCountLayout {
                translate: [-5.5, -3.0, 4.25],
                scale: 1.65,
                tint: TEXT,
            }
        );
    }
}
