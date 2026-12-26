use super::*;
use crate::interact::{VesselHit, raycast_vessel_blocks};
use aeronautics_physics::math::quat_rotate;

const ROOT: Pos = [10, 65, 10];

fn aim(id: u64, origin: Vec3, direction: Vec3) -> (VesselHit, Vec3, Vec3) {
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
