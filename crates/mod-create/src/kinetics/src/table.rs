//! The mod's table of kinetic blocks: what the server's block entities report each tick, and
//! the speeds the last solve gave them. No game types, so it is tested here.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::{
    Axis, Dir, Kind, Network, Node, Pos, ShaftSource, TurnAngle, analog_cog_ratio,
    solve_with_analog_transmissions,
};

/// `Direction.getNearest` of a player's look (`getNearestLookingDirection`).
pub fn looking(yaw: f32, pitch: f32) -> Dir {
    let (yaw, pitch) = (yaw.to_radians(), pitch.to_radians());
    let look = [
        -yaw.sin() * pitch.cos(),
        -pitch.sin(),
        yaw.cos() * pitch.cos(),
    ];
    let (axis, _) = look
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .expect("three components");
    match (axis, look[axis] > 0.0) {
        (0, true) => Dir::East,
        (0, false) => Dir::West,
        (1, true) => Dir::Up,
        (1, false) => Dir::Down,
        (_, true) => Dir::South,
        (_, false) => Dir::North,
    }
}

struct Transmission {
    power: u8,
    disconnected: bool,
}

struct Output {
    command: ShaftSource,
    seen: u64,
    // Output RPM and rear angle limit from the same completed solve.
    solved: Option<(f32, Option<f64>)>,
}

/// Every kinetic block the server ticked lately, by dimension, and what solving them gave.
#[derive(Default)]
pub struct Networks {
    /// Counts the server's running ticks.
    tick: u64,
    /// Each block with the tick it last reported in.
    nodes: HashMap<&'static str, BTreeMap<Pos, (Node, u64)>>,
    /// The chains of each Chain Conveyor that reported them (world positions of the conveyors
    /// they reach), with the tick it last reported in.
    links: HashMap<&'static str, BTreeMap<Pos, (Vec<Pos>, u64)>>,
    transmissions: HashMap<&'static str, BTreeMap<Pos, Transmission>>,
    outputs: HashMap<&'static str, BTreeMap<Pos, Output>>,
    speeds: HashMap<&'static str, BTreeMap<Pos, f32>>,
    /// The speeds as they would be without overstress (`Solution::theoretical`).
    theoretical: HashMap<&'static str, BTreeMap<Pos, f32>>,
    /// Blocks the last solve found jammed: each breaks in its next tick.
    breaks: HashMap<&'static str, BTreeSet<Pos>>,
    /// The network each block was in at the last solve, and what each added up to
    /// (`Solution::network_of`, `Solution::networks`).
    stress: HashMap<&'static str, (BTreeMap<Pos, usize>, Vec<Network>)>,
    /// A block appeared, changed or went away since the last solve.
    dirty: bool,
}

impl Networks {
    /// A block entity's tick: records the block and answers its speed and whether it breaks.
    pub fn report(&mut self, dimension: &'static str, pos: Pos, node: Node) -> (f32, bool) {
        // An ordinary cog may replace a transmission without changing Kind.
        if let Some(parts) = self.transmissions.get_mut(dimension) {
            self.dirty |= parts.remove(&pos).is_some();
        }
        self.report_node(dimension, pos, node)
    }

    /// A side cog with an adjustable ratio. A changed signal or axis needs a
    /// fresh solve before a previous overspeed indication can be used.
    pub fn report_analog_transmission(
        &mut self,
        dimension: &'static str,
        pos: Pos,
        axis: Axis,
        power: u8,
    ) -> bool {
        let power = power.min(15);
        let kind = Kind::Cogwheel(axis);
        let same_axis = self.kind_at(dimension, pos) == Some(kind);
        self.report_node(dimension, pos, Node::passive(kind));
        let parts = self.transmissions.entry(dimension).or_default();
        if same_axis
            && let Some(part) = parts.get(&pos)
            && part.power == power
        {
            return part.disconnected;
        }
        parts.insert(
            pos,
            Transmission {
                power,
                disconnected: false,
            },
        );
        self.dirty = true;
        false
    }

