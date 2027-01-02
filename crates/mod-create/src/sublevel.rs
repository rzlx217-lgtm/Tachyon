//! An isolated moving level for Create machines. Only recipe, clock, random
//! and registry services reach the host. Positions and inventories stay local.
use crate::compat::{
    Adapter, BlockEntityTickEvent, Compound, CustomRecipe, Direction, Hooks, Host, Ingredient,
    ItemStack, LegacyRandom, LevelRef, ModBlockEntity, NativeBlockReadError, NativeFluidTank,
    NativeItemEntity, ServerHost, Tag, serde_json,
};
pub use crate::machines::contraption::{globalise_controller, localise_controller};
use crate::{depot, kinetic, machines, press, util};
use create_kinetics::rules::{backtank, connected, contraption::State, fluid_valve, gauges};
use create_kinetics::{Pos, Solution};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Sublevel {
    states: BTreeMap<Pos, State>,
    entities: BTreeMap<Pos, ModBlockEntity>,
    overflow: bool,
}

/// Stationary vents report to Create on the same clock as engines and whistles.
/// Moving vessels use their own local snapshot and must never report here.
pub fn report_steam_vent(dimension: &str, controller: Pos, vent: Pos, now: i64) {
    use machines::steam_engine_boiler::{Attached, register};
    register(dimension, controller, vent, Attached::Vent, now);
}

/// Fraction of one consumer's full output on a tank with this many live vents.
pub fn steam_vent_efficiency(controller: &Compound, size: i32, vents: i32) -> f32 {
    machines::steam_engine_boiler::vent_efficiency(controller, size, vents)
}

/// Use the same saved instruction as the stationary machine, including its initial RPM.
pub fn sequenced_output(data: &Compound) -> (i32, Option<create_kinetics::TurnAngle>) {
    let seq = machines::sequenced_gearshift::read_sequence(data);
    (seq.modifier(), seq.turn_angle)
}

/// Only expose machines that use the local host. In particular, no assembly,
/// world-breaking or free item entities at the vessel's local coordinates.
pub fn processes(id: &str) -> bool {
    matches!(
        id,
        "create:millstone"
            | "create:mechanical_mixer"
            | "create:mechanical_press"
            | "create:depot"
            | "create:basin"
            | "create:blaze_burner"
            | "create:analog_lever"
    )
}

fn slots(id: &str) -> usize {
    match id {
        "create:millstone" => 10,
        "create:depot" => 9,
        "create:basin" => 18,
        _ => 0,
    }
}

fn decode_slots(nbt: &Compound, count: usize) -> Option<Vec<Option<ItemStack>>> {
    let mut items = vec![None; count];
    if count == 0 || !nbt.contains_key(&"Items".into()) {
        return Some(items);
    }
    let Tag::List(list) = nbt.get(&"Items".into())? else {
        return None;
    };
    for entry in list {
        let Tag::Compound(stack) = entry else {
            return None;
        };
        let Tag::Byte(slot) = stack.get(&"Slot".into())? else {
            return None;
        };
        let dest = items.get_mut(*slot as usize)?;
        let parsed = ItemStack::from_tag(stack)?;
        if dest.is_some() || !(1..=99).contains(&parsed.count) {
            return None;
        }
        // Decline a lossy conversion, including nonstandard extra stack tags.
        let mut check = parsed.to_tag();
        check.insert("Slot".into(), Tag::Byte(*slot));
        if &check != stack {
            return None;
        }
        *dest = Some(parsed);
    }
    Some(items)
}

fn encode_slots(entity: &mut ModBlockEntity) {
    if slots(&entity.id) == 0 {
        return;
    }
    let list: Vec<_> = entity
        .items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| {
            let mut tag = item.as_ref()?.to_tag();
            tag.insert("Slot".into(), Tag::Byte(i as i8));
            Some(Tag::Compound(tag))
        })
        .collect();
    if list.is_empty() {
        entity.nbt.remove(&"Items".into());
    } else {
        entity.nbt.insert("Items".into(), Tag::List(list));
    }
}

