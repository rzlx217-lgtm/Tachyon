//! A ground keyboard reuses the ship screen and key transitions. Vessel zero
//! is reserved. The second field is a session number, never a client position.
use super::*;
use mod_api::{BlockEntityRef, LevelRef, NeighbourUpdate};
use std::sync::atomic::AtomicU32;

#[derive(Clone)]
pub(super) struct Ground {
    pub(super) entity: BlockEntityRef,
    pub(super) cell: BlockCell,
}

pub(super) fn live(host: &dyn ServerHost, entity: BlockEntityRef) -> bool {
    entity
        .level(host)
        .zip(entity.position(host))
        .is_some_and(|(level, pos)| {
            level.is_loaded(host, pos)
                && host.block_entity(level, pos) == Some(entity)
                && level
                    .block_state(host, pos)
                    .and_then(|s| host.block_state_string(s))
                    .is_some_and(|s| CreateState::parse(&s).name == BLOCK)
        })
}

pub(super) fn power(host: &mut dyn ServerHost, entity: BlockEntityRef, on: bool) -> bool {
    let Some((level, pos)) = entity.level(&*host).zip(entity.position(&*host)) else {
        return false;
    };
    let Some(text) = level
        .block_state(&*host, pos)
        .and_then(|s| host.block_state_string(s))
    else {
        return false;
    };
    let mut state = CreateState::parse(&text);
    if state.name != BLOCK {
        return false;
    }
    if state.flag("powered") == on {
        return true;
    }
    state.set("powered", if on { "true" } else { "false" });
    let Some(next) = host.block_state_id(&state.text()) else {
        return false;
    };
    if level.set_block(
        host,
        pos,
        next,
        BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS,
    ) != Ok(true)
    {
        return false;
    }
    let _ = level.update_neighbors(host, pos, next, NeighbourUpdate::OutputSignal);
    true
}

pub(super) fn reset_lamp(host: &mut dyn ServerHost, entity: BlockEntityRef) {
    if lock()
        .typewriters
        .values()
        .any(|s| s.ground.as_ref().is_some_and(|g| g.entity == entity))
    {
        return;
    }
    if live(host, entity) && !power(host, entity, false) {
        let mut state = lock();
        if !state.typewriter_lamps.contains(&entity) {
            state.typewriter_lamps.push(entity);
        }
    }
}

pub(super) fn retry_lamps(host: &mut dyn ServerHost, dimension: &str) {
    let pending = std::mem::take(&mut lock().typewriter_lamps);
    for entity in pending {
        let Some(level) = entity.level(&*host) else {
            continue;
        };
        if level.dimension_id() == dimension {
            reset_lamp(host, entity);
        } else {
            lock().typewriter_lamps.push(entity);
        }
    }
}

pub(in crate::server) fn open_ground(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    pos: Pos,
) -> bool {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let owner = lock().typewriters.iter().find_map(|(&uuid, s)| {
        s.ground
            .as_ref()
            .is_some_and(|g| g.entity == entity)
            .then_some(uuid)
    });
    if let Some(owner) = owner {
        if owner == player.uuid() {
            disconnect(host, owner, None);
        }
        return true;
    }
    let Some(data) = entity.data(&*host) else {
        return false;
    };
    let Ok(pairs) = bindings::read(&data) else {
        return false;
    };
    // The main hand is empty. Until the ghost inventory is available the
    // other hand supplies the item shown in the assignment slots.
    let held_item = host
        .living(player.entity())
        .and_then(|living| living.equipment(&*host, EquipmentSlot::OffHand))
        .map(|stack| stack.item().id(&*host))
        .unwrap_or_default();
    if held_item == "create:linked_controller" {
        return false;
    }
    let mut cell = BlockCell::new(pos, BLOCK, Facing::North);
    cell.typewriter_frequencies = pairs;
    let frequencies = typewriter_frequencies_of(&cell);
    let session = Session {
        target: (0, NEXT.fetch_add(1, Ordering::Relaxed) as usize),
        local: pos,
        dimension: player_dim(host, player),
        held_item,
        last_center: pos.map(|x| f64::from(x) + 0.5),
        ground: Some(Box::new(Ground { entity, cell })),
    };
    begin(host, player, session, frequencies)
}

pub(super) fn commit(
    host: &mut dyn ServerHost,
    uuid: u128,
    entity: BlockEntityRef,
    key: u8,
    slot: u8,
    item: &str,
) -> bool {
    let Some(mut data) = entity.data(&*host) else {
        return false;
    };
    // Reassigning an identical item must preserve any components on the saved stack.
    let Ok(previous) = bindings::read(&data) else {
        return false;
    };
    if previous
        .get(usize::from(key))
        .map_or("", |pair| &pair[usize::from(slot)])
        == item
    {
        return false;
    }
    if bindings::set(&mut data, key.into(), slot.into(), item).is_err() {
        return false;
    }
    let Ok(pairs) = bindings::read(&data) else {
        return false;
    };
    if entity.replace_data(host, data) != Ok(true) {
        return false;
    }
    let mut state = lock();
    let Some(ground) = state
        .typewriters
        .get_mut(&uuid)
        .and_then(|s| s.ground.as_mut())
        .filter(|g| g.entity == entity)
    else {
        return false;
    };
    ground.cell.typewriter_frequencies = pairs;
    true
}

// Only a rollback can transfer control to a fresh block entity generation.
// An ordinary break and replacement must invalidate the previous user's keys.
pub(in crate::server) fn lifting(
    host: &dyn ServerHost,
    level: LevelRef,
    state: &State,
    dimension: &str,
    positions: &[Pos],
) -> Vec<(u128, Pos)> {
    state
        .typewriters
        .iter()
        .filter_map(|(&uuid, s)| {
            let g = s.ground.as_ref()?;
            (s.dimension == dimension
                && positions.contains(&s.local)
                && host.block_entity(level, s.local) == Some(g.entity))
            .then_some((uuid, s.local))
        })
        .collect()
}

pub(in crate::server) fn rolled_back(
    host: &dyn ServerHost,
    level: LevelRef,
    users: &[(u128, Pos)],
) {
    for &(uuid, pos) in users {
        if let Some(entity) = host.block_entity(level, pos)
            && live(host, entity)
            && let Some(ground) = lock()
                .typewriters
                .get_mut(&uuid)
                .and_then(|s| s.ground.as_mut())
        {
            ground.entity = entity;
        }
    }
}
