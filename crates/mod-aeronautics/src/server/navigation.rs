//! Navigation Table. One native container slot travels with the vessel as `Items`.
//! Only the table owns the recovery compass association, never the returned stack.
use super::*;
use aeronautics_physics::{
    mass::Machine,
    math::{IDENTITY_QUAT, quat_rotate_inv, v_dot},
};
use mod_api::{Compound, LevelRef, RandomSource, Tag};

pub(crate) const BLOCK: &str = "simulated:navigation_table";
const OWNER: &str = "CompassPlacer";
const DEATH: &str = "LastPlayerDeathLocation";
const POWER: &str = "NavPower";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Compass,
    Recovery,
    Map,
    Magnet,
}

fn components(item: &Compound) -> Option<&Compound> {
    match item.get(&"components".into())? {
        Tag::Compound(patch) => Some(patch),
        _ => None,
    }
}

fn string(tag: &Compound, key: &str) -> Option<String> {
    match tag.get(&key.into())? {
        Tag::String(text) => Some(text.to_string_lossy()),
        _ => None,
    }
}

fn kind(item: &Compound) -> Option<Target> {
    let id = string(item, "id")?;
    if item.contains_key(&"components".into()) {
        let patch = components(item)?;
        if patch.contains_key(&"!simulated:target".into()) {
            return None;
        }
        if patch.contains_key(&"simulated:target".into()) {
            return match string(patch, "simulated:target")?.as_str() {
                "simulated:compass" => Some(Target::Compass),
                "simulated:recovery_compass" => Some(Target::Recovery),
                "simulated:map" => Some(Target::Map),
                "simulated:magnet" => Some(Target::Magnet),
                _ => None,
            };
        }
    }
    // These four default components are not part of the vanilla item report.
    match id.as_str() {
        "minecraft:compass" => Some(Target::Compass),
        "minecraft:recovery_compass" => Some(Target::Recovery),
        "minecraft:filled_map" => Some(Target::Map),
        "simulated:redstone_magnet" => Some(Target::Magnet),
        _ => None,
    }
}

fn center(pos: Pos) -> Vec3 {
    pos.map(|x| f64::from(x) + 0.5)
}

fn coordinate(data: &Compound, key: &str) -> Option<f64> {
    let value = match data.get(&key.into())? {
        Tag::Double(bits) => f64::from_bits(*bits),
        Tag::Float(bits) => f64::from(f32::from_bits(*bits)),
        Tag::Int(v) => f64::from(*v),
        _ => return None,
    };
    value.is_finite().then_some(value)
}

fn nearest_marker(item: &Compound, origin: Vec3) -> Option<Vec3> {
    let patch = components(item)?;
    let Tag::Int(_) = patch.get(&"minecraft:map_id".into())? else {
        return None;
    };
    let Tag::Compound(entries) = patch.get(&"minecraft:map_decorations".into())? else {
        return None;
    };
    let mut nearest = None;
    let mut best = f64::INFINITY;
    // Default simulated:nav_table_findable set. The map API does not expose
    // saved banners, so inspect only the map stack's own decoration component.
    for entry in entries.values() {
        let Tag::Compound(marker) = entry else {
            continue;
        };
        let Some(id) = string(marker, "type") else {
            continue;
        };
        if !matches!(
            id.strip_prefix("minecraft:").unwrap_or(&id),
            "village_desert"
                | "village_plains"
                | "village_savanna"
                | "village_snowy"
                | "village_taiga"
                | "jungle_temple"
                | "swamp_hut"
                | "trial_chambers"
                | "mansion"
                | "monument"
                | "red_x"
        ) {
            continue;
        }
        let (Some(x), Some(z)) = (coordinate(marker, "x"), coordinate(marker, "z")) else {
            continue;
        };
        let distance = (x - origin[0]).powi(2) + (z - origin[2]).powi(2);
        if distance < best {
            best = distance;
            nearest = Some([x, origin[1], z]);
        }
    }
    nearest
}

fn set(data: &mut Compound, key: &str, value: Option<Tag>) -> bool {
    if data.get(&key.into()) == value.as_ref() {
        return false;
    }
    if let Some(value) = value {
        data.insert(key.into(), value);
    } else {
        data.remove(&key.into());
    }
    true
}

fn death_tag(host: &dyn ServerHost, player: PlayerRef) -> Option<Tag> {
    let location = player.last_death_location(host)?;
    let pos = location.pos();
    Some(Tag::Compound(Compound::from([
        (
            "dimension".into(),
            Tag::String(location.dimension().to_string().as_str().into()),
        ),
        ("pos".into(), Tag::IntArray(vec![pos.x, pos.y, pos.z])),
    ])))
}

