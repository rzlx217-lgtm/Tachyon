//! The two terminal states are part of the block state, not its inventory.
use super::{CargoBlock, CreateState, Pos};
use mod_api::{BlockEntityPart, BlockPart, BlockUpdateFlags, Compound, Direction, ServerHost};

pub(crate) const BLOCK: &str = "simulated:directional_gearshift";

pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    let kind = r
        .block_entity_type("directional_gearshift")
        .blocks(&[BLOCK])
        .build();
    r.block_entity_part(&kind, Gearshift)
        .expect("directional gearshift block entity");
}

struct Gearshift;

#[mod_api::horizon_part]
impl BlockPart for Gearshift {}

#[mod_api::horizon_part]
impl BlockEntityPart for Gearshift {
    fn block_entity(
        &self,
        _: mod_api::LevelSide<'_>,
        _: &mut mod_api::BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_ticks(
        &self,
        _: &dyn mod_api::Host,
        event: &mut mod_api::BlockEntityTicksEvent<'_>,
    ) {
        event.ticks = true;
    }

    fn block_entity_tick(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::BlockEntityTickEvent<'_>,
    ) {
        tick_world(host, event.pos);
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
    }
}

fn update(state: &mut CreateState, (left, right): (bool, bool)) -> bool {
    if state.flag("left_powered") == left && state.flag("right_powered") == right {
        return false;
    }
    state.set("left_powered", if left { "true" } else { "false" });
    state.set("right_powered", if right { "true" } else { "false" });
    true
}

pub(super) fn tick(mut cargo: CargoBlock, inputs: (bool, bool)) -> Option<CargoBlock> {
    let mut state = CreateState::parse(&cargo.state);
    if !update(&mut state, inputs) {
        return None;
    }
    cargo.state = state.text();
    Some(cargo)
}

pub(super) fn tick_world(host: &mut dyn ServerHost, pos: Pos) -> Option<()> {
    let dim = host.dimension();
    let level = host.level(dim)?;
    let block = level.block_state(&*host, pos)?;
    let mut state = CreateState::parse(&host.block_state_string(block)?);
    if state.name != BLOCK {
        return None;
    }
    let face = state.dir("facing")?;
    let left = Direction::ALL
        .into_iter()
        .find(|d| d.normal() == face.normal())?;
    let powered = |side: Direction| {
        let at = [0, 1, 2].map(|i| pos[i] + side.normal()[i]);
        level.signal(&*host, at, side).map(|n| n > 0)
    };
    let inputs = (powered(left)?, powered(left.opposite())?);
    if update(&mut state, inputs) {
        let next = host.block_state_id(&state.text())?;
        if level.set_block(host, pos, next, BlockUpdateFlags::CLIENTS) != Ok(true) {
            return None;
        }
    }
    mod_create::report_directional_gearshift(
        dim,
        pos,
        face,
        state.flag("axis_along_first"),
        inputs,
    );
    Some(())
}
