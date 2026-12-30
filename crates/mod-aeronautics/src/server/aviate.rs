//! Aviate equipment uses the same authoritative cargo on the ground and aboard.
use super::sublevel::number;
use super::*;
use aeronautics_physics::{
    aviate::{self as aircraft, HUB, LARGE_HUB, MOTOR, Rotor},
    mass::Machine,
};
use mod_api::{BlockEntityPart, BlockPart, Compound, LevelRef, ModContainer, Tag};

struct Equipment;
#[mod_api::horizon_part]
impl BlockPart for Equipment {}
#[mod_api::horizon_part]
impl BlockEntityPart for Equipment {
    fn block_entity(
        &self,
        _: mod_api::LevelSide<'_>,
        _: &mut mod_api::BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }
}

pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    let kind = r
        .block_entity_type("aviate_equipment")
        .blocks(&[HUB, LARGE_HUB, MOTOR])
        .build();
    r.block_entity_part(&kind, Equipment)
        .expect("Aviate equipment");
    for id in [HUB, LARGE_HUB] {
        let key = r.block_key(id);
        r.block_container(
            &key,
            ModContainer {
                slots: aircraft::hub_limit(id).unwrap() as _,
                ..Default::default()
            },
        );
    }
}

fn units(item: &Compound) -> Option<u8> {
    let Tag::String(id) = item.get(&"id".into())? else {
        return None;
    };
    let size = match item.get(&"components".into()) {
        None => None,
        Some(Tag::Compound(c)) => c.get(&"create_aviate:blade_size".into()),
        _ => return None,
    };
    let size = match size {
        Some(Tag::String(s)) => s.to_string_lossy(),
        None => "small".into(),
        _ => return None,
    };
    aircraft::blade_units(&id.to_string_lossy(), &size)
}

fn blades(data: &Compound, limit: usize) -> Result<Vec<Compound>, Text> {
    let items = match data.get(&"Items".into()) {
        None => return Ok(vec![]),
        Some(Tag::List(items)) if items.len() <= limit => items,
        _ => return Err(error("cargo")),
    };
    let mut slots = vec![false; limit];
    let mut result = Vec::with_capacity(items.len());
    for entry in items {
        let Tag::Compound(item) = entry else {
            return Err(error("cargo"));
        };
        let slot = number(item, "Slot")
            .and_then(|n| usize::try_from(n).ok())
            .filter(|&n| n < limit)
            .ok_or_else(|| error("cargo"))?;
        if slots[slot]
            || units(item).is_none()
            || !matches!(
                item.get(&"count".into()),
                None | Some(Tag::Int(1) | Tag::Byte(1))
            )
        {
            return Err(error("cargo"));
        }
        slots[slot] = true;
        result.push(item.clone());
    }
    result.sort_by_key(|i| number(i, "Slot"));
    Ok(result)
}

pub(super) fn project(cell: &mut BlockCell, m: &mut Machine, data: &Compound) -> Result<(), Text> {
    if cell.id == MOTOR {
        if let Some(direction) = number(data, "MotorFacing")
            .and_then(|v| usize::try_from(v).ok())
            .and_then(|i| {
                [
                    Facing::Down,
                    Facing::Up,
                    Facing::North,
                    Facing::South,
                    Facing::West,
                    Facing::East,
                ]
                .get(i)
                .copied()
            })
        {
            cell.facing = direction;
        }
        m.motor_curve = Some(aircraft::motor_curve(
            match data.get(&"MotorCurve".into()) {
                Some(Tag::IntArray(v)) => Some(v.as_slice()),
                _ => None,
            },
        ));
    } else if let Some(limit) = aircraft::hub_limit(&cell.id) {
        let mut items = blades(data, limit)?;
        if cell.id == LARGE_HUB
            && number(data, "CounterRotating").unwrap_or_default() != 0
            && let Some(Tag::Compound(front)) = data.get(&"FrontBlades".into())
        {
            items.extend(blades(front, limit)?);
        }
        let pitch = number(data, "ScrollValue").unwrap_or(45);
        m.rotor = Some(Rotor::from_blades(
            &items.iter().filter_map(units).collect::<Vec<_>>(),
            pitch,
        ));
    }
    Ok(())
}

