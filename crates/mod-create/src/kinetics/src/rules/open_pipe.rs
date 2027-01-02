//! An open pipe end: a pipe that stops at nothing draws up the source standing there, and spills
//! what is pushed out of it. Ported from Create (MIT, the Creators of Create), 6.0.10:
//! `FluidPropagator.isOpenEnd`, `OpenEndedPipe` (`removeFluidFromSpace`, `provideFluidToSpace`,
//! `OpenEndFluidHandler`), `VanillaFluidTargets` and `FluidReactions.handlePipeSpillCollision`.
//!
//! No game types: the glue (`machines/open_pipe.rs`) says what stands at the end and carries out
//! the [`Change`] a transfer asks for. The pump's network finds the ends (`rules/pump.rs`).
//!
//! Known differences from Create:
//! - What a fluid does to whoever stands at the end (`OpenPipeEffectHandler`: potions, milk, tea,
//!   burning lava, water putting fires out) isn't applied; such a fluid is spilled for nothing.
//! - `create:pipesPlaceFluidSourceBlocks` is always on, and no advancement is awarded.
//! - Whether a source renews itself counts the sources beside it, not the walls between them.
//! - A beehive gives no more than the 250 mB it holds.

use crate::Dir;

pub const WATER: &str = "minecraft:water";
pub const LAVA: &str = "minecraft:lava";
pub const HONEY: &str = "create:honey";
pub const CHOCOLATE: &str = "create:chocolate";

/// `OpenEndFluidHandler`'s tank: a bucket, filled before a source is placed and drained after one
/// is taken.
pub const CAPACITY: i32 = 1000;
/// `LiquidBlock.LEVEL` of the flow left where a source was taken; it dries up by itself.
pub const DRAINED_LEVEL: &str = "14";

/// A block that gives a fluid without a fluid handler (`VanillaFluidTargets`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vessel {
    /// A full beehive or bee nest (`LEVEL_HONEY` of 5).
    Hive,
    LavaCauldron,
    /// A water cauldron filled to the brim.
    WaterCauldron,
}

impl Vessel {
    fn gives(self) -> (&'static str, i32) {
        match self {
            Vessel::Hive => (HONEY, 250),
            Vessel::LavaCauldron => (LAVA, CAPACITY),
            Vessel::WaterCauldron => (WATER, CAPACITY),
        }
    }
}

/// What stands at the end of the pipe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Space {
    /// A liquid, its source or a flow of it, and whether a taken source would form again at once.
    Liquid {
        fluid: String,
        source: bool,
        renews: bool,
    },
    /// A block that can hold water, and whether it does.
    Waterlogged(bool),
    /// Air, or a plant that gives way.
    Free,
    /// A cauldron or a hive, with something to give or not.
    Vessel(Option<Vessel>),
    /// Anything else: the pipe is shut there.
    Closed,
}

/// What a transfer does to the block at the end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// The source there is taken: a flow of [`DRAINED_LEVEL`] is left.
    Drained(String),
    Unwaterlog,
    Waterlog,
    /// A source of the fluid.
    Source(String),
    /// A hive's honey is taken.
    EmptyHive,
    /// The block there becomes this one: an emptied cauldron, or the stone two fluids make.
    Becomes(&'static str),
    /// Water boils away in the Nether.
    Evaporates,
}

/// The pipe end's own tank.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tank {
    pub fluid: String,
    pub amount: i32,
}

impl Tank {
    pub fn is_empty(&self) -> bool {
        self.amount <= 0 || self.fluid.is_empty()
    }
}

/// `removeFluidFromSpace(simulate)`: what the space would give, a block's worth at a time.
fn standing(space: &Space) -> Option<(String, i32)> {
    match space {
        Space::Vessel(Some(vessel)) => {
            let (fluid, amount) = vessel.gives();
            Some((fluid.to_owned(), amount))
        }
        Space::Liquid {
            fluid,
            source: true,
            ..
        } => Some((fluid.clone(), CAPACITY)),
        Space::Waterlogged(true) => Some((WATER.to_owned(), CAPACITY)),
        _ => None,
    }
}

/// What the end gives now: what is left in its tank, or else what stands there.
pub fn contents(space: &Space, tank: &Tank) -> Option<(String, i32)> {
    if tank.is_empty() {
        standing(space)
    } else {
        Some((tank.fluid.clone(), tank.amount))
    }
}

