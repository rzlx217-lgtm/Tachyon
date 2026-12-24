use aeronautics_physics::{Pos, RigidContraption};
use mod_api::{
    BlockEntityPart, BlockPart, Compound, HostTransaction, ItemStack, LevelRef, PlayerRef,
    ServerHost, Tag,
};

use super::{CargoBlock, CreateState};
use crate::{interact::VesselHit, net::CannonState};

mod barrel;
pub(super) use barrel::Recoil;
use barrel::{Barrel, Round};

pub(super) use crate::CANNON as BLOCK;
const SLOT_LIMIT: u32 = 16;
const CHARGE_KEY: &str = "ChargeTimer";
const STATE_KEY: &str = "State";
const TIMER_KEY: &str = "BarrelTimer";
const BLOCKED_LENGTH_KEY: &str = "BlockedLength";
const ITEM_TIMER_KEY: &str = "ItemTimer";
const ITEM_ROTATION_KEY: &str = "ItemRotationID";

pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    let kind = r
        .block_entity_type("mounted_potato_cannon")
        .blocks(&[BLOCK])
        .build();
    r.block_entity_part(&kind, Cannon)
        .expect("native cannon block entity");
}

struct Cannon;

#[mod_api::horizon_part]
impl BlockPart for Cannon {}

#[mod_api::horizon_part]
impl BlockEntityPart for Cannon {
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
        if !tick_world(host, event.pos, &mut event.entity.nbt) {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }
}

struct LoadPlan {
    random: Option<(LevelRef, mod_api::LegacyRandom)>,
    data: Compound,
    held_after: Option<ItemStack>,
    returned: Option<ItemStack>,
}

fn selected_stack(host: &dyn ServerHost, player: PlayerRef) -> Option<(u32, ItemStack)> {
    let selected = player.selected_slot(host)? as u32;
    player
        .inventory_slots(host)?
        .into_iter()
        .find(|(slot, _)| *slot == selected)
}

fn stack_slot(tag: &Compound) -> Option<u8> {
    match tag.get(&"Slot".into())? {
        Tag::Byte(value) if *value >= 0 => Some(*value as u8),
        Tag::Int(value) if (0..=u8::MAX as i32).contains(value) => Some(*value as u8),
        _ => None,
    }
}

fn stack_id(tag: &Compound) -> Option<String> {
    match tag.get(&"id".into())? {
        Tag::String(id) => Some(id.to_string_lossy()),
        _ => None,
    }
}

fn stack_count(tag: &Compound) -> Option<u32> {
    match tag
        .get(&"count".into())
        .or_else(|| tag.get(&"Count".into()))?
    {
        Tag::Int(count) if *count > 0 => Some(*count as u32),
        Tag::Byte(count) if *count > 0 => Some(*count as u32),
        _ => None,
    }
}

fn inventory_items(data: &Compound) -> Option<Vec<Compound>> {
    let Some(inventory) = data.get(&"inventory".into()) else {
        return Some(Vec::new());
    };
    let Tag::Compound(inventory) = inventory else {
        return None;
    };
    match inventory.get(&"Items".into()) {
        None => Some(Vec::new()),
        Some(Tag::List(items)) => items
            .iter()
            .map(|tag| match tag {
                Tag::Compound(item) => Some(item.clone()),
                _ => None,
            })
            .collect(),
        _ => None,
    }
}

fn store_inventory_items(data: &mut Compound, items: Vec<Compound>) {
    let inventory = data
        .entry("inventory".into())
        .or_insert_with(|| Tag::Compound(Compound::new()));
    let Tag::Compound(inventory) = inventory else {
        return;
    };
    if items.is_empty() {
        inventory.remove(&"Items".into());
    } else {
        inventory.insert(
            "Items".into(),
            Tag::List(items.into_iter().map(Tag::Compound).collect()),
        );
    }
}

struct NbtLoadPlan {
    data: Compound,
    accepted: u32,
    returned: Option<Compound>,
    changed_type: bool,
}

