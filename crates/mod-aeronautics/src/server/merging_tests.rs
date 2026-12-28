use super::*;
use crate::interact::VesselHit;

const A: Pos = [10, 65, 10];
const B: Pos = [13, 65, 10];

fn setup() -> (World, PlayerRef, u64, u64) {
    let p = api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    let mut w = World {
        blocks: [(A, state(5)), (B, state(3))].into(),
        online: vec![p],
        feet: Some([10.5, 63.88, 8.]),
        held: ItemStack::new(api::__private::parts_installation::item_key(20), 3),
        ..Default::default()
    };
    let mut item = Compound::new();
    item.insert("id".into(), Tag::String("minecraft:diamond".into()));
    item.insert("count".into(), Tag::Int(17));
    item.insert("Slot".into(), Tag::Byte(5));
    let mut chest = Compound::new();
    chest.insert("Items".into(), Tag::List(vec![Tag::from(&item)]));
    w.contents.insert(B, chest);
    load(&w);
    let a = assemble_at(&mut w, DIM, A, None).unwrap().0;
    let b = assemble_at(&mut w, DIM, B, None).unwrap().0;
    (w, p, a, b)
}

fn choose(w: &mut World, p: PlayerRef, id: u64, face: Dir) -> Result<(), Text> {
    let hit = VesselHit {
        vessel_id: id,
        block_index: 0,
        local: [0; 3],
        local_point: [0.5; 3],
        hit_face: Some(face),
        block_id: lock().vessels[&id].body.blocks[0].id.clone(),
        distance: 2.,
    };
    merging::click(
        w,
        p,
        DIM,
        &hit,
        [10.5, 65.5, 8.],
        [0., 0., 1.],
        "minecraft:slime_ball".into(),
    )
}
fn advance(w: &mut World, n: usize) {
    let level = w.level(DIM).unwrap();
    for _ in 0..n {
        merging::tick(w, level, DIM, -64, 384);
    }
}

#[test]
fn merging_glue_filters_obstructed_duplicate_mixed_and_distant_clicks() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, p, a, b) = setup();
    w.clip = Some([10, 65, 9]);
    assert!(try_interact_vessel(&mut w, 7, None, "minecraft:slime_ball"));
    assert!(lock().merge_start.is_empty());
    w.clip = None;
    assert!(try_interact_vessel(&mut w, 7, None, "minecraft:slime_ball"));
    assert_eq!(lock().merge_start[&7].pos, [0, 0, -1]);
    assert!(choose(&mut w, p, a, Dir::North).is_err());
    assert!(choose(&mut w, p, a, Dir::East).is_err());
    assert!(choose(&mut w, p, b, Dir::Up).is_err());
    lock().vessels.get_mut(&b).unwrap().body.position[0] += 1.01;
    assert!(choose(&mut w, p, b, Dir::East).is_err());
    w.sneaking = true;
    assert!(try_interact_vessel(&mut w, 7, None, "minecraft:slime_ball"));
    assert!(lock().merge_start.is_empty());
    advance(&mut w, 16);
    assert_eq!(lock().vessels.len(), 2);
    assert!(w.stat_awards.is_empty());
    clear();
}

#[test]
fn merging_glue_rotates_inventory_after_delay_and_retries_a_failed_world_save() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, p, a, b) = setup();
    let inventory = lock().vessels[&b].cargo[0].data().unwrap().unwrap();
    choose(&mut w, p, a, Dir::West).unwrap();
    w.refuse_save = true;
    assert!(choose(&mut w, p, b, Dir::North).is_err());
    assert!(lock().merging.is_empty());
    assert!(w.stat_awards.is_empty());
    w.refuse_save = false;
    choose(&mut w, p, b, Dir::North).unwrap();
    assert_eq!(
        w.stat_awards,
        vec![(7, api::StatType::Used, "minecraft:slime_ball".into(), 1)]
    );
    assert_eq!(w.held.as_ref().unwrap().count(), 3);
    advance(&mut w, 5);
    save(&w);
    load(&w);
    advance(&mut w, 8);
    assert_eq!(lock().vessels.len(), 2);
    w.refuse_save = true;
    w.sent.clear();
    advance(&mut w, 1);
    assert_eq!(lock().vessels.len(), 2);
    assert!(w.sent.is_empty());
    w.refuse_save = false;
    advance(&mut w, 1);
    assert_eq!(lock().vessels.len(), 1);
    assert!(
        w.sent.iter().any(
            |(_, msg)| matches!(ServerMsg::decode(&msg.0),Some(ServerMsg::Remove(id)) if id==b)
        )
    );
    load(&w);
    assert_eq!(lock().vessels[&a].body.blocks[1].local, [-1, 0, 0]);
    assert_eq!(disassemble_vessel(&mut w, a, None).unwrap(), 2);
    assert_eq!(w.blocks[&[9, 65, 10]], state(4));
    assert_eq!(w.contents[&[9, 65, 10]], inventory);
    clear();
}

