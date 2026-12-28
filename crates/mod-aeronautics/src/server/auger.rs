//! Auger seams are local to one rigid grid. Cross-grid contact is never a joint.
pub(super) mod ground;
pub(super) mod ports;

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
use mod_api::{BlockEntityPart, BlockPart, Compound, Identifier, LevelRef, ModContainer, Tag};

pub(super) const AUGER_PROGRESS: &str = "TachyonItemProgress";
const AUGER_EXTRACT_LIMIT: u32 = 16;
const AUGER_SLOT_LIMIT: u32 = 64;

// Use the engine's Items list as the sole copy of the transported stack. It
// follows the block on lift and landing, including hopper access and drops.
pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    let blocks = ["simulated:auger_shaft", "simulated:auger_cog"];
    let kind = r.block_entity_type("auger_shaft").blocks(&blocks).build();
    for id in blocks {
        let key = r.block_key(id);
        r.block_container(
            &key,
            ModContainer {
                slots: 1,
                // Both variants need internal storage. Static automation faces
                // cannot express a port that depends on the shaft's axis.
                faces: Default::default(),
                inputs: Vec::new(),
                outputs: Vec::new(),
                menu: None,
            },
        );
    }
    r.block_entity_capability_before_game(&mod_api::ITEMS, &kind, ports::provide);
    r.block_entity_part(&kind, Auger).expect("auger inventory");
}
struct Auger;
#[mod_api::horizon_part]
impl BlockPart for Auger {}
#[mod_api::horizon_part]
impl BlockEntityPart for Auger {
    fn block_entity(
        &self,
        _: mod_api::LevelSide<'_>,
        _: &mut mod_api::BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }
    fn block_entity_ticks(
        &self,
        _: &dyn mod_api::Host,
        event: &mut mod_api::BlockEntityTicksEvent<'_>,
    ) {
        event.ticks = true;
    }
    fn block_entity_tick(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::BlockEntityTickEvent<'_>,
    ) {
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        let dim = host.dimension();
        let Some(level) = host.level(dim) else {
            return;
        };
        let pos = event.pos;
        let Some(state) = ground::block_state(host, level, pos) else {
            return;
        };
        let Some(axis) = state.get("axis").and_then(Axis::from_name) else {
            return;
        };
        let kind = match state.name.as_str() {
            "simulated:auger_shaft" => create_kinetics::Kind::Shaft(axis),
            "simulated:auger_cog" => create_kinetics::Kind::Cogwheel(axis),
            _ => return,
        };
        let (rpm, broken) =
            mod_create::report_kinetic_node(dim, pos, create_kinetics::Node::passive(kind));
        if let Some(holder) = host.block_entity_identity(level, pos) {
            ground::queue(level, pos, holder, axis, if broken { 0.0 } else { rpm });
        }
    }
}

struct TransportNode {
    index: usize,
    axis: Axis,
    speed: f32,
    stack: Option<ItemStack>,
    progress: f32,
}

fn read_progress(data: &Compound) -> Result<f32, Text> {
    let progress = match data.get(&AUGER_PROGRESS.into()) {
        Some(Tag::Float(bits)) => f32::from_bits(*bits),
        Some(Tag::Int(ticks)) => *ticks as f32,
        None => 0.0,
        Some(_) => return Err(error("cargo")),
    };
    progress
        .is_finite()
        .then_some(progress.clamp(0.0, 1.0))
        .ok_or_else(|| error("cargo"))
}

fn write_progress(data: &mut Compound, progress: f32) {
    if progress <= 0.0 {
        data.remove(&AUGER_PROGRESS.into());
    } else {
        data.insert(AUGER_PROGRESS.into(), Tag::Float(progress.to_bits()));
    }
}

fn state_axis(state: &str) -> Option<Axis> {
    Axis::from_name(CreateState::parse(state).get("axis")?)
}

pub(super) fn axis_step(axis: Axis, positive: bool) -> Pos {
    let mut step = [0; 3];
    step[axis.index()] = if positive { 1 } else { -1 };
    step
}

fn offset(pos: Pos, step: Pos) -> Pos {
    [0, 1, 2].map(|i| pos[i] + step[i])
}

fn has_item_inventory(id: &str) -> bool {
    matches!(
        id,
        "minecraft:chest"
            | dock::BASE
            | "minecraft:trapped_chest"
            | "minecraft:barrel"
            | "minecraft:hopper"
            | "minecraft:dispenser"
            | "minecraft:dropper"
            | "minecraft:shulker_box"
            | "create:millstone"
            | "create:basin"
            | "create:depot"
    ) || id.ends_with("_shulker_box")
}

