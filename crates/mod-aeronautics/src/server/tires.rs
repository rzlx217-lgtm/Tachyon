//! Wheel Mount has one player-operated slot. Store it in the native container
//! so a normal removal scatters it once and a transfer carries it as cargo.
use super::*;
pub(super) mod ground_motion;
use aeronautics_physics::{BlockCell, wheels};
use mod_api::{BlockEntityPart, BlockPart, Compound, LevelRef, ModContainer, RandomSource, Tag};

pub(crate) const BLOCK: &str = "offroad:wheel_mount";
struct Mount;

pub(super) fn terrain_friction(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> f64 {
    let Some(state) = level.block_state(host, pos) else {
        return 1.;
    };
    let block = state.block();
    surface_friction(&block.id(host), |tag| {
        host.block_in_tag(block, tag) == Some(true)
    })
}

// Sable 2.0.6 physics_block_properties. Imported packs can extend the tags,
// but native worlds can lack the Sable tag files altogether.
fn surface_friction(id: &str, tagged: impl Fn(&str) -> bool) -> f64 {
    match id {
        "minecraft:grindstone" => 0.05,
        "minecraft:mud" => 0.25,
        _ if tagged("sable:slippery") || tagged("minecraft:ice") => 0.,
        _ if tagged("sable:frictive") => 1.65,
        "minecraft:ice"
        | "minecraft:packed_ice"
        | "minecraft:frosted_ice"
        | "minecraft:blue_ice"
        | "architects_palette:polished_packed_ice"
        | "architects_palette:polished_packed_ice_slab"
        | "architects_palette:polished_packed_ice_stairs"
        | "architects_palette:polished_packed_ice_wall"
        | "architects_palette:chiseled_packed_ice"
        | "architects_palette:packed_ice_pillar" => 0.,
        "minecraft:soul_sand"
        | "minecraft:soul_soil"
        | "minecraft:honey_block"
        | "minecraft:cactus"
        | "create:belt"
        | "architects_palette:tread_plate"
        | "architects_palette:tread_plate_slab"
        | "architects_palette:tread_plate_stairs"
        | "architects_palette:tread_plate_wall" => 1.65,
        _ => 1.,
    }
}

/// The top panel sits three sixteenths behind the centre along the axle.
/// WheelMount's ValueBoxTransform uses a hit radius of a third of its scale.
pub(super) fn panel_hit(pos: Pos, facing: Facing, point: Vec3) -> bool {
    let center = v_add([0.5, 15.5 / 16., 0.5], v_scale(facing.unit(), -3. / 16.));
    v_len(v_sub(v_sub(point, pos.map(f64::from)), center)) < 0.5 / 3.
}

pub(super) fn setting(data: &Compound) -> i32 {
    match data.get(&"ScrollValue".into()) {
        Some(Tag::Int(value)) => (*value).clamp(*wheels::STRENGTH.start(), *wheels::STRENGTH.end()),
        _ => wheels::DEFAULT_STRENGTH,
    }
}

pub(super) fn configure(data: &mut Compound, value: i32) -> bool {
    if !wheels::STRENGTH.contains(&value) || setting(data) == value {
        return false;
    }
    data.insert("ScrollValue".into(), Tag::Int(value));
    true
}

pub(super) fn set_onboard(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    dim: &str,
    id: u64,
    index: usize,
    value: i32,
) {
    if !wheels::STRENGTH.contains(&value) || player.may_build(host) != Some(true) {
        return;
    }
    let Some((eye, _)) = pilot::eye_and_look(host, player) else {
        return;
    };
    let mut next = lock().clone();
    let Some(v) = next.vessels.get_mut(&id).filter(|v| v.dimension == dim) else {
        return;
    };
    let Some(cell) = v.body.blocks.get(index).filter(|cell| cell.id == BLOCK) else {
        return;
    };
    let at = v
        .body
        .local_to_world(cell.local.map(|n| f64::from(n) + 0.5));
    if !(0.0..=10.).contains(&v_len(v_sub(eye, at))) {
        return;
    }
    let Some(cargo) = v.cargo.get_mut(index) else {
        return;
    };
    let Ok(Some(mut data)) = cargo.data() else {
        return;
    };
    if !configure(&mut data, value) || cargo.replace_data(&data).is_err() {
        return;
    }
    cargo.revision += 1;
    v.body.blocks[index].suspension_stiffness = value as f32 / wheels::DEFAULT_STRENGTH as f32;
    let snap = v.snapshot(grabber_of(&next.grabs, id));
    if persist(host, &next).is_err() {
        return;
    }
    *lock() = next;
    broadcast_msg(host, &ServerMsg::Snapshot(snap));
    if let Some(level) = host.level(dim) {
        let _ = level.play_sound(
            host,
            "minecraft:block.lever.click",
            at,
            SoundSource::Blocks,
            0.7,
            1.1,
        );
    }
}

pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    let kind = r.block_entity_type("wheel_mount").blocks(&[BLOCK]).build();
    let key = r.block_key(BLOCK);
    // No faces exposed to hoppers. An arbitrary stack must not enter this slot.
    r.block_container(
        &key,
        ModContainer {
            slots: 1,
            ..Default::default()
        },
    );
    r.block_entity_part(&kind, Mount)
        .expect("native wheel mount");
}

