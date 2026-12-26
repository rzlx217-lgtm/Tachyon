use super::*;
use crate::glue::{MAX_SELECTED, SmartView};

fn lift_use(uuid: u128) {
    let token = lock().glue_release[&uuid];
    smart::release(uuid, token);
}

fn preview(world: &mut World, uuid: u128, pos: Pos) -> SmartView {
    smart::interact(world, uuid, DIM, pos, true).unwrap();
    lock().smart[&uuid].view.clone()
}

#[test]
fn touching_faces_only_and_existing_glue_overrides_chassis_and_slab_gaps() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    let seed = [0, 65, 0];
    for (pos, id) in [
        (seed, 6),
        ([1, 65, 0], 2),
        ([-1, 65, 0], 1),
        ([0, 65, 1], 1),
        ([2, 65, 0], 21),
        ([2, 66, 0], 2),
        ([3, 65, 1], 1),
        ([4, 65, 0], 1),
    ] {
        world.blocks.insert(pos, state(id));
    }
    load(&world);
    let view = preview(&mut world, 1, seed);
    assert_eq!(view.accepted, [[0, 0, 0], [1, 0, 0], [2, 0, 0]]);
    for p in [[-1, 0, 0], [0, 0, 1], [2, 1, 0]] {
        assert!(view.rejected.contains(&p));
    }
    let glue = GlueSet::new(vec![GlueBox::span([-1, 65, 0], seed)]);
    mod_create::write_super_glue(&mut world, &glue).unwrap();
    lock()
        .glued_boxes
        .insert(DIM.into(), vec![[[2, 65, 0], [2, 66, 0]]]);
    let view = preview(&mut world, 2, seed);
    assert_eq!(view.accepted.len(), 5);
    assert!(view.accepted.contains(&[-1, 0, 0]));
    assert!(view.accepted.contains(&[2, 1, 0]));
    smart::release(2, view.token);
    smart::interact(&mut world, 2, DIM, seed, false).unwrap();
    {
        let parts = &lock().glued_boxes[DIM];
        assert_eq!(parts.len(), 2); // horizontal row and vertical arm
        assert_eq!(honey::count(parts), 1);
        assert!(!honey::contains(parts, [1, 66, 0]));
    }
    assert_eq!(mod_create::read_super_glue(&mut world).unwrap(), glue);
    let (id, n) = assemble_at(&mut world, DIM, seed, None).unwrap();
    assert_eq!(n, 5);
    for p in [[0, 65, 1], [3, 65, 1], [4, 65, 0]] {
        assert_eq!(world.blocks[&p], state(1));
    }
    clear();
    load(&world);
    // An existing adjoining patch merges with the returning horizontal row.
    lock().glued_boxes.insert(DIM.into(), vec![[[3, 65, 0]; 2]]);
    disassemble_vessel(&mut world, id, None).unwrap();
    clear();
    load(&world);
    assert!(lock().glued_boxes[DIM].contains(&[seed, [3, 65, 0]]));
    assert_eq!(mod_create::read_super_glue(&mut world).unwrap(), glue);
    {
        let parts = &lock().glued_boxes[DIM];
        assert_eq!(parts.len(), 2); // horizontal row and vertical arm
        assert_eq!(honey::count(parts), 1);
        assert!(!honey::contains(parts, [1, 66, 0]));
    }
    assert_eq!(assemble_at(&mut world, DIM, seed, None).unwrap().1, 5);
    clear();
}

