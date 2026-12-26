//! Simulated's timed diodes share storage, transfer and directional power hooks.
use super::{CargoBlock, CreateState, Pos, RigidContraption, sublevel::number};
use aeronautics_physics::math::{Vec3, v_add, v_len, v_scale, v_sub};
use create_kinetics::{
    Dir,
    rules::value_box_board::{self as board, Settings},
};
use mod_api::{
    BlockEntityPart, BlockPart, BlockState, BlockUpdateFlags, Compound, Direction, HostSide,
    LevelRef, NeighbourUpdate, PlayerRef, ServerHost, SoundSource, Tag, Text,
};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

pub(crate) const BLOCK: &str = "simulated:redstone_inductor";

pub(crate) const ACCUMULATOR: &str = "simulated:redstone_accumulator";

pub(crate) fn timed(id: &str) -> bool {
    matches!(id, BLOCK | ACCUMULATOR)
}

pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    for (name, id) in [
        ("redstone_inductor", BLOCK),
        ("redstone_accumulator", ACCUMULATOR),
    ] {
        let kind = r.block_entity_type(name).blocks(&[id]).build();
        r.block_entity_part(&kind, Inductor)
            .expect("native timed diode block entity");
    }
}

pub(super) struct Inductor;

#[mod_api::horizon_part]
impl BlockPart for Inductor {
    fn is_signal_source(
        &self,
        _: &dyn mod_api::LevelHost,
        event: &mut mod_api::IsSignalSourceEvent,
    ) {
        event.source = true;
    }

    fn should_redstone_wire_connect_to(
        &self,
        level: &dyn mod_api::LevelHost,
        event: &mut mod_api::ShouldRedstoneWireConnectToEvent,
    ) {
        event.connected = event.direction.is_some_and(|side| {
            if level.state_block(event.state) == Some(ACCUMULATOR) {
                return true;
            }
            level
                .state_string(event.state)
                .and_then(|s| facing(&CreateState::parse(&s)))
                .is_some_and(|back| side == back || side == back.opposite())
        });
    }

    fn should_check_weak_power(
        &self,
        _: &dyn mod_api::LevelHost,
        event: &mut mod_api::ShouldCheckWeakPowerEvent,
    ) {
        // The imported copper template must not conduct power from the sides.
        event.check = false;
    }

    fn block_signal(&self, level: &dyn mod_api::LevelHost, event: &mut mod_api::BlockSignalEvent) {
        // The Part receives the emitting face, opposite to getSignal's direction.
        event.signal = 0;
        let Some(text) = level.state_string(event.state) else {
            return;
        };
        let state = CreateState::parse(&text);
        if facing(&state) != Some(event.face.opposite()) {
            return;
        }
        let key = (
            event.dimension.key().id(),
            [event.pos.x, event.pos.y, event.pos.z],
        );
        let raw = i32::from(outputs().get(&key).copied().unwrap_or(0));
        event.signal = if state.flag("inverted") {
            15 - raw
        } else {
            raw
        };
    }

    fn on_block_state_change(
        &self,
        level: mod_api::LevelSide<'_>,
        event: &mut mod_api::OnBlockStateChangeEvent,
    ) {
        if let mod_api::LevelSide::Server(level) = level
            && level.state_block(event.new) != level.state_block(event.old)
        {
            outputs().remove(&(
                event.dimension.key().id(),
                [event.pos.x, event.pos.y, event.pos.z],
            ));
        }
    }
}