#[mod_api::horizon_part]
impl BlockPart for Mount {}

#[mod_api::horizon_part]
impl BlockEntityPart for Mount {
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
        *event.reply = if ground_motion::tick(
            host,
            event.pos,
            &mut event.entity.nbt,
            mod_create::report_kinetic_node,
        ) {
            host.block_entity_sync(event.pos);
            mod_api::BlockEntityTickReply::Changed
        } else {
            mod_api::BlockEntityTickReply::Unchanged
        };
    }

    fn block_entity_on_load(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::BlockEntityOnLoadEvent,
    ) {
        if let mod_api::HostSide::Server(host) = host {
            loaded(host, event.entity);
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut mod_api::BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(ground_motion::update_tag(&event.entity.nbt))
    }

    fn block_entity_render_bounding_box(
        &self,
        _: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntityRenderBoundingBoxEvent<'_>,
    ) {
        *event.bounds = [-3., -3., -3., 4., 4., 4.];
    }

    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        let Some(Tag::String(id)) = event.entity.nbt.get(&"MountedTire".into()) else {
            return;
        };
        let Some(tire) = TireKind::from_item_id(&id.to_string_lossy()) else {
            return;
        };
        let Ok(id) = mod_api::Identifier::parse(tire.item_id()) else {
            return;
        };
        let Some(key) = host.item_key(&id) else {
            return;
        };
        let Some(text) = host.block_state_string(event.state) else {
            return;
        };
        let (_, facing, _, _) = parse_state_props(&text);
        let yaw = match facing {
            Facing::East => -90.,
            Facing::West => 90.,
            Facing::South => 180.,
            Facing::North => 0.,
            _ => return,
        };
        let u = facing.unit();
        let (steer, spin) = ground_motion::pose(
            &event.entity.nbt,
            event.draw.game_time(),
            event.draw.partial(),
        );
        // Match the vessel renderer: steer about the kingpin, then move
        // the rim another ten sixteenths along the rotated axle.
        event.draw.push();
        event.draw.translate([
            0.5 + 0.75 * u[0] as f32,
            0.5 - tire.suspension_extension(0.),
            0.5 + 0.75 * u[2] as f32,
        ]);
        event.draw.rotate_about([0., 1., 0.], yaw + steer, [0.; 3]);
        event.draw.translate([0., 0., -0.625]);
        event
            .draw
            .rotate_about([0., 0., 1.], spin * (u[0] - u[2]) as f32, [0.; 3]);
        event.draw.rotate_about([1., 0., 0.], 90., [0.; 3]);
        let _ = event.draw.item(
            &ItemStack::of(key),
            mod_api::ItemDisplayContext::None,
            None,
            0,
        );
        event.draw.pop();
    }
}