impl Sublevel {
    pub fn insert(&mut self, pos: Pos, state: State, data: Option<Compound>) -> bool {
        if let Some(nbt) = data {
            let Some(items) = decode_slots(&nbt, slots(&state.name)) else {
                return false;
            };
            let entity = ModBlockEntity {
                id: state.name.clone(),
                nbt,
                items,
                data: vec![],
            };
            self.entities.insert(pos, entity);
        }
        self.states.insert(pos, state);
        true
    }

    pub fn tick(
        &mut self,
        server: &mut dyn ServerHost,
        solved: &Solution,
        signals: &BTreeMap<Pos, u8>,
    ) -> bool {
        self.step(&mut Adapter::Server(server), solved, signals)
    }

    pub(crate) fn step(
        &mut self,
        services: &mut dyn Host,
        solved: &Solution,
        signals: &BTreeMap<Pos, u8>,
    ) -> bool {
        let mut local = Local {
            level: self,
            services,
        };
        // A depot may offer an item to a press before the press gets its own
        // turn. All neighbour reads must already see this tick's solved speed.
        let previous_speeds: BTreeMap<_, _> = local
            .level
            .entities
            .iter_mut()
            .map(|(&pos, e)| {
                let previous = kinetic::speed(e);
                if let Some(&speed) = solved.speeds.get(&pos) {
                    crate::set_float(&mut e.nbt, "Speed", speed);
                }
                (pos, previous)
            })
            .collect();
        let positions: Vec<_> = local.level.entities.keys().copied().collect();
        for pos in positions {
            let mut entity = local.level.entities.remove(&pos).unwrap();
            let mut event = BlockEntityTickEvent {
                pos,
                entity: &mut entity,
            };
            let speed = solved.speeds.get(&pos).copied().unwrap_or(0.0);
            let previous = previous_speeds[&pos];
            let network = solved
                .network_of
                .get(&pos)
                .and_then(|&i| solved.networks.get(i))
                .copied()
                .unwrap_or_default();
            let theory = solved.theoretical.get(&pos).copied().unwrap_or(0.0);
            let signal = signals.get(&pos).copied().unwrap_or(0);
            if solved.speeds.contains_key(&pos) {
                kinetic::note_stress(&mut event.entity.nbt, network.overstressed, theory);
            }
            let drive = Some((speed, previous != speed));
            let data = &mut event.entity.nbt;
            match event.entity.id.as_str() {
                "create:hand_crank"
                | "create_connected:crank_wheel"
                | "create_connected:large_crank_wheel" => {
                    let ticks = util::int(data, "InUse");
                    if ticks > 0 {
                        data.insert("InUse".into(), Tag::Int(ticks - 1));
                    }
                }
                "create:analog_lever" => {
                    let timer = util::int(data, "ChangeTimer");
                    if timer > 0 {
                        data.insert("ChangeTimer".into(), Tag::Int(timer - 1));
                    }
                }
                "create_connected:inverted_clutch"
                | "create_connected:inverted_gearshift"
                | "create_connected:brake"
                | "create:clutch"
                | "create:gearshift"
                | "create:adjustable_chain_gearshift"
                | "create:gantry_shaft" => {
                    local.set_block_property(
                        pos,
                        "powered",
                        if signal > 0 { "true" } else { "false" },
                    );
                    data.insert("HeardSignal".into(), Tag::Int(i32::from(signal)));
                    if event.entity.id == "create:adjustable_chain_gearshift" {
                        data.insert("Signal".into(), Tag::Int(i32::from(signal)));
                    }
                }
                // Create: Connected's switching clutches, as `machines/connected.rs` runs them
                // on the ground.
                "create_connected:freewheel_clutch" | "create_connected:centrifugal_clutch" => {
                    let couples = if event.entity.id == "create_connected:freewheel_clutch" {
                        connected::freewheel_couples(speed, util::int(data, "ScrollValue"))
                    } else {
                        let threshold = if util::has(data, "ScrollValue") {
                            util::int(data, "ScrollValue")
                        } else {
                            connected::DEFAULT_THRESHOLD
                        };
                        connected::centrifugal_couples(speed, threshold)
                    };
                    let uncoupled =
                        local.block_property(pos, "uncoupled").as_deref() == Some("true");
                    let next = connected::next_uncoupled(uncoupled, couples, network.overstressed);
                    local.set_block_property(pos, "uncoupled", if next { "true" } else { "false" });
                }
                "create_connected:overstress_clutch" => {
                    let powered = signal > 0;
                    let state = local
                        .block_property(pos, "state")
                        .as_deref()
                        .and_then(connected::ClutchState::from_name)
                        .unwrap_or_default();
                    let delay = if util::has(data, "ScrollValue") {
                        util::int(data, "ScrollValue")
                    } else {
                        connected::DEFAULT_DELAY
                    };
                    let (next, left) = connected::overstress_tick(
                        state,
                        util::int(data, "Delay"),
                        powered,
                        network.overstressed,
                        delay,
                    );
                    data.insert("Delay".into(), Tag::Int(left));
                    local.set_block_property(
                        pos,
                        "powered",
                        if powered { "true" } else { "false" },
                    );
                    local.set_block_property(pos, "state", next.name());
                }
                "create:sequenced_gearshift" => {
                    use machines::sequenced_gearshift::{read_sequence, write_sequence};
                    let old = read_sequence(data);
                    let mut seq = old.clone();
                    let on = signal > 0;
                    let mut state = None;
                    if speed != previous {
                        state = seq.speed_changed(previous, speed, theory, on);
                    }
                    if seq.powered_previously != on {
                        state = seq.redstone(on, !seq.is_idle(), speed, theory).or(state);
                    }
                    if let Some(next) = seq.tick(speed, theory, on).or(state) {
                        local.set_block_property(pos, "state", &next.to_string());
                    }
                    write_sequence(data, &seq, &old);
                    data.insert("Modifier".into(), Tag::Int(seq.modifier()));
                }
                "create:fluid_valve" => {
                    let next = fluid_valve::pointer_step(
                        util::float(data, "Pointer").unwrap_or(0.),
                        speed,
                    );
                    crate::set_float(data, "Pointer", next);
                    if let Some(enabled) =
                        fluid_valve::switch_enabled(next, local.level.states[&pos].flag("enabled"))
                    {
                        local.set_block_property(
                            pos,
                            "enabled",
                            if enabled { "true" } else { "false" },
                        );
                    }
                }
                "create:speedometer" | "create:stressometer" => {
                    let value = if event.entity.id == "create:stressometer" {
                        crate::set_float(data, "Stress", network.stress);
                        crate::set_float(data, "Capacity", network.capacity);
                        gauges::stress_dial(
                            network.stress,
                            network.capacity,
                            network.overstressed,
                            speed,
                        )
                    } else {
                        gauges::speed_dial(speed)
                    };
                    crate::set_float(data, "Value", value);
                }
                backtank::COPPER | backtank::NETHERITE => {
                    let fill = backtank::fill_tick(
                        speed,
                        util::int(data, "Air"),
                        util::int(data, "Timer"),
                        backtank::max_air(0),
                    );
                    data.insert("Air".into(), Tag::Int(fill.air));
                    data.insert("Timer".into(), Tag::Int(fill.timer));
                }
                "create:blaze_burner" => {
                    machines::burner::BlazeBurner.block_entity_tick(&mut local, &mut event)
                }
                "create:millstone" if speed != 0. => {
                    machines::millstone::Millstone(drive).block_entity_tick(&mut local, &mut event)
                }
                "create:mechanical_mixer" if speed != 0. => machines::mixer::MechanicalMixer(drive)
                    .block_entity_tick(&mut local, &mut event),
                "create:mechanical_press" if speed != 0. => {
                    press::tick(&mut local, pos, event.entity, speed, previous != speed);
                }
                "create:depot" => depot::tick(&mut local, pos, event.entity),
                _ => {}
            }
            local.level.entities.insert(pos, entity);
        }
        !local.level.overflow
    }

