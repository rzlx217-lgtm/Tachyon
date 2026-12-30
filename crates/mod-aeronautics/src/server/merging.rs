//! Merging Glue joins two moving grids. Keep the temporary pair outside cargo so
//! neither endpoint contributes mass or shifts a container's block index.
use super::*;
use crate::spring::Anchor;
use aeronautics_physics::math::{
    quat_conj, quat_from_euler, quat_mul, quat_slerp, quat_to_yaw_pitch_roll, v_len_sq,
};
use create_kinetics::rules::contraption::{rotate_dir, rotate_pos};
use mod_api::{ClipBlock, ClipFluid, Identifier, LevelRef};

const RANGE: f64 = 4.;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Pair {
    ends: [Anchor; 2],
    turns: i32,
    age: u16,
    start_position: Vec3,
    start_rotation: Quat,
}

pub(super) fn message(key: &str) -> Text {
    Text::translate(format!("simulated.merging_glue.{key}"), vec![])
}

pub(super) fn held(host: &dyn ServerHost, player: PlayerRef, held_id: &str) -> Option<String> {
    if held_id.is_empty() {
        return None;
    }
    let stack = host
        .living(player.entity())?
        .equipment(host, EquipmentSlot::MainHand)?;
    let item = stack.item();
    let id = item.id(host);
    if id != held_id {
        return None;
    }
    // Native membership queries also return false for absent mod tags.
    // Keep the bundle's vanilla slime ball usable on a vanilla-only tag table.
    let tagged = |name| {
        Identifier::parse(name)
            .ok()
            .and_then(|name| host.tags().key(&name))
            .and_then(|key| host.tags().is_in_tag(item, key))
            == Some(true)
    };
    (id == "minecraft:slime_ball" || tagged("simulated:merging_glue") || tagged("c:slime_balls"))
        .then_some(id)
}

pub(super) fn cancel(host: &mut dyn ServerHost, uuid: u128) -> bool {
    let cancelled = lock().merge_start.remove(&uuid).is_some();
    if cancelled {
        tell_error(host, uuid, message("connection_terminated"));
    }
    cancelled
}

pub(super) fn append_visual(snapshot: &mut crate::net::VesselSnapshot, end: Anchor) {
    let mut cell = BlockCell::new(end.pos, "simulated:merging_glue", end.facing);
    cell.shape = Some(Vec::new());
    let mut visual = crate::net::render_blocks_from(&[cell]);
    visual[0].state = Some(format!(
        "simulated:merging_glue[facing={}]",
        end.facing.as_str()
    ));
    snapshot.blocks.append(&mut visual);
}

pub(super) fn restore(s: &mut State) {
    s.merging.retain(|p| {
        let Some(dim) = p.ends[0]
            .vessel
            .and_then(|id| s.vessels.get(&id))
            .map(|v| &v.dimension)
        else {
            return false;
        };
        if p.ends.iter().any(|&e| support(&s.vessels, dim, e).is_err()) {
            return false;
        }
        for e in p.ends {
            if let Some(v) = e.vessel.and_then(|id| s.vessels.get_mut(&id)) {
                v.merge_end = Some(e);
            }
        }
        true
    });
}

// Capture packets from the staged state. Send only after successful persistence.
fn visuals(s: &mut State, ends: [Anchor; 2], visible: bool) -> Vec<ServerMsg> {
    ends.into_iter()
        .filter_map(|end| {
            let id = end.vessel?;
            let v = s.vessels.get_mut(&id)?;
            v.merge_end = visible.then_some(end);
            Some(ServerMsg::Snapshot(v.snapshot(grabber_of(&s.grabs, id))))
        })
        .collect()
}

pub(super) fn detach(s: &mut State, id: u64) -> Vec<ServerMsg> {
    s.merge_start.retain(|_, end| end.vessel != Some(id));
    let Some(index) = s.merging.iter().position(|p| p.includes(id)) else {
        return Vec::new();
    };
    let pair = s.merging.remove(index);
    visuals(s, pair.ends, false)
}

