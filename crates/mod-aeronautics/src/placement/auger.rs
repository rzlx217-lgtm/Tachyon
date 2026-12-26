//! Simulated's auger barrels align with exposed axles, but join only their own kind.
use create_kinetics::{
    Axis, Dir,
    rules::{contraption::State, funnel},
};
use mod_api::{BlockState, LevelHost, PlacementContext, UpdateShapeEvent};

pub(super) fn is_auger(id: &str) -> bool {
    matches!(id, "simulated:auger_shaft" | "simulated:auger_cog")
}

pub(super) fn place(
    level: &dyn LevelHost,
    state: BlockState,
    ctx: &PlacementContext,
    face: Dir,
) -> Option<BlockState> {
    let pos = [ctx.pos.x, ctx.pos.y, ctx.pos.z];
    // RotatedPillarKineticBlock uses the clicked face only to override an axle.
    let axis = match super::nearby_axle(level, pos) {
        Some(_) if ctx.sneaking => face.axis(),
        Some(axis) => axis,
        None => funnel::nearest_looking(ctx.yaw, ctx.pitch)[0].axis(),
    };
    let aligned = level.state_with_property(state, "axis", axis.name())?;
    refresh(level, pos, aligned, None)
}

pub(super) fn update(level: &dyn LevelHost, event: &UpdateShapeEvent) -> Option<BlockState> {
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let side = Dir::from_normal(event.direction.normal())?;
    refresh(level, pos, event.state, Some((side, event.neighbour)))
}

fn port(level: &dyn LevelHost, other: BlockState, side: Dir) -> bool {
    match level.state_block(other) {
        Some("create:chute") => side.axis() == Axis::Y,
        Some(
            "create:andesite_funnel"
            | "create:brass_funnel"
            | "create:andesite_belt_funnel"
            | "create:brass_belt_funnel",
        ) => level
            .state_string(other)
            .is_some_and(|text| State::parse(&text).dir("facing") == Some(side)),
        _ => false,
    }
}

