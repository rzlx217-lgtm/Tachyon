//! An open pipe end in the world (`OpenEndedPipe`): what stands at it, and what a pump's transfer
//! does there. The rules are `create_kinetics::rules::open_pipe`; the pump finds the ends
//! (`rules/pump.rs`), and keeps each end's bucket in its own block entity (Create keeps them in the
//! pipe's).
//!
//! Known differences from Create: see `rules/open_pipe.rs`. Also, the fluids of other mods have no
//! block here that a pipe draws up again, so they are spilled once and stay.

use std::collections::BTreeMap;

use crate::compat::{Compound, Host, Tag};
use create_kinetics::Dir;
use create_kinetics::rules::contraption::{State, replaceable};
use create_kinetics::rules::open_pipe::{self as rules, Change, Reply, Space, Tank, Vessel};
use create_kinetics::rules::pump::{Cell, Endpoint, Faces};

use crate::util;

type Pos = [i32; 3];

/// The buckets of a pump's open ends, by the space and the face the pipe ends on.
pub type Ends = BTreeMap<(Pos, u8), Tank>;

/// The pump's block entity key for [`Ends`].
const ENDS: &str = "OpenEnds";
/// `SoundSource.BLOCKS`.
const BLOCKS: usize = 4;

/// The fluid a block of this name is the liquid of.
fn liquid(name: &str) -> bool {
    matches!(
        name,
        "minecraft:water" | "minecraft:lava" | "create:honey" | "create:chocolate"
    )
}

/// Water plants that give way: water stands where they do.
fn in_water(name: &str) -> bool {
    matches!(
        name,
        "minecraft:seagrass" | "minecraft:tall_seagrass" | "minecraft:bubble_column"
    )
}

fn beside(pos: Pos, dir: Dir) -> Pos {
    let n = dir.normal();
    [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]]
}

/// The source of `fluid` in the block at `pos`, its own or the water it holds.
fn has_source(host: &dyn Host, pos: Pos, fluid: &str) -> bool {
    let name = host.block(pos);
    if name == fluid {
        return host.block_property(pos, "level").as_deref() == Some("0");
    }
    fluid == rules::WATER
        && (in_water(&name) || host.block_property(pos, "waterlogged").as_deref() == Some("true"))
}

fn renews(host: &dyn Host, pos: Pos, fluid: &str) -> bool {
    let sides = [Dir::North, Dir::South, Dir::West, Dir::East]
        .map(|dir| has_source(host, beside(pos, dir), fluid));
    let below = beside(pos, Dir::Down);
    let held_up =
        has_source(host, below, fluid) || rules::face_full(&host.block_collision(below), Dir::Up);
    rules::renews(fluid, sides, held_up)
}

/// What stands at `pos`.
fn space(host: &dyn Host, pos: Pos) -> Space {
    if !host.chunk_is_loaded(host.dimension(), [pos[0] >> 4, pos[2] >> 4]) {
        return Space::Closed;
    }
    let name = host.block(pos);
    let property = |key: &str| host.block_property(pos, key);
    match name.as_str() {
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" => return Space::Free,
        "minecraft:cauldron" => return Space::Vessel(None),
        "minecraft:lava_cauldron" => return Space::Vessel(Some(Vessel::LavaCauldron)),
        "minecraft:water_cauldron" => {
            let full = property("level").as_deref() == Some("3");
            return Space::Vessel(full.then_some(Vessel::WaterCauldron));
        }
        _ => {}
    }
    if let Some(honey) = property("honey_level") {
        return Space::Vessel((honey == "5").then_some(Vessel::Hive));
    }
    if liquid(&name) {
        let source = property("level").as_deref() == Some("0");
        let renews = source && renews(host, pos, &name);
        return Space::Liquid {
            fluid: name,
            source,
            renews,
        };
    }
    if in_water(&name) {
        return Space::Liquid {
            renews: renews(host, pos, rules::WATER),
            fluid: rules::WATER.to_owned(),
            source: true,
        };
    }
    if let Some(logged) = property("waterlogged") {
        return Space::Waterlogged(logged == "true");
    }
    if replaceable(&State::new(&name)) {
        Space::Free
    } else {
        Space::Closed
    }
}

/// `FluidPropagator.isOpenEnd` for a block that is no pipe and holds no tanks: the faces a pipe
/// may end in it on.
pub fn classify(host: &dyn Host, pos: Pos) -> Cell {
    match space(host, pos) {
        Space::Closed => Cell::Nothing,
        // `BlockHelper.hasBlockSolidSide`: leaves have no solid side, whatever their shape.
        Space::Waterlogged(_) if !host.block(pos).ends_with("_leaves") => {
            let boxes = host.block_collision(pos);
            let open: Vec<Dir> = Dir::ALL
                .into_iter()
                .filter(|face| !rules::face_full(&boxes, *face))
                .collect();
            Cell::Open(Faces::of(&open))
        }
        _ => Cell::Open(Faces::ALL),
    }
}

fn key(end: &Endpoint) -> (Pos, u8) {
    (end.handler, end.face as u8)
}

/// What the end gives now and how much.
pub fn contents(host: &dyn Host, ends: &Ends, end: &Endpoint) -> Option<(String, i32)> {
    let tank = ends.get(&key(end)).cloned().unwrap_or_default();
    rules::contents(&space(host, end.handler), &tank)
}

