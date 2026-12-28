use super::*;
use aeronautics_physics::math::{quat_from_euler, v_dot, v_len, v_scale, v_sub};
use aeronautics_physics::rapier_world::step_vessels_with_drives;

const HEAD: Pos = [10, 65, 10];
const FRONT: Pos = [10, 65, 11];

fn loaded(id: &str, count: i32) -> Compound {
    let mut item = Compound::new();
    item.insert("Slot".into(), Tag::Byte(0));
    item.insert("id".into(), Tag::String(id.into()));
    item.insert("count".into(), Tag::Int(count));
    let mut inventory = Compound::new();
    inventory.insert("Items".into(), Tag::List(vec![Tag::Compound(item)]));
    let mut data = Compound::new();
    data.insert("inventory".into(), Tag::Compound(inventory));
    data
}

fn assemble(ammo: Compound, blocked: bool) -> (World, ActiveVessel) {
    let mut w = World::default();
    let motor = [9, 65, 10];
    w.blocks.extend([
        (HEAD, state(77)),
        (motor, state(9)),
        ([10, 66, 10], state(72)),
    ]);
    if blocked {
        w.blocks.insert(FRONT, state(1));
    }
    let mut data = Compound::new();
    data.insert("ScrollValue".into(), Tag::Int(64));
    w.contents.insert(motor, data);
    w.contents.insert(HEAD, ammo);
    load(&w);
    lock()
        .glued_boxes
        .insert(DIM.into(), vec![[[9, 64, 10], [11, 66, 11]]]);
    let (id, _) = assemble_at(&mut w, DIM, HEAD, None).unwrap();
    let mut v = lock().vessels.remove(&id).unwrap();
    v.body.onboard = aeronautics_physics::onboard::evaluate_onboard(&v.body.blocks, 65., 0.);
    assert_eq!(v.body.onboard.solution.speeds[&[0; 3]], 64.);
    assert!(v.body.onboard.signals.contains_key(&[0; 3]));
    (w, v)
}

fn run(w: &mut World, v: &mut ActiveVessel, ticks: usize) {
    for _ in 0..ticks {
        sublevel::Batch::capture(v)
            .tick(w, &mut v.body)
            .unwrap()
            .apply(v);
    }
}

fn cargo(v: &ActiveVessel) -> &CargoBlock {
    let i = v
        .body
        .blocks
        .iter()
        .position(|cell| cell.id == cannon::BLOCK)
        .unwrap();
    &v.cargo[i]
}

fn motion(shot: &Compound) -> Vec3 {
    let Tag::List(list) = &shot[&"Motion".into()] else {
        panic!()
    };
    [0, 1, 2].map(|i| match list[i] {
        Tag::Double(bits) => f64::from_bits(bits),
        _ => panic!(),
    })
}

#[test]
fn a_legacy_plain_cannon_can_land_immediately_after_reopening_the_world() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, mut v) = assemble(Compound::new(), false);
    let id = v.body.id;
    let i = v
        .body
        .blocks
        .iter()
        .position(|cell| cell.id == cannon::BLOCK)
        .unwrap();
    v.cargo[i] = Cell::empty(state(77)).pack(&w).unwrap();
    lock().vessels.insert(id, v);
    persist(&w, &lock()).unwrap();
    clear();
    load(&w);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.blocks[&HEAD], state(77));
    assert!(w.contents[&HEAD].is_empty());
    assert_eq!(
        w.contents[&[9, 65, 10]].get(&"ScrollValue".into()),
        Some(&Tag::Int(64))
    );
}

#[test]
fn world_loading_keeps_the_held_stack_on_refusal_and_accepts_only_sixteen() {
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 8), 8);
    let mut w = World {
        online: vec![player],
        blocks: [(HEAD, state(77))].into(),
        contents: [(HEAD, Compound::new())].into(),
        held: ItemStack::new(api::__private::parts_installation::item_key(5), 20),
        refuse_ammo: true,
        ..World::default()
    };
    let level = w.level(DIM).unwrap();
    assert!(!cannon::interact_world(&mut w, 8, level, HEAD));
    assert_eq!(w.held.as_ref().unwrap().count(), 20);
    assert!(w.contents[&HEAD].is_empty());
    assert!(w.random.is_none());
    w.refuse_ammo = false;
    assert!(cannon::interact_world(&mut w, 8, level, HEAD));
    assert_eq!(w.held.as_ref().unwrap().count(), 4);
    // java.util.Random(42).nextInt(10000)
    assert_eq!(
        w.contents[&HEAD].get(&"ItemRotationID".into()),
        Some(&Tag::Int(1130))
    );
    assert_eq!(
        w.contents[&HEAD].get(&"ItemTimer".into()),
        Some(&Tag::Int(0))
    );
    assert_eq!(
        w.contents[&HEAD].get(&"inventory".into()),
        loaded("minecraft:potato", 16).get(&"inventory".into())
    );
}