// The level's signal hook cannot resolve an entity by position, and its NBT is
// checked out while ticking. Keep this projection independent of vessel locks:
// neighbour callbacks can run synchronously inside a vessel operation.
type Outputs = HashMap<(&'static str, Pos), u8>;
fn outputs() -> std::sync::MutexGuard<'static, Outputs> {
    static OUTPUTS: LazyLock<Mutex<Outputs>> = LazyLock::new(Mutex::default);
    OUTPUTS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn clear() {
    outputs().clear();
}

fn facing(state: &CreateState) -> Option<Direction> {
    match state.dir("facing")? {
        Dir::North => Some(Direction::North),
        Dir::South => Some(Direction::South),
        Dir::West => Some(Direction::West),
        Dir::East => Some(Direction::East),
        _ => None,
    }
}

pub(crate) fn output(data: &Compound) -> u8 {
    number(data, "OutputSignal").unwrap_or(0).clamp(0, 15) as u8
}

pub(super) const CLICK: &str = "minecraft:block.lever.click";
pub(super) const VOLUME: f32 = 0.3;

pub(super) fn can_toggle(
    host: &dyn ServerHost,
    player: PlayerRef,
    held: &str,
    sneaking: bool,
) -> bool {
    !sneaking && held != "create:wrench" && player.may_build(host) == Some(true)
}

pub(super) fn toggle(state: &mut CreateState) -> (bool, f32) {
    let inverted = !state.flag("inverted");
    state.set("inverted", if inverted { "true" } else { "false" });
    (inverted, if inverted { 0.6 } else { 0.5 })
}

pub(super) fn interact_world(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    text: &str,
) -> bool {
    let mut state = CreateState::parse(text);
    let Some(back) = facing(&state) else {
        return false;
    };
    let Some(data) = host.block_entity(level, pos).and_then(|be| be.data(&*host)) else {
        return false;
    };
    let (_, pitch) = toggle(&mut state);
    update_powering(&mut state, output(&data));
    let Some(next) = host.block_state_id(&state.text()) else {
        return false;
    };
    // A player can use a newly loaded block before its first tick.
    outputs().insert((host.dimension(), pos), output(&data));
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    if level.set_block(host, pos, next, flags) != Ok(true) {
        return false;
    }
    host.block_entity_sync(pos);
    notify(host, level, pos, next, back);
    let center = pos.map(|v| f64::from(v) + 0.5);
    let _ = level.play_sound(host, CLICK, center, SoundSource::Blocks, VOLUME, pitch);
    true
}

/// Resolve the same first surface on both grids. Never trust the position or
/// the vessel ID in a short-click or settings packet as a raycast result.
pub(super) fn use_panel(
    host: &mut dyn ServerHost,
    uuid: u128,
    vessel_id: u64,
    pos: Pos,
    settings: Option<Settings>,
) {
    let Some(player) = host.player(uuid) else {
        return;
    };
    if !can_toggle(
        host,
        player,
        &super::held_item_id(host, player),
        player.is_secondary_use_active(host).unwrap_or(false),
    ) {
        return;
    }
    let dim = super::player_dim(host, player);
    let Some(level) = host.level(&dim) else {
        return;
    };
    let Some((eye, look)) = crate::interact::player_eye_and_look(host, player) else {
        return;
    };
    let reach = if player.game_mode(host).is_some_and(|mode| mode as i32 == 1) {
        5.
    } else {
        4.5
    };
    let Some(clip) = level.clip(
        host,
        eye,
        v_add(eye, v_scale(look, reach)),
        mod_api::ClipBlock::Collider,
        mod_api::ClipFluid::None,
    ) else {
        return;
    };
    if clip.world_border {
        return;
    }
    let distance = if clip.miss {
        reach
    } else {
        v_len(v_sub(clip.location, eye))
    };
    if !(0.0..=reach).contains(&distance) {
        return;
    }
    let contact = {
        let state = super::lock();
        let vessels: Vec<_> = state
            .vessels
            .values()
            .filter(|v| v.dimension == dim)
            .map(|v| (v.body.id, &v.body))
            .collect();
        crate::interact::raycast_vessel_blocks(&vessels, eye, look, distance)
    };
    if let Some(hit) = contact {
        if hit.vessel_id == vessel_id
            && hit.local == pos
            && hit.block_id == BLOCK
            && crate::interact::inductor_panel(pos, hit.local_point)
        {
            interact_aboard(host, &dim, &hit, settings);
        }
        return;
    }
    if vessel_id != 0
        || clip.miss
        || clip.block != pos
        || !level.is_loaded(host, pos)
        || !crate::interact::inductor_panel(pos, clip.location)
    {
        return;
    }
    let Some(block) = level.block_state(host, pos) else {
        return;
    };
    let Some(text) = host.block_state_string(block) else {
        return;
    };
    let state = CreateState::parse(&text);
    let Some(back) = facing(&state).filter(|_| state.name == BLOCK) else {
        return;
    };
    let Some(choice) = settings else {
        interact_world(host, level, pos, &text);
        return;
    };
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let Some(mut data) = entity.data(host) else {
        return;
    };
    let Some(ticks) = board::inductor_ticks(choice) else {
        return;
    };
    let previous = interval(&data);
    if ticks != previous {
        data.insert("ScrollValue".into(), Tag::Int(ticks));
        let raw = output(&data);
        if entity.replace_data(host, data) != Ok(true) {
            return;
        }
        outputs().insert((host.dimension(), pos), raw);
        host.block_entity_sync(pos);
        notify(host, level, pos, block, back);
    }
    feedback(
        host,
        level,
        pos.map(|x| f64::from(x) + 0.5),
        previous,
        choice,
    );
}

// RedstoneInductorValueBehaviour compares board coordinates for feedback,
// even when a different row encodes the same number of ticks.
fn feedback(
    host: &mut dyn ServerHost,
    level: LevelRef,
    center: Vec3,
    previous: i32,
    choice: Settings,
) {
    let values = board::Values {
        scroll: previous,
        ..Default::default()
    };
    if board::settings_of(board::Behaviour::Inductor { inverted: false }, &values) == choice {
        return;
    }
    for (sound, volume, pitch) in [
        ("minecraft:entity.item_frame.add_item", 0.25, 2.),
        ("minecraft:block.note_block.iron_xylophone", 0.03, 1.125),
    ] {
        let _ = level.play_sound(host, sound, center, SoundSource::Blocks, volume, pitch);
    }
}

pub(super) fn interact_aboard(
    host: &mut dyn ServerHost,
    dim: &str,
    hit: &crate::interact::VesselHit,
    settings: Option<Settings>,
) -> bool {
    let Some(level) = host.level(dim) else {
        return false;
    };
    let (id, index) = (hit.vessel_id, hit.block_index);
    let mut state = super::lock();
    let grabber = super::grabber_of(&state.grabs, id);
    let Some(v) = state.vessels.get_mut(&id).filter(|v| v.dimension == dim) else {
        return false;
    };
    if !v
        .body
        .blocks
        .get(index)
        .is_some_and(|c| timed(&c.id) && c.id == hit.block_id && c.local == hit.local)
    {
        return false;
    }
    let Some(cargo) = v.cargo.get_mut(index) else {
        return false;
    };
    let center = v.body.local_to_world(hit.local.map(|x| f64::from(x) + 0.5));
    let mut next = cargo.clone();
    enum Feedback {
        Click(f32),
        Interval(i32, Settings),
    }
    let sound = if let Some(choice) = settings {
        let Some(ticks) = board::inductor_ticks(choice) else {
            return false;
        };
        let Ok(Some(mut data)) = next.data() else {
            return false;
        };
        let previous = interval(&data);
        if ticks == previous {
            drop(state);
            feedback(host, level, center, previous, choice);
            return true;
        }
        data.insert("ScrollValue".into(), Tag::Int(ticks));
        if next.replace_data(&data).is_err() {
            return false;
        }
        Feedback::Interval(previous, choice)
    } else {
        let Some((text, _, _, pitch)) =
            super::toggle_onboard_block_state(&hit.block_id, &next.state)
        else {
            return false;
        };
        next.state = text;
        if hit.block_id == ACCUMULATOR {
            let mut state = CreateState::parse(&next.state);
            let raw = next.data().ok().flatten().as_ref().map_or(0, output);
            update_powering(&mut state, raw);
            next.state = state.text();
        }
        Feedback::Click(pitch)
    };
    let cell = &mut v.body.blocks[index];
    let mut projected = cell.clone();
    if super::sublevel::project(&mut projected, &next).is_err() {
        return false;
    }
    let old_cell = std::mem::replace(cell, projected);
    let old_cargo = std::mem::replace(cargo, next);
    if super::persist(host, &state).is_err() {
        let v = state.vessels.get_mut(&id).unwrap();
        v.body.blocks[index] = old_cell;
        v.cargo[index] = old_cargo;
        return false;
    }
    let snapshot = state.vessels[&id].snapshot(grabber);
    drop(state);
    match sound {
        Feedback::Click(pitch) => {
            let _ = level.play_sound(host, CLICK, center, SoundSource::Blocks, VOLUME, pitch);
        }
        Feedback::Interval(previous, choice) => feedback(host, level, center, previous, choice),
    }
    super::broadcast_msg(host, &super::ServerMsg::Snapshot(snapshot));
    true
}

fn notify(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    state: BlockState,
    back: Direction,
) {
    let front = [0, 1, 2].map(|i| pos[i] - back.normal()[i]);
    for at in [pos, front] {
        let _ = level.update_neighbors(host, at, state, NeighbourUpdate::Neighbours);
    }
}

// Transfers suppress neighbour updates until every block and its data have
// committed. Publish the entire group before any callback can read a chain.
pub(super) fn transferred(
    host: &mut dyn ServerHost,
    level: LevelRef,
    blocks: &[(Pos, BlockState)],
) {
    let mut updates = Vec::new();
    for &(pos, block) in blocks {
        let Some(back) = host
            .block_state_string(block)
            .and_then(|s| facing(&CreateState::parse(&s)))
        else {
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
        updates.push((pos, block, back));
    }
    for (pos, block, back) in updates {
        notify(host, level, pos, block, back);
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
    let Some(back) = facing(&state).filter(|_| timed(&state.name)) else {
        return false;
    };
    let rear = [0, 1, 2].map(|i| pos[i] + back.normal()[i]);
    let Some(signal) = level.signal(&*host, rear, back) else {
        return false;
    };
    let input = signal.clamp(0, 15) as u8;
    let side = if state.name == ACCUMULATOR {
        let sides = match back {
            Direction::North | Direction::South => [Direction::West, Direction::East],
            _ => [Direction::North, Direction::South],
        };
        sides.into_iter().any(|dir| {
            let at = [0, 1, 2].map(|i| pos[i] + dir.normal()[i]);
            level.signal(&*host, at, dir).is_some_and(|n| n > 0)
        })
    } else {
        false
    };
    // Stage counter and output so a failed state write cannot advance time.
    let mut pending = data.clone();
    let (changed, flags) = step(&mut state, &mut pending, input, side);
    if flags {
        let Some(next) = host.block_state_id(&state.text()) else {
            return false;
        };
        if level.set_block(host, pos, next, BlockUpdateFlags::CLIENTS) != Ok(true) {
            return false;
        }
        block = next;
    }
    if changed {
        *data = pending;
    }
    let raw = output(data);
    if outputs().insert((dim, pos), raw) != Some(raw) {
        host.block_entity_sync(pos);
        notify(host, level, pos, block, back);
    }
    changed
}

#[mod_api::horizon_part]
impl BlockEntityPart for Inductor {
    fn block_entity(
        &self,
        _: mod_api::LevelSide<'_>,
        _: &mut mod_api::BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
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
        Some(Compound::from([
            ("OutputSignal".into(), Tag::Int(i32::from(output(data)))),
            ("ScrollValue".into(), Tag::Int(interval(data))),
        ]))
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

pub(crate) fn interval(data: &Compound) -> i32 {
    number(data, "ScrollValue").unwrap_or(10).clamp(0, 72_000)
}

pub(super) fn tick(
    body: &RigidContraption,
    index: usize,
    mut cargo: CargoBlock,
) -> Result<Option<CargoBlock>, Text> {
    let cell = &body.blocks[index];
    let mut data = cargo.data()?.unwrap_or_default();
    let input = body
        .onboard
        .redstone_inputs
        .get(&cell.local)
        .copied()
        .unwrap_or(0);
    let mut state = CreateState::parse(&cargo.state);
    let side = body.onboard.discharging.contains(&cell.local);
    let (changed, flags) = step(&mut state, &mut data, input, side);
    if flags {
        cargo.state = state.text();
    }
    if changed || flags {
        cargo.replace_data(&data)?;
        return Ok(Some(cargo));
    }
    Ok(None)
}

pub(super) fn delay(id: &str, data: &Compound) -> i32 {
    interval(data).max(if id == ACCUMULATOR { 2 } else { 0 })
}

fn flag(state: &mut CreateState, key: &str, value: bool) -> bool {
    let text = if value { "true" } else { "false" };
    if state.get(key) == Some(text) {
        return false;
    }
    state.set(key, text);
    true
}

fn update_powering(state: &mut CreateState, raw: u8) -> bool {
    if state.name != ACCUMULATOR {
        return false;
    }
    let on = if state.flag("inverted") {
        raw < 15
    } else {
        raw > 0
    };
    flag(state, "powering", on)
}

fn step(state: &mut CreateState, data: &mut Compound, input: u8, side: bool) -> (bool, bool) {
    let mut flags = flag(state, "powered", input > 0);
    if state.name == BLOCK {
        return (advance(data, input), flags);
    }
    let changed = accumulate(data, input > 0, side);
    flags |= flag(state, "side_powered", side);
    flags |= update_powering(state, output(data));
    (changed, flags)
}

// RedstoneAccumulatorBlockEntity.tick compares before incrementing. Both
// inputs freeze the phase. Neither resets it and then increments it to one.
fn accumulate(data: &mut Compound, rear: bool, side: bool) -> bool {
    if rear && side {
        return false;
    }
    let limit = delay(ACCUMULATOR, data);
    let ticks = number(data, "DelayTicks").unwrap_or(0).clamp(0, 72_000);
    let raw = output(data);
    let (next_ticks, next) = if !rear && !side {
        (1, raw)
    } else if ticks == limit {
        (
            0,
            if rear {
                (raw + 1).min(15)
            } else {
                raw.saturating_sub(1)
            },
        )
    } else {
        ((ticks + 1).min(limit), raw)
    };
    if (next_ticks, next) == (ticks, raw) {
        return false;
    }
    data.insert("OutputSignal".into(), Tag::Int(i32::from(next)));
    data.insert("DelayTicks".into(), Tag::Int(next_ticks));
    true
}

/// `RedstoneInductorBlockEntity.tick` moves OutputSignal toward the rear input
/// one level each ScrollValue ticks. A zero interval follows the input every
/// three ticks. Both fields persist in the block entity's cargo.
fn advance(data: &mut Compound, input: u8) -> bool {
    let input = input.min(15);
    let mut output = output(data);
    let mut ticks = number(data, "DelayTicks").unwrap_or(0).clamp(0, 72_000);
    let interval = interval(data);
    let before_output = output;
    let before_ticks = ticks;
    if output == 0 && input == 0 {
        ticks = 0;
    }
    if interval != 0 && ticks >= interval {
        ticks = 0;
        output = if output > input {
            output - 1
        } else if output < input {
            output + 1
        } else {
            output
        };
    } else if interval == 0 && ticks > 2 {
        ticks = 0;
        output = input;
    }
    ticks += 1;
    if output == before_output && ticks == before_ticks {
        return false;
    }
    data.insert("OutputSignal".into(), Tag::Int(i32::from(output)));
    data.insert("DelayTicks".into(), Tag::Int(ticks));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(data: &Compound, key: &str) -> i32 {
        number(data, key).unwrap_or_default()
    }

    #[test]
    fn idle_restarts_at_one_and_saturation_still_resets_the_phase() {
        let mut data = Compound::from([
            ("ScrollValue".into(), Tag::Int(0)),
            ("OutputSignal".into(), Tag::Int(15)),
            ("DelayTicks".into(), Tag::Int(20)),
        ]);
        assert!(accumulate(&mut data, false, false));
        assert_eq!(value(&data, "DelayTicks"), 1);
        assert!(accumulate(&mut data, true, false));
        assert_eq!(value(&data, "DelayTicks"), 2);
        assert!(accumulate(&mut data, true, false));
        assert_eq!(value(&data, "DelayTicks"), 0);
        assert_eq!(output(&data), 15);
        for _ in 0..48 {
            accumulate(&mut data, false, true);
        }
        assert_eq!(output(&data), 0);
    }

    #[test]
    fn inductor_ramps_one_level_per_configured_interval_and_saves_its_counter() {
        let mut data = Compound::new();
        data.insert("ScrollValue".into(), Tag::Int(10));
        for _ in 0..10 {
            advance(&mut data, 12);
        }
        assert_eq!(value(&data, "OutputSignal"), 0);
        assert_eq!(value(&data, "DelayTicks"), 10);
        let mut reloaded = data.clone();
        advance(&mut reloaded, 12);
        assert_eq!(value(&reloaded, "OutputSignal"), 1);
        assert_eq!(value(&reloaded, "DelayTicks"), 1);
        for _ in 0..10 {
            advance(&mut reloaded, 12);
        }
        assert_eq!(value(&reloaded, "OutputSignal"), 2);
    }

    #[test]
    fn inductor_tracks_a_zero_interval_and_reverses_one_level_per_interval() {
        let mut data = Compound::new();
        data.insert("ScrollValue".into(), Tag::Int(0));
        for _ in 0..4 {
            advance(&mut data, 9);
        }
        assert_eq!(value(&data, "OutputSignal"), 9);
        data.insert("ScrollValue".into(), Tag::Int(2));
        data.insert("DelayTicks".into(), Tag::Int(1));
        advance(&mut data, 0);
        assert_eq!(value(&data, "OutputSignal"), 9);
        advance(&mut data, 0);
        assert_eq!(value(&data, "OutputSignal"), 8);
    }
}
