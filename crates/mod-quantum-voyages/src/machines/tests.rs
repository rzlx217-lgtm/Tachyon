use super::*;
use create_kinetics::{Networks, solve};
use std::collections::BTreeMap;

const AT: Pos = [1, 70, 0];

#[test]
fn accelerator_needs_a_closed_ring_and_one_full_cell_of_energy() {
    let ring = |hole| {
        accelerator(AT, |p| {
            assert_eq!(p[1], 70);
            assert!(p != AT && (0..=2).contains(&p[0]) && (-1..=1).contains(&p[2]));
            p != hole
        })
    };
    assert!(beam_energy(2 * CELL, ring([0, 70, -1])).is_err());
    assert!(beam_energy(CELL - 1, ring(AT)).is_err());
    assert_eq!(beam_energy(CELL + 128, ring(AT)).unwrap(), 128);
}

#[test]
fn create_rotation_respects_axis_direction_and_real_stress() {
    let simulate = |axis, capacity| {
        let input = Node {
            generated: -32.,
            capacity,
            ..Node::passive(Kind::Motor(Dir::East))
        };
        let blocks = BTreeMap::from([([0, 70, 0], input), (AT, Machine::Drive.node(axis, 0))]);
        let rpm = solve(&blocks).speeds[&AT];
        Machine::Drive.step(0, rpm, false)
    };
    assert_eq!(simulate(Axis::X, 16.), 4 * SCALE);
    assert_eq!(simulate(Axis::Z, 16.), 0);
    assert_eq!(simulate(Axis::X, 15.), 0);
}

#[test]
fn a_removed_power_source_drops_out_of_the_world_network() {
    let mut table = Networks::default();
    let dim = travel::HOME;
    let drive = Machine::Drive.node(Axis::X, 0);
    table.report(dim, [0, 70, 0], Machine::Motor.node(Axis::X, CELL));
    table.report(dim, AT, drive);
    table.advance();
    assert_eq!(table.report(dim, AT, drive), (64., false));
    table.advance();
    assert_eq!(table.report(dim, AT, drive), (0., false));
}

#[test]
fn storage_saturates_rejects_invalid_input_and_keeps_fractional_work() {
    let drive = Machine::Drive;
    let mut energy = 0;
    for _ in 0..16 {
        energy = drive.step(energy, 0.5, false);
    }
    assert_eq!(energy, SCALE);
    for rpm in [f32::NAN, f32::INFINITY, -257., 0.] {
        assert_eq!(drive.step(energy, rpm, false), SCALE);
    }
    assert_eq!(drive.step(energy, 64., true), SCALE);
    assert_eq!(drive.step(2 * CELL - 1, 256., false), 2 * CELL);
    for (stored, value) in [(-1, 0), (i32::MAX, 2 * CELL), (SCALE + 5, SCALE + 5)] {
        assert_eq!(
            drive.read(&Compound::from([(CHARGE.into(), Tag::Int(stored))])),
            value
        );
    }
    assert!(spend(CELL - 1, CELL).is_err());
    assert_eq!(spend(CELL, CELL).unwrap(), 0);
}

#[test]
fn a_cell_drives_twenty_seconds_and_cannot_recharge_itself() {
    let mut remaining = CELL;
    let mut recovered = 0;
    for _ in 0..400 {
        let source = Machine::Motor.node(Axis::X, remaining);
        let blocks = BTreeMap::from([
            ([0, 70, 0], source),
            (AT, Machine::Drive.node(Axis::X, recovered)),
        ]);
        let rpm = solve(&blocks).speeds[&AT];
        assert_eq!(rpm, 64.);
        remaining = Machine::Motor.step(remaining, rpm, false);
        recovered = Machine::Drive.step(recovered, rpm, false);
    }
    assert_eq!(remaining, 0);
    assert_eq!(Machine::Motor.node(Axis::X, remaining).generated, 0.);
    assert_eq!(recovered, 3_200 * SCALE);
    assert!(spend(recovered, CELL).is_err());
}
