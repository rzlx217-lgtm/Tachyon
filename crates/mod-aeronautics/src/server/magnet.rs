//! Stationary magnets report their measured signal once per server tick. A vessel
//! takes its power from the onboard network, even immediately after assembly.
use super::{CargoBlock, CreateState, Pos, Text, lock};
pub(crate) use aeronautics_physics::redstone_magnet::BLOCK_ID as BLOCK;
use aeronautics_physics::redstone_magnet::Magnet;
use mod_api::{
    BlockEntityPart, BlockEntityRef, BlockPart, BlockUpdateFlags, Compound, LevelRef, ServerHost,
    Tag,
};

pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    let kind = r
        .block_entity_type("redstone_magnet")
        .blocks(&[BLOCK])
        .build();
    r.block_entity_part(&kind, RedstoneMagnet)
        .expect("redstone magnet block entity");
}

pub(super) fn initial() -> Compound {
    Compound::from([
        ("IsPowered".into(), Tag::Byte(0)),
        ("SignalStrength".into(), Tag::Int(0)),
    ])
}

fn write_power(data: &mut Compound, signal: u8) -> bool {
    let strength = Tag::Int(i32::from(signal.min(15)));
    let powered = Tag::Byte(i8::from(signal > 0));
    if data.get(&"SignalStrength".into()) == Some(&strength)
        && data.get(&"IsPowered".into()) == Some(&powered)
    {
        return false;
    }
    data.insert("SignalStrength".into(), strength);
    data.insert("IsPowered".into(), powered);
    true
}

fn set_powered(state: &mut CreateState, signal: u8) -> bool {
    if state.flag("powered") == (signal > 0) {
        return false;
    }
    state.set("powered", if signal > 0 { "true" } else { "false" });
    true
}

pub(super) fn tick_vessel(mut cargo: CargoBlock, signal: u8) -> Result<Option<CargoBlock>, Text> {
    let mut data = cargo.data()?.unwrap_or_default();
    let mut state = CreateState::parse(&cargo.state);
    let changed = write_power(&mut data, signal);
    if set_powered(&mut state, signal) {
        cargo.state = state.text();
    } else if !changed {
        return Ok(None);
    }
    cargo.replace_data(&data)?;
    Ok(Some(cargo))
}

#[derive(Clone, Copy)]
pub(super) struct Reading {
    holder: BlockEntityRef,
    signal: u8,
}

pub(super) fn tick_world(host: &mut dyn ServerHost, pos: Pos, data: &mut Compound) -> bool {
    let Some(level) = host.level(host.dimension()) else {
        return false;
    };
    let Some(block) = level.block_state(&*host, pos) else {
        return false;
    };
    let Some(text) = host.block_state_string(block) else {
        return false;
    };
    let mut state = CreateState::parse(&text);
    if state.name != BLOCK {
        return false;
    }
    let Some(raw) = level.best_neighbor_signal(&*host, pos) else {
        return false;
    };
    let signal = raw.clamp(0, 15) as u8;
    if set_powered(&mut state, signal) {
        let Some(next) = host.block_state_id(&state.text()) else {
            return false;
        };
        if level.set_block(host, pos, next, BlockUpdateFlags::CLIENTS) != Ok(true) {
            return false;
        }
    }
    if signal > 0
        && let Some(holder) = host.block_entity_identity(level, pos)
    {
        lock()
            .ground_magnets
            .entry(level)
            .or_default()
            .insert(pos, Reading { holder, signal });
    } else if let Some(readings) = lock().ground_magnets.get_mut(&level) {
        readings.remove(&pos);
    }
    if !write_power(data, signal) {
        return false;
    }
    host.block_entity_sync(pos);
    true
}

/// Recheck the holder and the direction after all block-entity ticks. An anchor
/// removed, unloaded or lifted onto a vessel since its tick cannot exert a force.
pub(super) fn take_ground(host: &dyn ServerHost, level: LevelRef) -> Vec<Magnet> {
    let Some(readings) = lock().ground_magnets.remove(&level) else {
        return Vec::new();
    };
    readings
        .into_iter()
        .filter_map(|(pos, reading)| {
            if !level.is_loaded(host, pos) || host.block_entity(level, pos) != Some(reading.holder)
            {
                return None;
            }
            let state =
                CreateState::parse(&host.block_state_string(level.block_state(host, pos)?)?);
            if state.name != BLOCK || !state.flag("powered") {
                return None;
            }
            Some(Magnet {
                position: pos.map(|n| f64::from(n) + 0.5),
                axis: state.dir("facing")?.normal().map(f64::from),
                signal: reading.signal,
            })
        })
        .collect()
}

struct RedstoneMagnet;
#[mod_api::horizon_part]
impl BlockPart for RedstoneMagnet {}
#[mod_api::horizon_part]
impl BlockEntityPart for RedstoneMagnet {
    fn block_entity(
        &self,
        _: mod_api::LevelSide<'_>,
        _: &mut mod_api::BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(initial())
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
    fn block_entity_update_tag(
        &self,
        event: &mut mod_api::BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut data = initial();
        let signal = super::sublevel::number(&event.entity.nbt, "SignalStrength")
            .unwrap_or_default()
            .clamp(0, 15);
        write_power(&mut data, signal as u8);
        Some(data)
    }
}