/// `OpenEndFluidHandler.drainInner`: takes up to `amount`, first from the tank; a block's worth
/// taken from the world leaves the rest in it.
pub fn draw(space: &Space, tank: &mut Tank, amount: i32) -> Option<(String, i32, Option<Change>)> {
    let amount = amount.min(CAPACITY);
    if amount <= 0 {
        return None;
    }
    if !tank.is_empty() {
        let taken = amount.min(tank.amount);
        let fluid = tank.fluid.clone();
        tank.amount -= taken;
        if tank.amount == 0 {
            *tank = Tank::default();
        }
        return Some((fluid, taken, None));
    }
    let (fluid, stood) = standing(space)?;
    let change = match space {
        Space::Liquid { renews: true, .. } => None,
        Space::Liquid { fluid, .. } => Some(Change::Drained(fluid.clone())),
        Space::Waterlogged(_) => Some(Change::Unwaterlog),
        Space::Vessel(Some(Vessel::Hive)) => Some(Change::EmptyHive),
        Space::Vessel(_) => Some(Change::Becomes("minecraft:cauldron")),
        Space::Free | Space::Closed => None,
    };
    let taken = amount.min(stood);
    *tank = if stood > taken {
        Tank {
            fluid: fluid.clone(),
            amount: stood - taken,
        }
    } else {
        Tank::default()
    };
    Some((fluid, taken, change))
}

/// `handlePipeSpillCollision`: the block `pipe`'s fluid makes of another one standing at the end.
pub fn reaction(pipe: &str, world: &str, source: bool) -> Option<&'static str> {
    match (pipe, world, source) {
        (WATER, LAVA, true) => Some("minecraft:obsidian"),
        (WATER, LAVA, false) | (LAVA, WATER, false) => Some("minecraft:cobblestone"),
        (LAVA, WATER, true) => Some("minecraft:stone"),
        (LAVA, HONEY, _) | (HONEY, LAVA, false) => Some("create:limestone"),
        (LAVA, CHOCOLATE, _) | (CHOCOLATE, LAVA, false) => Some("create:scoria"),
        _ => None,
    }
}

/// What the space makes of a fluid pushed at it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    Takes,
    Refuses,
    /// Nothing is taken, and the fluids meeting leave this block.
    Reacts(&'static str),
}

/// `provideFluidToSpace(simulate)`. `has_block` is whether the fluid has a block to stand as.
pub fn reply(space: &Space, fluid: &str, has_block: bool) -> Reply {
    if matches!(space, Space::Closed | Space::Vessel(_)) {
        return Reply::Refuses;
    }
    if !has_block {
        return Reply::Takes;
    }
    let there = match space {
        Space::Liquid { fluid, source, .. } => Some((fluid.as_str(), *source)),
        Space::Waterlogged(true) => Some((WATER, true)),
        _ => None,
    };
    if let Some((there, source)) = there {
        if there != fluid {
            return reaction(fluid, there, source).map_or(Reply::Refuses, Reply::Reacts);
        }
        if source {
            return Reply::Refuses;
        }
    }
    if matches!(space, Space::Waterlogged(_)) && fluid != WATER {
        return Reply::Refuses;
    }
    Reply::Takes
}

/// How much of `fluid` the end's tank has room for, when the space takes it. Another fluid left
/// in the tank is thrown away, as Create's.
pub fn room(tank: &Tank, fluid: &str) -> i32 {
    if tank.is_empty() || tank.fluid != fluid {
        CAPACITY
    } else {
        (CAPACITY - tank.amount).max(0)
    }
}

/// `OpenEndFluidHandler.fill`: how much of `amount` goes in, and the block a full bucket leaves.
pub fn pour(
    space: &Space,
    tank: &mut Tank,
    fluid: &str,
    amount: i32,
    has_block: bool,
    ultra_warm: bool,
) -> (i32, Option<Change>) {
    if amount <= 0 || reply(space, fluid, has_block) != Reply::Takes {
        return (0, None);
    }
    let taken = amount.min(room(tank, fluid));
    if tank.is_empty() || tank.fluid != fluid {
        *tank = Tank {
            fluid: fluid.to_owned(),
            amount: 0,
        };
    }
    tank.amount += taken;
    if !has_block {
        *tank = Tank::default();
        return (taken, None);
    }
    if tank.amount < CAPACITY {
        return (taken, None);
    }
    *tank = Tank::default();
    let change = if ultra_warm && fluid == WATER {
        Change::Evaporates
    } else if matches!(space, Space::Waterlogged(_)) {
        Change::Waterlog
    } else {
        Change::Source(fluid.to_owned())
    };
    (taken, Some(change))
}

