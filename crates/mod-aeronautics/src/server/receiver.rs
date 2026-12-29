//! Simulated receivers read each transmitting Redstone Link before combining
//! strengths. A weaker transmitter can win after angle or distance attenuation.
use super::{
    CargoBlock, CreateState, HostBlockStates, Pos, RigidContraption, Text, link_level_of,
    sublevel::number,
};
use aeronautics_physics::math::{Vec3, quat_rotate, v_dot, v_len, v_sub};
use create_kinetics::{Dir, rules::redstone_link::LINK_RANGE};
use mod_api::{
    BlockEntityPart, BlockPart, BlockState, BlockUpdateFlags, Compound, HostSide, LevelRef,
    NeighbourUpdate, ServerHost, Tag,
};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

mod plates;
mod range;
mod slots;
mod vessel;
pub(crate) use plates::{on_models_baked, register_models};
pub(super) use range::configure;
pub(crate) use range::{closest, valid};
pub(super) use slots::{interact_world, onboard};
pub(super) use vessel::{Editor, configure_vessel, sync_editors};

pub(crate) const DIRECTIONAL: &str = "simulated:directional_linked_receiver";
pub(crate) const MODULATING: &str = "simulated:modulating_linked_receiver";
pub(crate) const RANGE_LIMIT: i32 = 256;
const FIRST: &str = "FrequencyFirst";
const LAST: &str = "FrequencyLast";

pub(crate) fn is_receiver(id: &str) -> bool {
    matches!(id, DIRECTIONAL | MODULATING)
}

pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    for id in [DIRECTIONAL, MODULATING] {
        let name = id.strip_prefix("simulated:").unwrap();
        let kind = r.block_entity_type(name).blocks(&[id]).build();
        // The registrar installs this part on every declared block as well.
        r.block_entity_part(&kind, Receiver(id))
            .expect("linked receiver block entity");
    }
}

