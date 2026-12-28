//! One straight axle and one small side cog. Power varies the mesh, while the
//! two shaft ends keep the same RPM. Both representations preserve Signal.
use super::{CargoBlock, CreateState, Pos, Text};
use create_kinetics::Axis;
use mod_api::{BlockEntityPart, BlockPart, BlockUpdateFlags, Compound, ServerHost, Tag};

pub(crate) const BLOCK: &str = "simulated:analog_transmission";

pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    let kind = r
        .block_entity_type("analog_transmission")
        .blocks(&[BLOCK])
        .build();
    r.block_entity_part(&kind, Transmission)
        .expect("analog transmission block entity");
}

pub(super) fn initial() -> Compound {
    Compound::from([
        ("Signal".into(), Tag::Int(0)),
        ("Oversaturated".into(), Tag::Byte(0)),
    ])
}

fn update(data: &mut Compound, signal: u8, oversaturated: bool) -> bool {
    let strength = Tag::Int(i32::from(signal.min(15)));
    let overload = Tag::Byte(i8::from(oversaturated));
    if data.get(&"Signal".into()) == Some(&strength)
        && data.get(&"Oversaturated".into()) == Some(&overload)
    {
        return false;
    }
    data.insert("Signal".into(), strength);
    data.insert("Oversaturated".into(), overload);
    true
}

fn set_power(state: &mut CreateState, signal: u8) -> bool {
    if state.flag("powered") == (signal != 0) {
        return false;
    }
    state.set("powered", if signal != 0 { "true" } else { "false" });
    true
}

pub(super) fn tick_vessel(
    mut cargo: CargoBlock,
    signal: u8,
    oversaturated: bool,
) -> Result<Option<CargoBlock>, Text> {
    let mut data = cargo.data()?.unwrap_or_default();
    let mut state = CreateState::parse(&cargo.state);
    let changed = update(&mut data, signal, oversaturated);
    if set_power(&mut state, signal) {
        cargo.state = state.text();
    } else if !changed {
        return Ok(None);
    }
    cargo.replace_data(&data)?;
    Ok(Some(cargo))
}

pub(super) fn tick_world(host: &mut dyn ServerHost, pos: Pos, data: &mut Compound) -> Option<bool> {
    let dim = host.dimension();
    let level = host.level(dim)?;
    let block = level.block_state(&*host, pos)?;
    let mut state = CreateState::parse(&host.block_state_string(block)?);
    if state.name != BLOCK {
        return None;
    }
    let axis = Axis::from_name(state.get("axis")?)?;
    let signal = level.best_neighbor_signal(&*host, pos)?.clamp(0, 15) as u8;
    if set_power(&mut state, signal) {
        let next = host.block_state_id(&state.text())?;
        if level.set_block(host, pos, next, BlockUpdateFlags::CLIENTS) != Ok(true) {
            return None;
        }
    }
    let oversaturated = mod_create::report_analog_transmission(dim, pos, axis, signal);
    let changed = update(data, signal, oversaturated);
    if changed {
        host.block_entity_sync(pos);
    }
    Some(changed)
}

struct Transmission;
#[mod_api::horizon_part]
impl BlockPart for Transmission {}
#[mod_api::horizon_part]
impl BlockEntityPart for Transmission {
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
        if tick_world(host, event.pos, &mut event.entity.nbt) != Some(true) {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }
    fn block_entity_update_tag(
        &self,
        event: &mut mod_api::BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut data = initial();
        let signal = super::sublevel::number(&event.entity.nbt, "Signal")
            .unwrap_or_default()
            .clamp(0, 15);
        let oversaturated =
            super::sublevel::number(&event.entity.nbt, "Oversaturated").unwrap_or_default() != 0;
        update(&mut data, signal as u8, oversaturated);
        Some(data)
    }
}