fn plan_inventory_load(
    data: &Compound,
    incoming: Compound,
    held_id: &str,
    held_count: u32,
) -> Option<NbtLoadPlan> {
    if create_kinetics::rules::potato_cannon::type_for(held_id).is_none() {
        return None;
    }
    let mut items = inventory_items(data)?;
    let current_index = items.iter().position(|tag| stack_slot(tag) == Some(0));
    let mut accepted = held_count.min(SLOT_LIMIT);
    let returned = if let Some(index) = current_index {
        let current_id = stack_id(&items[index])?;
        if current_id == held_id {
            let current_count = stack_count(&items[index])?;
            accepted = accepted.min(SLOT_LIMIT.saturating_sub(current_count));
            if accepted == 0 {
                return None;
            }
            items[index].insert("count".into(), Tag::Int((current_count + accepted) as i32));
            None
        } else {
            Some(items.remove(index))
        }
    } else {
        None
    };
    if accepted == 0 {
        return None;
    }
    if returned.is_some() || current_index.is_none() {
        let mut item = incoming;
        item.insert("Slot".into(), Tag::Byte(0));
        item.insert("count".into(), Tag::Int(accepted as i32));
        items.push(item);
    }
    let mut data = data.clone();
    store_inventory_items(&mut data, items);
    let changed_type = returned.is_some() || current_index.is_none();
    if changed_type {
        reset(&mut data);
    }
    Some(NbtLoadPlan {
        changed_type,
        data,
        accepted,
        returned,
    })
}

fn plan_load(host: &dyn ServerHost, data: &Compound, held: &ItemStack) -> Option<LoadPlan> {
    let held_id = held.item().id(host);
    use mod_api::RandomSource;
    let mut plan = plan_inventory_load(data, held.to_nbt(host)?, &held_id, held.count())?;
    let returned = match plan.returned.as_ref() {
        Some(tag) => Some(ItemStack::from_nbt(host, tag)?),
        None => None,
    };
    // Draw only when the slot changes item type. Publish the new random
    // stream after the transaction commits, so a refusal consumes no draw.
    let random = if plan.changed_type {
        host.level(host.dimension()).and_then(|level| {
            let mut random = level.random(host)?;
            let rotation = random.next_int_bound(10_000).ok()?;
            plan.data
                .insert(ITEM_ROTATION_KEY.into(), Tag::Int(rotation));
            Some((level, random))
        })
    } else {
        None
    };
    Some(LoadPlan {
        random,
        data: plan.data,
        held_after: held.clone().shrink(plan.accepted),
        returned,
    })
}

fn apply_player_plan(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    slot: u32,
    plan: &LoadPlan,
) -> Result<(), ()> {
    player
        .set_inventory_slot(host, slot, plan.held_after.clone())
        .map_err(|_| ())?;
    if let Some(stack) = plan.returned.clone() {
        player.give_stack(host, stack).map_err(|_| ())?;
    }
    Ok(())
}

fn commit_vessel_cargo(
    host: &dyn ServerHost,
    target: (u64, usize),
    mut cargo: CargoBlock,
) -> Result<(), ()> {
    let mut state = super::lock();
    let (vessel_id, block_index) = target;
    let current = state
        .vessels
        .get_mut(&vessel_id)
        .and_then(|vessel| vessel.cargo.get_mut(block_index))
        .ok_or(())?;
    if current.revision != cargo.revision {
        return Err(());
    }
    cargo.revision += 1;
    let old = std::mem::replace(current, cargo);
    if super::persist(host, &state).is_err() {
        state.vessels.get_mut(&vessel_id).unwrap().cargo[block_index] = old;
        return Err(());
    }
    Ok(())
}

