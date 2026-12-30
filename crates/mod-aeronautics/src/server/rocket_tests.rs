//! Exercise actual assembly, Rapier, gated dimension arrival, save and landing.
use super::*;
use mod_quantum_voyages::rocket::fuel;

const MOON: &str = "create_quantum:moon";
const BELT: &str = "create_quantum:asteroid_belt";
const BASE: Pos = [21, 64, 12];
const SEAT: Pos = [21, 67, 12];
const TANK: Pos = [21, 66, 12];
const BAY: Pos = [22, 66, 12];

fn floor(w: &mut World, [x, y, z]: Pos, pad: u32) {
    for a in -3..=3 {
        for b in -3..=3 {
            w.blocks.insert([x + a, y, z + b], state(1));
        }
    }
    w.blocks.insert([x, y, z], state(pad));
}

fn stack() -> Compound {
    let item = Compound::from([
        ("Slot".into(), Tag::Byte(26)),
        ("id".into(), Tag::String("minecraft:gold_ingot".into())),
        ("count".into(), Tag::Int(12)),
    ]);
    Compound::from([
        ("Items".into(), Tag::List(vec![Tag::Compound(item)])),
        ("CustomName".into(), Tag::String("Expedition".into())),
    ])
}

fn full() -> Compound {
    Compound::from([("FuelQE".into(), Tag::Int(4000))])
}

fn pilot(chart: u32) -> ItemStack {
    ItemStack::of(api::__private::parts_installation::item_key(chart))
}

fn launch_site() -> World {
    let mut w = World::default();
    w.online.push(api::__private::game::player_ref(
        api::EntityRef::new(api::WorldEpoch::new(1), 7),
        7,
    ));
    w.feet = Some([21.5, 65., 14.5]);
    floor(&mut w, BASE, 168);
    for (pos, i) in [
        ([21, 65, 12], 169),
        (SEAT, 170),
        (TANK, 173),
        (BAY, 174),
        ([21, 65, 11], 175),
    ] {
        w.blocks.insert(pos, state(i));
    }
    w.contents.insert(SEAT, Compound::new());
    w.contents.insert(TANK, full());
    w.contents.insert(BAY, stack());
    w.held = Some(pilot(100));
    load(&w);
    w
}

fn step(w: &mut World, id: u64, tick: u64) {
    {
        let mut s = lock();
        let v = s.vessels.get_mut(&id).unwrap();
        let drive = v.take_drive(None);
        let floor = |p: Pos| -> &[[f64; 6]] {
            if p[1] <= 64 {
                &[[0., 0., 0., 1., 1., 1.]]
            } else {
                &[]
            }
        };
        v.telemetry = aeronautics_physics::step_vessels_with_drives(
            &mut [&mut v.body],
            &[drive],
            0.05,
            &floor,
        )[0];
    }
    let level = w.level(w.active.unwrap_or(DIM)).unwrap();
    rocket::tick(w, level, id, tick);
}

fn climb(w: &mut World, id: u64, destination: &str) {
    for tick in 0..200 {
        step(w, id, tick);
        if w.transit.is_some() {
            break;
        }
    }
    assert!(lock().vessels[&id].body.position[1] >= 91.);
    assert_eq!(w.transit.as_ref().unwrap().0, destination);
    assert!(disassemble_vessel(w, id, None).is_err());
}

fn enter(w: &mut World, to: &'static str) {
    let from = w.active.unwrap_or(DIM);
    w.active = Some(to);
    let (queued, pos) = w.transit.take().unwrap();
    assert_eq!(queued, to);
    w.feet = Some(pos);
    rocket::arrived(w, 7, from, to);
}

fn land(w: &mut World, id: u64) {
    for tick in 0..250 {
        step(w, id, tick);
        if !lock().vessels.contains_key(&id) {
            return;
        }
    }
    panic!("rocket did not land");
}