fn cached_death(data: &Compound, dim: &str) -> Option<Vec3> {
    let Tag::Compound(location) = data.get(&DEATH.into())? else {
        return None;
    };
    if string(location, "dimension")? != dim {
        return None;
    }
    let Tag::IntArray(pos) = location.get(&"pos".into())? else {
        return None;
    };
    Some(center(pos.as_slice().try_into().ok()?))
}

fn target(
    host: &dyn ServerHost,
    level: LevelRef,
    data: &mut Compound,
    item: &Compound,
    origin: Vec3,
    changed: &mut bool,
) -> Option<Vec3> {
    match kind(item)? {
        Target::Compass => Some(center(level.respawn_data(host)?.pos)),
        Target::Magnet => Some(v_add(origin, [0., 0., -10.])),
        Target::Map => nearest_marker(item, origin),
        Target::Recovery => {
            let uuid = string(data, OWNER)?.parse::<u128>().ok()?;
            if let Some(player) = host.player(uuid).filter(|p| p.level(host) == Some(level)) {
                *changed |= set(data, DEATH, death_tag(host, player));
            }
            cached_death(data, &level.dimension().id(host)?)
        }
    }
}

/// Inverse of the face rotation, mapping the pointer to the table's local XZ plane.
fn angle(face: Dir, [x, y, z]: Vec3) -> f32 {
    let (a, b) = match face {
        Dir::Up => (x, z),
        Dir::Down => (x, -z),
        Dir::South => (x, -y),
        Dir::North => (-x, -y),
        Dir::East => (-z, -y),
        Dir::West => (z, -y),
    };
    if a == 0. && b == 0. {
        0.
    } else {
        (b.atan2(a) as f32).to_degrees().rem_euclid(360.)
    }
}

fn strengths(face: Dir, delta: Vec3) -> [u8; 6] {
    let normal = face.normal().map(f64::from);
    let plane = v_sub(delta, v_scale(normal, v_dot(delta, normal)));
    let distance = v_len(plane);
    if !distance.is_finite() || distance < 2. - 1e-4 {
        return [0; 6];
    }
    Dir::ALL.map(|side| {
        // Our side points at the receiving neighbour. Vanilla's query points
        // back to the emitter, accounting for the sign in the reference.
        let dot = v_dot(plane, side.normal().map(f64::from)) / distance;
        (dot.clamp(0., 1.).asin() / std::f64::consts::PI * 30. + 0.5) as u8
    })
}

pub(crate) fn signal(data: &Compound, side: Dir) -> u8 {
    match data.get(&POWER.into()) {
        Some(Tag::IntArray(v)) if v.len() == 6 => v[side as usize].clamp(0, 15) as u8,
        _ => 0,
    }
}

pub(super) fn project(machine: &mut Machine, data: &Compound) {
    machine.face_power = Some(Dir::ALL.map(|side| signal(data, side)));
}

fn measure(
    data: &mut Compound,
    origin: Vec3,
    orientation: Quat,
    face: Dir,
    target: Option<Vec3>,
) -> bool {
    let target = target.filter(|p| p.iter().all(|x| x.is_finite()));
    let local = target.map(|p| quat_rotate_inv(orientation, v_sub(p, origin)));
    let mut changed = set(
        data,
        "CurrentTarget",
        target.map(|p| Tag::List(p.into_iter().map(|x| Tag::Double(x.to_bits())).collect())),
    );
    changed |= set(
        data,
        "RelativeAngle",
        local.map(|v| Tag::Float(angle(face, v).to_bits())),
    );
    changed |= set(
        data,
        POWER,
        local.map(|v| Tag::IntArray(strengths(face, v).map(i32::from).to_vec())),
    );
    changed
}

fn update(
    host: &dyn ServerHost,
    level: LevelRef,
    data: &mut Compound,
    origin: Vec3,
    orientation: Quat,
    face: Dir,
    item: Option<&Compound>,
) -> bool {
    let mut changed = false;
    let point = item.and_then(|item| target(host, level, data, item, origin, &mut changed));
    changed | measure(data, origin, orientation, face, point)
}

