//! The physical extension belongs to the base. It never becomes cargo or a second vessel.
use super::*;
use crate::net::DockMotion;
pub(super) use aeronautics_physics::docking::CONNECTOR as BASE;
use aeronautics_physics::docking::{Address, Docks, Locks, Travel};
use mod_api::{
    AnalogOutputEvent, BlockEntityRef, BlockPart, BlockSide, Compound, HasAnalogOutputEvent,
    LevelHost, LevelRef, LevelSide, NeighbourUpdate, OnBlockStateChangeEvent, RandomSource, Tag,
};

pub(super) mod energy;
pub(super) mod fluids;
pub(super) mod items;
mod storage;
pub(crate) use storage::register;

pub(crate) const HEAD: &str = "simulated:paired_docking_connector";

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Part {
    Base,
    Head,
}

/// Settled endpoints use EXTENDED unless a block entity write needs a retry.
#[derive(Clone, Copy, Serialize, Deserialize)]
pub(super) struct Stroke {
    face: Facing,
    #[serde(flatten)]
    travel: Travel,
}

fn travel(stroke: Option<Stroke>, facing: Facing) -> Option<Travel> {
    stroke
        .filter(|s| s.face == facing && s.travel.step <= 10)
        .map(|s| s.travel)
}

// DockingConnectorBlockEntity saves the linear chaser, before smoothStep.
// Treat the two fields as a pair. Never reinterpret a malformed payload as motion.
fn imported(data: &Compound) -> Option<Travel> {
    let (Tag::Float(value), Tag::Float(target)) =
        (data.get(&"Extension".into())?, data.get(&"Target".into())?)
    else {
        return None;
    };
    let value = f32::from_bits(*value);
    let target = f32::from_bits(*target);
    if !(0.0..=1.0).contains(&value) || (target != 0.0 && target != 1.0) {
        return None;
    }
    let step = (value * 10.0).round() as u8;
    Some(Travel {
        step,
        extending: target == 1.0,
        head: step == 10 && target == 1.0,
    })
}

fn motion_tags(motion: Travel) -> Compound {
    let powered = i8::from(motion.extending);
    Compound::from([
        (
            "Extension".into(),
            Tag::Float((f32::from(motion.step) / 10.0).to_bits()),
        ),
        ("Target".into(), Tag::Float(f32::from(powered).to_bits())),
        ("IsPowered".into(), Tag::Byte(powered)),
    ])
}

fn cargo_motion(cargo: &CargoBlock) -> Result<Travel, Text> {
    let extended = CreateState::parse(&cargo.state).flag("extended");
    let mut motion = cargo
        .data()?
        .as_ref()
        .and_then(imported)
        .unwrap_or_else(|| Travel::settled(extended));
    motion.head &= extended;
    Ok(motion)
}

pub(super) fn restore_cargo(
    host: &dyn ServerHost,
    cell: &mut BlockCell,
    saved: &mut CargoBlock,
) -> Result<(), Text> {
    if cell.dock.is_none() {
        cell.dock = Some(cargo_motion(saved)?);
    }
    match saved.data()? {
        None => saved.replace_data(&Compound::new())?,
        Some(data) => {
            if let Some(migrated) = storage::migrate(host, &data) {
                saved.replace_data(&migrated)?;
            }
        }
    }
    Ok(())
}

pub(super) fn loaded(host: &mut dyn ServerHost, entity: mod_api::BlockEntityRef) {
    if gust::transfer_in_progress() {
        return;
    }
    let (Some(level), Some(pos)) = (entity.level(host), entity.position(host)) else {
        return;
    };
    let Some(base) = read(host, level, pos).filter(|b| b.name == BASE) else {
        return;
    };
    let Some(face) = base.get("facing").and_then(Facing::from_name) else {
        return;
    };
    let data = entity.data(&*host);
    let motion = data.as_ref().and_then(imported);
    if let Some(migrated) = data.as_ref().and_then(|d| storage::migrate(&*host, d))
        && entity.replace_data(host, migrated) != Ok(true)
    {
        log::debug!("Aeronautics: dock cargo import deferred at {pos:?}");
    }
    let key = (level.dimension_id().to_owned(), pos);
    let mut s = lock();
    s.docks.insert(key.clone(), Part::Base);
    if let Some(travel) = motion {
        // A saved native stroke is newer than the imported block entity.
        s.dock_strokes.entry(key).or_insert(Stroke { face, travel });
    }
}

