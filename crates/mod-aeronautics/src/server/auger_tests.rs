use super::*;
use crate::interact::{VesselHit, raycast_vessel_blocks};
use aeronautics_physics::math::quat_rotate;

const ROOT: Pos = [10, 65, 10];

pub(super) fn aim(id: u64, origin: Vec3, direction: Vec3) -> (VesselHit, Vec3, Vec3) {
    let s = lock();
    let body = &s.vessels[&id].body;
    let eye = body.local_to_world(origin);
    let look = quat_rotate(body.orientation, direction);
    let hit = raycast_vessel_blocks(&[(id, body)], eye, look, 4.5).unwrap();
    (hit, eye, look)
}

#[test]
fn a_banked_run_updates_both_caps_and_rolls_back_inventory_for_failed_edits() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let p = api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    for (item, key, start) in [
        ("simulated:auger_shaft", 11, 119),
        ("simulated:auger_cog", 12, 123),
    ] {
        let mut w = World {
            online: vec![p],
            held: ItemStack::new(api::__private::parts_installation::item_key(key), 2),
            ..Default::default()
        };
        w.blocks.insert(ROOT, state(start));
        w.contents.insert(ROOT, Compound::new());
        load(&w);
        let (id, _) = assemble_at(&mut w, DIM, ROOT, None).unwrap();
        let origin = {
            let mut s = lock();
            let body = &mut s.vessels.get_mut(&id).unwrap().body;
            body.orientation = aeronautics_physics::quat_from_euler(0.3, 1.2, -0.5);
            body.local_to_world([0.; 3])
        };
        let put = |w: &mut World| {
            let (hit, eye, look) = aim(id, [4., 0.5, 0.5], [-1., 0., 0.]);
            auger::onboard(w, p, DIM, &hit, item, eye, look)
        };
        let original = w.file.borrow().clone();
        w.refuse_save = true;
        assert!(put(&mut w).is_err());
        assert_eq!(w.held.as_ref().unwrap().count(), 2);
        assert_eq!(*w.file.borrow(), original);
        w.refuse_save = false;
        w.clip = Some([9, 65, 10]);
        assert!(put(&mut w).is_err());
        w.clip = None;
        w.deny_build = true;
        assert!(put(&mut w).is_err());
        w.deny_build = false;
        put(&mut w).unwrap();
        assert_eq!(w.held.as_ref().unwrap().count(), 1);
        assert_eq!(
            lock().vessels[&id].cargo[1].data().unwrap(),
            Some(Compound::new())
        );
        w.clock = Some(12);
        lock().last_auger_edit.insert(p.uuid(), 12);
        assert!(try_interact_vessel(&mut w, p.uuid(), None, item));
        assert_eq!(w.held.as_ref().unwrap().count(), 1);
        w.clock = Some(12);
        put(&mut w).unwrap();
        assert!(w.held.is_none());
        load(&w);
        {
            let s = lock();
            let v = &s.vessels[&id];
            assert!(v_len(v_sub(origin, v.body.local_to_world([0.; 3]))) < 1e-8);
            let snap = v.snapshot(None);
            for (i, offset) in [1, 3, 2].into_iter().enumerate() {
                let expected = STATES[start as usize + offset];
                assert_eq!(v.cargo[i].state, expected);
                assert_eq!(v.body.blocks[i].local, [i as i32, 0, 0]);
                assert_eq!(snap.blocks[i].state.as_deref(), Some(expected));
                assert_eq!(
                    v.body.blocks[i].shape,
                    crate::shapes::block_boxes(item, expected, true)
                );
            }
        }
        let (hit, eye, look) = aim(id, [1.5, 3., 0.5], [0., -1., 0.]);
        assert_eq!(hit.block_index, 1);
        let remove = |w: &mut World| auger::onboard(w, p, DIM, &hit, "create:wrench", eye, look);
        w.held = ItemStack::new(api::__private::parts_installation::item_key(6), 1);
        assert!(remove(&mut w).is_err());
        w.sneaking = true;
        w.refuse_save = true;
        assert!(remove(&mut w).is_err());
        assert!(w.returned.is_empty());
        assert_eq!(lock().vessels[&id].cargo.len(), 3);
        w.refuse_save = false;
        remove(&mut w).unwrap();
        assert!(remove(&mut w).is_err());
        w.clock = Some(12);
        lock().last_auger_edit.insert(p.uuid(), 12);
        assert!(try_interact_vessel(&mut w, p.uuid(), None, "create:wrench"));
        // The guard is one-shot so a frozen game clock cannot eat later clicks.
        assert!(!try_interact_vessel(
            &mut w,
            p.uuid(),
            None,
            "create:wrench"
        ));
        assert_eq!(w.returned.len(), 1);
        assert_eq!(w.returned[0].item().id(&w), item);
        assert_eq!(w.held.as_ref().unwrap().item().id(&w), "create:wrench");
        load(&w);
        let s = lock();
        let v = &s.vessels[&id];
        assert_eq!(v.cargo.len(), 2);
        assert!(v.cargo.iter().all(|c| c.state == STATES[start as usize]));
        assert!(v.super_glue.is_empty());
        assert!(v_len(v_sub(origin, v.body.local_to_world([0.; 3]))) < 1e-8);
        drop(s);
        clear();
    }
}

