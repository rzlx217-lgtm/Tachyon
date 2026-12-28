//! A portable engine has one fuel slot and a burn timer. Both forms share the
//! same tick rules. Only the local kinetic network owns the shaft on a vessel.
use super::{CargoBlock, CreateState, Text, error, sublevel};
use create_kinetics::{Dir, Kind, Node, belt::DYE_COLORS, generators};
use mod_api::{
    BlockEntityPart, BlockPart, Compound, DataMap, ItemStack, ModContainer, ServerHost, Tag,
};

pub(super) const CREATIVE_CAKE: &str = "create:creative_blaze_cake";
// The imported `simulated` package owns its namespace. Native declarations
// must belong to this runtime, including the ID shared with LAN clients.
const ENGINES_FED: &str = "tachyon_aeronautics:portable_engines_fed";
const INFINITE: i32 = 20 * 3600 * 24 * 30;

pub(crate) fn handles(id: &str) -> bool {
    id.strip_prefix("simulated:")
        .and_then(|name| name.strip_suffix("_portable_engine"))
        .is_some_and(|dye| DYE_COLORS.contains(&dye))
}

pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    r.register_custom_stat(ENGINES_FED)
        .expect("portable engine stat");
    let blocks = DYE_COLORS.map(|dye| format!("simulated:{dye}_portable_engine"));
    let ids = blocks.each_ref().map(String::as_str);
    let kind = r.block_entity_type("portable_engine").blocks(&ids).build();
    crate::fx::engine::register(ids.map(|id| r.block_key(id)));
    for id in ids {
        let key = r.block_key(id);
        r.block_container(
            &key,
            ModContainer {
                slots: 1,
                faces: std::array::from_fn(|_| vec![0]),
                inputs: vec![0],
                outputs: vec![0],
                menu: None,
            },
        );
    }
    r.block_entity_part(&kind, Engine).expect("portable engine");
}