pub(super) fn write_stack_count(tag: &mut Compound, count: u32) -> Result<(), Text> {
    let key = if tag.contains_key(&"count".into()) {
        "count"
    } else if tag.contains_key(&"Count".into()) {
        "Count"
    } else {
        return Err(error("cargo"));
    };
    let value = match tag.get(&key.into()) {
        Some(Tag::Byte(_)) if count <= i8::MAX as u32 => Tag::Byte(count as i8),
        Some(Tag::Short(_)) => Tag::Short(i16::try_from(count).map_err(|_| error("cargo"))?),
        Some(Tag::Int(_)) => Tag::Int(i32::try_from(count).map_err(|_| error("cargo"))?),
        Some(Tag::Long(_)) => Tag::Long(i64::from(count)),
        _ => return Err(error("cargo")),
    };
    tag.insert(key.into(), value);
    Ok(())
}

/// Remove at most 16 items from the first occupied slot in a carried inventory.
/// The edit stays in staged cargo until the vessel save succeeds.
fn extract_from_container(
    host: &dyn ServerHost,
    data: &mut Compound,
    from_dock: bool,
) -> Result<Option<ItemStack>, Text> {
    if data.contains_key(&"LootTable".into()) {
        return Ok(None);
    }
    let Some(items) = data.get(&"Items".into()) else {
        return Ok(None);
    };
    let Tag::List(items) = items else {
        return Err(error("cargo"));
    };
    let mut seen = HashSet::new();
    let mut first: Option<(usize, u8, ItemStack)> = None;
    for (index, entry) in items.iter().enumerate() {
        let Tag::Compound(item) = entry else {
            return Err(error("cargo"));
        };
        let slot = sublevel::saved_slot(item).ok_or_else(|| error("cargo"))?;
        if !seen.insert(slot) {
            return Err(error("cargo"));
        }
        if from_dock && slot != 1 {
            continue;
        }
        let stack = sublevel::decode_stack(host, item)?;
        if first
            .as_ref()
            .is_none_or(|(_, first_slot, _)| slot < *first_slot)
        {
            first = Some((index, slot, stack));
        }
    }
    let Some((index, _, stack)) = first else {
        return Ok(None);
    };
    let count = stack.count().min(AUGER_EXTRACT_LIMIT);
    let split = stack.split(count);
    let taken = split.taken.ok_or_else(|| error("cargo"))?;
    let Tag::List(items) = data
        .get_mut(&"Items".into())
        .ok_or_else(|| error("cargo"))?
    else {
        return Err(error("cargo"));
    };
    if let Some(rest) = split.remainder {
        let Tag::Compound(item) = items.get_mut(index).ok_or_else(|| error("cargo"))? else {
            return Err(error("cargo"));
        };
        write_stack_count(item, rest.count())?;
    } else {
        items.remove(index);
        if items.is_empty() {
            data.remove(&"Items".into());
        }
    }
    Ok(Some(taken))
}

pub(super) fn insert_stack(
    host: &dyn ServerHost,
    existing: Option<&ItemStack>,
    incoming: &ItemStack,
) -> Result<(Option<ItemStack>, Option<ItemStack>), Text> {
    let limit = host
        .max_stack_size(incoming.item())
        .ok_or_else(|| error("cargo"))?
        .min(AUGER_SLOT_LIMIT);
    if limit == 0 {
        return Ok((existing.cloned(), Some(incoming.clone())));
    }
    match existing {
        None => {
            let moved = incoming.count().min(limit);
            let (taken, rest) = {
                let split = incoming.clone().split(moved);
                (split.taken, split.remainder)
            };
            Ok((taken, rest))
        }
        Some(existing) if existing.is_stackable_with(incoming) => {
            let room = limit.saturating_sub(existing.count());
            let moved = incoming.count().min(room);
            if moved == 0 {
                return Ok((Some(existing.clone()), Some(incoming.clone())));
            }
            let mut combined = existing.clone();
            combined
                .set_count(existing.count() + moved)
                .map_err(|_| error("cargo"))?;
            let rest = incoming.clone().shrink(moved);
            Ok((Some(combined), rest))
        }
        Some(existing) => Ok((Some(existing.clone()), Some(incoming.clone()))),
    }
}