#[test]
fn lifting_and_landing_a_connected_auger_run_transfers_both_cells_atomically() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    let east = [11, 65, 10];
    w.blocks.extend([(ROOT, state(120)), (east, state(121))]);
    w.contents.insert(ROOT, Compound::new());
    w.contents.insert(east, Compound::new());
    load(&w);
    w.refuse_save = true;
    assert!(assemble_at(&mut w, DIM, ROOT, None).is_err());
    assert_eq!(w.blocks[&ROOT], state(120));
    assert_eq!(w.blocks[&east], state(121));
    w.refuse_save = false;
    let (id, n) = assemble_at(&mut w, DIM, ROOT, None).unwrap();
    assert_eq!(n, 2);
    assert_eq!(lock().vessels[&id].cargo[0].state, STATES[120]);
    assert_eq!(lock().vessels[&id].cargo[1].state, STATES[121]);
    assert_eq!(w.blocks[&ROOT], state(0));
    assert_eq!(w.blocks[&east], state(0));
    w.refuse_save = true;
    assert!(disassemble_vessel(&mut w, id, None).is_err());
    assert_eq!(w.blocks[&east], state(0));
    assert_eq!(w.blocks[&ROOT], state(0));
    w.refuse_save = false;
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.blocks[&ROOT], state(120));
    assert_eq!(w.blocks[&east], state(121));
    clear();
}

#[test]
fn stale_ports_are_closed_on_lift_and_protected_cargo_cannot_be_wrenched_away() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let p = api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    let mut w = World {
        online: vec![p],
        held: ItemStack::new(api::__private::parts_installation::item_key(6), 1),
        sneaking: true,
        ..Default::default()
    };
    w.blocks
        .extend([(ROOT, state(127)), ([9, 65, 10], state(1))]);
    w.contents.insert(ROOT, Compound::new());
    load(&w);
    lock()
        .glued_boxes
        .insert(DIM.into(), vec![[[9, 65, 10], ROOT]]);
    let (id, n) = assemble_at(&mut w, DIM, ROOT, None).unwrap();
    assert_eq!(n, 2);
    let (hit, eye, look) = aim(id, [3., 0.5, 0.5], [-1., 0., 0.]);
    let index = hit.block_index;
    let remove = |w: &mut World| auger::onboard(w, p, DIM, &hit, "create:wrench", eye, look);
    {
        let mut s = lock();
        let cargo = &mut s.vessels.get_mut(&id).unwrap().cargo[index];
        assert_eq!(cargo.state, STATES[128]);
        cargo.state = cargo.state.replace("encased=false", "encased=true");
    }
    assert!(remove(&mut w).is_err());
    {
        let mut s = lock();
        let cargo = &mut s.vessels.get_mut(&id).unwrap().cargo[index];
        cargo.state = STATES[128].to_owned();
        cargo
            .replace_data(&Compound::from([("Items".into(), Tag::List(vec![]))]))
            .unwrap();
    }
    assert!(remove(&mut w).is_err());
    assert!(w.returned.is_empty());
    assert_eq!(lock().vessels[&id].cargo.len(), 2);
    clear();
}