fn kind(item: &Compound) -> Result<TireKind, Text> {
    let Some(Tag::String(id)) = item.get(&"id".into()) else {
        return Err(error("cargo"));
    };
    TireKind::from_item_id(&id.to_string_lossy()).ok_or_else(|| error("cargo"))
}

fn read(data: &Compound) -> Result<Option<&Compound>, Text> {
    let items = match data.get(&"Items".into()) {
        None => return Ok(None),
        Some(Tag::List(items)) => items,
        _ => return Err(error("cargo")),
    };
    match items.as_slice() {
        [] => Ok(None),
        [Tag::Compound(item)]
            if matches!(item.get(&"Slot".into()), Some(Tag::Byte(0) | Tag::Int(0))) =>
        {
            validate_stack(item)?;
            Ok(Some(item))
        }
        _ => Err(error("cargo")),
    }
}

fn validate_stack(item: &Compound) -> Result<(), Text> {
    kind(item)?;
    if !matches!(
        item.get(&"count".into()),
        None | Some(Tag::Int(1) | Tag::Byte(1))
    ) || !matches!(
        item.get(&"components".into()),
        None | Some(Tag::Compound(_))
    ) {
        return Err(error("cargo"));
    }
    Ok(())
}

// WheelMountBlockEntity writes ItemStack.saveOptional, with an empty
// compound for an empty mount. Only remove a second copy if it agrees
// with the native slot, including all private components.
fn import_current_stack(data: &mut Compound) -> Result<bool, Text> {
    let Some(stack) = data.get(&"CurrentStack".into()) else {
        return Ok(false);
    };
    let Tag::Compound(stack) = stack else {
        return Err(error("cargo"));
    };
    let native = read(data)?;
    if !stack.is_empty() {
        validate_stack(stack)?;
        if !matches!(
            stack.get(&"Slot".into()),
            None | Some(Tag::Byte(0) | Tag::Int(0))
        ) {
            return Err(error("cargo"));
        }
        if let Some(native) = native {
            let without_slot = |item: &Compound| {
                let mut copy = item.clone();
                copy.remove(&"Slot".into());
                copy.remove(&"count".into());
                copy
            };
            if without_slot(native) != without_slot(stack) {
                return Err(error("cargo"));
            }
        } else {
            store(data, Some(stack.clone()));
        }
    }
    data.remove(&"CurrentStack".into());
    Ok(true)
}

// MountedTire is a client hint. Repair it from the actual slot without
// rewriting the stack, its count, or any private item components.
fn sync_model(data: &mut Compound, wheel: Option<TireKind>) -> bool {
    let Some(wheel) = wheel else {
        return data.remove(&"MountedTire".into()).is_some();
    };
    let model = Tag::String(wheel.item_id().into());
    if data.get(&"MountedTire".into()) == Some(&model) {
        return false;
    }
    data.insert("MountedTire".into(), model);
    true
}

pub(super) fn loaded(host: &mut dyn ServerHost, entity: mod_api::BlockEntityRef) {
    if gust::transfer_in_progress() {
        return;
    }
    let (Some(pos), Some(mut data)) = (entity.position(&*host), entity.data(&*host)) else {
        return;
    };
    let Ok(mut changed) = import_current_stack(&mut data) else {
        return;
    };
    let Ok(wheel) = read(&data).and_then(|item| item.map(kind).transpose()) else {
        return;
    };
    changed |= sync_model(&mut data, wheel);
    if changed && entity.replace_data(host, data) == Ok(true) {
        host.block_entity_sync(pos);
    }
}

