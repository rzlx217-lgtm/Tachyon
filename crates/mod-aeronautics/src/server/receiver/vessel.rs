//! The editor belongs to the cell the server raycast hit. A later packet
//! cannot retarget a different hull, an index shifted by mining, or terrain.
use super::{Compound, CreateState, MODULATING, Pos, ServerHost, closest, output, range};
use crate::{
    interact::VesselHit,
    net::{ReceiverReading, ServerMsg},
    server::{self, State},
};
use aeronautics_physics::Facing;
use mod_api::PlayerRef;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone)]
pub(in crate::server) struct Editor {
    session: u64,
    dimension: String,
    vessel: u64,
    index: usize,
    local: Pos,
    facing: Facing,
    last: ReceiverReading,
}

fn reading(data: &Compound) -> ReceiverReading {
    ReceiverReading {
        closest: closest(data),
        powered: output(data) > 0,
    }
}

impl Editor {
    fn data(&self, state: &State, host: &dyn ServerHost, player: PlayerRef) -> Option<Compound> {
        if player.dimension(host)?.to_string() != self.dimension {
            return None;
        }
        let vessel = state.vessels.get(&self.vessel)?;
        let cell = vessel.body.blocks.get(self.index)?;
        if vessel.dimension != self.dimension
            || vessel.body.id != self.vessel
            || cell.local != self.local
            || cell.id != MODULATING
            || cell.facing != self.facing
        {
            return None;
        }
        // Both points can move between opening and committing the screen.
        let target = vessel.body.local_to_world(range::bottom(self.local));
        let feet = state.rider_eye(&self.dimension, player.uuid(), 0.);
        if !range::can_edit(host, player, host.level(&self.dimension)?, target, feet) {
            return None;
        }
        let cargo = vessel.cargo.get(self.index)?;
        let block = CreateState::parse(&cargo.state);
        if block.name != MODULATING || block.dir("facing")?.name() != self.facing.as_str() {
            return None;
        }
        cargo.data().ok()?
    }
}

pub(super) fn open(
    state: &mut State,
    host: &dyn ServerHost,
    player: PlayerRef,
    dimension: &str,
    hit: &VesselHit,
    facing: Facing,
) -> Option<ServerMsg> {
    // Keep the counter outside the world. Delayed packets from a previous
    // save must not match its successor even when the vessel ids coincide.
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let session = NEXT.fetch_add(1, Ordering::Relaxed);
    let mut editor = Editor {
        session,
        dimension: dimension.to_owned(),
        vessel: hit.vessel_id,
        index: hit.block_index,
        local: hit.local,
        facing,
        last: ReceiverReading {
            closest: 0.,
            powered: false,
        },
    };
    let data = editor.data(state, host, player)?;
    editor.last = reading(&data);
    let message = ServerMsg::OpenVesselReceiver {
        session,
        dimension: dimension.to_owned(),
        range: range::read(&data),
        reading: editor.last,
    };
    state.receiver_editors.insert(player.uuid(), editor);
    Some(message)
}

/// Both filter and range edits keep the previous signal until the next
/// machine tick. Roll back the cargo and its metadata together on failure.
pub(super) fn save(
    state: &mut State,
    host: &dyn ServerHost,
    id: u64,
    index: usize,
    data: &Compound,
) -> bool {
    let Some(cargo) = state
        .vessels
        .get_mut(&id)
        .and_then(|v| v.cargo.get_mut(index))
    else {
        return false;
    };
    let mut next = cargo.clone();
    if next.replace_data(data).is_err() {
        return false;
    }
    let old = std::mem::replace(cargo, next);
    if server::persist(host, state).is_err() {
        state.vessels.get_mut(&id).unwrap().cargo[index] = old;
        return false;
    }
    true
}

pub(in crate::server) fn configure_vessel(
    host: &mut dyn ServerHost,
    uuid: u128,
    session: u64,
    bounds: Option<[i32; 2]>,
) {
    let mut state = server::lock();
    let Some(editor) = state
        .receiver_editors
        .get(&uuid)
        .filter(|e| e.session == session)
    else {
        return;
    };
    let Some(bounds) = bounds else {
        state.receiver_editors.remove(&uuid);
        return;
    };
    if !range::valid(bounds) {
        return;
    }
    let (id, index, local) = (editor.vessel, editor.index, editor.local);
    if let Some(mut data) = host.player(uuid).and_then(|p| editor.data(&state, host, p)) {
        if !range::set(&mut data, bounds) {
            return;
        }
        if save(&mut state, host, id, index, &data) {
            drop(state);
            super::sync_visual(host, id, local, MODULATING, &data);
            return;
        }
    }
    state.receiver_editors.remove(&uuid);
    drop(state);
    server::send_to_player(
        host,
        uuid,
        &ServerMsg::VesselReceiverUpdate {
            session,
            reading: None,
        },
    );
}

/// Only the viewer needs the live dial. A distance change does not require a
/// full vessel snapshot, and must never overwrite the two unsent inputs.
pub(in crate::server) fn sync_editors(host: &mut dyn ServerHost, dimension: &str) {
    let mut state = server::lock();
    let updates: Vec<_> = state
        .receiver_editors
        .iter()
        .filter(|(_, e)| e.dimension == dimension)
        .filter_map(|(&uuid, e)| {
            let current = host
                .player(uuid)
                .and_then(|p| e.data(&state, host, p))
                .as_ref()
                .map(reading);
            (current != Some(e.last)).then_some((uuid, e.session, current))
        })
        .collect();
    for &(uuid, _, current) in &updates {
        if let Some(current) = current {
            state.receiver_editors.get_mut(&uuid).unwrap().last = current;
        } else {
            state.receiver_editors.remove(&uuid);
        }
    }
    drop(state);
    for (uuid, session, reading) in updates {
        server::send_to_player(
            host,
            uuid,
            &ServerMsg::VesselReceiverUpdate { session, reading },
        );
    }
}
