//! A player controls at most one keyboard, and a keyboard accepts one player.
//! Sessions and Create transmitter positions exist only while the world is live.
use super::*;
use aeronautics_physics::math::v_dot;
use mod_api::{GameMode, RandomSource};

mod bindings;
mod ground;
#[cfg(test)]
pub(super) use bindings::Keyboard;
pub(crate) use bindings::register;
pub(super) use bindings::restore;
pub(super) use ground::{lifting, open_ground, rolled_back};

pub(super) const BLOCK: &str = "simulated:linked_typewriter";
type Target = (u64, usize);
pub(super) type Link = (u8, Pos, [String; 2]);

#[derive(Clone)]
pub(super) struct Session {
    target: Target,
    local: Pos,
    dimension: String,
    held_item: String,
    last_center: Vec3,
    ground: Option<Box<ground::Ground>>,
}

impl Session {
    fn cell<'a>(&'a self, state: &'a State) -> Option<(&'a BlockCell, Vec3)> {
        if let Some(ground) = &self.ground {
            return Some((&ground.cell, self.last_center));
        }
        let vessel = state.vessels.get(&self.target.0)?;
        let cell = vessel.body.blocks.get(self.target.1)?;
        if vessel.dimension != self.dimension || cell.local != self.local || cell.id != BLOCK {
            return None;
        }
        Some((
            cell,
            vessel
                .body
                .local_to_world(self.local.map(|n| f64::from(n) + 0.5)),
        ))
    }
}

fn in_range(host: &dyn ServerHost, player: PlayerRef, dimension: &str, center: Vec3) -> bool {
    if player_dim(host, player) != dimension || player.game_mode(host) == Some(GameMode::Spectator)
    {
        return false;
    }
    let Some((eye, _)) = pilot::eye_and_look(host, player) else {
        return false;
    };
    let range = host
        .living(player.entity())
        .and_then(|living| living.attribute_value(host, "minecraft:block_interaction_range"))
        .unwrap_or_else(|| {
            if player.game_mode(host) == Some(GameMode::Creative) {
                5.0
            } else {
                4.5
            }
        });
    let delta = v_sub(eye, center);
    range.is_finite() && range > 0.0 && v_dot(delta, delta) < range * range
}

fn feedback(host: &mut dyn ServerHost, uuid: u128, session: &Session, start: bool) {
    let (event, key) = if start {
        (
            "create:controller_put",
            "simulated.linked_typewriter.start_controlling",
        )
    } else {
        (
            "simulated:block.linked_typewriter.ding",
            "simulated.linked_typewriter.stop_controlling",
        )
    };
    if let Some(level) = host.level(&session.dimension) {
        let pitch = level
            .with_random(host, |rng| 0.95 + rng.next_float() * 0.1)
            .unwrap_or(1.0);
        let _ = level.play_sound(
            host,
            event,
            session.last_center,
            SoundSource::Blocks,
            1.0,
            pitch,
        );
    }
    if let Some(player) = host.player(uuid) {
        let title = Text::translate("simulated.linked_typewriter.title", vec![]);
        let _ = player.action_bar(host, Text::translate(key, vec![title]));
    }
}

pub(super) fn open(host: &mut dyn ServerHost, player: PlayerRef, target: Target) -> bool {
    let dimension = player_dim(host, player);
    let held_item = held_item_id(host, player);
    let (session, frequencies) = {
        let state = lock();
        let Some(vessel) = state.vessels.get(&target.0) else {
            return false;
        };
        let Some(cell) = vessel.body.blocks.get(target.1) else {
            return false;
        };
        if cell.id != BLOCK || vessel.dimension != dimension {
            return false;
        }
        // Use the local position too. Removing an earlier block can shift indices.
        if state
            .typewriters
            .values()
            .any(|s| s.target.0 == target.0 && s.local == cell.local)
        {
            return true;
        }
        let center = vessel
            .body
            .local_to_world(cell.local.map(|n| f64::from(n) + 0.5));
        (
            Session {
                target,
                local: cell.local,
                dimension,
                held_item,
                last_center: center,
                ground: None,
            },
            typewriter_frequencies_of(cell),
        )
    };
    begin(host, player, session, frequencies)
}