    fn report_node(&mut self, dimension: &'static str, pos: Pos, node: Node) -> (f32, bool) {
        let tick = self.tick;
        let nodes = self.nodes.entry(dimension).or_default();
        if nodes.insert(pos, (node, tick)).map(|(old, _)| old) != Some(node) {
            self.dirty = true;
        }
        let breaks = self
            .breaks
            .get_mut(dimension)
            .is_some_and(|breaks| breaks.remove(&pos));
        let speed = self
            .speeds
            .get(dimension)
            .and_then(|speeds| speeds.get(&pos))
            .copied()
            .unwrap_or(0.0);
        (speed, breaks)
    }

    /// Report independent shaft ends. Only advance the machine after its exact
    /// command has participated in a solve, including after a load or rotation.
    /// The new output is published for the following tick, like ordinary nodes.
    pub fn report_split(
        &mut self,
        dimension: &'static str,
        pos: Pos,
        input: Node,
        mut command: ShaftSource,
        advance: impl FnOnce(f32, f32, Option<f64>) -> (f32, Option<TurnAngle>),
    ) {
        let same = self.kind_at(dimension, pos) == Some(input.kind);
        let (rpm, broken) = self.report(dimension, pos, input);
        let outputs = self.outputs.entry(dimension).or_default();
        let old = outputs.get(&pos);
        if same
            && let Some(previous) = old
            && previous.seen < self.tick
            && previous.command == command
            && let Some((actual, limit)) = previous.solved
        {
            (command.rpm, command.turn_angle) =
                advance(if broken { 0. } else { rpm }, actual, limit);
        }
        let changed = old.is_none_or(|o| o.command != command) || !same;
        let solved = if changed {
            None
        } else {
            old.and_then(|o| o.solved)
        };
        self.dirty |= changed;
        outputs.insert(
            pos,
            Output {
                command,
                seen: self.tick,
                solved,
            },
        );
    }

    /// [`Networks::report`] for a Chain Conveyor, which also names the conveyors its chains
    /// reach (`links`, world positions).
    pub fn report_linked(
        &mut self,
        dimension: &'static str,
        pos: Pos,
        node: Node,
        links: &[Pos],
    ) -> (f32, bool) {
        let tick = self.tick;
        let known = self.links.entry(dimension).or_default();
        if known
            .insert(pos, (links.to_vec(), tick))
            .map(|(old, _)| old)
            .as_deref()
            != Some(links)
        {
            self.dirty = true;
        }
        self.report(dimension, pos, node)
    }

    /// What the block at `pos` last reported to be, if it ticked lately: a placing block
    /// reads its neighbours' shaft ends from it (`has_shaft`).
    pub fn kind_at(&self, dimension: &str, pos: Pos) -> Option<Kind> {
        Some(self.nodes.get(dimension)?.get(&pos)?.0.kind)
    }

    /// The speed the last solve gave the block at `pos`, in RPM.
    pub fn speed_at(&self, dimension: &str, pos: Pos) -> Option<f32> {
        self.speeds.get(dimension)?.get(&pos).copied()
    }

    /// The speed the block at `pos` would turn at were its network not overstressed, in RPM
    /// (`KineticBlockEntity.getTheoreticalSpeed`).
    pub fn theoretical_at(&self, dimension: &str, pos: Pos) -> Option<f32> {
        self.theoretical.get(dimension)?.get(&pos).copied()
    }

    /// The stress, capacity and overstress of the network the block at `pos` was in at the
    /// last solve: what Create's stressometer reads (`KineticNetwork`).
    pub fn network_at(&self, dimension: &str, pos: Pos) -> Option<Network> {
        let (network_of, networks) = self.stress.get(dimension)?;
        networks.get(*network_of.get(&pos)?).copied()
    }