fn store(data: &mut Compound, item: Option<Compound>) {
    ground_motion::clear(data);
    if let Some(mut item) = item {
        if let Some(id) = item.get(&"id".into()) {
            data.insert("MountedTire".into(), id.clone());
        }
        item.insert("Slot".into(), Tag::Byte(0));
        item.insert("count".into(), Tag::Int(1));
        data.insert("Items".into(), Tag::List(vec![Tag::Compound(item)]));
    } else {
        data.remove(&"Items".into());
        data.remove(&"MountedTire".into());
    }
}

fn legacy(tire: TireKind) -> Compound {
    Compound::from([("id".into(), Tag::String(tire.item_id().into()))])
}

/// Before the one-slot container, landed wheels lived in a position map and
/// airborne wheels only in the body. Never overwrite an existing cargo item.
pub(super) fn restore(cell: &mut BlockCell, cargo: &mut CargoBlock) -> Result<(), Text> {
    if cell.id != BLOCK {
        return Ok(());
    }
    let mut data = cargo.data()?.unwrap_or_default();
    let mut changed = import_current_stack(&mut data)?;
    changed |= ground_motion::clear(&mut data);
    if !data.contains_key(&"ScrollValue".into()) && cell.suspension_stiffness > 0. {
        changed |= configure(&mut data, wheels::strength(cell));
    }
    cell.suspension_stiffness = setting(&data) as f32 / wheels::DEFAULT_STRENGTH as f32;
    if let Some(item) = read(&data)? {
        cell.tire = Some(kind(item)?);
        changed |= sync_model(&mut data, cell.tire);
    } else {
        store(&mut data, cell.tire.map(legacy));
        changed = true;
    }
    if changed {
        cargo.replace_data(&data)?;
    }
    Ok(())
}

fn accessible(facing: Facing, side: Dir) -> bool {
    side == Dir::Down || side.name() == facing.as_str()
}

struct Swap {
    data: Compound,
    tire: Option<TireKind>,
    returned: Option<ItemStack>,
    held: Option<ItemStack>,
    selected: u32,
    creative: bool,
}

impl Swap {
    fn plan(
        host: &dyn ServerHost,
        player: PlayerRef,
        mut data: Compound,
        old: Option<TireKind>,
    ) -> Result<Option<Self>, Text> {
        let selected = player.selected_slot(host).ok_or_else(|| error("write"))? as u32;
        let held = player
            .inventory_slots(host)
            .ok_or_else(|| error("write"))?
            .into_iter()
            .find_map(|(slot, stack)| (slot == selected).then_some(stack));
        let tire = if let Some(stack) = &held {
            let Some(tire) = TireKind::from_item_id(&stack.item().id(host)) else {
                return Ok(None);
            };
            Some(tire)
        } else {
            None
        };
        import_current_stack(&mut data)?;
        let previous = read(&data)?.cloned().or_else(|| old.map(legacy));
        if previous.is_none() && tire.is_none() {
            return Ok(None);
        }
        if player.may_build(host) != Some(true) {
            return Err(error("write"));
        }
        let creative = player
            .has_infinite_materials(host)
            .ok_or_else(|| error("write"))?;
        let returned = previous
            .as_ref()
            .map(|it| ItemStack::from_nbt(host, it).ok_or_else(|| error("cargo")))
            .transpose()?;
        let item = held
            .as_ref()
            .map(|it| it.to_nbt(host).ok_or_else(|| error("cargo")))
            .transpose()?;
        store(&mut data, item);
        Ok(Some(Self {
            data,
            tire,
            returned,
            held,
            selected,
            creative,
        }))
    }

    fn exchange(&self, host: &mut dyn ServerHost, player: PlayerRef) -> Result<(), Text> {
        if let Some(held) = &self.held
            && !self.creative
        {
            player
                .set_inventory_slot(host, self.selected, held.clone().shrink(1))
                .map_err(|_| error("write"))?;
        }
        if let Some(stack) = self.returned.clone() {
            player.give_stack(host, stack).map_err(|_| error("write"))?;
        }
        Ok(())
    }

