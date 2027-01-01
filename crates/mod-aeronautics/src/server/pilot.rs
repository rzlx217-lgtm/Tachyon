//! The server owns the pilot/seat pair. A repeated Use is a request to sit, never to leave.
use super::*;
use crate::net::VesselSnapshot;

const INPUT_TIMEOUT: u8 = 10;

impl ActiveVessel {
    pub(super) fn cabin(&self, seat: Pos) -> Option<Vec3> {
        crate::cabin::feet(
            self.body.blocks.iter().map(|b| (b.local, b.id.as_str())),
            seat,
        )
    }
    fn seat_at(&self, seat: Pos) -> bool {
        if seat != [0; 3] && self.cabin(seat).is_some() {
            return true;
        }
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

/// Server-side interactions use the authoritative hull pose. Query before
/// entering a state transaction, since this takes the vessel lock.
pub(super) fn eye_and_look(host: &dyn ServerHost, player: PlayerRef) -> Option<(Vec3, Vec3)> {
    let (eye, look) = crate::interact::player_eye_and_look(host, player)?;
    let height = player.entity().eye_height(host).unwrap_or(1.62);
    let dim = player_dim(host, player);
    let seated = lock().rider_eye(&dim, player.uuid(), height);
    Some((seated.unwrap_or(eye), look))
}

impl State {
    pub(super) fn rider_eye(&self, dim: &str, uuid: u128, height: f64) -> Option<Vec3> {
        let (vessel, seat) = if let Some(id) = self.pilots.get(&uuid) {
            let v = self.vessels.get(id).filter(|v| v.pilot == Some(uuid))?;
            (v, v.pilot_seat?)
        } else {
            let &(id, seat) = self.passengers.get(&uuid)?;
            (self.vessels.get(&id)?, seat)
        };
        if vessel.dimension != dim {
            return None;
        }
        let block = vessel.body.blocks.iter().find(|b| b.local == seat)?;
        let mut eye = vessel
            .cabin(seat)
            .or_else(|| crate::interact::rider_feet(seat, &block.id))?;
        eye[1] += height;
        Some(vessel.body.local_to_world(eye))
    }

    pub(super) fn crew_station(
        &self,
        dim: &str,
        eye: Vec3,
        reach: f64,
    ) -> Option<(u64, Pos, Vec3)> {
        self.vessels.iter().find_map(|(&id, v)| {
            if v.dimension != dim || v.pilot.is_none() || !rocket::boarding(v) {
                return None;
            }
            if !v.body.blocks.iter().any(|b| {
                b.id == mod_quantum_voyages::rocket::blueprint::HATCH
                    && v_len(v_sub(
                        eye,
                        v.body.local_to_world(b.local.map(|i| i as f64 + 0.5)),
                    )) <= reach
            }) {
                return None;
            }
            if self
                .passengers
                .values()
                .filter(|&&(ship, _)| ship == id)
                .count()
                >= 2
            {
                return None;
            }
            let mut seats: Vec<_> = v
                .body
                .blocks
                .iter()
                .filter(|b| b.id == mod_quantum_voyages::rocket::blueprint::SEAT)
                .map(|b| b.local)
                .collect();
            if seats.is_empty() {
                seats.extend(crate::cabin::CHAIRS);
            }
            seats.sort_unstable();
            let seat = seats
                .into_iter()
                .find(|&p| !self.passengers.values().any(|&r| r == (id, p)))?;
            Some((id, seat, v.body.local_to_world(v.cabin(seat)?)))
        })
    }
    pub(super) fn nearest_station(
        &self,
        dimension: &str,
        eye: Vec3,
        reach: f64,
    ) -> Option<(u64, Pos)> {
        self.vessels
            .values()
            .filter(|v| v.dimension == dimension)
            .flat_map(|v| {
                v.body
                    .blocks
                    .iter()
                    .filter(move |b| {
                        crate::pilot_station(&b.id)
                            && v.pilot_seat != Some(b.local)
                            && !self.passengers.values().any(|&r| r == (v.body.id, b.local))
                    })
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
        if v.guidance.is_some() && v.pilot != Some(uuid) {
            return Err(rocket::message("in_flight"));
        }
        if self.passengers.contains_key(&uuid)
            || self.passengers.values().any(|&r| r == (id, seat))
            || v.pilot.is_some_and(|p| p != uuid)
        {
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

    pub(super) fn riders(&self, id: u64) -> ServerMsg {
        let mut passengers: Vec<_> = self
            .passengers
            .iter()
            .filter_map(|(&uuid, &(vessel, pos))| (id == vessel).then_some((uuid, pos)))
            .collect();
        passengers.sort_unstable();
        ServerMsg::Riders {
            vessel_id: id,
            passengers,
        }
    }

    // A second chair may be occupied without acquiring any pilot authority.
    // A rider stays a passenger if the pilot leaves. Dismount before changing roles.
    pub(super) fn board(
        &mut self,
        uuid: u128,
        dim: &str,
        id: u64,
        seat: Pos,
    ) -> Result<Vec<ServerMsg>, Text> {
        let v = self.vessels.get(&id).ok_or_else(|| error("missing"))?;
        if v.dimension != dim || !v.seat_at(seat) {
            return Err(error("seat"));
        }
        if v.guidance.is_some() && v.pilot != Some(uuid) {
            return Err(rocket::message("in_flight"));
        }
        if self.passengers.get(&uuid) == Some(&(id, seat)) {
            return Ok(vec![self.riders(id)]);
        }
        if v.pilot.is_none_or(|p| p == uuid) {
            let mut updates: Vec<_> = self
                .sit(uuid, dim, id, seat)?
                .into_iter()
                .map(ServerMsg::Snapshot)
                .collect();
            if updates.is_empty() {
                updates.push(ServerMsg::Snapshot(
                    self.vessels[&id].snapshot(grabber_of(&self.grabs, id)),
                ));
            }
            return Ok(updates);
        }
        if self.pilots.contains_key(&uuid)
            || self.passengers.contains_key(&uuid)
            || v.pilot_seat == Some(seat)
            || self.passengers.values().any(|&r| r == (id, seat))
        {
            return Err(error("occupied"));
        }
        self.passengers.insert(uuid, (id, seat));
        Ok(vec![self.riders(id)])
    }

    pub(super) fn expire_passengers(
        &mut self,
        dim: &str,
        present: impl Fn(u128) -> bool,
    ) -> Vec<ServerMsg> {
        let mut changed = HashSet::new();
        self.passengers.retain(|&uuid, &mut (id, seat)| {
            let Some(v) = self.vessels.get(&id) else {
                return false;
            };
            if v.dimension != dim || (present(uuid) && v.seat_at(seat)) {
                return true;
            }
            changed.insert(id);
            false
        });
        changed.into_iter().map(|id| self.riders(id)).collect()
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

/// A seated player who was carried through a successful assembly stays a
/// passenger, even when the vessel currently has no pilot.
pub(super) fn board_passenger(
    host: &mut dyn ServerHost,
    uuid: u128,
    id: u64,
    seat: Pos,
) -> Result<(), Text> {
    let player = host.player(uuid).ok_or_else(|| error("missing"))?;
    let dim = player_dim(host, player);
    let update = {
        let mut s = lock();
        let v = s.vessels.get(&id).ok_or_else(|| error("missing"))?;
        if v.dimension != dim || !v.seat_at(seat) {
            return Err(error("seat"));
        }
        if s.pilots.contains_key(&uuid)
            || s.passengers.contains_key(&uuid)
            || v.pilot_seat == Some(seat)
            || s.passengers.values().any(|&r| r == (id, seat))
        {
            return Err(error("occupied"));
        }
        s.passengers.insert(uuid, (id, seat));
        s.riders(id)
    };
    release_grab(host, uuid);
    broadcast_msg(host, &update);
    Ok(())
}

pub(super) fn mount(host: &mut dyn ServerHost, uuid: u128, dim: &str, id: u64, seat: Pos) {
    let result = lock().board(uuid, dim, id, seat);
    match result {
        Err(message) => tell_error(host, uuid, message),
        Ok(updates) => {
            release_grab(host, uuid);
            for update in updates {
                broadcast_msg(host, &update);
            }
            if lock().pilots.get(&uuid) == Some(&id) {
                send_to_player(host, uuid, &ServerMsg::SetLocalPilot(id));
            }
        }
    }
}

pub(super) fn dismount_passenger(
    host: &mut dyn ServerHost,
    uuid: u128,
    requested: Option<u64>,
) -> bool {
    let update = {
        let mut s = lock();
        let Some(&(id, _)) = s.passengers.get(&uuid) else {
            return false;
        };
        if requested.is_some_and(|v| v != id) {
            return true;
        }
        if let Some(v) = s.vessels.get(&id)
            && v.guidance.is_some()
        {
            if !rocket::boarding(v) {
                return true;
            }
            let Some(player) = host.player(uuid) else {
                return true;
            };
            let Some(exit) = rocket::boarding_exit(v) else {
                return true;
            };
            drop(s);
            if !player.entity().teleport_to(host, exit, None) {
                return true;
            }
            player.entity().reset_fall_distance(host);
            s = lock();
        }
        s.passengers.remove(&uuid);
        s.riders(id)
    };
    broadcast_msg(host, &update);
    true
}

/// Zero requests entry, a nonzero id exits that vessel only. Delayed packets must
/// not switch the player back into a seat or eject them from a new vehicle.
pub(super) fn request(host: &mut dyn ServerHost, uuid: u128, requested: u64) {
    if dismount_passenger(host, uuid, Some(requested)) {
        return;
    }
    let current = lock().pilots.get(&uuid).copied();
    if requested != 0 {
        if current == Some(requested) {
            // Prevent an accidental sneak press from dropping a pilot from a
            // 40-block cabin. Brake requests a safe abort while on a route.
            if lock()
                .vessels
                .get(&requested)
                .is_some_and(|v| v.guidance.is_some())
            {
                tell_error(host, uuid, rocket::message("in_flight"));
                return;
            }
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
    if player.is_spectator(host) == Some(false) && player.is_fake(host) == Some(false) {
        let berth = lock().crew_station(&dim, eye, reach);
        if let Some((id, seat, feet)) = berth {
            if let Err(e) = board_passenger(host, uuid, id, seat) {
                tell_error(host, uuid, e);
            } else {
                player.entity().reset_fall_distance(host);
                let _ = player.entity().teleport_to(host, feet, None);
            }
            return;
        }
    }
    let station = lock().nearest_station(&dim, eye, reach);
    if let Some((id, seat)) = station {
        mount(host, uuid, &dim, id, seat);
    } else {
        tell_error(host, uuid, error("seat"));
    }
}