pub(super) struct Receiver(pub(super) &'static str);

fn new_data(id: &str) -> Compound {
    let mut data = Compound::from([
        (FIRST.into(), Tag::Compound(Compound::new())),
        (LAST.into(), Tag::Compound(Compound::new())),
        ("Receive".into(), Tag::Int(0)),
        ("ReceivedValue".into(), Tag::Double(0)),
        ("ReceivedChanged".into(), Tag::Byte(0)),
    ]);
    if id == MODULATING {
        data.insert("MinRange".into(), Tag::Int(8));
        data.insert("MaxRange".into(), Tag::Int(64));
        data.insert("DistanceToClosest".into(), Tag::Double(0));
    }
    data
}

pub(crate) fn output(data: &Compound) -> u8 {
    number(data, "Receive").unwrap_or(0).clamp(0, 15) as u8
}

fn frequency(data: &Compound, key: &str) -> (String, i32) {
    let Some(Tag::Compound(item)) = data.get(&key.into()) else {
        return (String::new(), -1);
    };
    let Some(Tag::String(id)) = item.get(&"id".into()) else {
        return (String::new(), -1);
    };
    (id.to_string_lossy(), dyed_color(item))
}

pub(super) fn dyed_color(item: &Compound) -> i32 {
    match item.get(&"components".into()) {
        Some(Tag::Compound(parts)) => match parts.get(&"minecraft:dyed_color".into()) {
            Some(Tag::Int(rgb)) => *rgb,
            Some(Tag::Compound(dyed)) => number(dyed, "rgb").unwrap_or(-1),
            _ => -1,
        },
        _ => -1,
    }
}

fn visual(id: &str, data: &Compound) -> crate::net::ReceiverVisual {
    crate::net::ReceiverVisual {
        items: [FIRST, LAST].map(|key| {
            let (id, color) = frequency(data, key);
            crate::net::FrequencyItem::new(id, color)
        }),
        range: (id == MODULATING).then(|| range::read(data)),
    }
}

pub(super) fn visuals(vessel: &super::ActiveVessel) -> crate::net::ReceiverVisuals {
    let visuals: crate::net::ReceiverVisuals = vessel
        .body
        .blocks
        .iter()
        .zip(&vessel.cargo)
        .filter(|(cell, _)| is_receiver(&cell.id))
        .filter_map(|(cell, cargo)| {
            let data = cargo.data().ok()?.unwrap_or_default();
            Some((cell.local, visual(&cell.id, &data)))
        })
        .collect();
    visuals
}

fn sync_visual(host: &mut dyn ServerHost, vessel_id: u64, local: Pos, id: &str, data: &Compound) {
    super::broadcast_msg(
        host,
        &crate::net::ServerMsg::ReceiverVisuals {
            vessel_id,
            visuals: [(local, visual(id, data))].into(),
        },
    );
}

// Both arguments are in world coordinates. Transforming the receiver's unit
// axis preserves the dot product with the transmitter's displacement.
fn sample(id: &str, data: &mut Compound, level: u8, center: Vec3, facing_world: Vec3) -> u8 {
    let (first, first_rgb) = frequency(data, FIRST);
    let (last, last_rgb) = frequency(data, LAST);
    let sources = mod_create::link_transmitters(level, (&first, first_rgb), (&last, last_rgb));
    evaluate(id, data, center, facing_world, sources)
}

fn evaluate(
    id: &str,
    data: &mut Compound,
    center: Vec3,
    facing: Vec3,
    sources: impl IntoIterator<Item = (Pos, i32)>,
) -> u8 {
    let range =
        |key, fallback| f64::from(number(data, key).unwrap_or(fallback).clamp(0, RANGE_LIMIT));
    let (min, max) = (range("MinRange", 8), range("MaxRange", 64));
    let mut closest = f64::from(RANGE_LIMIT);
    let (mut best, mut value) = (0u8, 0.0_f64);
    for (pos, strength) in sources {
        if strength <= 0 {
            continue;
        }
        let delta = v_sub(pos.map(|n| f64::from(n) + 0.5), center);
        let distance = v_len(delta);
        let (fraction, raw) = if id == MODULATING {
            // The dial tracks the closest active source even when that source
            // is out of the configured range or another one wins.
            closest = closest.min(distance);
            if distance > max {
                continue;
            }
            let factor = if min == max {
                1.
            } else {
                ((distance - max) / (min - max)).clamp(0., 1.)
            };
            (factor, distance)
        } else {
            if distance == 0. || distance > LINK_RANGE as f64 {
                continue;
            }
            let forward = v_dot(delta, facing) / distance;
            if forward <= 0. {
                continue;
            }
            let angle = forward.min(1.).asin();
            (angle / std::f64::consts::PI * 2., angle.to_degrees())
        };
        let power = (fraction * f64::from(strength.min(15))).ceil() as u8;
        if power > best {
            (best, value) = (power, raw);
        }
    }
    data.insert("Receive".into(), Tag::Int(i32::from(best)));
    data.insert("ReceivedValue".into(), Tag::Double(value.to_bits()));
    data.insert("ReceivedChanged".into(), Tag::Byte(0));
    if id == MODULATING {
        data.insert("DistanceToClosest".into(), Tag::Double(closest.to_bits()));
    }
    best
}

pub(super) fn tick(
    body: &RigidContraption,
    index: usize,
    mut cargo: CargoBlock,
    level: u8,
) -> Result<Option<CargoBlock>, Text> {
    let cell = &body.blocks[index];
    let center = body.local_to_world(cell.local.map(|v| f64::from(v) + 0.5));
    let facing = quat_rotate(body.orientation, cell.facing.unit());
    let mut state = CreateState::parse(&cargo.state);
    let mut data = cargo.data()?.unwrap_or_default();
    let previous = data.clone();
    let powered = sample(&cell.id, &mut data, level, center, facing) > 0;
    if powered == state.flag("powered") && data == previous {
        return Ok(None);
    }
    state.set("powered", if powered { "true" } else { "false" });
    cargo.state = state.text();
    cargo.replace_data(&data)?;
    Ok(Some(cargo))
}

// The block entity's NBT is checked out while ticking. Publish a small signal
// projection separately so synchronous neighbour callbacks need no vessel lock.
type Outputs = HashMap<(&'static str, Pos), u8>;
fn outputs() -> MutexGuard<'static, Outputs> {
    static OUTPUTS: LazyLock<Mutex<Outputs>> = LazyLock::new(Mutex::default);
    OUTPUTS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn clear() {
    outputs().clear();
}

fn support(pos: Pos, face: Dir) -> Pos {
    [0, 1, 2].map(|i| pos[i] - face.normal()[i])
}

fn notify(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, block: BlockState, face: Dir) {
    let _ = level.update_neighbors(host, pos, block, NeighbourUpdate::Neighbours);
    let behind = support(pos, face);
    if let Some(base) = level.block_state(&*host, behind) {
        let _ = level.update_neighbors(host, behind, base, NeighbourUpdate::Neighbours);
    }
}

pub(super) fn transferred(
    host: &mut dyn ServerHost,
    level: LevelRef,
    placed: &[(Pos, BlockState)],
) {
    let mut updates = Vec::new();
    for &(pos, block) in placed {
        let Some(text) = host.block_state_string(block) else {
            continue;
        };
        let state = CreateState::parse(&text);
        let Some(face) = state.dir("facing").filter(|_| is_receiver(&state.name)) else {
            continue;
        };
        let key = (host.dimension(), pos);
        if level.block_state(&*host, pos) == Some(block) {
            let Some(data) = host.block_entity(level, pos).and_then(|be| be.data(&*host)) else {
                continue;
            };
            let raw = output(&data);
            if outputs().insert(key, raw) == Some(raw) {
                continue;
            }
        } else {
            outputs().remove(&key);
        }
        updates.push((pos, block, face));
    }
    for (pos, block, face) in updates {
        notify(host, level, pos, block, face);
    }
}

pub(super) fn tick_world(host: &mut dyn ServerHost, pos: Pos, data: &mut Compound) -> bool {
    let dim = host.dimension();
    let Some(level) = host.level(dim) else {
        return false;
    };
    let Some(mut block) = level.block_state(&*host, pos) else {
        return false;
    };
    let Some(text) = host.block_state_string(block) else {
        return false;
    };
    let mut state = CreateState::parse(&text);
    let Some(face) = state.dir("facing").filter(|_| is_receiver(&state.name)) else {
        return false;
    };
    let behind = support(pos, face);
    if !level.is_loaded(&*host, behind) {
        return false;
    }
    let Some(replaceable) = level
        .block_state(&*host, behind)
        .and_then(|s| host.block_states().replaceable(s))
    else {
        return false;
    };
    if replaceable {
        let _ = level.destroy_block(host, pos, true, None, false);
        return false;
    }
    let mut pending = data.clone();
    let center = pos.map(|v| f64::from(v) + 0.5);
    let raw = sample(
        &state.name,
        &mut pending,
        link_level_of(dim),
        center,
        face.normal().map(f64::from),
    );
    let flip = state.flag("powered") != (raw > 0);
    if flip {
        state.set("powered", if raw > 0 { "true" } else { "false" });
        let Some(next) = host.block_state_id(&state.text()) else {
            return false;
        };
        if level.set_block(host, pos, next, BlockUpdateFlags::CLIENTS) != Ok(true) {
            return false;
        }
        block = next;
    }
    let changed = *data != pending;
    let signal_changed = outputs().insert((dim, pos), raw) != Some(raw)
        || data.get(&"ReceivedValue".into()) != pending.get(&"ReceivedValue".into())
        || number(data, "ReceivedChanged").unwrap_or(0) != 0;
    if changed {
        *data = pending;
    }
    if changed || flip {
        host.block_entity_sync(pos);
    }
    if signal_changed || flip {
        notify(host, level, pos, block, face);
    }
    changed
}

#[mod_api::horizon_part]
impl BlockPart for Receiver {
    fn state_for_placement(
        &self,
        level: &dyn mod_api::LevelHost,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let face = Dir::from_normal(event.context.face.normal())?;
        Some(level.state_with_property(event.state, "facing", face.name()))
    }

    fn is_signal_source(
        &self,
        level: &dyn mod_api::LevelHost,
        event: &mut mod_api::IsSignalSourceEvent,
    ) {
        event.source = level
            .state_string(event.state)
            .is_some_and(|text| CreateState::parse(&text).flag("powered"));
    }

    fn should_redstone_wire_connect_to(
        &self,
        _: &dyn mod_api::LevelHost,
        event: &mut mod_api::ShouldRedstoneWireConnectToEvent,
    ) {
        event.connected = event.direction.is_some();
    }

    fn should_check_weak_power(
        &self,
        _: &dyn mod_api::LevelHost,
        event: &mut mod_api::ShouldCheckWeakPowerEvent,
    ) {
        event.check = false;
    }

    fn block_signal(&self, level: &dyn mod_api::LevelHost, event: &mut mod_api::BlockSignalEvent) {
        event.signal = 0;
        // getSignal has no directional filter. getDirectSignal only powers
        // the support. The part receives the emitting face, not the query side.
        if event.direct
            && level
                .state_string(event.state)
                .and_then(|s| CreateState::parse(&s).dir("facing"))
                != Dir::from_normal(event.face.opposite().normal())
        {
            return;
        }
        let key = (
            event.dimension.key().id(),
            [event.pos.x, event.pos.y, event.pos.z],
        );
        event.signal = i32::from(outputs().get(&key).copied().unwrap_or(0));
    }

    fn on_block_state_change(
        &self,
        level: mod_api::LevelSide<'_>,
        event: &mut mod_api::OnBlockStateChangeEvent,
    ) {
        if let mod_api::LevelSide::Server(level) = level
            && level.state_block(event.old) != level.state_block(event.new)
        {
            outputs().remove(&(
                event.dimension.key().id(),
                [event.pos.x, event.pos.y, event.pos.z],
            ));
        }
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Receiver {
    fn block_entity(
        &self,
        _: mod_api::LevelSide<'_>,
        _: &mut mod_api::BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(new_data(self.0))
    }

    fn block_entity_on_load(
        &self,
        host: HostSide<'_>,
        event: &mut mod_api::BlockEntityOnLoadEvent,
    ) {
        if let HostSide::Server(host) = host
            && let Some(pos) = event.entity.position(&*host)
            && let Some(level) = event.entity.level(&*host)
            && let Some(block) = level.block_state(&*host, pos)
        {
            transferred(host, level, &[(pos, block)]);
        }
    }

    fn on_chunk_unloaded(&self, host: HostSide<'_>, event: &mut mod_api::OnChunkUnloadedEvent<'_>) {
        if let HostSide::Server(host) = host {
            outputs().remove(&(host.dimension(), event.pos));
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut mod_api::BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let data = &event.entity.nbt;
        let mut tag = new_data(self.0);
        for (key, value) in &mut tag {
            if let Some(saved) = data.get(key) {
                *value = saved.clone();
            }
        }
        Some(tag)
    }

    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        let Some(face) = host
            .block_state_string(event.state)
            .and_then(|s| CreateState::parse(&s).dir("facing"))
        else {
            return;
        };
        slots::draw(host, face, event);
        if self.0 == MODULATING {
            plates::draw(face, event);
        }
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
}

#[cfg(test)]
mod tests;
