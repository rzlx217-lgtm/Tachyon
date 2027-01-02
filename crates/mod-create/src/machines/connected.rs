//! The kinetic blocks of Create: Connected (`create_connected`), an add-on of its own beside
//! Create (`crate::connected` registers them when its package is installed; without it no block
//! here exists, and these hooks answer for nothing).
//!
//! The rules are `create_kinetics::rules::connected` and the constructors on
//! `create_kinetics::Kind`. The Inverted Clutch and Gearshift are `gearshift.rs`'s split shaft,
//! the Encased Chain Cogwheel is in `chain_drive.rs`, the value boxes in `value_box_blocks`.
//!
//! Known differences from the mod, for the README:
//! - Placement hooks can't read neighbours, so a block is placed with the player's direction and
//!   lined up with its neighbours right after.
//! - No smoke from a powered Brake or a breaking Shear Pin.
//! - A Crank Wheel may stand where the mod forbids a large cogwheel, and its items have no
//!   placement helpers.
//! - An uncoupled Freewheel or Centrifugal Clutch draws its output shaft still even while it is
//!   turned from that end.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::compat::{
    AnalogOutputEvent, BlockEntityEvent, BlockEntitySubmitEvent, BlockEntityTickEvent,
    BlockEntityTicksEvent, BlockEntityUpdateTagEvent, BlockStateId, Compound, EquipmentSlot, Flow,
    HasAnalogOutputEvent, Hooks, Host, LevelHost, PlaceBlockEvent, RightClickBlockEvent,
    StandaloneModelsEvent, StateForPlacementEvent, Tag, UseItemOnEvent,
};
use create_kinetics::generators::{CRANK_EXHAUSTION, CRANK_TICKS, crank_speed, preferred_shaft};
use create_kinetics::rules::connected::{self as rules, ClutchState, FACE_FLIPPED};
use create_kinetics::rules::gearshift::{Split, powered};
use create_kinetics::rules::vertical_gearbox;
use create_kinetics::{Axis, Dir, Kind, Node, Pos, face_sign, looking};

use super::encased::{self, neighbour_kind};
use super::gearshift::SplitShaft;
use crate::{kinetic, util};

pub const PARALLEL: &str = "create_connected:parallel_gearbox";
pub const SIX_WAY: &str = "create_connected:six_way_gearbox";
pub const BRASS: &str = "create_connected:brass_gearbox";
/// The items that place a gearbox on its side, with the block each places.
pub const VERTICAL: [(&str, &str); 3] = [
    ("create_connected:vertical_parallel_gearbox", PARALLEL),
    ("create_connected:vertical_six_way_gearbox", SIX_WAY),
    ("create_connected:vertical_brass_gearbox", BRASS),
];
pub const INVERTED_CLUTCH: &str = "create_connected:inverted_clutch";
pub const INVERTED_GEARSHIFT: &str = "create_connected:inverted_gearshift";
pub const FREEWHEEL: &str = "create_connected:freewheel_clutch";
pub const CENTRIFUGAL: &str = "create_connected:centrifugal_clutch";
pub const OVERSTRESS: &str = "create_connected:overstress_clutch";
pub const SHEAR_PIN: &str = "create_connected:shear_pin";
pub const BRAKE: &str = "create_connected:brake";
pub const CROSS: &str = "create_connected:cross_connector";
const ENCASED_CROSS: [(&str, &str); 2] = [
    (
        "create:andesite_casing",
        "create_connected:andesite_encased_cross_connector",
    ),
    (
        "create:brass_casing",
        "create_connected:brass_encased_cross_connector",
    ),
];
pub const CRANK_WHEEL: &str = "create_connected:crank_wheel";
pub const LARGE_CRANK_WHEEL: &str = "create_connected:large_crank_wheel";
pub const HANDLES: [(&str, &str); 2] = [
    (CRANK_WHEEL, "create_connected:block/crank_wheel/handle"),
    (
        LARGE_CRANK_WHEEL,
        "create_connected:block/large_crank_wheel/handle",
    ),
];

const SCROLL_VALUE: &str = "ScrollValue";
const DELAY: &str = "Delay";
const SHEAR: &str = "ShearIn";
const IN_USE: &str = "InUse";
const BACKWARDS: &str = "Backwards";
const CENTRE: [f32; 3] = [0.5; 3];

/// Set when the add-on registers (`crate::connected`): without it Create asks for none of its models.
pub static INSTALLED: AtomicBool = AtomicBool::new(false);

struct Connected;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Connected)
}