pub(super) fn interact_vessel(
    host: &mut dyn ServerHost,
    player_uuid: u128,
    hit: &VesselHit,
) -> bool {
    if hit.block_id != BLOCK {
        return false;
    }
    let Some(player) = host.player(player_uuid) else {
        return false;
    };
    let Some((slot, held)) = selected_stack(&*host, player) else {
        return false;
    };
    let cargo = {
        let state = super::lock();
        state.vessels.get(&hit.vessel_id).and_then(|vessel| {
            (vessel.body.blocks.get(hit.block_index)?.id == BLOCK)
                .then(|| vessel.cargo.get(hit.block_index).cloned())?
        })
    };
    let Some(mut cargo) = cargo else {
        return false;
    };
    let Ok(data) = cargo.data() else {
        return false;
    };
    let Some(plan) = plan_load(&*host, &data.unwrap_or_default(), &held) else {
        return false;
    };
    if cargo.replace_data(&plan.data).is_err() {
        return false;
    }
    let committed = host
        .transaction(|host, _| -> Result<(), ()> {
            apply_player_plan(host, player, slot, &plan)?;
            commit_vessel_cargo(host, (hit.vessel_id, hit.block_index), cargo)
        })
        .is_ok();
    if committed && let Some((level, random)) = plan.random {
        level.set_random(host, random);
    }
    committed
}

pub(super) fn interact_world(
    host: &mut dyn ServerHost,
    player_uuid: u128,
    level: LevelRef,
    pos: Pos,
) -> bool {
    let Some(player) = host.player(player_uuid) else {
        return false;
    };
    let Some((slot, held)) = selected_stack(&*host, player) else {
        return false;
    };
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let Some(data) = entity.data(&*host) else {
        return false;
    };
    let Some(plan) = plan_load(&*host, &data, &held) else {
        return false;
    };
    let committed = host
        .transaction(|host, _| -> Result<(), ()> {
            apply_player_plan(host, player, slot, &plan)?;
            let entity = host.block_entity(level, pos).ok_or(())?;
            (entity.replace_data(host, plan.data.clone()) == Ok(true))
                .then_some(())
                .ok_or(())
        })
        .is_ok();
    if committed && let Some((level, random)) = plan.random {
        level.set_random(host, random);
    }
    committed
}

fn read_charge(data: &Compound) -> f32 {
    match data.get(&CHARGE_KEY.into()) {
        Some(Tag::Float(bits)) => {
            let value = f32::from_bits(*bits);
            if value.is_finite() {
                value.clamp(0.0, 1.0)
            } else {
                0.0
            }
        }
        _ => 0.0,
    }
}

fn charge_step(ammo: Option<&str>, rpm: f32, charge: f32) -> f32 {
    let Some(ammo) = ammo else { return charge };
    let Some(kind) = create_kinetics::rules::potato_cannon::type_for(ammo) else {
        return charge;
    };
    if !rpm.is_finite() || rpm == 0.0 || kind.reload_ticks <= 0 {
        return charge;
    }
    (charge + rpm.abs() / (64.0 * kind.reload_ticks as f32)).min(1.0)
}

fn reset(data: &mut Compound) {
    data.insert(CHARGE_KEY.into(), Tag::Float(0.0_f32.to_bits()));
    data.insert(STATE_KEY.into(), Tag::String("CHARGING".into()));
    data.insert(ITEM_TIMER_KEY.into(), Tag::Int(0));
}

enum Change {
    Idle,
    Save,
    Fire(Round),
}

fn advance(data: &mut Compound, rpm: f32, powered: bool, barrel: Option<Barrel>) -> Change {
    // Tick these before resolving the shot. The trigger and discharge reset their own timers.
    let state = read_state(data);
    let mut changed = set_blocked_length(data, barrel);
    for (key, limit) in [(ITEM_TIMER_KEY, 20), (TIMER_KEY, 100)] {
        if key == TIMER_KEY && state == CannonState::Firing {
            continue;
        }
        let ticks = read_int(data, key, limit).max(0);
        if ticks < limit {
            data.insert(key.into(), Tag::Int(ticks + 1));
            changed = true;
        }
    }
    match advance_charge(data, state, rpm, powered, barrel) {
        Change::Idle if changed => Change::Save,
        change => change,
    }
}

