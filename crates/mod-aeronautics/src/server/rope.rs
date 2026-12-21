//! Authoritative rope connections. The holder blocks themselves stay in the world or cargo.
use super::*;
use crate::rope::{COUPLING, Holder, Link, Start, Update, WINCH, holder};
use crate::spring::Anchor;
use aeronautics_physics::rope::{
    Point, RANGE, Tether, motor_damping, overstretched, routing, wind,
};
use create_kinetics::rules::{contraption::rotate_dir, gauges::rotation_axis};
use mod_api::{Identifier, LevelRef, RandomSource};

fn message(key: &str) -> Text {
    Text::translate(format!("tachyon_aeronautics.rope.{key}"), vec![])
}

fn item(host: &dyn ServerHost) -> Result<ItemStack, Text> {
    let key = host
        .item_key(&Identifier::parse(COUPLING).unwrap())
        .ok_or_else(|| error("state"))?;
    Ok(ItemStack::of(key))
}

impl Holder {
    fn from_state(vessel: Option<u64>, pos: Pos, state: &CreateState) -> Option<Self> {
        if !holder(&state.name) {
            return None;
        }
        let facing = Facing::from_name(state.get("facing")?)?;
        Some(Self {
            anchor: Anchor {
                vessel,
                pos,
                facing,
            },
            winch: state.name == WINCH,
        })
    }

    fn onboard(v: &ActiveVessel, pos: Pos) -> Option<Self> {
        let block = v.body.blocks.iter().find(|b| b.local == pos)?;
        holder(&block.id).then_some(Self {
            anchor: Anchor {
                vessel: Some(v.body.id),
                pos,
                facing: block.facing,
            },
            winch: block.id == WINCH,
        })
    }

    fn at(
        host: &dyn ServerHost,
        level: LevelRef,
        s: &State,
        dim: &str,
        vessel: Option<u64>,
        pos: Pos,
    ) -> Option<Self> {
        if let Some(id) = vessel {
            let v = s.vessels.get(&id).filter(|v| v.dimension == dim)?;
            Self::onboard(v, pos)
        } else {
            let state = world_state(host, level, pos)?;
            Self::from_state(None, pos, &state)
        }
    }

    fn physics(self, vessels: &HashMap<u64, ActiveVessel>) -> Point<'_> {
        let body = self.anchor.vessel.map(|id| &vessels[&id].body);
        Point::new(body, self.point(false))
    }
}

