//! The switching and pass-through blocks of Create: Connected (the add-on `create_connected`
//! 1.3.4), written from what the mod does as seen from outside: its block states, constants and
//! the signatures and calls of its classes. How their ends relate is `create_kinetics::Kind`
//! (`parallel_gearbox`, `six_way_gearbox`, `brass_gearbox`, `chain_cogwheel`, `one_way`,
//! `cross_connector`); here are the decisions their block entities make.
//!
//! Known differences from the mod, for the README:
//! - Its clutches re-attach to the network in the tick after they switch; here the next solve sees
//!   the new state, as with Create's own Clutch.
//! - The stress values are the mod's defaults (`create_connected-server.toml` is not read).

use crate::{Axis, Chain, ChainPart, Dir, Kind};

/// Stress units per RPM a powered Brake costs (`CServer.brakeActiveStress`).
pub const BRAKE_STRESS: f32 = 16384.0;
/// Stress units per RPM a Crank Wheel gives, either size (`CStress.setCapacity(8.0)`).
pub const CRANK_WHEEL_CAPACITY: f32 = 8.0;
/// The speed a new Centrifugal Clutch switches at, and the range of its setting.
pub const DEFAULT_THRESHOLD: i32 = 64;
pub const MAX_THRESHOLD: i32 = 256;
/// A new Overstress Clutch's delay in ticks, and the longest one.
pub const DEFAULT_DELAY: i32 = 1;
pub const MAX_DELAY: i32 = 72_000;
/// A Shear Pin breaks within this many ticks of its network overstressing (`nextInt(5)`).
pub const SHEAR_TICKS: i32 = 5;

// --- the blocks --------------------------------------------------------------------------------

/// The namespace of the add-on's ids.
pub const NAMESPACE: &str = "create_connected:";

/// The `face_N_flipped` properties of a Brass Gearbox, in [`brass_faces`]' order.
pub const FACE_FLIPPED: [&str; 4] = [
    "face_1_flipped",
    "face_2_flipped",
    "face_3_flipped",
    "face_4_flipped",
];

/// The kind of the add-on's block `id` in the state `property` reads, for the ground and for a
/// vessel alike; `None` for a block that turns nothing or a state lacking what it needs.
pub fn kind<S: AsRef<str>>(id: &str, property: impl Fn(&str) -> Option<S>) -> Option<Kind> {
    let axis = || property("axis").and_then(|v| Axis::from_name(v.as_ref()));
    let facing = || property("facing").and_then(|v| Dir::from_name(v.as_ref()));
    let on = |key: &str| property(key).is_some_and(|v| v.as_ref() == "true");
    Some(match id.strip_prefix(NAMESPACE)? {
        "parallel_gearbox" => Kind::parallel_gearbox(axis()?),
        "six_way_gearbox" => Kind::six_way_gearbox(axis()?),
        "brass_gearbox" => brass_kind(axis()?, FACE_FLIPPED.map(on)),
        "inverted_clutch" => inverted_clutch_kind(axis()?, on("powered")),
        "inverted_gearshift" => inverted_gearshift_kind(axis()?, on("powered")),
        "freewheel_clutch" | "centrifugal_clutch" => one_way_kind(facing()?, on("uncoupled")),
        "overstress_clutch" => {
            let state = property("state").and_then(|v| ClutchState::from_name(v.as_ref()))?;
            overstress_kind(axis()?, state)
        }
        "shear_pin" | "brake" => Kind::Shaft(axis()?),
        "cross_connector"
        | "andesite_encased_cross_connector"
        | "brass_encased_cross_connector" => Kind::cross_connector(axis()?),
        "crank_wheel" => crank_wheel_kind(facing()?, false),
        "large_crank_wheel" => crank_wheel_kind(facing()?, true),
        "encased_chain_cogwheel" => Kind::chain_cogwheel(Chain {
            axis: axis()?,
            along_first: on("axis_along_first"),
            part: property("part").and_then(|v| ChainPart::from_name(v.as_ref()))?,
            signal: 0,
        }),
        _ => return None,
    })
}

/// Whether `id` is one of the add-on's Crank Wheels.
pub fn is_crank_wheel(id: &str) -> bool {
    matches!(
        id.strip_prefix(NAMESPACE),
        Some("crank_wheel" | "large_crank_wheel")
    )
}

// --- Brass Gearbox -----------------------------------------------------------------------------

