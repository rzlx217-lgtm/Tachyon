//! A single saved constraint owns both spring blocks. Positions belong to the
//! world grid until their support is lifted, then to the vessel's local grid.
use super::*;
use aeronautics_physics::spring::{
    Connection, End, Size, SnapTimer, beyond_snap_distance, change_length,
};
use aeronautics_physics::{
    BlockCell,
    math::{quat_rotate, v_cross, v_len_sq},
};
use create_kinetics::rules::contraption::rotate_dir;
use mod_api::{BlockFace, Identifier, LevelRef, RandomSource, SupportType};

use crate::spring::{Anchor, Coil, Update};
pub(super) use crate::spring::{BLOCK, Start};
const DT: f64 = 0.05;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Link {
    dimension: String,
    ends: [Anchor; 2],
    length: f64,
    size: Size,
    #[serde(skip)]
    timer: SnapTimer,
}

fn message(key: &str) -> Text {
    Text::translate(format!("tachyon_aeronautics.spring.{key}"), vec![])
}

impl Anchor {
    fn state(self, size: Size) -> String {
        let name = size_name(size);
        format!("{BLOCK}[facing={},size={name}]", self.facing.as_str())
    }

    fn body(self, vessels: &HashMap<u64, ActiveVessel>) -> Option<&RigidContraption> {
        Some(&vessels.get(&self.vessel?)?.body)
    }

    fn end(self, vessels: &HashMap<u64, ActiveVessel>) -> End<'_> {
        End::new(self.body(vessels), self.pos, self.facing)
    }

    fn matches(self, text: &str, size: Size) -> bool {
        let state = CreateState::parse(text);
        state.name == BLOCK
            && state.get("facing") == Some(self.facing.as_str())
            && state.get("size") == Some(size_name(size))
    }

    fn index(self, v: &ActiveVessel) -> Option<usize> {
        v.body.blocks.iter().position(|b| b.local == self.pos)
    }

    fn onboard(self, v: &ActiveVessel, size: Size) -> bool {
        self.index(v).is_some_and(|i| {
            v.body.blocks[i].facing == self.facing && self.matches(&v.cargo[i].state, size)
        })
    }

    // Missing chunk data is not evidence that the block was broken.
    fn supported(self, host: &dyn ServerHost, level: LevelRef) -> Option<bool> {
        let pos = self.support()?;
        if !level.is_loaded(host, pos) {
            return None;
        }
        let face = match self.facing {
            Facing::Up => BlockFace::Up,
            Facing::Down => BlockFace::Down,
            Facing::West => BlockFace::West,
            Facing::East => BlockFace::East,
            Facing::South => BlockFace::South,
            Facing::North => BlockFace::North,
        };
        level.block_face_sturdy(host, pos, face, SupportType::Center)
    }

    fn intact(
        self,
        host: &dyn ServerHost,
        level: LevelRef,
        vessels: &HashMap<u64, ActiveVessel>,
        size: Size,
    ) -> Option<bool> {
        if let Some(id) = self.vessel {
            let v = vessels.get(&id)?;
            return Some(self.onboard(v, size));
        }
        if !level.is_loaded(host, self.pos) {
            return None;
        }
        let state = host.block_state_string(level.block_state(host, self.pos)?)?;
        Some(self.matches(&state, size) && self.supported(host, level)?)
    }

    fn available(
        self,
        host: &dyn ServerHost,
        level: LevelRef,
        s: &State,
        dim: &str,
    ) -> Result<(), Text> {
        if s.springs.iter().any(|l| {
            l.dimension == dim
                && l.ends
                    .iter()
                    .any(|e| e.vessel == self.vessel && e.pos == self.pos)
        }) {
            return Err(message("invalid"));
        }
        if let Some(id) = self.vessel {
            let v = s
                .vessels
                .get(&id)
                .filter(|v| v.dimension == dim)
                .ok_or_else(|| error("missing"))?;
            let support = self.support().ok_or_else(|| message("invalid"))?;
            let block = v
                .body
                .blocks
                .iter()
                .find(|b| b.local == support)
                .ok_or_else(|| message("invalid"))?;
            if block.id == BLOCK
                || block.shape.is_some()
                || v.body.blocks.iter().any(|b| dock::occupies(b, self.pos))
                || v.body.blocks.len() >= MAX_BLOCKS
            {
                return Err(message("invalid"));
            }
            if !level.is_loaded(
                host,
                self.end(&s.vessels).center().map(|n| n.floor() as i32),
            ) {
                return Err(error("unloaded"));
            }
        } else {
            let (bottom, height) = level.height(host).ok_or_else(|| error("unloaded"))?;
            if !(bottom..bottom.saturating_add(height)).contains(&self.pos[1])
                || !level.is_loaded(host, self.pos)
            {
                return Err(error("unloaded"));
            }
            let target = level
                .block_state(host, self.pos)
                .ok_or_else(|| error("unloaded"))?;
            if host.block_states().replaceable(target) != Some(true)
                || self.supported(host, level) != Some(true)
            {
                return Err(message("invalid"));
            }
        }
        Ok(())
    }
}