pub fn inverted_clutch() -> Box<dyn Hooks> {
    Box::new(SplitShaft::inverted(INVERTED_CLUTCH, Split::Clutch))
}

pub fn inverted_gearshift() -> Box<dyn Hooks> {
    Box::new(SplitShaft::inverted(INVERTED_GEARSHIFT, Split::Gearshift))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    Gearbox,
    OneWay,
    Overstress,
    ShearPin,
    Brake,
    Cross,
    CrankWheel { large: bool },
}

impl Block {
    fn of(id: &str) -> Option<Self> {
        Some(match id {
            PARALLEL | SIX_WAY | BRASS => Block::Gearbox,
            FREEWHEEL | CENTRIFUGAL => Block::OneWay,
            OVERSTRESS => Block::Overstress,
            SHEAR_PIN => Block::ShearPin,
            BRAKE => Block::Brake,
            CRANK_WHEEL => Block::CrankWheel { large: false },
            LARGE_CRANK_WHEEL => Block::CrankWheel { large: true },
            CROSS => Block::Cross,
            _ if ENCASED_CROSS.iter().any(|(_, block)| *block == id) => Block::Cross,
            _ => return None,
        })
    }
}

fn bool_name(on: bool) -> &'static str {
    if on { "true" } else { "false" }
}

fn set(host: &mut dyn Host, pos: Pos, key: &str, value: &str) {
    if host.block_property(pos, key).as_deref() != Some(value) {
        host.set_block_property(pos, key, value);
    }
}

fn scroll(nbt: &Compound, default: i32) -> i32 {
    if util::has(nbt, SCROLL_VALUE) {
        util::int(nbt, SCROLL_VALUE)
    } else {
        default
    }
}

impl Connected {
    /// The state changes a tick makes before the block reports to the network; `None` when the
    /// block broke.
    fn react(
        host: &mut dyn Host,
        pos: Pos,
        id: &str,
        block: Block,
        nbt: &mut Compound,
    ) -> Option<()> {
        let dimension = host.dimension();
        match block {
            Block::OneWay => {
                let (over, _) = kinetic::stress_at(host, pos);
                let speed = kinetic::networks().speed_at(dimension, pos).unwrap_or(0.0);
                let couples = if id == FREEWHEEL {
                    rules::freewheel_couples(speed, scroll(nbt, 0))
                } else {
                    rules::centrifugal_couples(speed, scroll(nbt, rules::DEFAULT_THRESHOLD))
                };
                let uncoupled = host.block_property(pos, "uncoupled").as_deref() == Some("true");
                let next = rules::next_uncoupled(uncoupled, couples, over);
                set(host, pos, "uncoupled", bool_name(next));
            }
            Block::Overstress => {
                let signal = powered(crate::signals::read(host, nbt, pos));
                set(host, pos, "powered", bool_name(signal));
                let state = host
                    .block_property(pos, "state")
                    .as_deref()
                    .and_then(ClutchState::from_name)
                    .unwrap_or_default();
                let left = util::int(nbt, DELAY);
                let (over, _) = kinetic::stress_at(host, pos);
                let (next, left_now) = rules::overstress_tick(
                    state,
                    left,
                    signal,
                    over,
                    scroll(nbt, rules::DEFAULT_DELAY),
                );
                set(host, pos, "state", next.name());
                if left_now != left {
                    nbt.insert(DELAY.into(), Tag::Int(left_now));
                }
            }
            Block::Brake => {
                let signal = powered(crate::signals::read(host, nbt, pos));
                set(host, pos, "powered", bool_name(signal));
            }
            Block::ShearPin => {
                let left = util::has(nbt, SHEAR).then(|| util::int(nbt, SHEAR));
                let (over, _) = kinetic::stress_at(host, pos);
                let roll = (util::random() % rules::SHEAR_TICKS as u64) as i32;
                let (next, breaks) = rules::shear_tick(left, over, roll);
                if breaks {
                    host.destroy_block(pos, None, false);
                    return None;
                }
                match next {
                    Some(next) => {
                        nbt.insert(SHEAR.into(), Tag::Int(next));
                    }
                    None if left.is_some() => {
                        util::remove(nbt, SHEAR);
                    }
                    None => {}
                }
            }
            _ => {}
        }
        Some(())
    }

