//! All the plates of an assembled vessel display one name. On landing each
//! plate remembers it until it is removed or assembled again.

use super::{ServerMsg, broadcast_msg, lock, persist, tell_error, v_len, v_sub};
use mod_api::{BlockPart, LevelSide, OnBlockStateChangeEvent, ServerHost, Text};

pub(crate) struct Plate;

#[mod_api::horizon_part]
impl BlockPart for Plate {
    fn on_block_state_change(&self, level: LevelSide<'_>, event: &mut OnBlockStateChangeEvent) {
        if let LevelSide::Server(level) = level
            && event.state == event.old
            && !level
                .state_block(event.new)
                .is_some_and(crate::is_nameplate)
        {
            let pos = [event.pos.x, event.pos.y, event.pos.z];
            lock()
                .landed_names
                .remove(&(event.dimension.key().id().to_owned(), pos));
        }
    }
}

pub(super) fn set(
    host: &mut dyn ServerHost,
    player_id: u128,
    vessel_id: u64,
    block_index: u32,
    name: String,
) {
    let Some(player) = host.player(player_id) else {
        return;
    };
    let Some(dim) = player.dimension(&*host) else {
        return;
    };
    let Some((eye, _)) = crate::interact::player_eye_and_look(&*host, player) else {
        return;
    };
    match rename(
        host,
        &dim.to_string(),
        eye,
        vessel_id,
        block_index as usize,
        &name,
    ) {
        Ok(true) => broadcast_msg(host, &ServerMsg::VesselName { vessel_id, name }),
        Ok(false) => {}
        Err(error) => tell_error(host, player_id, error),
    }
}

pub(super) fn rename(
    host: &dyn ServerHost,
    dimension: &str,
    eye: [f64; 3],
    vessel_id: u64,
    index: usize,
    name: &str,
) -> Result<bool, Text> {
    let mut state = lock();
    let Some(vessel) = state.vessels.get_mut(&vessel_id) else {
        return Ok(false);
    };
    let Some(cell) = vessel.body.blocks.get(index) else {
        return Ok(false);
    };
    if vessel.dimension != dimension || !crate::is_nameplate(&cell.id) || vessel.name == name {
        return Ok(false);
    }
    // The vessel may have moved since the player opened the screen.
    let center = vessel
        .body
        .local_to_world(cell.local.map(|c| f64::from(c) + 0.5));
    if !(0.0..=10.0).contains(&v_len(v_sub(eye, center))) || !crate::net::valid_name(name) {
        return Ok(false);
    }
    let old = std::mem::replace(&mut vessel.name, name.to_owned());
    if let Err(error) = persist(host, &state) {
        state.vessels.get_mut(&vessel_id).unwrap().name = old;
        return Err(error);
    }
    Ok(true)
}