fn advance_charge(
    data: &mut Compound,
    state: CannonState,
    rpm: f32,
    powered: bool,
    barrel: Option<Barrel>,
) -> Change {
    let Some(mut items) = inventory_items(data) else {
        return Change::Idle;
    };
    let Some(slot) = items.iter().position(|i| stack_slot(i) == Some(0)) else {
        return Change::Idle;
    };
    let (Some(ammo), Some(count)) = (stack_id(&items[slot]), stack_count(&items[slot])) else {
        return Change::Idle;
    };
    if create_kinetics::rules::potato_cannon::type_for(&ammo).is_none() {
        return Change::Idle;
    }
    match state {
        CannonState::Charged => {
            if !powered || !barrel.is_some_and(|b| b.can_fire()) {
                return Change::Idle;
            }
            data.insert(STATE_KEY.into(), Tag::String("FIRING".into()));
            data.insert(TIMER_KEY.into(), Tag::Int(0));
        }
        CannonState::Firing => {
            // Power is sampled when the trigger latches. A short pulse is enough.
            let timer = match data.get(&TIMER_KEY.into()) {
                Some(Tag::Int(n)) => (*n).clamp(0, 2),
                _ => 0,
            };
            if timer < 2 {
                data.insert(TIMER_KEY.into(), Tag::Int(timer + 1));
            } else {
                let Some(barrel) = barrel else {
                    return Change::Idle;
                };
                let round = barrel.round(items[slot].clone());
                if count == 1 {
                    items.remove(slot);
                    data.insert(ITEM_ROTATION_KEY.into(), Tag::Int(-1));
                } else {
                    items[slot].remove(&"Count".into());
                    items[slot].insert("count".into(), Tag::Int(count as i32 - 1));
                }
                store_inventory_items(data, items);
                // The barrel keeps recoiling after the round has left, even on the last shot.
                data.insert(TIMER_KEY.into(), Tag::Int(3));
                reset(data);
                return Change::Fire(round);
            }
        }
        CannonState::Charging => {
            let charge = read_charge(data);
            let next = charge_step(Some(&ammo), rpm, charge);
            if next == charge && next < 1.0 {
                return Change::Idle;
            }
            data.insert(CHARGE_KEY.into(), Tag::Float(next.to_bits()));
            if next >= 1.0 {
                data.insert(STATE_KEY.into(), Tag::String("CHARGED".into()));
            }
        }
    }
    Change::Save
}

fn read_state(data: &Compound) -> CannonState {
    let Some(Tag::String(value)) = data.get(&STATE_KEY.into()) else {
        return CannonState::Charging;
    };
    match value.to_string_lossy().as_str() {
        "CHARGED" => CannonState::Charged,
        "FIRING" => CannonState::Firing,
        _ => CannonState::Charging,
    }
}

fn read_int(data: &Compound, key: &str, default: i32) -> i32 {
    match data.get(&key.into()) {
        Some(Tag::Int(value)) => *value,
        Some(Tag::Byte(value)) => i32::from(*value),
        _ => default,
    }
}

fn read_blocked_length(data: &Compound) -> f32 {
    match data.get(&BLOCKED_LENGTH_KEY.into()) {
        Some(Tag::Float(bits)) => {
            let value = f32::from_bits(*bits);
            if value.is_finite() {
                value.clamp(0.0, 2.0)
            } else {
                0.0
            }
        }
        _ => 0.0,
    }
}

fn set_blocked_length(data: &mut Compound, barrel: Option<Barrel>) -> bool {
    let Some(barrel) = barrel else { return false };
    let next = barrel.blocked_length();
    let old = read_blocked_length(data);
    if old.to_bits() == next.to_bits() {
        return false;
    }
    data.insert(BLOCKED_LENGTH_KEY.into(), Tag::Float(next.to_bits()));
    true
}