#[test]
fn moon_round_trip_moves_one_ship_spends_once_and_preserves_the_last_cargo_slot_across_a_restart() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = launch_site();
    let (id, count) = assemble_at(&mut w, DIM, SEAT, Some(7)).unwrap();
    assert_eq!(count, 5);
    assert_eq!(w.blocks[&BASE], state(168));
    assert_eq!(w.blocks[&BAY], state(0));
    assert!(!w.contents.contains_key(&BAY));
    climb(&mut w, id, MOON);
    // An unrelated dimension event cannot claim the pending ship.
    rocket::arrived(&mut w, 8, DIM, MOON);
    assert_eq!(lock().vessels[&id].dimension, DIM);
    floor(&mut w, [8, 64, 8], 176);
    enter(&mut w, MOON);
    assert_eq!(lock().vessels[&id].dimension, MOON);
    assert!(lock().pilots.is_empty());
    clear();
    load(&w);
    land(&mut w, id);
    assert_eq!(w.contents[&[9, 66, 8]], stack());
    assert_eq!(fuel(&w.contents[&[8, 66, 8]]), 0);
    assert_eq!(w.blocks[&[8, 66, 8]], state(171));
    clear();
    load(&w);
    let (id, _) = assemble_at(&mut w, MOON, [8, 67, 8], Some(7)).unwrap();
    climb(&mut w, id, DIM);
    enter(&mut w, DIM);
    land(&mut w, id);
    assert_eq!(w.contents[&BAY], stack());
    assert_eq!(fuel(&w.contents[&TANK]), 0);
    assert!(!w.contents[&SEAT].contains_key(&"ReturnPad".into()));
    assert_eq!(w.blocks[&[9, 66, 8]], state(0));
    assert!(lock().vessels.is_empty());
    clear();
}

#[test]
fn a_slow_world_load_can_release_the_helm_without_aborting_or_rebilling_the_trip() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = launch_site();
    let (id, _) = assemble_at(&mut w, DIM, SEAT, Some(7)).unwrap();
    climb(&mut w, id, MOON);
    // The server has swapped the player to a new level. Its arrival hook
    // won't run until all destination chunks surrounding the pad are lit.
    assert_eq!(lock().expire_controls(DIM, |_| false).len(), 1);
    assert!(lock().sit(8, DIM, id, [0; 3]).is_err());
    assert!(lock().board(8, DIM, id, [0; 3]).is_err());
    for tick in 0..300 {
        step(&mut w, id, tick);
    }
    let y = lock().vessels[&id].body.position[1];
    assert!(
        (y - 91.).abs() < 0.25,
        "expected a stationary hold at 91, got {y}"
    );
    assert!(lock().pilots.is_empty());
    assert_eq!(w.blocks[&SEAT], state(0));
    save(&w);
    clear();
    load(&w);
    floor(&mut w, [8, 64, 8], 176);
    enter(&mut w, MOON);
    rocket::arrived(&mut w, 7, DIM, MOON);
    assert_eq!(lock().vessels.len(), 1);
    assert_eq!(lock().vessels[&id].dimension, MOON);
    land(&mut w, id);
    assert_eq!(w.contents[&[9, 66, 8]], stack());
    assert_eq!(fuel(&w.contents[&[8, 66, 8]]), 0);
    assert_eq!(w.blocks[&SEAT], state(0));
    clear();
}

#[test]
fn an_accepted_request_vetoed_later_brings_the_pilot_and_original_payload_down() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = launch_site();
    let (id, _) = assemble_at(&mut w, DIM, SEAT, Some(7)).unwrap();
    climb(&mut w, id, MOON);
    w.transit = None;
    land(&mut w, id);
    assert_eq!(w.feet, Some([21.5, 65., 14.5]));
    assert_eq!(w.contents[&TANK], full());
    assert_eq!(w.contents[&BAY], stack());
    assert!(lock().pilots.is_empty());
    clear();
}