    pub fn into_entities(self) -> impl Iterator<Item = (Pos, State, Compound)> {
        let mut states = self.states;
        self.entities.into_iter().map(move |(pos, mut entity)| {
            encode_slots(&mut entity);
            (pos, states.remove(&pos).unwrap(), entity.nbt)
        })
    }
}

struct Local<'a> {
    level: &'a mut Sublevel,
    services: &'a mut dyn Host,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejected_duplicate_slot_keeps_named_and_damaged_cargo_intact() {
        let mut stack = ItemStack::new("minecraft:iron_pickaxe", 1);
        stack.damage = 27;
        stack
            .data_mut()
            .set_other("minecraft:custom_name", Some(Tag::String("Kai".into())));
        let mut item = stack.to_tag();
        item.insert("Slot".into(), Tag::Byte(4));
        let mut original = Compound::new();
        original.insert("Items".into(), Tag::List(vec![Tag::Compound(item.clone())]));
        original.insert("Filter".into(), Tag::String("saved".into()));
        let mut level = Sublevel::default();
        let state = State::new("create:basin");
        assert!(level.insert([0; 3], state.clone(), Some(original.clone())));
        let mut invalid = Compound::new();
        invalid.insert(
            "Items".into(),
            Tag::List(vec![Tag::Compound(item.clone()), Tag::Compound(item)]),
        );
        assert!(!level.insert([0; 3], state, Some(invalid)));
        assert_eq!(level.into_entities().next().unwrap().2, original);
    }
}

