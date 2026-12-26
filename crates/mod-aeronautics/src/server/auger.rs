//! Auger seams are local to one rigid grid. Cross-grid contact is never a joint.
use super::*;
use crate::interact::VesselHit;
use crate::placement::{
    auger::{connect, is_auger, placement_axis, port_block},
    destination, preferred_axis,
};
use aeronautics_physics::{
    BlockCell,
    math::{quat_rotate_inv, v_dot},
};
use mod_api::{Identifier, LevelRef};

fn adjacent(pos: Pos, dir: Dir) -> Option<Pos> {
    destination(pos, dir, false)
}

/// Ground assemblies may carry a connected run of identical auger barrels.
pub(super) fn connected(host: &dyn ServerHost, level: LevelRef, a: Pos, b: Pos, face: Dir) -> bool {
    let Some(first) = level
        .block_state(host, a)
        .and_then(|state| host.block_state_string(state))
        .map(|text| CreateState::parse(&text))
    else {
        return false;
    };
    if !is_auger(&first.name) || face.axis().name() != first.get("axis").unwrap_or_default() {
        return false;
    }
    let Some(second) = level
        .block_state(host, b)
        .and_then(|state| host.block_state_string(state))
        .map(|text| CreateState::parse(&text))
    else {
        return false;
    };
    crate::placement::auger::connected(&first, &second, face)
}

/// Recompute from saved states before projecting shapes. Older saves may
/// still have the cap of the grounded run or an open port against empty air.
pub(super) fn reconnect(body: &RigidContraption, cargo: &mut [CargoBlock]) -> Result<(), Text> {
    if !body.blocks.iter().any(|b| is_auger(&b.id)) {
        return Ok(());
    }
    let grid: HashMap<_, _> = body
        .blocks
        .iter()
        .enumerate()
        .filter(|(_, b)| is_auger(&b.id) || port_block(&b.id))
        .map(|(i, b)| (b.local, i))
        .collect();
    for (i, cell) in body
        .blocks
        .iter()
        .enumerate()
        .filter(|(_, b)| is_auger(&b.id))
    {
        let mut state = CreateState::parse(&cargo[i].state);
        let modified = connect(&mut state, None, |side| {
            let at = adjacent(cell.local, side)?;
            Some(grid.get(&at).map_or_else(
                || CreateState::new("minecraft:air"),
                |&j| CreateState::parse(&cargo[j].state),
            ))
        })
        .ok_or_else(|| error("cargo"))?;
        if !modified.is_empty() {
            cargo[i].state = state.text();
        }
    }
    Ok(())
}

/// Transfers suppress vanilla shape notifications. Include the ends left in
/// the world in the same rollback batch, reading all destinations as a unit.
pub(super) fn transfer_shapes(
    host: &dyn ServerHost,
    level: LevelRef,
    edits: &mut Vec<Edit>,
) -> Result<(), Text> {
    let mut touched = std::collections::BTreeSet::new();
    for edit in edits.iter() {
        if [edit.before.state, edit.after.state].into_iter().any(|s| {
            host.block_state_string(s).is_some_and(|text| {
                let id = text.split('[').next().unwrap_or_default();
                is_auger(id) || port_block(id)
            })
        }) {
            touched.insert(edit.pos);
            touched.extend(Dir::ALL.into_iter().filter_map(|d| adjacent(edit.pos, d)));
        }
    }
    if touched.is_empty() {
        return Ok(());
    }
    let grid: HashMap<_, _> = edits
        .iter()
        .enumerate()
        .map(|(i, e)| (e.pos, (i, e.after.state)))
        .collect();
    let read = |pos| {
        let state = grid
            .get(&pos)
            .map(|(_, s)| *s)
            .or_else(|| level.block_state(host, pos))?;
        Some(CreateState::parse(&host.block_state_string(state)?))
    };
    for pos in touched {
        let Some(mut state) = read(pos).filter(|s| is_auger(&s.name)) else {
            continue;
        };
        if connect(&mut state, None, |side| read(adjacent(pos, side)?))
            .ok_or_else(|| error("unloaded"))?
            .is_empty()
        {
            continue;
        }
        let updated = host
            .block_state_id(&state.text())
            .ok_or_else(|| error("state"))?;
        if let Some(&(i, _)) = grid.get(&pos) {
            edits[i].after.state = updated;
        } else {
            let before = Cell::capture(host, level, pos)?;
            let mut after = before.clone();
            after.state = updated;
            edits.push(Edit { pos, before, after });
        }
    }
    Ok(())
}

