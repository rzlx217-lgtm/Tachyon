//! Attach and extend a sail in the rotor's *rest* grid. Only placement checks
//! against the surrounding world use its instantaneous angular position.
pub(super) mod clearance;

use super::*;
use aeronautics_physics::{BlockCell, aero::propeller_bearing, is_sail, math::quat_rotate_inv};
use mod_api::{Identifier, LevelRef};

fn axis(facing: Facing) -> Axis {
    Dir::from_name(facing.as_str())
        .expect("cardinal facing")
        .axis()
}

fn attached(id: &str, facing: Facing, face: Dir, other: &str, normal: Facing) -> bool {
    if propeller_bearing(id) {
        return facing.as_str() == face.name()
            && (chassis::is_chassis(other) || (is_sail(other) && axis(normal) == face.axis()));
    }
    is_sail(id) && is_sail(other) && axis(facing) == axis(normal) && face.axis() != axis(facing)
}

pub(super) fn connected(host: &dyn ServerHost, level: LevelRef, a: Pos, b: Pos, face: Dir) -> bool {
    let read = |p| {
        level
            .block_state(host, p)
            .and_then(|state| host.block_state_string(state))
    };
    let Some(first) = read(a) else { return false };
    let id = first.split('[').next().unwrap_or_default();
    if !is_sail(id) && !propeller_bearing(id) && !chassis::is_chassis(id) {
        return false;
    }
    let Some(second) = read(b) else { return false };
    let (a, fa, _, _) = parse_state_props(&first);
    let (b, fb, _, _) = parse_state_props(&second);
    attached(&a, fa, face, &b, fb) || attached(&b, fb, face.opposite(), &a, fa)
}

pub(super) fn place(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    dim: &str,
    hit: &crate::interact::VesselHit,
    item: &str,
    look: Vec3,
    sneak: bool,
) -> Result<(), Text> {
    if player.may_build(host) != Some(true) || player_dim(host, player) != dim {
        return Err(error("write"));
    }
    let level = host
        .level(dim)
        .filter(|l| l.in_place(host))
        .ok_or_else(|| error("unloaded"))?;
    let mut next = lock().clone();
    if !next.loaded {
        return Err(error("save"));
    }
    let id = hit.vessel_id;
    let v = next
        .vessels
        .get(&id)
        .filter(|v| v.dimension == dim)
        .ok_or_else(|| error("missing"))?;
    if hit.on_piston() {
        return Err(error("occupied"));
    }
    if v.body.blocks.len() >= MAX_BLOCKS {
        return Err(error("limit"));
    }
    let block = v
        .body
        .blocks
        .get(hit.block_index)
        .filter(|c| c.id == hit.block_id && c.local == hit.local)
        .ok_or_else(|| error("missing"))?;
    let facing = Dir::from_name(block.facing.as_str()).ok_or_else(|| error("state"))?;
    let rotor = crate::interact::body_rotors(&v.body)
        .get(&hit.block_index)
        .copied();
    let local_look = crate::solid::rotor_look(rotor, quat_rotate_inv(v.body.orientation, look));
    let (pos, normal) = crate::placement::vessel_sail_target(
        item,
        &block.id,
        facing,
        block.local,
        hit.face(facing),
        hit.local_point,
        local_look,
        sneak,
        &|p| {
            !v.body.blocks.iter().any(|b| dock::occupies(b, p))
                && v.bearing.is_none_or(|m| m.link().local != p)
        },
    )
    .ok_or_else(|| error("occupied"))?;
    let direction = Dir::from_normal([0, 1, 2].map(|k| pos[k] - block.local[k]))
        .ok_or_else(|| error("state"))?;
    if propeller_bearing(&block.id) && (direction != facing || normal.axis() != facing.axis()) {
        return Err(error("state"));
    }
    let text = if item.starts_with("simulated:") {
        format!("{item}[axis={}]", normal.axis().name())
    } else {
        format!("{item}[facing={}]", normal.name())
    };
    let state = host.block_state_id(&text).ok_or_else(|| error("state"))?;
    let cargo = Cell::empty(state).pack(host)?;
    let mut cell = BlockCell::new(pos, item, parse_state_props(&text).1);
    sublevel::project(&mut cell, &cargo)?;
    let point = clearance::check(
        host,
        level,
        &v.body,
        &mut cell,
        state,
        next.vessels
            .values()
            .filter(|other| other.body.id != id && other.dimension == dim)
            .map(|other| &other.body),
    )?;
    let bond = !attached(&block.id, block.facing, direction, item, cell.facing);
    let v = next.vessels.get_mut(&id).expect("checked above");
    // A placement on ordinary structure needs a two-cell bond so a future
    // disassembly/reassembly keeps its support. Native blade seams need none.
    if bond {
        v.super_glue.push([hit.local, pos]);
    }
    v.body.blocks.push(cell);
    v.cargo.push(cargo);
    spring::refresh(v);
    let snapshot = v.snapshot(grabber_of(&next.grabs, id));
    let readings = sublevel::instruments(&v.body);
    host.transaction(|host, _| {
        let slot = player.selected_slot(host).ok_or_else(|| error("write"))? as u32;
        let key = host
            .item_key(&Identifier::parse(item).map_err(|_| error("state"))?)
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
    })?;
    *lock() = next;
    broadcast_msg(host, &ServerMsg::Snapshot(snapshot));
    broadcast_msg(host, &readings);
    let _ = level.play_sound(
        host,
        "minecraft:block.wool.place",
        point,
        SoundSource::Blocks,
        1.,
        0.8,
    );
    Ok(())
}
