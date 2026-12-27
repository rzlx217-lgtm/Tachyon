//! Saved, directional instruments. Synchronous redstone callbacks can run while
//! the host has checked out a block entity or the vessel lock is held.
use super::{CreateState, Pos, gimbal, navigation};
use create_kinetics::{
    Axis, Dir,
    rules::contraption::{Transform, rotate_dir},
};
use mod_api::{
    BlockEntityPart, BlockPart, BlockState, Compound, HostSide, LevelRef, ModContainer,
    NeighbourUpdate, ServerHost, Tag,
};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

pub(super) fn handles(id: &str) -> bool {
    matches!(id, gimbal::BLOCK | navigation::BLOCK)
}

pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    for id in [gimbal::BLOCK, navigation::BLOCK] {
        let kind = r
            .block_entity_type(id.strip_prefix("simulated:").unwrap())
            .blocks(&[id])
            .build();
        if id == navigation::BLOCK {
            // The table's one stack must travel and drop with the block. Only
            // player interactions can associate a recovery compass with its owner.
            let key = r.block_key(id);
            r.block_container(
                &key,
                ModContainer {
                    slots: 1,
                    ..Default::default()
                },
            );
        }
        r.block_entity_part(&kind, Instrument(id))
            .expect("native instrument");
    }
}

pub(super) fn initial(id: &str) -> Compound {
    if id == gimbal::BLOCK {
        gimbal::new_data()
    } else {
        Compound::new()
    }
}