fn size_name(size: Size) -> &'static str {
    match size {
        Size::Small => "small",
        Size::Medium => "medium",
        Size::Large => "large",
    }
}

// A bad optional spring record must not make every vessel in the file unreadable.
pub(super) fn read_links<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Link>, D::Error> {
    let rows = Vec::<serde_json::Value>::deserialize(d)?;
    Ok(rows
        .into_iter()
        .filter_map(|row| match serde_json::from_value(row) {
            Ok(link) => Some(link),
            Err(err) => {
                log::warn!("Aeronautics: unreadable spring record: {err}");
                None
            }
        })
        .collect())
}

pub(super) fn validate_save(s: &mut State) {
    let mut used = HashSet::new();
    s.springs.retain(|l| {
        let keys = l.ends.map(|e| (l.dimension.clone(), e.vessel, e.pos));
        let valid = !l.dimension.is_empty()
            && (1.0..=9.0).contains(&l.length)
            && keys[0] != keys[1]
            && !keys.iter().any(|k| used.contains(k))
            && l.ends.iter().all(|e| {
                e.support().is_some()
                    && e.vessel.is_none_or(|id| {
                        s.vessels
                            .get(&id)
                            .is_some_and(|v| v.dimension == l.dimension && e.onboard(v, l.size))
                    })
            });
        if valid {
            used.extend(keys);
        } else {
            log::warn!("Aeronautics: skipped an invalid spring link");
        }
        valid
    });
}

/// Keep a spring with its own support, never with its far end.
pub(super) fn attachments(
    host: &dyn ServerHost,
    level: LevelRef,
    links: &[Link],
    dim: &str,
) -> HashSet<(Pos, Pos)> {
    let mut pairs = HashSet::new();
    for link in links.iter().filter(|l| l.dimension == dim) {
        for e in link.ends {
            if e.vessel.is_none()
                && let Some(base) = e.support()
                && level.is_loaded(host, e.pos)
                && level
                    .block_state(host, e.pos)
                    .and_then(|state| host.block_state_string(state))
                    .is_some_and(|text| e.matches(&text, link.size))
            {
                pairs.insert((base, e.pos));
                pairs.insert((e.pos, base));
            }
        }
    }
    pairs
}

pub(super) fn login(host: &mut dyn ServerHost, uuid: u128) {
    let updates: Vec<_> = {
        let s = lock();
        s.springs.iter().map(|l| l.put(l.ends[0])).collect()
    };
    send_to_player(host, uuid, &ServerMsg::Spring(Update::Reset));
    for update in updates {
        send_to_player(host, uuid, &ServerMsg::Spring(update));
    }
}

/// Staged with the world transfer. Drop without publishing on rollback.
#[derive(Default)]
pub(super) struct Changes {
    links: Vec<Update>,
    starts: Vec<(u128, Start)>,
}

impl Changes {
    pub(super) fn send(self, host: &mut dyn ServerHost) {
        for update in self.links {
            broadcast_msg(host, &ServerMsg::Spring(update));
        }
        for (uuid, start) in self.starts {
            send_to_player(host, uuid, &ServerMsg::Spring(Update::Select(Some(start))));
        }
    }
}