fn begin(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    session: Session,
    frequencies: Vec<[String; 2]>,
) -> bool {
    let uuid = player.uuid();
    let target = session.target;
    if !in_range(host, player, &session.dimension, session.last_center) {
        return false;
    }
    if let Some(ground) = &session.ground
        && !ground::power(host, ground.entity, true)
    {
        return false;
    }
    disconnect(host, uuid, None);
    let msg = ServerMsg::OpenLinkedTypewriter {
        vessel_id: target.0,
        block_index: target.1 as u32,
        held_item: session.held_item.clone(),
        frequencies,
    };
    if player
        .send_payload(
            host,
            &PayloadId(PAYLOAD_ID.to_owned()),
            PayloadBytes(msg.encode()),
        )
        .is_err()
    {
        if let Some(ground) = &session.ground {
            ground::reset_lamp(host, ground.entity);
        }
        return false;
    }
    lock().typewriters.insert(uuid, session.clone());
    feedback(host, uuid, &session, true);
    true
}

// Create identifies a sender by frequency and world cell. Two keys may hold
// the same sender. Reconcile the union so movement, editing or releasing one
// of those keys can never strand an old position or silence the other key.
fn sync_links(refresh: Option<u8>) {
    let (removed, added, kept) = {
        let mut state = lock();
        let mut next = HashSet::new();
        for session in state.typewriters.values() {
            let Some((cell, center)) = session.cell(&state) else {
                continue;
            };
            let pos = center.map(|n| n.floor() as i32);
            for key in &cell.typewriter_pressed {
                if let Some(pair) = cell.typewriter_frequencies.get(usize::from(*key))
                    && pair.iter().any(|id| !id.is_empty())
                {
                    next.insert((link_level_of(&session.dimension), pos, pair.clone()));
                }
            }
        }
        let old = &state.typewriter_links;
        let removed = old.difference(&next).cloned().collect::<Vec<_>>();
        let added = next.difference(old).cloned().collect::<Vec<_>>();
        let kept = next
            .intersection(old)
            .filter(|link| Some(link.0) == refresh)
            .cloned()
            .collect::<Vec<_>>();
        state.typewriter_links = next;
        (removed, added, kept)
    };
    for (level, pos, [a, b]) in removed {
        mod_create::manual_entry_remove(level, &a, &b, pos);
    }
    for (level, pos, [a, b]) in added {
        mod_create::manual_entry_add(level, &a, &b, pos);
    }
    for (level, pos, [a, b]) in kept {
        mod_create::manual_entry_touch(level, &a, &b, pos);
    }
}

pub(super) fn reset() {
    let links = std::mem::take(&mut lock().typewriter_links);
    for (level, pos, [a, b]) in links {
        mod_create::manual_entry_remove(level, &a, &b, pos);
    }
}

pub(super) fn disconnect(host: &mut dyn ServerHost, uuid: u128, expected: Option<Target>) {
    let session = {
        let mut state = lock();
        if expected.is_some() && state.typewriters.get(&uuid).map(|s| s.target) != expected {
            return;
        }
        let Some(mut session) = state.typewriters.remove(&uuid) else {
            return;
        };
        if let Some(vessel) = state.vessels.get_mut(&session.target.0)
            && let Some(cell) = vessel
                .body
                .blocks
                .iter_mut()
                .find(|c| c.local == session.local && c.id == BLOCK)
        {
            cell.typewriter_pressed.clear();
            session.last_center = vessel
                .body
                .local_to_world(session.local.map(|n| f64::from(n) + 0.5));
        }
        session
    };
    sync_links(None);
    if let Some(ground) = &session.ground {
        ground::reset_lamp(host, ground.entity);
    }
    feedback(host, uuid, &session, false);
    if expected.is_none() {
        send_to_player(
            host,
            uuid,
            &ServerMsg::CloseTypewriter {
                vessel_id: session.target.0,
                block_index: session.target.1 as u32,
            },
        );
    }
}

