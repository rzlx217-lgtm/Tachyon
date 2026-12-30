//! Ground adjustable-burner redstone and variant selection for both gas emitters.
use super::{ServerMsg, Text, error, lock};
use aeronautics_physics::Pos;
use create_kinetics::rules::contraption::State as CreateState;
use mod_api::{
    BlockUpdateFlags, Identifier, InteractionResult, LevelRef, RandomSource, ServerHost,
    SoundSource, UseItemOnEvent,
};
use std::collections::{BTreeSet, HashMap};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

pub(crate) const BLOCK: &str = "aeronautics:adjustable_burner";
type Pending = HashMap<&'static str, BTreeSet<Pos>>;
static PENDING: LazyLock<Mutex<Pending>> = LazyLock::new(Mutex::default);

fn pending() -> MutexGuard<'static, Pending> {
    PENDING.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn clear() {
    pending().clear();
}

pub(crate) fn queue(dimension: &'static str, pos: Pos) {
    pending().entry(dimension).or_default().insert(pos);
}

pub(crate) fn tick(host: &mut dyn ServerHost, level: LevelRef, dimension: &'static str) {
    let Some(positions) = pending().remove(dimension) else {
        return;
    };
    let mut heat_updates = Vec::new();
    for pos in positions {
        if !level.is_loaded(&*host, pos) {
            continue;
        }
        let Some(block) = level.block_state(&*host, pos) else {
            continue;
        };
        let Some(text) = host.block_state_string(block) else {
            continue;
        };
        let mut state = CreateState::parse(&text);
        if state.name != BLOCK {
            heat_updates.push((pos, None));
            continue;
        }

        let Some(signal) = level.best_neighbor_signal(&*host, pos) else {
            continue;
        };
        let heat = signal.clamp(0, 15) as u8;
        let was_powered = state.flag("powered");
        let powered = heat > 0;
        if was_powered != powered {
            state.set("powered", if powered { "true" } else { "false" });
            let Some(next) = host.block_state_id(&state.text()) else {
                continue;
            };
            if level.set_block(host, pos, next, BlockUpdateFlags::CLIENTS) != Ok(true) {
                continue;
            }
            let (event, volume, pitch) = level
                .with_random(host, |rng| {
                    let volume = 0.125 + rng.next_float() * 0.125;
                    if powered {
                        (
                            "minecraft:item.firecharge.use",
                            volume,
                            0.75 - rng.next_float() * 0.25,
                        )
                    } else {
                        (
                            "minecraft:block.fire.extinguish",
                            volume,
                            1.1 - rng.next_float() * 0.2,
                        )
                    }
                })
                .unwrap_or_else(|| {
                    if powered {
                        ("minecraft:item.firecharge.use", 0.1875, 0.625)
                    } else {
                        ("minecraft:block.fire.extinguish", 0.1875, 1.0)
                    }
                });
            let _ = level.play_sound(
                host,
                event,
                pos.map(|n| f64::from(n) + 0.5),
                SoundSource::Blocks,
                volume,
                pitch,
            );
        }
        heat_updates.push((pos, (heat > 0).then_some(heat)));
    }

    // Only save once per dimension, even when many burners share a redstone line.
    // Keep the last committed heat until the write succeeds, then publish the map.
    let mut next = {
        let state = lock();
        heat_updates.retain(|&(pos, heat)| {
            state.burner_heat.get(&(dimension.to_owned(), pos)).copied() != heat
        });
        if heat_updates.is_empty() {
            return;
        }
        state.clone()
    };
    for &(pos, heat) in &heat_updates {
        let key = (dimension.to_owned(), pos);
        if let Some(heat) = heat {
            next.burner_heat.insert(key, heat);
        } else {
            next.burner_heat.remove(&key);
        }
    }
    if super::persist(host, &next).is_ok() {
        lock().burner_heat = next.burner_heat;
    } else {
        for (pos, _) in heat_updates {
            queue(dimension, pos);
        }
    }
}

