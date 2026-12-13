//! Local block coordinates and saved entities belong to one vessel. Rebuild the
//! physics view from cargo on assembly and load, including pre-kinetics saves.
use super::{CargoBlock, CreateState, RigidContraption, Text, error};
use aeronautics_physics::{BlockCell, mass::Machine};
use create_kinetics::rules::windmill;
use mod_api::{Compound, Tag};

fn number(data: &Compound, key: &str) -> Option<i32> {
    match data.get(&key.into())? {
        Tag::Int(n) => Some(*n),
        Tag::Byte(n) => Some(i32::from(*n)),
        Tag::Float(bits) => {
            let n = f32::from_bits(*bits);
            n.is_finite().then_some(n as i32)
        }
        _ => None,
    }
}

fn project(cell: &mut BlockCell, cargo: &CargoBlock) -> Result<(), Text> {
    if !cell.id.starts_with("create:")
        && !cell.id.starts_with("aeronautics:")
        && !cell.id.starts_with("simulated:")
        && !cell.id.starts_with("offroad:")
    {
        return Ok(());
    }
    let state = CreateState::parse(&cargo.state);
    if state.name != cell.id {
        return Err(error("cargo"));
    }
    let data = cargo.data()?.unwrap_or_default();
    let mut m = Machine {
        properties: state.props,
        target: number(&data, "ScrollValue").or_else(|| number(&data, "GeneratedSpeed")),
        ..Default::default()
    };
    let int = |key| number(&data, key).unwrap_or_default();
    match cell.id.as_str() {
        "create:hand_crank" => {
            m.crank_ticks = int("InUse").clamp(0, create_kinetics::generators::CRANK_TICKS);
            m.backwards = int("Backwards") != 0;
        }
        "create:analog_lever" => m.signal = int("State").clamp(0, 15) as u8,
        "create:sequenced_gearshift" => m.modifier = int("Modifier").clamp(-2, 2),
        "create:windmill_bearing" if int("Running") != 0 => {
            if let Some(Tag::Compound(moving)) = data.get(&"Contraption".into()) {
                let sails = number(moving, "Sails").unwrap_or_default();
                m.generated = windmill::generated_speed(
                    windmill::check_sails(sails).is_ok(),
                    sails,
                    windmill::Rotation::from_value(int("ScrollValue")),
                );
            }
        }
        "create:chain_conveyor" => {
            if let Some(Tag::List(offsets)) = data.get(&"Connections".into()) {
                for offset in offsets {
                    if let Tag::IntArray(v) = offset
                        && v.len() == 3
                        && v.iter()
                            .all(|n| n.unsigned_abs() <= super::MAX_BLOCKS as u32)
                    {
                        m.links.push([0, 1, 2].map(|i| cell.local[i] + v[i]));
                    }
                }
            }
        }
        _ => {}
    }
    cell.machine = Some(Box::new(m));
    Ok(())
}

pub(super) fn restore(body: &mut RigidContraption, cargo: &[CargoBlock]) -> Result<(), Text> {
    if body.blocks.len() != cargo.len() {
        return Err(error("cargo"));
    }
    for (cell, saved) in body.blocks.iter_mut().zip(cargo) {
        project(cell, saved)?;
    }
    Ok(())
}
