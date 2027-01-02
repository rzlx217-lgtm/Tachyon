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

// Include the recovered side hardware. An infinite floor alone misses
// edge contacts between a descending deck and a parked booster's clamps.
fn terrain(w: &World, p: Pos) -> &'static [[f64; 6]] {
    if p[1] <= 64 || w.blocks.get(&p).is_some_and(|&id| id != state(0)) {
        &[[0., 0., 0., 1., 1., 1.]]
    } else {
        &[]
    }
}

fn step(w: &mut World, id: u64, tick: u64) {
    {
        let mut s = lock();
        let v = s.vessels.get_mut(&id).unwrap();
        let drive = v.take_drive(None);
        let floor = |p| terrain(w, p);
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
    for tick in 0..900 {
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
    let (queued, pos) = w
        .transit
        .take()
        .unwrap_or_else(|| panic!("no handoff from {from} to {to}"));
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
    w.held = None;
    let ticket = w.contents.insert([8, 67, 8], Compound::new()).unwrap();
    assert!(assemble_at(&mut w, MOON, [8, 67, 8], Some(7)).is_err());
    assert_eq!(w.contents[&[9, 66, 8]], stack());
    w.contents.insert([8, 67, 8], ticket);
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
fn a_new_obstacle_cannot_turn_an_early_contact_into_a_successful_landing() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = launch_site();
    let (id, _) = assemble_at(&mut w, DIM, SEAT, Some(7)).unwrap();
    for t in 0..55 {
        step(&mut w, id, t);
    }
    let obstacle = b::at(BASE, [0, 4, 0]);
    w.blocks.insert(obstacle, state(1));
    lock().controls(
        7,
        DIM,
        id,
        PilotInput {
            brake: true,
            ..Default::default()
        },
    );
    for t in 55..205 {
        step(&mut w, id, t);
    }
    assert!(lock().vessels[&id].body.grounded);
    assert_eq!(w.blocks[&obstacle], state(1));
    assert_eq!(w.blocks[&SEAT], state(0));
    w.blocks.insert(obstacle, state(0));
    land(&mut w, id);
    assert_eq!(w.blocks[&SEAT], state(170));
    assert_eq!(w.contents[&BAY], stack());
    assert_eq!(w.contents[&TANK], full());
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

use mod_quantum_voyages::rocket::blueprint as b;

fn apron(w: &mut World, [x, y, z]: Pos, code: u32) {
    for dx in -10..=10 {
        for dz in -10..=10 {
            w.blocks.insert([x + dx, y, z + dz], state(1));
        }
    }
    w.blocks.insert([x, y, z], state(code));
}

fn heavy_site() -> World {
    drawing_site(include_str!("../../../../docs/tachyon/Garuda-36.json"))
}

fn drawing_site(input: &str) -> World {
    let mut w = launch_site();
    w.blocks.clear();
    w.contents.clear();
    apron(&mut w, BASE, 168);
    let drawing: serde_json::Value = serde_json::from_str(input).unwrap();
    for (y, layer) in drawing["layers"].as_array().unwrap().iter().enumerate() {
        for (z, row) in layer.as_array().unwrap().iter().enumerate() {
            for (x, symbol) in row.as_str().unwrap().chars().enumerate() {
                if symbol == '.' {
                    continue;
                }
                let name = drawing["parts"][symbol.to_string()].as_str().unwrap();
                let part = format!("create_quantum:{name}");
                let pos = b::at(BASE, [x as i32 - 7, y as i32 + 1, z as i32 - 7]);
                let n = match part.as_str() {
                    mod_quantum_voyages::rocket::TANK => {
                        w.contents.insert(pos, full());
                        173
                    }
                    mod_quantum_voyages::rocket::CARGO => {
                        w.contents.insert(pos, stack());
                        174
                    }
                    mod_quantum_voyages::rocket::COCKPIT => {
                        w.contents.insert(pos, Compound::new());
                        170
                    }
                    _ if part.starts_with(b::SLOPE) => 186,
                    _ => STATES.iter().position(|&name| name == part).unwrap() as u32,
                };
                w.blocks.insert(pos, state(n));
            }
        }
    }
    w.feet = Some([21.5, 65., 17.5]);
    w
}

fn nav(w: &mut World, id: u64, action: u8) {
    let pkt = crate::net::PilotPacket {
        vessel_id: id,
        action,
        input: PilotInput::default(),
    };
    let _ = w;
    rocket::action(pkt.vessel_id, pkt.action);
}

fn big_seat(p: Pos) -> Pos {
    b::at(p, [0, 36, 0])
}

#[test]
fn garuda_inspection_requires_a_clear_duct_and_real_seams_without_moving_or_repairing_a_single_block()
 {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = heavy_site();
    let player = w.online[0];
    let level = w.level(DIM).unwrap();
    let count = w.blocks.len();
    let pos = b::at(BASE, [0, 2, 3]);
    assert!(rocket::ground_click(
        &mut w,
        level,
        player,
        pos,
        b::COMPUTER,
        ""
    ));
    assert_eq!(w.blocks.len(), count);
    let at = b::at(BASE, [0, 2, 0]);
    w.blocks.remove(&at);
    assert!(assemble_at(&mut w, DIM, big_seat(BASE), Some(7)).is_err());
    assert!(!w.blocks.contains_key(&at));
    assert!(lock().vessels.is_empty());
    w.blocks.insert(at, state(177));
    let bridge = b::at(BASE, [4, 7, 0]);
    w.blocks.insert(bridge, state(178));
    assert!(assemble_at(&mut w, DIM, big_seat(BASE), Some(7)).is_err());
    assert_eq!(w.blocks[&bridge], state(178));
    w.blocks.remove(&bridge);
    let obstacle = b::at(BASE, [-7, 34, 0]);
    w.blocks.insert(obstacle, state(1));
    assert!(assemble_at(&mut w, DIM, big_seat(BASE), Some(7)).is_err());
    w.blocks.remove(&obstacle);
    assert!(lock().vessels.is_empty());
    let tank = b::at(BASE, [0, 5, 0]);
    let drive = b::at(BASE, [0, -1, 0]);
    w.contents
        .insert(tank, Compound::from([("FuelQE".into(), Tag::Int(500))]));
    w.blocks.insert(tank, state(172));
    w.blocks.insert(drive, state(185));
    w.contents.insert(
        drive,
        Compound::from([("QuantumCharge".into(), Tag::Int(8_000 * 256))]),
    );
    assert!(rocket::ground_click(
        &mut w,
        level,
        player,
        pos,
        b::COMPUTER,
        "create:wrench"
    ));
    assert_eq!(fuel(&w.contents[&tank]), 4000);
    assert_eq!(w.blocks[&tank], state(173));
    assert_eq!(
        w.contents[&drive][&"QuantumCharge".into()],
        Tag::Int(4500 * 256)
    );
    clear();
}

#[test]
fn the_computer_opens_one_screen_with_the_rating_or_the_first_fault() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = heavy_site();
    let level = w.level(DIM).unwrap();
    let player = w.online[0];
    let pos = b::at(BASE, [0, 2, 3]);
    let read = |w: &mut World| {
        w.sent.clear();
        assert!(rocket::ground_click(w, level, player, pos, b::COMPUTER, ""));
        let mut screens =
            w.sent
                .iter()
                .filter_map(|(_, bytes)| match ServerMsg::decode(&bytes.0) {
                    Some(ServerMsg::OpenFlightComputer(s)) => Some(*s),
                    _ => None,
                });
        let screen = screens.next().expect("a screen");
        assert!(screens.next().is_none());
        screen
    };
    let clear_to_fly = read(&mut w);
    assert_eq!(clear_to_fly.notice, None);
    assert_eq!(clear_to_fly.hull.len(), 1055);
    assert_eq!(clear_to_fly.size, [15, 36, 7]);
    let rating = clear_to_fly.rating.unwrap();
    assert!(rating.lift[0] >= rating.lift[1] && rating.margin > 0);
    assert_eq!((rating.fuel, rating.fare), ([32_000; 2], 16_000));
    assert_eq!((rating.lower, clear_to_fly.parts[6]), (None, 2));

    // A sound hull beside a missing pad keeps its rating and names the block.
    let pad = w.blocks.remove(&BASE).unwrap();
    let grounded = read(&mut w);
    assert!(grounded.rating.is_some());
    let notice = grounded.notice.unwrap();
    assert_eq!(notice.key, "create_quantum.rocket.pad_at");
    assert_eq!(notice.args, BASE.map(|n| n.to_string()));
    w.blocks.insert(BASE, pad);

    // A panel in place of a chamber breaks the structure. It still has parts to
    // count, but no rating to show.
    w.blocks.insert(b::at(BASE, [0, 2, 0]), state(178));
    let broken = read(&mut w);
    assert!(broken.rating.is_none() && broken.notice.is_some());
    assert_eq!(broken.parts[2] + 1, clear_to_fly.parts[2]);
    assert!(lock().vessels.is_empty());
    clear();
}

#[test]
fn garuda_separates_real_recoverable_boosters_orbits_reloads_and_brings_the_core_back() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = heavy_site();
    let original = w.blocks.clone();
    let (id, count) = assemble_at(&mut w, DIM, big_seat(BASE), Some(7)).unwrap();
    assert!(count > 1000);
    let mass = lock().vessels[&id].body.mass.total_mass;
    assert!(mass > 15000. && mass <= 24000., "mass {mass}");
    for t in 0..10 {
        step(&mut w, id, t);
    }
    assert!(lock().vessels[&id].body.grounded);
    nav(&mut w, id, crate::net::ACTION_LAUNCH);
    nav(&mut w, id, crate::net::ACTION_STAGE);
    for t in 0..320 {
        step(&mut w, id, t);
        if lock().vessels[&id].body.position[1] > 113. {
            break;
        }
    }
    assert_eq!(lock().vessels.len(), 1);
    nav(&mut w, id, crate::net::ACTION_STAGE);
    step(&mut w, id, 322);
    let sides: Vec<_> = lock()
        .vessels
        .keys()
        .copied()
        .filter(|v| *v != id)
        .collect();
    assert_eq!(sides.len(), 2);
    let part_count: usize = lock().vessels.values().map(|v| v.cargo.len()).sum();
    assert_eq!(part_count, count);
    for side in sides {
        land(&mut w, side);
    }
    for x in [-6, 6] {
        assert_eq!(w.blocks[&b::at(BASE, [x, 1, 0])], state(169));
    }
    climb(&mut w, id, b::ORBIT);
    let ground = w.blocks.clone();
    w.blocks.clear();
    apron(&mut w, b::DOCK, 176);
    enter(&mut w, b::ORBIT);
    assert_eq!(lock().pilots[&7], id);
    assert_eq!(lock().vessels[&id].dimension, b::ORBIT);
    assert_eq!(
        lock().vessels[&id]
            .cargo
            .iter()
            .filter(|c| c.state.contains("fuel=full"))
            .count(),
        8
    );
    save(&w);
    clear();
    load(&w);
    step(&mut w, id, 1);
    assert_eq!(lock().pilots[&7], id);
    nav(&mut w, id, crate::net::ACTION_STAGE);
    step(&mut w, id, 2);
    assert!(w.transit.is_none());
    nav(&mut w, id, crate::net::ACTION_ASSIST);
    reach_berth(&mut w, id, MOON);
    let bay = b::at(b::BERTH, [1, 3, 3]);
    assert_eq!(w.contents[&bay], stack());
    assert_eq!(w.feet, Some([8.5, 65., -18.5]));
    let nbt = &w.contents[&big_seat(b::BERTH)];
    assert_eq!(nbt[&"ReturnPad".into()], Tag::IntArray(BASE.to_vec()));
    w.held = None;
    let (id, core_count) = assemble_at(&mut w, MOON, big_seat(b::BERTH), Some(7)).unwrap();
    assert!(core_count < count);
    assert_eq!(panel(id).mode, crate::net::FlightMode::Pad);
    nav(&mut w, id, crate::net::ACTION_ASSIST);
    for tick in 0..1070 {
        step(&mut w, id, tick);
        if w.transit.is_some() {
            break;
        }
    }
    w.blocks.clear();
    apron(&mut w, b::DOCK, 176);
    enter(&mut w, b::ORBIT);
    w.blocks = ground;
    reach_berth(&mut w, id, DIM);
    assert_eq!(w.contents[&b::at(BASE, [1, 3, 3])], stack());
    assert_eq!(w.feet, Some([21.5, 65., 17.5]));
    assert!(lock().vessels.is_empty());
    for (pos, block) in original {
        if block == state(173) {
            continue;
        }
        assert_eq!(w.blocks[&pos], block, "missing at {pos:?}");
    }
    clear();
}

fn reach_berth(w: &mut World, id: u64, dest: &'static str) {
    let level = w.level(b::ORBIT).unwrap();
    // Coasting changes the local inertial frame, not the surface collider.
    for t in 0..2000 {
        lock().vessels.get_mut(&id).unwrap().take_drive(None);
        rocket::tick(w, level, id, t);
        if w.transit.is_some() {
            break;
        }
    }
    if dest != DIM {
        w.blocks.clear();
        apron(w, b::BERTH, 176);
    }
    enter(w, dest);
    assert_eq!(lock().pilots[&7], id);
    land(w, id);
}

#[test]
fn glued_glass_and_iron_follow_the_correct_stage_and_return_from_the_belt() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = heavy_site();
    w.held = Some(pilot(101));
    let glass = state(
        STATES
            .iter()
            .position(|&id| id == "minecraft:glass")
            .unwrap() as u32,
    );
    let skins = [
        ([3, 25, 0], glass),
        ([-7, 10, 0], state(5)),
        ([7, 10, 0], state(5)),
    ];
    let mut glue = GlueSet::default();
    for (offset, material) in skins {
        let at = b::at(BASE, offset);
        assert_eq!(w.blocks.insert(at, material), Some(state(178)));
        glue.add(GlueBox::span(at, b::at(at, [0, 1, 0])));
    }
    // Contact alone never lifts ordinary blocks out of the world.
    assert!(assemble_at(&mut w, DIM, big_seat(BASE), Some(7)).is_err());
    mod_create::write_super_glue(&mut w, &glue).unwrap();
    let (id, count) = assemble_at(&mut w, DIM, big_seat(BASE), Some(7)).unwrap();
    assert_eq!(count, 1055);
    assert!(
        mod_create::read_super_glue(&mut w)
            .unwrap()
            .boxes
            .is_empty()
    );
    nav(&mut w, id, crate::net::ACTION_ASSIST);
    for t in 0..1070 {
        step(&mut w, id, t);
        if w.transit.is_some() {
            break;
        }
    }
    let sides: Vec<_> = lock()
        .vessels
        .keys()
        .copied()
        .filter(|&i| i != id)
        .collect();
    assert_eq!(sides.len(), 2);
    for side in sides {
        land(&mut w, side);
    }
    assert_eq!(mod_create::read_super_glue(&mut w).unwrap().boxes.len(), 2);
    let ground = w.blocks.clone();
    w.blocks.clear();
    apron(&mut w, b::DOCK, 176);
    enter(&mut w, b::ORBIT);
    reach_berth(&mut w, id, BELT);
    let pane = b::at(b::BERTH, [3, 25, 0]);
    assert_eq!(w.blocks[&pane], glass);
    assert!(
        mod_create::read_super_glue(&mut w)
            .unwrap()
            .boxes
            .iter()
            .any(|g| g.contains(pane))
    );
    let (id, core) = assemble_at(&mut w, BELT, big_seat(b::BERTH), Some(7)).unwrap();
    assert_eq!(core, 765);
    nav(&mut w, id, crate::net::ACTION_ASSIST);
    for t in 0..1150 {
        step(&mut w, id, t);
        if w.transit.is_some() {
            break;
        }
    }
    w.blocks.clear();
    apron(&mut w, b::DOCK, 176);
    enter(&mut w, b::ORBIT);
    w.blocks = ground;
    reach_berth(&mut w, id, DIM);
    let restored = mod_create::read_super_glue(&mut w).unwrap();
    for (offset, material) in skins {
        let pos = b::at(BASE, offset);
        assert_eq!(w.blocks[&pos], material);
        assert!(
            restored
                .boxes
                .iter()
                .any(|g| g.contains(pos) && g.contains(b::at(pos, [0, 1, 0])))
        );
    }
    clear();
}