#[test]
fn pulse_survives_reload_and_the_tilted_ship_receives_off_center_recoil() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, mut v) = assemble(loaded("minecraft:potato", 2), false);
    run(&mut w, &mut v, 15);
    let saved = cargo(&v).data().unwrap().unwrap();
    assert_eq!(
        saved.get(&"State".into()),
        Some(&Tag::String("CHARGED".into()))
    );
    run(&mut w, &mut v, 2);
    let mut v: ActiveVessel = serde_json::from_slice(&serde_json::to_vec(&v).unwrap()).unwrap();
    sublevel::restore(&w, &mut v.body, &mut v.cargo).unwrap();
    v.body.onboard = Default::default();
    v.body.orientation = quat_from_euler(0.6, 0.4, -0.3);
    run(&mut w, &mut v, 1);
    assert!(w.shots.is_empty());
    run(&mut w, &mut v, 1);
    assert_eq!(w.shots.len(), 1);
    let (spawn, shot) = &w.shots[0];
    let axis = v_sub(
        v.body.local_to_world([0.5, 0.5, 1.5]),
        v.body.local_to_world([0.5; 3]),
    );
    assert!(v_len(v_sub(*spawn, v.body.local_to_world([0.5, 0.5, 1.7]))) < 1e-8);
    assert!(v_len(v_sub(motion(shot), v_scale(axis, 2.5))) < 1e-8);
    let Tag::Compound(item) = shot.get(&"Item".into()).unwrap() else {
        panic!()
    };
    assert_eq!(
        item.get(&"id".into()),
        Some(&Tag::String("minecraft:potato".into()))
    );
    assert_eq!(item.get(&"count".into()), Some(&Tag::Int(1)));
    assert!(!item.contains_key(&"Slot".into()));
    let mut expected = loaded("minecraft:potato", 1);
    expected.insert("State".into(), Tag::String("CHARGING".into()));
    expected.insert("ChargeTimer".into(), Tag::Float(0));
    expected.insert("BarrelTimer".into(), Tag::Int(3));
    expected.insert("ItemTimer".into(), Tag::Int(0));
    assert_eq!(cargo(&v).data().unwrap().unwrap(), expected);
    let drive = v.take_drive(None);
    assert!(v_len(v_sub(drive.impulse_linear, v_scale(axis, -0.1))) < 1e-8);
    assert!(v_len(drive.impulse_angular) > 0.);
    assert!(
        v_len(v_sub(
            v.take_drive(None).impulse_linear,
            v_scale(axis, -0.05)
        )) < 1e-8
    );
    let mut control = v.body.clone();
    step_vessels_with_drives(
        &mut [&mut control],
        &[VesselDrive::default()],
        0.05,
        &|_| [],
    );
    step_vessels_with_drives(&mut [&mut v.body], &[drive], 0.05, &|_| []);
    assert!(v_dot(v_sub(v.body.velocity, control.velocity), axis) < 0.);
    assert!(v_len(v_sub(v.body.angular_velocity, control.angular_velocity)) > 0.);
}

#[test]
fn mounted_cannon_snapshot_and_updates_animate_the_last_shot_without_replacing_the_hull() {
    use crate::{net::CannonState, solid};
    let _server = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let _client = solid::SOLID_TEST_LOCK
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    solid::clear();
    let (mut w, mut v) = assemble(loaded("minecraft:potato", 1), false);
    run(&mut w, &mut v, 15);
    let snapshot = ServerMsg::Snapshot(v.snapshot(None));
    let ServerMsg::Snapshot(snap) = ServerMsg::decode(&snapshot.encode()).unwrap() else {
        panic!()
    };
    assert_eq!(snap.cannon_visuals.len(), 1);
    let index = usize::from(snap.cannon_visuals[0].block_index);
    assert_eq!(snap.blocks[index].block_id, cannon::BLOCK);
    assert_eq!(snap.cannon_visuals[0].state, CannonState::Charged);
    solid::apply_snapshot(snap);
    let initial = solid::render_vessels(DIM, 0.).remove(0);
    let full = initial.cannon_animation(index, None, 0.).unwrap();
    assert_eq!(full.ammo, Some("minecraft:potato"));
    assert_eq!(full.bellow_offset, 0.);
    for t in 0..=4 {
        let changes = sublevel::Batch::capture(&v)
            .tick(&mut w, &mut v.body)
            .unwrap();
        assert!(changes.updates_cannon(&v.body));
        assert!(!changes.apply(&mut v));
        let pose = ServerMsg::PoseUpdate(v.pose_update(None));
        let ServerMsg::PoseUpdate(update) = ServerMsg::decode(&pose.encode()).unwrap() else {
            panic!()
        };
        assert_eq!(update.cannon_visuals[0].barrel_timer, t);
        solid::apply_pose_update(update);
        solid::client_tick();
        let frame = solid::render_vessels(DIM, 0.5).remove(0);
        assert!(std::sync::Arc::ptr_eq(&initial.blocks, &frame.blocks));
        let animation = frame.cannon_animation(index, None, 0.5).unwrap();
        assert_eq!(animation.ammo.is_some(), t < 3);
        if t == 2 {
            assert!((animation.barrel_offset + 0.375).abs() < 1e-6);
        }
        if t == 4 {
            assert!((animation.barrel_offset + 0.1522522).abs() < 1e-5);
            assert_eq!(animation.bellow_offset, -0.15);
        }
    }
    assert_eq!(w.shots.len(), 1);
    run(&mut w, &mut v, 100);
    let rest = v.pose_update(None);
    assert_eq!(rest.cannon_visuals[0].barrel_timer, 100);
    assert_eq!(rest.cannon_visuals[0].item_timer, 20);
    assert!(
        !sublevel::Batch::capture(&v)
            .tick(&mut w, &mut v.body)
            .unwrap()
            .updates_cannon(&v.body)
    );
    solid::clear();
}

