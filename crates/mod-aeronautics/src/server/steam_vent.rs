//! A vent's redstone lamp reflects its own input. Its valve follows the
//! strongest input in the connected patch of vents over one Create tank.
use super::{CreateState, Pos, sublevel::number};
use create_kinetics::rules::fluid_tank::{MAX_HEIGHT, MAX_WIDTH};
use mod_api::{
    BlockEntityPart, BlockPart, BlockUpdateFlags, Compound, LevelRef, RandomSource, ServerHost,
    SoundSource, Tag,
};

pub(crate) const BLOCK: &str = "aeronautics:steam_vent";
const RAW: &str = "RawSignalStrength";
const EFFECTIVE: &str = "SignalStrength";
struct Vent;

pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    let kind = r.block_entity_type("steam_vent").blocks(&[BLOCK]).build();
    r.block_entity_part(&kind, Vent)
        .expect("steam vent block entity");
}

pub(super) fn initial() -> Compound {
    Compound::from([(RAW.into(), Tag::Int(0)), (EFFECTIVE.into(), Tag::Int(0))])
}

fn strength(data: &Compound, name: &str) -> u8 {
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
    if !matches!(
        host.block_state_string(state)?.split('[').next()?,
        "create:fluid_tank" | "create:creative_fluid_tank"
    ) {
        return Some(None);
    }
    Some(Some(host.block_entity(level, pos)?.data(host)?))
}

fn controller(data: &Compound, pos: Pos) -> Option<Pos> {
    match data.get(&"Controller".into()) {
        None => Some(pos),
        Some(Tag::IntArray(coords)) => coords.as_slice().try_into().ok(),
        _ => None,
    }
}

fn group_signal(host: &dyn ServerHost, level: LevelRef, pos: Pos, raw: u8) -> Option<u8> {
    let [x, y, z] = pos;
    let below = [x, y - 1, z];
    let Some(part) = tank_at(host, level, below)? else {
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
        let Some(root) = tank_at(host, level, origin)? else {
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
            if !level.is_loaded(host, p) {
                return None;
            }
            if host
                .block_state_string(level.block_state(host, p)?)?
                .split('[')
                .next()?
                != BLOCK
            {
                continue;
            }
            let foot = [p[0], y - 1, p[2]];
            let Some(adjacent) = tank_at(host, level, foot)? else {
                continue;
            };
            if controller(&adjacent, foot)? != origin {
                continue;
            }
            max = max.max(level.best_neighbor_signal(host, p)?.clamp(0, 15) as u8);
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
    let effective = group_signal(host, level, pos, raw).unwrap_or(old);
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
    if (old == 0) != (effective == 0) {
        let (event, volume, base) = if effective > 0 {
            ("aeronautics:block.steam_vent.open", 0.25, 1.1)
        } else {
            ("aeronautics:block.steam_vent.close", 0.5, 0.7)
        };
        let pitch = level
            .with_random(host, |rng| base - rng.next_float() * 0.2)
            .unwrap_or(base - 0.1);
        let _ = level.play_sound(
            host,
            event,
            pos.map(|n| f64::from(n) + 0.5),
            SoundSource::Blocks,
            volume,
            pitch,
        );
    }
    Some(true)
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