    fn sound(&self, host: &mut dyn ServerHost, level: LevelRef, at: Vec3) {
        let sound = if self.tire.is_some() {
            "minecraft:entity.item_frame.add_item"
        } else {
            "minecraft:entity.item.pickup"
        };
        let pitch = level.random(host).map_or(1., |mut random| {
            let pitch = 0.8 + random.next_float() * 0.4;
            level.set_random(host, random);
            pitch
        });
        let _ = level.play_sound(host, sound, at, SoundSource::Players, 0.75, pitch);
    }
}

fn finish(host: &mut dyn ServerHost, player: PlayerRef, result: Result<bool, Text>) -> bool {
    match result {
        Ok(consumed) => consumed,
        Err(message) => {
            tell_error(host, player.uuid(), message);
            true
        }
    }
}

pub(super) fn ground(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    pos: Pos,
    face: Pos,
) -> bool {
    let result = (|| {
        let Some(text) = level
            .block_state(host, pos)
            .and_then(|s| host.block_state_string(s))
        else {
            return Ok(false);
        };
        let (name, facing, _, _) = parse_state_props(&text);
        if name != BLOCK || !Dir::from_normal(face).is_some_and(|side| accessible(facing, side)) {
            return Ok(false);
        }
        let dim = player_dim(host, player);
        if host.level(&dim) != Some(level) || !level.is_loaded(host, pos) {
            return Err(error("unloaded"));
        }
        let key = (dim, pos);
        let old = lock().mounted_tires.get(&key).copied();
        let entity = host
            .block_entity(level, pos)
            .ok_or_else(|| error("cargo"))?;
        let data = entity.data(host).ok_or_else(|| error("cargo"))?;
        let Some(swap) = Swap::plan(host, player, data.clone(), old)? else {
            return Ok(false);
        };
        let next = old.map(|_| {
            let mut next = lock().clone();
            next.mounted_tires.remove(&key);
            next
        });
        host.transaction(|host, _| {
            swap.exchange(host, player)?;
            if data != swap.data && entity.replace_data(host, swap.data.clone()) != Ok(true) {
                return Err(error("write"));
            }
            if let Some(next) = &next {
                persist(host, next)?;
            }
            Ok(())
        })?;
        if let Some(next) = next {
            *lock() = next;
        }
        host.block_entity_sync(pos);
        swap.sound(host, level, pos.map(|v| f64::from(v) + 0.5));
        Ok(true)
    })();
    finish(host, player, result)
}

pub(super) fn onboard(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    dim: &str,
    hit: &crate::interact::VesselHit,
) -> bool {
    if hit.block_id != BLOCK {
        return false;
    }
    let result = (|| {
        let id = hit.vessel_id;
        let mut next = lock().clone();
        let v = next
            .vessels
            .get_mut(&id)
            .filter(|v| v.dimension == dim)
            .ok_or_else(|| error("missing"))?;
        let cell = v
            .body
            .blocks
            .get_mut(hit.block_index)
            .filter(|c| c.id == BLOCK && c.local == hit.local)
            .ok_or_else(|| error("missing"))?;
        if !hit
            .hit_face
            .or_else(|| hit.cube_face())
            .is_some_and(|side| accessible(cell.facing, side))
        {
            return Ok(false);
        }
        if player_dim(host, player) != dim {
            return Err(error("write"));
        }
        let cargo = v
            .cargo
            .get_mut(hit.block_index)
            .ok_or_else(|| error("cargo"))?;
        let Some(swap) = Swap::plan(host, player, cargo.data()?.unwrap_or_default(), cell.tire)?
        else {
            return Ok(false);
        };
        cargo.replace_data(&swap.data)?;
        cargo.revision += 1;
        cell.tire = swap.tire;
        v.body.wheel_visuals.retain(|w| w.local != hit.local);
        v.body.wheel_motion.retain(|w| w.local != hit.local);
        v.body.refresh_structure();
        v.hull = None;
        let at = v.body.local_to_world(hit.local.map(|v| f64::from(v) + 0.5));
        let snap = v.snapshot(grabber_of(&next.grabs, id));
        host.transaction(|host, _| {
            swap.exchange(host, player)?;
            persist(host, &next)
        })?;
        *lock() = next;
        broadcast_msg(host, &ServerMsg::Snapshot(snap));
        if let Some(level) = host.level(dim) {
            swap.sound(host, level, at);
        }
        Ok(true)
    })();
    finish(host, player, result)
}

