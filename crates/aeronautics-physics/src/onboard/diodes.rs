//! Redstone diodes in the moving grid. Resolve direct dependencies before
//! sending their outputs to actuators, independent of the assembly order.
use super::{Axis, BlockCell, Dir, HashMap, Pos, VecDeque, is_potential_redstone_source};
use std::collections::HashSet;

pub(super) fn timed(cell: &BlockCell) -> bool {
    matches!(
        cell.id.as_str(),
        "simulated:redstone_inductor" | "simulated:redstone_accumulator"
    )
}

pub(super) fn collect(blocks: &[BlockCell], active: &[usize]) -> HashMap<usize, Dir> {
    active
        .iter()
        .enumerate()
        .filter_map(|(i, &index)| {
            let b = &blocks[index];
            if !timed(b) && !matches!(b.id.as_str(), "minecraft:comparator" | "minecraft:repeater")
            {
                return None;
            }
            let input = Dir::from_name(b.facing.as_str())?;
            (input.axis() != Axis::Y).then_some((i, input))
        })
        .collect()
}

fn offset(pos: Pos, dir: Dir) -> Pos {
    let delta = dir.normal();
    [0, 1, 2].map(|i| pos[i] + delta[i])
}

#[derive(Clone, Copy)]
enum Port {
    Rear,
    Side,
}

#[derive(Default)]
struct Inputs {
    rear: u8,
    side: u8,
    analog: Option<u8>,
    pending: usize,
}

impl Inputs {
    fn receive(&mut self, port: Port, value: u8) {
        let slot = match port {
            Port::Rear => &mut self.rear,
            Port::Side => &mut self.side,
        };
        *slot = (*slot).max(value);
    }

    // ComparatorBlock.getInputSignal and calculateOutputSignal. A strong
    // signal of 15 into a conductor takes precedence over an analog source behind it.
    fn output(&self, cell: &BlockCell) -> u8 {
        if cell.id == "minecraft:repeater" {
            // This snapshot does not model repeater delays or locking.
            return u8::from(self.rear > 0) * 15;
        }
        if timed(cell) {
            // Timed outputs are independent of this tick's input.
            let output = cell.machine.as_deref().map_or(0, |m| m.signal.min(15));
            return if cell.machine.as_deref().and_then(|m| m.get("inverted")) == Some("true") {
                15 - output
            } else {
                output
            };
        }
        let rear = if self.rear >= 15 {
            15
        } else {
            self.analog.unwrap_or(self.rear)
        };
        if cell.machine.as_deref().and_then(|m| m.get("mode")) == Some("subtract") {
            rear.saturating_sub(self.side)
        } else if self.side > rear {
            0
        } else {
            rear
        }
    }
}

