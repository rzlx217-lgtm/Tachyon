//! The spring owns two independent shaft ends. The network samples the queued
//! output at tick start. After the solve we advance the angle using actual RPM
//! and stage the next command with the vessel's other machine updates.
use super::{CargoBlock, CreateState};
use aeronautics_physics::RigidContraption;
use mod_api::{BlockEntityPart, BlockPart, Compound, Tag, Text};

pub(super) const BLOCK: &str = "simulated:torsion_spring";
const OUTPUT: &str = "TorsionSpringOutput";

// A landed block retains its winding and the queued rotation for reassembly.
// The world kinetic network does not yet drive the two shafts.
pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    let kind = r
        .block_entity_type("torsion_spring")
        .blocks(&[BLOCK])
        .build();
    r.block_entity_part(&kind, Spring)
        .expect("native torsion spring block entity");
}

struct Spring;

#[mod_api::horizon_part]
impl BlockPart for Spring {}

#[mod_api::horizon_part]
impl BlockEntityPart for Spring {
    fn block_entity(
        &self,
        _: mod_api::LevelSide<'_>,
        _: &mut mod_api::BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }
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
    let previous = speed(&data, "Speed");
    let limit = match integer(&data, "ScrollValue") {
        n @ 1..=360 => f64::from(n),
        _ => 90.,
    };
    let mut next = queued(&data);
    let mut out = match data.remove(&OUTPUT.into()) {
        Some(Tag::Compound(tags)) => tags,
        _ => Compound::new(),
    };
    let old = angle(&out, "Angle", 360.);
    let mut current = old;
    let mut target = angle(&out, "TargetAngle", 360.);
    let mut last = speed(&out, "LastSpringSpeed");
    if previous != input {
        last = if input == 0. { previous } else { input };
    }
    let mut duration = integer(&out, "RotationDurationTicks");
    let mut progress = integer(&out, "RotationProgressTicks");
    let mut remaining = angle(&out, "SequencedAngleLimit", 720.).max(0.);
    let generated = next;
    if next != 0. {
        progress += 1;
        let rpm = body
            .onboard
            .spring_outputs
            .get(&pos)
            .copied()
            .unwrap_or_default();
        let delta = f64::from(rpm * 0.3).clamp(-remaining, remaining);
        current = (current + delta).clamp(-360., 360.);
        remaining -= delta.abs();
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
        remaining = (goal - current).abs();
        last = last.abs().copysign((goal - current) as f32);
        next = last;
        let step = f64::from(last.abs() * 0.3);
        duration = ((remaining / step).ceil() as i32).saturating_add(2);
        progress = 0;
    }
    if !power_changed
        && generated == 0.
        && next == 0.
        && previous == input
        && angle(&out, "OldAngle", 360.) == current
        && speed(&out, "GeneratedSpeed") == 0.
    {
        return Ok(None);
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
    cargo.replace_data(&data)?;
    Ok(Some(cargo))
}