// Only invoked after the landing transaction commits. A rejected landing
// leaves the player in control, including keys held across the attempt.
pub(super) fn landed(host: &mut dyn ServerHost, vessel_id: u64) {
    let users = lock()
        .typewriters
        .iter()
        .filter_map(|(&uuid, session)| (session.target.0 == vessel_id).then_some(uuid))
        .collect::<Vec<_>>();
    for uuid in users {
        disconnect(host, uuid, None);
    }
}

fn validate(host: &mut dyn ServerHost, uuid: u128, target: Target) -> Option<Vec3> {
    let live = {
        let state = lock();
        let session = state
            .typewriters
            .get(&uuid)
            .filter(|s| s.target == target)?;
        session.cell(&state).map(|(_, center)| {
            (
                session.dimension.clone(),
                center,
                session.ground.as_ref().map(|g| g.entity),
            )
        })
    };
    if let Some((dim, center, ground)) = live
        && ground.is_none_or(|entity| ground::live(host, entity))
        && let Some(player) = host.player(uuid)
        && in_range(host, player, &dim, center)
    {
        lock().typewriters.get_mut(&uuid)?.last_center = center;
        return Some(center);
    }
    disconnect(host, uuid, None);
    None
}

pub(super) fn tick(host: &mut dyn ServerHost, dimension: &str) {
    ground::retry_lamps(host, dimension);
    let users = lock()
        .typewriters
        .iter()
        .filter_map(|(&uuid, session)| {
            (session.dimension == dimension).then_some((uuid, session.target))
        })
        .collect::<Vec<_>>();
    if users.is_empty() {
        return;
    }
    for (uuid, target) in users {
        validate(host, uuid, target);
    }
    sync_links(Some(link_level_of(dimension)));
}

pub(super) enum Input {
    Key(bool),
    Frequency(u8, String),
}

/// Packet decoding bounds both indices. Only the item shown by the opening
/// snapshot can populate a slot. Clearing a slot needs no held item.
pub(super) fn input(host: &mut dyn ServerHost, uuid: u128, target: Target, key: u8, input: Input) {
    let Some(center) = validate(host, uuid, target) else {
        return;
    };
    let (dim, event) = {
        let mut state = lock();
        let Some(session) = state
            .typewriters
            .get_mut(&uuid)
            .filter(|s| s.target == target)
        else {
            return;
        };
        if let Input::Frequency(_, item) = &input
            && !item.is_empty()
            && *item != session.held_item
        {
            return;
        }
        let dimension = session.dimension.clone();
        let event = match input {
            Input::Key(pressed) => {
                let cell = if let Some(ground) = session.ground.as_mut() {
                    Some(&mut ground.cell)
                } else {
                    state
                        .vessels
                        .get_mut(&target.0)
                        .and_then(|v| v.body.blocks.get_mut(target.1))
                };
                let Some(event) = cell.and_then(|cell| typewriter_transition(cell, key, pressed))
                else {
                    return;
                };
                Some(event)
            }
            Input::Frequency(slot, item) => {
                if let Some(ground) = &session.ground {
                    let entity = ground.entity;
                    drop(state);
                    if !ground::commit(host, uuid, entity, key, slot, &item) {
                        return;
                    }
                } else if !bindings::commit(host, &mut state, target, key, slot, &item) {
                    return;
                }
                None
            }
        };
        (dimension, event)
    };
    sync_links(None);
    if let Some(event) = event {
        if let Some(level) = host.level(&dim) {
            let _ = level.play_sound(host, event, center, SoundSource::Blocks, 1.0, 1.0);
        }
    } else {
        // Frequency pairs travel in the next OpenLinkedTypewriter, never the hull snapshot.
        if let Some(player) = host.player(uuid) {
            let label = crate::net::TYPEWRITER_KEYS[usize::from(key)].1;
            let _ = player.action_bar(
                host,
                Text::translate(
                    "simulated.linked_typewriter.key_bound",
                    vec![Text::literal(label.to_owned())],
                ),
            );
        }
    }
}