    /// `HandCrankBlock.use`, for a Crank Wheel.
    fn turn(host: &mut dyn Host, pos: Pos) -> Flow {
        let Some(player) = host.acting_player() else {
            return Flow::Continue;
        };
        if player.game_mode == util::SPECTATOR {
            return Flow::Continue;
        }
        // Let the held wrench handle sneak-use before the crank can reverse.
        if player.sneaking
            && [EquipmentSlot::MainHand, EquipmentSlot::OffHand]
                .into_iter()
                .any(|slot| {
                    host.player_equipment(player.uuid, slot)
                        .is_some_and(|stack| &*stack.item == util::WRENCH)
                })
        {
            return Flow::Continue;
        }
        if !util::first_click(host, player.uuid, pos) {
            return Flow::Cancel;
        }
        let backwards = player.sneaking;
        host.change_mod_block_entity(pos, &mut |entity| {
            entity.nbt.insert(IN_USE.into(), Tag::Int(CRANK_TICKS));
            entity
                .nbt
                .insert(BACKWARDS.into(), Tag::Byte(i8::from(backwards)));
        });
        if player.game_mode != util::CREATIVE
            && let Some((level, saturation, exhaustion)) = host.player_food(player.uuid)
        {
            let exhaustion = (exhaustion + CRANK_EXHAUSTION).min(40.0);
            host.set_player_status(
                player.uuid,
                None,
                Some((level, saturation, exhaustion)),
                None,
            );
        }
        Flow::Cancel
    }
}

impl Hooks for Connected {
    fn standalone_models(&self, event: &mut StandaloneModelsEvent<'_>) {
        if INSTALLED.load(Ordering::Relaxed) {
            event
                .models
                .extend(HANDLES.iter().map(|(_, model)| (*model).to_owned()));
        }
    }

    fn block_entity(
        &self,
        _: &mut dyn Host,
        event: &mut BlockEntityEvent<'_>,
    ) -> Option<(String, Compound)> {
        Block::of(event.block).map(|_| (event.block.to_owned(), kinetic::new_entity()))
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if Block::of(event.block).is_some() {
            event.ticks = true;
        }
    }

