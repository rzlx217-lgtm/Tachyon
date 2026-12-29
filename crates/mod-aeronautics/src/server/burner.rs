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
) -> Option<Result<(), Text>> {
    if !matches!(hit.block_id.as_str(), BLOCK | super::steam_vent::BLOCK) {
        return None;
    }
    let stack = host
        .living(player.entity())?
        .equipment(host, super::EquipmentSlot::MainHand)?;
    let (wanted, sound) = variant(host, &hit.block_id, stack.item())?;
    if stack.item().id(host) != held_id || !may_change_variant(host, player) {
        return Some(Err(error("write")));
    }
    Some(change_onboard(host, player, hit, wanted, sound))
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
