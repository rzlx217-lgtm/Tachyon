//! Run the real Create solver in a fresh table, as on the first tick of a world.
use super::*;
use create_kinetics::{Kind, Networks, Node};

const BASE: Pos = [10, 64, 10];
const ROOT: Pos = [10, 65, 10];

fn tick(world: &mut World, table: &mut Networks, motor_rpm: f32) {
    let motor = |generated| Node {
        kind: Kind::Motor(Dir::Up),
        generated,
        capacity: 16384.0,
        impact: 0.0,
    };
    table.advance();
    table.report(DIM, [11, 64, 10], Node::passive(Kind::Cogwheel(Axis::Y)));
    table.report(DIM, [11, 63, 10], motor(motor_rpm));
    table.report(DIM, [10, 63, 10], motor(32.0));
    let level = world.level(DIM).unwrap();
    swivel::tick_with_inputs(world, level, DIM, |dim, pos, face| {
        mod_create::report_swivel(table, dim, pos, face)
    });
}

#[test]
fn manual_landing_survives_reload_until_the_running_cog_actually_stops() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    load(&world);
    let level = world.level(DIM).unwrap();
    world
        .level_set_block(level, BASE, state(38), BlockUpdateFlags::CLIENTS)
        .unwrap();
    world.blocks.insert(ROOT, state(1));
    let mut table = Networks::default();
    tick(&mut world, &mut table, 16.0);
    tick(&mut world, &mut table, 16.0);
    assert_eq!(world.blocks[&BASE], state(31));
    assert_eq!(world.blocks[&ROOT], state(0));
    swivel::wrench(&mut world, DIM, BASE, STATES[31], 7).unwrap();
    assert_eq!(world.blocks[&ROOT], state(1));
    clear();
    load(&world);
    let mut table = Networks::default();
    for _ in 0..3 {
        tick(&mut world, &mut table, 16.0);
        assert_eq!(world.blocks[&ROOT], state(1), "rotor reassembled on reload");
    }
    // The rear motor keeps turning. Only the rim's solved stop rearms assembly.
    tick(&mut world, &mut table, 0.0);
    tick(&mut world, &mut table, -16.0);
    assert_eq!(world.blocks[&ROOT], state(1));
    tick(&mut world, &mut table, -16.0);
    assert_eq!(world.blocks[&ROOT], state(0));
    assert_eq!(world.blocks[&BASE], state(31));
    assert_eq!(lock().vessels.len(), 1);
    clear();
}

#[test]
fn live_mode_edit_decouples_the_rotor_during_reversal_but_keeps_the_propeller_driven() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    load(&world);
    let level = world.level(DIM).unwrap();
    let mut table = Networks::default();
    world
        .level_set_block(level, BASE, state(38), BlockUpdateFlags::CLIENTS)
        .unwrap();
    world.blocks.insert(ROOT, state(40));
    tick(&mut world, &mut table, 16.0);
    let step = |world: &mut World, table: &mut Networks, rpm| {
        tick(world, table, rpm);
        let mut state = lock();
        let rotor = state.vessels.get_mut(&1).unwrap();
        let drive = rotor.take_drive(None);
        aeronautics_physics::step_vessels_with_drives(
            &mut [&mut rotor.body],
            &[drive],
            0.05,
            &|_| Vec::<[f64; 6]>::new(),
        );
        assert_eq!(rotor.body.onboard.drives[&[0; 3]], 32.0);
        rotor.body.angular_velocity[1] * 60.0 / std::f64::consts::TAU
    };
    // A single mesh reverses the motor. The onboard propeller has its own shaft.
    for _ in 0..4 {
        step(&mut world, &mut table, 16.0);
    }
    let driven = step(&mut world, &mut table, 16.0);
    assert!((driven + 16.0).abs() < 1.0, "driven at {driven} RPM");
    world
        .level_set_block(level, BASE, state(35), BlockUpdateFlags::CLIENTS)
        .unwrap();
    step(&mut world, &mut table, -24.0);
    let coasting = step(&mut world, &mut table, -24.0);
    assert!(coasting < -8.0, "coasting at {coasting} RPM");
    assert_eq!(world.blocks[&BASE], state(34));
    world
        .level_set_block(level, BASE, state(28), BlockUpdateFlags::CLIENTS)
        .unwrap();
    for _ in 0..4 {
        step(&mut world, &mut table, -24.0);
    }
    let reversed = step(&mut world, &mut table, -24.0);
    assert!((reversed - 24.0).abs() < 1.0, "reversed at {reversed} RPM");
    assert_eq!(world.blocks[&BASE], state(29));
    clear();
}
