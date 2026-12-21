//! The physical extension belongs to the base. It never becomes cargo or a second vessel.
use super::*;
pub(super) use aeronautics_physics::docking::CONNECTOR as BASE;
use aeronautics_physics::docking::Docks;
use mod_api::{
    AnalogOutputEvent, BlockPart, HasAnalogOutputEvent, LevelHost, LevelRef, LevelSide,
    NeighbourUpdate, OnBlockStateChangeEvent,
};

pub(super) const HEAD: &str = "simulated:paired_docking_connector";

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Part {
    Base,
    Head,
}

pub(crate) struct Connector;

#[mod_api::horizon_part]
impl BlockPart for Connector {
    fn on_block_state_change(&self, level: LevelSide<'_>, event: &mut OnBlockStateChangeEvent) {
        let LevelSide::Server(level) = level else {
            return;
        };
        let key = (
            event.dimension.key().id().to_owned(),
            [event.pos.x, event.pos.y, event.pos.z],
        );
        let mut s = lock();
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

pub(super) fn prepare(host: &mut dyn ServerHost, level: LevelRef, dimension: &str) -> Docks {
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
        if parent.name != BASE || direction(&parent) != Some(back.opposite()) {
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
        let extended = powered && (free || own);
        if extended && !own && !write(host, level, extension, &head(face)) {
            continue;
        }
        if !powered && own && !write(host, level, extension, "minecraft:air") {
            continue;
        }
        // Neighbour callbacks may have replaced the base during the tip write.
        if read(host, level, pos).is_none_or(|b| b.name != BASE || direction(&b) != Some(face)) {
            continue;
        }
        if write(host, level, pos, &base(face, powered, extended))
            && extended
            && read(host, level, extension).is_some_and(|s| owned(&s, face))
        {
            docks.extend(pos, Facing::from_name(face.name()).expect("cardinal axis"));
        }
    }
    docks
}

pub(super) fn publish(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dimension: &str,
    docks: &mut Docks,
) {
    if docks.locks.is_empty() {
        lock().dock_locks.remove(dimension);
    } else {
        lock()
            .dock_locks
            .insert(dimension.into(), std::mem::take(&mut docks.locks));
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
    cargo: &mut CargoBlock,
    edits: &mut Vec<Edit>,
    next: &mut State,
) -> Result<(), Text> {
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
    cargo.state = base(face, false, false);
    Ok(())
}

pub(super) fn land(
    host: &dyn ServerHost,
    dim: &str,
    pos: Pos,
    cell: &mut Cell,
    next: &mut State,
) -> Result<(), Text> {
    let state = CreateState::parse(
        &host
            .block_state_string(cell.state)
            .ok_or_else(|| error("state"))?,
    );
    let face = direction(&state).ok_or_else(|| error("state"))?;
    cell.state = host
        .block_state_id(&base(face, false, false))
        .ok_or_else(|| error("state"))?;
    next.docks.insert((dim.to_owned(), pos), Part::Base);
    Ok(())
}

pub(super) fn update_cargo(
    cargo: &mut [CargoBlock],
    body: &mut RigidContraption,
    docks: &Docks,
) -> bool {
    let mut changed = false;
    for (block, item) in body.blocks.iter_mut().zip(cargo) {
        if block.id != BASE {
            continue;
        }
        let powered = body.onboard.signals.contains_key(&block.local);
        let extended = docks.reading(body.id, block.local).is_some();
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

pub(super) fn append_heads(snapshot: &mut crate::net::VesselSnapshot) {
    let n = snapshot.blocks.len();
    for i in 0..n {
        let block = &snapshot.blocks[i];
        if block.block_id != BASE
            || !block
                .state
                .as_ref()
                .is_some_and(|s| CreateState::parse(s).flag("extended"))
        {
            continue;
        }
        let Some(face) = Dir::from_name(block.facing.as_str()) else {
            continue;
        };
        let mut tip = block.clone();
        tip.local = front(block.local, face);
        tip.block_id = HEAD.into();
        tip.state = Some(head(face));
        tip.facing = Facing::from_name(face.opposite().name()).expect("cardinal face");
        tip.shape = Some(Vec::new());
        snapshot.blocks.push(tip);
    }
}