fn sync_imported(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, motion: Travel) -> bool {
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let Some(data) = entity.data(&*host) else {
        return false;
    };
    if imported(&data).is_none() {
        return true;
    }
    let patch = motion_tags(motion);
    patch.iter().all(|(k, v)| data.get(k) == Some(v)) || entity.merge_data(host, patch) == Ok(true)
}

pub(crate) struct Connector;

#[mod_api::horizon_part]
impl BlockPart for Connector {
    fn clone_item_stack(
        &self,
        host: &dyn mod_api::Host,
        event: &mut mod_api::CloneItemStackEvent<'_>,
    ) -> Option<ItemStack> {
        if event.block != HEAD {
            return None;
        }
        Some(ItemStack::of(
            host.item_key(&mod_api::Identifier::parse(BASE).ok()?)?,
        ))
    }

    fn can_survive(
        &self,
        level: &dyn LevelHost,
        event: &mut mod_api::CanSurviveEvent,
    ) -> Option<bool> {
        if level.state_block(event.state)? != HEAD {
            return None;
        }
        let back = direction(&CreateState::parse(&level.state_string(event.state)?))?;
        let p = event.pos;
        let base = level.block_state(front([p.x, p.y, p.z], back))?;
        let parent = CreateState::parse(&level.state_string(base)?);
        Some(is_parent(&parent, back) && parent.flag("powered"))
    }

    fn update_shape(
        &self,
        level: &mut dyn mod_api::LevelTicksHost,
        event: &mut mod_api::UpdateShapeEvent,
    ) -> Option<BlockState> {
        if level.state_block(event.state)? != HEAD {
            return None;
        }
        let back = direction(&CreateState::parse(&level.state_string(event.state)?))?;
        if back != Dir::from_normal(event.direction.normal())? {
            return None;
        }
        let parent = CreateState::parse(&level.state_string(event.neighbour)?);
        if is_parent(&parent, back) {
            return None;
        }
        level.block_state_id("minecraft:air")
    }

    fn on_block_state_change(&self, level: LevelSide<'_>, event: &mut OnBlockStateChangeEvent) {
        let LevelSide::Server(level) = level else {
            crate::fx::burner::observe_dock(
                event.dimension.key().id(),
                [event.pos.x, event.pos.y, event.pos.z],
                event.new.block(),
            );
            return;
        };
        // lift and land stage the entire index in the pending world save. A
        // synchronous remove/undo must leave live strokes and readings intact.
        if gust::transfer_in_progress() {
            return;
        }
        let key = (
            event.dimension.key().id().to_owned(),
            [event.pos.x, event.pos.y, event.pos.z],
        );
        let mut s = lock();
        if level.state_block(event.new) != Some(BASE) || level.state_block(event.old) != Some(BASE)
        {
            s.dock_strokes.remove(&key);
        }
        match level.state_block(event.new) {
            Some(BASE) => {
                s.docks.insert(key, Part::Base);
            }
            Some(HEAD) => {
                s.docks.insert(key, Part::Head);
            }
            _ => {
                s.docks.remove(&key);
                s.dock_outputs.remove(&key);
            }
        }
    }
    fn has_analog_output(&self, level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = level.state_block(event.state) == Some(BASE);
    }
    fn analog_output(&self, level: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        if level.state_block(event.state) == Some(BASE) {
            let key = (
                event.dimension.key().id().to_owned(),
                [event.pos.x, event.pos.y, event.pos.z],
            );
            event.output = i32::from(lock().dock_outputs.get(&key).copied().unwrap_or(0));
        }
    }
}

fn is_parent(state: &CreateState, back: Dir) -> bool {
    state.name == BASE && direction(state) == Some(back.opposite())
}

/// Only a successful creative break of a ground head also removes the base.
/// Redstone retraction, assembly and failed breaks do not run this hook.
pub(crate) fn player_destroyed(
    host: &mut dyn ServerHost,
    event: &mod_api::PlayerDestroyedBlockEvent,
) {
    if host.block_key(HEAD) != Some(event.state.block()) {
        return;
    }
    let Some(player) = host.players().acting_player() else {
        return;
    };
    if player.has_infinite_materials(&*host) != Some(true) {
        return;
    }
    let Some(level) = host.level(host.dimension()) else {
        return;
    };
    let Some(back) = host
        .block_state_string(event.state)
        .and_then(|s| direction(&CreateState::parse(&s)))
    else {
        return;
    };
    let pos = front(event.pos, back);
    if read(host, level, pos).is_some_and(|state| is_parent(&state, back)) {
        write(host, level, pos, "minecraft:air");
    }
}

