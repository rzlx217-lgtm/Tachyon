//! Listen to committed level writes (including mining machines). During a
//! write the level is read-only, so recheck each opening at the next tick.
use super::*;
use aeronautics_physics::gust::{Sample, airtight, breach};
use mod_api::{BlockPart, LevelRef};
use std::cell::Cell as Counter;
use std::collections::BTreeSet;

thread_local! { static MOVING: Counter<usize> = const { Counter::new(0) }; }

pub(super) struct Moving;

pub(super) fn transfer_in_progress() -> bool {
    MOVING.get() != 0
}

pub(super) fn moving_blocks() -> Moving {
    MOVING.set(MOVING.get() + 1);
    Moving
}

impl Drop for Moving {
    fn drop(&mut self) {
        MOVING.set(MOVING.get() - 1);
    }
}

struct Skin;

pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    r.block_part_tag("aeronautics:airtight", Skin);
}

// An assembly runs inside a transfer. Do not take the vessel lock from
// synchronous level callbacks or mistake a rollback for a puncture.
type Openings = HashMap<&'static str, BTreeSet<Pos>>;
fn pending() -> MutexGuard<'static, Openings> {
    static PENDING: LazyLock<Mutex<Openings>> = LazyLock::new(Mutex::default);
    PENDING.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn clear() {
    pending().clear();
}

fn queue(dimension: &'static str, pos: Pos) {
    if MOVING.get() == 0 {
        let mut map = pending();
        let list = map.entry(dimension).or_default();
        if list.len() < MAX_BLOCKS {
            list.insert(pos);
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for Skin {
    fn on_block_state_change(
        &self,
        level: mod_api::LevelSide<'_>,
        event: &mut mod_api::OnBlockStateChangeEvent,
    ) {
        if let mod_api::LevelSide::Server(level) = level
            && event.state == event.old
            && !level.state_block(event.new).is_some_and(airtight)
        {
            queue(
                event.dimension.key().id(),
                [event.pos.x, event.pos.y, event.pos.z],
            );
        }
    }
}

pub(super) fn tick(host: &mut dyn ServerHost, level: LevelRef, dimension: &str) {
    let Some(holes) = pending().remove(dimension) else {
        return;
    };
    // Bound level reads per tick even when a large wool structure is mined.
    let mut cache = HashMap::new();
    let mut seen = HashSet::new();
    for hole in holes {
        let mut sample = |p| {
            if let Some(&old) = cache.get(&p) {
                return Some(old);
            }
            if cache.len() >= MAX_BLOCKS * 4 || !level.is_loaded(host, p) {
                return None;
            }
            let state = level.block_state(host, p)?;
            let text = host.block_state_string(state)?;
            let id = text.split('[').next()?;
            let cell = match id {
                "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" => Sample::Air,
                "aeronautics:steam_vent" => {
                    Sample::Volume(steam_vent::world_output(host, level, p)?)
                }
                "aeronautics:adjustable_burner" => {
                    let (_, _, powered, variant) = parse_state_props(&text);
                    // Stationary burners use the same starting heat as assembly.
                    let heat = lock()
                        .burner_heat
                        .get(&(dimension.to_owned(), p))
                        .copied()
                        .unwrap_or(if !powered {
                            0
                        } else if variant == "soulful" {
                            14
                        } else {
                            8
                        });
                    let amount = host
                        .block_entity(level, p)
                        .and_then(|be| be.data(host))
                        .map_or(aeronautics_physics::buoyancy::BURNER_CAPACITY, |data| {
                            burner::volume(crate::interact::VALUE_HOT_AIR, &data)
                        });
                    Sample::Volume(f64::from(amount * i32::from(heat.min(15))) / 15.)
                }
                _ if airtight(id) => Sample::Skin,
                _ => Sample::Solid,
            };
            cache.insert(p, cell);
            Some(cell)
        };
        if let Some((heater, jets)) = breach(hole, &mut sample)
            && seen.insert(heater)
        {
            for jet in jets {
                crate::fx::gust(host, level, jet.center(), jet.outward.unit());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transfers_do_not_queue_air_bursts_even_in_nested_rollback() {
        let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
        const DIM: &str = "test:gust_transfer";
        let p = [1, 2, 3];
        {
            let _lift = moving_blocks();
            {
                let _undo = moving_blocks();
                queue(DIM, p);
            }
            queue(DIM, p);
        }
        assert!(!pending().contains_key(DIM));
        queue(DIM, p);
        queue(DIM, p);
        assert_eq!(pending().remove(DIM).unwrap(), BTreeSet::from([p]));
    }
}