/// The four faces of a Brass Gearbox standing on `axis`, in the order its `face_1_flipped` to
/// `face_4_flipped` count them (`BrassGearboxBlock.getFaceId`).
pub fn brass_faces(axis: Axis) -> [Dir; 4] {
    let mut faces = Dir::ALL.into_iter().filter(|face| face.axis() != axis);
    std::array::from_fn(|_| faces.next().expect("four faces across an axis"))
}

/// The state a Brass Gearbox is placed in: the first two faces flipped, which makes it turn as
/// an ordinary gearbox does.
pub const BRASS_DEFAULT: [bool; 4] = [true, true, false, false];

/// The Brass Gearbox on `axis` with the faces `flipped` says.
pub fn brass_kind(axis: Axis, flipped: [bool; 4]) -> Kind {
    let mask = brass_faces(axis)
        .into_iter()
        .zip(flipped)
        .filter(|(_, flipped)| *flipped)
        .fold(0, |mask, (face, _)| mask | 1 << face as u8);
    Kind::brass_gearbox(axis, mask)
}

/// Which `face_N_flipped` (0 to 3) the Wrench turns when it clicks `face`: none for the two
/// faces on the axis.
pub fn brass_wrench(axis: Axis, face: Dir) -> Option<usize> {
    brass_faces(axis).into_iter().position(|f| f == face)
}

// --- the clutches ------------------------------------------------------------------------------

/// A Centrifugal Clutch couples at `speed` RPM with its setting at `threshold`: at or above it
/// for a positive one, at or below its size for a negative one, and never standing still.
pub fn centrifugal_couples(speed: f32, threshold: i32) -> bool {
    let (speed, limit) = (speed.abs(), threshold.unsigned_abs() as f32);
    speed > 0.0
        && if threshold < 0 {
            speed <= limit
        } else {
            speed >= limit
        }
}

/// A Freewheel Clutch couples only one way round: `direction` is its scroll option, 0 for
/// clockwise (negative speeds) and 1 for counterclockwise.
pub fn freewheel_couples(speed: f32, direction: i32) -> bool {
    let wanted = if direction == 0 { -1.0 } else { 1.0 };
    speed != 0.0 && speed.signum() == wanted
}

/// The `uncoupled` state of a Centrifugal or Freewheel Clutch after a tick: it follows `couples`,
/// but an overstressed network (whose blocks stand still) changes nothing.
pub fn next_uncoupled(uncoupled: bool, couples: bool, overstressed: bool) -> bool {
    if overstressed { uncoupled } else { !couples }
}

/// A Centrifugal or Freewheel Clutch facing `facing`.
pub fn one_way_kind(facing: Dir, uncoupled: bool) -> Kind {
    if uncoupled {
        Kind::one_way(facing)
    } else {
        Kind::Shaft(facing.axis())
    }
}

/// The `state` of an Overstress Clutch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClutchState {
    #[default]
    Coupled,
    Uncoupling,
    Uncoupled,
}

impl ClutchState {
    pub const fn name(self) -> &'static str {
        match self {
            ClutchState::Coupled => "coupled",
            ClutchState::Uncoupling => "uncoupling",
            ClutchState::Uncoupled => "uncoupled",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Coupled, Self::Uncoupling, Self::Uncoupled]
            .into_iter()
            .find(|state| state.name() == name)
    }
}

/// One tick of an Overstress Clutch: its state and the ticks left before it lets go. A redstone
/// signal holds it coupled (and couples one that let go); overstress starts the delay of
/// `max_delay` ticks, relief during it calls it off; once uncoupled it stays so.
pub fn overstress_tick(
    state: ClutchState,
    ticks_left: i32,
    powered: bool,
    overstressed: bool,
    max_delay: i32,
) -> (ClutchState, i32) {
    use ClutchState::{Coupled, Uncoupled, Uncoupling};
    if powered {
        return (Coupled, 0);
    }
    match state {
        Uncoupled => (Uncoupled, 0),
        Coupled if overstressed => (Uncoupling, max_delay.clamp(1, MAX_DELAY) - 1),
        Coupled => (Coupled, 0),
        Uncoupling if !overstressed => (Coupled, 0),
        Uncoupling if ticks_left <= 0 => (Uncoupled, 0),
        Uncoupling => (Uncoupling, ticks_left - 1),
    }
}

/// An Overstress Clutch on `axis`: uncoupled, it joins nothing, whichever side drives it.
pub fn overstress_kind(axis: Axis, state: ClutchState) -> Kind {
    if state == ClutchState::Uncoupled {
        Kind::clutch(axis)
    } else {
        Kind::Shaft(axis)
    }
}