// A small, independently built demonstrator. Both vertical stages have a
// complete engine and tank. Only the lower feed runs through the side clamps.
fn tandem() -> World {
    let mut w = launch_site();
    w.blocks.clear();
    w.contents.clear();
    apron(&mut w, BASE, 168);
    for y in 1..=18 {
        let p = b::at(BASE, [0, y, 0]);
        let k = match y {
            1 | 10 => 169,
            2 | 11 => 177,
            3 | 12 => {
                w.contents.insert(p, full());
                173
            }
            9 => 187,
            18 => {
                w.contents.insert(p, Compound::new());
                170
            }
            _ => 178,
        };
        w.blocks.insert(p, state(k));
    }
    for dx in [-1, 1] {
        w.blocks.insert(b::at(BASE, [dx, 2, 0]), state(182));
        for y in 1..=7 {
            let n = match y {
                1 => 169,
                2 => 177,
                _ => 178,
            };
            w.blocks.insert(b::at(BASE, [dx * 2, y, 0]), state(n));
        }
        w.blocks.insert(b::at(BASE, [0, 13, dx]), state(188));
        let box_pos = b::at(BASE, [0, 14, dx]);
        w.blocks.insert(box_pos, state(189));
        w.contents.insert(box_pos, stack());
    }
    w
}