fn item_tag(count: i32) -> Compound {
    Compound::from([
        ("id".into(), Tag::String("minecraft:potato".into())),
        ("count".into(), Tag::Int(count)),
    ])
}

fn item_count_in_cargo(w: &World, cargo: &CargoBlock) -> u32 {
    let Some(data) = cargo.data().unwrap() else {
        return 0;
    };
    let Some(Tag::List(items)) = data.get(&"Items".into()) else {
        return 0;
    };
    items
        .iter()
        .map(|tag| {
            let Tag::Compound(item) = tag else {
                panic!("invalid stack");
            };
            ItemStack::from_nbt(w, item).unwrap().count()
        })
        .sum()
}

#[test]
fn auger_item_transport_follows_local_axis_and_rpm_polarity_without_duplication() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    // Each type can take from an inventory and pass to the other type, but
    // neither pushes its terminal stack directly into the adjacent chest.
    for (first, second) in [(119, 123), (123, 119)] {
        check_auger_transport(first, second);
    }
}

fn check_auger_transport(first_kind: u32, second_kind: u32) {
    let chest = [9, 65, 10];
    let first = [10, 65, 10];
    let second = [11, 65, 10];
    let mut contents = Compound::new();
    contents.insert(
        "Items".into(),
        Tag::List(vec![Tag::Compound({
            let mut item = item_tag(40);
            item.insert("Slot".into(), Tag::Byte(0));
            item
        })]),
    );
    let mut w = World::default();
    w.blocks.extend([
        (chest, state(3)),
        (first, state(first_kind)),
        (second, state(second_kind)),
    ]);
    w.contents.insert(chest, contents);
    w.contents.insert(first, Compound::new());
    w.contents.insert(second, Compound::new());
    load(&w);
    let glue = GlueSet::new(vec![GlueBox::span(chest, second)]);
    mod_create::write_super_glue(&mut w, &glue).unwrap();
    let (id, count) = assemble_at(&mut w, DIM, first, None).unwrap();
    assert_eq!(count, 3);
    {
        let mut state = lock();
        let body = &mut state.vessels.get_mut(&id).unwrap().body;
        let positions: Vec<_> = body
            .blocks
            .iter()
            .filter(|cell| crate::placement::auger::is_auger(&cell.id))
            .map(|cell| cell.local)
            .collect();
        for pos in positions {
            body.onboard.solution.speeds.insert(pos, 256.0);
        }
    }

    let before = lock().vessels[&id].cargo.clone();
    let saved_before = w.file.borrow().clone();
    w.refuse_save = true;
    assert!(!auger::tick(&w, id));
    assert_eq!(lock().vessels[&id].cargo.len(), before.len());
    for (now, old) in lock().vessels[&id].cargo.iter().zip(&before) {
        assert_eq!(now.data().unwrap(), old.data().unwrap());
    }
    assert_eq!(*w.file.borrow(), saved_before);

    w.refuse_save = false;
    assert!(auger::tick(&w, id));
    let total = || {
        lock().vessels[&id]
            .cargo
            .iter()
            .map(|cargo| item_count_in_cargo(&w, cargo))
            .sum::<u32>()
    };
    assert_eq!(total(), 40);
    for _ in 0..7 {
        assert!(auger::tick(&w, id));
    }
    assert_eq!(total(), 40);
    assert!(auger::tick(&w, id));
    assert_eq!(total(), 40);
    {
        let state = lock();
        let vessel = &state.vessels[&id];
        let index_at = |pos| {
            vessel
                .body
                .blocks
                .iter()
                .position(|cell| cell.local == pos)
                .unwrap()
        };
        assert_eq!(
            item_count_in_cargo(&w, &vessel.cargo[index_at([0, 0, 0])]),
            16
        );
        assert_eq!(
            item_count_in_cargo(&w, &vessel.cargo[index_at([1, 0, 0])]),
            16
        );
        assert_eq!(
            item_count_in_cargo(&w, &vessel.cargo[index_at([-1, 0, 0])]),
            8
        );
    }

    // The first segment has refilled and both segments have progressed one tick.
    // Interrupting the drive resets both timers without moving the items.
    lock()
        .vessels
        .get_mut(&id)
        .unwrap()
        .body
        .onboard
        .solution
        .speeds
        .clear();
    assert!(auger::tick(&w, id));
    assert!(!auger::tick(&w, id));
    assert_eq!(total(), 40);

    // Reversing the drive makes the downstream auger route back toward the chest.
    {
        let mut state = lock();
        let body = &mut state.vessels.get_mut(&id).unwrap().body;
        let positions: Vec<_> = body
            .blocks
            .iter()
            .filter(|cell| crate::placement::auger::is_auger(&cell.id))
            .map(|cell| cell.local)
            .collect();
        for pos in positions {
            body.onboard.solution.speeds.insert(pos, -256.0);
        }
    }
    for _ in 0..8 {
        assert!(auger::tick(&w, id));
    }
    assert_eq!(total(), 40);
    {
        let state = lock();
        let vessel = &state.vessels[&id];
        let index_at = |pos| {
            vessel
                .body
                .blocks
                .iter()
                .position(|cell| cell.local == pos)
                .unwrap()
        };
        assert_eq!(
            item_count_in_cargo(&w, &vessel.cargo[index_at([0, 0, 0])]),
            32
        );
        assert_eq!(
            item_count_in_cargo(&w, &vessel.cargo[index_at([1, 0, 0])]),
            0
        );
        assert_eq!(
            item_count_in_cargo(&w, &vessel.cargo[index_at([-1, 0, 0])]),
            8
        );
    }
    load(&w);
    assert_eq!(total(), 40);
    disassemble_vessel(&mut w, id, None).unwrap();
    let Tag::List(items) = w.contents[&first].get(&"Items".into()).unwrap() else {
        panic!("missing item")
    };
    let Tag::Compound(item) = &items[0] else {
        panic!("missing item")
    };
    assert_eq!(ItemStack::from_nbt(&w, item).unwrap().count(), 32);
    assert!(!w.contents[&second].contains_key(&"Items".into()));
    let chest_stack = sublevel::read_single(&w, &w.contents[&chest]).unwrap();
    assert_eq!(chest_stack.unwrap().count(), 8);
    clear();
}

