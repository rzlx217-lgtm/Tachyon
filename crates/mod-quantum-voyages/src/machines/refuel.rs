//! Charge a tank through its pad. Wrench the tank, so a fin above the
//! floor-mounted drive can never block the interaction.
use super::{DRIVE, Machine, SCALE, save, spend};
use crate::{
    Failure,
    rocket::{ENGINE, MAX_HEIGHT, PAD, TANK},
};
use create_kinetics::Pos;
use mod_api::{LevelRef, ServerHost};

fn supply([x, y, z]: Pos, is: impl Fn(Pos, &str) -> bool) -> Result<Option<Pos>, Failure> {
    for dy in 1..MAX_HEIGHT - 1 {
        let below = [x, y - dy, z];
        if is(below, TANK) {
            continue;
        }
        let pad = y - dy - 1;
        if !is(below, ENGINE) || !is([x, pad, z], PAD) {
            break;
        }
        let mut drives = [
            [x, pad - 1, z],
            [x - 1, pad, z],
            [x + 1, pad, z],
            [x, pad, z - 1],
            [x, pad, z + 1],
        ]
        .into_iter()
        .filter(|&p| is(p, DRIVE));
        let first = drives.next();
        return if drives.next().is_some() {
            Err(Failure::Message("create_quantum.refuel_many"))
        } else {
            Ok(first)
        };
    }
    Ok(None)
}

/// Called inside the same transaction as the tank write. Wait for a complete
/// refill so an underpowered drive cannot make an empty tank reject a cell.
pub(crate) fn debit(
    host: &mut dyn ServerHost,
    level: LevelRef,
    tank: Pos,
    missing: i32,
) -> Result<i32, Failure> {
    let pos = supply(tank, |p, id| {
        level
            .block_state(host, p)
            .and_then(|s| host.block_state_string(s))
            .is_some_and(|s| s.split('[').next() == Some(id))
    })?
    .ok_or(Failure::Message("create_quantum.refuel_drive"))?;
    charge_from(host, level, pos, missing)
}

pub(crate) fn charge_from(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    missing: i32,
) -> Result<i32, Failure> {
    if !(1..=2 * crate::rocket::CELL_QE).contains(&missing) {
        return Err(Failure::Unavailable);
    }
    let drive = host.block_entity(level, pos).ok_or(Failure::Unavailable)?;
    let energy = Machine::Drive.read(&drive.data(host).ok_or(Failure::Unavailable)?);
    let left = spend(energy, missing * SCALE)?;
    save(host, drive, left)?;
    // The drive refreshes its segments on the next tick, after commit.
    Ok(left / SCALE)
}

#[test]
fn only_a_continuous_stack_with_one_power_source_can_refuel() {
    use std::collections::BTreeMap;
    let mut blocks = BTreeMap::from([
        ([2, 67, 1], TANK),
        ([2, 66, 1], TANK),
        ([2, 65, 1], ENGINE),
        ([2, 64, 1], PAD),
        ([2, 64, 2], DRIVE),
    ]);
    let find =
        |blocks: &BTreeMap<Pos, &str>| supply([2, 67, 1], |p, id| blocks.get(&p) == Some(&id));
    assert_eq!(find(&blocks), Ok(Some([2, 64, 2])));
    blocks.insert([2, 63, 1], DRIVE);
    assert!(matches!(find(&blocks), Err(Failure::Message(_))));
    blocks.remove(&[2, 64, 2]);
    assert_eq!(find(&blocks), Ok(Some([2, 63, 1])));
    blocks.remove(&[2, 66, 1]);
    assert_eq!(find(&blocks), Ok(None));
    blocks.insert([2, 66, 1], TANK);
    blocks.remove(&[2, 64, 1]);
    assert_eq!(find(&blocks), Ok(None));
}