#[test]
fn independent_feeds_and_a_real_release_plane_are_required_before_liftoff() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = tandem();
    let seat = b::at(BASE, [0, 18, 0]);
    let ring = b::at(BASE, [0, 9, 0]);
    w.blocks.insert(ring, state(178));
    assert!(assemble_at(&mut w, DIM, seat, Some(7)).is_err());
    w.blocks.insert(ring, state(187));
    // A panel bridging the two stages prevents a clean separation.
    let bridge = b::at(ring, [1, 0, 0]);
    w.blocks.insert(bridge, state(178));
    assert!(assemble_at(&mut w, DIM, seat, Some(7)).is_err());
    w.blocks.remove(&bridge);
    // A spare full tank cannot satisfy the other stage across a dry coupling.
    for (empty, spare) in [(3, 12), (12, 3)] {
        let spent = b::at(BASE, [0, empty, 0]);
        let extra = b::at(BASE, [0, spare, 1]);
        w.contents.insert(spent, Compound::new());
        w.blocks.insert(spent, state(171));
        w.contents.insert(extra, full());
        w.blocks.insert(extra, state(173));
        assert!(assemble_at(&mut w, DIM, seat, Some(7)).is_err());
        assert_eq!(w.contents[&extra], full());
        w.contents.remove(&extra);
        w.blocks.remove(&extra);
        w.contents.insert(spent, full());
        w.blocks.insert(spent, state(173));
    }
    assert!(lock().vessels.is_empty());
    assert_eq!(w.blocks[&seat], state(170));
    assert!(assemble_at(&mut w, DIM, seat, Some(7)).is_ok());
    clear();
}