pub(crate) fn in_front(local: Pos, facing: Facing, target: Pos) -> bool {
    let dir = facing.unit();
    (0..3).all(|k| local[k].checked_add(dir[k] as i32) == Some(target[k]))
}

/// A moving head has no cargo slot but still occupies part of its next cell.
pub(super) fn occupies(block: &aeronautics_physics::BlockCell, pos: Pos) -> bool {
    block.local == pos
        || (block.id == BASE
            && block.dock.is_some_and(|d| d.step != 0)
            && in_front(block.local, block.facing, pos))
}

fn front(pos: Pos, face: Dir) -> Pos {
    let dir = face.normal();
    [0, 1, 2].map(|k| pos[k] + dir[k])
}
fn head(face: Dir) -> String {
    format!("{HEAD}[facing={}]", face.opposite().name())
}
fn base(face: Dir, powered: bool, extended: bool) -> String {
    format!(
        "{BASE}[extended={extended},facing={},powered={powered}]",
        face.name()
    )
}
fn read(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> Option<CreateState> {
    if !level.is_loaded(host, pos) {
        return None;
    }
    Some(CreateState::parse(
        &host.block_state_string(level.block_state(host, pos)?)?,
    ))
}
fn direction(state: &CreateState) -> Option<Dir> {
    Dir::from_name(state.get("facing")?)
}
fn owned(state: &CreateState, face: Dir) -> bool {
    state.name == HEAD && direction(state) == Some(face.opposite())
}
fn write(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, text: &str) -> bool {
    let Some(state) = host.block_state_id(text) else {
        return false;
    };
    if level.block_state(&*host, pos) == Some(state) {
        return true;
    }
    let flags = BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS;
    level.set_block(host, pos, state, flags) == Ok(true)
        && level.block_state(&*host, pos) == Some(state)
}

// The game journal owns ground writes but cannot commit a vessel save. Keep
// an undelivered stack or fluid bound to the receiving ship and local position.
fn read_target(data: &Compound, key: &str) -> Result<Option<Address>, Text> {
    let Some(Tag::Compound(tag)) = data.get(&key.into()) else {
        return if data.contains_key(&key.into()) {
            Err(error("cargo"))
        } else {
            Ok(None)
        };
    };
    let (Some(Tag::Long(grid)), Some(Tag::IntArray(pos))) =
        (tag.get(&"Vessel".into()), tag.get(&"Pos".into()))
    else {
        return Err(error("cargo"));
    };
    if *grid == 0 {
        return Err(error("cargo"));
    }
    Ok(Some((
        *grid as u64,
        pos.as_slice().try_into().map_err(|_| error("cargo"))?,
    )))
}

fn write_target(data: &mut Compound, key: &str, target: Option<Address>) {
    if let Some((grid, pos)) = target {
        data.insert(
            key.into(),
            Tag::Compound(Compound::from([
                ("Vessel".into(), Tag::Long(grid as i64)),
                ("Pos".into(), Tag::IntArray(pos.to_vec())),
            ])),
        );
    } else {
        data.remove(&key.into());
    }
}

struct Port {
    at: BlockSide,
    holder: BlockEntityRef,
}

fn extended(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> bool {
    let Some(state) = read(host, level, pos) else {
        return false;
    };
    state.name == BASE
        && state.flag("powered")
        && state.flag("extended")
        && direction(&state).is_some_and(|face| {
            read(host, level, front(pos, face)).is_some_and(|s| owned(&s, face))
        })
}

impl Port {
    fn local_data(&self, host: &dyn ServerHost) -> Option<Compound> {
        let BlockSide { level, pos, .. } = self.at;
        if host.level(host.dimension()) != Some(level)
            || host.block_entity(level, pos) != Some(self.holder)
            || read(host, level, pos)?.name != BASE
        {
            return None;
        }
        self.holder.data(host)
    }

    fn peer(&self, host: &dyn ServerHost) -> Option<Address> {
        let BlockSide { level, pos, .. } = self.at;
        if !extended(host, level, pos) {
            return None;
        }
        let here = (0, pos);
        let dim = host.dimension();
        let peer = lock().dock_locks.get(dim)?.iter().find_map(|&[a, b]| {
            if a == here {
                Some(b)
            } else if b == here {
                Some(a)
            } else {
                None
            }
        })?;
        if peer.0 == 0 && !extended(host, level, peer.1) {
            return None;
        }
        Some(peer)
    }
}

fn indexed(dimension: &str, part: Part) -> Vec<Pos> {
    let s = lock();
    if !s.loaded {
        return Vec::new();
    }
    let mut positions: Vec<_> = s
        .docks
        .iter()
        .filter_map(|((dim, pos), &p)| (dim == dimension && p == part).then_some(*pos))
        .collect();
    positions.sort_unstable();
    positions
}

fn center(pos: Pos) -> Vec3 {
    pos.map(|n| f64::from(n) + 0.5)
}

pub(super) fn extension_sound(
    host: &mut dyn ServerHost,
    level: LevelRef,
    at: Vec3,
    extended: bool,
) {
    let event = if extended {
        "simulated:block.docking_connector.extend"
    } else {
        "simulated:block.docking_connector.retract"
    };
    let _ = level.play_sound(host, event, at, SoundSource::Blocks, 0.75, 1.);
}

pub(super) fn prepare(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dimension: &str,
    steps: &mut Vec<DockMotion>,
) -> Docks {
    let mut docks = Docks::default();
    if let Some(locks) = lock().dock_locks.get(dimension) {
        docks.locks.clone_from(locks);
    }
    // A broken or rotated base leaves only its own tip to clear. Defer either
    // half across an unloaded boundary until both positions can be verified.
    for pos in indexed(dimension, Part::Head) {
        let Some(state) = read(host, level, pos) else {
            continue;
        };
        if state.name != HEAD {
            lock().docks.remove(&(dimension.to_owned(), pos));
            continue;
        }
        let Some(back) = direction(&state) else {
            continue;
        };
        let Some(parent) = read(host, level, front(pos, back)) else {
            continue;
        };
        if !is_parent(&parent, back) {
            write(host, level, pos, "minecraft:air");
        }
    }
    for pos in indexed(dimension, Part::Base) {
        let Some(state) = read(host, level, pos) else {
            continue;
        };
        if state.name != BASE {
            let mut s = lock();
            let key = (dimension.to_owned(), pos);
            s.docks.remove(&key);
            s.dock_outputs.remove(&key);
            s.dock_strokes.remove(&key);
            continue;
        }
        let Some(face) = direction(&state) else {
            continue;
        };
        let extension = front(pos, face);
        let Some(other) = read(host, level, extension) else {
            continue;
        };
        let Some(signal) = level.best_neighbor_signal(&*host, pos) else {
            continue;
        };
        let powered = signal > 0;
        let own = owned(&other, face);
        let free = matches!(
            other.name.as_str(),
            "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
        );
        let target = powered && (free || own);
        let facing = Facing::from_name(face.name()).expect("cardinal axis");
        let key = (dimension.to_owned(), pos);
        let saved = travel(lock().dock_strokes.get(&key).copied(), facing);
        let mut stroke = saved.unwrap_or_else(|| Travel::settled(state.flag("extended")));
        let reversing = target != stroke.extending;
        let from = stroke.step;
        stroke.advance(target);
        let contact = stroke.head;
        if contact && !own && !write(host, level, extension, &head(face)) {
            continue;
        }
        if !powered && own && !write(host, level, extension, "minecraft:air") {
            continue;
        }
        // Neighbour callbacks may have replaced the base during the tip write.
        if read(host, level, pos).is_none_or(|b| b.name != BASE || direction(&b) != Some(face)) {
            continue;
        }
        if !write(host, level, pos, &base(face, powered, stroke.step == 10)) {
            continue;
        }
        if stroke.step != from {
            steps.push(((0, pos), from, stroke.step));
            docks.move_ground(extension, facing, stroke.step);
        }
        let retry =
            (saved.is_some() || stroke.step != from) && !sync_imported(host, level, pos, stroke);
        if retry || (1..10).contains(&stroke.step) {
            lock().dock_strokes.insert(
                key,
                Stroke {
                    face: facing,
                    travel: stroke,
                },
            );
        } else {
            lock().dock_strokes.remove(&key);
        }
        if contact && read(host, level, extension).is_some_and(|s| owned(&s, face)) {
            docks.extend(pos, facing);
        }
        if reversing {
            extension_sound(host, level, center(pos), target);
        }
    }
    docks
}

// A release can happen between solver steps (landing, merge or deletion).
// Keep the last advertised endpoints separate from the authoritative joints.
pub(super) type Clamps = std::collections::BTreeSet<Address>;

fn endpoints(locks: &Locks) -> Clamps {
    locks.iter().flatten().copied().collect()
}

pub(super) fn restore_clamps(state: &mut State) {
    state.dock_feet.retain(|_, feet| {
        feet.retain(|&(_, value, _)| (0.0..=1.0).contains(&value));
        feet.sort_unstable_by_key(|f| f.0);
        feet.dedup_by_key(|f| f.0);
        !feet.is_empty()
    });
    state.dock_clamps = state
        .dock_locks
        .iter()
        .map(|(dim, locks)| (dim.clone(), endpoints(locks)))
        .collect();
}

fn packets(
    dimension: &str,
    ends: &[Address],
    locked: bool,
    initial: bool,
) -> impl Iterator<Item = ServerMsg> {
    ends.chunks(512).map(move |batch| ServerMsg::DockClamps {
        dimension: dimension.to_owned(),
        locked,
        initial,
        ends: batch.to_vec(),
    })
}

fn motion_packets<'a>(
    dimension: &'a str,
    steps: &'a mut [DockMotion],
) -> impl Iterator<Item = ServerMsg> + 'a {
    steps.sort_unstable_by_key(|s| s.0);
    steps.chunks(512).map(move |batch| ServerMsg::DockTravel {
        dimension: dimension.into(),
        steps: batch.to_vec(),
    })
}

