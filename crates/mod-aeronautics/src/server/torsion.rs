//! The spring owns two independent shaft ends. The network samples the queued
//! output at tick start. After the solve we advance the angle using actual RPM
//! and stage the next command with the vessel's other machine updates.
use super::{CargoBlock, CreateState};
use aeronautics_physics::RigidContraption;
use create_kinetics::rules::sequenced_gearshift::to_angular;
use create_kinetics::{Axis, Dir, Kind, Node, ShaftSource, TurnAngle};
use mod_api::{BlockEntityPart, BlockPart, Compound, Tag, Text};

use create_kinetics::rules::{value_box::Props, value_box_blocks as boxes};
pub(super) const BLOCK: &str = boxes::TORSION;

pub(super) fn limit(data: &Compound) -> i32 {
    boxes::spring_limit(integer(data, "ScrollValue"))
}

pub(super) fn panel_hit(
    hit: &crate::interact::VesselHit,
    cell: &aeronautics_physics::BlockCell,
) -> bool {
    let Some(side) = hit.cube_face() else {
        return false;
    };
    let get = |key: &str| (key == "facing").then(|| cell.facing.as_str().to_owned());
    let props = Props::new(BLOCK, &get);
    let local = [0, 1, 2].map(|i| hit.local_point[i] - f64::from(cell.local[i]));
    boxes::hit_box(BLOCK, &props, side, local).is_some()
}

const OUTPUT: &str = "TorsionSpringOutput";

pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    let kind = r
        .block_entity_type("torsion_spring")
        .blocks(&[BLOCK])
        .build();
    r.block_entity_part(&kind, Spring)
        .expect("native torsion spring block entity");
}

pub(super) struct Spring;

use aeronautics_physics::torsion_reading as reading;

pub(super) fn comparator(face: Dir, data: &Compound) -> Option<(Dir, u8)> {
    let degrees = match data.get(&OUTPUT.into()) {
        Some(Tag::Compound(out)) => angle(out, "Angle", 360.) as f32,
        _ => 0.,
    };
    reading(face, degrees, limit(data))
}

// LevelHost cannot look up an entity by position during a comparator query.
// Publish before neighbour updates so they can observe the new value even
// while this block entity is out of the level for its own tick.
fn publish(dim: &str, pos: [i32; 3], face: Dir, data: &Compound) -> bool {
    let next = comparator(face, data);
    let key = (dim.to_owned(), pos);
    let mut state = super::lock();
    match next {
        Some(value) => state.torsion_outputs.insert(key, value) != Some(value),
        None => state.torsion_outputs.remove(&key).is_some(),
    }
}

#[mod_api::horizon_part]
impl BlockPart for Spring {
    fn has_analog_output(
        &self,
        level: &dyn mod_api::LevelHost,
        event: &mut mod_api::HasAnalogOutputEvent,
    ) {
        event.output = level
            .state_string(event.state)
            .and_then(|s| CreateState::parse(&s).dir("facing"))
            .is_some_and(|f| f.axis() != Axis::Y);
    }

    fn analog_output(&self, _: &dyn mod_api::LevelHost, event: &mut mod_api::AnalogOutputEvent) {
        let key = (
            event.dimension.key().id().to_owned(),
            [event.pos.x, event.pos.y, event.pos.z],
        );
        let side = match event.face {
            mod_api::Direction::East => Dir::East,
            mod_api::Direction::West => Dir::West,
            mod_api::Direction::North => Dir::North,
            mod_api::Direction::South => Dir::South,
            _ => {
                event.output = 0;
                return;
            }
        };
        event.output = super::lock()
            .torsion_outputs
            .get(&key)
            .filter(|(face, _)| *face == side)
            .map_or(0, |(_, value)| i32::from(*value));
    }