#[test]
fn separate_boosters_then_lower_stage_exchange_a_shulker_and_dock_again() {
    use crate::net::{ACTION_ASSIST, ACTION_LAUNCH, ACTION_STAGE, FlightMode};
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = tandem();
    let seat = b::at(BASE, [0, 18, 0]);
    let (id, n) = assemble_at(&mut w, DIM, seat, Some(7)).unwrap();
    assert_eq!(n, 38);
    nav(&mut w, id, ACTION_LAUNCH);
    for t in 0..400 {
        step(&mut w, id, t);
        if panel(id).mode == FlightMode::Separate {
            break;
        }
    }
    assert_eq!(panel(id).mode, FlightMode::Separate);
    nav(&mut w, id, ACTION_STAGE);
    step(&mut w, id, 401);
    let sides: Vec<_> = lock()
        .vessels
        .keys()
        .copied()
        .filter(|&n| n != id)
        .collect();
    assert_eq!(sides.len(), 2);
    for side in sides {
        land(&mut w, side);
    }
    nav(&mut w, id, ACTION_STAGE);
    step(&mut w, id, 402);
    assert_eq!(lock().vessels.len(), 1);
    for t in 403..620 {
        if panel(id).mode == FlightMode::Interstage {
            break;
        }
        lock().controls(
            7,
            DIM,
            id,
            PilotInput {
                vertical: 1.,
                ..Default::default()
            },
        );
        step(&mut w, id, t);
    }
    assert_eq!(panel(id).mode, FlightMode::Interstage);
    let read = rocket::readout(&lock().vessels[&id]).unwrap();
    assert_eq!(ServerMsg::decode(&read.encode()), Some(read));
    nav(&mut w, id, ACTION_STAGE);
    step(&mut w, id, 621);
    assert_eq!(panel(id).mode, FlightMode::Recovering);
    let base = {
        let s = lock();
        assert_eq!(s.vessels.len(), 2);
        let low = s.vessels.values().find(|v| v.body.id != id).unwrap();
        assert_eq!(low.body.blocks.len(), 9);
        assert_eq!(s.vessels[&id].body.blocks.len(), 13);
        assert!(low.pilot.is_none());
        low.body.id
    };
    // Leave the carrier waiting while the pad refuses the first attempt to
    // restore the coupling. The next attempt should complete without re-billing.
    let cradle = b::at(BASE, [0, 9, 0]);
    w.refuse_block = Some(cradle);
    let mut retried = false;
    for t in 622..1622 {
        if lock().vessels.contains_key(&base) {
            step(&mut w, base, t);
            if !retried && lock().vessels.get(&base).is_some_and(|v| v.body.grounded) {
                assert_ne!(w.blocks.get(&cradle), Some(&state(187)));
                assert_eq!(panel(id).mode, FlightMode::Recovering);
                assert!(w.transit.is_none());
                w.refuse_block = None;
                retried = true;
            }
        }
        step(&mut w, id, t);
        if w.transit.is_some() {
            break;
        }
    }
    assert!(retried);
    assert_eq!(w.blocks[&cradle], state(187));
    assert_eq!(fuel(&w.contents[&b::at(BASE, [0, 3, 0])]), 0);
    let ground = w.blocks.clone();
    let lower_tank = w.contents[&b::at(BASE, [0, 3, 0])].clone();
    w.blocks.clear();
    apron(&mut w, b::DOCK, 176);
    enter(&mut w, b::ORBIT);
    nav(&mut w, id, ACTION_ASSIST);
    reach_berth(&mut w, id, MOON);
    let seat_away = b::at(b::BERTH, [0, 9, 0]);
    let rack_box = b::at(b::BERTH, [0, 5, 1]);
    assert_eq!(w.blocks[&rack_box], state(189));
    assert_eq!(w.contents[&rack_box], stack());
    assert_eq!(
        w.contents[&seat_away][&"ReturnCoupler".into()],
        Tag::Byte(1)
    );
    assert_eq!(fuel(&w.contents[&b::at(b::BERTH, [0, 3, 0])]), 0);
    // Exchange one sealed pallet between trips. It must change the mass,
    // preserve the replacement's exact contents and occupy the same rack.
    let replacement = Compound::from([("Items".into(), Tag::List(vec![]))]);
    w.blocks.insert(rack_box, state(190));
    w.contents.insert(rack_box, replacement.clone());
    let (id, n) = assemble_at(&mut w, MOON, seat_away, Some(7)).unwrap();
    assert_eq!(n, 13);
    assert_eq!(
        lock().vessels[&id]
            .body
            .blocks
            .iter()
            .map(|c| c.payload_kg)
            .sum::<u32>(),
        12
    );
    nav(&mut w, id, ACTION_ASSIST);
    for t in 0..900 {
        step(&mut w, id, t);
        if w.transit.is_some() {
            break;
        }
    }
    w.blocks.clear();
    apron(&mut w, b::DOCK, 176);
    enter(&mut w, b::ORBIT);
    w.blocks = ground;
    w.contents.insert(b::at(BASE, [0, 3, 0]), lower_tank);
    reach_berth(&mut w, id, DIM);
    assert_eq!(w.blocks[&seat], state(170));
    assert_eq!(w.blocks[&b::at(BASE, [0, 14, 1])], state(190));
    assert_eq!(w.contents[&b::at(BASE, [0, 14, 1])], replacement);
    assert_eq!(w.contents[&b::at(BASE, [0, 14, -1])], stack());
    assert_eq!(w.feet, Some([21.5, 65., 15.5]));
    for dx in [-2, 0, 2] {
        assert_eq!(w.blocks[&b::at(BASE, [dx, 1, 0])], state(169));
    }
    assert!(lock().vessels.is_empty());
    clear();
}

const CUSTOM_SEAT: Pos = [21, 75, 12];