pub(super) fn sync_motion(host: &mut dyn ServerHost, dimension: &str, steps: &mut [DockMotion]) {
    for msg in motion_packets(dimension, steps) {
        broadcast_msg(host, &msg);
    }
}

pub(super) fn login(host: &mut dyn ServerHost, uuid: u128) {
    let state = lock();
    let current = state.dock_clamps.clone();
    let feet = state.dock_feet.clone();
    let mut moving = HashMap::<String, Vec<DockMotion>>::new();
    let mut add = |dim: &str, end, step| {
        if (1..10).contains(&step) {
            moving
                .entry(dim.into())
                .or_default()
                .push((end, step, step));
        }
    };
    for ((dim, pos), stroke) in &state.dock_strokes {
        add(dim, (0, *pos), stroke.travel.step);
    }
    for vessel in state.vessels.values() {
        for cell in &vessel.body.blocks {
            if let Some(travel) = cell.dock {
                add(&vessel.dimension, (vessel.body.id, cell.local), travel.step);
            }
        }
    }
    drop(state);
    for (dim, mut steps) in moving {
        for msg in motion_packets(&dim, &mut steps) {
            send_to_player(host, uuid, &msg);
        }
    }
    for (dim, ends) in current {
        let ends: Vec<_> = ends.into_iter().collect();
        for msg in packets(&dim, &ends, true, true) {
            send_to_player(host, uuid, &msg);
        }
    }
    // Older clients can still render settled endpoints from DockClamps.
    for (dim, partial) in feet {
        for msg in foot_packets(&dim, &partial) {
            send_to_player(host, uuid, &msg);
        }
    }
}