pub(super) fn read_pairs<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Pair>, D::Error> {
    let mut seen = HashSet::new();
    Ok(Vec::<serde_json::Value>::deserialize(d)?
        .into_iter()
        .filter_map(|v| serde_json::from_value::<Pair>(v).ok())
        .filter(|p| {
            let [a, b] = p.ends;
            a.vessel != b.vessel
                && p.age <= 200
                && (p.start_rotation.iter().map(|n| n * n).sum::<f64>() - 1.).abs() < 1e-6
                && p.start_position.iter().all(|n| n.abs() <= 30_000_010.)
                && (0..4).contains(&p.turns)
                && p.ends
                    .iter()
                    .all(|e| e.valid() && e.vessel.is_some() && !seen.contains(&e.vessel))
                && rotate_dir(b.dir(), Axis::Y, p.turns) == a.dir().opposite()
                && seen.insert(a.vessel)
                && seen.insert(b.vessel)
        })
        .collect())
}

fn center(pos: Pos) -> Vec3 {
    pos.map(|x| f64::from(x) + 0.5)
}
fn face_point(e: Anchor) -> Vec3 {
    v_sub(center(e.pos), v_scale(e.facing.unit(), 0.5))
}

fn support<'a>(
    vessels: &'a HashMap<u64, ActiveVessel>,
    dim: &str,
    end: Anchor,
) -> Result<&'a ActiveVessel, Text> {
    let vessel = end
        .vessel
        .and_then(|id| vessels.get(&id))
        .filter(|v| v.dimension == dim)
        .ok_or_else(|| message("only_between_sub_levels"))?;
    if vessel
        .body
        .blocks
        .iter()
        .any(|b| dock::occupies(b, end.pos))
    {
        return Err(message("block_exists"));
    }
    let base = end.support().ok_or_else(|| error("missing"))?;
    let cell = vessel
        .body
        .blocks
        .iter()
        .find(|b| b.local == base)
        .ok_or_else(|| error("missing"))?;
    let normal = end.dir().normal();
    if cell.shape.as_ref().is_some_and(|boxes| {
        !boxes.iter().any(|bounds| {
            (0..3).any(|i| match normal[i] {
                -1 => bounds[i] <= 0.,
                1 => bounds[i + 3] >= 1.,
                _ => false,
            })
        })
    }) {
        return Err(message("not_enough_support"));
    }
    Ok(vessel)
}

fn rotation(a: Dir, b: Dir, relative: Quat) -> Result<i32, Text> {
    if (a.axis() == Axis::Y) != (b.axis() == Axis::Y) {
        return Err(message("invalid_directions.horizontal_vertical"));
    }
    if a.axis() == Axis::Y {
        if a == b {
            return Err(message(if a == Dir::Up {
                "invalid_directions.up_up"
            } else {
                "invalid_directions.down_down"
            }));
        }
        let yaw = quat_to_yaw_pitch_roll(relative).0;
        return Ok(((yaw / 90.).round() as i32).rem_euclid(4));
    }
    (0..4)
        .find(|&q| rotate_dir(b, Axis::Y, q) == a.opposite())
        .ok_or_else(|| error("state"))
}

impl Pair {
    fn includes(&self, id: u64) -> bool {
        self.ends.iter().any(|e| e.vessel == Some(id))
    }

    fn new(s: &State, dim: &str, a: Anchor, b: Anchor) -> Result<Self, Text> {
        let first = &support(&s.vessels, dim, a)?.body;
        let second = &support(&s.vessels, dim, b)?.body;
        let pa = first.local_to_world(center(a.support().unwrap()));
        let pb = second.local_to_world(center(b.support().unwrap()));
        if v_len_sq(v_sub(pa, pb)) > RANGE * RANGE {
            return Err(message("out_of_range"));
        }
        if first.id == second.id {
            return Err(message(if a.pos == b.pos {
                "same_block"
            } else {
                "same_sub_level"
            }));
        }
        let start_rotation = quat_mul(quat_conj(first.orientation), second.orientation);
        let turns = rotation(a.dir(), b.dir(), start_rotation)?;
        Ok(Self {
            ends: [a, b],
            turns,
            age: 0,
            start_rotation,
            start_position: first.world_to_local(second.local_to_world(face_point(b))),
        })
    }