pub(super) fn lift(
    next: &mut State,
    dim: &str,
    positions: &[Pos],
    body: &RigidContraption,
) -> Result<Changes, Text> {
    let mut changes = Changes::default();
    for l in next.springs.iter_mut().filter(|l| l.dimension == dim) {
        let old = l.ends;
        for e in &mut l.ends {
            if e.vessel.is_none()
                && let Some(i) = positions.iter().position(|&p| p == e.pos)
                && body.blocks[i].id == BLOCK
            {
                // Reject a detached end (for example, lifting just the spring off bedrock).
                if !e.support().is_some_and(|base| positions.contains(&base)) {
                    return Err(error("anchor"));
                }
                e.pos = body.blocks[i].local;
                e.vessel = Some(body.id);
                l.timer = SnapTimer::default();
            }
        }
        if old != l.ends {
            changes.links.push(l.put(old[0]));
        }
    }
    // A pending endpoint has no block yet. Follow the selected support instead.
    for (&uuid, start) in &mut next.spring_start {
        let a = start.anchor;
        if start.dimension == dim
            && a.vessel.is_none()
            && let Some(pos) = a.support()
            && let Some(i) = positions.iter().position(|&p| p == pos)
        {
            start.anchor = Anchor::on_face(Some(body.id), body.blocks[i].local, a.dir())
                .ok_or_else(|| message("invalid"))?;
            changes.starts.push((uuid, start.clone()));
        }
    }
    Ok(changes)
}

pub(super) fn transfer(
    next: &mut State,
    id: u64,
    target: Option<u64>,
    transform: &Transform,
) -> Changes {
    let mut changes = Changes::default();
    let to_target = |e: &mut Anchor| {
        e.pos = transform.apply(e.pos);
        let dir = rotate_dir(e.dir(), transform.axis, transform.quarters);
        e.facing = Facing::from_name(dir.name()).unwrap();
        e.vessel = target;
    };
    for l in &mut next.springs {
        let old = l.ends;
        for e in &mut l.ends {
            if e.vessel == Some(id) {
                to_target(e);
                l.timer = SnapTimer::default();
            }
        }
        if old != l.ends {
            changes.links.push(l.put(old[0]));
        }
    }
    for (&uuid, start) in &mut next.spring_start {
        if start.anchor.vessel == Some(id) {
            to_target(&mut start.anchor);
            changes.starts.push((uuid, start.clone()));
        }
    }
    changes
}

impl Link {
    fn put(&self, previous: Anchor) -> Update {
        Update::Put {
            dimension: self.dimension.clone(),
            previous,
            coil: Coil {
                ends: self.ends,
                length: self.length,
                size: self.size,
            },
        }
    }

    fn distance_sq(&self, s: &State) -> f64 {
        let [a, b] = self.ends.map(|e| e.end(&s.vessels).center());
        v_len_sq(v_sub(a, b))
    }
}

// Refresh only touched bodies. Changing the centre of mass must leave the grid
// fixed in world space, including on a rotated vessel.
pub(super) fn refresh(v: &mut ActiveVessel) {
    let origin = v.body.local_to_world([0.; 3]);
    let old_center = v.body.local_to_world(v.body.mass.center_of_mass);
    let angular_velocity = quat_rotate(v.body.orientation, v.body.angular_velocity);
    super::borehead::restore(v);
    v.body.refresh_structure();
    v.body.position = v_add(
        v.body.position,
        v_sub(origin, v.body.local_to_world([0.; 3])),
    );
    let new_center = v.body.local_to_world(v.body.mass.center_of_mass);
    v.body.velocity = v_add(
        v.body.velocity,
        v_cross(angular_velocity, v_sub(new_center, old_center)),
    );
    v.hull = None;
}

#[derive(Clone, Copy)]
enum Change {
    Place(PlayerRef),
    Resize,
    Remove { drop_at: Option<Pos> },
}