fn foot_packets<'a>(
    dimension: &'a str,
    feet: &'a [crate::net::DockFoot],
) -> impl Iterator<Item = ServerMsg> + 'a {
    feet.chunks(512).map(move |batch| ServerMsg::DockFeet {
        dimension: dimension.into(),
        feet: batch.to_vec(),
    })
}

// Track only moving feet. Settled values are implicit in the locks. A
// reversal must start from the last linear value, before the render easing.
fn advance_feet(state: &mut State, dimension: &str, previous: &Clamps, current: &Clamps) {
    let mut feet = state.dock_feet.remove(dimension).unwrap_or_default();
    let saved = feet.len();
    for &end in previous.symmetric_difference(current) {
        if feet[..saved].binary_search_by_key(&end, |f| f.0).is_err() {
            let locked = current.contains(&end);
            feet.push((end, if locked { 0. } else { 1. }, locked));
        }
    }
    feet.retain_mut(|(end, value, locked)| {
        *locked = current.contains(end);
        *value = crate::net::advance_foot(*value, *locked);
        *value > 0. && *value < 1.
    });
    if !feet.is_empty() {
        feet.sort_unstable_by_key(|f| f.0);
        state.dock_feet.insert(dimension.into(), feet);
    }
}

fn sync_clamps(host: &mut dyn ServerHost, dimension: &str, locks: &Locks) {
    let current = endpoints(locks);
    let mut state = lock();
    if !state.dock_feet.contains_key(dimension)
        && state
            .dock_clamps
            .get(dimension)
            .map_or(current.is_empty(), |old| *old == current)
    {
        return;
    }
    let previous = state.dock_clamps.remove(dimension).unwrap_or_default();
    advance_feet(&mut state, dimension, &previous, &current);
    let opened: Vec<_> = previous.difference(&current).copied().collect();
    let closed: Vec<_> = current.difference(&previous).copied().collect();
    if !current.is_empty() {
        state.dock_clamps.insert(dimension.to_owned(), current);
    }
    drop(state);
    for msg in
        packets(dimension, &opened, false, false).chain(packets(dimension, &closed, true, false))
    {
        broadcast_msg(host, &msg);
    }
}

