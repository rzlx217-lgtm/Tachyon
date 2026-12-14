//! The server owns the pilot/seat pair. A repeated Use is a request to sit, never to leave.
use super::*;
use crate::net::VesselSnapshot;

const INPUT_TIMEOUT: u8 = 10;

impl ActiveVessel {
    fn seat_at(&self, seat: Pos) -> bool {
        self.body
            .blocks
            .iter()
            .any(|b| b.local == seat && crate::pilot_station(&b.id))
    }

    pub(super) fn seated(&self) -> bool {
        self.pilot.is_some() && self.pilot_seat.is_some_and(|s| self.seat_at(s))
    }

    fn set_pilot(&mut self, assignment: Option<(u128, Pos)>) {
        (self.pilot, self.pilot_seat) = assignment.unzip();
        self.last_input = PilotInput::default();
        self.input_lifetime = 0;
    }
}

impl State {
    pub(super) fn nearest_station(
        &self,
        dimension: &str,
        eye: Vec3,
        reach: f64,
    ) -> Option<(u64, Pos)> {
        self.vessels
            .values()
            .filter(|v| v.dimension == dimension && v.pilot.is_none())
            .flat_map(|v| {
                v.body
                    .blocks
                    .iter()
                    .filter(|b| crate::pilot_station(&b.id))
                    .map(move |b| {
                        let point = v.body.local_to_world(b.local.map(|c| f64::from(c) + 0.5));
                        (v_len(v_sub(point, eye)), v.body.id, b.local)
                    })
            })
            .filter(|(distance, _, _)| *distance <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)))
            .map(|(_, id, seat)| (id, seat))
    }

    pub(super) fn leave(&mut self, uuid: u128) -> Option<VesselSnapshot> {
        let id = self.pilots.remove(&uuid)?;
        let v = self.vessels.get_mut(&id)?;
        if v.pilot != Some(uuid) {
            return None;
        }
        v.set_pilot(None);
        Some(v.snapshot(grabber_of(&self.grabs, id)))
    }

    pub(super) fn sit(
        &mut self,
        uuid: u128,
        dim: &str,
        id: u64,
        seat: Pos,
    ) -> Result<Vec<VesselSnapshot>, Text> {
        let v = self.vessels.get(&id).ok_or_else(|| error("missing"))?;
        if v.dimension != dim || !v.seat_at(seat) {
            return Err(error("seat"));
        }
        if v.pilot.is_some_and(|p| p != uuid) {
            return Err(error("occupied"));
        }
        if self.pilots.get(&uuid) == Some(&id)
            && v.pilot == Some(uuid)
            && v.pilot_seat == Some(seat)
        {
            return Ok(Vec::new());
        }
        let mut updates = Vec::new();
        if let Some(previous) = self.leave(uuid)
            && previous.id != id
        {
            updates.push(previous);
        }
        let v = self.vessels.get_mut(&id).expect("checked station");
        v.set_pilot(Some((uuid, seat)));
        self.pilots.insert(uuid, id);
        updates.push(v.snapshot(grabber_of(&self.grabs, id)));
        Ok(updates)
    }

    pub(super) fn controls(&mut self, uuid: u128, dim: &str, id: u64, input: PilotInput) {
        if self.pilots.get(&uuid) == Some(&id)
            && let Some(v) = self.vessels.get_mut(&id)
            && v.dimension == dim
            && v.pilot == Some(uuid)
            && v.seated()
        {
            v.last_input = input.clamped();
            v.input_lifetime = INPUT_TIMEOUT;
        }
    }

    pub(super) fn expire_controls(
        &mut self,
        dim: &str,
        present: impl Fn(u128) -> bool,
    ) -> Vec<(u128, VesselSnapshot)> {
        let mut gone = Vec::new();
        for v in self.vessels.values_mut().filter(|v| v.dimension == dim) {
            let Some(uuid) = v.pilot else { continue };
            if !present(uuid) || !v.seated() {
                gone.push(uuid);
                continue;
            }
            v.input_lifetime = v.input_lifetime.saturating_sub(1);
            if v.input_lifetime == 0 {
                v.last_input = PilotInput::default();
            }
        }
        gone.into_iter()
            .filter_map(|uuid| self.leave(uuid).map(|snap| (uuid, snap)))
            .collect()
    }
}

pub(super) fn mount(host: &mut dyn ServerHost, uuid: u128, dim: &str, id: u64, seat: Pos) {
    let result = lock().sit(uuid, dim, id, seat);
    match result {
        Err(message) => tell_error(host, uuid, message),
        Ok(updates) => {
            release_grab(host, uuid);
            for snap in updates {
                broadcast_msg(host, &ServerMsg::Snapshot(snap));
            }
            send_to_player(host, uuid, &ServerMsg::SetLocalPilot(id));
        }
    }
}

/// Zero requests entry, a nonzero id exits that vessel only. Delayed packets must
/// not switch the player back into a seat or eject them from a new vehicle.
pub(super) fn request(host: &mut dyn ServerHost, uuid: u128, requested: u64) {
    let current = lock().pilots.get(&uuid).copied();
    if requested != 0 {
        if current == Some(requested) {
            let update = lock().leave(uuid);
            if let Some(snap) = update {
                broadcast_msg(host, &ServerMsg::Snapshot(snap));
            }
            send_to_player(host, uuid, &ServerMsg::SetLocalPilot(0));
        }
        return;
    }
    if current.is_some() {
        return;
    }
    let Some(player) = host.player(uuid) else {
        return;
    };
    let dim = player_dim(host, player);
    let Some((eye, _)) = crate::interact::player_eye_and_look(host, player) else {
        return;
    };
    let reach = if player.game_mode(host).is_some_and(|m| m as i32 == 1) {
        5.0
    } else {
        4.5
    };
    let station = lock().nearest_station(&dim, eye, reach);
    if let Some((id, seat)) = station {
        mount(host, uuid, &dim, id, seat);
    } else {
        tell_error(host, uuid, error("seat"));
    }
}