#[test]
fn a_captured_block_prevents_the_trigger_from_latching() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, mut v) = assemble(loaded("minecraft:potato", 1), true);
    run(&mut w, &mut v, 22);
    assert!(w.shots.is_empty());
    assert!(cargo(&v).state.contains("blocked=true"));
    let visual = v.snapshot(None);
    let cannon = &visual.cannon_visuals[0];
    assert!((cannon.blocked_length - 1.1875).abs() < 1e-6);
    let packet = ServerMsg::Snapshot(visual);
    assert_eq!(ServerMsg::decode(&packet.encode()), Some(packet));
    let saved = cargo(&v).data().unwrap().unwrap();
    assert_eq!(
        saved.get(&"State".into()),
        Some(&Tag::String("CHARGED".into()))
    );
}

#[test]
fn world_cannon_retracts_for_mangrove_and_uses_the_create_impact_listener_once() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World {
        signal: 15,
        clip: Some(FRONT),
        ..World::default()
    };
    w.blocks.extend([(HEAD, state(77)), (FRONT, state(1))]);
    let mut data = loaded("minecraft:potato", 1);
    data.insert("State".into(), Tag::String("CHARGED".into()));
    assert!(cannon::tick_world(&mut w, HEAD, &mut data));
    assert_eq!(
        data.get(&"BlockedLength".into()),
        Some(&Tag::Float(0.6875_f32.to_bits()))
    );
    assert!(!cannon::tick_world(&mut w, HEAD, &mut data));
    assert_eq!(w.blocks[&HEAD], state(80));
    w.blocks.insert(FRONT, state(81));
    for _ in 0..4 {
        assert!(cannon::tick_world(&mut w, HEAD, &mut data));
        w.signal = 0;
    }
    assert_eq!(w.shots.len(), 1);
    assert!((w.shots[0].0[2] - (10.5 + 0.6875 / 1.725)).abs() < 1e-8);
    let hooks = mod_create::hooks();
    let mut impact = api::ProjectileImpactEvent {
        cancelled: false,
        dimension: DIM,
        projectile: 1001,
        kind: "minecraft:egg",
        owner: 0,
        entity: Some(2000),
        entity_kind: "minecraft:zombie",
        block: [0; 3],
        face: [0; 3],
        at: [10.5, 65.5, 22.5],
    };
    assert_eq!(
        hooks.projectile_impact(&mut w, &mut impact),
        api::Flow::Continue
    );
    impact.kind = "minecraft:snowball";
    assert_eq!(
        hooks.projectile_impact(&mut w, &mut impact),
        api::Flow::Cancel
    );
    assert_eq!(
        hooks.projectile_impact(&mut w, &mut impact),
        api::Flow::Continue
    );
    assert_eq!(w.damage, [(2000, "create:potato_cannon".into(), 10.)]);
    assert_eq!(w.pushes.len(), 1);
    assert_eq!(w.pushes[0].0, 2000);
    assert!(v_len(v_sub(w.pushes[0].1, [0., 0.4, 0.9])) < 1e-8);
    assert_eq!(w.discarded, [1001]);
}

#[test]
fn a_failed_split_rolls_back_then_fires_three_projectiles_for_one_berry() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, mut v) = assemble(loaded("minecraft:sweet_berries", 1), false);
    w.refuse_shot = Some(1);
    run(&mut w, &mut v, 14);
    assert!(w.shots.is_empty());
    assert!(w.sounds.is_empty());
    assert_eq!(cargo(&v).revision, 0);
    assert_eq!(v.take_drive(None).impulse_linear, [0.; 3]);
    w.refuse_shot = None;
    run(&mut w, &mut v, 1);
    assert_eq!(w.shots.len(), 3);
    assert_eq!(w.sounds, ["create:fwoomp"]);
    for (_, shot) in &w.shots {
        let [x, y, z] = motion(shot);
        assert!((x.hypot(y) - 0.1).abs() < 1e-8 && (z - 2.1).abs() < 1e-6);
    }
    assert!((v.take_drive(None).impulse_linear[2] + 0.3).abs() < 1e-8);
    assert_eq!(cargo(&v).revision, 1);
    let saved = cargo(&v).data().unwrap().unwrap();
    assert_eq!(
        saved.get(&"inventory".into()),
        Some(&Tag::Compound(Compound::new()))
    );
    run(&mut w, &mut v, 16);
    assert_eq!(w.shots.len(), 3);
}
