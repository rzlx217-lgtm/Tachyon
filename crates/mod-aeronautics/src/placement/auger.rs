//! Simulated's auger barrels align with exposed axles, but join only their own kind.
use create_kinetics::{
    Axis, Dir,
    rules::{contraption::State, funnel},
};
use mod_api::{BlockState, LevelHost, PlacementContext, UpdateShapeEvent};

pub(crate) fn is_auger(id: &str) -> bool {
    matches!(id, "simulated:auger_shaft" | "simulated:auger_cog")
}

pub(super) fn place(
    level: &dyn LevelHost,
    state: BlockState,
    ctx: &PlacementContext,
    face: Dir,
) -> Option<BlockState> {
    let pos = [ctx.pos.x, ctx.pos.y, ctx.pos.z];
    let aligned = place_pillar(level, state, ctx, face)?;
    refresh(level, pos, aligned, None)
}

/// Both the analog transmission and the augers inherit RotatedPillarKineticBlock.
pub(super) fn place_pillar(
    level: &dyn LevelHost,
    state: BlockState,
    ctx: &PlacementContext,
    face: Dir,
) -> Option<BlockState> {
    let pos = [ctx.pos.x, ctx.pos.y, ctx.pos.z];
    let axis = placement_axis(
        super::nearby_axle(level, pos),
        face,
        ctx.sneaking,
        funnel::nearest_looking(ctx.yaw, ctx.pitch)[0].axis(),
    );
    level.state_with_property(state, "axis", axis.name())
}

pub(super) fn update(level: &dyn LevelHost, event: &UpdateShapeEvent) -> Option<BlockState> {
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let side = Dir::from_normal(event.direction.normal())?;
    refresh(level, pos, event.state, Some((side, event.neighbour)))
}

/// RotatedPillarKineticBlock uses the clicked face only to override an axle.
pub(crate) fn placement_axis(preferred: Option<Axis>, face: Dir, sneak: bool, look: Axis) -> Axis {
    match preferred {
        Some(_) if sneak => face.axis(),
        Some(axis) => axis,
        None => look,
    }
}

pub(crate) fn port_block(id: &str) -> bool {
    matches!(
        id,
        "create:chute"
            | "create:andesite_funnel"
            | "create:brass_funnel"
            | "create:andesite_belt_funnel"
            | "create:brass_belt_funnel"
    )
}

/// Auger barrels join only an identical barrel on their own axis.
pub(crate) fn connected(first: &State, second: &State, face: Dir) -> bool {
    if !is_auger(&first.name) || first.name != second.name {
        return false;
    }
    let Some(axis) = first.get("axis").and_then(Axis::from_name) else {
        return false;
    };
    face.axis() == axis && second.get("axis") == Some(axis.name())
}

fn refresh(
    level: &dyn LevelHost,
    pos: [i32; 3],
    state: BlockState,
    changed: Option<(Dir, BlockState)>,
) -> Option<BlockState> {
    let mut current = State::parse(&level.state_string(state)?);
    let modified = connect(&mut current, changed.map(|(d, _)| d), |side| {
        let other = match changed {
            Some((d, neighbour)) if d == side => neighbour,
            _ => level.block_state(super::destination(pos, side, false)?)?,
        };
        let id = level.state_block(other)?;
        if !is_auger(id) && !port_block(id) {
            return Some(State::new(id));
        }
        Some(State::parse(&level.state_string(other)?))
    })?;
    let mut next = state;
    for key in modified {
        next = level.state_with_property(next, key, current.get(key)?)?;
    }
    Some(next)
}

/// Compute caps and ports in the grid that owns the state. The ground hook
/// updates one port at a time, a moving or landing grid initializes all ports.
pub(crate) fn connect(
    current: &mut State,
    changed: Option<Dir>,
    mut neighbour: impl FnMut(Dir) -> Option<State>,
) -> Option<Vec<&'static str>> {
    let axis = Axis::from_name(current.get("axis")?)?;
    let mut modified = Vec::new();
    let mut joined = [false; 2];
    for side in Dir::ALL {
        // Only the imported Shaft declares ports. A neighbour notification
        // owns one port, while placement initializes every declared one.
        let update_port = changed.is_none_or(|d| d == side) && current.has(side.name());
        if side.axis() != axis && !update_port {
            continue;
        }
        let other = neighbour(side)?;
        if side.axis() == axis && other.name == current.name {
            joined[usize::from(side.sign() > 0)] = other.get("axis") == Some(axis.name());
        }
        if update_port {
            let open = if other.name == "create:chute" {
                side.axis() == Axis::Y
            } else {
                port_block(&other.name) && other.dir("facing") == Some(side)
            };
            if current.flag(side.name()) != open {
                current.set(side.name(), if open { "true" } else { "false" });
                modified.push(side.name());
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
    if current.get("section") != Some(section) {
        current.set("section", section);
        modified.push("section");
    }
    Some(modified)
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
        crate::server::analog::BLOCK,
        "simulated:black_portable_engine",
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
    fn analog_and_auger_placement_share_the_axis_of_a_motor_or_transmission() {
        let mut level = Level::default();
        let west = Direction::West.normal();
        let start = level.store(State::parse(
            "simulated:analog_transmission[axis=y,powered=false]",
        ));
        let mut ctx = PlacementContext::new(BlockPos::new(0, 0, 0), Direction::Up, None);
        let placed = |level: &Level, ctx: &PlacementContext| {
            let block = place_pillar(level, start, ctx, Dir::Up).unwrap();
            level.read(block)
        };
        assert_eq!(placed(&level, &ctx).get("axis"), Some("z"));
        for text in [
            "simulated:black_portable_engine[facing=east,lit=true]",
            "simulated:analog_transmission[axis=x,powered=true]",
        ] {
            let block = level.store(State::parse(text));
            level.blocks.insert(west, block);
            assert_eq!(placed(&level, &ctx).get("axis"), Some("x"));
            assert!(!placed(&level, &ctx).flag("powered"));
            ctx.sneaking = true;
            assert_eq!(placed(&level, &ctx).get("axis"), Some("y"));
            ctx.sneaking = false;
        }
    }

    #[test]
    fn only_matching_augers_along_their_axis_form_a_run() {
        let shaft_x = barrel(SHAFT, "x");
        let cog_x = barrel(COG, "x");
        let shaft_y = barrel(SHAFT, "y");
        assert!(connected(&shaft_x, &shaft_x, Dir::East));
        assert!(!connected(&shaft_x, &cog_x, Dir::East));
        assert!(!connected(&shaft_x, &shaft_y, Dir::East));
        assert!(!connected(&shaft_x, &shaft_x, Dir::Up));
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