pub(super) fn solve(
    diodes: &HashMap<usize, Dir>,
    blocks: &[BlockCell],
    active: &[usize],
    index: &HashMap<Pos, usize>,
    supports: &HashMap<Pos, u8>,
    signal: &mut [u8],
    outputs: &mut VecDeque<usize>,
) {
    let conductors: HashSet<_> = blocks
        .iter()
        .filter(|b| b.comparator_conductor)
        .map(|b| b.local)
        .collect();
    let cell = |i: usize| &blocks[active[i]];
    let mut inputs = HashMap::with_capacity(diodes.len());
    let mut feeds: HashMap<usize, Vec<(usize, Port)>> = HashMap::new();
    let mut ready = VecDeque::new();
    for (&i, &facing) in diodes {
        let gate = cell(i);
        let rear = offset(gate.local, facing);
        let comparator = gate.id == "minecraft:comparator";
        let mut ports = Inputs::default();
        if !timed(gate)
            && let Some(&power) = supports.get(&rear)
        {
            ports.receive(Port::Rear, power);
        }
        // A diode's facing points towards its input. Its output reaches us
        // only when its facing matches the direction from us to that diode.
        let mut connect = |from: Pos, dir: Dir, port: Port, strong_only: bool| {
            let Some(&j) = index.get(&offset(from, dir)) else {
                return;
            };
            let source = cell(j);
            if let Some(&other) = diodes.get(&j) {
                if dir == other && i != j {
                    feeds.entry(j).or_default().push((i, port));
                    ports.pending += 1;
                }
            } else if !strong_only
                && (matches!(
                    source.id.as_str(),
                    "minecraft:redstone_wire" | "minecraft:redstone_block"
                ) || (matches!(port, Port::Rear) && is_potential_redstone_source(&source.id)))
            {
                ports.receive(port, super::outgoing(source, dir.opposite(), signal[j]));
            }
        };
        if !timed(gate) {
            connect(gate.local, facing, Port::Rear, false);
        }
        if comparator {
            let side = facing.clockwise_about(Axis::Y);
            connect(gate.local, side, Port::Side, false);
            connect(gate.local, side.opposite(), Port::Side, false);
            let analog_at = |pos: Pos| {
                let source = cell(*index.get(&pos)?);
                if source.id.starts_with("simulated:") && crate::catalog::is_engine(&source.id) {
                    return Some(source.machine.as_deref().map_or(0, |m| m.signal.min(15)));
                }
                (source.id == "simulated:torsion_spring").then(|| {
                    source
                        .machine
                        .as_deref()
                        .and_then(|m| m.torsion_reading)
                        .filter(|(contact, _)| *contact == facing.opposite().normal())
                        .map_or(0, |(_, n)| n)
                })
            };
            let mut analog = analog_at(rear);
            if analog.is_none() && conductors.contains(&rear) {
                for dir in Dir::ALL {
                    if dir != facing.opposite() {
                        connect(rear, dir, Port::Rear, true);
                    }
                }
                analog = analog_at(offset(rear, facing));
            }
            ports.analog = analog;
        } else if gate.id == "minecraft:repeater"
            && !index.contains_key(&rear)
            && !supports.contains_key(&rear)
        {
            // A repeater lifted without its external source retains the
            // captured power until it has a modeled onboard input.
            ports.rear = u8::from(gate.powered) * 15;
        }
        if ports.pending == 0 {
            ready.push_back(i);
        }
        inputs.insert(i, ports);
    }
    // Each edge is visited once. Cycles have no settled value in this
    // snapshot and remain off until tick-level feedback is available.
    while let Some(i) = ready.pop_front() {
        let power = inputs[&i].output(cell(i));
        signal[i] = power;
        if power > 0 {
            outputs.push_back(i);
        }
        if let Some(dependents) = feeds.get(&i) {
            for &(j, port) in dependents {
                let target = inputs.get_mut(&j).unwrap();
                target.receive(port, power);
                target.pending -= 1;
                if target.pending == 0 {
                    ready.push_back(j);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Facing, mass::Machine, onboard::evaluate_onboard};

    fn spring(pos: Pos, contact: Dir, n: u8) -> BlockCell {
        let facing = if contact.axis() == Axis::X {
            Facing::North
        } else {
            Facing::East
        };
        BlockCell {
            machine: Some(Box::new(Machine {
                torsion_reading: Some((contact.normal(), n)),
                ..Default::default()
            })),
            ..BlockCell::new(pos, "simulated:torsion_spring", facing)
        }
    }

    fn subtract(pos: Pos, facing: Facing) -> BlockCell {
        BlockCell {
            machine: Some(Box::new(Machine {
                properties: vec![("mode".into(), "subtract".into())],
                ..Default::default()
            })),
            ..BlockCell::new(pos, "minecraft:comparator", facing)
        }
    }

    #[test]
    fn linked_receivers_ignore_neighbour_power_even_when_weak_or_off() {
        for id in [
            "simulated:directional_linked_receiver",
            "simulated:modulating_linked_receiver",
        ] {
            for raw in [None, Some(0), Some(4), Some(19)] {
                let expected = raw.unwrap_or(0).min(15);
                let mut cells = [
                    BlockCell {
                        powered: true,
                        machine: raw.map(|signal| {
                            Box::new(Machine {
                                signal,
                                ..Default::default()
                            })
                        }),
                        ..BlockCell::new([0; 3], id, Facing::North)
                    },
                    BlockCell::new([1, 0, 0], "minecraft:redstone_block", Facing::East),
                    BlockCell::new([-1, 0, 0], "aeronautics:steam_vent", Facing::Up),
                    BlockCell::new([0, 0, 1], "simulated:redstone_inductor", Facing::North),
                    BlockCell::new([0, 0, -1], "minecraft:comparator", Facing::South),
                    BlockCell::new([0, 0, -2], "create:clutch", Facing::West),
                ];
                for _ in 0..2 {
                    let net = evaluate_onboard(&cells, 64., 0.);
                    assert_eq!(net.signals.get(&[-1, 0, 0]).copied().unwrap_or(0), expected);
                    assert_eq!(net.redstone_inputs[&[0, 0, 1]], expected);
                    assert_eq!(net.signals.get(&[0, 0, -2]).copied().unwrap_or(0), expected);
                    cells.reverse();
                }
            }
        }
    }

    #[test]
    fn only_the_receiver_support_conducts_to_adjacent_diodes_and_actuators() {
        let mut cells = [
            BlockCell::new(
                [1, 0, -1],
                "simulated:directional_linked_receiver",
                Facing::East,
            ),
            BlockCell::new([0, 0, -1], "minecraft:stone", Facing::North),
            BlockCell::new([0; 3], "minecraft:comparator", Facing::North),
            BlockCell::new([0, 0, 1], "create:clutch", Facing::West),
            BlockCell::new([-1, 0, -1], "simulated:redstone_inductor", Facing::East),
            BlockCell::new([0, 1, -1], "aeronautics:steam_vent", Facing::Up),
            BlockCell::new([0, 0, -2], "minecraft:repeater", Facing::South),
            BlockCell::new([0, 0, -3], "create:clutch", Facing::West),
        ];
        for (facing, conductor, signal, expected) in [
            (Facing::East, true, 6, 6),
            (Facing::West, true, 6, 0),
            (Facing::East, false, 6, 0),
            (Facing::East, true, 0, 0),
        ] {
            cells[0].facing = facing;
            cells[0].machine = Some(Box::new(Machine {
                signal,
                ..Default::default()
            }));
            cells[1].comparator_conductor = conductor;
            cells[6].powered = signal == 0;
            for _ in 0..2 {
                let net = evaluate_onboard(&cells, 64., 0.);
                assert_eq!(net.signals.get(&[0, 0, 1]).copied().unwrap_or(0), expected);
                assert_eq!(net.redstone_inputs[&[-1, 0, -1]], expected);
                assert_eq!(net.signals.get(&[0, 1, -1]).copied().unwrap_or(0), expected);
                assert_eq!(
                    net.signals.get(&[0, 0, -3]).copied().unwrap_or(0),
                    u8::from(expected > 0) * 15
                );
                cells.reverse();
            }
        }
    }

    #[test]
    fn a_rear_repeater_only_feeds_its_output_face() {
        let mut cells = [
            BlockCell::new([0, 0, -1], "minecraft:repeater", Facing::North),
            BlockCell::new([0; 3], "minecraft:comparator", Facing::North),
            BlockCell::new([0, 0, 1], "create:clutch", Facing::West),
            BlockCell::new([1, 0, 0], "create:clutch", Facing::West),
        ];
        for (facing, powered, expected) in [
            (Facing::North, true, 15),
            (Facing::North, false, 0),
            (Facing::South, true, 0),
            (Facing::East, true, 0),
        ] {
            cells[0].facing = facing;
            cells[0].powered = powered;
            let net = evaluate_onboard(&cells, 64., 0.);
            assert_eq!(net.signals.get(&[0, 0, 1]).copied().unwrap_or(0), expected);
            assert!(!net.signals.contains_key(&[1, 0, 0]));
        }
    }

    #[test]
    fn chained_comparators_use_the_actual_side_output_in_either_block_order() {
        let mut cells = [
            spring([0, 0, -1], Dir::South, 10),
            subtract([0; 3], Facing::North),
            subtract([1, 0, 0], Facing::East),
            spring([2, 0, 0], Dir::West, 7),
            BlockCell::new([1, 0, 1], "minecraft:comparator", Facing::South),
            spring([1, 0, 2], Dir::North, 3),
            BlockCell::new([0, 0, 1], "minecraft:comparator", Facing::North),
            BlockCell::new([0, 0, 2], "create:clutch", Facing::East),
        ];
        // A side chain gives 7 - 3 = 4. The main line passes 10 - 4 = 6.
        for (facing, expected) in [(Facing::East, 6), (Facing::West, 10)] {
            cells[2].facing = facing;
            for _ in 0..2 {
                let net = evaluate_onboard(&cells, 64., 0.);
                assert_eq!(net.signals.get(&[0, 0, 2]), Some(&expected));
                assert!(!net.signals.contains_key(&[0, 0, -1]));
                cells.reverse();
            }
        }
    }

    #[test]
    fn a_diode_into_stone_overrides_the_spring_only_at_full_strength() {
        let mut cells = [
            spring([0, 0, -2], Dir::South, 3),
            BlockCell {
                comparator_conductor: true,
                ..BlockCell::new([0, 0, -1], "minecraft:stone", Facing::North)
            },
            BlockCell::new([0; 3], "minecraft:comparator", Facing::North),
            BlockCell::new([0, 0, 1], "create:clutch", Facing::East),
            BlockCell::new([1, 0, -1], "minecraft:comparator", Facing::East),
            spring([2, 0, -1], Dir::West, 14),
        ];
        for (power, expected) in [(14, 3), (15, 15)] {
            cells[5] = spring([2, 0, -1], Dir::West, power);
            let net = evaluate_onboard(&cells, 64., 0.);
            assert_eq!(net.signals.get(&[0, 0, 1]), Some(&expected));
        }
    }

    #[test]
    fn accumulator_samples_both_sides_and_never_passes_input_straight_through() {
        let mut cells = [
            BlockCell::new([0; 3], "simulated:redstone_accumulator", Facing::North),
            BlockCell::new([0, 0, 1], "aeronautics:steam_vent", Facing::North),
            BlockCell::new([0, 0, -1], "minecraft:redstone_block", Facing::North),
            BlockCell::new([1, 0, 0], "minecraft:repeater", Facing::East),
        ];
        cells[0].machine = Some(Box::new(Machine {
            signal: 4,
            ..Default::default()
        }));
        cells[3].powered = true;
        for (x, facing, expected) in [
            (1, Facing::East, true),
            (-1, Facing::West, true),
            (-1, Facing::East, false),
        ] {
            cells[3].local[0] = x;
            cells[3].facing = facing;
            let net = evaluate_onboard(&cells, 64., 0.);
            assert_eq!(net.redstone_inputs[&[0; 3]], 15);
            assert_eq!(net.discharging.contains(&[0; 3]), expected);
            assert_eq!(net.signals[&[0, 0, 1]], 4);
        }
    }

    #[test]
    fn an_inductor_samples_the_rear_and_outputs_its_saved_signal_only_to_the_front() {
        let mut cells = [
            BlockCell::new([0; 3], "simulated:redstone_inductor", Facing::North),
            BlockCell::new([0, 0, 1], "aeronautics:steam_vent", Facing::North),
            BlockCell::new([1, 0, 0], "aeronautics:steam_vent", Facing::North),
            BlockCell::new([0, 0, -1], "create:analog_lever", Facing::North),
        ];
        cells[3].machine = Some(Box::new(Machine {
            signal: 8,
            ..Default::default()
        }));
        for (inverted, output, expected) in [("false", 8, 8), ("true", 8, 7)] {
            cells[0].machine = Some(Box::new(Machine {
                properties: vec![("inverted".into(), inverted.into())],
                signal: output,
                ..Default::default()
            }));
            let net = evaluate_onboard(&cells, 64., 0.);
            assert_eq!(net.redstone_inputs.get(&[0, 0, 0]), Some(&8));
            assert_eq!(net.signals.get(&[0, 0, 1]), Some(&expected));
            assert!(!net.signals.contains_key(&[1, 0, 0]));
        }
        // The lever input is sampled, while the output remains the saved value.
        cells[0].machine = Some(Box::new(Machine {
            signal: 3,
            ..Default::default()
        }));
        let delayed = evaluate_onboard(&cells, 64., 0.);
        assert_eq!(delayed.redstone_inputs.get(&[0, 0, 0]), Some(&8));
        assert_eq!(delayed.signals.get(&[0, 0, 1]), Some(&3));

        // Even without another onboard source, an inverted inductor with saved
        // output zero emits 15. Captured powered state is not its output value.
        cells[0].powered = true;
        cells[0].machine = Some(Box::new(Machine {
            properties: vec![("inverted".into(), "true".into())],
            ..Default::default()
        }));
        let idle = evaluate_onboard(&cells[..3], 64., 0.);
        assert_eq!(idle.signals.get(&[0, 0, 1]), Some(&15));
        cells[2].id = "minecraft:redstone_block".into();
        cells[0].machine = None;
        let side = evaluate_onboard(&cells[..3], 64., 0.);
        assert_eq!(side.redstone_inputs.get(&[0, 0, 0]), Some(&0));
        assert!(!side.signals.contains_key(&[0, 0, 1]));
    }

    #[test]
    fn a_repeater_amplifies_a_live_rear_source_without_accepting_side_power() {
        let mut cells = [
            BlockCell::new([0, 0, -1], "create:analog_lever", Facing::North),
            BlockCell::new([0; 3], "minecraft:repeater", Facing::North),
            BlockCell::new([1, 0, 0], "minecraft:redstone_block", Facing::East),
            BlockCell::new([0, 0, 1], "aeronautics:steam_vent", Facing::North),
        ];
        for (power, expected) in [(1, 15), (0, 0)] {
            cells[0].machine = Some(Box::new(Machine {
                signal: power,
                ..Default::default()
            }));
            let net = evaluate_onboard(&cells, 64., 0.);
            assert_eq!(net.signals.get(&[0, 0, 1]).copied().unwrap_or(0), expected);
        }
    }
}