/// Extract the server-side block-entity fields needed by the vessel renderer.
pub(super) fn visual(index: usize, cargo: &CargoBlock) -> Option<crate::net::CannonVisual> {
    let data = cargo.data().ok()?.unwrap_or_default();
    let state = read_state(&data);
    let ammo = inventory_items(&data).and_then(|items| {
        let stack = items.iter().find(|item| stack_slot(item) == Some(0))?;
        stack_count(stack)?;
        stack_id(stack).filter(|id| create_kinetics::rules::potato_cannon::type_for(id).is_some())
    });
    Some(crate::net::CannonVisual {
        block_index: index.try_into().ok()?,
        charge: read_charge(&data),
        barrel_timer: read_int(
            &data,
            TIMER_KEY,
            if state == CannonState::Firing { 0 } else { 100 },
        )
        .clamp(0, 100) as u8,
        state,
        blocked_length: read_blocked_length(&data),
        item_timer: read_int(&data, ITEM_TIMER_KEY, 20).clamp(0, 20) as u8,
        item_rotation: read_int(&data, ITEM_ROTATION_KEY, 0).clamp(-1, 9999),
        ammo,
    })
}

fn flags(state: &mut CreateState, powered: bool, barrel: Option<Barrel>) {
    state.set("powered", if powered { "true" } else { "false" });
    if let Some(barrel) = barrel {
        state.set("blocked", if barrel.blocked() { "true" } else { "false" });
    }
}

pub(super) fn tick_world(host: &mut dyn ServerHost, pos: Pos, data: &mut Compound) -> bool {
    use create_kinetics::rules::gauges::rotation_axis;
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
    let Some(face) = state.dir("facing") else {
        return false;
    };
    let axis = rotation_axis(face, state.flag("axis_along_first"));
    let rpm = mod_create::mounted_cannon_rpm(dim, pos, axis);
    let Some(signal) = level.best_neighbor_signal(&*host, pos) else {
        return false;
    };
    let barrel = Barrel::probe(host, level, None, pos, face.normal().map(f64::from));
    flags(&mut state, signal > 0, barrel);
    if state.text() != text
        && let Some(next) = host.block_state_id(&state.text())
    {
        let _ = level.set_block(host, pos, next, mod_api::BlockUpdateFlags::CLIENTS);
    }
    let mut after = data.clone();
    match advance(&mut after, rpm, signal > 0, barrel) {
        Change::Idle => return false,
        Change::Fire(round) => {
            if round.fire(host).is_none() {
                return false;
            }
        }
        Change::Save => {}
    }
    *data = after;
    true
}

pub(super) struct Discharge {
    index: usize,
    cargo: CargoBlock,
    round: Round,
}

impl Discharge {
    pub(super) fn fire(
        self,
        host: &mut dyn ServerHost,
        recoil: &mut Recoil,
    ) -> Option<(usize, CargoBlock)> {
        let split = self.round.fire(host)?;
        recoil.start(self.index, split);
        Some((self.index, self.cargo))
    }
}