fn handles(id: &str, held: &str, sneaking: bool) -> bool {
    aircraft::hub_limit(id).is_some()
        && (aircraft::blade_units(held, "small").is_some()
            || (held.is_empty() && sneaking)
            || (held == "create:wrench" && !sneaking))
}

// Return the detached stack without discarding the blade's paint or size.
fn edit(
    data: &mut Compound,
    limit: usize,
    held: &str,
    item: Option<Compound>,
) -> Result<Option<Compound>, Text> {
    if held == "create:wrench" {
        let pitch = number(data, "ScrollValue").unwrap_or(45).clamp(-90, 90);
        data.insert(
            "ScrollValue".into(),
            Tag::Int(if pitch >= 90 {
                -90
            } else {
                (pitch + 15).min(90)
            }),
        );
        return Ok(None);
    }
    let mut list = blades(data, limit)?;
    let returned = if let Some(mut stack) = item {
        if list.len() >= limit || units(&stack).is_none() {
            return Err(error("cargo"));
        }
        stack.insert("count".into(), Tag::Int(1));
        list.push(stack);
        None
    } else {
        list.pop().map(|mut stack| {
            stack.remove(&"Slot".into());
            stack
        })
    };
    data.insert("BladeCount".into(), Tag::Int(list.len() as i32));
    let items = list
        .into_iter()
        .enumerate()
        .map(|(i, mut stack)| {
            stack.insert("Slot".into(), Tag::Byte(i as i8));
            Tag::Compound(stack)
        })
        .collect();
    data.insert("Items".into(), Tag::List(items));
    Ok(returned)
}

fn exchange(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    data: &mut Compound,
    id: &str,
    held: &str,
) -> Result<(), Text> {
    if player.may_build(host) != Some(true) {
        return Err(error("write"));
    }
    let selected = player.selected_slot(host).ok_or_else(|| error("write"))? as u32;
    let stack = player
        .inventory_slots(host)
        .ok_or_else(|| error("write"))?
        .into_iter()
        .find_map(|(slot, s)| (slot == selected).then_some(s));
    if stack
        .as_ref()
        .map(|s| s.item().id(host))
        .unwrap_or_default()
        != held
    {
        return Err(error("write"));
    }
    let adding = !held.is_empty() && held != "create:wrench";
    let item = if adding {
        Some(
            stack
                .as_ref()
                .and_then(|s| s.to_nbt(host))
                .ok_or_else(|| error("cargo"))?,
        )
    } else {
        None
    };
    let returned = edit(
        data,
        aircraft::hub_limit(id).ok_or_else(|| error("cargo"))?,
        held,
        item,
    )?;
    if adding
        && !player
            .has_infinite_materials(host)
            .ok_or_else(|| error("write"))?
    {
        player
            .set_inventory_slot(
                host,
                selected,
                stack.ok_or_else(|| error("write"))?.shrink(1),
            )
            .map_err(|_| error("write"))?;
    }
    if let Some(item) = returned {
        let stack = ItemStack::from_nbt(host, &item).ok_or_else(|| error("cargo"))?;
        player.give_stack(host, stack).map_err(|_| error("write"))?;
    }
    Ok(())
}