pub(crate) fn initial() -> mod_api::Compound {
    mod_api::Compound::from([(
        "ScrollValue".into(),
        mod_api::Tag::Int(aeronautics_physics::buoyancy::BURNER_CAPACITY),
    )])
}

pub(super) fn tick_vessel(mut cargo: super::CargoBlock, signal: u8) -> Option<super::CargoBlock> {
    let mut state = CreateState::parse(&cargo.state);
    let powered = signal > 0;
    if state.flag("powered") == powered {
        return None;
    }
    state.set("powered", if powered { "true" } else { "false" });
    cargo.state = state.text();
    Some(cargo)
}

pub(crate) fn volume(kind: u8, data: &mod_api::Compound) -> i32 {
    if kind == crate::interact::VALUE_STEAM {
        return super::steam_vent::volume(data);
    }
    let max = aeronautics_physics::buoyancy::BURNER_CAPACITY;
    super::sublevel::number(data, "ScrollValue")
        .unwrap_or(max)
        .clamp(crate::interact::HOT_AIR_STEP, max)
}

pub(super) fn configure(kind: u8, data: &mut mod_api::Compound, value: i32) -> bool {
    if !crate::interact::ground_range(kind).is_some_and(|r| r.contains(&value))
        || value % crate::interact::ground_step(kind) != 0
        || volume(kind, data) == value
    {
        return false;
    }
    data.insert("ScrollValue".into(), mod_api::Tag::Int(value));
    true
}
pub(super) fn set_onboard(
    host: &mut dyn ServerHost,
    player: mod_api::PlayerRef,
    dim: &str,
    id: u64,
    index: usize,
    kind: u8,
    value: i32,
) {
    use super::{
        ServerMsg, broadcast_msg, check_vessel_sight, grabber_of, held_item_id, lock, persist,
        pilot, sublevel,
    };
    use crate::interact::{gas_panel, gas_tool, raycast_vessel_blocks};
    if player.may_build(host) != Some(true)
        || player.is_secondary_use_active(host) == Some(true)
        || !gas_tool(&held_item_id(host, player))
    {
        return;
    }
    let Some(level) = host.level(dim) else { return };
    let Some((eye, look)) = pilot::eye_and_look(host, player) else {
        return;
    };
    let reach = if player.game_mode(host).is_some_and(|m| m as i32 == 1) {
        5.
    } else {
        4.5
    };
    // The vessel may have moved since the GUI opened. Resolve the frontmost
    // shape again before changing the saved machine or sounding feedback.
    let hit = {
        let state = lock();
        let nearby: Vec<_> = state
            .vessels
            .values()
            .filter(|v| v.dimension == dim)
            .map(|v| (v.body.id, &v.body))
            .collect();
        raycast_vessel_blocks(&nearby, eye, look, reach)
    };
    let Some(hit) = hit else { return };
    if hit.vessel_id != id
        || hit.block_index != index
        || crate::interact::gas_kind(&hit.block_id) != Some(kind)
        || !gas_panel(kind, hit.local, hit.local_point)
        || check_vessel_sight(host, player, level, &hit).is_err()
    {
        return;
    }
    let mut next = lock().clone();
    let Some(v) = next.vessels.get_mut(&id) else {
        return;
    };
    let Some(cargo) = v.cargo.get_mut(index) else {
        return;
    };
    let Ok(Some(mut data)) = cargo.data() else {
        return;
    };
    if !configure(kind, &mut data, value)
        || cargo.replace_data(&data).is_err()
        || sublevel::project(&mut v.body.blocks[index], cargo).is_err()
    {
        return;
    }
    cargo.revision = cargo.revision.wrapping_add(1);
    let at = v.body.local_to_world(hit.local.map(|n| f64::from(n) + 0.5));
    let snap = v.snapshot(grabber_of(&next.grabs, id));
    if persist(host, &next).is_err() {
        return;
    }
    *lock() = next;
    broadcast_msg(host, &ServerMsg::Snapshot(snap));
    let _ = level.play_sound(
        host,
        "minecraft:block.lever.click",
        at,
        SoundSource::Blocks,
        0.45,
        1.2,
    );
}

