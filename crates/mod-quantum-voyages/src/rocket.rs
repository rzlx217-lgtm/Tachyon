//! Rocket blocks are owned by Quantum Voyages. The Aeronautics runtime reads the
//! same tank data from its moving cargo and handles piloting and transfer.
pub mod blueprint;

use crate::{
    Failure,
    machines::{CHARGED, EMPTY, exchange_cell, refuel},
    number, text,
    travel::{self, Route},
};
use mod_api::{
    BlockEntityPart, BlockPart, Compound, Hand, HostTransaction, InteractionResult, LevelHost,
    LevelRef, ModContainer, PlayerRef, Registrar, ServerHost, SoundSource, Tag, Text,
};

pub const COCKPIT: &str = "create_quantum:rocket_cockpit";
pub const TANK: &str = "create_quantum:rocket_tank";
pub const ENGINE: &str = "create_quantum:rocket_engine";
pub const FIN: &str = "create_quantum:rocket_fin";
pub const CARGO: &str = "create_quantum:cargo_module";
pub const PAD: &str = "create_quantum:launch_pad";
pub const HUB: &str = "create_quantum:landing_tile";
pub const HOME: &str = travel::HOME;
pub const CELL_QE: i32 = 4_000;
pub const MAX_HEIGHT: i32 = 46;
pub const LANDING_PAD: [i32; 3] = [
    travel::LANDING[0],
    travel::LANDING[1] - 1,
    travel::LANDING[2],
];

/// Share local surface gravity between the astronaut and the actual vessel.
pub fn relative_gravity(dimension: &str) -> Option<f64> {
    if dimension == blueprint::ORBIT {
        Some(0.05)
    } else {
        Route::level(dimension).map(|route| match route {
            Route::Moon => 1. / 6.,
            Route::Belt => 1. / 10.,
        })
    }
}

/// A return leg uses the ticket saved in the cockpit, even with no map in hand.
pub fn return_route(dimension: &str) -> Option<(&'static str, i32)> {
    Route::level(dimension).map(|r| (r.id(), 2 * r.cost()))
}

pub fn chart(id: &str) -> Option<(&'static str, i32)> {
    Route::chart(id).map(|r| (r.id(), 2 * r.cost()))
}

pub fn safe_exit(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    travel::safe(host, level, pos)
}

pub fn remember_home(host: &mut dyn ServerHost, player: PlayerRef, home: Option<[i32; 3]>) {
    travel::rocket_anchor(host, player, home);
}

/// Feed a manifold one complete tank at a time. The drive and tank are
/// journalled together, including the last partially discharged tank.
pub fn fill_manifold(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pad: [i32; 3],
    tanks: &[[i32; 3]],
) -> Result<Text, Box<Text>> {
    let is = |p, id| {
        level
            .block_state(host, p)
            .and_then(|s| host.block_state_string(s))
            .is_some_and(|v| v.split('[').next() == Some(id))
    };
    let drive = blueprint::at(pad, [0, -1, 0]);
    if !is(pad, PAD) || !is(drive, crate::machines::DRIVE) {
        return Err(Box::new(text("create_quantum.rocket.drive_below")));
    }
    let mut total = 0;
    let mut next = None;
    for &pos in tanks {
        if !is(pos, TANK) {
            return Err(Box::new(Failure::Unavailable.render()));
        }
        let entity = host
            .block_entity(level, pos)
            .ok_or_else(|| Failure::Unavailable.render())?;
        let current = fuel(
            &entity
                .data(host)
                .ok_or_else(|| Failure::Unavailable.render())?,
        );
        total += current;
        if current < CELL_QE && next.is_none() {
            next = Some((pos, entity, CELL_QE - current));
        }
    }
    if let Some((pos, entity, missing)) = next {
        host.transaction(|host, _| {
            refuel::charge_from(host, level, drive, missing)?;
            let mut change = Compound::new();
            set_fuel(&mut change, CELL_QE);
            (entity.merge_data(host, change) == Ok(true))
                .then_some(())
                .ok_or(Failure::Unavailable)
        })
        .map_err(Failure::render)?;
        host.set_block_property(pos, "fuel", "full");
        total += missing;
        let _ = level.play_sound(
            host,
            "minecraft:block.iron_trapdoor.close",
            pad.map(|c| f64::from(c) + 0.5),
            SoundSource::Blocks,
            0.75,
            1.15,
        );
    }
    Ok(Text::translate(
        "create_quantum.rocket.manifold",
        vec![number(total), number(tanks.len() as i32 * CELL_QE)],
    ))
}

pub fn fuel(nbt: &Compound) -> i32 {
    match nbt.get(&"FuelQE".into()) {
        Some(Tag::Int(value)) => (*value).clamp(0, CELL_QE),
        _ => 0,
    }
}

pub fn set_fuel(nbt: &mut Compound, value: i32) {
    nbt.insert("FuelQE".into(), Tag::Int(value.clamp(0, CELL_QE)));
}