pub(super) fn ground(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    pos: Pos,
    id: &str,
    held: &str,
    sneaking: bool,
) -> bool {
    if !handles(id, held, sneaking) {
        return false;
    }
    let result = host.transaction(|host, _| {
        let entity = host
            .block_entity(level, pos)
            .ok_or_else(|| error("cargo"))?;
        let mut data = entity.data(host).ok_or_else(|| error("cargo"))?;
        exchange(host, player, &mut data, id, held)?;
        if entity.data(host).as_ref() != Some(&data) && entity.replace_data(host, data) != Ok(true)
        {
            return Err(error("write"));
        }
        Ok(())
    });
    if let Err(msg) = result {
        tell_error(host, player.uuid(), msg)
    } else {
        host.block_entity_sync(pos);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    const BLADE: &str = "create_aviate:cyan_reinforced_propeller_blade";
    fn blade() -> Compound {
        Compound::from([
            ("id".into(), Tag::String(BLADE.into())),
            ("count".into(), Tag::Int(1)),
            (
                "components".into(),
                Tag::Compound(Compound::from([(
                    "create_aviate:blade_size".into(),
                    Tag::String("large".into()),
                )])),
            ),
        ])
    }
    #[test]
    fn mount_limit_size_pitch_and_removal_round_trip() {
        for (id, limit) in [(HUB, 5), (LARGE_HUB, 8)] {
            let mut data = Compound::new();
            for _ in 0..limit {
                assert!(
                    edit(&mut data, limit, BLADE, Some(blade()))
                        .unwrap()
                        .is_none()
                );
            }
            let full = data.clone();
            assert!(edit(&mut data, limit, BLADE, Some(blade())).is_err());
            assert_eq!(data, full);
            let mut cell = BlockCell::new([0; 3], id, Facing::South);
            let mut m = Machine::default();
            project(&mut cell, &mut m, &data).unwrap();
            assert_eq!(m.rotor, Some(Rotor::from_blades(&vec![4; limit], 45)));
            edit(&mut data, limit, "create:wrench", None).unwrap();
            assert_eq!(number(&data, "ScrollValue"), Some(60));
            for _ in 0..limit {
                assert_eq!(edit(&mut data, limit, "", None).unwrap(), Some(blade()));
            }
            assert_eq!(number(&data, "BladeCount"), Some(0));
            project(&mut cell, &mut m, &data).unwrap();
            assert_eq!(m.rotor, Some(Rotor::default()));
        }
    }
    #[test]
    fn invalid_slots_do_not_duplicate_stacks() {
        let mut item = blade();
        item.insert("Slot".into(), Tag::Byte(0));
        let mut data = Compound::from([("Items".into(), Tag::List(vec![Tag::Compound(item); 2]))]);
        let before = data.clone();
        assert!(edit(&mut data, 5, "", None).is_err());
        assert_eq!(data, before);
    }
    #[test]
    fn motor_preserves_facing_and_sanitizes_saved_rpm() {
        let data = Compound::from([
            ("MotorFacing".into(), Tag::Byte(4)),
            ("MotorCurve".into(), Tag::IntArray(vec![-1, 200, 16])),
        ]);
        let mut cell = BlockCell::new([0; 3], MOTOR, Facing::Up);
        let mut m = Machine::default();
        project(&mut cell, &mut m, &data).unwrap();
        assert_eq!(cell.facing, Facing::West);
        assert_eq!(&m.motor_curve.unwrap()[..4], &[0, 128, 16, 0]);
    }
}

pub(super) fn onboard(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    dim: &str,
    hit: &crate::interact::VesselHit,
    held: &str,
    sneaking: bool,
) -> bool {
    if !handles(&hit.block_id, held, sneaking) {
        return false;
    }
    let mut next = lock().clone();
    let result = host.transaction(|host, _| {
        let v = next
            .vessels
            .get_mut(&hit.vessel_id)
            .filter(|v| v.dimension == dim)
            .ok_or_else(|| error("missing"))?;
        let cell = v
            .body
            .blocks
            .get_mut(hit.block_index)
            .filter(|b| b.id == hit.block_id && b.local == hit.local)
            .ok_or_else(|| error("missing"))?;
        let cargo = v
            .cargo
            .get_mut(hit.block_index)
            .ok_or_else(|| error("cargo"))?;
        let mut data = cargo.data()?.unwrap_or_default();
        exchange(host, player, &mut data, &cell.id, held)?;
        cargo.replace_data(&data)?;
        cargo.revision += 1;
        sublevel::project(cell, cargo)?;
        v.body.refresh_structure();
        v.hull = None;
        let snap = v.snapshot(grabber_of(&next.grabs, hit.vessel_id));
        persist(host, &next)?;
        Ok(snap)
    });
    match result {
        Ok(snap) => {
            *lock() = next;
            broadcast_msg(host, &ServerMsg::Snapshot(snap));
        }
        Err(msg) => tell_error(host, player.uuid(), msg),
    }
    true
}