/// A twin-engine truss with outboard cargo and an empty centreline at the
/// engine deck. It shares no layer with the large demonstration airframe.
fn truss() -> World {
    let mut w = launch_site();
    w.blocks.clear();
    w.contents.clear();
    apron(&mut w, BASE, 168);
    w.blocks.insert(CUSTOM_SEAT, state(170));
    w.contents.insert(CUSTOM_SEAT, Compound::new());
    for y in 4..11 {
        w.blocks.insert(b::at(BASE, [0, y, 0]), state(178));
    }
    for dx in [-1, 1] {
        for (y, block) in [(1, 169), (2, 177), (3, 179)] {
            w.blocks.insert(b::at(BASE, [dx, y, 0]), state(block));
        }
        let bay = b::at(BASE, [2 * dx, 3, 0]);
        w.blocks.insert(bay, state(174));
        w.contents.insert(bay, stack());
    }
    let tank = b::at(BASE, [0, 3, 0]);
    w.blocks.insert(tank, state(173));
    w.contents.insert(tank, full());
    w
}

fn panel(id: u64) -> crate::net::FlightPanel {
    let s = lock();
    let Some(ServerMsg::Rocket { readout, .. }) = rocket::readout(&s.vessels[&id]) else {
        panic!("missing instruments");
    };
    readout.flight.unwrap()
}

#[test]
fn a_heavy_engine_needs_its_four_outlets_and_moves_a_real_crew_seat() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = truss();
    for x in [-1, 1] {
        w.blocks.remove(&b::at(BASE, [x, 2, 0]));
        w.blocks.insert(b::at(BASE, [x, 1, 0]), state(193));
    }
    for (p, code) in [
        ([0, 1, 0], 192),
        ([0, 2, 0], 177),
        ([0, 1, -1], 193),
        ([1, 4, 0], 191),
        ([0, 4, 1], 183),
    ] {
        w.blocks.insert(b::at(BASE, p), state(code));
    }
    assert!(assemble_at(&mut w, DIM, CUSTOM_SEAT, Some(7)).is_err());
    w.blocks.insert(b::at(BASE, [0, 1, 1]), state(193));
    let (id, _) = assemble_at(&mut w, DIM, CUSTOM_SEAT, Some(7)).unwrap();
    {
        let s = lock();
        let v = &s.vessels[&id];
        let hatch = v.body.blocks.iter().find(|b| b.id == b::HATCH).unwrap();
        let eye = v.body.local_to_world(hatch.local.map(|x| x as f64 + 0.5));
        let (_, seat, _) = s.crew_station(DIM, eye, 5.).unwrap();
        let p = b::base(b::at(BASE, [1, 4, 0]), CUSTOM_SEAT);
        assert_eq!(seat, p);
        assert_eq!(
            crate::cabin::local(&v.snapshot(None), seat),
            Some([1.5, p[1] as f64 + 0.39, 0.5])
        );
        assert_eq!(crate::fx::plume::nozzles(&v.snapshot(None).blocks).len(), 5);
    }
    nav(&mut w, id, crate::net::ACTION_LAUNCH);
    for t in 0..220 {
        step(&mut w, id, t);
    }
    assert!(panel(id).height > 3.);
    clear();
}

#[test]
fn custom_truss_rejects_a_flat_profile_and_off_axis_cargo_but_balancing_the_load_works() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = truss();
    for dx in [-1, 1] {
        for r in 3..=6 {
            w.blocks.insert(b::at(BASE, [r * dx, 3, 0]), state(178));
        }
    }
    assert!(assemble_at(&mut w, DIM, CUSTOM_SEAT, Some(7)).is_err());
    assert!(lock().vessels.is_empty());
    for dx in [-1, 1] {
        for r in 3..=6 {
            w.blocks.remove(&b::at(BASE, [r * dx, 3, 0]));
        }
    }
    let loaded = Compound::from([(
        "Items".into(),
        Tag::List(
            (0..20)
                .map(|index| {
                    Tag::Compound(Compound::from([
                        ("Slot".into(), Tag::Byte(index)),
                        ("id".into(), Tag::String("minecraft:gold_ingot".into())),
                        ("count".into(), Tag::Int(64)),
                    ]))
                })
                .collect(),
        ),
    )]);
    w.contents.insert(b::at(BASE, [2, 3, 0]), loaded.clone());
    assert!(assemble_at(&mut w, DIM, CUSTOM_SEAT, Some(7)).is_err());
    assert_eq!(w.contents[&b::at(BASE, [2, 3, 0])], loaded);
    assert!(lock().vessels.is_empty());
    w.contents.insert(b::at(BASE, [-2, 3, 0]), loaded);
    let (id, _) = assemble_at(&mut w, DIM, CUSTOM_SEAT, Some(7)).unwrap();
    let total = lock().vessels[&id].body.mass.total_mass;
    assert!(
        total > 3500. && total < 4000.,
        "payload missing, total={total}"
    );
    nav(&mut w, id, crate::net::ACTION_LAUNCH);
    for t in 0..200 {
        step(&mut w, id, t);
    }
    assert!(panel(id).height > 4.);
    nav(&mut w, id, crate::net::ACTION_CUTOFF);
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
    assert_eq!(w.contents[&b::at(BASE, [0, 3, 0])], full());
    assert_eq!(w.blocks[&CUSTOM_SEAT], state(170));
    clear();
}

#[test]
fn a_manifold_feeds_the_chambers_where_a_hull_panel_leaves_them_dry() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = truss();
    let ducts = [-1, 1].map(|dx| b::at(BASE, [dx, 3, 0]));
    for p in ducts {
        w.blocks.insert(p, state(178));
    }
    assert!(assemble_at(&mut w, DIM, CUSTOM_SEAT, Some(7)).is_err());
    assert!(lock().vessels.is_empty());
    for p in ducts {
        w.blocks.insert(p, state(194));
    }
    let (id, _) = assemble_at(&mut w, DIM, CUSTOM_SEAT, Some(7)).unwrap();
    assert_eq!(panel(id).manifolds, 2);
    clear();
}

fn fly_to_orbit(w: &mut World) -> u64 {
    let (id, _) = assemble_at(w, DIM, CUSTOM_SEAT, Some(7)).unwrap();
    nav(w, id, crate::net::ACTION_LAUNCH);
    for t in 0..1070 {
        step(w, id, t);
        if w.transit.is_some() {
            break;
        }
    }
    apron(w, b::DOCK, 176);
    enter(w, b::ORBIT);
    assert!(!panel(id).assist);
    id
}