pub(super) fn publish(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dimension: &str,
    docks: &mut Docks,
) {
    sync_clamps(host, dimension, &docks.locks);
    for &pair in &docks.locks {
        if storage::exchange(host, level, dimension, pair).is_err() {
            log::debug!("Aeronautics: dock transfer deferred in {dimension} at {pair:?}");
        }
    }
    if docks.locks.is_empty() {
        lock().dock_locks.remove(dimension);
    } else {
        let mut state = lock();
        let previous = state.dock_locks.get(dimension);
        let world = |(grid, pos)| {
            if grid == 0 {
                Some(center(pos))
            } else {
                Some(state.vessels.get(&grid)?.body.local_to_world(center(pos)))
            }
        };
        // Both heads form a single lock. Emit one cue at the joint only on entry.
        let mut joints = Vec::new();
        for pair in &docks.locks {
            if previous.is_some_and(|locks| locks.contains(pair)) {
                continue;
            }
            if let [Some(a), Some(b)] = pair.map(world) {
                joints.push(v_scale(v_add(a, b), 0.5));
            }
        }
        state
            .dock_locks
            .insert(dimension.into(), std::mem::take(&mut docks.locks));
        drop(state);
        for at in joints {
            let pitch = level
                .with_random(host, |rng| 0.9 + rng.next_float() * 0.3)
                .unwrap_or(1.);
            let _ = level.play_sound(
                host,
                "simulated:block.docking_connector.dock",
                at,
                SoundSource::Blocks,
                1.,
                pitch,
            );
        }
    }
    for pos in indexed(dimension, Part::Base) {
        if !level.is_loaded(&*host, pos) {
            continue;
        }
        let value = docks.reading(0, pos).unwrap_or(0);
        let key = (dimension.to_owned(), pos);
        let old = lock().dock_outputs.insert(key, value);
        if old != Some(value)
            && let Some(state) = level.block_state(&*host, pos)
        {
            let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::OutputSignal);
        }
    }
}

pub(super) fn release_vessel(state: &mut State, dimension: &str, id: u64) {
    if let Some(locks) = state.dock_locks.get_mut(dimension) {
        locks.retain(|pair| !pair.iter().any(|&(v, _)| v == id));
    }
}