/// Native ticking checks out the slot separately from the saved compound.
pub(crate) fn tick(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: Dir,
    data: &mut Compound,
    stack: Option<&ItemStack>,
) -> bool {
    let item = stack.and_then(|s| s.to_nbt(host));
    update(
        host,
        level,
        data,
        center(pos),
        IDENTITY_QUAT,
        face,
        item.as_ref(),
    )
}

fn slot(data: &Compound) -> Result<Option<&Compound>, Text> {
    match data.get(&"Items".into()) {
        None => Ok(None),
        Some(Tag::List(entries)) => match entries.as_slice() {
            [] => Ok(None),
            [Tag::Compound(item)]
                if matches!(item.get(&"Slot".into()), Some(Tag::Byte(0) | Tag::Int(0)))
                    && matches!(
                        item.get(&"count".into()),
                        None | Some(Tag::Byte(1) | Tag::Int(1))
                    )
                    && matches!(item.get(&"id".into()), Some(Tag::String(_))) =>
            {
                Ok(Some(item))
            }
            _ => Err(error("cargo")),
        },
        _ => Err(error("cargo")),
    }
}

pub(super) fn sample(
    host: &dyn ServerHost,
    dimension: &str,
    body: &RigidContraption,
    index: usize,
    mut cargo: CargoBlock,
) -> Result<Option<CargoBlock>, Text> {
    let Some(level) = host.level(dimension) else {
        return Ok(None);
    };
    let cell = &body.blocks[index];
    let origin = body.local_to_world(center(cell.local));
    let face = Dir::from_name(cell.facing.as_str()).ok_or_else(|| error("state"))?;
    let mut data = cargo.data()?.unwrap_or_default();
    let item = slot(&data)?.cloned();
    if !update(
        host,
        level,
        &mut data,
        origin,
        body.orientation,
        face,
        item.as_ref(),
    ) {
        return Ok(None);
    }
    cargo.replace_data(&data)?;
    cargo.revision += 1;
    Ok(Some(cargo))
}

fn refresh(
    host: &dyn ServerHost,
    dimension: &str,
    v: &mut ActiveVessel,
    i: usize,
) -> Result<bool, Text> {
    let updated = sample(host, dimension, &v.body, i, v.cargo[i].clone())?;
    let changed = updated.is_some();
    if let Some(cargo) = updated {
        v.cargo[i] = cargo;
    }
    sublevel::project(&mut v.body.blocks[i], &v.cargo[i])?;
    Ok(changed)
}

fn store(data: &mut Compound, incoming: Option<Compound>, owner: u128, death: Option<Tag>) {
    let recovery = incoming.as_ref().and_then(kind) == Some(Target::Recovery);
    set(
        data,
        OWNER,
        recovery.then(|| Tag::String(owner.to_string().as_str().into())),
    );
    set(data, DEATH, if recovery { death } else { None });
    let entry = incoming.map(|mut item| {
        item.insert("Slot".into(), Tag::Byte(0));
        item.insert("count".into(), Tag::Int(1));
        Tag::List(vec![Tag::Compound(item)])
    });
    set(data, "Items", entry);
    // A stale reading must not survive extraction followed immediately by assembly.
    for key in ["CurrentTarget", "RelativeAngle", POWER] {
        data.remove(&key.into());
    }
}

struct Exchange {
    data: Compound,
    taken: Option<(u32, ItemStack)>,
    returned: Option<ItemStack>,
    inserting: bool,
}

impl Exchange {
    fn plan(
        host: &dyn ServerHost,
        player: PlayerRef,
        hand: Hand,
        mut data: Compound,
    ) -> Result<Option<Self>, Text> {
        let selected = match hand {
            Hand::Main => player.selected_slot(host).ok_or_else(|| error("write"))? as u32,
            Hand::Off => 40,
        };
        let held = player
            .inventory_slots(host)
            .ok_or_else(|| error("write"))?
            .into_iter()
            .find_map(|(slot, stack)| (slot == selected).then_some(stack));
        let incoming = held
            .as_ref()
            .map(|stack| stack.to_nbt(host).ok_or_else(|| error("cargo")))
            .transpose()?;
        let target = incoming.as_ref().and_then(kind);
        if incoming.is_some() && target.is_none() {
            return Ok(None);
        }
        if player.may_build(host) != Some(true) {
            return Err(error("write"));
        }
        let returned = slot(&data)?
            .map(|item| ItemStack::from_nbt(host, item).ok_or_else(|| error("cargo")))
            .transpose()?;
        let taken = if held.is_some()
            && !player
                .has_infinite_materials(host)
                .ok_or_else(|| error("write"))?
        {
            held.map(|stack| (selected, stack))
        } else {
            None
        };
        let death = if target == Some(Target::Recovery) {
            death_tag(host, player)
        } else {
            None
        };
        store(&mut data, incoming, player.uuid(), death);
        Ok(Some(Self {
            data,
            taken,
            returned,
            inserting: target.is_some(),
        }))
    }