impl Host for Local<'_> {
    fn block(&self, pos: Pos) -> String {
        self.level
            .states
            .get(&pos)
            .map_or_else(|| "minecraft:air".into(), |s| s.name.clone())
    }
    fn block_property(&self, pos: Pos, key: &str) -> Option<String> {
        self.level.states.get(&pos)?.get(key).map(str::to_owned)
    }
    fn set_block_property(&mut self, pos: Pos, key: &str, value: &str) -> bool {
        let Some(s) = self.level.states.get_mut(&pos) else {
            return false;
        };
        if !s.has(key) {
            return false;
        }
        s.set(key, value);
        true
    }
    fn block_collision(&self, pos: Pos) -> Vec<[f64; 6]> {
        if self.level.states.contains_key(&pos) {
            vec![[0., 0., 0., 1., 1., 1.]]
        } else {
            vec![]
        }
    }
    fn mod_block_entity(&self, pos: Pos) -> Option<ModBlockEntity> {
        self.level.entities.get(&pos).cloned()
    }
    fn change_mod_block_entity(
        &mut self,
        pos: Pos,
        change: &mut dyn FnMut(&mut ModBlockEntity),
    ) -> bool {
        let Some(e) = self.level.entities.get_mut(&pos) else {
            return false;
        };
        change(e);
        true
    }
    fn block_entity_sync(&mut self, _: Pos) {}
    fn item_entities(&self, _: &str, _: [f64; 3], _: [f64; 3]) -> Vec<NativeItemEntity> {
        vec![]
    }
    fn play_sound(&mut self, _: &str, _: [f64; 3], _: usize, _: f32, _: f32) -> bool {
        false
    }
    fn summon(&mut self, _: &str, _: &str, _: [f64; 3], _: Compound) -> Option<u32> {
        // Abort the staged batch if a full depot would eject items into the world.
        self.level.overflow = true;
        None
    }
    fn fluid_tanks(&self, _: &str, _: Pos, _: Direction) -> Option<Vec<NativeFluidTank>> {
        None
    }
    fn dimension(&self) -> &'static str {
        self.services.dimension()
    }
    fn level(&self, dimension: &str) -> Option<LevelRef> {
        self.services.level(dimension)
    }
    fn new_host(&self) -> &dyn mod_api::Host {
        self.services.new_host()
    }
    fn level_random(&mut self, dimension: &str) -> Option<&mut LegacyRandom> {
        self.services.level_random(dimension)
    }
    fn max_stack_size(&self, item: &str) -> Option<u32> {
        self.services.max_stack_size(item)
    }
    fn recipes_of_type(&self, kind: &str) -> &[CustomRecipe] {
        self.services.recipes_of_type(kind)
    }
    fn recipe_ingredient(&self, json: &serde_json::Value) -> Option<Ingredient> {
        self.services.recipe_ingredient(json)
    }
    fn recipe_result(&self, json: &serde_json::Value) -> Option<ItemStack> {
        self.services.recipe_result(json)
    }
    fn block_name_in_tag(&self, block: &str, tag: &str) -> Result<bool, NativeBlockReadError> {
        self.services.block_name_in_tag(block, tag)
    }
}