pub(super) fn lift(
    host: &dyn ServerHost,
    level: LevelRef,
    dimension: &str,
    pos: Pos,
    cargo: &CargoBlock,
    edits: &mut Vec<Edit>,
    next: &mut State,
) -> Result<Travel, Text> {
    let state = CreateState::parse(&cargo.state);
    let face = direction(&state).ok_or_else(|| error("state"))?;
    let tip = front(pos, face);
    let other = read(host, level, tip).ok_or_else(|| error("unloaded"))?;
    let dim = dimension.to_owned();
    if let Some(locks) = next.dock_locks.get_mut(dimension) {
        locks.retain(|pair| !pair.contains(&(0, pos)));
    }
    if owned(&other, face) {
        let air = host
            .block_state_id("minecraft:air")
            .ok_or_else(|| error("state"))?;
        edits.push(Edit {
            pos: tip,
            before: Cell::capture(host, level, tip)?,
            after: Cell::empty(air),
        });
        next.docks.remove(&(dim.clone(), tip));
    }
    let key = (dim, pos);
    next.docks.remove(&key);
    next.dock_outputs.remove(&key);
    let facing = Facing::from_name(face.name()).expect("cardinal axis");
    let mut motion = match travel(next.dock_strokes.remove(&key), facing) {
        Some(motion) => motion,
        None => cargo_motion(cargo)?,
    };
    motion.head &= owned(&other, face);
    Ok(motion)
}

pub(super) fn land(
    host: &dyn ServerHost,
    dim: &str,
    pos: Pos,
    cell: &mut Cell,
    motion: Travel,
    next: &mut State,
) -> Result<(), Text> {
    let state = CreateState::parse(
        &host
            .block_state_string(cell.state)
            .ok_or_else(|| error("state"))?,
    );
    let face = direction(&state).ok_or_else(|| error("state"))?;
    if let Some(data) = cell.data_mut()
        && imported(data).is_some()
    {
        data.extend(motion_tags(motion));
    }
    let key = (dim.to_owned(), pos);
    if (1..10).contains(&motion.step) {
        let face = Facing::from_name(face.name()).expect("cardinal axis");
        next.dock_strokes.insert(
            key.clone(),
            Stroke {
                face,
                travel: motion,
            },
        );
    } else {
        next.dock_strokes.remove(&key);
    }
    next.docks.insert(key, Part::Base);
    Ok(())
}

/// Compare before machine edits can change the order of the cargo slots.
/// A tip appears one tick after the block state already says EXTENDED.
pub(super) fn motion(
    previous: &RigidContraption,
    current: &RigidContraption,
    sounds: &mut Vec<(Vec3, bool)>,
    steps: &mut Vec<DockMotion>,
) -> bool {
    let mut tip_changed = false;
    for (before, after) in previous.blocks.iter().zip(&current.blocks) {
        let Some(now) = after.dock else { continue };
        let old = before.dock.unwrap_or_default();
        if old.step != now.step {
            steps.push(((current.id, after.local), old.step, now.step));
        }
        tip_changed |= old.head != now.head;
        if old.extending != now.extending {
            sounds.push((current.local_to_world(center(after.local)), now.extending));
        }
    }
    tip_changed
}

pub(super) fn update_cargo(cargo: &mut [CargoBlock], body: &mut RigidContraption) -> bool {
    let mut changed = false;
    for (block, item) in body.blocks.iter_mut().zip(cargo) {
        if block.id != BASE {
            continue;
        }
        let powered = body.onboard.signals.contains_key(&block.local);
        let extended = block.dock.is_some_and(|d| d.step == 10);
        let Some(face) = Dir::from_name(block.facing.as_str()) else {
            continue;
        };
        let text = base(face, powered, extended);
        if text != item.state {
            item.state = text;
            block.powered = powered;
            if let Some(m) = block.machine.as_mut() {
                m.properties = CreateState::parse(&item.state).props;
            }
            changed = true;
        }
    }
    changed
}

pub(super) fn append_heads(snapshot: &mut crate::net::VesselSnapshot, body: &RigidContraption) {
    let n = snapshot.blocks.len();
    for i in 0..n {
        let block = &mut snapshot.blocks[i];
        if block.block_id != BASE {
            continue;
        }
        let motion = body.blocks[i].dock.unwrap_or_default();
        if !motion.head {
            block.shape = crate::net::dock_shape(block.facing, motion.step);
            continue;
        }
        block.shape = None;
        let Some(face) = Dir::from_name(block.facing.as_str()) else {
            continue;
        };
        let mut tip = block.clone();
        tip.local = front(block.local, face);
        tip.block_id = HEAD.into();
        tip.state = Some(head(face));
        tip.facing = Facing::from_name(face.opposite().name()).expect("cardinal face");
        // The reference shape spans the head and its base. The base already
        // contributes its own cube to the hull, so add only the new cell.
        tip.shape = None;
        snapshot.blocks.push(tip);
    }
}