pub(super) fn handles(hit: &VesselHit, item: &str, sneak: bool) -> bool {
    is_auger(item) || (sneak && item == "create:wrench" && is_auger(&hit.block_id))
}

fn place(
    host: &dyn ServerHost,
    v: &mut ActiveVessel,
    hit: &VesselHit,
    item: &str,
    look: Vec3,
    sneak: bool,
) -> Result<(), Text> {
    if v.body.blocks.len() >= MAX_BLOCKS {
        return Err(error("limit"));
    }
    // An independently spinning blade or cutting wheel is not a fixed support.
    if crate::interact::body_rotors(&v.body).contains_key(&hit.block_index) {
        return Err(error("occupied"));
    }
    let face = hit
        .hit_face
        .or_else(|| hit.cube_face())
        .ok_or_else(|| error("state"))?;
    let pos = adjacent(hit.local, face).ok_or_else(|| error("state"))?;
    if v.bearing.is_some_and(|mount| mount.link().local == pos)
        || v.body.blocks.iter().zip(&v.cargo).any(|(b, c)| {
            b.local == pos
                || (b.id == dock::BASE
                    && CreateState::parse(&c.state).flag("extended")
                    && Dir::from_name(b.facing.as_str()).and_then(|d| adjacent(b.local, d))
                        == Some(pos))
        })
    {
        return Err(error("occupied"));
    }
    let preferred = preferred_axis(|d| {
        let at = adjacent(pos, d)?;
        let j = v.body.blocks.iter().position(|b| b.local == at)?;
        Some(CreateState::parse(&v.cargo[j].state))
    });
    let local = quat_rotate_inv(v.body.orientation, look);
    let dot = |d: &Dir| v_dot(local, d.normal().map(f64::from));
    let nearest = Dir::ALL
        .into_iter()
        .min_by(|a, b| dot(b).total_cmp(&dot(a)))
        .expect("six directions");
    let axis = placement_axis(preferred, face, sneak, nearest.axis());
    let text = format!("{item}[axis={}]", axis.name());
    let state = host.block_state_id(&text).ok_or_else(|| error("state"))?;
    let cell = match host.block_states().has_block_entity(state) {
        Some(true) => Cell::empty_with_data(state, mod_api::Compound::new()),
        Some(false) => Cell::empty(state),
        None => return Err(error("state")),
    };
    let cargo = cell.pack(host)?;
    let cell = BlockCell::new(pos, item, parse_state_props(&text).1);
    v.body.blocks.push(cell);
    v.cargo.push(cargo);
    v.super_glue.push([hit.local, pos]);
    Ok(())
}

fn remove(v: &mut ActiveVessel, hit: &VesselHit) -> Result<(), Text> {
    let pos = hit.local;
    if v.body.blocks.len() == 1 || (v.bearing.is_some() && pos == [0; 3]) {
        return Err(error("empty"));
    }
    let cargo = &v.cargo[hit.block_index];
    // The item cannot represent a separate casing or a stored inventory.
    if cargo.data()?.is_some_and(|data| !data.is_empty())
        || CreateState::parse(&cargo.state).flag("encased")
    {
        return Err(error("cargo"));
    }
    if v.body.blocks.iter().any(|b| {
        (b.id == spring::BLOCK || crate::rope::holder(&b.id) || receiver::is_receiver(&b.id))
            && Dir::from_name(b.facing.as_str()).and_then(|d| adjacent(b.local, d.opposite()))
                == Some(pos)
    }) {
        return Err(error("occupied"));
    }
    v.body.blocks.remove(hit.block_index);
    v.cargo.remove(hit.block_index);
    // Discard just the one-edge bonds, leaving larger glue boxes intact.
    v.super_glue.retain(|[a, b]| {
        !([*a, *b].contains(&pos)
            && (0..3).map(|k| u64::from(a[k].abs_diff(b[k]))).sum::<u64>() == 1)
    });
    Ok(())
}