/// An Inverted Clutch: a shaft while powered, cut otherwise.
pub fn inverted_clutch_kind(axis: Axis, powered: bool) -> Kind {
    if powered {
        Kind::Shaft(axis)
    } else {
        Kind::clutch(axis)
    }
}

/// An Inverted Gearshift: a shaft while powered, reversing otherwise.
pub fn inverted_gearshift_kind(axis: Axis, powered: bool) -> Kind {
    if powered {
        Kind::Shaft(axis)
    } else {
        Kind::gearshift(axis)
    }
}

// --- Shear Pin and Crank Wheel -----------------------------------------------------------------

/// A Shear Pin's countdown after a tick: `None` while its network holds, otherwise the ticks
/// left (`roll` of 0 to 4 on the first), and it breaks when that tick finds 0 left.
pub fn shear_tick(left: Option<i32>, overstressed: bool, roll: i32) -> (Option<i32>, bool) {
    if !overstressed {
        return (None, false);
    }
    match left {
        None => (Some(roll.clamp(0, SHEAR_TICKS - 1)), false),
        Some(0) => (None, true),
        Some(left) => (Some(left - 1), false),
    }
}

/// A Crank Wheel: a Hand Crank's shaft out of the back of `facing`, and a cogwheel, small or
/// large, around it.
pub fn crank_wheel_kind(facing: Dir, large: bool) -> Kind {
    let shaft_at_positive_end = facing.sign() < 0;
    Kind::encased_cog(
        facing.axis(),
        large,
        shaft_at_positive_end,
        !shaft_at_positive_end,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Chain, ChainPart, Node, Pos, solve};
    use std::collections::BTreeMap;

    fn motor(facing: Dir, rpm: f32) -> Node {
        Node {
            kind: Kind::Motor(facing),
            generated: rpm,
            capacity: 16384.0,
            impact: 0.0,
        }
    }

    fn shaft(axis: Axis) -> Node {
        Node::passive(Kind::Shaft(axis))
    }

    /// `block` at the origin with a motor at `input` turning 32 RPM into it: the speed of a
    /// shaft at each of the other faces.
    fn fed(block: Kind, input: Dir) -> BTreeMap<Dir, f32> {
        let mut nodes = BTreeMap::from([([0; 3], Node::passive(block))]);
        nodes.insert(input.normal(), motor(input.opposite(), 32.0));
        for face in Dir::ALL.into_iter().filter(|face| *face != input) {
            nodes.insert(face.normal(), shaft(face.axis()));
        }
        let solution = solve(&nodes);
        assert!(solution.breaks.is_empty(), "{:?}", solution.breaks);
        Dir::ALL
            .into_iter()
            .filter(|face| *face != input)
            .map(|face| (face, solution.speeds[&face.normal()]))
            .collect()
    }

    #[test]
    fn a_parallel_gearbox_turns_both_axes_the_same_way() {
        let out = fed(Kind::parallel_gearbox(Axis::Y), Dir::West);
        assert_eq!(out[&Dir::East], -32.0);
        assert_eq!(out[&Dir::South], -32.0);
        assert_eq!(out[&Dir::North], 32.0);
        assert_eq!(out[&Dir::Up], 0.0);
    }

    #[test]
    fn a_six_way_gearbox_halves_the_speed_on_its_axis() {
        let out = fed(Kind::six_way_gearbox(Axis::Y), Dir::West);
        assert_eq!(out[&Dir::East], -32.0);
        assert_eq!(out[&Dir::South], -32.0);
        assert_eq!(out[&Dir::Up], 16.0);
        assert_eq!(out[&Dir::Down], -16.0);
        // Driven from the axis it is the other way about: twice as fast.
        let out = fed(Kind::six_way_gearbox(Axis::Y), Dir::Up);
        assert_eq!(out[&Dir::Down], -32.0);
        assert_eq!(out[&Dir::East], -64.0);
        assert_eq!(out[&Dir::West], 64.0);
    }

    #[test]
    fn a_new_brass_gearbox_turns_as_a_gearbox_and_the_wrench_reverses_one_face() {
        for axis in Axis::ALL {
            for input in Dir::ALL.into_iter().filter(|face| face.axis() != axis) {
                assert_eq!(
                    fed(brass_kind(axis, BRASS_DEFAULT), input),
                    fed(Kind::Gearbox(axis), input),
                    "axis {axis:?}, fed from {input:?}"
                );
            }
        }
        let mut flipped = BRASS_DEFAULT;
        let face = brass_wrench(Axis::Y, Dir::East).unwrap();
        flipped[face] = !flipped[face];
        let before = fed(brass_kind(Axis::Y, BRASS_DEFAULT), Dir::West);
        let after = fed(brass_kind(Axis::Y, flipped), Dir::West);
        assert_eq!(after[&Dir::East], -before[&Dir::East]);
        assert_eq!(after[&Dir::North], before[&Dir::North]);
        assert_eq!(after[&Dir::South], before[&Dir::South]);
        assert_eq!(brass_wrench(Axis::Y, Dir::Up), None);
    }

    #[test]
    fn a_cross_connector_carries_two_lines_that_do_not_touch() {
        let cross = Node::passive(Kind::cross_connector(Axis::Y));
        let nodes: BTreeMap<Pos, Node> = BTreeMap::from([
            ([-1, 0, 0], motor(Dir::East, 16.0)),
            ([0, 0, 0], cross),
            ([1, 0, 0], cross),
            ([2, 0, 0], shaft(Axis::X)),
            ([0, 0, -1], motor(Dir::South, -48.0)),
            ([0, 0, 1], shaft(Axis::Z)),
            ([0, 1, 0], shaft(Axis::Y)),
        ]);
        let solution = solve(&nodes);
        assert!(solution.breaks.is_empty());
        assert_eq!(solution.speeds[&[2, 0, 0]], 16.0);
        assert_eq!(solution.speeds[&[0, 0, 1]], -48.0);
        assert_eq!(solution.speeds[&[0, 1, 0]], 0.0);
    }

    #[test]
    fn a_chain_cogwheel_runs_on_the_chain_and_meshes_beside_it() {
        let chain = |part| Chain {
            axis: Axis::X,
            along_first: false,
            part,
            signal: 0,
        };
        let nodes: BTreeMap<Pos, Node> = BTreeMap::from([
            ([-1, 0, 0], motor(Dir::East, 16.0)),
            (
                [0, 0, 0],
                Node::passive(Kind::chain(chain(ChainPart::Start))),
            ),
            (
                [0, 0, 1],
                Node::passive(Kind::chain_cogwheel(chain(ChainPart::End))),
            ),
            ([0, 1, 1], Node::passive(Kind::Cogwheel(Axis::X))),
        ]);
        let solution = solve(&nodes);
        assert!(solution.breaks.is_empty());
        assert_eq!(solution.speeds[&[0, 0, 1]], 16.0);
        assert_eq!(solution.speeds[&[0, 1, 1]], -16.0);
    }

    #[test]
    fn an_uncoupled_one_way_clutch_keeps_a_second_motor_in_front_apart() {
        let clutch = Node::passive(Kind::one_way(Dir::East));
        let mut nodes: BTreeMap<Pos, Node> = BTreeMap::from([
            ([0, 0, 0], clutch),
            ([1, 0, 0], shaft(Axis::X)),
            ([2, 0, 0], motor(Dir::West, 64.0)),
        ]);
        // Driven from the front alone, it passes rotation back.
        nodes.insert([-1, 0, 0], shaft(Axis::X));
        assert_eq!(solve(&nodes).speeds[&[-1, 0, 0]], 64.0);
        // A motor behind owns the clutch: neither side reaches the other, so no jam.
        nodes.insert([-1, 0, 0], motor(Dir::East, 16.0));
        let solution = solve(&nodes);
        assert!(solution.breaks.is_empty());
        assert_eq!(solution.speeds[&[0, 0, 0]], 16.0);
        assert_eq!(solution.speeds[&[1, 0, 0]], 64.0);
        // With nothing in front, the motor behind does not turn it.
        nodes.remove(&[2, 0, 0]);
        assert_eq!(solve(&nodes).speeds[&[1, 0, 0]], 0.0);
        // Coupled it is a shaft again.
        nodes.insert([0, 0, 0], Node::passive(one_way_kind(Dir::East, false)));
        assert_eq!(solve(&nodes).speeds[&[1, 0, 0]], 16.0);
    }

    #[test]
    fn centrifugal_and_freewheel_clutches_couple_by_speed() {
        assert!(!centrifugal_couples(0.0, 0));
        assert!(!centrifugal_couples(63.0, 64));
        assert!(centrifugal_couples(-64.0, 64));
        assert!(centrifugal_couples(64.0, -64));
        assert!(!centrifugal_couples(-65.0, -64));
        assert!(freewheel_couples(-8.0, 0));
        assert!(!freewheel_couples(8.0, 0));
        assert!(freewheel_couples(8.0, 1));
        assert!(!freewheel_couples(0.0, 1));
        assert!(next_uncoupled(false, false, false));
        // Overstress stops the clutch; that is no reason to switch it.
        assert!(!next_uncoupled(false, false, true));
    }

    #[test]
    fn an_overstress_clutch_lets_go_after_its_delay_and_redstone_couples_it_again() {
        use ClutchState::{Coupled, Uncoupled, Uncoupling};
        let mut at = (Coupled, 0);
        let mut states = Vec::new();
        for _ in 0..4 {
            at = overstress_tick(at.0, at.1, false, true, 3);
            states.push(at.0);
        }
        assert_eq!(states, [Uncoupling, Uncoupling, Uncoupling, Uncoupled]);
        assert_eq!(overstress_tick(Uncoupled, 0, false, false, 3).0, Uncoupled);
        assert_eq!(overstress_tick(Uncoupled, 0, true, false, 3).0, Coupled);
        assert_eq!(overstress_tick(Uncoupling, 2, false, false, 3).0, Coupled);
        assert_eq!(overstress_tick(Coupled, 0, true, true, 3).0, Coupled);
    }

    #[test]
    fn the_uncouple_delay_is_picked_in_ticks_seconds_or_minutes() {
        use crate::rules::value_box_blocks::{boxes, default_value};
        use crate::rules::value_box_board::{Settings, Values, apply, box_text};
        let def = &boxes("create_connected:overstress_clutch")[0];
        let behaviour = def.behaviour().unwrap();
        let start = Values {
            scroll: default_value(def),
            ..Values::default()
        };
        assert_eq!(start.scroll, 1);
        let picked = |row, value| {
            apply(behaviour, &start, Settings { row, value })
                .map(|v| (v.scroll, box_text(behaviour, &v)))
        };
        assert_eq!(picked(0, 0), None);
        assert_eq!(picked(0, 40), Some((40, "40t".into())));
        assert_eq!(picked(1, 30), Some((600, "30s".into())));
        assert_eq!(picked(2, 60), Some((72_000, "60m".into())));
        assert_eq!(picked(2, 61), None);
    }

    #[test]
    fn a_block_state_gives_the_kind_its_block_entity_reports() {
        fn state(
            pairs: &'static [(&'static str, &'static str)],
        ) -> impl Fn(&str) -> Option<&'static str> {
            move |key| pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
        }
        assert_eq!(
            kind(
                "create_connected:inverted_clutch",
                state(&[("axis", "x"), ("powered", "false")])
            ),
            Some(Kind::clutch(Axis::X))
        );
        assert_eq!(
            kind(
                "create_connected:overstress_clutch",
                state(&[("axis", "z"), ("state", "uncoupling")])
            ),
            Some(Kind::Shaft(Axis::Z))
        );
        assert_eq!(
            kind(
                "create_connected:centrifugal_clutch",
                state(&[("facing", "east"), ("uncoupled", "true")])
            ),
            Some(Kind::one_way(Dir::East))
        );
        assert_eq!(
            kind("create_connected:empty_fan_catalyst", state(&[])),
            None
        );
        assert_eq!(kind("create:clutch", state(&[("axis", "x")])), None);
    }

    #[test]
    fn a_shear_pin_breaks_only_if_the_overstress_outlasts_its_countdown() {
        let mut left = None;
        let mut broke = Vec::new();
        for _ in 0..4 {
            let (next, breaks) = shear_tick(left, true, 2);
            left = next;
            broke.push(breaks);
        }
        assert_eq!(broke, [false, false, false, true]);
        assert_eq!(shear_tick(Some(1), false, 0), (None, false));
    }

    #[test]
    fn a_crank_wheel_drives_its_back_shaft_and_the_cogs_around_it() {
        let wheel = Node {
            generated: 32.0,
            capacity: CRANK_WHEEL_CAPACITY,
            ..Node::passive(crank_wheel_kind(Dir::Up, true))
        };
        let nodes: BTreeMap<Pos, Node> = BTreeMap::from([
            ([0, 0, 0], wheel),
            ([0, -1, 0], shaft(Axis::Y)),
            ([0, 1, 0], shaft(Axis::Y)),
            ([1, 0, 1], Node::passive(Kind::Cogwheel(Axis::Y))),
        ]);
        let solution = solve(&nodes);
        assert_eq!(solution.speeds[&[0, -1, 0]], 32.0);
        assert_eq!(solution.speeds[&[0, 1, 0]], 0.0);
        assert_eq!(solution.speeds[&[1, 0, 1]], -64.0);
    }
}