fn item_in_tag(host: &dyn ServerHost, item: mod_api::ItemKey, tag: &str) -> bool {
    let Some(id) = Identifier::parse(tag).ok() else {
        return false;
    };
    let Some(key) = host.tags().key(&id) else {
        return false;
    };
    host.tags().is_in_tag(item, key).unwrap_or(false)
}

pub(super) fn may_change_variant(host: &dyn ServerHost, player: mod_api::PlayerRef) -> bool {
    player.may_build(host) == Some(true)
}

fn variant(
    host: &dyn ServerHost,
    block: &str,
    item: mod_api::ItemKey,
) -> Option<(&'static str, &'static str)> {
    Some(match block {
        BLOCK if item_in_tag(host, item, "aeronautics:burner_fire") => {
            ("fire", "minecraft:block.netherrack.place")
        }
        BLOCK if item_in_tag(host, item, "minecraft:soul_fire_base_blocks") => {
            ("soulful", "minecraft:block.soul_sand.place")
        }
        super::steam_vent::BLOCK => {
            // Native packs may supply the sheets without the common item tags.
            let id = item.id(host);
            let variant = if item_in_tag(host, item, "c:plates/gold") || id == "create:golden_sheet"
            {
                "gold"
            } else if item_in_tag(host, item, "c:plates/iron") || id == "create:iron_sheet" {
                "iron"
            } else {
                return None;
            };
            (variant, "minecraft:block.copper.place")
        }
        _ => return None,
    })
}

pub(crate) fn use_item_on(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    let item = event.click.stack?.item();
    let pos = event.click.pos;
    let level = host.level(event.click.dimension.key().id())?;
    let current = level.block_state(&*host, pos)?;
    let mut state = CreateState::parse(&host.block_state_string(current)?);
    let (wanted, sound) = variant(host, &state.name, item)?;
    if state.get("variant") == Some(wanted) {
        return None;
    }
    let Some(player) = host.player(event.click.player) else {
        return Some(InteractionResult::Fail);
    };
    if !may_change_variant(host, player) {
        return Some(InteractionResult::Fail);
    }
    // Both blocks use the item as a selector in both game modes.
    state.set("variant", wanted);
    let next = host.block_state_id(&state.text())?;
    if level.set_block(
        host,
        pos,
        next,
        BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS,
    ) != Ok(true)
    {
        return Some(InteractionResult::Fail);
    }
    let _ = level.play_sound(
        host,
        sound,
        pos.map(f64::from),
        SoundSource::Blocks,
        1.0,
        1.0,
    );
    Some(InteractionResult::Success)
}

// A matching selector also owns a repeat click. Falling through here would
// change the ship-wide burner heat when the requested finish is already set.
pub(super) fn onboard(
    host: &mut dyn ServerHost,
    player: mod_api::PlayerRef,
    hit: &crate::interact::VesselHit,
    held_id: &str,
    hand: mod_api::Hand,
) -> Option<Result<(), Text>> {
    if !matches!(hit.block_id.as_str(), BLOCK | super::steam_vent::BLOCK) {
        return None;
    }
    let living = host.living(player.entity())?;
    let (stack, fallback) = match hand {
        mod_api::Hand::Main => {
            // Empty-space interaction arrives through the main-hand packet.
            // Let an offhand selector claim that click before a heat cycle.
            if let Some(main) = living.equipment(host, super::EquipmentSlot::MainHand) {
                (main, false)
            } else if held_id.is_empty() {
                (living.equipment(host, super::EquipmentSlot::OffHand)?, true)
            } else {
                return None;
            }
        }
        mod_api::Hand::Off => (
            living.equipment(host, super::EquipmentSlot::OffHand)?,
            false,
        ),
    };
    let (wanted, sound) = variant(host, &hit.block_id, stack.item())?;
    if (!fallback && stack.item().id(host) != held_id) || !may_change_variant(host, player) {
        return Some(Err(error("write")));
    }
    Some(change_onboard(host, player, hit, wanted, sound))
}

