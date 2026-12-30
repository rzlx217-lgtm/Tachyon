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
    let mut w = launch_site();
    w.blocks.clear();
    w.contents.clear();
    apron(&mut w, BASE, 168);
    let drawing: serde_json::Value =
        serde_json::from_str(include_str!("../../../../docs/tachyon/Garuda-36.json")).unwrap();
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
    let (id, core_count) = assemble_at(&mut w, MOON, big_seat(b::BERTH), Some(7)).unwrap();
    assert!(core_count < count);
    nav(&mut w, id, crate::net::ACTION_ASSIST);
    for tick in 0..420 {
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
    for t in 0..420 {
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
    for t in 0..500 {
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

fn fly_to_orbit(w: &mut World) -> u64 {
    let (id, _) = assemble_at(w, DIM, CUSTOM_SEAT, Some(7)).unwrap();
    nav(w, id, crate::net::ACTION_LAUNCH);
    for t in 0..420 {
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
    for tick in 0..420 {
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
    assert!(orbit().remaining < 355.);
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
    for t in 1..=5 {
        let _ = lock().vessels.get_mut(&id).unwrap().take_drive(None);
        rocket::tick(&mut w, level, id, t);
    }
    assert!(panel(id).orbit.is_some());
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
    let level = w.level(DIM).unwrap();
    for tick in 300..650 {
        let ids = {
            let mut s = lock();
            let mut vessels: Vec<_> = s.vessels.values_mut().collect();
            let ids: Vec<_> = vessels.iter().map(|v| v.body.id).collect();
            let drives: Vec<_> = vessels.iter_mut().map(|v| v.take_drive(None)).collect();
            let mut bodies: Vec<_> = vessels.iter_mut().map(|v| &mut v.body).collect();
            let floor = |p: Pos| -> &[[f64; 6]] {
                if p[1] <= 64 {
                    &[[0., 0., 0., 1., 1., 1.]]
                } else {
                    &[]
                }
            };
            let values =
                aeronautics_physics::step_vessels_with_drives(&mut bodies, &drives, 0.05, &floor);
            for (v, t) in vessels.iter_mut().zip(values) {
                v.telemetry = t;
                assert!(v.body.position.iter().all(|x| x.is_finite()));
                if v.body.id != id {
                    assert!((v.body.position[0] - 21.).abs() > 5.);
                }
            }
            ids
        };
        for vehicle in ids {
            rocket::tick(&mut w, level, vehicle, tick);
        }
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