#[test]
fn steering_moves_the_hull_during_ascent_and_orbit_then_brakes_in_place() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = truss();
    let (id, _) = assemble_at(&mut w, DIM, CUSTOM_SEAT, Some(7)).unwrap();
    nav(&mut w, id, crate::net::ACTION_LAUNCH);
    let input = PilotInput {
        throttle: 1.,
        yaw: -1.,
        ..Default::default()
    };
    let mut moved = false;
    for t in 0..1070 {
        lock().controls(7, DIM, id, input);
        step(&mut w, id, t);
        if w.transit.is_some() {
            break;
        }
        let [x, z] = panel(id).offset;
        moved |= x > 4. && z < -4.;
    }
    assert!(moved);
    apron(&mut w, b::DOCK, 176);
    enter(&mut w, b::ORBIT);
    for t in 0..60 {
        lock().controls(
            7,
            b::ORBIT,
            id,
            PilotInput {
                vertical: 1.,
                ..input
            },
        );
        step(&mut w, id, t);
    }
    let p = panel(id);
    assert!(
        p.offset[0] > 5. && p.offset[1] < -5. && p.height > 5.,
        "{p:?}"
    );
    assert!(p.orbit.unwrap().remaining < aeronautics_physics::rocket::orbit::BUDGET);
    for t in 60..160 {
        lock().controls(7, b::ORBIT, id, PilotInput::default());
        step(&mut w, id, t);
    }
    assert!(panel(id).offset[0] > 5.);
    assert!(lock().vessels[&id].body.velocity[0].abs() < 0.05);
    clear();
}

#[test]
fn the_hull_rolls_with_the_stick_in_orbit_and_assist_levels_it_again() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = truss();
    let id = fly_to_orbit(&mut w);
    let up =
        || aeronautics_physics::quat_rotate(lock().vessels[&id].body.orientation, [0., 1., 0.]);
    let hold = |w: &mut World, ticks: std::ops::Range<u64>, input| {
        for t in ticks {
            lock().controls(7, b::ORBIT, id, input);
            step(w, id, t);
        }
    };
    hold(
        &mut w,
        0..55,
        PilotInput {
            roll: 1.,
            ..Default::default()
        },
    );
    assert!(up()[0] < -0.95, "{:?}", up());
    // Lying on its left side, "up" for the pilot is west for the map.
    let [before, _] = panel(id).offset;
    let climb = PilotInput {
        vertical: 1.,
        ..Default::default()
    };
    hold(&mut w, 55..115, climb);
    let p = panel(id);
    assert!(p.offset[0] < before - 5. && p.height.abs() < 2., "{p:?}");
    nav(&mut w, id, crate::net::ACTION_ASSIST);
    hold(&mut w, 115..175, PilotInput::default());
    assert!(up()[1] > 0.999, "{:?}", up());
    clear();
}

#[test]
fn a_full_height_nose_above_a_low_cockpit_can_park_and_depart_the_moon() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = truss();
    for y in 11..=46 {
        w.blocks.insert(b::at(BASE, [1, y, 0]), state(178));
    }
    let obstruction = b::at(CUSTOM_SEAT, [0, 2, 0]);
    w.blocks.insert(obstruction, state(178));
    assert!(assemble_at(&mut w, DIM, CUSTOM_SEAT, Some(7)).is_err());
    assert!(lock().vessels.is_empty());
    w.blocks.remove(&obstruction);
    let id = fly_to_orbit(&mut w);
    let tip = b::at(b::PARK, [1, 35, 0]);
    assert!(tip[1] > 160);
    assert_eq!(lock().vessels[&id].body.position, b::PARK.map(f64::from));
    nav(&mut w, id, crate::net::ACTION_ASSIST);
    reach_berth(&mut w, id, MOON);
    assert_eq!(w.blocks[&b::at(b::BERTH, [1, 46, 0])], state(178));
    let seat = b::at(b::BERTH, [0, 11, 0]);
    let (id, _) = assemble_at(&mut w, MOON, seat, Some(7)).unwrap();
    nav(&mut w, id, crate::net::ACTION_ASSIST);
    for tick in 0..1070 {
        step(&mut w, id, tick);
        if w.transit.is_some() {
            break;
        }
    }
    w.blocks.clear();
    apron(&mut w, b::DOCK, 176);
    enter(&mut w, b::ORBIT);
    w.blocks.clear();
    apron(&mut w, BASE, 168);
    reach_berth(&mut w, id, DIM);
    assert_eq!(w.blocks[&b::at(BASE, [1, 46, 0])], state(178));
    assert_eq!(w.contents[&b::at(BASE, [2, 3, 0])], stack());
    clear();
}

fn orbit_input(w: &mut World, id: u64, throttle: f32) {
    lock().controls(
        7,
        b::ORBIT,
        id,
        PilotInput {
            throttle,
            ..Default::default()
        },
    );
    let _ = lock().vessels.get_mut(&id).unwrap().take_drive(None);
    let level = w.level(b::ORBIT).unwrap();
    rocket::tick(w, level, id, 0);
}

#[test]
fn hand_flown_truss_can_raise_both_apses_transfer_and_brake_to_a_soft_landing() {
    use crate::net::*;
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = truss();
    let id = fly_to_orbit(&mut w);
    let orbit = || panel(id).orbit.unwrap();
    for _ in 0..100 {
        if orbit().track().apoapsis >= 1600. {
            break;
        }
        orbit_input(&mut w, id, 1.);
    }
    nav(&mut w, id, ACTION_STAGE);
    orbit_input(&mut w, id, 0.);
    assert!(w.transit.is_none());
    nav(&mut w, id, ACTION_WARP);
    for _ in 0..200 {
        if orbit().track().radial <= 0. {
            break;
        }
        orbit_input(&mut w, id, 0.);
    }
    for _ in 0..120 {
        if orbit().aligned() {
            break;
        }
        orbit_input(&mut w, id, 1.);
    }
    assert!(orbit().aligned() && !orbit().warp);
    assert!(orbit().remaining < aeronautics_physics::rocket::orbit::BUDGET);
    nav(&mut w, id, ACTION_STAGE);
    orbit_input(&mut w, id, 0.);
    apron(&mut w, b::BERTH, 176);
    enter(&mut w, MOON);
    for t in 0..30 {
        step(&mut w, id, t);
    }
    assert_eq!(panel(id).mode, FlightMode::Approach);
    assert!((panel(id).height - 28.).abs() < 0.08);
    let mut contact = 0.;
    let mut braking = false;
    for t in 30..700 {
        let f = panel(id);
        assert!(!f.assist);
        let vy = lock().vessels[&id].body.velocity[1];
        // The same C / Space taps as the player. Set a descent rate, then
        // trim around hover once the altimeter is in the landing zone.
        let rate = if f.height > 7. { -2.8 } else { -0.8 };
        let neutral = f64::from(f.hover);
        let target = (neutral + 2.6 * (rate - vy)).clamp(0., 100.);
        let delta = target - f64::from(f.throttle);
        let key = if delta > 0.6 {
            1.
        } else if delta < -0.6 {
            -1.
        } else {
            0.
        };
        braking |= key > 0. && vy < -0.4;
        if f.height <= 0.4 && vy < -0.15 {
            contact = vy;
        }
        lock().controls(
            7,
            MOON,
            id,
            PilotInput {
                vertical: key,
                ..Default::default()
            },
        );
        step(&mut w, id, t);
        if !lock().vessels.contains_key(&id) {
            break;
        }
    }
    assert!(braking && (-3. ..0.).contains(&contact), "vy {contact}");
    assert!(lock().vessels.is_empty());
    assert_eq!(w.contents[&b::at(b::BERTH, [2, 3, 0])], stack());
    assert_eq!(fuel(&w.contents[&b::at(b::BERTH, [0, 3, 0])]), 0);
    clear();
}