    // Map the lighter support into the adjacent cell of the heavier grid.
    // For equal masses Java disassembles the controller (first click).
    fn plan(&self, s: &State, dim: &str) -> Result<(u64, u64, Transform), Text> {
        let [a, b] = self.ends;
        let first = support(&s.vessels, dim, a)?;
        let second = support(&s.vessels, dim, b)?;
        let (src, dst, from, to, turns) =
            if first.body.mass.total_mass > second.body.mass.total_mass {
                (second, first, b, a, self.turns)
            } else {
                (first, second, a, b, (-self.turns).rem_euclid(4))
            };
        if src.body.id == dst.body.id
            || src.cargo.len() + dst.cargo.len() > MAX_BLOCKS
            || src.bearing.is_some()
            || (src.pilot.is_some() && dst.pilot.is_some())
            || (src.name != dst.name && !src.name.is_empty() && !dst.name.is_empty())
            || src
                .body
                .blocks
                .iter()
                .any(|c| c.id == dock::BASE || !c.typewriter_pressed.is_empty())
            || s.grabs.values().any(|g| g.vessel_id == src.body.id)
            || s.viewers.values().any(|(id, _)| *id == src.body.id)
        {
            return Err(error("occupied"));
        }
        let base = rotate_pos(
            from.support().ok_or_else(|| error("missing"))?,
            Axis::Y,
            turns,
        );
        let t = Transform {
            axis: Axis::Y,
            quarters: turns,
            offset: [0, 1, 2].map(|i| to.pos[i] - base[i]),
        };
        let occupied: HashSet<_> = dst.body.blocks.iter().map(|b| b.local).collect();
        if src
            .body
            .blocks
            .iter()
            .any(|b| occupied.contains(&t.apply(b.local)))
        {
            return Err(message("block_exists"));
        }
        Ok((src.body.id, dst.body.id, t))
    }
}

pub(super) fn click(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    dim: &str,
    hit: &crate::interact::VesselHit,
    eye: Vec3,
    look: Vec3,
    item: String,
) -> Result<(), Text> {
    let level = host.level(dim).ok_or_else(|| error("unloaded"))?;
    let point = v_add(eye, v_scale(look, hit.distance));
    if player.may_build(host) != Some(true)
        || !level.is_loaded(host, point.map(|x| x.floor() as i32))
        || !level
            .clip(host, eye, point, ClipBlock::Collider, ClipFluid::None)
            .is_some_and(|c| c.miss && !c.world_border)
    {
        return Err(error("write"));
    }
    if hit.on_piston() {
        return Err(message("not_enough_support"));
    }
    let end = hit
        .hit_face
        .or_else(|| hit.cube_face())
        .and_then(|dir| Anchor::on_face(Some(hit.vessel_id), hit.local, dir))
        .ok_or_else(|| message("not_enough_support"))?;
    let uuid = player.uuid();
    let (next, updates) = {
        let mut s = lock();
        support(&s.vessels, dim, end)?;
        if s.merging.iter().any(|p| p.includes(hit.vessel_id)) {
            return Err(message("block_exists"));
        }
        let Some(&first) = s.merge_start.get(&uuid) else {
            s.merge_start.insert(uuid, end);
            return Ok(());
        };
        if !first
            .vessel
            .and_then(|id| s.vessels.get(&id))
            .is_some_and(|v| v.dimension == dim)
        {
            s.merge_start.remove(&uuid);
            return Err(message("only_between_sub_levels"));
        }
        let pair = Pair::new(&s, dim, first, end)?;
        pair.plan(&s, dim)?;
        let mut next = s.clone();
        next.merge_start
            .retain(|_, e| !e.vessel.is_some_and(|id| pair.includes(id)));
        let updates = visuals(&mut next, pair.ends, true);
        next.merging.push(pair);
        (next, updates)
    };
    persist(host, &next)?;
    *lock() = next;
    for msg in updates {
        broadcast_msg(host, &msg);
    }
    player.award_stat(host, mod_api::StatType::Used, &item, 1);
    Ok(())
}