    fn block_entity_tick(&self, host: &mut dyn Host, event: &mut BlockEntityTickEvent<'_>) {
        let id = event.entity.id.clone();
        let Some(block) = Block::of(&id) else {
            return;
        };
        let pos = event.pos;
        if Self::react(host, pos, &id, block, &mut event.entity.nbt).is_none() {
            return;
        }
        let Some(kind) = rules::kind(&id, |key| host.block_property(pos, key)) else {
            return;
        };
        let mut node = Node::passive(kind);
        match block {
            Block::Brake if host.block_property(pos, "powered").as_deref() == Some("true") => {
                node.impact = rules::BRAKE_STRESS;
            }
            Block::CrankWheel { .. } => {
                let Some(facing) = host
                    .block_property(pos, "facing")
                    .as_deref()
                    .and_then(Dir::from_name)
                else {
                    return;
                };
                let left = util::int(&event.entity.nbt, IN_USE);
                let backwards = util::int(&event.entity.nbt, BACKWARDS) != 0;
                node.generated = crank_speed(left, backwards, facing);
                node.capacity = rules::CRANK_WHEEL_CAPACITY;
                if let Some((volume, pitch)) =
                    create_kinetics::rules::sound_entries::crank_sound(left, util::game_time(host))
                {
                    util::create_sound_at(host, "cranking", pos, volume, pitch);
                }
                if left > 0 {
                    event.entity.nbt.insert(IN_USE.into(), Tag::Int(left - 1));
                }
            }
            _ => {}
        }
        if let Some((_, true)) = kinetic::tick(host, pos, event.entity, node) {
            host.block_entity_sync(pos);
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Block::of(&event.entity.id)?;
        Some(kinetic::update_tag(event.entity))
    }

    fn block_entity_submit(&self, host: &dyn Host, event: &mut BlockEntitySubmitEvent<'_>) {
        let Some(block) = Block::of(event.block) else {
            return;
        };
        let state = event.state;
        let property = |key: &str| host.block_state_property(state, key);
        let Some(kind) = rules::kind(event.block, property) else {
            return;
        };
        let rpm = kinetic::speed(event.entity);
        let pos = event.pos;
        let axis = property("axis").and_then(Axis::from_name);
        let facing = property("facing").and_then(Dir::from_name);
        match block {
            // The casing is the block's model; each face with a shaft turns at its share.
            Block::Gearbox => {
                for face in Dir::ALL.into_iter().filter(|face| kind.has_shaft(*face)) {
                    encased::draw_half(
                        host,
                        &mut *event.draw,
                        face,
                        rpm * face_sign(kind, face),
                        encased::shaft_phase(face.axis(), pos),
                    );
                }
            }
            Block::OneWay => {
                let Some(facing) = facing else {
                    return;
                };
                let uncoupled = property("uncoupled") == Some("true");
                for face in [facing, facing.opposite()] {
                    let speed = if uncoupled && face == facing {
                        0.0
                    } else {
                        rpm
                    };
                    encased::draw_half(
                        host,
                        &mut *event.draw,
                        face,
                        speed,
                        encased::shaft_phase(face.axis(), pos),
                    );
                }
            }
            Block::Overstress | Block::Brake => {
                let Some(axis) = axis else {
                    return;
                };
                encased::draw_shaft(host, &mut *event.draw, axis, pos, rpm);
            }
            Block::ShearPin => {
                let Some(axis) = axis else {
                    return;
                };
                let draw = &mut *event.draw;
                draw.spin(
                    axis.unit(),
                    CENTRE,
                    rpm * 0.3,
                    encased::shaft_phase(axis, pos),
                );
                host.draw_block(draw, SHEAR_PIN, &[("axis", axis.name())]);
                draw.still();
            }
            Block::Cross => return,
            Block::CrankWheel { .. } => {
                let (Some(facing), Some(&(id, handle))) =
                    (facing, HANDLES.iter().find(|(id, _)| *id == event.block))
                else {
                    return;
                };
                let draw = &mut *event.draw;
                draw.spin(facing.axis().unit(), CENTRE, rpm * 0.3, 0.0);
                host.draw_block(
                    draw,
                    id,
                    &[("facing", facing.name()), ("axis", facing.axis().name())],
                );
                draw.push();
                crate::draw::face_south(draw, facing.opposite());
                host.draw_model(draw, handle, 0xFF_FFFF);
                draw.pop();
                draw.still();
            }
        }
        event.draw.keep();
    }

    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockStateId>> {
        let context = event.context;
        let item: &str = &context.item;
        let with = |key, value| level.state_with_property(event.state, key, value).map(Some);
        let look = looking(context.yaw, context.pitch);
        if VERTICAL.iter().any(|(id, _)| *id == item) {
            let axis = vertical_gearbox::axis(None, looking(context.yaw, 0.0));
            return with("axis", axis.name());
        }
        match Block::of(item)? {
            // `RotatedPillarKineticBlock`: the gearboxes stand on the vertical axis.
            Block::Gearbox => None,
            Block::OneWay => {
                let facing = if context.sneaking {
                    look
                } else {
                    look.opposite()
                };
                with("facing", facing.name())
            }
            Block::CrankWheel { .. } => {
                let facing = util::dir(context.face);
                let state = level.state_with_property(event.state, "facing", facing.name())?;
                level
                    .state_with_property(state, "axis", facing.axis().name())
                    .map(Some)
            }
            Block::Overstress | Block::ShearPin | Block::Brake | Block::Cross => {
                with("axis", look.axis().name())
            }
        }
    }

    fn place_block(&self, host: &mut dyn Host, event: &mut PlaceBlockEvent<'_>) {
        let item = &*event.stack.item;
        let pos = event.pos;
        let Some(player) = host.acting_player() else {
            return;
        };
        if VERTICAL.iter().any(|(id, _)| *id == item) {
            let preferred =
                vertical_gearbox::preferred_axis(|side| neighbour_kind(host, pos, side));
            let axis = vertical_gearbox::axis(preferred, looking(player.yaw, 0.0));
            set(host, pos, "axis", axis.name());
            return;
        }
        let Some(block) = Block::of(item) else {
            return;
        };
        if player.sneaking {
            return;
        }
        match block {
            Block::OneWay => {
                if let Some(side) = preferred_shaft(|side| neighbour_kind(host, pos, side)) {
                    set(host, pos, "facing", side.opposite().name());
                }
            }
            Block::Overstress | Block::ShearPin | Block::Brake => {
                encased::align_axis(host, event, &[OVERSTRESS, SHEAR_PIN, BRAKE]);
            }
            // `CrossConnectorBlock.getStateForPlacement`: across the shaft beside it.
            Block::Cross => {
                let Some(side) = preferred_shaft(|side| neighbour_kind(host, pos, side)) else {
                    return;
                };
                let shaft = side.axis();
                let look = looking(player.yaw, player.pitch).axis();
                let axis = match (look == shaft, shaft) {
                    (false, _) => look,
                    (true, Axis::Y) => Axis::X,
                    (true, _) => Axis::Y,
                };
                set(host, pos, "axis", axis.name());
            }
            // `CrankWheelBlock.getPreferredFacing`: on the axis of the cogwheel beside it.
            Block::CrankWheel { .. } => {
                let mut axes = Dir::ALL.into_iter().filter_map(|side| {
                    let (axis, _) = neighbour_kind(host, pos, side)?.cog()?;
                    (axis != side.axis()).then_some(axis)
                });
                let Some(axis) = axes.next() else {
                    return;
                };
                if axes.any(|other| other != axis) {
                    return;
                }
                let look = looking(player.yaw, player.pitch);
                let facing = Dir::ALL
                    .into_iter()
                    .find(|d| d.axis() == axis && d.sign() == -look.sign());
                if let Some(facing) = facing {
                    set(host, pos, "facing", facing.name());
                    set(host, pos, "axis", axis.name());
                }
            }
            Block::Gearbox => {}
        }
    }

    fn right_click_block(&self, host: &mut dyn Host, event: &mut RightClickBlockEvent) -> Flow {
        match Block::of(&host.block(event.pos)) {
            Some(Block::CrankWheel { .. }) => Self::turn(host, event.pos),
            _ => Flow::Continue,
        }
    }

    fn use_item_on(&self, host: &mut dyn Host, event: &mut UseItemOnEvent<'_>) -> Flow {
        let item = &*event.stack.item;
        let pos = event.pos;
        let id = host.block(pos);
        let Some(block) = Block::of(&id) else {
            return Flow::Continue;
        };
        // `CrossConnectorBlock.useItemOn`: a casing encases it, and isn't used up.
        if id == CROSS
            && let Some(&(_, encased)) = ENCASED_CROSS.iter().find(|(casing, _)| *casing == item)
        {
            if host.acting_player().is_none_or(|player| player.sneaking) {
                return Flow::Continue;
            }
            let Some(axis) = host.block_property(pos, "axis") else {
                return Flow::Continue;
            };
            encased::switch_block(host, pos, encased, &[("axis", &axis)]);
            return Flow::Cancel;
        }
        if item != util::WRENCH {
            return Flow::Continue;
        }
        let Some(face) = Dir::from_normal(event.face) else {
            return Flow::Continue;
        };
        if block == Block::Cross
            && id != CROSS
            && host.acting_player().is_some_and(|player| player.sneaking)
        {
            // Back to the bare connector; the casing is lost.
            if let Some(axis) = host.block_property(pos, "axis") {
                encased::switch_block(host, pos, CROSS, &[("axis", &axis)]);
            }
            return Flow::Cancel;
        }
        util::wrench(host, pos, |host| match block {
            // `BrassGearboxBlock.onWrenched`: the face clicked turns the other way.
            _ if id == BRASS => {
                let axis = host
                    .block_property(pos, "axis")
                    .as_deref()
                    .and_then(Axis::from_name);
                if let Some(index) = axis.and_then(|axis| rules::brass_wrench(axis, face)) {
                    let key = FACE_FLIPPED[index];
                    let on = host.block_property(pos, key).as_deref() == Some("true");
                    host.set_block_property(pos, key, bool_name(!on));
                }
            }
            // `OverstressClutchBlock.onWrenched`: only couples it again.
            Block::Overstress => {
                if host.block_property(pos, "state").as_deref() == Some("uncoupled") {
                    host.set_block_property(pos, "state", "coupled");
                }
            }
            Block::OneWay | Block::CrankWheel { .. } => {
                let Some(facing) = host
                    .block_property(pos, "facing")
                    .as_deref()
                    .and_then(Dir::from_name)
                else {
                    return;
                };
                let next = facing.clockwise_about(face.axis());
                if next != facing {
                    host.set_block_property(pos, "facing", next.name());
                    if matches!(block, Block::CrankWheel { .. }) {
                        host.set_block_property(pos, "axis", next.axis().name());
                    }
                }
            }
            _ => encased::rotate_block(host, pos, face),
        })
    }

    /// The clutches that switch by themselves are read by comparators.
    fn has_analog_output(&self, level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        if coupled(level, event.state).is_some() {
            event.output = true;
        }
    }

    fn analog_output(&self, level: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        if let Some(coupled) = coupled(level, event.state) {
            event.output = if coupled { 15 } else { 0 };
        }
    }
}

/// Whether the clutch `state` is coupled, for the three that say so in a property of their own.
fn coupled(level: &dyn LevelHost, state: BlockStateId) -> Option<bool> {
    use crate::machines::diodes_signal::{boolean, choice};
    if let Some(uncoupled) = boolean(level, state, "uncoupled") {
        return Some(!uncoupled);
    }
    let found = choice(
        level,
        state,
        "state",
        &["coupled", "uncoupling", "uncoupled"],
    )?;
    Some(found != "uncoupled")
}
