//! A vent's redstone lamp reflects its own input. Its valve follows the
//! strongest input in the connected patch of vents over one Create tank.
use super::{
    CargoBlock, CreateState, Pos, RigidContraption, Text,
    sublevel::number,
    tanks::{controller, is_tank},
};
use create_kinetics::rules::fluid_tank::{MAX_HEIGHT, MAX_WIDTH};
use mod_api::{
    BlockEntityPart, BlockPart, BlockUpdateFlags, Compound, LevelRef, RandomSource, ServerHost,
    SoundSource, Tag,
};

pub(crate) const BLOCK: &str = "aeronautics:steam_vent";
const RAW: &str = "RawSignalStrength";
pub(super) const EFFECTIVE: &str = "SignalStrength";
struct Vent;

pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    let kind = r.block_entity_type("steam_vent").blocks(&[BLOCK]).build();
    r.block_entity_part(&kind, Vent)
        .expect("steam vent block entity");
}

pub(super) fn initial() -> Compound {
    Compound::from([(RAW.into(), Tag::Int(0)), (EFFECTIVE.into(), Tag::Int(0))])
}

pub(super) fn strength(data: &Compound, name: &str) -> u8 {
    number(data, name).unwrap_or_default().clamp(0, 15) as u8
}

pub(super) fn signal(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> Option<u8> {
    let data = host.block_entity(level, pos)?.data(host)?;
    Some(strength(&data, EFFECTIVE))
}

// A missing chunk means the last reading must survive until we can see the
// whole group again. A removed tank, by contrast, closes the valve.
fn tank_at(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> Option<Option<Compound>> {
    if !level.is_loaded(host, pos) {
        return None;
    }
    let state = level.block_state(host, pos)?;
    if !is_tank(host.block_state_string(state)?.split('[').next()?) {
        return Some(None);
    }
    Some(Some(host.block_entity(level, pos)?.data(host)?))
}

fn group_signal(
    pos: Pos,
    raw: u8,
    tank: impl Fn(Pos) -> Option<Option<Compound>>,
    vent: impl Fn(Pos) -> Option<Option<u8>>,
) -> Option<u8> {
    let [x, y, z] = pos;
    let below = [x, y - 1, z];
    let Some(part) = tank(below)? else {
        return Some(0);
    };
    let origin = controller(&part, below)?;
    let [ox, oy, oz] = origin;
    let dx = x.checked_sub(ox)?;
    let dz = z.checked_sub(oz)?;
    let dy = y.checked_sub(oy)?;
    if !(0..MAX_WIDTH).contains(&dx)
        || !(0..MAX_WIDTH).contains(&dz)
        || !(1..=MAX_HEIGHT).contains(&dy)
    {
        return Some(0);
    }
    let root = if origin == below {
        part
    } else {
        let Some(root) = tank(origin)? else {
            return Some(0);
        };
        root
    };
    let width = number(&root, "Size").unwrap_or(1);
    if controller(&root, origin)? != origin
        || !(1..=MAX_WIDTH).contains(&width)
        || dx >= width
        || dz >= width
        || dy != number(&root, "Height").unwrap_or(1)
    {
        return Some(0);
    }
    if width == 1 || raw == 15 {
        return Some(raw);
    }
    // The footprint is at most 3x3. Read the neighbours' live redstone so
    // the result does not depend on their block-entity tick order.
    let mut max = raw;
    let mut seen = 0u16;
    let mut stack = vec![(dx, dz)];
    while let Some((a, b)) = stack.pop() {
        if !(0..width).contains(&a) || !(0..width).contains(&b) {
            continue;
        }
        let bit = 1 << (a * width + b);
        if seen & bit != 0 {
            continue;
        }
        seen |= bit;
        let p = [ox + a, y, oz + b];
        if p != pos {
            let Some(signal) = vent(p)? else { continue };
            let foot = [p[0], y - 1, p[2]];
            let Some(adjacent) = tank(foot)? else {
                continue;
            };
            if controller(&adjacent, foot)? != origin {
                continue;
            }
            max = max.max(signal);
            if max == 15 {
                break;
            }
        }
        stack.extend([(a - 1, b), (a + 1, b), (a, b - 1), (a, b + 1)]);
    }
    Some(max)
}

pub(super) fn tick_world(host: &mut dyn ServerHost, pos: Pos, data: &mut Compound) -> Option<bool> {
    let level = host.level(host.dimension())?;
    let block = level.block_state(host, pos)?;
    let mut state = CreateState::parse(&host.block_state_string(block)?);
    if state.name != BLOCK {
        return None;
    }
    let raw = level.best_neighbor_signal(host, pos)?.clamp(0, 15) as u8;
    let old = strength(data, EFFECTIVE);
    let effective = group_signal(
        pos,
        raw,
        |p| tank_at(host, level, p),
        |p| {
            if !level.is_loaded(host, p) {
                return None;
            }
            if host
                .block_state_string(level.block_state(host, p)?)?
                .split('[')
                .next()?
                != BLOCK
            {
                return Some(None);
            }
            Some(Some(level.best_neighbor_signal(host, p)?.clamp(0, 15) as u8))
        },
    )
    .unwrap_or(old);
    if state.flag("powered") != (raw > 0) {
        state.set("powered", if raw > 0 { "true" } else { "false" });
        let next = host.block_state_id(&state.text())?;
        if level.set_block(
            host,
            pos,
            next,
            BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS,
        ) != Ok(true)
        {
            return None;
        }
    }
    if number(data, RAW) == Some(i32::from(raw))
        && number(data, EFFECTIVE) == Some(i32::from(effective))
    {
        return Some(false);
    }
    data.insert(RAW.into(), Tag::Int(i32::from(raw)));
    data.insert(EFFECTIVE.into(), Tag::Int(i32::from(effective)));
    host.block_entity_sync(pos);
    transition(host, level, pos.map(|n| f64::from(n) + 0.5), old, effective);
    Some(true)
}

pub(super) fn transition(
    host: &mut dyn ServerHost,
    level: LevelRef,
    at: [f64; 3],
    old: u8,
    effective: u8,
) {
    if (old == 0) != (effective == 0) {
        let (event, volume, base) = if effective > 0 {
            ("aeronautics:block.steam_vent.open", 0.25, 1.1)
        } else {
            ("aeronautics:block.steam_vent.close", 0.5, 0.7)
        };
        let pitch = level
            .with_random(host, |rng| base - rng.next_float() * 0.2)
            .unwrap_or(base - 0.1);
        let _ = level.play_sound(host, event, at, SoundSource::Blocks, volume, pitch);
    }
}

/// Resolve valves from the same cargo snapshot as the machine tick. A vessel
/// has no unloaded chunks. An absent tank must override even a lit lamp.
pub(super) fn sample(body: &mut RigidContraption, records: &[(usize, CargoBlock)]) {
    if !records.iter().any(|(i, _)| body.blocks[*i].id == BLOCK) {
        return;
    }
    let mut tanks = std::collections::HashMap::new();
    let mut vents = std::collections::BTreeMap::new();
    for (i, cargo) in records {
        let cell = &body.blocks[*i];
        if is_tank(&cell.id) {
            tanks.insert(cell.local, cargo);
        } else if cell.id == BLOCK {
            let raw = body.onboard.signals.get(&cell.local).copied().unwrap_or(0);
            vents.insert(cell.local, (*i, raw));
        }
    }
    body.onboard.powered_steam_vents.clear();
    for (&pos, &(index, raw)) in &vents {
        let effective = group_signal(
            pos,
            raw,
            |p| match tanks.get(&p) {
                Some(cargo) => cargo.data().ok(),
                None => Some(None),
            },
            |p| Some(vents.get(&p).map(|&(_, signal)| signal)),
        )
        .unwrap_or_else(|| body.blocks[index].machine.as_ref().map_or(0, |m| m.signal));
        body.onboard.steam_signals.insert(pos, effective);
        if effective > 0 {
            body.onboard.powered_steam_vents.push(index);
        }
    }
}

pub(super) fn tick_vessel(
    mut cargo: CargoBlock,
    raw: u8,
    effective: u8,
) -> Result<Option<CargoBlock>, Text> {
    let mut data = cargo.data()?.unwrap_or_default();
    let mut state = CreateState::parse(&cargo.state);
    if state.flag("powered") != (raw > 0) {
        state.set("powered", if raw > 0 { "true" } else { "false" });
        cargo.state = state.text();
    } else if number(&data, RAW) == Some(i32::from(raw))
        && number(&data, EFFECTIVE) == Some(i32::from(effective))
    {
        return Ok(None);
    }
    data.insert(RAW.into(), Tag::Int(i32::from(raw)));
    data.insert(EFFECTIVE.into(), Tag::Int(i32::from(effective)));
    cargo.replace_data(&data)?;
    Ok(Some(cargo))
}

#[mod_api::horizon_part]
impl BlockPart for Vent {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::UseItemOnEvent<'_>,
    ) -> Option<mod_api::InteractionResult> {
        super::burner::use_item_on(host, event)
    }
}
#[mod_api::horizon_part]
impl BlockEntityPart for Vent {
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
        Some(
            [RAW, EFFECTIVE]
                .map(|key| {
                    (
                        key.into(),
                        Tag::Int(i32::from(strength(&event.entity.nbt, key))),
                    )
                })
                .into(),
        )
    }
}