#[test]
fn auger_route_step_uses_all_three_local_axes() {
    assert_eq!(auger::axis_step(Axis::X, true), [1, 0, 0]);
    assert_eq!(auger::axis_step(Axis::X, false), [-1, 0, 0]);
    assert_eq!(auger::axis_step(Axis::Y, true), [0, 1, 0]);
    assert_eq!(auger::axis_step(Axis::Y, false), [0, -1, 0]);
    assert_eq!(auger::axis_step(Axis::Z, true), [0, 0, 1]);
    assert_eq!(auger::axis_step(Axis::Z, false), [0, 0, -1]);
}

#[test]
fn partial_container_extraction_preserves_short_count_tags() {
    let mut item = item_tag(40);
    item.insert("count".into(), Tag::Short(40));
    auger::write_stack_count(&mut item, 24).unwrap();
    assert_eq!(item.get(&"count".into()), Some(&Tag::Short(24)));
    assert!(auger::write_stack_count(&mut item, i16::MAX as u32 + 1).is_err());
    assert_eq!(item.get(&"count".into()), Some(&Tag::Short(24)));
}

fn ground_fixture(blocks: &[(Pos, u32)], stacks: &[(Pos, u32)]) -> (World, LevelRef) {
    let mut world = World::default();
    for &(pos, kind) in blocks {
        world.blocks.insert(pos, state(kind));
        world.contents.insert(pos, Compound::new());
    }
    for &(pos, count) in stacks {
        let stack = ItemStack::from_nbt(&world, &item_tag(count as i32)).unwrap();
        assert!(world.write_slot_zero(pos, Some(&stack)));
    }
    let level = world.level(DIM).unwrap();
    (world, level)
}

fn ground_step(world: &mut World, level: LevelRef, drive: &[(Pos, Axis, f32)]) {
    for &(pos, axis, rpm) in drive {
        let holder = world.block_entity(level, pos).unwrap();
        auger::ground::queue(level, pos, holder, axis, rpm);
    }
    auger::ground::tick(world, level);
}

fn ground_counts<const N: usize>(world: &World, positions: [Pos; N]) -> [u32; N] {
    positions.map(|pos| world.saved_slot_zero(pos).map_or(0, |stack| stack.count()))
}