// Extract before advancing the tracker. Routing uses a common snapshot so that
// an arriving item never takes another step during the same tick.
fn stage_transport(
    host: &dyn ServerHost,
    body: &RigidContraption,
    cargo: &[CargoBlock],
) -> Result<Vec<(usize, CargoBlock)>, Text> {
    if body.blocks.len() != cargo.len() {
        return Err(error("cargo"));
    }
    let mut by_pos = HashMap::with_capacity(body.blocks.len());
    let mut data = HashMap::new();
    let mut nodes = Vec::new();
    for (index, cell) in body.blocks.iter().enumerate() {
        if by_pos.insert(cell.local, index).is_some() {
            return Err(error("cargo"));
        }
        if !is_auger(&cell.id) {
            continue;
        }
        let payload = cargo[index].data()?.unwrap_or_default();
        let axis = state_axis(&cargo[index].state).ok_or_else(|| error("state"))?;
        let speed = body
            .onboard
            .solution
            .speeds
            .get(&cell.local)
            .copied()
            .filter(|speed| speed.is_finite())
            .unwrap_or(0.0);
        nodes.push(TransportNode {
            index,
            axis,
            speed,
            stack: sublevel::read_single(host, &payload)?,
            progress: read_progress(&payload)?,
        });
        data.insert(index, payload);
    }
    let mut candidates = Vec::new();
    let mut next_stacks = HashMap::new();
    for node in &mut nodes {
        let mut stack = node.stack.clone();
        let local = body.blocks[node.index].local;
        if node.speed != 0.0 && stack.is_none() {
            let intake = offset(local, axis_step(node.axis, node.speed < 0.0));
            if let Some(&upstream) = by_pos.get(&intake)
                && has_item_inventory(&body.blocks[upstream].id)
            {
                let container = match data.entry(upstream) {
                    std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                    std::collections::hash_map::Entry::Vacant(e) => {
                        e.insert(cargo[upstream].data()?.unwrap_or_default())
                    }
                };
                stack = extract_from_container(
                    host,
                    container,
                    body.blocks[upstream].id == dock::BASE,
                )?;
            }
            node.progress = 0.0;
        }
        if node.speed == 0.0 || stack.is_none() {
            node.progress = 0.;
        } else {
            node.progress += node.speed.abs() / 2048.0;
            if node.progress >= 1.0 {
                node.progress = 0.;
                let dest = offset(local, axis_step(node.axis, node.speed > 0.0));
                if let Some(&to) = by_pos.get(&dest)
                    && is_auger(&body.blocks[to].id)
                {
                    candidates.push((node.index, to));
                }
            }
        }
        next_stacks.insert(node.index, stack);
    }
    let moving_sources: HashSet<_> = candidates.iter().map(|(from, _)| *from).collect();
    for (from, to) in candidates {
        if moving_sources.contains(&to) {
            continue;
        }
        let Some(source) = next_stacks[&from].as_ref() else {
            continue;
        };
        let (combined, remainder) = insert_stack(host, next_stacks[&to].as_ref(), source)?;
        next_stacks.insert(from, remainder);
        next_stacks.insert(to, combined);
    }
    for node in nodes {
        let payload = data.get_mut(&node.index).ok_or_else(|| error("cargo"))?;
        if next_stacks[&node.index] != node.stack {
            sublevel::write_single(host, payload, next_stacks[&node.index].as_ref())?;
        }
        write_progress(payload, node.progress);
    }
    let mut updates = Vec::new();
    for (i, payload) in data {
        let before = cargo[i].data()?.unwrap_or_default();
        if before == payload {
            continue;
        }
        let mut next = cargo[i].clone();
        next.replace_data(&payload)?;
        if before.get(&"Items".into()) != payload.get(&"Items".into()) {
            next.revision = next.revision.wrapping_add(1);
        }
        updates.push((i, next));
    }
    Ok(updates)
}

/// Commit every changed slot as a unit. Progress alone is saved at the normal
/// world checkpoint, avoiding a full fleet serialization every physics tick.
pub(super) fn tick(host: &dyn ServerHost, vessel_id: u64) -> bool {
    let mut state = lock();
    let Some(vessel) = state.vessels.get_mut(&vessel_id) else {
        return false;
    };
    if !vessel.body.blocks.iter().any(|c| is_auger(&c.id)) {
        return false;
    }
    let Ok(mut changes) = stage_transport(host, &vessel.body, &vessel.cargo) else {
        return false;
    };
    if changes.is_empty() {
        return false;
    }
    let mut moved = false;
    for (index, update) in &mut changes {
        moved |= update.revision != vessel.cargo[*index].revision;
        std::mem::swap(&mut vessel.cargo[*index], update);
    }
    if moved && super::persist(host, &state).is_err() {
        if let Some(vessel) = state.vessels.get_mut(&vessel_id) {
            for (index, old) in changes {
                vessel.cargo[index] = old;
            }
        }
        return false;
    }
    true
}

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
    is_auger(item)
        || portable_engine::handles(item)
        || (sneak && item == "create:wrench" && is_auger(&hit.block_id))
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
    let neighbour = |d| {
        let at = adjacent(pos, d)?;
        let j = v.body.blocks.iter().position(|b| b.local == at)?;
        Some(CreateState::parse(&v.cargo[j].state))
    };
    let local = quat_rotate_inv(v.body.orientation, look);
    let text = if portable_engine::handles(item) {
        let yaw = (-local[0]).atan2(local[2]).to_degrees() as f32;
        let facing = crate::placement::engine_facing(yaw, sneak, neighbour);
        format!("{item}[facing={},lit=false]", facing.name())
    } else {
        let dot = |d: &Dir| v_dot(local, d.normal().map(f64::from));
        let nearest = Dir::ALL
            .into_iter()
            .min_by(|a, b| dot(b).total_cmp(&dot(a)))
            .expect("six directions");
        let axis = placement_axis(preferred_axis(neighbour), face, sneak, nearest.axis());
        format!("{item}[axis={}]", axis.name())
    };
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
    let adding = is_auger(item) || portable_engine::handles(item);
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
        if portable_engine::handles(item) {
            sublevel::project_with_inventory(
                host,
                &mut cell,
                v.cargo.last().expect("just placed"),
            )?;
        }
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