#[test]
fn preview_is_private_requires_release_and_revalidates_before_saving() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    let (seed, next) = ([0, 65, 0], [1, 65, 0]);
    world.blocks.extend([(seed, state(1)), (next, state(5))]);
    load(&world);
    lock().glue_first_corner.insert(1, (DIM.into(), next));
    let first = preview(&mut world, 1, seed);
    assert_eq!(first.mass, 610);
    assert!(lock().glue_first_corner.is_empty());
    let second = preview(&mut world, 2, next);
    smart::release(1, second.token);
    assert!(
        smart::interact(&mut world, 1, DIM, seed, false)
            .unwrap()
            .is_none()
    );
    assert_eq!(preview(&mut world, 1, seed), first);
    smart::interact(&mut world, 1, DIM, next, false).unwrap();
    assert_eq!(lock().smart.len(), 1);
    lift_use(1);
    assert_eq!(lock().smart[&2].view, second);
    assert!(world.file.borrow().is_none());
    assert!(world.sounds.is_empty());
    world.blocks.insert(seed, state(2));
    smart::release(2, second.token);
    assert!(smart::interact(&mut world, 2, DIM, next, false).is_err());
    assert!(lock().glued_boxes.is_empty());
    lift_use(2);
    let a = preview(&mut world, 1, seed);
    let b = preview(&mut world, 2, seed);
    smart::release(1, a.token);
    smart::release(2, b.token);
    smart::interact(&mut world, 1, DIM, seed, false).unwrap();
    assert!(smart::interact(&mut world, 2, DIM, seed, false).is_err());
    assert_eq!(lock().glued_boxes[DIM], [[seed, next]]);
    assert!(
        smart::interact(&mut world, 1, DIM, seed, false)
            .unwrap()
            .is_none()
    );
    assert!(lock().smart.is_empty());
    assert_eq!(world.sounds, ["simulated:item.honey_glue.use"]);
    smart::release(1, a.token);
    assert!(lock().glue_release.contains_key(&1));
    lift_use(1);
    preview(&mut world, 1, seed);
    save(&world);
    clear();
    load(&world);
    assert!(lock().smart.is_empty());
    assert_eq!(lock().glued_boxes[DIM], [[seed, next]]);
    clear();
}

#[test]
fn smart_save_failure_leaves_world_and_disk_untouched() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    let seed = [0, 65, 0];
    world.blocks.extend([
        (seed, state(1)),
        ([1, 65, 0], state(2)),
        ([1, 65, 1], state(2)),
    ]);
    load(&world);
    save(&world);
    let saved = world.file.borrow().clone();
    let before = world.blocks.clone();
    let view = preview(&mut world, 7, seed);
    smart::release(7, view.token);
    world.refuse_save = true;
    assert!(smart::interact(&mut world, 7, DIM, seed, false).is_err());
    assert!(lock().glued_boxes.is_empty());
    assert_eq!(*world.file.borrow(), saved);
    assert!(world.sounds.is_empty());
    assert_eq!(world.blocks, before);
    clear();
}

#[test]
fn excludes_active_craft_fluids_and_incompatible_sticky_neighbors() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    let seed = [0, 65, 0];
    for (pos, id) in [
        (seed, 19),
        ([-1, 65, 0], 20),
        ([1, 65, 0], 16),
        ([0, 64, 0], 17),
        ([0, 66, 0], 18),
        ([0, 65, -1], 2),
        ([0, 65, 1], 5),
    ] {
        world.blocks.insert(pos, state(id));
    }
    load(&world);
    assemble_at(&mut world, DIM, [0, 65, 1], None).unwrap();
    let view = preview(&mut world, 3, seed);
    assert_eq!(view.accepted, [[0, 0, 0], [0, 0, -1]]);
    assert_eq!(view.rejected.len(), 5);
    assert!(!view.overflow);
    for p in [
        [0, 65, 1],
        [0, 66, 0],
        [0, 64, 0],
        [1, 65, 0],
        [0, 320, 0],
        [512, 65, 0],
    ] {
        assert!(smart::interact(&mut world, 4, DIM, p, true).is_err());
    }
    clear();
}

#[test]
fn size_mass_radius_and_unloaded_neighbors_never_commit_a_partial_component() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    for (size, id, limit) in [(9, 2, MAX_SELECTED), (6, 5, 166)] {
        let mut world = World::default();
        for x in 0..size {
            for y in 0..size {
                for z in 0..size {
                    world.blocks.insert([x, y, z], state(id));
                }
            }
        }
        load(&world);
        let view = preview(&mut world, 1, [0; 3]);
        assert!(view.overflow);
        assert_eq!(view.accepted.len(), limit);
        smart::release(1, view.token);
        assert!(smart::interact(&mut world, 1, DIM, [0; 3], false).is_err());
        assert!(lock().glued_boxes.is_empty());
        clear();
    }
    for (start, len) in [(0, 17), (510, 2)] {
        let mut world = World::default();
        for x in start..start + len {
            world.blocks.insert([x, 0, 0], state(2));
        }
        load(&world);
        let view = preview(&mut world, 1, [start, 0, 0]);
        assert!(view.overflow);
        assert_eq!(view.accepted.len(), len.min(16) as usize);
        assert_eq!(view.rejected.len(), 1);
        smart::release(1, view.token);
        assert!(smart::interact(&mut world, 1, DIM, [start, 0, 0], false).is_err());
        assert!(world.file.borrow().is_none());
        clear();
    }
}