    fn apply(&self, host: &mut dyn ServerHost, player: PlayerRef) -> Result<(), Text> {
        if let Some((index, held)) = &self.taken {
            player
                .set_inventory_slot(host, *index, held.clone().shrink(1))
                .map_err(|_| error("write"))?;
        }
        if let Some(previous) = self.returned.clone() {
            player
                .give_stack(host, previous)
                .map_err(|_| error("write"))?;
        }
        Ok(())
    }

    fn sound(&self, host: &mut dyn ServerHost, level: LevelRef, at: Vec3) {
        let sound = if self.inserting {
            "minecraft:entity.item_frame.add_item"
        } else {
            "minecraft:entity.item.pickup"
        };
        let pitch = level
            .with_random(host, |random| 0.8 + random.next_float() * 0.4)
            .unwrap_or(1.);
        let _ = level.play_sound(host, sound, at, SoundSource::Players, 0.75, pitch);
    }
}

fn finish(host: &mut dyn ServerHost, player: PlayerRef, result: Result<bool, Text>) -> bool {
    result.unwrap_or_else(|message| {
        tell_error(host, player.uuid(), message);
        true
    })
}

pub(crate) fn ground(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    pos: Pos,
    hand: Hand,
) -> bool {
    let result = (|| {
        if host.level(&player_dim(host, player)) != Some(level) || !level.is_loaded(host, pos) {
            return Ok(false);
        }
        let Some(text) = level
            .block_state(host, pos)
            .and_then(|s| host.block_state_string(s))
        else {
            return Ok(false);
        };
        if text.split('[').next() != Some(BLOCK) {
            return Ok(false);
        }
        let entity = host
            .block_entity(level, pos)
            .ok_or_else(|| error("cargo"))?;
        let mut previous = entity.data(host).ok_or_else(|| error("cargo"))?;
        let current = entity.item_slot(host, 0).map_err(|_| error("cargo"))?;
        if let Some(stack) = current.as_ref() {
            let mut item = stack.to_nbt(host).ok_or_else(|| error("cargo"))?;
            item.insert("Slot".into(), Tag::Byte(0));
            previous.insert("Items".into(), Tag::List(vec![Tag::Compound(item)]));
        } else {
            previous.remove(&"Items".into());
        }
        let Some(exchange) = Exchange::plan(host, player, hand, previous.clone())? else {
            return Ok(false);
        };
        if !exchange.inserting && exchange.returned.is_none() {
            return Ok(true);
        }
        let next_item = slot(&exchange.data)?
            .map(|item| ItemStack::from_nbt(host, item).ok_or_else(|| error("cargo")))
            .transpose()?;
        host.transaction(|host, tx| {
            exchange.apply(host, player)?;
            if entity
                .set_item_slot(host, tx, 0, next_item.clone())
                .is_err()
            {
                return Err(error("write"));
            }
            if previous != exchange.data
                && entity.replace_data(host, exchange.data.clone()) != Ok(true)
            {
                return Err(error("write"));
            }
            Ok(())
        })?;
        super::sensors::publish(host, level, pos, &exchange.data);
        host.block_entity_sync(pos);
        exchange.sound(host, level, center(pos));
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
        if player_dim(host, player) != dim {
            return Err(error("write"));
        }
        let level = host.level(dim).ok_or_else(|| error("unloaded"))?;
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
            .get(hit.block_index)
            .filter(|b| b.id == BLOCK && b.local == hit.local)
            .ok_or_else(|| error("missing"))?;
        let at = v.body.local_to_world(center(cell.local));
        let cargo = v
            .cargo
            .get_mut(hit.block_index)
            .ok_or_else(|| error("cargo"))?;
        let Some(exchange) =
            Exchange::plan(host, player, Hand::Main, cargo.data()?.unwrap_or_default())?
        else {
            return Ok(false);
        };
        if !exchange.inserting && exchange.returned.is_none() {
            return Ok(true);
        }
        cargo.replace_data(&exchange.data)?;
        cargo.revision += 1;
        refresh(host, dim, v, hit.block_index)?;
        let snap = v.snapshot(grabber_of(&next.grabs, id));
        host.transaction(|host, _| {
            exchange.apply(host, player)?;
            persist(host, &next)
        })?;
        *lock() = next;
        broadcast_msg(host, &ServerMsg::Snapshot(snap));
        exchange.sound(host, level, at);
        Ok(true)
    })();
    finish(host, player, result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aeronautics_physics::{BlockCell, math::quat_from_euler};
    use mod_api::testing::FakeHost;

    fn stack(id: &str, components: Compound) -> Compound {
        Compound::from([
            ("id".into(), Tag::String(id.into())),
            ("count".into(), Tag::Int(3)),
            ("components".into(), Tag::Compound(components)),
        ])
    }

    #[test]
    fn output_uses_projected_distance_and_bearing_for_each_mount() {
        for face in Dir::ALL {
            for side in Dir::ALL {
                let vector = v_scale(side.normal().map(f64::from), 2.);
                let result = strengths(face, vector);
                if face.axis() == side.axis() {
                    assert_eq!(result, [0; 6]);
                } else {
                    assert_eq!(result[side as usize], 15);
                    assert_eq!(result[side.opposite() as usize], 0);
                }
            }
        }
        assert_eq!(strengths(Dir::Up, [1.9998, 800., 0.]), [0; 6]);
        assert_eq!(strengths(Dir::Up, [1.99995, 800., 0.]), [0, 0, 0, 0, 0, 15]);
        assert_eq!(strengths(Dir::Up, [3., 50., -4.]), [0, 0, 9, 0, 0, 6]);
        assert_eq!(
            strengths(Dir::North, [-300., 400., 99.]),
            [0, 9, 0, 0, 6, 0]
        );
        assert_eq!(strengths(Dir::Down, [f64::NAN, 0., 0.]), [0; 6]);
    }

    #[test]
    fn relative_angle_handles_inverted_tables_and_invalid_targets_clear_power() {
        assert_eq!(angle(Dir::Up, [0., 9., -1.]), 270.);
        assert_eq!(angle(Dir::Down, [0., 9., -1.]), 90.);
        assert_eq!(angle(Dir::North, [1., 0., 30.]), 180.);
        assert_eq!(angle(Dir::East, [0., 1., 0.]), 270.);
        let mut data = Compound::new();
        let destination = Some([0., 0., -10.]);
        assert!(measure(
            &mut data,
            [0.; 3],
            IDENTITY_QUAT,
            Dir::Up,
            destination
        ));
        assert_eq!(signal(&data, Dir::North), 15);
        assert_eq!(
            data.get(&"RelativeAngle".into()),
            Some(&Tag::Float(270f32.to_bits()))
        );
        assert!(!measure(
            &mut data,
            [0.; 3],
            IDENTITY_QUAT,
            Dir::Up,
            destination
        ));
        assert!(measure(
            &mut data,
            [0.; 3],
            IDENTITY_QUAT,
            Dir::Up,
            Some([f64::INFINITY; 3])
        ));
        assert_eq!(signal(&data, Dir::North), 0);
        assert!(data.is_empty());
        assert!(!measure(&mut data, [0.; 3], IDENTITY_QUAT, Dir::Up, None));
    }

    #[test]
    fn component_override_and_explicit_removal_take_precedence_over_defaults() {
        for (id, expected) in [
            ("minecraft:compass", Some(Target::Compass)),
            ("minecraft:recovery_compass", Some(Target::Recovery)),
            ("minecraft:filled_map", Some(Target::Map)),
            ("simulated:redstone_magnet", Some(Target::Magnet)),
            ("minecraft:map", None),
            ("minecraft:stick", None),
        ] {
            assert_eq!(kind(&stack(id, Compound::new())), expected);
        }
        let mut patch = Compound::from([(
            "simulated:target".into(),
            Tag::String("simulated:magnet".into()),
        )]);
        assert_eq!(
            kind(&stack("minecraft:stick", patch.clone())),
            Some(Target::Magnet)
        );
        patch.insert("!simulated:target".into(), Tag::Compound(Compound::new()));
        assert_eq!(kind(&stack("minecraft:compass", patch)), None);
        let corrupt = Compound::from([("simulated:target".into(), Tag::Int(0))]);
        assert_eq!(kind(&stack("minecraft:compass", corrupt)), None);
    }

    #[test]
    fn map_needs_an_id_and_chooses_nearest_findable_marker_in_the_tables_plane() {
        let marker = |kind: &str, x: f64, z: f64| {
            Tag::Compound(Compound::from([
                ("type".into(), Tag::String(kind.into())),
                ("x".into(), Tag::Double(x.to_bits())),
                ("z".into(), Tag::Double(z.to_bits())),
            ]))
        };
        let mut components = Compound::from([(
            "minecraft:map_decorations".into(),
            Tag::Compound(Compound::from([
                ("a".into(), marker("minecraft:mansion", 31., 20.)),
                ("b".into(), marker("red_x", 13.5, 22.)),
                ("c".into(), marker("minecraft:player", 10.2, 20.)),
                ("d".into(), marker("foreign:mansion", 11., 20.)),
                ("e".into(), marker("monument", f64::NAN, 20.)),
            ])),
        )]);
        let origin = [10., 65.5, 20.];
        assert_eq!(
            nearest_marker(&stack("minecraft:filled_map", components.clone()), origin),
            None
        );
        components.insert("minecraft:map_id".into(), Tag::Int(7));
        assert_eq!(
            nearest_marker(&stack("minecraft:filled_map", components), origin),
            Some([13.5, 65.5, 22.])
        );
    }

    #[test]
    fn one_slot_preserves_item_components_and_keeps_private_death_data_in_the_table() {
        let patch = Compound::from([("minecraft:custom_name".into(), Tag::String("Home".into()))]);
        let item = stack("minecraft:recovery_compass", patch.clone());
        let death = Tag::Compound(Compound::from([
            (
                "dimension".into(),
                Tag::String("minecraft:overworld".into()),
            ),
            ("pos".into(), Tag::IntArray(vec![1, 13, 21])),
        ]));
        let mut data = Compound::from([("Extra".into(), Tag::Int(90))]);
        store(&mut data, Some(item), u128::MAX, Some(death));
        let saved = slot(&data).unwrap().unwrap();
        assert_eq!(saved.get(&"count".into()), Some(&Tag::Int(1)));
        assert_eq!(components(saved), Some(&patch));
        assert_eq!(string(&data, OWNER).unwrap(), u128::MAX.to_string());
        assert_eq!(
            cached_death(&data, "minecraft:overworld"),
            Some([1.5, 13.5, 21.5])
        );
        assert_eq!(cached_death(&data, "minecraft:the_end"), None);
        let mut bad = saved.clone();
        bad.insert("count".into(), Tag::Int(2));
        let mut corrupt = data.clone();
        corrupt.insert("Items".into(), Tag::List(vec![Tag::Compound(bad)]));
        assert!(slot(&corrupt).is_err());
        store(&mut data, None, 5, None);
        assert_eq!(data, Compound::from([("Extra".into(), Tag::Int(90))]));
    }

    #[test]
    fn vessel_magnet_points_world_north_after_yaw_and_reloads_from_cargo() {
        let host = FakeHost::new();
        let body = RigidContraption::from_blocks(
            42,
            [8., 64., 9.],
            vec![BlockCell::new([3, 0, 1], BLOCK, Facing::Up)],
        );
        let mut v: ActiveVessel = serde_json::from_value(serde_json::json!({
            "dimension": "minecraft:overworld", "body": body,
            "cargo": [{ "state": "simulated:navigation_table[facing=up]", "nbt": null }], "glue": []
        }))
        .unwrap();
        let mut data = Compound::new();
        store(
            &mut data,
            Some(stack("simulated:redstone_magnet", Compound::new())),
            1,
            None,
        );
        v.cargo[0].replace_data(&data).unwrap();
        assert!(refresh(&host, "minecraft:overworld", &mut v, 0).unwrap());
        assert_eq!(
            v.body.blocks[0].machine.as_ref().unwrap().face_power,
            Some([0, 0, 15, 0, 0, 0])
        );
        assert!(!refresh(&host, "minecraft:overworld", &mut v, 0).unwrap());
        v.body.orientation = quat_from_euler(std::f64::consts::FRAC_PI_2, 0., 0.);
        assert!(refresh(&host, "minecraft:overworld", &mut v, 0).unwrap());
        let reloaded: ActiveVessel =
            serde_json::from_slice(&serde_json::to_vec(&v).unwrap()).unwrap();
        let saved = reloaded.cargo[0].data().unwrap().unwrap();
        let mut machine = Machine::default();
        project(&mut machine, &saved);
        assert_eq!(machine.face_power, Some([0, 0, 0, 0, 0, 15]));
        assert_eq!(kind(slot(&saved).unwrap().unwrap()), Some(Target::Magnet));
    }
}