/// Upgrade loaded entries from worlds that predate the block entity. A stale
/// position must never attach a tire to the next block placed there. The map
/// is normally empty and unloaded chunks are never requested by this pass.
pub(super) fn migrate_landed(host: &mut dyn ServerHost, level: LevelRef, dimension: &str) {
    // Cycle pages even when every candidate in a page is in an unloaded
    // chunk. No level callback runs while the server state lock is held.
    const PAGE: usize = 64;
    let tick = level.game_time(host).unwrap_or_default() as usize;
    let mut loaded = {
        let state = lock();
        if !state.loaded || state.mounted_tires.is_empty() {
            return;
        }
        let page = tick % state.mounted_tires.len().div_ceil(PAGE);
        state
            .mounted_tires
            .iter()
            .skip(page * PAGE)
            .take(PAGE)
            .filter_map(|((dim, pos), tire)| (dim == dimension).then_some((*pos, *tire)))
            .collect::<Vec<_>>()
    };
    loaded.retain(|(pos, _)| level.is_loaded(host, *pos));
    if loaded.is_empty() {
        return;
    }
    let mut next = lock().clone();
    let mut updates = Vec::new();
    for (pos, tire) in loaded {
        let Some(text) = level
            .block_state(host, pos)
            .and_then(|s| host.block_state_string(s))
        else {
            continue;
        };
        if text.split('[').next() == Some(BLOCK) {
            let Some(entity) = host.block_entity(level, pos) else {
                continue;
            };
            let Some(mut data) = entity.data(host) else {
                continue;
            };
            let Ok(mut changed) = import_current_stack(&mut data) else {
                continue;
            };
            match read(&data) {
                Ok(None) => {
                    store(&mut data, Some(legacy(tire)));
                    updates.push((pos, entity, data));
                }
                Ok(Some(item)) => {
                    let Ok(wheel) = kind(item) else { continue };
                    changed |= sync_model(&mut data, Some(wheel));
                    if changed {
                        updates.push((pos, entity, data));
                    }
                }
                Err(_) => continue,
            }
        }
        next.mounted_tires.remove(&(dimension.to_owned(), pos));
    }
    if next.mounted_tires.len() == lock().mounted_tires.len() {
        return;
    }
    if host
        .transaction(|host, _| {
            for (_, entity, data) in &updates {
                if entity.replace_data(host, data.clone()) != Ok(true) {
                    return Err(error("write"));
                }
            }
            persist(host, &next)
        })
        .is_ok()
    {
        *lock() = next;
        for (pos, _, _) in updates {
            host.block_entity_sync(pos);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::surface_friction;

    #[test]
    fn wheel_materials_resolve_world_tags_and_bundled_sable_defaults() {
        for (id, expected) in [
            ("minecraft:stone", 1.),
            ("minecraft:blue_ice", 0.),
            ("minecraft:mud", 0.25),
            ("minecraft:grindstone", 0.05),
            ("minecraft:honey_block", 1.65),
            ("create:belt", 1.65),
        ] {
            assert_eq!(surface_friction(id, |_| false), expected, "{id}");
        }
        for (tag, expected) in [
            ("sable:slippery", 0.),
            ("minecraft:ice", 0.),
            ("sable:frictive", 1.65),
        ] {
            assert_eq!(surface_friction("test:road", |t| t == tag), expected);
        }
    }
}