fn commit(
    host: &mut dyn ServerHost,
    level: LevelRef,
    mut next: State,
    link: &Link,
    change: Change,
) -> Result<(), Text> {
    let mut edits = Vec::new();
    let mut touched = Vec::new();
    for end in link.ends {
        let remove = matches!(change, Change::Remove { .. });
        let text = if remove {
            "minecraft:air".into()
        } else {
            end.state(link.size)
        };
        let state = host.block_state_id(&text).ok_or_else(|| error("state"))?;
        if let Some(id) = end.vessel {
            let v = next.vessels.get_mut(&id).ok_or_else(|| error("missing"))?;
            match change {
                Change::Place(_) => {
                    if v.body.blocks.len() >= MAX_BLOCKS {
                        return Err(error("limit"));
                    }
                    let mut cell = BlockCell::new(end.pos, BLOCK, end.facing);
                    let cargo = Cell::empty(state).pack(host)?;
                    super::sublevel::project(&mut cell, &cargo)?;
                    v.body.blocks.push(cell);
                    v.cargo.push(cargo);
                }
                Change::Resize => {
                    let i = end.index(v).ok_or_else(|| error("missing"))?;
                    v.cargo[i].state = text;
                    super::sublevel::project(&mut v.body.blocks[i], &v.cargo[i])?;
                }
                Change::Remove { .. } => {
                    if !end.onboard(v, link.size) {
                        continue;
                    }
                    let i = end.index(v).ok_or_else(|| error("missing"))?;
                    if v.body.blocks.len() == 1 {
                        return Err(error("empty"));
                    }
                    v.body.blocks.remove(i);
                    v.cargo.remove(i);
                    next.viewers
                        .retain(|_, (vid, index)| *vid != id || *index < i);
                }
            }
            if !touched.contains(&id) {
                touched.push(id);
            }
        } else {
            let before = Cell::capture(host, level, end.pos)?;
            if remove
                && !host
                    .block_state_string(before.state)
                    .is_some_and(|s| end.matches(&s, link.size))
            {
                continue;
            }
            edits.push(Edit {
                pos: end.pos,
                before,
                after: Cell::empty(state),
            });
        }
    }
    let mut snapshots = Vec::new();
    for id in touched {
        let v = next.vessels.get_mut(&id).unwrap();
        refresh(v);
        snapshots.push(v.snapshot(grabber_of(&next.grabs, id)));
    }
    transfer::apply(host, level, &edits, |host| {
        if let Change::Place(player) = change {
            host.transaction(|host, _| {
                let slot = player.selected_slot(host).ok_or_else(|| error("write"))? as u32;
                let key = host
                    .item_key(&Identifier::parse(BLOCK).unwrap())
                    .ok_or_else(|| error("state"))?;
                let (_, stack) = player
                    .inventory_slots(host)
                    .unwrap_or_default()
                    .into_iter()
                    .find(|(i, stack)| *i == slot && stack.item() == key)
                    .ok_or_else(|| error("write"))?;
                if !player
                    .has_infinite_materials(host)
                    .ok_or_else(|| error("write"))?
                {
                    player
                        .set_inventory_slot(host, slot, stack.shrink(1))
                        .map_err(|_| error("write"))?;
                }
                persist(host, &next)
            })
        } else if let Change::Remove { drop_at: Some(pos) } = change {
            // A snapped pair owns one spring item. Ordinary mining already
            // ran the broken block's loot, so its partner never drops again.
            host.transaction(|host, _| {
                let key = host
                    .item_key(&Identifier::parse(BLOCK).unwrap())
                    .ok_or_else(|| error("state"))?;
                level
                    .pop_resource(host, pos, ItemStack::of(key))
                    .map_err(|_| error("write"))?;
                persist(host, &next)
            })
        } else {
            persist(host, &next)
        }
    })?;
    *lock() = next;
    for snap in snapshots {
        broadcast_msg(host, &ServerMsg::Snapshot(snap));
    }
    let first = link.ends[0];
    let update = match change {
        Change::Remove { .. } => Update::Remove {
            dimension: link.dimension.clone(),
            first,
        },
        Change::Place(player) => {
            send_to_player(
                host,
                player.uuid(),
                &ServerMsg::Spring(Update::Select(None)),
            );
            link.put(first)
        }
        Change::Resize => link.put(first),
    };
    broadcast_msg(host, &ServerMsg::Spring(update));
    Ok(())
}

