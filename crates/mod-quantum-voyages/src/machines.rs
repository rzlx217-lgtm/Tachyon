//! A measured shaft load and a portable source. The authoritative reservoir
//! lives in the block entity. Only its four luminous segments are block states.
use create_kinetics::{Axis, Dir, Kind, Node, Pos};
use mod_api::{
    BlockEntityPart, BlockEntityRef, BlockPart, Compound, Hand, HostBlockStates, HostTransaction,
    Identifier, InteractionResult, ItemStack, LevelHost, PlayerRef, Registrar, ServerHost,
    SoundSource, Tag, Text,
};

use crate::{
    Failure, ReportNode, number, text,
    travel::{self, Route},
};

pub(super) mod refuel;

pub(super) const DRIVE: &str = "create_quantum:quantum_drive";
pub(super) const MOTOR: &str = "create_quantum:quantum_motor";
pub(super) const EMPTY: &str = "create_quantum:quantum_cell";
pub(super) const CHARGED: &str = "create_quantum:charged_cell";

const COIL: &str = "create_quantum:accelerator_coil";
const SHARD: &str = "minecraft:amethyst_shard";
const CRYSTAL: &str = "create_quantum:accelerated_crystal";
// Keep fractions from slow wheels and reduction gears without accumulating float error.
const SCALE: i32 = 256;
const CELL: i32 = crate::rocket::CELL_QE * SCALE;
const DRAIN: i32 = 10 * SCALE;
const CHARGE: &str = "QuantumCharge";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Machine {
    Drive,
    Motor,
}

struct Connected {
    machine: Machine,
    report: ReportNode,
}

pub(super) fn register(r: &mut dyn Registrar, report: ReportNode) {
    for (id, machine) in [(DRIVE, Machine::Drive), (MOTOR, Machine::Motor)] {
        // Attaching a block entity part also installs its BlockPart.
        let kind = r.block_entity_type(id).blocks(&[id]).build();
        r.block_entity_part(&kind, Connected { machine, report })
            .expect("quantum block entity");
    }
}

/// A closed beam line surrounds the drive in the horizontal plane.
/// Inspect on use, so removing even one corner invalidates the next shot
/// without a ticking block entity on every coil.
fn accelerator(pos: Pos, mut coil: impl FnMut(Pos) -> bool) -> i32 {
    let mut count = 0;
    for dx in -1..=1 {
        for dz in -1..=1 {
            if (dx != 0 || dz != 0) && coil([pos[0] + dx, pos[1], pos[2] + dz]) {
                count += 1;
            }
        }
    }
    count
}

fn beam_energy(energy: i32, coils: i32) -> Result<i32, Failure> {
    if coils != 8 {
        return Err(Failure::Message("create_quantum.ring_open"));
    }
    spend(energy, CELL)
}

impl Machine {
    fn capacity(self) -> i32 {
        match self {
            Self::Drive => 2 * CELL,
            Self::Motor => CELL,
        }
    }

    fn read(self, data: &Compound) -> i32 {
        match data.get(&CHARGE.into()) {
            Some(Tag::Int(n)) => (*n).clamp(0, self.capacity()),
            _ => 0,
        }
    }

    fn node(self, axis: Axis, energy: i32) -> Node {
        let mut node = Node::passive(Kind::Shaft(axis));
        match self {
            Self::Drive => node.impact = 16.,
            Self::Motor if energy >= DRAIN => {
                node.generated = 64.;
                node.capacity = 16.;
            }
            Self::Motor => {}
        }
        node
    }

    fn step(self, energy: i32, rpm: f32, broken: bool) -> i32 {
        match self {
            Self::Drive
                if !broken && rpm.is_finite() && rpm.abs() <= create_kinetics::MAX_SPEED =>
            {
                // 8 RPM produces 1 QE/tick. Round down, never mint work at zero speed.
                (energy + (rpm.abs() * (SCALE / 8) as f32) as i32).min(self.capacity())
            }
            // Running time is spent even when the output stalls or has no consumers.
            Self::Motor => (energy - DRAIN).max(0),
            _ => energy,
        }
    }

    fn segments(self, energy: i32) -> &'static str {
        match 4 * energy / self.capacity() {
            1 => "one",
            2 => "two",
            3 => "three",
            4 => "full",
            _ => "empty",
        }
    }

    fn interact(
        self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        pos: Pos,
        held: &str,
    ) -> Result<(), Failure> {
        let level = player.level(host).ok_or(Failure::Unavailable)?;
        let entity = host.block_entity(level, pos).ok_or(Failure::Unavailable)?;
        let energy = self.read(&entity.data(host).ok_or(Failure::Unavailable)?);
        let coils = if self == Self::Drive && matches!(held, SHARD | "create:wrench" | "") {
            accelerator(pos, |p| {
                level
                    .block_state(host, p)
                    .and_then(|s| host.block_state_string(s))
                    .is_some_and(|s| s.split('[').next() == Some(COIL))
            })
        } else {
            0
        };
        if held.is_empty() || held == "create:wrench" {
            if coils > 0 {
                let _ = player.action_bar(
                    host,
                    Text::translate(
                        "create_quantum.beam_status",
                        vec![number(coils), number(energy / SCALE)],
                    ),
                );
                return Ok(());
            }
            let key = match self {
                Self::Drive => "create_quantum.drive",
                Self::Motor => "create_quantum.motor",
            };
            let _ = player.action_bar(host, Text::translate(key, vec![number(energy / SCALE)]));
            return Ok(());
        }
        if self == Self::Drive
            && let Some(route) = Route::chart(held)
        {
            return travel::launch(host, player, route, |host, cost| {
                save(host, entity, spend(energy, cost * SCALE)?)
            });
        }
        let (next, replacement) = match (self, held) {
            (Self::Drive, SHARD) => (beam_energy(energy, coils)?, CRYSTAL),
            (Self::Drive, EMPTY) => (spend(energy, CELL)?, CHARGED),
            (Self::Motor, CHARGED) if energy == 0 => (CELL, EMPTY),
            (Self::Motor, CHARGED) => return Err(Failure::Message("create_quantum.busy")),
            _ => return Err(Failure::Message("create_quantum.cell_hint")),
        };
        host.transaction(|host, _| {
            exchange_cell(host, player, held, replacement)?;
            save(host, entity, next)
        })?;
        let _ = level.play_sound(
            host,
            "minecraft:block.amethyst_block.chime",
            pos.map(|v| f64::from(v) + 0.5),
            SoundSource::Blocks,
            0.8,
            1.2,
        );
        let _ = player.action_bar(
            host,
            text(if replacement == CRYSTAL {
                "create_quantum.beam_done"
            } else if self == Self::Drive {
                "create_quantum.charged"
            } else {
                "create_quantum.running"
            }),
        );
        Ok(())
    }
}