/// Offhand hooks only select a finish. They must never invoke a main-hand
/// machine interaction or consume another item's placement on a miss.
pub(super) fn offhand(
    host: &mut dyn ServerHost,
    uuid: u128,
    held: mod_api::ItemKey,
    terrain: Option<[f64; 3]>,
) -> bool {
    if variant(host, BLOCK, held).is_none()
        && variant(host, super::steam_vent::BLOCK, held).is_none()
    {
        return false;
    }
    let Some(player) = host.player(uuid) else {
        return false;
    };
    let Some((eye, look)) = super::pilot::eye_and_look(host, player) else {
        return false;
    };
    let dim = super::player_dim(host, player);
    let reach: f64 = if player.game_mode(host).is_some_and(|m| m as i32 == 1) {
        5.
    } else {
        4.5
    };
    let reach = terrain.map_or(reach, |point| {
        reach.min(super::v_len(super::v_sub(point, eye)))
    });
    let hit = {
        let state = lock();
        let nearby: Vec<_> = state
            .vessels
            .values()
            .filter(|v| v.dimension == dim)
            .map(|v| (v.body.id, &v.body))
            .collect();
        crate::interact::raycast_vessel_blocks(&nearby, eye, look, reach)
    };
    let Some(hit) = hit else { return false };
    let id = held.id(host);
    let Some(result) = onboard(host, player, &hit, &id, mod_api::Hand::Off) else {
        return false;
    };
    if let Err(message) = result {
        super::tell_error(host, uuid, message);
    }
    true
}

fn change_onboard(
    host: &mut dyn ServerHost,
    player: mod_api::PlayerRef,
    hit: &crate::interact::VesselHit,
    wanted: &str,
    sound: &str,
) -> Result<(), Text> {
    let dim = super::player_dim(host, player);
    let level = host.level(&dim).ok_or_else(|| error("unloaded"))?;
    super::check_vessel_sight(host, player, level, hit)?;
    let mut next = lock().clone();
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
        .filter(|c| c.id == hit.block_id && c.local == hit.local)
        .ok_or_else(|| error("missing"))?;
    let cargo = vessel
        .cargo
        .get_mut(hit.block_index)
        .ok_or_else(|| error("cargo"))?;
    let mut state = CreateState::parse(&cargo.state);
    if state.name != cell.id {
        return Err(error("cargo"));
    }
    if state.get("variant") == Some(wanted) {
        return Ok(());
    }
    state.set("variant", wanted);
    let key = host
        .block_state_id(&state.text())
        .ok_or_else(|| error("state"))?;
    cargo.state = host.block_state_string(key).ok_or_else(|| error("state"))?;
    cargo.revision = cargo.revision.wrapping_add(1);
    super::sublevel::project(cell, cargo)?;
    let center = hit.local.map(|n| f64::from(n) + 0.5);
    let point = vessel.body.local_to_world(crate::solid::rotor_point(
        crate::interact::body_rotors(&vessel.body)
            .get(&hit.block_index)
            .copied(),
        center,
    ));
    let snapshot = vessel.snapshot(super::grabber_of(&next.grabs, hit.vessel_id));
    super::persist(host, &next)?;
    *lock() = next;
    super::broadcast_msg(host, &ServerMsg::Snapshot(snapshot));
    let _ = level.play_sound(host, sound, point, SoundSource::Blocks, 1.0, 1.0);
    Ok(())
}