    /// The start of a server tick: forgets blocks that stopped ticking (broken, or their chunk
    /// unloaded) and solves again if anything changed.
    pub fn advance(&mut self) {
        self.tick += 1;
        let tick = self.tick;
        for nodes in self.nodes.values_mut() {
            let before = nodes.len();
            nodes.retain(|_, (_, seen)| *seen + 1 >= tick);
            self.dirty |= nodes.len() != before;
        }
        for outputs in self.outputs.values_mut() {
            let before = outputs.len();
            outputs.retain(|_, output| output.seen + 1 >= tick);
            self.dirty |= outputs.len() != before;
        }
        for links in self.links.values_mut() {
            let before = links.len();
            links.retain(|_, (_, seen)| *seen + 1 >= tick);
            self.dirty |= links.len() != before;
        }
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        self.speeds.clear();
        self.theoretical.clear();
        self.breaks.clear();
        self.stress.clear();
        for (&dimension, nodes) in &self.nodes {
            let nodes = nodes.iter().map(|(pos, (node, _))| (*pos, *node)).collect();
            let links: BTreeMap<Pos, Vec<Pos>> = self
                .links
                .get(dimension)
                .map(|known| {
                    known
                        .iter()
                        .map(|(pos, (to, _))| (*pos, to.clone()))
                        .collect()
                })
                .unwrap_or_default();
            let outputs = self.outputs.entry(dimension).or_default();
            let sources = outputs
                .iter()
                .filter(|(_, o)| o.command.rpm != 0.)
                .map(|(&pos, o)| (pos, o.command))
                .collect();
            let parts = self.transmissions.entry(dimension).or_default();
            parts.retain(|pos, _| self.nodes[dimension].contains_key(pos));
            let ratios = parts
                .iter()
                .map(|(&pos, part)| (pos, analog_cog_ratio(part.power)))
                .collect();
            let (solution, disconnected) =
                solve_with_analog_transmissions(&nodes, &links, &sources, &ratios);
            for (pos, part) in parts {
                part.disconnected = disconnected.contains(pos);
            }
            for (&pos, output) in outputs {
                output.solved = Some((
                    output.command.solved_speed(pos, &nodes, &solution),
                    solution.angle_limit(pos),
                ));
            }
            self.breaks
                .insert(dimension, solution.breaks.into_iter().collect());
            self.speeds.insert(dimension, solution.speeds);
            self.theoretical.insert(dimension, solution.theoretical);
            self.stress
                .insert(dimension, (solution.network_of, solution.networks));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Axis, Kind};

    const MOTOR_CAPACITY: f32 = 16384.0;

    #[test]
    fn split_output_observes_the_solved_load_and_expires_even_when_a_shaft_replaces_it() {
        let dim = "test:split";
        let mut table = Networks::default();
        let input = Node {
            impact: 16.,
            ..Node::passive(Kind::shafts(&[Dir::West]))
        };
        let mut output = ShaftSource {
            turn_angle: None,
            face: Dir::East,
            rpm: -32.,
            capacity: 8.,
        };
        let pos = [1, 0, 0];
        let front = [2, 0, 0];
        let mut load = Node {
            impact: 8.,
            ..Node::passive(Kind::Shaft(Axis::X))
        };
        table.report(dim, [0; 3], motor());
        table.report_split(dim, pos, input, output, |_, _, _| panic!("cold start"));
        table.report(dim, front, load);
        table.advance();
        assert_eq!(table.speed_at(dim, front), Some(-32.));
        assert_eq!(table.network_at(dim, front).unwrap().capacity, 256.);
        assert_eq!(table.network_at(dim, pos).unwrap().stress, 256.);
        table.report(dim, [0; 3], motor());
        table.report_split(dim, pos, input, output, |rear, actual, _| {
            assert_eq!((rear, actual), (16., -32.));
            (48., None)
        });
        output.rpm = 48.;
        load.impact = 9.;
        table.report(dim, front, load);
        table.advance();
        assert!(table.network_at(dim, front).unwrap().overstressed);
        table.report_split(dim, pos, input, output, |rear, actual, _| {
            assert_eq!((rear, actual), (16., 0.));
            (48., None)
        });
        load.impact = 8.;
        table.report(dim, front, load);
        table.advance();
        assert_eq!(table.speed_at(dim, front), Some(48.));
        table.report(dim, pos, Node::passive(Kind::Shaft(Axis::X)));
        table.report(dim, front, load);
        table.advance();
        assert_eq!(table.speed_at(dim, front), Some(0.));
        assert_eq!(table.network_at(dim, front).unwrap().capacity, 0.);
    }

    #[test]
    fn a_new_split_turn_at_constant_rpm_reaches_the_next_machine_on_the_next_solve() {
        let mut table = Networks::default();
        let dim = "test:turn";
        let rear = Node::passive(Kind::shafts(&[Dir::West]));
        let mut command = ShaftSource {
            face: Dir::East,
            rpm: 32.,
            capacity: 8.,
            turn_angle: TurnAngle::from_relative(0.5),
        };
        let idle = ShaftSource {
            rpm: 0.,
            turn_angle: None,
            ..command
        };
        for expected in [None, Some(16.), Some(48.)] {
            table.report_split(dim, [0; 3], rear, command, |_, _, _| {
                command.turn_angle = TurnAngle::from_relative(1.5);
                (32., command.turn_angle)
            });
            let mut received = None;
            table.report_split(dim, [1, 0, 0], rear, idle, |rpm, _, limit| {
                assert_eq!(rpm, 32.);
                received = limit;
                (0., None)
            });
            assert_eq!(received, expected);
            table.advance();
        }
    }

    #[test]
    fn looking_follows_minecrafts_yaw_and_pitch() {
        assert_eq!(looking(0.0, 0.0), Dir::South);
        assert_eq!(looking(90.0, 0.0), Dir::West);
        assert_eq!(looking(180.0, 0.0), Dir::North);
        assert_eq!(looking(-90.0, 0.0), Dir::East);
        assert_eq!(looking(45.0, 80.0), Dir::Down);
        assert_eq!(looking(45.0, -80.0), Dir::Up);
    }

    #[test]
    fn transmission_updates_the_mesh_and_expires_on_replacement_or_unload() {
        let mut table = Networks::default();
        let dim = "test:analog";
        let pos = [1, 0, 0];
        let side = [1, 1, 0];
        let shaft = [2, 0, 0];
        let cog = Node::passive(Kind::Cogwheel(Axis::X));
        for (power, expected) in [(0, -16.), (1, -14.), (7, -8.), (14, -1.), (15, 0.)] {
            table.report(dim, [0; 3], motor());
            assert!(!table.report_analog_transmission(dim, pos, Axis::X, power));
            table.report(dim, side, Node { impact: 3., ..cog });
            table.report(dim, shaft, Node::passive(Kind::Shaft(Axis::X)));
            table.advance();
            assert_eq!(table.speed_at(dim, shaft), Some(16.));
            assert_eq!(table.speed_at(dim, side), Some(expected));
            assert_eq!(
                table.network_at(dim, pos).unwrap().stress,
                3. * expected.abs()
            );
        }
        table.report(dim, [0; 3], motor());
        table.report(dim, pos, cog);
        table.report(dim, side, cog);
        table.advance();
        assert_eq!(table.speed_at(dim, side), Some(-16.));
        table.report_analog_transmission(dim, pos, Axis::X, 7);
        table.advance();
        table.advance();
        assert!(table.transmissions[dim].is_empty());
        assert!(table.speed_at(dim, pos).is_none());
    }

    #[test]
    fn reciprocal_overspeed_recovers_without_breaking_an_unrelated_mesh() {
        let mut table = Networks::default();
        let pos = [1, 0, 0];
        let side = [1, 1, 0];
        let motor_pos = [0, 1, 0];
        let cog = Node::passive(Kind::Cogwheel(Axis::X));
        for rpm in [32., 32., 16., 16.] {
            for (dim, power) in [("test:fast", 14), ("test:slow", 7)] {
                table.report(
                    dim,
                    motor_pos,
                    Node {
                        generated: rpm,
                        ..motor()
                    },
                );
                table.report(dim, side, cog);
                table.report_analog_transmission(dim, pos, Axis::X, power);
            }
            table.advance();
            let disconnected = rpm > 16.;
            assert_eq!(table.speed_at("test:fast", side), Some(rpm));
            assert_eq!(
                table.speed_at("test:fast", pos),
                Some(if disconnected { 0. } else { -256. })
            );
            assert_eq!(table.speed_at("test:slow", pos), Some(-2. * rpm));
            assert_eq!(
                table.report_analog_transmission("test:fast", pos, Axis::X, 14),
                disconnected
            );
            assert!(!table.report_analog_transmission("test:slow", pos, Axis::X, 7));
            assert!(table.breaks["test:fast"].is_empty());
        }
    }

    #[test]
    fn a_faster_side_motor_can_drive_back_toward_the_first_motor() {
        for side_y in [-1, 1] {
            let mut table = Networks::default();
            let dim = "test:two_motors";
            let pos = [1, 0, 0];
            let side = [1, side_y, 0];
            table.report(dim, [0; 3], motor());
            table.report_analog_transmission(dim, pos, Axis::X, 14);
            table.report(dim, side, Node::passive(Kind::Cogwheel(Axis::X)));
            table.report(
                dim,
                [0, side_y, 0],
                Node {
                    generated: -32.,
                    ..motor()
                },
            );
            table.advance();
            assert!(table.report_analog_transmission(dim, pos, Axis::X, 14));
            assert!(table.breaks[dim].is_empty());
            assert_eq!(table.speed_at(dim, pos), Some(16.));
            assert_eq!(table.speed_at(dim, side), Some(-32.));
        }
    }

    #[test]
    fn a_chain_retains_the_first_reduction_when_only_the_second_overspeeds() {
        let mut table = Networks::default();
        let dim = "test:chain";
        let first = [1, 1, 0];
        let second = [2, 2, 0];
        let cog = Node::passive(Kind::Cogwheel(Axis::X));
        table.report(dim, [0; 3], motor());
        table.report(dim, [1, 0, 0], cog);
        table.report_analog_transmission(dim, first, Axis::X, 7);
        table.report(dim, [2, 1, 0], cog);
        table.report_analog_transmission(dim, second, Axis::X, 14);
        table.advance();
        assert!(!table.report_analog_transmission(dim, first, Axis::X, 7));
        assert!(table.report_analog_transmission(dim, second, Axis::X, 14));
        assert_eq!(table.speed_at(dim, first), Some(-32.));
        assert_eq!(table.speed_at(dim, second), Some(0.));
        assert!(table.breaks[dim].is_empty());
    }

    #[test]
    fn opposing_motors_still_jam_with_an_adjustable_cog() {
        let mut table = Networks::default();
        let dim = "test:jam";
        table.report(dim, [0; 3], motor());
        table.report_analog_transmission(dim, [1, 0, 0], Axis::X, 7);
        table.report(dim, [1, 1, 0], Node::passive(Kind::Cogwheel(Axis::X)));
        table.report(dim, [0, 1, 0], motor());
        table.advance();
        assert_eq!(table.breaks[dim].len(), 1);
        assert!(!table.report_analog_transmission(dim, [1, 0, 0], Axis::X, 7));
    }

    fn motor() -> Node {
        Node {
            kind: Kind::Motor(Dir::East),
            generated: 16.0,
            capacity: MOTOR_CAPACITY,
            impact: 0.0,
        }
    }

    #[test]
    fn a_block_turns_the_tick_after_it_reports_and_stops_when_its_motor_goes() {
        let dimension = "minecraft:overworld";
        let shaft = Node::passive(Kind::Shaft(Axis::X));
        let mut networks = Networks::default();
        networks.advance();
        assert_eq!(networks.report(dimension, [0, 0, 0], motor()), (0.0, false));
        assert_eq!(networks.report(dimension, [1, 0, 0], shaft), (0.0, false));
        networks.advance();
        assert_eq!(
            networks.report(dimension, [0, 0, 0], motor()),
            (16.0, false)
        );
        assert_eq!(networks.report(dimension, [1, 0, 0], shaft), (16.0, false));
        // The motor is broken: it reports no more.
        networks.advance();
        assert_eq!(networks.report(dimension, [1, 0, 0], shaft), (16.0, false));
        networks.advance();
        assert_eq!(networks.report(dimension, [1, 0, 0], shaft), (0.0, false));
    }

    #[test]
    fn a_block_can_ask_what_its_neighbour_is_and_what_its_network_carries() {
        let dimension = "minecraft:overworld";
        let shaft = Node::passive(Kind::Shaft(Axis::X));
        let mut load = shaft;
        load.impact = 256.0;
        let mut networks = Networks::default();
        networks.advance();
        networks.report(dimension, [0, 0, 0], motor());
        networks.report(dimension, [1, 0, 0], load);
        networks.report(dimension, [2, 0, 0], shaft);
        assert_eq!(networks.network_at(dimension, [2, 0, 0]), None);
        networks.advance();
        assert_eq!(
            networks.kind_at(dimension, [1, 0, 0]),
            Some(Kind::Shaft(Axis::X))
        );
        assert_eq!(networks.kind_at(dimension, [5, 0, 0]), None);
        let network = networks.network_at(dimension, [2, 0, 0]).unwrap();
        assert_eq!(network.capacity, MOTOR_CAPACITY * 16.0);
        assert_eq!(network.stress, 256.0 * 16.0);
        assert!(!network.overstressed);
        assert_eq!(networks.network_at(dimension, [9, 9, 9]), None);
    }

    #[test]
    fn chain_conveyors_turn_with_the_chain_their_ticks_report_and_stop_when_it_goes() {
        let dimension = "minecraft:overworld";
        let conveyor = Node::passive(Kind::chain_conveyor());
        let mut networks = Networks::default();
        networks.advance();
        networks.report(
            dimension,
            [0, -1, 0],
            Node {
                kind: Kind::Motor(Dir::Up),
                ..motor()
            },
        );
        networks.report_linked(dimension, [0, 0, 0], conveyor, &[[6, 0, 0]]);
        networks.report_linked(dimension, [6, 0, 0], conveyor, &[[0, 0, 0]]);
        networks.advance();
        assert_eq!(
            networks
                .report_linked(dimension, [6, 0, 0], conveyor, &[[0, 0, 0]])
                .0,
            16.0
        );
        // The chain is taken off (the first conveyor reports none, the other still lists it, as
        // Create's `removeInvalidConnections` takes a moment to drop it): the link goes with the
        // report, and the far conveyor stops once nothing reports the chain.
        networks.report(
            dimension,
            [0, -1, 0],
            Node {
                kind: Kind::Motor(Dir::Up),
                ..motor()
            },
        );
        networks.report_linked(dimension, [0, 0, 0], conveyor, &[]);
        networks.advance();
        networks.advance();
        assert_eq!(
            networks
                .report_linked(dimension, [6, 0, 0], conveyor, &[])
                .0,
            0.0
        );
    }

    #[test]
    fn a_jammed_block_is_told_to_break_once() {
        let dimension = "minecraft:overworld";
        let mut against = motor();
        against.kind = Kind::Motor(Dir::West);
        against.generated = -64.0;
        let mut networks = Networks::default();
        networks.advance();
        networks.report(dimension, [0, 0, 0], motor());
        networks.report(dimension, [1, 0, 0], against);
        networks.advance();
        assert_eq!(networks.report(dimension, [0, 0, 0], motor()), (0.0, true));
        assert_eq!(networks.report(dimension, [0, 0, 0], motor()), (0.0, false));
    }
}