fn world_state(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> Option<CreateState> {
    if !level.is_loaded(host, pos) {
        return None;
    }
    let text = host.block_state_string(level.block_state(host, pos)?)?;
    Some(CreateState::parse(&text))
}

impl Link {
    fn put(&self, previous: Anchor) -> Update {
        Update::Put {
            previous,
            link: self.clone(),
        }
    }
    fn remove(self) -> Update {
        Update::Remove {
            dimension: self.dimension,
            first: self.ends[0].anchor,
        }
    }
    fn contains(&self, dim: &str, vessel: Option<u64>, pos: Pos) -> bool {
        self.dimension == dim
            && self
                .ends
                .iter()
                .any(|h| h.anchor.vessel == vessel && h.anchor.pos == pos)
    }
}

pub(super) fn read_links<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Link>, D::Error> {
    let rows = Vec::<serde_json::Value>::deserialize(d)?;
    Ok(rows
        .into_iter()
        .filter_map(|r| match serde_json::from_value(r) {
            Ok(link) => Some(link),
            Err(e) => {
                log::warn!("Aeronautics: unreadable rope record: {e}");
                None
            }
        })
        .collect())
}

pub(super) fn validate_save(s: &mut State) {
    let mut used = HashSet::new();
    s.ropes.retain(|link| {
        let keys = link
            .ends
            .map(|h| (link.dimension.clone(), h.anchor.vessel, h.anchor.pos));
        let valid = link.valid()
            && !keys.iter().any(|k| used.contains(k))
            && link.ends.iter().all(|h| {
                h.anchor.vessel.is_none_or(|id| {
                    s.vessels.get(&id).is_some_and(|v| {
                        v.dimension == link.dimension
                            && Holder::onboard(v, h.anchor.pos) == Some(*h)
                    })
                })
            });
        if valid {
            used.extend(keys);
        } else {
            log::warn!("Aeronautics: skipped invalid rope link");
        }
        valid
    });
}

pub(super) fn login(host: &mut dyn ServerHost, uuid: u128) {
    let links = lock().ropes.clone();
    send_to_player(host, uuid, &ServerMsg::Rope(Update::Reset));
    for link in links {
        send_to_player(host, uuid, &ServerMsg::Rope(link.put(link.ends[0].anchor)));
    }
}

pub(super) fn handles(held: &str, block: &str, sneaking: bool) -> bool {
    (held == COUPLING && sneaking)
        || (holder(block) && matches!(held, COUPLING | "minecraft:shears"))
}

pub(super) fn cancel(host: &mut dyn ServerHost, uuid: u128) -> bool {
    let removed = lock().rope_start.remove(&uuid).is_some();
    if removed {
        send_to_player(host, uuid, &ServerMsg::Rope(Update::Select(None)));
        tell_error(host, uuid, message("cancelled"));
    }
    removed
}

pub(super) fn click(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    dim: &str,
    vessel: Option<u64>,
    pos: Pos,
    held: &str,
    sneaking: bool,
) {
    if held == COUPLING && sneaking {
        cancel(host, player.uuid());
        return;
    }
    let result = interact(host, player, dim, vessel, pos, held == "minecraft:shears");
    tell_error(host, player.uuid(), result.unwrap_or_else(|e| e));
}

pub(super) fn interact(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    dim: &str,
    vessel: Option<u64>,
    pos: Pos,
    cut: bool,
) -> Result<Text, Text> {
    if player.may_build(host) != Some(true) {
        return Err(message("invalid"));
    }
    let level = host
        .level(dim)
        .filter(|l| l.in_place(&*host))
        .ok_or_else(|| error("unloaded"))?;
    let uuid = player.uuid();
    let mut next = lock().clone();
    if !next.loaded {
        return Err(error("save"));
    }
    let target =
        Holder::at(host, level, &next, dim, vessel, pos).ok_or_else(|| message("invalid"))?;
    let occupied = next.ropes.iter().position(|l| l.contains(dim, vessel, pos));
    let survival = !player
        .has_infinite_materials(host)
        .ok_or_else(|| error("write"))?;
    if cut {
        let i = occupied.ok_or_else(|| message("empty"))?;
        let link = next.ropes.remove(i);
        host.transaction(|host, _| {
            if survival {
                let stack = item(host)?;
                player.give_stack(host, stack).map_err(|_| error("write"))?;
            }
            persist(host, &next)
        })?;
        *lock() = next;
        broadcast_msg(host, &ServerMsg::Rope(link.remove()));
        return Ok(message("cut"));
    }
    if occupied.is_some() {
        return Err(message("occupied"));
    }
    let Some(start) = next.rope_start.remove(&uuid).filter(|s| s.dimension == dim) else {
        let start = Start {
            dimension: dim.into(),
            holder: target,
        };
        lock().rope_start.insert(uuid, start.clone());
        send_to_player(host, uuid, &ServerMsg::Rope(Update::Select(Some(start))));
        return Ok(message("start"));
    };
    let a = start.holder.anchor;
    if (a.vessel, a.pos) == (vessel, pos)
        || (start.holder.winch && target.winch)
        || Holder::at(host, level, &next, dim, a.vessel, a.pos) != Some(start.holder)
        || next.ropes.iter().any(|l| l.contains(dim, a.vessel, a.pos))
    {
        return Err(message("invalid"));
    }
    let mut ends = [start.holder, target];
    if target.winch {
        ends.swap(0, 1);
    }
    let [p, q] = ends.map(|h| h.physics(&next.vessels).position);
    let distance = v_len(v_sub(q, p));
    if !(0.0..RANGE).contains(&distance) {
        return Err(message("distance"));
    }
    let link = Link {
        ends,
        length: distance.max(1.),
        stretch_timer: 0,
        guides: Vec::new(),
        dimension: dim.into(),
    };
    if !link.valid() {
        return Err(message("invalid"));
    }
    let update = link.put(ends[0].anchor);
    next.ropes.push(link);
    host.transaction(|host, _| {
        let slot = player.selected_slot(host).ok_or_else(|| error("write"))? as u32;
        let key = item(host)?.item();
        let (_, stack) = player
            .inventory_slots(host)
            .unwrap_or_default()
            .into_iter()
            .find(|(i, s)| *i == slot && s.item() == key)
            .ok_or_else(|| error("write"))?;
        if survival {
            player
                .set_inventory_slot(host, slot, stack.shrink(1))
                .map_err(|_| error("write"))?;
        }
        persist(host, &next)
    })?;
    *lock() = next;
    send_to_player(host, uuid, &ServerMsg::Rope(Update::Select(None)));
    broadcast_msg(host, &ServerMsg::Rope(update));
    Ok(message("connected"))
}

/// Build updates on the proposed state. Failed transfers never publish them.
#[derive(Default)]
pub(super) struct Changes(Vec<(Option<u128>, Update)>);
impl Changes {
    pub(super) fn send(self, host: &mut dyn ServerHost) {
        for (who, update) in self.0 {
            let msg = ServerMsg::Rope(update);
            if let Some(uuid) = who {
                send_to_player(host, uuid, &msg);
            } else {
                broadcast_msg(host, &msg);
            }
        }
    }
}

fn relocate(s: &mut State, mut move_end: impl FnMut(&str, &mut Holder)) -> Changes {
    let mut changes = Changes::default();
    for link in &mut s.ropes {
        let old = link.ends;
        for end in &mut link.ends {
            move_end(&link.dimension, end);
        }
        if old != link.ends {
            link.guides.clear();
            changes.0.push((None, link.put(old[0].anchor)));
        }
    }
    for (&uuid, start) in &mut s.rope_start {
        let old = start.holder;
        move_end(&start.dimension, &mut start.holder);
        if old != start.holder {
            changes
                .0
                .push((Some(uuid), Update::Select(Some(start.clone()))));
        }
    }
    changes
}

pub(super) fn lift(
    s: &mut State,
    dim: &str,
    positions: &[Pos],
    body: &RigidContraption,
) -> Changes {
    relocate(s, |dimension, h| {
        if dim == dimension
            && h.anchor.vessel.is_none()
            && let Some(i) = positions.iter().position(|&p| p == h.anchor.pos)
            && holder(&body.blocks[i].id)
            && (body.blocks[i].id == WINCH) == h.winch
        {
            h.anchor.vessel = Some(body.id);
            h.anchor.pos = body.blocks[i].local;
        }
    })
}

pub(super) fn land(s: &mut State, id: u64, t: &Transform) -> Changes {
    relocate(s, |_, h| {
        let a = &mut h.anchor;
        if a.vessel == Some(id) {
            a.vessel = None;
            a.pos = t.apply(a.pos);
            a.facing = Facing::from_name(rotate_dir(a.dir(), t.axis, t.quarters).name()).unwrap();
        }
    })
}

/// An unloaded endpoint suspends the pair. Only a loaded replacement proves a break.
enum Status {
    Missing(Pos),
    Paused,
    Ready(Option<Axis>),
}

fn status(
    host: &dyn ServerHost,
    level: LevelRef,
    vessels: &HashMap<u64, ActiveVessel>,
    h: Holder,
    bottom: i32,
    height: i32,
) -> Status {
    let Anchor { vessel, pos, .. } = h.anchor;
    if let Some(id) = vessel {
        let Some(v) = vessels.get(&id) else {
            return Status::Paused;
        };
        if !vessel_active(host, level, &v.body, bottom, height) {
            return Status::Paused;
        }
        if Holder::onboard(v, pos) != Some(h) {
            return Status::Missing(
                v.body
                    .local_to_world(h.point(false))
                    .map(|x| x.floor() as i32),
            );
        }
        return Status::Ready(None);
    }
    let Some(state) = world_state(host, level, pos) else {
        return Status::Paused;
    };
    if Holder::from_state(None, pos, &state) != Some(h) {
        return Status::Missing(pos);
    }
    Status::Ready(
        h.winch
            .then(|| rotation_axis(h.anchor.dir(), state.flag("axis_along_first"))),
    )
}

// Trim only the cells containing fixed sockets. An onboard socket is
// already outside the terrain grid. Probe the actual collider hit by the
// centre line so slabs, stairs and empty blocks retain their shapes.
fn world_guides(
    host: &dyn ServerHost,
    level: LevelRef,
    link: &Link,
    [a, b]: [Vec3; 2],
) -> Vec<Vec3> {
    if v_len(v_sub(b, a)) > 2. * RANGE {
        return Vec::new();
    }
    routing::route(a, b, &link.guides, |from, to| {
        let [first, last] = link.ends.map(|h| h.anchor);
        let start = if from == a && first.vessel.is_none() {
            routing::outside_cell(from, to, first.pos)
        } else {
            from
        };
        let end = if to == b && last.vessel.is_none() {
            routing::outside_cell(to, from, last.pos)
        } else {
            to
        };
        if aeronautics_physics::math::v_dot(v_sub(end, start), v_sub(to, from)) <= 1e-8 {
            return None;
        }
        let hit = level.clip(
            host,
            start,
            end,
            mod_api::ClipBlock::Collider,
            mod_api::ClipFluid::None,
        )?;
        if hit.miss || hit.world_border || !level.is_loaded(host, hit.block) {
            return None;
        }
        let state = level.block_state(host, hit.block)?;
        let boxes =
            level.block_shape(host, state, hit.block, mod_api::BlockShapeKind::Collision)?;
        boxes
            .into_iter()
            .map(|bounds| [0, 1, 2, 3, 4, 5].map(|i| bounds[i] + f64::from(hit.block[i % 3])))
            .find(|bounds| {
                (0..3).all(|i| {
                    bounds[i] < bounds[i + 3]
                        && hit.location[i] >= bounds[i] - 1e-6
                        && hit.location[i] <= bounds[i + 3] + 1e-6
                })
            })
    })
}

pub(super) fn tick(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &'static str,
    bottom: i32,
    height: i32,
) -> Vec<Tether> {
    tick_with_inputs(host, level, dim, bottom, height, mod_create::rope_winch_rpm)
}

pub(super) fn tick_with_inputs(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &'static str,
    bottom: i32,
    height: i32,
    mut speed: impl FnMut(&'static str, Pos, Axis) -> f32,
) -> Vec<Tether> {
    let mut cables = Vec::new();
    let mut creaks = Vec::new();
    let mut changes = Vec::new();
    let mut broken = Vec::new();
    {
        let mut s = lock();
        let State { ropes, vessels, .. } = &mut *s;
        for (index, link) in ropes
            .iter_mut()
            .enumerate()
            .filter(|(_, l)| l.dimension == dim)
        {
            let [a, b] = link
                .ends
                .map(|h| status(host, level, vessels, h, bottom, height));
            let axis = match (a, b) {
                (Status::Paused, _) | (_, Status::Paused) => continue,
                (Status::Missing(pos), _) | (_, Status::Missing(pos)) => {
                    broken.push((index, pos));
                    continue;
                }
                (Status::Ready(axis), _) => axis,
            };
            let ends = link.ends.map(|h| h.physics(vessels));
            let positions = ends.map(|p| p.position);
            let guides = world_guides(host, level, link, positions);
            let rerouted = guides != link.guides;
            link.guides = guides;
            let distance = routing::distance(positions[0], &link.guides, positions[1]);
            let previous_length = link.length;
            let owner = link.ends[0];
            if owner.winch {
                let anchor = owner.anchor;
                let rpm = match (anchor.vessel, axis) {
                    (Some(id), _) => vessels[&id]
                        .body
                        .onboard
                        .solution
                        .speeds
                        .get(&anchor.pos)
                        .copied()
                        .unwrap_or(0.),
                    (None, Some(axis)) => speed(dim, anchor.pos, axis),
                    _ => 0.,
                };
                if link.stretch_timer == 0 && overstretched(link.length, distance) {
                    creaks.push((index, anchor, ends[0].position));
                }
                link.stretch_timer = link.stretch_timer.saturating_sub(1);
                link.length = wind(link.length, distance, rpm);
            }
            if rerouted || link.length != previous_length {
                changes.push(link.put(owner.anchor));
            }
            let bodies = link.ends.map(|h| h.anchor.vessel);
            if bodies[0] == bodies[1] {
                continue;
            }
            let mut cable = Tether {
                via: None,
                bodies,
                points: link.ends.map(|h| h.point(false)),
                length: link.length,
                previous_length,
            };
            // The free socket motors damp slip even while the joint is slack.
            let pulls = motor_damping(ends, 0.05);
            if let (Some(&first), Some(&last)) = (link.guides.first(), link.guides.last()) {
                // A fixed socket leaves only the far span free. Two moving
                // sockets share a single free length across both outer spans.
                let free = if let Some(fixed) = bodies.iter().position(Option::is_none) {
                    let pin = if fixed == 0 { last } else { first };
                    cable.points[fixed] = pin;
                    v_len(v_sub(positions[1 - fixed], pin))
                } else {
                    cable.via = Some([first, last]);
                    v_len(v_sub(positions[0], first)) + v_len(v_sub(positions[1], last))
                };
                let used = (distance - free).max(0.);
                cable.length = (cable.length - used).max(0.125);
                cable.previous_length = (cable.previous_length - used).max(0.125);
            }
            cables.push(cable);
            for (end, pull) in link.ends.into_iter().zip(pulls) {
                if let Some(v) = end.anchor.vessel.and_then(|id| vessels.get_mut(&id)) {
                    v.pending_impulse = v_add(v.pending_impulse, pull.linear);
                    v.pending_ang_impulse = v_add(v.pending_ang_impulse, pull.angular);
                }
            }
        }
    }
    // Draw only on an audible tick, after releasing the simulation lock.
    for (index, anchor, at) in creaks {
        let Some((delay, pitch)) = level.with_random(host, |rng| {
            let delay = rng.next_int_between_inclusive(100, 300).unwrap() as u16;
            (delay, 0.8 + rng.next_float() * 0.2)
        }) else {
            continue;
        };
        {
            let mut s = lock();
            let Some(link) = s
                .ropes
                .get_mut(index)
                .filter(|l| l.dimension == dim && l.ends[0].anchor == anchor)
            else {
                continue;
            };
            // RopeWinchBlockEntity decrements the timer on the triggering tick too.
            link.stretch_timer = delay - 1;
        }
        level.play_sound(
            host,
            "simulated:block.rope_winch.stretch",
            at,
            SoundSource::Blocks,
            0.1,
            pitch,
        );
    }
    for update in changes {
        broadcast_msg(host, &ServerMsg::Rope(update));
    }
    // Give each broken pair one drop, even if both holders were mined on the same tick.
    // The host delays spawns until commit and respects the block drops game rule.
    for (index, pos) in broken.into_iter().rev() {
        let mut next = lock().clone();
        let link = next.ropes.remove(index);
        let result = host.transaction(|host, _| {
            let stack = item(host)?;
            level
                .pop_resource(host, pos, stack)
                .map_err(|_| error("write"))?;
            persist(host, &next)
        });
        if result.is_ok() {
            *lock() = next;
            broadcast_msg(host, &ServerMsg::Rope(link.remove()));
        } else {
            log::warn!("Aeronautics: failed to detach rope in {dim}");
        }
    }
    cables
}