fn append(
    host: &dyn ServerHost,
    dst: &mut ActiveVessel,
    mut src: ActiveVessel,
    t: &Transform,
) -> Result<(), Text> {
    tanks::relocate(&src.body.blocks, &mut src.cargo, t)?;
    let offset = dst.cargo.len();
    for (mut cell, cargo) in src.body.blocks.into_iter().zip(src.cargo) {
        let mut rotated = cargo.unpack(host, t)?.pack(host)?;
        rotated.revision = cargo.revision;
        cell.local = t.apply(cell.local);
        cell.facing = parse_state_props(&rotated.state).1;
        if let Some(shape) = &mut cell.shape {
            for bounds in shape {
                for _ in 0..t.quarters {
                    let [x, y, z, xx, yy, zz] = *bounds;
                    *bounds = [z, y, 1. - xx, zz, yy, 1. - x];
                }
            }
        }
        dst.body.blocks.push(cell);
        dst.cargo.push(rotated);
    }
    for (zones, old) in [
        (&mut dst.glue, src.glue),
        (&mut dst.super_glue, src.super_glue),
    ] {
        zones.extend(old.into_iter().map(|[lo, hi]| {
            let z = GlueBox::span(lo, hi).transformed(t);
            [z.min, z.max]
        }));
    }
    for mut pocket in src.body.balloons {
        pocket.burner_pos = t.apply(pocket.burner_pos);
        for pos in &mut pocket.providers {
            *pos = t.apply(*pos);
        }
        dst.body.balloons.push(pocket);
    }
    for (values, old) in [
        (&mut dst.body.rotor_angles, src.body.rotor_angles),
        (&mut dst.body.blade_rpms, src.body.blade_rpms),
    ] {
        values.extend(old.into_iter().map(|(pos, value)| (t.apply(pos), value)));
        values.sort_unstable_by_key(|e| e.0);
    }
    let rotate = |mut v: Vec3| {
        for _ in 0..t.quarters {
            v = [v[2], v[1], -v[0]];
        }
        v
    };
    dst.body.gyro_axes.extend(
        src.body
            .gyro_axes
            .into_iter()
            .map(|(pos, axis)| (t.apply(pos), rotate(axis))),
    );
    dst.body.gyro_axes.sort_unstable_by_key(|e| e.0);
    dst.pending_impulse = v_add(dst.pending_impulse, src.pending_impulse);
    dst.pending_ang_impulse = v_add(dst.pending_ang_impulse, rotate(src.pending_ang_impulse));
    dst.recoil.append(offset, src.recoil);
    for (index, mut drive) in src.boreheads {
        drive.relocate(t);
        dst.boreheads.insert(index + offset, drive);
    }
    if dst.name.is_empty() {
        dst.name = src.name;
    }
    if src.pilot.is_some() {
        dst.pilot = src.pilot;
        dst.pilot_seat = src.pilot_seat.map(|p| t.apply(p));
        dst.last_input = src.last_input;
        dst.input_lifetime = src.input_lifetime;
    }
    if !dst.has_valid_cargo() {
        return Err(error("cargo"));
    }
    sublevel::restore(host, &mut dst.body, &mut dst.cargo)?;
    spring::refresh(dst);
    Ok(())
}

