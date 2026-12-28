//! Keep the linear chaser at the connector's current address. Imported
//! connectors also mirror it into their existing Java block entity payload.
use super::*;
use crate::net::DockFoot;

pub(super) fn imported_value(data: &Compound) -> Option<f32> {
    imported(data)?;
    let Tag::Float(value) = data.get(&"Feet".into())? else {
        return None;
    };
    let value = f32::from_bits(*value);
    (0.0..=1.0).contains(&value).then_some(value)
}

fn insert(state: &mut State, dim: &str, foot: DockFoot) -> bool {
    let feet = state.dock_feet.entry(dim.into()).or_default();
    let Err(index) = feet.binary_search_by_key(&foot.0, |f| f.0) else {
        return false;
    };
    feet.insert(index, foot);
    true
}

// A native chaser or settled lock takes precedence over older chunk data.
pub(super) fn seed(state: &mut State, dim: &str, end: Address, value: f32) {
    if value > 0.
        && !state
            .dock_clamps
            .get(dim)
            .is_some_and(|set| set.contains(&end))
        && insert(state, dim, (end, value, false))
    {
        state
            .dock_foot_updates
            .entry(dim.into())
            .or_default()
            .insert(end);
    }
}

pub(super) fn restore_vessels(state: &mut State) {
    let mut imported = Vec::new();
    for (&id, vessel) in &state.vessels {
        for (cell, cargo) in vessel.body.blocks.iter().zip(&vessel.cargo) {
            if cell.id == BASE
                && let Ok(Some(data)) = cargo.data()
                && let Some(value) = imported_value(&data)
            {
                imported.push((vessel.dimension.clone(), (id, cell.local), value));
            }
        }
    }
    for (dim, end, value) in imported {
        seed(state, &dim, end, value);
    }
}

pub(super) fn remove(state: &mut State, dim: &str, end: Address) -> Option<f32> {
    let locked = state
        .dock_clamps
        .get_mut(dim)
        .is_some_and(|set| set.remove(&end));
    let moving = state.dock_feet.get_mut(dim).and_then(|feet| {
        let i = feet.binary_search_by_key(&end, |f| f.0).ok()?;
        Some(feet.remove(i).1)
    });
    if locked || moving.is_some() {
        state
            .dock_foot_updates
            .entry(dim.into())
            .or_default()
            .insert(end);
    }
    moving.or(locked.then_some(1.))
}

// Both addresses are changed in the pending world save. A failed transfer
// discards these changes and the queued corrections with it.
pub(super) fn transfer(
    state: &mut State,
    dim: &str,
    from: Address,
    to: Address,
    data: Option<&Compound>,
) -> f32 {
    // Removing the joint also removes the only saved indication that the
    // opposite end was fully closed. Persist its starting value before the
    // first release tick, including a save/reload inside that interval.
    if let Some(peer) = state.dock_locks.get(dim).and_then(|locks| {
        locks.iter().find_map(|&[a, b]| {
            if a == from {
                Some(b)
            } else if b == from {
                Some(a)
            } else {
                None
            }
        })
    }) && state
        .dock_clamps
        .get(dim)
        .is_some_and(|set| set.contains(&peer))
        && let Some(value) = remove(state, dim, peer)
    {
        seed(state, dim, peer, value);
    }
    let value = remove(state, dim, from)
        .or_else(|| data.and_then(imported_value))
        .unwrap_or_default();
    remove(state, dim, to);
    seed(state, dim, to, value);
    value
}

fn write_vessel(state: &mut State, dim: &str, (id, pos): Address, value: f32) {
    let Some(vessel) = state.vessels.get_mut(&id).filter(|v| v.dimension == dim) else {
        return;
    };
    let Some(i) = vessel
        .body
        .blocks
        .iter()
        .position(|b| b.local == pos && b.id == BASE)
    else {
        return;
    };
    let cargo = &mut vessel.cargo[i];
    if let Ok(Some(mut data)) = cargo.data()
        && imported_value(&data).is_some()
    {
        data.insert("Feet".into(), Tag::Float(value.to_bits()));
        if cargo.replace_data(&data).is_err() {
            log::debug!("Aeronautics: dock feet save failed for ship {id} at {pos:?}");
        }
    }
}

pub(super) fn write_ground(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &str,
    ground: &[DockFoot],
) {
    for &(end, value, locked) in ground {
        let pos = end.1;
        if !level.is_loaded(&*host, pos) {
            insert(&mut lock(), dim, (end, value, locked));
            continue;
        }
        let Some(entity) = host.block_entity(level, pos) else {
            continue;
        };
        let Some(old) = entity.data(&*host).as_ref().and_then(imported_value) else {
            continue;
        };
        if old != value
            && read(host, level, pos).is_some_and(|b| b.name == BASE)
            && entity.merge_data(
                host,
                Compound::from([("Feet".into(), Tag::Float(value.to_bits()))]),
            ) != Ok(true)
        {
            insert(&mut lock(), dim, (end, value, locked));
        }
    }
}

// Settled values are implicit in the locks. A reversal starts from the last
// linear value. Only imports and address changes need client corrections.
pub(super) fn advance(
    state: &mut State,
    dim: &str,
    previous: &Clamps,
    current: &Clamps,
) -> (Vec<DockFoot>, Vec<DockFoot>) {
    let mut feet = state.dock_feet.remove(dim).unwrap_or_default();
    let saved = feet.len();
    for &end in previous.symmetric_difference(current) {
        if feet[..saved].binary_search_by_key(&end, |f| f.0).is_err() {
            let locked = current.contains(&end);
            feet.push((end, if locked { 0. } else { 1. }, locked));
        }
    }
    let mut ground = Vec::new();
    let mut updates = Vec::new();
    let mut dirty = state.dock_foot_updates.remove(dim).unwrap_or_default();
    feet.retain_mut(|(end, value, locked)| {
        *locked = current.contains(end);
        *value = crate::net::advance_foot(*value, *locked);
        let sample = (*end, *value, *locked);
        if dirty.remove(end) {
            updates.push(sample);
        }
        if end.0 == 0 {
            ground.push(sample);
        } else {
            write_vessel(state, dim, *end, *value);
        }
        *value > 0. && *value < 1.
    });
    updates.extend(dirty.into_iter().map(|end| (end, 0., false)));
    updates.sort_unstable_by_key(|f| f.0);
    if !feet.is_empty() {
        feet.sort_unstable_by_key(|f| f.0);
        state.dock_feet.insert(dim.into(), feet);
    }
    (ground, updates)
}
