//! Simulated's redstone inductor stores the uninverted output and a tick counter.
use super::{CargoBlock, CreateState, RigidContraption, sublevel::number};
use mod_api::{BlockEntityPart, BlockPart, Compound, Tag, Text};

pub(crate) const BLOCK: &str = "simulated:redstone_inductor";

pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    let kind = r
        .block_entity_type("redstone_inductor")
        .blocks(&[BLOCK])
        .build();
    r.block_entity_part(&kind, Inductor)
        .expect("native redstone inductor block entity");
}

pub(super) struct Inductor;

#[mod_api::horizon_part]
impl BlockPart for Inductor {}

#[mod_api::horizon_part]
impl BlockEntityPart for Inductor {
    fn block_entity(
        &self,
        _: mod_api::LevelSide<'_>,
        _: &mut mod_api::BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }
}

pub(super) fn tick(
    body: &RigidContraption,
    index: usize,
    mut cargo: CargoBlock,
) -> Result<Option<CargoBlock>, Text> {
    let cell = &body.blocks[index];
    let mut data = cargo.data()?.unwrap_or_default();
    let input = body
        .onboard
        .redstone_inputs
        .get(&cell.local)
        .copied()
        .unwrap_or(0);
    let mut state = CreateState::parse(&cargo.state);
    let powered = input > 0;
    let power_changed = state.flag("powered") != powered;
    if power_changed {
        state.set("powered", if powered { "true" } else { "false" });
        cargo.state = state.text();
    }
    if advance(&mut data, input) || power_changed {
        cargo.replace_data(&data)?;
        return Ok(Some(cargo));
    }
    Ok(None)
}

/// `RedstoneInductorBlockEntity.tick` moves OutputSignal toward the rear input
/// one level each ScrollValue ticks. A zero interval follows the input every
/// three ticks. Both fields persist in the block entity's cargo.
fn advance(data: &mut Compound, input: u8) -> bool {
    let input = input.min(15);
    let mut output = number(data, "OutputSignal").unwrap_or(0).clamp(0, 15) as u8;
    let mut ticks = number(data, "DelayTicks").unwrap_or(0).clamp(0, 72_000);
    let interval = number(data, "ScrollValue").unwrap_or(10).clamp(0, 72_000);
    let before_output = output;
    let before_ticks = ticks;
    if output == 0 && input == 0 {
        ticks = 0;
    }
    if interval != 0 && ticks >= interval {
        ticks = 0;
        output = if output > input {
            output - 1
        } else if output < input {
            output + 1
        } else {
            output
        };
    } else if interval == 0 && ticks > 2 {
        ticks = 0;
        output = input;
    }
    ticks += 1;
    if output == before_output && ticks == before_ticks {
        return false;
    }
    data.insert("OutputSignal".into(), Tag::Int(i32::from(output)));
    data.insert("DelayTicks".into(), Tag::Int(ticks));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(data: &Compound, key: &str) -> i32 {
        number(data, key).unwrap_or_default()
    }

    #[test]
    fn inductor_ramps_one_level_per_configured_interval_and_saves_its_counter() {
        let mut data = Compound::new();
        data.insert("ScrollValue".into(), Tag::Int(10));
        for _ in 0..10 {
            advance(&mut data, 12);
        }
        assert_eq!(value(&data, "OutputSignal"), 0);
        assert_eq!(value(&data, "DelayTicks"), 10);
        let mut reloaded = data.clone();
        advance(&mut reloaded, 12);
        assert_eq!(value(&reloaded, "OutputSignal"), 1);
        assert_eq!(value(&reloaded, "DelayTicks"), 1);
        for _ in 0..10 {
            advance(&mut reloaded, 12);
        }
        assert_eq!(value(&reloaded, "OutputSignal"), 2);
    }

    #[test]
    fn inductor_tracks_a_zero_interval_and_reverses_one_level_per_interval() {
        let mut data = Compound::new();
        data.insert("ScrollValue".into(), Tag::Int(0));
        for _ in 0..4 {
            advance(&mut data, 9);
        }
        assert_eq!(value(&data, "OutputSignal"), 9);
        data.insert("ScrollValue".into(), Tag::Int(2));
        data.insert("DelayTicks".into(), Tag::Int(1));
        advance(&mut data, 0);
        assert_eq!(value(&data, "OutputSignal"), 9);
        advance(&mut data, 0);
        assert_eq!(value(&data, "OutputSignal"), 8);
    }
}