pub(super) fn cancel(host: &mut dyn ServerHost, uuid: u128) -> bool {
    let removed = lock().spring_start.remove(&uuid).is_some();
    if removed {
        send_to_player(host, uuid, &ServerMsg::Spring(Update::Select(None)));
        tell_error(host, uuid, message("cancelled"));
    }
    removed
}

pub(super) fn click(
    host: &mut dyn ServerHost,
    event: &RightClickBlockEvent<'_>,
    player: PlayerRef,
    dim: &str,
    existing: bool,
    sneaking: bool,
) {
    let wrench = event
        .click
        .stack
        .is_some_and(|stack| stack.item().id(&*host) == "create:wrench");
    let Some(face) = Dir::from_normal(event.click.hit.face) else {
        return;
    };
    let result = interact(
        host,
        player,
        dim,
        None,
        event.click.pos,
        (!existing).then_some(face),
        wrench,
        sneaking,
    );
    tell_error(host, player.uuid(), result.unwrap_or_else(|e| e));
}

pub(super) fn onboard(
    host: &mut dyn ServerHost,
    uuid: u128,
    dim: &str,
    hit: &crate::interact::VesselHit,
    held: &str,
    sneaking: bool,
) {
    let Some(player) = host.player(uuid) else {
        return;
    };
    let face = if hit.block_id == BLOCK {
        None
    } else {
        // Only full cubes can be supports aboard a moving vessel. Ray hits are local.
        let Some(dir) = hit.cube_face() else {
            return;
        };
        Some(dir)
    };
    let result = interact(
        host,
        player,
        dim,
        Some(hit.vessel_id),
        hit.local,
        face,
        held == "create:wrench",
        sneaking,
    );
    tell_error(host, uuid, result.unwrap_or_else(|e| e));
}

#[allow(clippy::too_many_arguments)]
pub(super) fn interact(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    dim: &str,
    vessel: Option<u64>,
    pos: Pos,
    face: Option<Dir>,
    wrench: bool,
    sneaking: bool,
) -> Result<Text, Text> {
    let uuid = player.uuid();
    if !wrench && sneaking && lock().spring_start.remove(&uuid).is_some() {
        send_to_player(host, uuid, &ServerMsg::Spring(Update::Select(None)));
        return Ok(message("cancelled"));
    }
    if player.may_build(host) != Some(true) {
        return Err(message("invalid"));
    }
    let level = host
        .level(dim)
        .filter(|l| l.in_place(&*host))
        .ok_or_else(|| error("unloaded"))?;
    let mut next = lock().clone();
    if !next.loaded {
        return Err(error("save"));
    }
    if let Some(face) = face {
        let anchor = Anchor::on_face(vessel, pos, face).ok_or_else(|| message("invalid"))?;
        anchor.available(host, level, &next, dim)?;
        let Some(first) = next
            .spring_start
            .remove(&uuid)
            .filter(|first| first.dimension == dim)
        else {
            let start = Start {
                dimension: dim.into(),
                anchor,
            };
            lock().spring_start.insert(uuid, start.clone());
            send_to_player(host, uuid, &ServerMsg::Spring(Update::Select(Some(start))));
            return Ok(message("start"));
        };
        first.anchor.available(host, level, &next, dim)?;
        let mut link = Link {
            dimension: dim.into(),
            ends: [first.anchor, anchor],
            length: 1.,
            size: Size::Medium,
            timer: SnapTimer::default(),
        };
        let distance = link.distance_sq(&next).sqrt();
        link.length =
            crate::spring::placement_length(distance).ok_or_else(|| message("distance"))?;
        next.springs.push(link.clone());
        commit(host, level, next, &link, Change::Place(player))?;
        return Ok(length_message(link.length));
    }
    let i = next
        .springs
        .iter()
        .position(|l| {
            l.dimension == dim && l.ends.iter().any(|e| e.vessel == vessel && e.pos == pos)
        })
        .ok_or_else(|| message("invalid"))?;
    let mut link = next.springs[i].clone();
    if !link
        .ends
        .iter()
        .all(|e| e.intact(host, level, &next.vessels, link.size) == Some(true))
    {
        return Err(message("invalid"));
    }
    if wrench {
        link.size = match link.size {
            Size::Small => Size::Medium,
            Size::Medium => Size::Large,
            Size::Large => Size::Small,
        };
        next.springs[i] = link.clone();
        let clicked = link
            .ends
            .iter()
            .find(|e| e.vessel == vessel && e.pos == pos)
            .ok_or_else(|| message("invalid"))?;
        let at = clicked.end(&next.vessels).center();
        commit(host, level, next, &link, Change::Resize)?;
        // Create WRENCH_ROTATE wraps the wooden trapdoor at 0.25x volume
        // and 1.25x pitch, with an extra random factor from SpringBlock.
        if let Some(pitch) = level.with_random(host, |rng| 1.25 * (0.5 + rng.next_float())) {
            level.play_sound(
                host,
                "create:wrench_rotate",
                at,
                SoundSource::Blocks,
                0.25,
                pitch,
            );
        }
        Ok(message(size_name(link.size)))
    } else {
        let delta = if sneaking { -0.25 } else { 0.25 };
        let length = change_length(link.length, delta, link.distance_sq(&next))
            .map_err(|_| message("limit"))?;
        next.springs[i].length = length;
        persist(host, &next)?;
        let update = next.springs[i].put(link.ends[0]);
        *lock() = next;
        broadcast_msg(host, &ServerMsg::Spring(update));
        Ok(length_message(length))
    }
}

