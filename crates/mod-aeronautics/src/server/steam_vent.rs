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
const VOLUME: &str = "ScrollValue";
const MIN_VOLUME: i32 = crate::interact::STEAM_STEP;
const MAX_VOLUME: i32 = aeronautics_physics::buoyancy::STEAM_VENT_CAPACITY;
pub(super) const EFFECTIVE: &str = "SignalStrength";
struct Vent;

pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    let kind = r.block_entity_type("steam_vent").blocks(&[BLOCK]).build();
    r.block_entity_part(&kind, Vent)
        .expect("steam vent block entity");
}

pub(super) fn initial() -> Compound {
    Compound::from([
        (RAW.into(), Tag::Int(0)),
        (EFFECTIVE.into(), Tag::Int(0)),
        (VOLUME.into(), Tag::Int(MAX_VOLUME)),
    ])
}

pub(super) fn strength(data: &Compound, name: &str) -> u8 {
    number(data, name).unwrap_or_default().clamp(0, 15) as u8
}

pub(super) fn volume(data: &Compound) -> i32 {
    number(data, VOLUME)
        .unwrap_or(MAX_VOLUME)
        .clamp(MIN_VOLUME, MAX_VOLUME)
}

pub(super) fn configure(data: &mut Compound, value: i32) -> bool {
    if !(MIN_VOLUME..=MAX_VOLUME).contains(&value)
        || value % crate::interact::STEAM_STEP != 0
        || volume(data) == value
    {
        return false;
    }
    data.insert(VOLUME.into(), Tag::Int(value));
    true
}

pub(super) fn set_onboard(
    host: &mut dyn ServerHost,
    player: mod_api::PlayerRef,
    dim: &str,
    id: u64,
    index: usize,
    value: i32,
) {
    use super::{
        ServerMsg, broadcast_msg, check_vessel_sight, grabber_of, held_item_id, lock, persist,
        pilot, sublevel,
    };
    use crate::interact::{raycast_vessel_blocks, steam_panel, steam_tool};
    if player.may_build(host) != Some(true)
        || player.is_secondary_use_active(host) == Some(true)
        || !steam_tool(&held_item_id(host, player))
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
        || hit.block_id != BLOCK
        || !steam_panel(hit.local, hit.local_point)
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
    if !configure(&mut data, value)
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

struct Source {
    origin: Pos,
    width: i32,
    height: i32,
    root: Compound,
}

impl Source {
    // Every vent on the roof consumes a share, including closed valves and
    // patches disconnected from this one's redstone circuit.
    fn output(
        &self,
        data: &Compound,
        signal: u8,
        has_vent: impl Fn(Pos) -> Option<bool>,
    ) -> Option<f64> {
        let [x, y, z] = self.origin;
        let mut consumers = 0;
        for dx in 0..self.width {
            for dz in 0..self.width {
                let p = [
                    x.checked_add(dx)?,
                    y.checked_add(self.height)?,
                    z.checked_add(dz)?,
                ];
                if has_vent(p)? {
                    consumers += 1;
                }
            }
        }
        let size = self.width * self.width * self.height;
        let efficiency = mod_create::sublevel::steam_vent_efficiency(&self.root, size, consumers);
        Some(f64::from(volume(data)) * f64::from(efficiency) * f64::from(f32::from(signal) / 15.))
    }
}

pub(super) fn world_output(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> Option<f64> {
    let data = host.block_entity(level, pos)?.data(host)?;
    let signal = strength(&data, EFFECTIVE);
    if signal == 0 {
        return Some(0.);
    }
    let Some(tank) = source(pos, |p| tank_at(host, level, p))? else {
        return Some(0.);
    };
    tank.output(&data, signal, |p| {
        if !level.is_loaded(host, p) {
            return None;
        }
        if host
            .block_state_string(level.block_state(host, p)?)?
            .split('[')
            .next()?
            != BLOCK
        {
            return Some(false);
        }
        let foot = [p[0], p[1] - 1, p[2]];
        let Some(part) = tank_at(host, level, foot)? else {
            return Some(false);
        };
        Some(controller(&part, foot)? == tank.origin)
    })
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

fn source(pos: Pos, tank: impl Fn(Pos) -> Option<Option<Compound>>) -> Option<Option<Source>> {
    let [x, y, z] = pos;
    let below = [x, y.checked_sub(1)?, z];
    let Some(part) = tank(below)? else {
        return Some(None);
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
        return Some(None);
    }
    let root = if origin == below {
        part
    } else {
        let Some(root) = tank(origin)? else {
            return Some(None);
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
        return Some(None);
    }
    Some(Some(Source {
        origin,
        width,
        height: dy,
        root,
    }))
}

fn group_signal(
    source: &Source,
    pos: Pos,
    raw: u8,
    tank: impl Fn(Pos) -> Option<Option<Compound>>,
    vent: impl Fn(Pos) -> Option<Option<u8>>,
) -> Option<u8> {
    let Source { origin, width, .. } = *source;
    let [ox, _, oz] = origin;
    let [x, y, z] = pos;
    let (dx, dz) = (x - ox, z - oz);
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
        let p = [ox.checked_add(a)?, y, oz.checked_add(b)?];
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
    let source = source(pos, |p| tank_at(host, level, p));
    let effective = match &source {
        None => old,
        Some(None) => 0,
        Some(Some(tank)) => group_signal(
            tank,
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
        .unwrap_or(old),
    };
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
    if let Some(Some(tank)) = source
        && let Some(now) = level.game_time(host)
    {
        mod_create::sublevel::report_steam_vent(host.dimension(), tank.origin, pos, now);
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
            vents.insert(cell.local, (*i, raw, cargo));
        }
    }
    body.onboard.powered_steam_vents.clear();
    let tank_at = |p: Pos| match tanks.get(&p) {
        Some(cargo) => cargo.data().ok(),
        None => Some(None),
    };
    for (&pos, &(index, raw, cargo)) in &vents {
        let tank = source(pos, tank_at);
        let effective = match &tank {
            Some(Some(t)) => group_signal(t, pos, raw, tank_at, |p| {
                Some(vents.get(&p).map(|&(_, signal, _)| signal))
            }),
            Some(None) => Some(0),
            None => None,
        }
        .unwrap_or_else(|| body.blocks[index].machine.as_ref().map_or(0, |m| m.signal));
        let output = tank
            .flatten()
            .and_then(|t| {
                let data = cargo.data().ok()??;
                t.output(&data, effective, |p| {
                    if !vents.contains_key(&p) {
                        return Some(false);
                    }
                    let foot = [p[0], p[1] - 1, p[2]];
                    let Some(part) = tank_at(foot)? else {
                        return Some(false);
                    };
                    Some(controller(&part, foot)? == t.origin)
                })
            })
            .unwrap_or_default();
        body.onboard.steam_signals.insert(pos, effective);
        body.onboard.steam_volumes.insert(pos, output);
        if output > 0. {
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
        let mut data: Compound = [RAW, EFFECTIVE]
            .map(|key| {
                (
                    key.into(),
                    Tag::Int(i32::from(strength(&event.entity.nbt, key))),
                )
            })
            .into();
        data.insert(VOLUME.into(), Tag::Int(volume(&event.entity.nbt)));
        Some(data)
    }
}