fn finish(
    host: &mut dyn ServerHost,
    mut next: State,
    from: u64,
    to: u64,
    t: Transform,
) -> Result<(), Text> {
    let src = next.vessels.remove(&from).ok_or_else(|| error("missing"))?;
    let pilot = src.pilot;
    let dst = next.vessels.get_mut(&to).ok_or_else(|| error("missing"))?;
    append(host, dst, src, &t)?;
    dst.merge_end = None;
    let snapshot = dst.snapshot(grabber_of(&next.grabs, to));
    let name = dst.name.clone();
    if let Some(uuid) = pilot {
        next.pilots.insert(uuid, to);
    }
    for (id, seat) in next.passengers.values_mut() {
        if *id == from {
            *id = to;
            *seat = t.apply(*seat);
        }
    }
    let riders = next.riders(to);
    let springs = spring::transfer(&mut next, from, Some(to), &t);
    let ropes = rope::transfer(&mut next, from, Some(to), &t);
    let plungers = plunger::transfer(&mut next, from, Some(to), &t);
    next.merge_start.retain(|_, e| e.vessel != Some(from));
    persist(host, &next)?;
    *lock() = next;
    broadcast_msg(host, &ServerMsg::Remove(from));
    broadcast_msg(host, &ServerMsg::Snapshot(snapshot));
    broadcast_msg(host, &riders);
    if !name.is_empty() {
        broadcast_msg(
            host,
            &ServerMsg::VesselName {
                vessel_id: to,
                name,
            },
        );
    }
    if let Some(uuid) = pilot {
        send_to_player(host, uuid, &ServerMsg::SetLocalPilot(to));
    }
    springs.send(host);
    ropes.send(host);
    plungers.send(host);
    Ok(())
}

/// Generate fresh frames each step because the centre of mass can change
/// between selection and joining. The source mod eases rotation twice as fast.
pub(super) fn constrain(docks: &mut aeronautics_physics::docking::Docks, dim: &str) {
    let s = lock();
    for pair in &s.merging {
        let [a, b] = pair.ends;
        let [Some(first), Some(second)] = [a.vessel, b.vessel] else {
            continue;
        };
        if !s.vessels.get(&first).is_some_and(|v| v.dimension == dim) {
            continue;
        }
        let t = (f64::from(pair.age) / 10.).min(1.).powi(5);
        let from = pair.start_position;
        let pos = v_add(from, v_scale(v_sub(face_point(a), from), t));
        let orientation =
            quat_from_euler(f64::from(pair.turns) * std::f64::consts::FRAC_PI_2, 0., 0.);
        let rotation = quat_slerp(pair.start_rotation, orientation, (2. * t).min(1.));
        docks.fix_vessels([first, second], [pos, face_point(b)], rotation);
    }
}

pub(super) fn tick(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &str,
    bottom: i32,
    height: i32,
) {
    let (due, expired) = {
        let mut s = lock();
        let State {
            merging, vessels, ..
        } = &mut *s;
        if merging.is_empty() {
            return;
        }
        let mut due = Vec::new();
        let mut expired = Vec::new();
        for pair in merging.iter_mut() {
            let [Some(a), Some(b)] = pair.ends.map(|e| e.vessel.and_then(|id| vessels.get(&id)))
            else {
                expired.push(pair.ends);
                continue;
            };
            if a.dimension != b.dimension || pair.age > 200 {
                expired.push(pair.ends);
                continue;
            }
            if a.dimension == dim
                && [a, b]
                    .iter()
                    .all(|v| vessel_active(host, level, &v.body, bottom, height))
            {
                if pair.ends.iter().any(|&e| support(vessels, dim, e).is_err()) {
                    expired.push(pair.ends);
                    continue;
                }
                pair.age += 1;
                if pair.age > 13 {
                    due.push(pair.clone());
                }
            }
        }
        (due, expired)
    };
    for ends in expired {
        discard(host, ends);
    }
    for pair in due {
        let mut next = lock().clone();
        let Ok((from, to, t)) = pair.plan(&next, dim) else {
            discard(host, pair.ends);
            continue;
        };
        next.merging.retain(|p| p.ends != pair.ends);
        if let Err(e) = finish(host, next, from, to, t) {
            log::warn!("Aeronautics: could not merge vessel {from} into {to}: {e:?}");
        }
    }
}

fn discard(host: &mut dyn ServerHost, ends: [Anchor; 2]) {
    let updates = {
        let mut s = lock();
        s.merging.retain(|p| p.ends != ends);
        visuals(&mut s, ends, false)
    };
    for msg in updates {
        broadcast_msg(host, &msg);
    }
}