struct Instrument(&'static str);
type Outputs = HashMap<(&'static str, Pos), [u8; 6]>;
fn outputs() -> MutexGuard<'static, Outputs> {
    static CACHE: LazyLock<Mutex<Outputs>> = LazyLock::new(Mutex::default);
    CACHE.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn clear() {
    outputs().clear();
}

fn powers(state: &CreateState, data: &Compound) -> [u8; 6] {
    match state.name.as_str() {
        gimbal::BLOCK => Dir::ALL.map(|face| gimbal::signal(data, face)),
        navigation::BLOCK => Dir::ALL.map(|face| navigation::signal(data, face)),
        _ => [0; 6],
    }
}

// Landing rotates the saved outputs with the block. In particular, the
// gimbal retains its last reading on land until it moves again.
pub(crate) fn rotate(id: &str, data: &mut Compound, transform: &Transform) {
    if !handles(id) || transform.quarters.rem_euclid(4) == 0 {
        return;
    }
    let mut rotated = [0; 6];
    let levels = powers(&CreateState::new(id), data);
    for (face, power) in Dir::ALL.into_iter().zip(levels) {
        rotated[rotate_dir(face, transform.axis, transform.quarters) as usize] = power;
    }
    if id == navigation::BLOCK && data.contains_key(&"NavPower".into()) {
        data.insert(
            "NavPower".into(),
            Tag::IntArray(rotated.map(i32::from).to_vec()),
        );
    } else if id == gimbal::BLOCK
        && let Some(Tag::Compound(saved)) = data.get_mut(&"Powers".into())
    {
        for (face, power) in Dir::ALL.into_iter().zip(rotated) {
            saved.insert(face.name().into(), Tag::Int(i32::from(power)));
        }
    }
}

fn strong(state: &CreateState, side: Dir) -> bool {
    state.is(navigation::BLOCK)
        && side == Dir::Up
        && state.dir("facing").is_some_and(|f| f.axis() != Axis::Y)
}

fn notify(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    block: BlockState,
    state: &CreateState,
) {
    let _ = level.update_neighbors(host, pos, block, NeighbourUpdate::Neighbours);
    let above = [pos[0], pos[1] + 1, pos[2]];
    if strong(state, Dir::Up)
        && let Some(base) = level.block_state(&*host, above)
    {
        let _ = level.update_neighbors(host, above, base, NeighbourUpdate::Neighbours);
    }
}

pub(super) fn publish(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, data: &Compound) {
    let Some(block) = level.block_state(&*host, pos) else {
        return;
    };
    let Some(text) = host.block_state_string(block) else {
        return;
    };
    let state = CreateState::parse(&text);
    if !handles(&state.name) {
        return;
    }
    let levels = powers(&state, data);
    if outputs().insert((host.dimension(), pos), levels) != Some(levels) {
        notify(host, level, pos, block, &state);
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
        if !handles(&state.name) {
            continue;
        }
        let key = (host.dimension(), pos);
        if level.block_state(&*host, pos) == Some(block) {
            let Some(data) = host.block_entity(level, pos).and_then(|be| be.data(&*host)) else {
                continue;
            };
            let levels = powers(&state, &data);
            if outputs().insert(key, levels) == Some(levels) {
                continue;
            }
        } else {
            outputs().remove(&key);
        }
        updates.push((pos, block, state));
    }
    for (pos, block, state) in updates {
        notify(host, level, pos, block, &state);
    }
}

#[mod_api::horizon_part]
impl BlockPart for Instrument {
    fn is_signal_source(
        &self,
        _: &dyn mod_api::LevelHost,
        event: &mut mod_api::IsSignalSourceEvent,
    ) {
        event.source = true;
    }
    fn should_check_weak_power(
        &self,
        _: &dyn mod_api::LevelHost,
        event: &mut mod_api::ShouldCheckWeakPowerEvent,
    ) {
        event.check = false;
    }
    fn should_redstone_wire_connect_to(
        &self,
        _: &dyn mod_api::LevelHost,
        event: &mut mod_api::ShouldRedstoneWireConnectToEvent,
    ) {
        event.connected = event.direction.is_some();
    }
    fn block_signal(&self, level: &dyn mod_api::LevelHost, event: &mut mod_api::BlockSignalEvent) {
        event.signal = 0;
        let Some(face) = Dir::from_normal(event.face.normal()) else {
            return;
        };
        if event.direct
            && !level
                .state_string(event.state)
                .is_some_and(|s| strong(&CreateState::parse(&s), face))
        {
            return;
        }
        let key = (
            event.dimension.key().id(),
            [event.pos.x, event.pos.y, event.pos.z],
        );
        if let Some(levels) = outputs().get(&key) {
            event.signal = i32::from(levels[face as usize]);
        }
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
impl BlockEntityPart for Instrument {
    fn block_entity(
        &self,
        _: mod_api::LevelSide<'_>,
        _: &mut mod_api::BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(initial(self.0))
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
        // Never send private target coordinates, owner or inventory components.
        let mut tag = Compound::new();
        for key in [
            "ScrollValue1",
            "ScrollValue2",
            "x_angle",
            "zz_angle",
            "Powers",
            "RelativeAngle",
            "NavPower",
        ] {
            if let Some(v) = event.entity.nbt.get(&key.into()) {
                tag.insert(key.into(), v.clone());
            }
        }
        Some(tag)
    }
    fn block_entity_ticks(
        &self,
        _: &dyn mod_api::Host,
        event: &mut mod_api::BlockEntityTicksEvent<'_>,
    ) {
        event.ticks = self.0 == navigation::BLOCK;
    }
    fn block_entity_tick(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::BlockEntityTickEvent<'_>,
    ) {
        let mut changed = false;
        if self.0 == navigation::BLOCK
            && let Some(level) = host.level(host.dimension())
            && let Some(text) = level
                .block_state(&*host, event.pos)
                .and_then(|s| host.block_state_string(s))
            && let Some(face) = CreateState::parse(&text).dir("facing")
        {
            let stack = event.entity.items.first().and_then(Option::as_ref).cloned();
            changed = navigation::tick(
                host,
                level,
                event.pos,
                face,
                &mut event.entity.nbt,
                stack.as_ref(),
            );
            publish(host, level, event.pos, &event.entity.nbt);
            if changed {
                host.block_entity_sync(event.pos);
            }
        }
        if !changed {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }
}
use super::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gimbal_and_navigation_publish_independent_sides() {
        let mut data = gimbal::new_data();
        let saved = [0, 1, 5, 7, 9, 20];
        let mut nbt = match data.remove(&"Powers".into()) {
            Some(Tag::Compound(c)) => c,
            _ => Compound::new(),
        };
        for (face, power) in Dir::ALL.into_iter().zip(saved) {
            nbt.insert(face.name().into(), Tag::Int(power));
        }
        data.insert("Powers".into(), Tag::Compound(nbt));
        assert_eq!(
            powers(&CreateState::new(gimbal::BLOCK), &data),
            [0, 1, 5, 7, 9, 15]
        );
        let table = Compound::from([("NavPower".into(), Tag::IntArray(vec![2, 4, 6, 8, 10, 12]))]);
        assert_eq!(
            powers(&CreateState::new(navigation::BLOCK), &table),
            [2, 4, 6, 8, 10, 12]
        );
        assert_eq!(
            strong(
                &CreateState::parse("simulated:navigation_table[facing=north]"),
                Dir::Up
            ),
            true
        );
        assert_eq!(
            strong(
                &CreateState::parse("simulated:navigation_table[facing=up]"),
                Dir::Up
            ),
            false
        );
        assert_eq!(
            strong(
                &CreateState::parse("simulated:gimbal_sensor[facing=north]"),
                Dir::Up
            ),
            false
        );
    }

    #[test]
    fn vessel_landing_rotation_moves_gimbal_and_compass_outputs_with_the_block() {
        let transform = Transform {
            offset: [0; 3],
            axis: Axis::Y,
            quarters: 1,
        };
        let mut nav = Compound::from([("NavPower".into(), Tag::IntArray(vec![0, 0, 11, 0, 0, 0]))]);
        rotate(navigation::BLOCK, &mut nav, &transform);
        assert_eq!(navigation::signal(&nav, Dir::West), 11);
        assert_eq!(navigation::signal(&nav, Dir::North), 0);
        let mut gimbal_data = gimbal::new_data();
        let mut saved = Compound::new();
        saved.insert(Dir::North.name().into(), Tag::Int(13));
        gimbal_data.insert("Powers".into(), Tag::Compound(saved));
        rotate(gimbal::BLOCK, &mut gimbal_data, &transform);
        assert_eq!(gimbal::signal(&gimbal_data, Dir::West), 13);
        assert_eq!(gimbal::signal(&gimbal_data, Dir::North), 0);
    }
}