#[test]
fn ground_auger_item_ports_follow_shaft_axis_and_reject_cogs_and_unsided_access() {
    for (shaft, cog, closed) in [
        (119, 123, [api::Direction::West, api::Direction::East]),
        (133, 135, [api::Direction::Down, api::Direction::Up]),
        (134, 136, [api::Direction::North, api::Direction::South]),
    ] {
        let (mut world, level) = ground_fixture(&[(ROOT, shaft)], &[(ROOT, 23)]);
        for kind in [shaft, cog] {
            world.blocks.insert(ROOT, state(kind));
            for side in api::Direction::ALL.into_iter().map(Some).chain([None]) {
                let at = api::BlockSide {
                    level,
                    pos: ROOT,
                    side,
                };
                let port = auger::ports::provide(&mut world, at);
                let visible = kind == shaft && side.is_some_and(|side| !closed.contains(&side));
                assert_eq!(
                    port.as_ref().map_or(0, |port| port.size(&mut world)),
                    usize::from(visible)
                );
                assert_eq!(
                    port.as_ref().map_or(0, |port| port.amount(&mut world, 0)),
                    if visible { 23 } else { 0 }
                );
            }
        }
        assert_eq!(ground_counts(&world, [ROOT]), [23]);
    }
}

#[test]
fn ground_auger_item_port_uses_the_callers_transaction_and_keeps_its_holder_identity() {
    let (mut world, level) = ground_fixture(&[(ROOT, 119)], &[(ROOT, 60)]);
    let port = auger::ports::provide(
        &mut world,
        api::BlockSide {
            level,
            pos: ROOT,
            side: Some(api::Direction::Up),
        },
    )
    .unwrap();
    let old = world.block_entity(level, ROOT).unwrap();
    let item = port.resource(&mut world, 0).unwrap();
    assert_eq!(port.capacity(&mut world, 0, &item), 64);
    assert_eq!(port.capacity(&mut world, 1, &item), 0);
    let result = world.transaction(|host, tx| {
        assert_eq!(port.insert(host, tx, 0, &item, 16), 4);
        assert_eq!(port.extract(host, tx, 0, &item, 12), 12);
        assert_eq!(port.amount(host, 0), 52);
        Err::<(), _>(())
    });
    assert!(result.is_err());
    assert_eq!(port.amount(&mut world, 0), 60);
    world
        .transaction(|host, tx| {
            assert_eq!(port.extract(host, tx, 0, &item, 12), 12);
            assert_eq!(port.insert(host, tx, 0, &item, 3), 3);
            Ok::<(), ()>(())
        })
        .unwrap();
    assert_eq!(port.amount(&mut world, 0), 51);

    // The same holder can rotate, but an existing port still checks its side.
    world.blocks.insert(ROOT, state(133));
    assert_eq!(port.size(&mut world), 0);
    world.blocks.insert(ROOT, state(119));
    assert_eq!(port.size(&mut world), 1);
    // A replacement of the same type cannot be accessed through the old port.
    world
        .level_set_block(level, ROOT, state(0), api::BlockUpdateFlags::CLIENTS)
        .unwrap();
    world
        .level_set_block(level, ROOT, state(119), api::BlockUpdateFlags::CLIENTS)
        .unwrap();
    assert_ne!(world.block_entity(level, ROOT), Some(old));
    assert_eq!(port.size(&mut world), 0);
    assert_eq!(port.resource(&mut world, 0), None);
    world
        .transaction(|host, tx| {
            assert_eq!(port.insert(host, tx, 0, &item, 4), 0);
            assert_eq!(port.extract(host, tx, 0, &item, 4), 0);
            Ok::<(), ()>(())
        })
        .unwrap();
    assert_eq!(ground_counts(&world, [ROOT]), [0]);
}