fn refresh(
    level: &dyn LevelHost,
    pos: [i32; 3],
    state: BlockState,
    changed: Option<(Dir, BlockState)>,
) -> Option<BlockState> {
    let current = State::parse(&level.state_string(state)?);
    let axis = Axis::from_name(current.get("axis")?)?;
    let mut next = state;
    let mut joined = [false; 2];
    for side in Dir::ALL {
        // Only the imported Shaft declares ports. A neighbour notification
        // owns one port, while placement initializes every declared one.
        let update_port = changed.is_none_or(|(d, _)| d == side) && current.has(side.name());
        if side.axis() != axis && !update_port {
            continue;
        }
        let other = match changed {
            Some((d, neighbour)) if d == side => neighbour,
            _ => level.block_state(super::destination(pos, side, false)?)?,
        };
        if side.axis() == axis && other.block() == state.block() {
            let neighbour = State::parse(&level.state_string(other)?);
            joined[usize::from(side.sign() > 0)] = neighbour.get("axis") == Some(axis.name());
        }
        if update_port {
            let open = port(level, other, side);
            if current.flag(side.name()) != open {
                next = level.state_with_property(
                    next,
                    side.name(),
                    if open { "true" } else { "false" },
                )?;
            }
        }
    }
    // The front rim faces the positive end of the run (east, up or south).
    let section = match joined {
        [false, false] => "single",
        [false, true] => "end",
        [true, false] => "front",
        [true, true] => "middle",
    };
    if current.get("section") == Some(section) {
        Some(next)
    } else {
        level.state_with_property(next, "section", section)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::{
        BlockPart, BlockPos, BlockStateRecord, Direction, LevelDimension, LevelTicksHost,
    };
    use std::{cell::RefCell, collections::HashMap};

    const SHAFT: &str = "simulated:auger_shaft";
    const COG: &str = "simulated:auger_cog";
    const AIR: &str = "minecraft:air";
    const IDS: &[&str] = &[
        SHAFT,
        COG,
        AIR,
        "create:shaft",
        "create:chute",
        "create:smart_chute",
        "create:brass_funnel",
        "create:andesite_belt_funnel",
    ];

    #[derive(Default)]
    struct Level {
        states: RefCell<Vec<State>>,
        blocks: HashMap<[i32; 3], BlockState>,
    }

    impl Level {
        fn store(&self, state: State) -> BlockState {
            let slot = IDS.iter().position(|&id| id == state.name).unwrap() as u32;
            let mut states = self.states.borrow_mut();
            let index = states.len() as u16;
            states.push(state);
            BlockStateRecord::new(
                mod_api::__private::parts_installation::block_key(slot),
                index,
            )
            .into()
        }
        fn read(&self, state: BlockState) -> State {
            self.states.borrow()[usize::from(state.ordinal())].clone()
        }
        fn change(
            &mut self,
            state: BlockState,
            direction: Direction,
            neighbour: BlockState,
        ) -> Option<BlockState> {
            let [x, y, z] = direction.normal();
            let mut event = UpdateShapeEvent {
                dimension: LevelDimension::Overworld,
                pos: BlockPos::new(0, 0, 0),
                state,
                direction,
                neighbour_pos: BlockPos::new(x, y, z),
                neighbour,
            };
            // The event's neighbour can be newer than the level read.
            let result = super::super::Mount::Axis.update_shape(self, &mut event);
            self.blocks.insert([x, y, z], neighbour);
            result
        }
    }
    impl LevelTicksHost for Level {}
    impl LevelHost for Level {
        fn block_state(&self, pos: [i32; 3]) -> Option<BlockState> {
            Some(
                self.blocks
                    .get(&pos)
                    .copied()
                    .unwrap_or_else(|| self.store(State::new(AIR))),
            )
        }
        fn state_block(&self, state: BlockState) -> Option<&str> {
            IDS.iter().copied().find(|&id| id == self.read(state).name)
        }
        fn state_string(&self, state: BlockState) -> Option<String> {
            Some(self.read(state).text())
        }
        fn state_with_property(
            &self,
            state: BlockState,
            key: &str,
            value: &str,
        ) -> Option<BlockState> {
            let mut next = self.read(state);
            assert!(next.has(key), "{key} is absent from {}", next.text());
            next.set(key, value);
            Some(self.store(next))
        }
    }

    fn barrel(id: &str, axis: &str) -> State {
        let mut state = State::new(id)
            .with("axis", axis)
            .with("section", "single")
            .with("encased", "false");
        if id == SHAFT {
            for dir in Dir::ALL {
                state.set(dir.name(), "false");
            }
        }
        state
    }

    #[test]
    fn placement_and_removal_move_caps_on_all_axes_without_changing_casing() {
        for id in [SHAFT, COG] {
            for positive in [Direction::East, Direction::Up, Direction::South] {
                let mut level = Level::default();
                let axis = Dir::from_normal(positive.normal()).unwrap().axis().name();
                let other = level.store(barrel(id, axis));
                level.blocks.insert(positive.normal(), other);
                let ctx = PlacementContext::new(BlockPos::new(0, 0, 0), Direction::Up, None);
                let start = level.store(barrel(id, "y").with("encased", "true"));
                let mut current = place(&level, start, &ctx, Dir::Up).unwrap();
                let air = level.store(State::new(AIR));
                let expected = barrel(id, axis).with("encased", "true");
                assert_eq!(level.read(current), expected.clone().with("section", "end"));
                for (dir, neighbour, section) in [
                    (positive.opposite(), other, "middle"),
                    (positive, air, "front"),
                    (positive.opposite(), air, "single"),
                ] {
                    current = level.change(current, dir, neighbour).unwrap();
                    assert_eq!(
                        level.read(current),
                        expected.clone().with("section", section)
                    );
                }
            }
        }
    }

    #[test]
    fn a_mixed_axle_aligns_but_does_not_join_and_sneaking_overrides_it() {
        let mut level = Level::default();
        let cog = level.store(barrel(COG, "x"));
        let shaft = level.store(barrel(SHAFT, "y"));
        let mut ctx = PlacementContext::new(BlockPos::new(0, 0, 0), Direction::Up, None);
        let placed = |level: &Level, ctx: &PlacementContext| {
            level.read(place(level, shaft, ctx, Dir::Up).unwrap())
        };
        assert_eq!(placed(&level, &ctx), barrel(SHAFT, "z"));
        level.blocks.insert(Direction::West.normal(), cog);
        assert_eq!(placed(&level, &ctx), barrel(SHAFT, "x"));
        ctx.sneaking = true;
        assert_eq!(placed(&level, &ctx), barrel(SHAFT, "y"));
        ctx.sneaking = false;
        let axle = level.store(State::parse("create:shaft[axis=y]"));
        level.blocks.insert(Direction::Up.normal(), axle);
        assert_eq!(placed(&level, &ctx), barrel(SHAFT, "z"));
        let crosswise = level.store(barrel(COG, "y"));
        let unchanged = level.change(cog, Direction::West, crosswise).unwrap();
        assert_eq!(level.read(unchanged), barrel(COG, "x"));
        assert_eq!(level.change(axle, Direction::Down, shaft), None);
    }

    #[test]
    fn only_outward_funnels_and_vertical_regular_chutes_open_shaft_ports() {
        let mut level = Level::default();
        let shaft = level.store(barrel(SHAFT, "y"));
        let chute = level.store(State::new("create:chute"));
        let smart = level.store(State::new("create:smart_chute"));
        let funnel = level.store(State::parse("create:brass_funnel[facing=east]"));
        let belt = level.store(State::parse("create:andesite_belt_funnel[facing=west]"));
        level.blocks.insert(Direction::Down.normal(), chute);
        level.blocks.insert(Direction::East.normal(), funnel);
        level.blocks.insert(Direction::West.normal(), funnel);
        level.blocks.insert(Direction::South.normal(), chute);
        let ctx = PlacementContext::new(BlockPos::new(0, 0, 0), Direction::Up, None);
        let start = place(&level, shaft, &ctx, Dir::Up).unwrap();
        let expected = barrel(SHAFT, "z").with("down", "true").with("east", "true");
        assert_eq!(level.read(start), expected.clone());
        let replaced = level.change(start, Direction::Down, smart).unwrap();
        let changed = level.change(replaced, Direction::West, belt).unwrap();
        assert_eq!(
            level.read(changed),
            expected.with("down", "false").with("west", "true")
        );
    }
}
