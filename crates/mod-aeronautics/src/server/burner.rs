//! Ground adjustable-burner redstone state and tagged fuel variant handling.
use super::lock;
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

pub(crate) fn tick(host: &mut dyn ServerHost, level: LevelRef, dimension: &str) {
    let Some(positions) = pending().remove(dimension) else {
        return;
    };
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
            lock().burner_heat.remove(&(dimension.to_owned(), pos));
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
        let mut state_data = lock();
        if heat == 0 {
            state_data.burner_heat.remove(&(dimension.to_owned(), pos));
        } else {
            state_data
                .burner_heat
                .insert((dimension.to_owned(), pos), heat);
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

pub(crate) fn use_item_on(
    host: &mut dyn ServerHost,
    event: &mut UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    let item = event.click.stack?.item();
    let wanted = if item_in_tag(host, item, "aeronautics:burner_fire") {
        "fire"
    } else if item_in_tag(host, item, "minecraft:soul_fire_base_blocks") {
        "soulful"
    } else {
        return None;
    };
    let Some(player) = host.player(event.click.player) else {
        return Some(InteractionResult::Fail);
    };
    if !may_change_variant(host, player) {
        return Some(InteractionResult::Fail);
    }
    let pos = event.click.pos;
    let level = host.level(event.click.dimension.key().id())?;
    let mut state = CreateState::parse(&host.block_state_string(event.state)?);
    if state.name != BLOCK || state.get("variant") == Some(wanted) {
        return None;
    }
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
    let sound = if wanted == "fire" {
        "minecraft:block.netherrack.place"
    } else {
        "minecraft:block.soul_sand.place"
    };
    let _ = level.play_sound(
        host,
        sound,
        pos.map(|n| f64::from(n) + 0.5),
        SoundSource::Blocks,
        1.0,
        1.0,
    );
    Some(InteractionResult::Success)
}