/// Takes up to `amount` from the end: what is left in its bucket, or else the source there.
pub fn draw(
    host: &mut dyn Host,
    ends: &mut Ends,
    end: &Endpoint,
    amount: i32,
) -> Option<(String, i32)> {
    let there = space(&*host, end.handler);
    let tank = ends.entry(key(end)).or_default();
    let taken = rules::draw(&there, tank, amount);
    tidy(ends, end);
    let (fluid, taken, change) = taken?;
    if let Some(change) = change {
        apply(host, end.handler, change);
    }
    Some((fluid, taken))
}

/// Puts back what was drawn and no tank took.
pub fn put_back(ends: &mut Ends, end: &Endpoint, fluid: &str, amount: i32) {
    let tank = ends.entry(key(end)).or_default();
    if tank.is_empty() {
        *tank = Tank {
            fluid: fluid.to_owned(),
            amount: 0,
        };
    }
    tank.amount += amount;
}

/// How much of `fluid` the end takes now. Fluids that meet there turn to stone, and take nothing.
pub fn room(host: &mut dyn Host, ends: &Ends, end: &Endpoint, fluid: &str) -> i32 {
    let has_block = host.default_state(fluid).is_some();
    match rules::reply(&space(&*host, end.handler), fluid, has_block) {
        Reply::Takes => ends
            .get(&key(end))
            .map_or(rules::CAPACITY, |tank| rules::room(tank, fluid)),
        Reply::Refuses => 0,
        Reply::Reacts(stone) => {
            apply(host, end.handler, Change::Becomes(stone));
            0
        }
    }
}

/// Spills `amount` of `fluid` out of the end; answers what it didn't take.
pub fn pour(host: &mut dyn Host, ends: &mut Ends, end: &Endpoint, fluid: &str, amount: i32) -> i32 {
    let has_block = host.default_state(fluid).is_some();
    let ultra_warm = host.dimension() == "minecraft:the_nether";
    let there = space(&*host, end.handler);
    let tank = ends.entry(key(end)).or_default();
    let (taken, change) = rules::pour(&there, tank, fluid, amount, has_block, ultra_warm);
    tidy(ends, end);
    if let Some(change) = change {
        apply(host, end.handler, change);
    }
    amount - taken
}

fn tidy(ends: &mut Ends, end: &Endpoint) {
    if ends.get(&key(end)).is_some_and(Tank::is_empty) {
        ends.remove(&key(end));
    }
}

fn apply(host: &mut dyn Host, pos: Pos, change: Change) {
    let dimension = host.dimension();
    // `Level.setBlock(.., 3)`: neighbours hear of it, so what flows starts flowing.
    let place = |host: &mut dyn Host, block: &str| {
        if let Some(state) = host.default_state(block) {
            host.set_block(dimension, pos, state, 3);
        }
    };
    match change {
        Change::Drained(fluid) => {
            if host.block(pos) != fluid {
                place(host, &fluid);
            }
            host.set_block_property(pos, "level", rules::DRAINED_LEVEL);
        }
        Change::Unwaterlog => {
            host.set_block_property(pos, "waterlogged", "false");
        }
        Change::Waterlog => {
            host.set_block_property(pos, "waterlogged", "true");
        }
        Change::Source(fluid) => place(host, &fluid),
        Change::EmptyHive => {
            host.set_block_property(pos, "honey_level", "0");
        }
        Change::Becomes(block) => place(host, block),
        Change::Evaporates => {
            host.play_sound(
                "minecraft:block.fire.extinguish",
                util::centre(pos),
                BLOCKS,
                0.5,
                2.6,
            );
        }
    }
}

/// The pump's saved ends.
pub fn read(nbt: &Compound) -> Ends {
    let Some(Tag::List(saved)) = util::get(nbt, ENDS) else {
        return Ends::new();
    };
    saved
        .iter()
        .filter_map(|tag| {
            let Tag::Compound(end) = tag else { return None };
            let Some(Tag::String(fluid)) = util::get(end, "id") else {
                return None;
            };
            let tank = Tank {
                fluid: fluid.to_string_lossy(),
                amount: util::int(end, "amount").min(rules::CAPACITY),
            };
            let at = ["X", "Y", "Z"].map(|axis| util::int(end, axis));
            let face = u8::try_from(util::int(end, "Face")).ok()?;
            (!tank.is_empty() && face < 6).then_some(((at, face), tank))
        })
        .collect()
}

pub fn write(nbt: &mut Compound, ends: &Ends) {
    if ends.is_empty() {
        nbt.remove(&ENDS.into());
        return;
    }
    let saved = ends
        .iter()
        .map(|((at, face), tank)| {
            let mut end = Compound::new();
            for (axis, value) in ["X", "Y", "Z"].into_iter().zip(at) {
                end.insert(axis.into(), Tag::Int(*value));
            }
            end.insert("Face".into(), Tag::Int(i32::from(*face)));
            end.insert("id".into(), Tag::String(tank.fluid.as_str().into()));
            end.insert("amount".into(), Tag::Int(tank.amount));
            Tag::Compound(end)
        })
        .collect();
    nbt.insert(ENDS.into(), Tag::List(saved));
}