pub(super) fn onboard(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    dim: &str,
    hit: &VesselHit,
    item: &str,
    eye: Vec3,
    look: Vec3,
) -> Result<(), Text> {
    let sneak = player.is_secondary_use_active(host).unwrap_or(false);
    if !handles(hit, item, sneak)
        || player.may_build(host) != Some(true)
        || player_dim(host, player) != dim
    {
        return Err(error("write"));
    }
    let level = host
        .level(dim)
        .filter(|l| l.in_place(host))
        .ok_or_else(|| error("unloaded"))?;
    let clip = level
        .clip(
            host,
            eye,
            v_add(eye, v_scale(look, hit.distance)),
            mod_api::ClipBlock::Collider,
            mod_api::ClipFluid::None,
        )
        .ok_or_else(|| error("unloaded"))?;
    if !clip.miss || clip.world_border {
        return Err(error("occupied"));
    }
    let slot = player.selected_slot(host).ok_or_else(|| error("write"))? as u32;
    let (_, held) = player
        .inventory_slots(host)
        .unwrap_or_default()
        .into_iter()
        .find(|(i, stack)| *i == slot && stack.item().id(host) == item)
        .ok_or_else(|| error("write"))?;
    let creative = player
        .has_infinite_materials(host)
        .ok_or_else(|| error("write"))?;
    let mut next = lock().clone();
    if !next.loaded {
        return Err(error("save"));
    }
    let id = hit.vessel_id;
    let mut v = next
        .vessels
        .remove(&id)
        .filter(|v| {
            v.dimension == dim
                && v.body
                    .blocks
                    .get(hit.block_index)
                    .is_some_and(|cell| cell.local == hit.local && cell.id == hit.block_id)
        })
        .ok_or_else(|| error("missing"))?;
    let adding = is_auger(item);
    if adding {
        if !creative && !held.same_components(&ItemStack::of(held.item())) {
            return Err(error("cargo"));
        }
        place(host, &mut v, hit, item, look, sneak)?;
    } else {
        if next.plungers.iter().any(|p| [Some(p.tether.first), p.tether.second].into_iter().flatten().any(|shot| matches!(shot, crate::plunger::Shot::Stuck { support, .. } if support.vessel == Some(id) && support.pos == hit.local))) {
            return Err(error("occupied"));
        }
        remove(&mut v, hit)?;
        next.viewers
            .retain(|_, (vid, i)| *vid != id || *i < hit.block_index);
    }
    reconnect(&v.body, &mut v.cargo)?;
    for (cell, cargo) in v.body.blocks.iter_mut().zip(&v.cargo) {
        if is_auger(&cell.id) {
            sublevel::project(cell, cargo)?;
        }
    }
    let point = if adding {
        let state = host
            .block_state_id(&v.cargo.last().expect("just placed").state)
            .ok_or_else(|| error("state"))?;
        let mut cell = v.body.blocks.pop().expect("just placed");
        let point = sails::clearance::check(
            host,
            level,
            &v.body,
            &mut cell,
            state,
            next.vessels
                .values()
                .filter(|other| other.dimension == dim)
                .map(|other| &other.body),
        )?;
        v.body.blocks.push(cell);
        point
    } else {
        v.body.local_to_world(hit.local_point)
    };
    spring::refresh(&mut v);
    let snap = v.snapshot(grabber_of(&next.grabs, id));
    let readings = sublevel::instruments(&v.body);
    next.vessels.insert(id, v);
    host.transaction(|host, _| {
        if !creative {
            if adding {
                player
                    .set_inventory_slot(host, slot, held.shrink(1))
                    .map_err(|_| error("write"))?;
            } else {
                let key = host
                    .item_key(&Identifier::parse(&hit.block_id).map_err(|_| error("state"))?)
                    .ok_or_else(|| error("state"))?;
                let stack = ItemStack::of(key);
                if player_room_for_item(
                    host,
                    player,
                    &stack,
                    host.max_stack_size(key).ok_or_else(|| error("write"))?,
                ) == 0
                {
                    return Err(error("write"));
                }
                player.give_stack(host, stack).map_err(|_| error("write"))?;
            }
        }
        persist(host, &next)
    })?;
    *lock() = next;
    broadcast_msg(host, &ServerMsg::Snapshot(snap));
    broadcast_msg(host, &readings);
    let sound = if adding {
        "minecraft:block.metal.place"
    } else {
        "minecraft:block.metal.break"
    };
    let _ = level.play_sound(host, sound, point, SoundSource::Blocks, 1., 0.8);
    Ok(())
}