fn length_message(length: f64) -> Text {
    Text::translate(
        "tachyon_aeronautics.spring.length",
        vec![Text::literal(format!("{length:.2}"))],
    )
}

/// Validate mounts and advance the break timer once per game tick. Rapier
/// re-evaluates the live attachments as the supports move within that tick.
pub(super) fn tick(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dimension: &str,
    bottom: i32,
    height: i32,
) -> Vec<Connection> {
    let mut connections = Vec::new();
    let mut broken = Vec::new();
    {
        let mut state = lock();
        let State {
            springs, vessels, ..
        } = &mut *state;
        for (i, link) in springs
            .iter_mut()
            .enumerate()
            .filter(|(_, l)| l.dimension == dimension)
        {
            let [a, b] = link.ends;
            if link.ends.iter().filter_map(|e| e.vessel).any(|id| {
                !vessels
                    .get(&id)
                    .is_some_and(|v| vessel_active(host, level, &v.body, bottom, height))
            }) {
                link.timer = SnapTimer::default();
                continue;
            }
            let [Some(first), Some(second)] =
                link.ends.map(|e| e.intact(host, level, vessels, link.size))
            else {
                link.timer = SnapTimer::default();
                continue;
            };
            if !first || !second {
                broken.push((i, None));
                continue;
            }
            if a.vessel == b.vessel {
                continue;
            }
            let stretched = beyond_snap_distance(a.end(vessels), b.end(vessels), link.length);
            if link.timer.tick(stretched, DT) {
                let controller = if a.vessel.is_some() { a } else { b };
                let pos = controller.end(vessels).center().map(|n| n.floor() as i32);
                broken.push((i, Some(pos)));
                continue;
            }
            connections.push(Connection {
                bodies: link.ends.map(|e| e.vessel),
                positions: link.ends.map(|e| e.pos),
                facings: link.ends.map(|e| e.facing),
                length: link.length,
                size: link.size,
            });
        }
    }
    // World writes can re-enter a block callback. Never hold the state mutex here.
    for (index, drop_at) in broken.into_iter().rev() {
        let mut next = lock().clone();
        let link = next.springs.remove(index);
        if commit(host, level, next, &link, Change::Remove { drop_at }).is_err() {
            log::warn!("Aeronautics: could not detach spring in {dimension}");
        } else if let Some(pos) = drop_at {
            // Only an overstretched, successfully detached spring recoils.
            level.play_sound(
                host,
                "simulated:item.spring.boing",
                pos.map(|n| f64::from(n) + 0.5),
                SoundSource::Blocks,
                0.6,
                1.0,
            );
        }
    }
    connections
}