#[test]
fn merging_glue_uses_relative_vertical_yaw_and_keeps_the_heavier_second_vessel() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, p, a, b) = setup();
    lock().vessels.get_mut(&b).unwrap().body.orientation =
        aeronautics_physics::quat_from_euler(-1.4, 0., 0.);
    choose(&mut w, p, b, Dir::Down).unwrap();
    assert!(choose(&mut w, p, a, Dir::Down).is_err());
    choose(&mut w, p, a, Dir::Up).unwrap();
    advance(&mut w, 14);
    let s = lock();
    assert_eq!(s.vessels.len(), 1);
    let v = &s.vessels[&a];
    assert_eq!(v.body.blocks[1].local, [0, 1, 0]);
    assert_eq!(v.cargo[1].state, STATES[4]);
    drop(s);
    clear();
}

#[test]
fn merging_glue_does_not_overwrite_a_new_block_or_revive_a_landed_endpoint() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, p, a, b) = setup();
    choose(&mut w, p, a, Dir::East).unwrap();
    choose(&mut w, p, b, Dir::West).unwrap();
    {
        let mut s = lock();
        let v = s.vessels.get_mut(&a).unwrap();
        v.body
            .blocks
            .push(BlockCell::new([1, 0, 0], "minecraft:stone", Facing::North));
        v.cargo.push(Cell::empty(state(1)).pack(&w).unwrap());
        spring::refresh(v);
    }
    advance(&mut w, 14);
    assert_eq!(lock().vessels.len(), 2);
    assert_eq!(lock().vessels[&a].cargo[1].state, STATES[1]);
    assert!(choose(&mut w, p, a, Dir::East).is_err());
    choose(&mut w, p, a, Dir::South).unwrap();
    choose(&mut w, p, b, Dir::North).unwrap();
    disassemble_vessel(&mut w, b, None).unwrap();
    load(&w);
    advance(&mut w, 15);
    assert!(lock().merging.is_empty());
    assert_eq!(lock().vessels[&a].cargo.len(), 2);
    assert_eq!(w.blocks[&B], state(3));
    clear();
}

#[test]
fn merging_glue_moves_both_bodies_before_joining_without_magnetic_locks() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, p, a, b) = setup();
    choose(&mut w, p, a, Dir::East).unwrap();
    choose(&mut w, p, b, Dir::North).unwrap();
    let level = w.level(DIM).unwrap();
    let sample = || {
        let s = lock();
        let first = &s.vessels[&a].body;
        let second = &s.vessels[&b].body;
        let pa = first.local_to_world([1., 0.5, 0.5]);
        let pb = second.local_to_world([0.5, 0.5, 0.]);
        let normal = first.world_to_local(second.local_to_world([0.5; 3]));
        (
            v_len(v_sub(pa, pb)),
            normal,
            first.position[0],
            second.position[0],
        )
    };
    let initial = sample();
    level_tick(&mut w, level);
    assert!((sample().0 - initial.0).abs() < 0.01);
    for _ in 1..13 {
        level_tick(&mut w, level);
    }
    let (gap, center, x, y) = sample();
    assert!(gap < 0.4, "gap {gap}, center {center:?}");
    assert!(x > initial.2 && y < initial.3, "{x} {y}");
    assert!(v_len(v_sub(center, [1.5, 0.5, 0.5])) < 0.45, "{center:?}");
    assert!(lock().dock_locks.values().all(|l| l.is_empty()));
    level_tick(&mut w, level);
    assert_eq!(lock().vessels[&a].cargo[1].state, STATES[149]);
    assert_eq!(lock().vessels.len(), 1);
    clear();
}

#[test]
fn merging_glue_snapshots_show_both_faces_after_reload_and_clear_the_survivor_on_landing() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, p, a, b) = setup();
    let snapshot = |w: &World, id: u64| {
        w.sent
            .iter()
            .rev()
            .find_map(|(_, bytes)| match ServerMsg::decode(&bytes.0)? {
                ServerMsg::Snapshot(s) if s.id == id => Some(s),
                _ => None,
            })
            .unwrap()
    };
    let mass = lock().vessels[&a].body.mass.total_mass;
    w.sent.clear();
    choose(&mut w, p, a, Dir::East).unwrap();
    assert!(w.sent.is_empty());
    choose(&mut w, p, b, Dir::West).unwrap();
    assert_eq!(snapshot(&w, a).blocks[1].local, [1, 0, 0]);
    assert_eq!(snapshot(&w, b).blocks[1].local, [-1, 0, 0]);
    load(&w);
    w.sent.clear();
    player_logged_in(&mut w, p.uuid());
    for (id, face) in [(a, "east"), (b, "west")] {
        let s = snapshot(&w, id);
        assert_eq!(s.blocks.len(), 2);
        let glue = &s.blocks[1];
        assert_eq!(glue.block_id, "simulated:merging_glue");
        assert_eq!(
            glue.state,
            Some(format!("simulated:merging_glue[facing={face}]"))
        );
        assert_eq!(glue.shape, Some(vec![]));
        assert_eq!(lock().vessels[&id].cargo.len(), 1);
    }
    assert_eq!(lock().vessels[&a].body.mass.total_mass, mass);
    w.sent.clear();
    w.refuse_save = true;
    assert!(disassemble_vessel(&mut w, b, None).is_err());
    assert!(w.sent.is_empty());
    w.refuse_save = false;
    assert_eq!(disassemble_vessel(&mut w, b, None).unwrap(), 1);
    assert_eq!(snapshot(&w, a).blocks.len(), 1);
    assert!(!w.blocks.contains_key(&[12, 65, 10]));
    clear();
}