pub fn gauge(value: i32) -> &'static str {
    match value {
        CELL_QE.. => "full",
        1.. => "partial",
        _ => "empty",
    }
}

struct Module(&'static str);
struct Fin;

pub(super) fn register(r: &mut dyn Registrar) {
    for id in [TANK, COCKPIT, CARGO] {
        let kind = r.block_entity_type(id).blocks(&[id]).build();
        r.block_entity_part(&kind, Module(id))
            .expect("rocket module");
    }
    let key = r.block_key(CARGO);
    let slots: Vec<_> = (0..27).collect();
    r.block_container(
        &key,
        ModContainer {
            slots: slots.len(),
            faces: std::array::from_fn(|_| slots.clone()),
            inputs: slots.clone(),
            outputs: slots,
            menu: Some("minecraft:generic_9x3".into()),
        },
    );
    for part in [FIN, blueprint::SLOPE] {
        let key = r.block_key(part);
        r.block_part(key, Fin);
    }
}

#[mod_api::horizon_part]
impl BlockPart for Fin {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<mod_api::BlockState>> {
        let facing = match event.context.face.normal() {
            [1, 0, 0] => "east",
            [-1, 0, 0] => "west",
            [0, 0, 1] => "south",
            [0, 0, -1] => "north",
            _ => ["north", "east", "south", "west"]
                [((event.context.yaw / 90.).round() as i32).rem_euclid(4) as usize],
        };
        Some(level.state_with_property(event.state, "facing", facing))
    }
}

fn tank(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    pos: [i32; 3],
    held: &str,
) -> Result<(), Failure> {
    let level = player.level(host).ok_or(Failure::Unavailable)?;
    let entity = host.block_entity(level, pos).ok_or(Failure::Unavailable)?;
    let current = fuel(&entity.data(host).ok_or(Failure::Unavailable)?);
    let (next, replacement) = match held {
        CHARGED if current == 0 => (CELL_QE, Some(EMPTY)),
        EMPTY if current == CELL_QE => (0, Some(CHARGED)),
        CHARGED if current < CELL_QE => return Err(Failure::Message("create_quantum.tank_busy")),
        "create:wrench" if current < CELL_QE && player.may_build(host) == Some(true) => {
            (CELL_QE, None)
        }
        _ => {
            let _ = player.action_bar(
                host,
                Text::translate("create_quantum.tank", vec![number(current)]),
            );
            return Ok(());
        }
    };
    let remaining = host.transaction(|host, _| {
        let remaining = if let Some(item) = replacement {
            exchange_cell(host, player, held, item)?;
            None
        } else {
            Some(refuel::debit(host, level, pos, next - current)?)
        };
        let mut change = Compound::new();
        set_fuel(&mut change, next);
        (entity.merge_data(host, change) == Ok(true))
            .then_some(remaining)
            .ok_or(Failure::Unavailable)
    })?;
    host.set_block_property(pos, "fuel", gauge(next));
    let _ = level.play_sound(
        host,
        "minecraft:block.iron_trapdoor.close",
        pos.map(|c| f64::from(c) + 0.5),
        SoundSource::Blocks,
        0.65,
        1.35,
    );
    let notice = match remaining {
        Some(left) => Text::translate(
            "create_quantum.refueled",
            vec![number(next - current), number(left)],
        ),
        None => Text::translate("create_quantum.tank", vec![number(next)]),
    };
    let _ = player.action_bar(host, notice);
    Ok(())
}

#[mod_api::horizon_part]
impl BlockPart for Module {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        if click.hand != Hand::Main || self.0 != TANK {
            return None;
        }
        let held = click.stack.map(|s| s.item().id(host)).unwrap_or_default();
        if !matches!(held.as_str(), "" | "create:wrench" | CHARGED | EMPTY) {
            return None;
        }
        let player = host.player(click.player)?;
        if player.is_spectator(host) != Some(false) || player.is_fake(host) != Some(false) {
            return Some(InteractionResult::Fail);
        }
        if let Err(reason) = tank(host, player, click.pos, &held) {
            let _ = player.action_bar(host, reason.render());
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Module {
    fn block_entity(
        &self,
        _: mod_api::LevelSide<'_>,
        _: &mut mod_api::BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        let mut data = Compound::new();
        if self.0 == TANK {
            set_fuel(&mut data, 0);
        }
        Some(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrupt_or_partial_tanks_never_create_a_second_cell() {
        let mut data = Compound::new();
        assert_eq!(fuel(&data), 0);
        for (input, amount, state) in [
            (-1, 0, "empty"),
            (1, 1, "partial"),
            (3999, 3999, "partial"),
            (i32::MAX, 4000, "full"),
        ] {
            data.insert("FuelQE".into(), Tag::Int(input));
            assert_eq!(fuel(&data), amount);
            assert_eq!(gauge(fuel(&data)), state);
        }
    }
}