#[test]
fn a_refused_orbital_diversion_never_waives_the_original_fare() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = truss();
    let id = fly_to_orbit(&mut w);
    for _ in 0..15 {
        orbit_input(&mut w, id, 0.);
    }
    lock().controls(
        7,
        b::ORBIT,
        id,
        PilotInput {
            brake: true,
            ..Default::default()
        },
    );
    let _ = lock().vessels.get_mut(&id).unwrap().take_drive(None);
    let level = w.level(b::ORBIT).unwrap();
    rocket::tick(&mut w, level, id, 10);
    assert_eq!(w.transit.as_ref().unwrap().0, DIM);
    // Simulate a refusal after the server accepted the request.
    w.transit = None;
    for t in 1..=60 {
        let _ = lock().vessels.get_mut(&id).unwrap().take_drive(None);
        rocket::tick(&mut w, level, id, t);
    }
    assert!(panel(id).orbit.is_some());
    let held = panel(id).orbit.unwrap().position;
    for _ in 0..50 {
        lock().controls(
            7,
            b::ORBIT,
            id,
            PilotInput {
                brake: true,
                ..Default::default()
            },
        );
        lock().vessels.get_mut(&id).unwrap().take_drive(None);
        rocket::tick(&mut w, level, id, 0);
    }
    for _ in 0..100 {
        orbit_input(&mut w, id, 0.);
    }
    assert_eq!(panel(id).orbit.unwrap().position, held);
    assert!(w.transit.is_none());
    lock().controls(7, b::ORBIT, id, PilotInput::default());
    nav(&mut w, id, crate::net::ACTION_ASSIST);
    reach_berth(&mut w, id, MOON);
    assert_eq!(fuel(&w.contents[&b::at(b::BERTH, [0, 3, 0])]), 0);
    clear();
}

#[test]
fn garuda_splits_in_one_rapier_scene_and_keeps_three_decodable_bodies() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = heavy_site();
    let (id, count) = assemble_at(&mut w, DIM, big_seat(BASE), Some(7)).unwrap();
    let snapshot = |v: &ActiveVessel| {
        let msg = ServerMsg::Snapshot(v.snapshot(None));
        let packet = msg.encode();
        assert!(packet.len() < 1_048_576);
        assert_eq!(ServerMsg::decode(&packet), Some(msg));
    };
    snapshot(&lock().vessels[&id]);
    nav(&mut w, id, crate::net::ACTION_ASSIST);
    for t in 0..300 {
        step(&mut w, id, t);
        if lock().vessels.len() > 1 {
            break;
        }
    }
    {
        let s = lock();
        assert_eq!(s.vessels.len(), 3);
        assert_eq!(
            s.vessels
                .values()
                .map(|v| v.body.blocks.len())
                .sum::<usize>(),
            count
        );
        for v in s.vessels.values() {
            snapshot(v);
        }
    }
    for tick in 300..1300 {
        scene_step(&mut w, tick);
        if w.transit.is_some() {
            lock().expire_controls(DIM, |_| false);
            if lock().vessels.len() == 1 {
                break;
            }
        }
    }
    assert_eq!(w.transit.as_ref().unwrap().0, b::ORBIT);
    assert_eq!(lock().vessels.len(), 1);
    assert_eq!(lock().vessels[&id].body.blocks.len(), 765);
    for dx in [-6, 6] {
        assert_eq!(w.blocks[&b::at(BASE, [dx, 1, 0])], state(169));
    }
    clear();
}

fn scene_step(w: &mut World, tick: u64) {
    let level = w.level(DIM).unwrap();
    let ids = {
        let mut s = lock();
        let mut vessels: Vec<_> = s.vessels.values_mut().collect();
        let ids: Vec<_> = vessels.iter().map(|v| v.body.id).collect();
        let drives: Vec<_> = vessels.iter_mut().map(|v| v.take_drive(None)).collect();
        let mut bodies: Vec<_> = vessels.iter_mut().map(|v| &mut v.body).collect();
        let floor = |p| terrain(w, p);
        let values =
            aeronautics_physics::step_vessels_with_drives(&mut bodies, &drives, 0.05, &floor);
        for (v, t) in vessels.iter_mut().zip(values) {
            v.telemetry = t;
            assert!(v.body.position.iter().all(|x| x.is_finite()));
            if v.body.blocks.len() == 145 {
                assert!((v.body.position[0] - 21.).abs() > 5.);
            }
        }
        ids
    };
    for vehicle in ids {
        rocket::tick(w, level, vehicle, tick);
    }
}