/// Re-read the selected slot inside the caller's transaction. A stale click
/// cannot spend a different stack, even when the client changed hotbar slots.
pub(super) fn exchange_cell(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    held: &str,
    replacement: &str,
) -> Result<(), Failure> {
    let slot = player.selected_slot(host).ok_or(Failure::Unavailable)? as u32;
    let stack = player
        .inventory_slots(host)
        .ok_or(Failure::Unavailable)?
        .into_iter()
        .find(|(index, _)| *index == slot)
        .ok_or(Failure::Unavailable)?
        .1;
    if stack.count() != 1 || stack.item().id(host) != held {
        return Err(Failure::Unavailable);
    }
    let item = host
        .item_key(&Identifier::parse(replacement).map_err(|_| Failure::Unavailable)?)
        .ok_or(Failure::Unavailable)?;
    player
        .set_inventory_slot(host, slot, Some(ItemStack::of(item)))
        .map_err(|_| Failure::Unavailable)
}

fn spend(energy: i32, cost: i32) -> Result<i32, Failure> {
    if energy >= cost {
        Ok(energy - cost)
    } else {
        Err(Failure::Low {
            available: energy / SCALE,
            required: cost / SCALE,
        })
    }
}

fn save(host: &mut dyn ServerHost, entity: BlockEntityRef, energy: i32) -> Result<(), Failure> {
    let change = Compound::from([(CHARGE.into(), Tag::Int(energy))]);
    (entity.merge_data(host, change) == Ok(true))
        .then_some(())
        .ok_or(Failure::Unavailable)
}

#[mod_api::horizon_part]
impl BlockPart for Connected {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<mod_api::BlockState>> {
        let axis = Dir::from_normal(event.context.face.normal())?.axis();
        Some(level.state_with_property(event.state, "axis", axis.name()))
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        if click.hand != Hand::Main {
            return None;
        }
        let held = click.stack.map(|s| s.item().id(host)).unwrap_or_default();
        if held == SHARD
            && self.machine == Machine::Drive
            && click.stack.is_some_and(|s| s.count() != 1)
        {
            let player = host.player(click.player)?;
            let _ = player.action_bar(host, text("create_quantum.single_shard"));
            return Some(InteractionResult::Fail);
        }
        if !(held == SHARD && self.machine == Machine::Drive)
            && !matches!(held.as_str(), "" | "create:wrench" | EMPTY | CHARGED)
            && Route::chart(&held).is_none()
        {
            return None;
        }
        let player = host.player(click.player)?;
        if player.is_spectator(host) != Some(false) || player.is_fake(host) != Some(false) {
            return Some(InteractionResult::Fail);
        }
        if let Err(msg) = self.machine.interact(host, player, click.pos, &held) {
            let _ = player.action_bar(host, msg.render());
        }
        Some(InteractionResult::Success)
    }

    fn has_analog_output(&self, _: &dyn LevelHost, event: &mut mod_api::HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, level: &dyn LevelHost, event: &mut mod_api::AnalogOutputEvent) {
        event.output = match level
            .state_string(event.state)
            .as_deref()
            .unwrap_or_default()
        {
            s if s.contains("charge=full") => 15,
            s if s.contains("charge=three") => 12,
            s if s.contains("charge=two") => 8,
            s if s.contains("charge=one") => 4,
            _ => 0,
        };
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Connected {
    fn block_entity(
        &self,
        _: mod_api::LevelSide<'_>,
        _: &mut mod_api::BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::from([(CHARGE.into(), Tag::Int(0))]))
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
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        let dim = host.dimension();
        let Some(state) = host.level(dim).and_then(|l| l.block_state(host, event.pos)) else {
            return;
        };
        let states = host.block_states();
        let Some(axis) = state
            .property(&states, "axis")
            .ok()
            .flatten()
            .and_then(Axis::from_name)
        else {
            return;
        };
        let machine = self.machine;
        let before = machine.read(&event.entity.nbt);
        let (rpm, broken) = (self.report)(dim, event.pos, machine.node(axis, before));
        let after = machine.step(before, rpm, broken);
        if after != before {
            event.entity.nbt.insert(CHARGE.into(), Tag::Int(after));
            *event.reply = mod_api::BlockEntityTickReply::Changed;
        }
        let segments = machine.segments(after);
        if state.property(&states, "charge") != Ok(Some(segments)) {
            host.set_block_property(event.pos, "charge", segments);
        }
    }
}

#[cfg(test)]
mod tests;