/// `FlowingFluid.getNewLiquid` of a taken source: water between two sources, over solid ground or
/// another source, forms again. `beside` is which of the four sides have a source of it.
pub fn renews(fluid: &str, beside: [bool; 4], held_up: bool) -> bool {
    fluid == WATER && held_up && beside.into_iter().filter(|s| *s).count() >= 2
}

/// `Block.isFaceFull`: whether the boxes (in the block, `[x0, y0, z0, x1, y1, z1]`) cover its
/// whole `face`, asked at the middle of each pixel.
pub fn face_full(boxes: &[[f64; 6]], face: Dir) -> bool {
    const E: f64 = 1e-6;
    let n = face.normal();
    let axis = face.axis().index();
    let (u, v) = match axis {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    let touching: Vec<&[f64; 6]> = boxes
        .iter()
        .filter(|b| {
            if n[axis] > 0 {
                b[axis + 3] >= 1.0 - E
            } else {
                b[axis] <= E
            }
        })
        .collect();
    (0..256).all(|i| {
        let at = |p: i32| (f64::from(p) + 0.5) / 16.0;
        let (a, b) = (at(i % 16), at(i / 16));
        touching
            .iter()
            .any(|x| x[u] <= a && a <= x[u + 3] && x[v] <= b && b <= x[v + 3])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(fluid: &str, renews: bool) -> Space {
        Space::Liquid {
            fluid: fluid.into(),
            source: true,
            renews,
        }
    }

    fn flow(fluid: &str) -> Space {
        Space::Liquid {
            fluid: fluid.into(),
            source: false,
            renews: false,
        }
    }

    #[test]
    fn a_source_is_taken_once_and_its_bucket_drained_from_the_tank() {
        let mut tank = Tank::default();
        let space = source(WATER, false);
        assert_eq!(contents(&space, &tank), Some((WATER.into(), 1000)));
        assert_eq!(
            draw(&space, &mut tank, 32),
            Some((WATER.into(), 32, Some(Change::Drained(WATER.into()))))
        );
        // What is left comes out of the tank, with nothing standing there any more.
        let mut total = 32;
        while let Some((_, taken, change)) = draw(&Space::Free, &mut tank, 32) {
            assert_eq!(change, None);
            total += taken;
        }
        assert_eq!(total, 1000);
        assert_eq!(tank, Tank::default());
    }

    #[test]
    fn a_source_that_renews_is_left_standing() {
        let mut tank = Tank::default();
        let (_, taken, change) = draw(&source(WATER, true), &mut tank, 128).unwrap();
        assert_eq!((taken, change, tank.amount), (128, None, 872));
        assert!(renews(WATER, [true, false, true, false], true));
        assert!(!renews(WATER, [true, false, false, false], true));
        assert!(!renews(WATER, [true; 4], false));
        assert!(!renews(LAVA, [true; 4], true));
    }

    #[test]
    fn a_flow_gives_nothing_and_takes_its_own_fluid() {
        assert_eq!(
            draw(&flow(WATER), &mut Tank::default(), 32),
            None,
            "only a source is taken"
        );
        assert_eq!(reply(&flow(WATER), WATER, true), Reply::Takes);
        assert_eq!(reply(&source(WATER, false), WATER, true), Reply::Refuses);
    }

    #[test]
    fn a_bucket_poured_places_one_source() {
        let mut tank = Tank::default();
        let mut placed = Vec::new();
        for _ in 0..40 {
            let (taken, change) = pour(&Space::Free, &mut tank, WATER, 32, true, false);
            placed.extend(change);
            if !placed.is_empty() {
                // 31 pours of 32 leave room for 8.
                assert_eq!(taken, 8);
                break;
            }
            assert_eq!(taken, 32);
        }
        assert_eq!(placed, [Change::Source(WATER.into())]);
        assert!(tank.is_empty());
    }

    #[test]
    fn water_boils_away_in_the_nether_and_fills_a_slab_elsewhere() {
        let mut tank = Tank::default();
        assert_eq!(
            pour(&Space::Free, &mut tank, WATER, 1000, true, true),
            (1000, Some(Change::Evaporates))
        );
        assert_eq!(
            pour(
                &Space::Waterlogged(false),
                &mut tank,
                WATER,
                1000,
                true,
                false
            ),
            (1000, Some(Change::Waterlog))
        );
        assert_eq!(
            reply(&Space::Waterlogged(false), LAVA, true),
            Reply::Refuses
        );
    }

    #[test]
    fn a_fluid_with_no_block_is_spilled_for_nothing() {
        let mut tank = Tank::default();
        assert_eq!(
            pour(&Space::Free, &mut tank, "create:potion", 64, false, false),
            (64, None)
        );
        assert!(tank.is_empty());
    }

    #[test]
    fn meeting_fluids_make_the_stone_create_s_do() {
        let meets = |pipe: &str, space: &Space| reply(space, pipe, true);
        assert_eq!(
            meets(WATER, &source(LAVA, false)),
            Reply::Reacts("minecraft:obsidian")
        );
        assert_eq!(
            meets(WATER, &flow(LAVA)),
            Reply::Reacts("minecraft:cobblestone")
        );
        assert_eq!(
            meets(LAVA, &source(WATER, false)),
            Reply::Reacts("minecraft:stone")
        );
        assert_eq!(
            meets(LAVA, &flow(WATER)),
            Reply::Reacts("minecraft:cobblestone")
        );
        assert_eq!(meets(LAVA, &flow(HONEY)), Reply::Reacts("create:limestone"));
        assert_eq!(
            meets(CHOCOLATE, &flow(LAVA)),
            Reply::Reacts("create:scoria")
        );
        assert_eq!(meets(HONEY, &source(WATER, false)), Reply::Refuses);
        let mut tank = Tank::default();
        assert_eq!(
            pour(&source(LAVA, false), &mut tank, WATER, 9, true, false),
            (0, None)
        );
    }

    #[test]
    fn cauldrons_and_hives_give_what_they_hold_and_take_nothing() {
        for (vessel, fluid, amount, left) in [
            (
                Vessel::WaterCauldron,
                WATER,
                1000,
                Change::Becomes("minecraft:cauldron"),
            ),
            (
                Vessel::LavaCauldron,
                LAVA,
                1000,
                Change::Becomes("minecraft:cauldron"),
            ),
            (Vessel::Hive, HONEY, 250, Change::EmptyHive),
        ] {
            let space = Space::Vessel(Some(vessel));
            let mut tank = Tank::default();
            assert_eq!(
                draw(&space, &mut tank, 10),
                Some((fluid.into(), 10, Some(left)))
            );
            assert_eq!(tank.amount, amount - 10);
            assert_eq!(reply(&space, WATER, true), Reply::Refuses);
        }
        assert_eq!(contents(&Space::Vessel(None), &Tank::default()), None);
    }

    #[test]
    fn another_fluid_left_in_the_tank_is_thrown_away() {
        let mut tank = Tank {
            fluid: LAVA.into(),
            amount: 600,
        };
        assert_eq!(room(&tank, WATER), 1000);
        assert_eq!(room(&tank, LAVA), 400);
        assert_eq!(
            pour(&Space::Free, &mut tank, WATER, 20, true, false),
            (20, None)
        );
        assert_eq!((tank.fluid.as_str(), tank.amount), (WATER, 20));
    }

    #[test]
    fn a_stair_s_back_is_solid_and_its_front_is_not() {
        // A stair facing east: a slab below, and the east half above.
        let stair = [
            [0.0, 0.0, 0.0, 1.0, 0.5, 1.0],
            [0.5, 0.5, 0.0, 1.0, 1.0, 1.0],
        ];
        assert!(face_full(&stair, Dir::East));
        assert!(face_full(&stair, Dir::Down));
        assert!(!face_full(&stair, Dir::West));
        assert!(!face_full(&stair, Dir::Up));
        assert!(!face_full(&[], Dir::North));
    }
}