    fn on_block_state_change(
        &self,
        level: mod_api::LevelSide<'_>,
        event: &mut mod_api::OnBlockStateChangeEvent,
    ) {
        let mod_api::LevelSide::Server(level) = level else {
            return;
        };
        if level.state_block(event.new) != Some(BLOCK)
            || level
                .state_string(event.old)
                .and_then(|s| CreateState::parse(&s).dir("facing"))
                != level
                    .state_string(event.new)
                    .and_then(|s| CreateState::parse(&s).dir("facing"))
        {
            let key = (
                event.dimension.key().id().to_owned(),
                [event.pos.x, event.pos.y, event.pos.z],
            );
            super::lock().torsion_outputs.remove(&key);
        }
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Spring {
    fn block_entity(
        &self,
        _: mod_api::LevelSide<'_>,
        _: &mut mod_api::BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_update_tag(
        &self,
        event: &mut mod_api::BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        // The client only needs the angle setting. Keep cargo and network data local.
        let mut tag = Compound::new();
        tag.insert("ScrollValue".into(), Tag::Int(limit(&event.entity.nbt)));
        Some(tag)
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
        host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::BlockEntityTickEvent<'_>,
    ) {
        if !tick_world(host, event.pos, &mut event.entity.nbt) {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }
}

pub(super) fn tick_world(
    host: &mut dyn mod_api::ServerHost,
    pos: [i32; 3],
    data: &mut Compound,
) -> bool {
    let dim = host.dimension();
    let Some(level) = host.level(dim) else {
        return false;
    };
    let Some(text) = level
        .block_state(&*host, pos)
        .and_then(|s| host.block_state_string(s))
    else {
        return false;
    };
    let mut state = CreateState::parse(&text);
    let Some(face) = state.dir("facing").filter(|_| state.name == BLOCK) else {
        return false;
    };
    let Some(signal) = level.best_neighbor_signal(&*host, pos) else {
        return false;
    };
    let powered = signal > 0;
    let power_changed = state.flag("powered") != powered;
    if power_changed {
        state.set("powered", if powered { "true" } else { "false" });
        let Some(next) = host.block_state_id(&state.text()) else {
            return false;
        };
        if !matches!(
            level.set_block(host, pos, next, mod_api::BlockUpdateFlags::CLIENTS),
            Ok(true)
        ) {
            return false;
        }
    }
    let input = Node {
        impact: 16.,
        ..Node::passive(Kind::shafts(&[face.opposite()]))
    };
    let (rpm, turn_angle) = drive(data);
    let output = ShaftSource {
        face,
        rpm,
        turn_angle,
        capacity: 8.,
    };
    let mut changed = power_changed;
    mod_create::report_split_shaft(dim, pos, input, output, |rpm, actual, turn| {
        changed |= advance(data, rpm, actual, powered, turn);
        drive(data)
    });
    if publish(dim, pos, face, data)
        && let Some(state) = level.block_state(&*host, pos)
    {
        let _ = level.update_neighbors(host, pos, state, mod_api::NeighbourUpdate::OutputSignal);
    }
    changed
}

fn speed(data: &Compound, key: &str) -> f32 {
    if let Some(Tag::Float(bits)) = data.get(&key.into()) {
        let rpm = f32::from_bits(*bits);
        if rpm.abs() <= create_kinetics::MAX_SPEED {
            return rpm;
        }
    }
    0.
}

fn angle(data: &Compound, key: &str, limit: f64) -> f64 {
    if let Some(Tag::Double(bits)) = data.get(&key.into()) {
        let value = f64::from_bits(*bits);
        if value.abs() <= limit {
            return value;
        }
    }
    0.
}

fn integer(data: &Compound, key: &str) -> i32 {
    match data.get(&key.into()) {
        Some(Tag::Int(value)) => *value,
        _ => 0,
    }
}

// A stopped or malformed record must not become a permanent generator.
pub(super) fn queued(data: &Compound) -> f32 {
    let Some(Tag::Compound(out)) = data.get(&OUTPUT.into()) else {
        return 0.;
    };
    if integer(out, "CurrentState") == 1
        && (0..integer(out, "RotationDurationTicks"))
            .contains(&integer(out, "RotationProgressTicks"))
    {
        speed(out, "QueuedSpeed")
    } else {
        0.
    }
}

/// The output owns its own turn even while rewinding with no rear input.
pub(super) fn drive(data: &Compound) -> (f32, Option<TurnAngle>) {
    let rpm = queued(data);
    let turn = match data.get(&OUTPUT.into()) {
        Some(Tag::Compound(out)) if rpm != 0. => mod_create::read_turn_angle(out),
        _ => None,
    };
    (rpm, turn)
}

pub(super) fn tick(
    body: &RigidContraption,
    index: usize,
    mut cargo: CargoBlock,
) -> Result<Option<CargoBlock>, Text> {
    let pos = body.blocks[index].local;
    let input = body
        .onboard
        .solution
        .speeds
        .get(&pos)
        .copied()
        .unwrap_or_default();
    let powered = body.onboard.signals.get(&pos).copied().unwrap_or_default() > 0;
    let mut state = CreateState::parse(&cargo.state);
    let power_changed = state.flag("powered") != powered;
    if power_changed {
        state.set("powered", if powered { "true" } else { "false" });
        cargo.state = state.text();
    }
    let mut data = cargo.data()?.unwrap_or_default();
    let rpm = body
        .onboard
        .spring_outputs
        .get(&pos)
        .copied()
        .unwrap_or_default();
    let turn = body.onboard.solution.angle_limit(pos);
    if !advance(&mut data, input, rpm, powered, turn) && !power_changed {
        return Ok(None);
    }
    cargo.replace_data(&data)?;
    Ok(Some(cargo))
}

/// One transition for both the world and local vessel network. A disconnected
/// or overloaded output must never consume angular travel at its requested RPM.
pub(super) fn advance(
    data: &mut Compound,
    input: f32,
    rpm: f32,
    powered: bool,
    turn: Option<f64>,
) -> bool {
    // Parent and output have separate SequencedAngleLimit fields. The parent
    // caps a new turn. Only the output consumes degrees as it actually moves.
    let turn = turn.filter(|_| input != 0.);
    let previous_turn = match data.get(&"SequencedAngleLimit".into()) {
        Some(Tag::Double(bits)) => Some(f64::from_bits(*bits)),
        _ => None,
    };
    let previous = speed(data, "Speed");
    let limit = f64::from(limit(data));
    let mut next = queued(data);
    let empty = Compound::new();
    let out = match data.get(&OUTPUT.into()) {
        Some(Tag::Compound(tags)) => tags,
        _ => &empty,
    };
    let old = angle(out, "Angle", 360.);
    let mut current = old;
    let mut target = angle(out, "TargetAngle", 360.);
    let mut last = speed(out, "LastSpringSpeed");
    if previous != input {
        last = if input == 0. { previous } else { input };
    }
    let mut duration = integer(out, "RotationDurationTicks");
    let mut progress = integer(out, "RotationProgressTicks");
    let mut remaining = angle(out, "SequencedAngleLimit", 720.).max(0.);
    let generated = next;
    let mut new_turn = None;
    if next != 0. {
        progress += 1;
        let delta = f64::from(f64::from(to_angular(rpm)).clamp(-remaining, remaining) as f32);
        current = (current + delta).clamp(-360., 360.);
        remaining = (remaining - delta.abs()).max(0.);
        if progress >= duration {
            next = 0.;
            progress = -1;
            duration = -1;
        }
    }
    // The reference holds a wound spring when the input stops under power.
    // An interrupted turn spends one tick stopped before selecting a new goal.
    let goal = if input == 0. {
        0.
    } else {
        limit * f64::from(input.signum())
    };
    if next != 0. {
        if target != goal || (input == 0. && powered) || (input != 0. && last != next) {
            next = 0.;
            progress = -1;
            duration = -1;
            remaining = 0.;
        }
    } else if (input != 0. || !powered) && goal != current && last != 0. {
        target = goal;
        let delta = goal - current;
        remaining = match turn {
            Some(max) => f64::from(delta.clamp(-max, max) as f32).abs(),
            None => delta.abs(),
        };
        last = last.abs().copysign((goal - current) as f32);
        next = last;
        // Output.beginTurnTo advertises this ratio for the entire stroke.
        // Only the local remaining distance shrinks on subsequent ticks.
        new_turn = TurnAngle::from_relative(remaining / f64::from(last.abs()));
        let step = f64::from(to_angular(last.abs()));
        duration = ((remaining / step).ceil() as i32).saturating_add(2);
        progress = 0;
    }
    if generated == 0.
        && next == 0.
        && previous == input
        && previous_turn == turn
        && angle(out, "OldAngle", 360.) == current
        && speed(out, "GeneratedSpeed") == 0.
    {
        return false;
    }
    let mut out = match data.remove(&OUTPUT.into()) {
        Some(Tag::Compound(tags)) => tags,
        _ => Compound::new(),
    };
    if new_turn.is_some() || next == 0. {
        mod_create::write_turn_angle(&mut out, new_turn);
    }
    if let Some(max) = turn {
        data.insert("SequencedAngleLimit".into(), Tag::Double(max.to_bits()));
    } else {
        data.remove(&"SequencedAngleLimit".into());
    }
    data.insert("Speed".into(), Tag::Float(input.to_bits()));
    for (key, value) in [
        ("OldAngle", old),
        ("Angle", current),
        ("TargetAngle", target),
        ("SequencedAngleLimit", remaining),
    ] {
        out.insert(key.into(), Tag::Double(value.to_bits()));
    }
    for (key, value) in [
        ("LastSpringSpeed", last),
        ("QueuedSpeed", next),
        ("GeneratedSpeed", generated),
    ] {
        out.insert(key.into(), Tag::Float(value.to_bits()));
    }
    out.insert("RotationDurationTicks".into(), Tag::Int(duration));
    out.insert("RotationProgressTicks".into(), Tag::Int(progress));
    out.insert("CurrentState".into(), Tag::Int(i32::from(next != 0.)));
    data.insert(OUTPUT.into(), Tag::Compound(out));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparator_reads_only_the_wound_side_and_rounds_away_from_zero() {
        for (facing, side) in [
            (Dir::North, Dir::West),
            (Dir::South, Dir::West),
            (Dir::East, Dir::South),
            (Dir::West, Dir::South),
        ] {
            assert_eq!(reading(facing, 0.98, 90), None);
            assert_eq!(reading(facing, -0.98, 90), None);
            assert_eq!(reading(facing, 0.99, 90), Some((side, 1)));
            assert_eq!(reading(facing, 18., 90), Some((side, 3)));
            assert_eq!(reading(facing, 45., 90), Some((side, 8)));
            assert_eq!(reading(facing, -45., 90), Some((side.opposite(), 8)));
            assert_eq!(reading(facing, -90., 45), Some((side.opposite(), 15)));
        }
        for facing in [Dir::Up, Dir::Down] {
            assert_eq!(reading(facing, 360., 360), None);
        }
    }
}