// NeoForgeSimItemService looks up the smelting duration independently of
// Create's superheat flag. A positive burner value alone cannot fuel an engine.
struct FuelMap(&'static str);
const SMELTING: FuelMap = FuelMap("neoforge:furnace_fuels");
const SUPERHEAT: FuelMap = FuelMap("create:superheated_blaze_burner_fuels");

impl DataMap for FuelMap {
    type Entry = mod_api::ItemKey;
    type Value = i32;
    fn id(&self) -> &str {
        self.0
    }
    fn decode(&self, value: &Tag) -> Option<i32> {
        let Tag::Compound(data) = value else {
            return None;
        };
        match data.get(&"burn_time".into())? {
            Tag::Int(ticks) if *ticks >= 0 => Some(*ticks),
            _ => None,
        }
    }
}

pub(crate) fn fuel_maps(event: &mut mod_api::DataMapTypesEvent<'_>) {
    for ty in [SMELTING.ty(), SUPERHEAT.ty()] {
        if !event.types.contains(&ty) {
            event.types.push(ty);
        }
    }
}

pub(crate) fn fuel_defaults(event: &mut mod_api::DataPackFilesEvent<'_>) {
    // Mod contributions are below world packs, including remove/replace on reload.
    event.files.push((
        "data_maps/create:item/superheated_blaze_burner_fuels".into(),
        br#"{"values":{"create:blaze_cake":{"burn_time":3200}}}"#.to_vec(),
    ));
    event.files.push((
        "data_maps/neoforge:item/furnace_fuels".into(),
        br##"{"values":{"#aeronautics:envelope":{"burn_time":100}}}"##.to_vec(),
    ));
}

pub(super) fn fuel_time(host: &dyn ServerHost, stack: &ItemStack) -> i32 {
    let item = stack.item();
    item.data(host, &SMELTING)
        .ok()
        .flatten()
        .or_else(|| host.item_burn_time(item))
        .unwrap_or_default()
        .max(0)
}

/// The gauge covers the burning item and every item still queued in the slot.
/// It reaches strength 15 at 2800 ticks, well before infinite fuel.
pub(super) fn comparator(host: &dyn ServerHost, data: &Compound, slot: Option<&ItemStack>) -> u8 {
    let remaining = sublevel::number(data, "BurnTime")
        .unwrap_or_default()
        .max(0);
    let queued = slot.map_or(0, |stack| {
        u64::from(stack.count()) * fuel_time(host, stack) as u64
    });
    let ticks = remaining as u64 + queued;
    if ticks == 0 {
        0
    } else {
        1 + (ticks / 200).min(14) as u8
    }
}

// GeneratedSpeed is the unsigned base, before facing, ScrollValue and superheat.
pub(crate) fn rpm(data: &Compound) -> i32 {
    if sublevel::number(data, "BurnTime").unwrap_or_default() <= 0 {
        return 0;
    }
    let base = if sublevel::number(data, "SuperHeated").unwrap_or_default() != 0 {
        64
    } else {
        32
    };
    if sublevel::number(data, "ScrollValue").unwrap_or_default() > 0 {
        -base
    } else {
        base
    }
}

pub(crate) fn directed_rpm(speed: i32, facing: aeronautics_physics::Facing) -> i8 {
    let dir = Dir::from_name(facing.as_str()).expect("cardinal facing");
    generators::motor_speed(speed, dir) as i8
}

fn advance(
    host: &dyn ServerHost,
    data: &mut Compound,
    slot: &mut Option<ItemStack>,
) -> Result<bool, Text> {
    let before = match data.get(&"BurnTime".into()) {
        None => 0,
        Some(Tag::Int(n)) if *n >= 0 => *n,
        _ => return Err(error("cargo")),
    };
    // A bite opens the hatch for one server tick, including across assembly.
    let closed = data.remove(&"EatingCake".into()).is_some();
    if before >= INFINITE {
        return Ok(closed);
    }
    let mut time = (before - 1).max(0);
    if time == 0 {
        let mut superheated = false;
        if let Some(stack) = slot.as_ref() {
            time = fuel_time(host, stack);
            if time > 0 {
                superheated = stack
                    .item()
                    .data(host, &SUPERHEAT)
                    .ok()
                    .flatten()
                    .is_some_and(|n| n > 0);
                let remaining = if stack.count() == 1 {
                    // The last item returns its container, including modded fuels.
                    if let Some(remainder) = host.item_crafting_remainder(stack) {
                        Some(remainder)
                    } else if stack.item().id(host) == "minecraft:lava_bucket" {
                        let bucket = mod_api::Identifier::parse("minecraft:bucket")
                            .map_err(|_| error("cargo"))?;
                        Some(ItemStack::of(
                            host.item_key(&bucket).ok_or_else(|| error("cargo"))?,
                        ))
                    } else {
                        None
                    }
                } else {
                    if stack.item().id(host) == "minecraft:lava_bucket" {
                        return Err(error("cargo"));
                    }
                    stack.clone().shrink(1)
                };
                *slot = remaining;
            }
        }
        if before == 0 && time == 0 {
            return Ok(closed);
        }
        if superheated {
            data.insert("SuperHeated".into(), Tag::Byte(1));
        } else {
            data.remove(&"SuperHeated".into());
        }
    }
    data.insert("BurnTime".into(), Tag::Int(time));
    data.insert(
        "GeneratedSpeed".into(),
        Tag::Float((if time > 0 { 32.0_f32 } else { 0.0 }).to_bits()),
    );
    Ok(true)
}

fn set_lit(state: &mut CreateState, lit: bool) -> bool {
    if !state.has("lit") || state.flag("lit") == lit {
        return false;
    }
    state.set("lit", if lit { "true" } else { "false" });
    true
}

pub(super) fn tick(host: &dyn ServerHost, cargo: &mut CargoBlock) -> Result<bool, Text> {
    let mut data = cargo.data()?.unwrap_or_default();
    let mut slot = sublevel::read_single(host, &data)?;
    let previous = slot.clone();
    let changed = advance(host, &mut data, &mut slot)?;
    let mut state = CreateState::parse(&cargo.state);
    if set_lit(&mut state, rpm(&data) != 0) {
        cargo.state = state.text();
    } else if !changed {
        return Ok(false);
    }
    if slot != previous {
        sublevel::write_single(host, &mut data, slot.as_ref())?;
        cargo.revision = cargo.revision.wrapping_add(1);
    }
    cargo.replace_data(&data)?;
    Ok(true)
}

pub(super) struct Engine;

// A comparator only gets a LevelHost, which has no item or block-entity lookup.
// Publish before notifying neighbours and keep this cache out of world saves.
pub(super) fn publish(host: &mut dyn ServerHost, pos: super::Pos, output: u8) {
    let dim = host.dimension();
    let key = (dim.to_owned(), pos);
    let changed = if output == 0 {
        super::lock().engine_outputs.remove(&key).is_some()
    } else {
        super::lock().engine_outputs.insert(key, output) != Some(output)
    };
    if changed
        && let Some(level) = host.level(dim)
        && let Some(block) = level.block_state(&*host, pos)
    {
        let _ = level.update_neighbors(host, pos, block, mod_api::NeighbourUpdate::OutputSignal);
    }
}

#[mod_api::horizon_part]
impl BlockPart for Engine {
    fn has_analog_output(
        &self,
        _: &dyn mod_api::LevelHost,
        event: &mut mod_api::HasAnalogOutputEvent,
    ) {
        event.output = true;
    }

    fn analog_output(&self, _: &dyn mod_api::LevelHost, event: &mut mod_api::AnalogOutputEvent) {
        let key = (
            event.dimension.key().id().to_owned(),
            [event.pos.x, event.pos.y, event.pos.z],
        );
        event.output = i32::from(super::lock().engine_outputs.get(&key).copied().unwrap_or(0));
    }

    fn on_block_state_change(
        &self,
        level: mod_api::LevelSide<'_>,
        event: &mut mod_api::OnBlockStateChangeEvent,
    ) {
        if let mod_api::LevelSide::Client(_) = &level {
            crate::fx::burner::observe_engine(
                event.dimension.key().id(),
                [event.pos.x, event.pos.y, event.pos.z],
                crate::fx::engine::is_engine(event.new.block()),
            );
            return;
        }
        let mod_api::LevelSide::Server(level) = level else {
            return;
        };
        if level.state_block(event.old) != level.state_block(event.new) {
            let key = (
                event.dimension.key().id().to_owned(),
                [event.pos.x, event.pos.y, event.pos.z],
            );
            super::lock().engine_outputs.remove(&key);
        }
    }
}
#[mod_api::horizon_part]
impl BlockEntityPart for Engine {
    fn block_entity(
        &self,
        _: mod_api::LevelSide<'_>,
        _: &mut mod_api::BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }
    fn block_entity_ticks(
        &self,
        _: &dyn mod_api::Host,
        event: &mut mod_api::BlockEntityTicksEvent<'_>,
    ) {
        event.ticks = true;
    }
    fn block_entity_tick(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::BlockEntityTickEvent<'_>,
    ) {
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        let entity = &mut *event.entity;
        let [slot] = entity.items.as_mut_slice() else {
            return;
        };
        if tick_world(host, event.pos, &mut entity.nbt, slot) {
            *event.reply = mod_api::BlockEntityTickReply::Changed;
        }
    }
    fn block_entity_update_tag(
        &self,
        event: &mut mod_api::BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut data = Compound::new();
        for key in [
            "GeneratedSpeed",
            "BurnTime",
            "SuperHeated",
            "EatingCake",
            "ScrollValue",
        ] {
            if let Some(value) = event.entity.nbt.get(&key.into()) {
                data.insert(key.into(), value.clone());
            }
        }
        Some(data)
    }
}

/// A bite is resolved after the engine has chosen its speed for the tick.
/// Return the new cake state, the remaining slices and the new burn timer.
fn bite(text: &str, data: &Compound) -> Option<(String, u8, i32)> {
    let mut cake = CreateState::parse(text);
    if cake.name != "minecraft:cake" {
        return None;
    }
    let ticks = sublevel::number(data, "BurnTime")
        .unwrap_or_default()
        .checked_add(100)?;
    let bites = cake.get("bites")?.parse::<u8>().ok()?;
    match bites {
        0..=5 => {
            cake.set("bites", &(bites + 1).to_string());
            Some((cake.text(), 6 - bites, ticks))
        }
        6 => Some(("minecraft:air".into(), 0, ticks)),
        _ => None,
    }
}

fn charge(data: &mut Compound, ticks: i32) {
    data.insert("BurnTime".into(), Tag::Int(ticks));
    data.insert("EatingCake".into(), Tag::Byte(1));
}

fn bite_effects(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    point: super::Vec3,
    finished: bool,
) {
    // Inflate the engine's unit box by eight, testing player bodies rather
    // than distances to feet. The level query excludes spectator players.
    if finished
        && let Some(nearby) =
            level.entities_in(&*host, point.map(|v| v - 8.5), point.map(|v| v + 8.5))
    {
        for player in host.players().server_players() {
            if nearby.contains(&player.entity()) {
                player.award_stat(host, mod_api::StatType::Custom, ENGINES_FED, 1);
            }
        }
    }
    let _ = level.play_sound(
        host,
        "minecraft:entity.generic.eat",
        point,
        mod_api::SoundSource::Blocks,
        1.,
        1.,
    );
}

fn bite_world(
    host: &mut dyn ServerHost,
    pos: super::Pos,
    face: Dir,
    data: &mut Compound,
) -> Option<()> {
    let level = host.level(host.dimension())?;
    if level.game_time(&*host)?.rem_euclid(60) != 0 {
        return None;
    }
    let rear = crate::placement::destination(pos, face.opposite(), false)?;
    let block = level.block_state(&*host, rear)?;
    let (next, left, ticks) = bite(&host.block_state_string(block)?, data)?;
    let flags = if left == 0 {
        mod_api::BlockUpdateFlags::CLIENTS | mod_api::BlockUpdateFlags::NEIGHBORS
    } else {
        mod_api::BlockUpdateFlags::CLIENTS
    };
    let id = host.block_state_id(&next)?;
    if level.set_block(host, rear, id, flags) != Ok(true) {
        return None;
    }
    charge(data, ticks);
    bite_effects(host, level, pos.map(|n| f64::from(n) + 0.5), left == 0);
    Some(())
}

/// All engines sharing a cake see the bites already taken this tick. The batch
/// applies hull edits only after every changed machine has encoded successfully.
#[derive(Default)]
pub(super) struct Cakes {
    blocks: std::collections::BTreeMap<super::Pos, (usize, String, Option<u8>)>,
    bites: Vec<(super::Vec3, bool)>,
}

impl Cakes {
    pub(super) fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    pub(super) fn capture(&mut self, v: &super::ActiveVessel, i: usize) {
        self.blocks
            .insert(v.body.blocks[i].local, (i, v.cargo[i].state.clone(), None));
    }

    pub(super) fn feed(
        &mut self,
        body: &super::RigidContraption,
        index: usize,
        engine: &mut CargoBlock,
    ) -> Result<bool, Text> {
        if self.blocks.is_empty() {
            return Ok(false);
        }
        let pos = body.blocks[index].local;
        let face = CreateState::parse(&engine.state)
            .dir("facing")
            .ok_or_else(|| error("state"))?;
        let Some(rear) = crate::placement::destination(pos, face.opposite(), false) else {
            return Ok(false);
        };
        let Some((_, text, remaining)) = self.blocks.get_mut(&rear) else {
            return Ok(false);
        };
        let mut data = engine.data()?.unwrap_or_default();
        let Some((next, left, ticks)) = bite(text, &data) else {
            return Ok(false);
        };
        charge(&mut data, ticks);
        engine.replace_data(&data)?;
        *text = next;
        *remaining = Some(left);
        self.bites.push((
            body.local_to_world(pos.map(|n| f64::from(n) + 0.5)),
            left == 0,
        ));
        Ok(true)
    }

    pub(super) fn play(&mut self, host: &mut dyn ServerHost, dimension: &str) {
        if !self.bites.is_empty()
            && let Some(level) = host.level(dimension)
        {
            for (point, finished) in self.bites.drain(..) {
                bite_effects(host, level, point, finished);
            }
        }
    }

    pub(super) fn removal(&self) -> Option<usize> {
        self.blocks
            .values()
            .filter_map(|(i, _, left)| (*left == Some(0)).then_some(*i))
            .min()
    }

    pub(super) fn apply(self, v: &mut super::ActiveVessel) -> bool {
        let mut removed = Vec::new();
        let mut changed = false;
        for (pos, (i, state, remaining)) in self.blocks {
            let Some(left) = remaining else { continue };
            changed = true;
            if left == 0 {
                removed.push(i);
                v.super_glue.retain(|[a, b]| {
                    !([*a, *b].contains(&pos)
                        && (0..3).map(|k| u64::from(a[k].abs_diff(b[k]))).sum::<u64>() == 1)
                });
            } else {
                v.cargo[i].state = state;
                let edge = (15. - 2. * f32::from(left)) / 16.;
                v.body.blocks[i].shape =
                    Some(vec![[edge, 0., 1. / 16., 15. / 16., 0.5, 15. / 16.]]);
            }
        }
        if changed {
            removed.sort_unstable();
            for i in removed.into_iter().rev() {
                v.body.blocks.remove(i);
                v.cargo.remove(i);
            }
            super::spring::refresh(v);
        }
        changed
    }
}

pub(super) fn tick_world(
    host: &mut dyn ServerHost,
    pos: super::Pos,
    current: &mut Compound,
    fuel: &mut Option<ItemStack>,
) -> bool {
    let dim = host.dimension();
    let Some(level) = host.level(dim) else {
        return false;
    };
    let Some(text) = level
        .block_state(&*host, pos)
        .and_then(|b| host.block_state_string(b))
    else {
        return false;
    };
    let mut state = CreateState::parse(&text);
    let Some(face) = state.dir("facing").filter(|_| handles(&state.name)) else {
        return false;
    };
    let mut slot = fuel.clone();
    let mut data = current.clone();
    let Ok(changed) = advance(host, &mut data, &mut slot) else {
        return false;
    };
    let speed = rpm(&data);
    let changed_light = set_lit(&mut state, speed != 0);
    if changed_light {
        let Some(next) = host.block_state_id(&state.text()) else {
            return false;
        };
        if level.set_block(host, pos, next, mod_api::BlockUpdateFlags::CLIENTS) != Ok(true) {
            return false;
        }
        if speed != 0 {
            crate::fx::engine::activate(
                host,
                level,
                pos.map(|n| f64::from(n) + 0.5),
                face.normal().map(f64::from),
                [0., 1., 0.],
            );
        }
    }
    mod_create::report_kinetic_node(
        dim,
        pos,
        Node {
            generated: generators::motor_speed(speed, face),
            capacity: 32.,
            ..Node::passive(Kind::Motor(face))
        },
    );
    let ate = bite_world(host, pos, face, &mut data).is_some();
    let output = comparator(host, &data, slot.as_ref());
    publish(host, pos, output);
    if changed || ate {
        let sync = changed_light
            || ate
            || current.contains_key(&"EatingCake".into())
            || current.get(&"SuperHeated".into()) != data.get(&"SuperHeated".into());
        *current = data;
        *fuel = slot;
        if sync {
            host.block_entity_sync(pos);
        }
    }
    changed || ate
}

/// Creative Blaze Cake is a reusable control. It never occupies the fuel slot.
fn cycle(data: &mut Compound) -> Result<(), Text> {
    let time = match data.get(&"BurnTime".into()) {
        None => 0,
        Some(Tag::Int(n)) if *n >= 0 => *n,
        _ => return Err(error("cargo")),
    };
    let hot = sublevel::number(data, "SuperHeated").unwrap_or_default() != 0;
    let (next, heated) = if time < INFINITE {
        (INFINITE, hot && time > 0)
    } else if hot {
        (0, false)
    } else {
        (time, true)
    };
    data.insert("BurnTime".into(), Tag::Int(next));
    data.insert("SuperHeated".into(), Tag::Byte(i8::from(heated)));
    let speed = if next == 0 { 0.0_f32 } else { 32.0 };
    data.insert("GeneratedSpeed".into(), Tag::Float(speed.to_bits()));
    Ok(())
}

fn can_cycle(host: &dyn ServerHost, player: mod_api::PlayerRef) -> bool {
    player.may_build(host) == Some(true)
        && player.is_secondary_use_active(host) != Some(true)
        && !player.game_mode(host).is_some_and(|mode| mode as i32 == 3)
        && super::held_item_id(host, player) == CREATIVE_CAKE
}

pub(super) fn cycle_world(
    host: &mut dyn ServerHost,
    player: mod_api::PlayerRef,
    level: mod_api::LevelRef,
    pos: super::Pos,
) -> Result<(), Text> {
    if !can_cycle(host, player) || host.level(&super::player_dim(host, player)) != Some(level) {
        return Err(error("write"));
    }
    let state = level
        .block_state(&*host, pos)
        .and_then(|block| host.block_state_string(block))
        .ok_or_else(|| error("state"))?;
    if !handles(&CreateState::parse(&state).name) {
        return Err(error("state"));
    }
    let entity = host
        .block_entity(level, pos)
        .ok_or_else(|| error("state"))?;
    let mut data = entity.data(&*host).ok_or_else(|| error("cargo"))?;
    cycle(&mut data)?;
    if entity.replace_data(host, data) != Ok(true) {
        return Err(error("write"));
    }
    host.block_entity_sync(pos);
    Ok(())
}

pub(super) fn cycle_vessel(
    host: &mut dyn ServerHost,
    player: mod_api::PlayerRef,
    hit: &crate::interact::VesselHit,
) -> Result<(), Text> {
    if !can_cycle(host, player) || !handles(&hit.block_id) {
        return Err(error("write"));
    }
    let dim = super::player_dim(host, player);
    let level = host.level(&dim).ok_or_else(|| error("unloaded"))?;
    let (eye, look) = super::pilot::eye_and_look(host, player).ok_or_else(|| error("write"))?;
    let end = super::v_add(eye, super::v_scale(look, hit.distance));
    let clip = level
        .clip(
            host,
            eye,
            end,
            mod_api::ClipBlock::Collider,
            mod_api::ClipFluid::None,
        )
        .ok_or_else(|| error("unloaded"))?;
    if !clip.miss || clip.world_border {
        return Err(error("occupied"));
    }
    let mut next = super::lock().clone();
    if !next.loaded {
        return Err(error("save"));
    }
    let vessel = next
        .vessels
        .get_mut(&hit.vessel_id)
        .filter(|v| v.dimension == dim)
        .ok_or_else(|| error("missing"))?;
    let cell = vessel
        .body
        .blocks
        .get_mut(hit.block_index)
        .filter(|cell| cell.id == hit.block_id && cell.local == hit.local)
        .ok_or_else(|| error("missing"))?;
    let cargo = vessel
        .cargo
        .get_mut(hit.block_index)
        .ok_or_else(|| error("missing"))?;
    let mut data = cargo.data()?.unwrap_or_default();
    cycle(&mut data)?;
    cargo.replace_data(&data)?;
    cargo.revision = cargo.revision.wrapping_add(1);
    sublevel::project_with_inventory(host, cell, cargo)?;
    let snapshot = vessel.snapshot(super::grabber_of(&next.grabs, hit.vessel_id));
    super::persist(host, &next)?;
    *super::lock() = next;
    super::broadcast_msg(host, &super::ServerMsg::Snapshot(snapshot));
    Ok(())
}