#[test]
fn cakra_burns_two_independent_stages_and_recovers_the_launch_deck_under_full_racks() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = drawing_site(include_str!("../../../../docs/tachyon/Cakra-42.json"));
    let freight = Compound::from([(
        "Items".into(),
        Tag::List(
            (0..27)
                .map(|slot| {
                    Tag::Compound(Compound::from([
                        ("Slot".into(), Tag::Byte(slot)),
                        ("id".into(), Tag::String("minecraft:iron_ingot".into())),
                        ("count".into(), Tag::Int(64)),
                    ]))
                })
                .collect(),
        ),
    )]);
    for z in [-3, 3] {
        let p = b::at(BASE, [0, 27, z]);
        assert!(w.blocks.insert(p, state(189)).is_none());
        w.contents.insert(p, freight.clone());
    }
    let original = w.blocks.clone();
    let seat = b::at(BASE, [0, 42, 0]);
    let (id, count) = assemble_at(&mut w, DIM, seat, Some(7)).unwrap();
    assert_eq!(count, 1180);
    {
        let s = lock();
        let v = &s.vessels[&id];
        let hatch = v.body.blocks.iter().find(|b| b.id == b::HATCH).unwrap();
        let eye = v.body.local_to_world(hatch.local.map(|x| x as f64 + 0.5));
        assert!(s.crew_station(DIM, [0.; 3], 5.).is_none());
        assert_eq!(
            crate::cabin::local(&v.snapshot(None), [0; 3]),
            Some([0.5, -7.61, 0.5])
        );
        drop(s);
        for (uuid, x) in [(8, -1), (9, 1)] {
            w.online.push(api::__private::game::player_ref(
                api::EntityRef::new(api::WorldEpoch::new(1), uuid),
                uuid as u128,
            ));
            w.crew.insert(uuid, (DIM.into(), eye));
            pilot::request(&mut w, uuid as u128, 0);
            assert_eq!(lock().passengers[&(uuid as u128)], (id, [x, -9, 0]));
        }
        assert!(lock().crew_station(DIM, eye, 5.).is_none());
        assert_eq!(lock().pilots.get(&8), None);
    }
    assert_eq!(lock().vessels[&id].body.mass.total_mass, 27413.);
    nav(&mut w, id, crate::net::ACTION_ASSIST);
    let mut released = false;
    let mut lower = false;
    for tick in 0..1390 {
        scene_step(&mut w, tick);
        let s = lock();
        let ship = &s.vessels[&id];
        match ship.body.blocks.len() {
            1180 => assert!(!released),
            890 => {
                assert_eq!(
                    ship.body
                        .blocks
                        .iter()
                        .filter(|c| c.id == mod_quantum_voyages::rocket::ENGINE)
                        .count(),
                    10
                );
                released = true;
            }
            349 => {
                assert!(released);
                if !lower {
                    let base = s
                        .vessels
                        .values()
                        .find(|v| v.body.blocks.len() == 541)
                        .unwrap();
                    assert!(!base.seated());
                    assert_eq!(
                        base.cargo
                            .iter()
                            .filter(|c| c.state.contains("fuel=empty"))
                            .count(),
                        3
                    );
                    assert!(ship.body.velocity[1] > base.body.velocity[1]);
                    for v in s.vessels.values() {
                        let msg = ServerMsg::Snapshot(v.snapshot(None));
                        assert_eq!(ServerMsg::decode(&msg.encode()), Some(msg));
                    }
                    lower = true;
                }
            }
            n => panic!("unexpected body of {n} blocks"),
        }
        if w.transit.is_some() {
            assert!(lower);
            assert!(tick > 560, "ascent reached orbit too early: {tick}");
            assert_eq!(s.vessels.len(), 1);
            break;
        }
    }
    assert_eq!(w.transit.as_ref().unwrap().0, b::ORBIT);
    for (p, block) in original.iter().filter(|(p, _)| p[1] <= BASE[1] + 22) {
        if *block == state(173) {
            assert_eq!(fuel(&w.contents[p]), 0);
        } else {
            assert_eq!(w.blocks[p], *block, "launch deck at {p:?}");
        }
    }
    let ground = w.blocks.clone();
    w.blocks.clear();
    apron(&mut w, b::DOCK, 176);
    enter(&mut w, b::ORBIT);
    assert_eq!(lock().passengers.len(), 2);
    for (uuid, x) in [(8, 7.5), (9, 9.5)] {
        let (dim, feet) = &w.crew[&uuid];
        assert_eq!(dim, b::ORBIT);
        assert!((feet[1] - 120.39).abs() < 0.001 && feet[0] == x);
    }
    reach_berth(&mut w, id, MOON);
    for (dim, feet) in w.crew.values() {
        assert_eq!(dim, MOON);
        assert_eq!(feet[1], 65.);
    }
    assert!(lock().passengers.is_empty());
    for z in [-3, 3] {
        assert_eq!(w.contents[&b::at(b::BERTH, [0, 5, z])], freight);
    }
    assert_eq!(
        (3..=6)
            .map(|y| fuel(&w.contents[&b::at(b::BERTH, [0, y, 0])]))
            .sum::<i32>(),
        8000
    );
    let (id, count) = assemble_at(&mut w, MOON, b::at(b::BERTH, [0, 20, 0]), Some(7)).unwrap();
    assert_eq!(count, 349);
    nav(&mut w, id, crate::net::ACTION_ASSIST);
    for tick in 0..1150 {
        step(&mut w, id, tick);
        if w.transit.is_some() {
            break;
        }
    }
    w.blocks.clear();
    apron(&mut w, b::DOCK, 176);
    enter(&mut w, b::ORBIT);
    w.blocks = ground;

    // One missing outer support must prevent the entire return, even if
    // the central coupler is still present and the exit is clear.
    let missing = b::at(BASE, [2, 22, 0]);
    assert_eq!(w.blocks.remove(&missing), Some(state(187)));
    let orbital = w.level(b::ORBIT).unwrap();
    for t in 0..2000 {
        lock().vessels.get_mut(&id).unwrap().take_drive(None);
        rocket::tick(&mut w, orbital, id, t);
        if w.transit.is_some() {
            break;
        }
    }
    enter(&mut w, DIM);
    assert_eq!(w.transit.as_ref().unwrap().0, b::ORBIT);
    assert_eq!(lock().vessels[&id].dimension, b::ORBIT);
    assert_eq!(w.blocks[&seat], state(0));
    w.blocks.insert(missing, state(187));
    enter(&mut w, b::ORBIT);
    nav(&mut w, id, crate::net::ACTION_ASSIST);
    reach_berth(&mut w, id, DIM);
    assert!(!w.contents[&seat].contains_key(&"ReturnCoupler".into()));
    assert_eq!(w.feet, Some([21.5, 65., 17.5]));
    assert!(lock().vessels.is_empty());
    for (p, block) in original {
        if block != state(173) {
            assert_eq!(w.blocks[&p], block, "restored at {p:?}");
        }
    }
    for z in [-3, 3] {
        assert_eq!(w.contents[&b::at(BASE, [0, 27, z])], freight);
    }
    clear();
}