#[test]
fn missing_engine_overhead_block_and_insufficient_fuel_fail_before_lifting_anything() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = launch_site();
    w.blocks.remove(&[21, 65, 12]);
    assert!(assemble_at(&mut w, DIM, SEAT, Some(7)).is_err());
    w.blocks.insert([21, 65, 12], state(169));
    w.blocks.insert([22, 77, 12], state(1));
    assert!(assemble_at(&mut w, DIM, SEAT, Some(7)).is_err());
    w.blocks.remove(&[22, 77, 12]);
    w.held = Some(pilot(101));
    assert!(assemble_at(&mut w, DIM, SEAT, Some(7)).is_err());
    assert_eq!(w.contents[&TANK], full());
    assert_eq!(w.contents[&BAY], stack());
    assert!(lock().vessels.is_empty());
    w.blocks.insert([20, 66, 12], state(173));
    w.contents.insert([20, 66, 12], full());
    let (id, _) = assemble_at(&mut w, DIM, SEAT, Some(7)).unwrap();
    climb(&mut w, id, BELT);
    floor(&mut w, [8, 64, 8], 176);
    enter(&mut w, BELT);
    land(&mut w, id);
    for x in [7, 8] {
        assert_eq!(fuel(&w.contents[&[x, 66, 8]]), 0);
    }
    clear();
}

#[test]
fn blocked_destination_rolls_back_the_trip_without_overwriting_a_block_or_debiting_fuel() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = launch_site();
    let (id, _) = assemble_at(&mut w, DIM, SEAT, Some(7)).unwrap();
    climb(&mut w, id, MOON);
    floor(&mut w, [8, 64, 8], 176);
    w.blocks.insert([8, 70, 8], state(5));
    enter(&mut w, MOON);
    assert_eq!(lock().vessels[&id].dimension, DIM);
    assert_eq!(w.blocks[&[8, 70, 8]], state(5));
    enter(&mut w, DIM);
    land(&mut w, id);
    assert_eq!(w.contents[&BAY], stack());
    assert_eq!(w.contents[&TANK], full());
    clear();
}

#[test]
fn manual_burn_uses_the_pilots_tank_and_releases_on_braking_at_the_pad() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = launch_site();
    w.held = None;
    let (id, _) = assemble_at(&mut w, DIM, SEAT, Some(7)).unwrap();
    for tick in 0..40 {
        lock().controls(
            7,
            DIM,
            id,
            PilotInput {
                vertical: 1.,
                ..Default::default()
            },
        );
        step(&mut w, id, tick);
    }
    assert!(lock().vessels[&id].body.position[1] > 76.);
    for tick in 40..260 {
        lock().controls(
            7,
            DIM,
            id,
            PilotInput {
                vertical: -1.,
                ..Default::default()
            },
        );
        step(&mut w, id, tick);
        if lock().vessels[&id].body.grounded {
            break;
        }
    }
    assert!(lock().vessels[&id].body.grounded);
    w.feet = Some([21.5, 67.56, 12.5]);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.feet, Some([21.5, 65., 14.5]));
    assert_eq!(w.blocks[&TANK], state(172));
    assert!((1..4000).contains(&fuel(&w.contents[&TANK])));
    assert_eq!(w.contents[&BAY], stack());
    assert_eq!(w.transit, None);
    clear();
}

#[test]
fn braking_a_guided_climb_lands_the_hull_and_lets_the_pilot_out_with_a_full_tank() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = launch_site();
    let (id, _) = assemble_at(&mut w, DIM, SEAT, Some(7)).unwrap();
    for tick in 0..55 {
        step(&mut w, id, tick);
    }
    let altitude = lock().vessels[&id].body.position[1];
    assert!(altitude > 72.);
    w.feet = Some([21.5, altitude + 0.56, 12.5]);
    lock().controls(
        7,
        DIM,
        id,
        PilotInput {
            brake: true,
            ..Default::default()
        },
    );
    land(&mut w, id);
    assert_eq!(w.feet, Some([21.5, 65., 14.5]));
    assert!(w.transit.is_none());
    assert_eq!(w.contents[&TANK], full());
    assert_eq!(w.contents[&BAY], stack());
    assert_eq!(w.blocks[&SEAT], state(170));
    assert!(lock().pilots.is_empty());
    clear();
}