#[test]
fn ground_augers_intake_in_signed_direction_and_keep_items_at_the_terminal() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    clear();
    // Positive X, negative Y and negative Z exercise all axes and both signs.
    for (axis, rpm, shaft, cog, from) in [
        (Axis::X, 256.0, 119, 123, api::Direction::West),
        (Axis::Y, -256.0, 133, 135, api::Direction::Up),
        (Axis::Z, -256.0, 134, 136, api::Direction::South),
    ] {
        let from_normal = from.normal();
        let chest = [0, 1, 2].map(|i| ROOT[i] + from_normal[i]);
        let second = [0, 1, 2].map(|i| ROOT[i] - from_normal[i]);
        let end = [0, 1, 2].map(|i| ROOT[i] - 2 * from_normal[i]);
        let (mut world, level) = ground_fixture(
            &[(chest, 3), (ROOT, shaft), (second, cog), (end, 3)],
            &[(chest, 40)],
        );
        world.chest_item_faces.insert(chest, from);
        let positions = [chest, ROOT, second, end];
        let drive = [(ROOT, axis, rpm), (second, axis, rpm)];
        ground_step(&mut world, level, &drive);
        assert_eq!(ground_counts(&world, positions), [24, 16, 0, 0]);
        for _ in 0..6 {
            ground_step(&mut world, level, &drive);
        }
        assert_eq!(ground_counts(&world, positions), [24, 16, 0, 0]);
        ground_step(&mut world, level, &drive);
        assert_eq!(ground_counts(&world, positions), [24, 0, 16, 0]);
        ground_step(&mut world, level, &drive);
        assert_eq!(ground_counts(&world, positions), [8, 16, 16, 0]);

        // Stop clears the progress and leaves the stacks intact. The reversed
        // line then passes from Cog to Shaft without inserting into the chest.
        ground_step(&mut world, level, &[(ROOT, axis, 0.0), (second, axis, 0.0)]);
        for _ in 0..8 {
            ground_step(
                &mut world,
                level,
                &[(ROOT, axis, -rpm), (second, axis, -rpm)],
            );
        }
        assert_eq!(ground_counts(&world, positions), [8, 32, 0, 0]);
    }
    clear();
}

#[test]
fn ground_auger_handoff_rolls_back_then_moves_only_available_space() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    clear();
    let upstream = [9, 65, 10];
    let next = [11, 65, 10];
    let end = [12, 65, 10];
    let positions = [upstream, ROOT, next, end];
    let (mut world, level) = ground_fixture(
        &[(upstream, 3), (ROOT, 119), (next, 123), (end, 119)],
        &[(upstream, 40), (next, 60)],
    );
    world
        .chest_item_faces
        .insert(upstream, api::Direction::West);
    let source = [(ROOT, Axis::X, 256.0)];
    world.refuse_item_slot = Some(ROOT);
    ground_step(&mut world, level, &source);
    assert_eq!(ground_counts(&world, positions), [40, 0, 60, 0]);
    world.refuse_item_slot = None;
    ground_step(&mut world, level, &source);
    assert_eq!(ground_counts(&world, positions), [24, 16, 60, 0]);

    world.refuse_item_slot = Some(next);
    for _ in 0..7 {
        ground_step(&mut world, level, &source);
    }
    assert_eq!(ground_counts(&world, positions), [24, 16, 60, 0]);
    assert_eq!(world.journal.closed().last(), Some(&(1, false)));
    world.refuse_item_slot = None;
    for _ in 0..8 {
        ground_step(&mut world, level, &source);
    }
    assert_eq!(ground_counts(&world, positions), [24, 12, 64, 0]);
    assert_eq!(world.journal.closed().last(), Some(&(1, true)));

    // The receiver needs its own ticks to pass. Its queued tick is ignored
    // after the block is removed and replaced with a new holder.
    let holder = world.block_entity(level, next).unwrap();
    auger::ground::queue(level, next, holder, Axis::X, 256.0);
    world
        .level_set_block(level, next, state(0), api::BlockUpdateFlags::CLIENTS)
        .unwrap();
    world
        .level_set_block(level, next, state(123), api::BlockUpdateFlags::CLIENTS)
        .unwrap();
    let stack = ItemStack::from_nbt(&world, &item_tag(64)).unwrap();
    assert!(world.write_slot_zero(next, Some(&stack)));
    world.contents.get_mut(&next).unwrap().insert(
        auger::AUGER_PROGRESS.into(),
        Tag::Float(0.875_f32.to_bits()),
    );
    auger::ground::tick(&mut world, level);
    assert_eq!(ground_counts(&world, positions), [24, 12, 64, 0]);
    ground_step(&mut world, level, &[(next, Axis::X, 256.0)]);
    assert_eq!(ground_counts(&world, positions), [24, 12, 0, 64]);
    clear();
}