pub(super) fn tick(
    host: &dyn ServerHost,
    body: &RigidContraption,
    index: usize,
    mut cargo: CargoBlock,
    shots: &mut Vec<Discharge>,
) -> Result<Option<CargoBlock>, mod_api::Text> {
    let cell = &body.blocks[index];
    let pos = cell.local;
    let rpm = body
        .onboard
        .solution
        .speeds
        .get(&pos)
        .copied()
        .unwrap_or(0.);
    let powered = body.onboard.signals.contains_key(&pos);
    let mut data = cargo.data()?.unwrap_or_default();
    let barrel = host
        .level(host.dimension())
        .and_then(|level| Barrel::probe(host, level, Some(body), pos, cell.facing.unit()));
    let mut state = CreateState::parse(&cargo.state);
    flags(&mut state, powered, barrel);
    let text = state.text();
    let change = advance(&mut data, rpm, powered, barrel);
    if matches!(change, Change::Idle) && cargo.state == text {
        return Ok(None);
    }
    cargo.state = text;
    cargo.replace_data(&data)?;
    if let Change::Fire(round) = change {
        cargo.revision += 1;
        shots.push(Discharge {
            index,
            cargo,
            round,
        });
        return Ok(None);
    }
    Ok(Some(cargo))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charge_needs_valid_ammo_and_nonzero_rpm_and_stops_at_one() {
        assert_eq!(charge_step(None, 64.0, 0.0), 0.0);
        assert_eq!(charge_step(Some("minecraft:potato"), 0.0, 0.25), 0.25);
        assert_eq!(charge_step(Some("minecraft:stone"), 64.0, 0.0), 0.0);
        assert!((charge_step(Some("minecraft:potato"), -64.0, 0.0) - 1.0 / 15.0).abs() < 1e-6);
        assert_eq!(charge_step(Some("minecraft:beetroot"), 4096.0, 0.9), 1.0);
        assert_eq!(charge_step(Some("minecraft:potato"), 64.0, 1.0), 1.0);
    }

    fn item(id: &str, count: i32) -> Compound {
        let mut tag = Compound::new();
        tag.insert("id".into(), Tag::String(id.into()));
        tag.insert("count".into(), Tag::Int(count));
        tag
    }

    fn cannon_data(item: Compound, charge: f32) -> Compound {
        let mut inventory = Compound::new();
        inventory.insert(
            "Items".into(),
            Tag::List(vec![{
                let mut item = item;
                item.insert("Slot".into(), Tag::Byte(0));
                Tag::Compound(item)
            }]),
        );
        let mut data = Compound::new();
        data.insert("inventory".into(), Tag::Compound(inventory));
        data.insert(CHARGE_KEY.into(), Tag::Float(charge.to_bits()));
        data.insert(STATE_KEY.into(), Tag::String("CHARGED".into()));
        data
    }

    fn cannon_slot(data: &Compound) -> (String, u32) {
        let items = inventory_items(data).unwrap();
        let item = items
            .iter()
            .find(|item| stack_slot(item) == Some(0))
            .unwrap();
        (stack_id(item).unwrap(), stack_count(item).unwrap())
    }

    #[test]
    fn loading_caps_at_sixteen_merges_same_ammo_and_resets_on_replacement() {
        let empty = Compound::new();
        let first =
            plan_inventory_load(&empty, item("minecraft:potato", 20), "minecraft:potato", 20)
                .unwrap();
        assert_eq!(first.accepted, 16);
        assert_eq!(cannon_slot(&first.data), ("minecraft:potato".into(), 16));
        assert_eq!(read_charge(&first.data), 0.0);
        assert!(first.returned.is_none());

        let partial = cannon_data(item("minecraft:potato", 14), 0.4);
        let merged =
            plan_inventory_load(&partial, item("minecraft:potato", 5), "minecraft:potato", 5)
                .unwrap();
        assert_eq!(merged.accepted, 2);
        assert_eq!(cannon_slot(&merged.data), ("minecraft:potato".into(), 16));
        assert_eq!(read_charge(&merged.data), 0.4);
        assert!(merged.returned.is_none());

        let replaced =
            plan_inventory_load(&partial, item("minecraft:carrot", 4), "minecraft:carrot", 4)
                .unwrap();
        assert_eq!(replaced.accepted, 4);
        assert_eq!(cannon_slot(&replaced.data), ("minecraft:carrot".into(), 4));
        assert_eq!(
            stack_id(replaced.returned.as_ref().unwrap()).as_deref(),
            Some("minecraft:potato")
        );
        assert_eq!(read_charge(&replaced.data), 0.0);
        assert!(
            plan_inventory_load(&empty, item("minecraft:stone", 1), "minecraft:stone", 1).is_none()
        );

        let full = cannon_data(item("minecraft:potato", 16), 1.0);
        assert!(
            plan_inventory_load(&full, item("minecraft:potato", 1), "minecraft:potato", 1,)
                .is_none()
        );
    }

    #[test]
    fn charge_reader_clamps_saved_values_and_uses_a_safe_default() {
        let mut data = Compound::new();
        assert_eq!(read_charge(&data), 0.0);
        data.insert(CHARGE_KEY.into(), Tag::Float(1.5_f32.to_bits()));
        assert_eq!(read_charge(&data), 1.0);
        data.insert(CHARGE_KEY.into(), Tag::Float(f32::NAN.to_bits()));
        assert_eq!(read_charge(&data), 0.0);
    }
}
