//! A separation is a single persisted partition of one live vessel. Both
//! recovery stages and the core keep their own captured block data.
use super::*;

fn rebuild(original: &ActiveVessel, indices: &[usize], id: u64, offset: Pos) -> ActiveVessel {
    let mut v = original.clone();
    let blocks = indices
        .iter()
        .map(|&i| {
            let mut cell = original.body.blocks[i].clone();
            cell.local = b::base(cell.local, offset);
            cell
        })
        .collect();
    v.cargo = indices.iter().map(|&i| original.cargo[i].clone()).collect();
    let mut body = RigidContraption::from_blocks(id, [0.; 3], blocks);
    let com = body.mass.center_of_mass;
    body.position = v_sub(
        original
            .body
            .local_to_world(v_add(offset.map(f64::from), com)),
        com,
    );
    body.orientation = original.body.orientation;
    body.velocity = original.body.velocity;
    body.angular_velocity = original.body.angular_velocity;
    body.grounded = false;
    v.body = body;
    v.hull = None;
    // A clamp divides a real collection of blocks. Carry the portion of
    // each glue box on this body into its own local coordinates so ordinary
    // glass and metal can be assembled again after touchdown.
    let positions: Vec<_> = indices
        .iter()
        .map(|&i| original.body.blocks[i].local)
        .collect();
    v.glue = honey::lift(&mut v.glue, &positions, offset);
    v.super_glue = original
        .super_glue
        .iter()
        .filter_map(|&[a, b]| {
            let zone = minimised(&GlueBox::span(a, b), &positions)?.relative_to(offset);
            Some([zone.min, zone.max])
        })
        .collect();
    v.last_broadcast_tick = 0;
    v.last_broadcast_pos = v.body.position;
    v.last_broadcast_ori = v.body.orientation;
    v
}

pub(super) fn separate(host: &mut dyn ServerHost, id: u64) -> Result<(), Text> {
    let mut next = lock().clone();
    let source = next.vessels.remove(&id).ok_or_else(|| error("missing"))?;
    let plan = source.guidance.as_ref().ok_or_else(|| message("pilot"))?;
    if plan.phase != Phase::Ascent
        || source.pilot != Some(plan.owner)
        || source.body.position[1] - f64::from(plan.anchor[1]) < mission::SEPARATION
        || next.grabs.values().any(|grab| grab.vessel_id == id)
    {
        return Err(message("pilot"));
    }
    let report = airframe::inspect(&source.body.blocks)?;
    let vertical = report.stages.is_empty();
    let (main, departing, lift_fee) = if vertical {
        let stack = report.stack.ok_or_else(|| message("clamps"))?;
        let fee = plan.flight.as_ref().map_or(0, |f| f.lift_fee);
        if fee < stack.lift_fee
            || source.body.position[1] - f64::from(plan.anchor[1]) < mission::UPPER_RELEASE
        {
            return Err(message("ring"));
        }
        (stack.top, vec![stack.base], fee)
    } else {
        (report.main, report.stages, 0)
    };
    let mut core = rebuild(&source, &main, id, [0; 3]);
    if next
        .passengers
        .values()
        .any(|&(ship, seat)| ship == id && core.cabin(seat).is_none())
    {
        return Err(message("pilot"));
    }
    let guidance = core.guidance.as_mut().ok_or_else(|| message("pilot"))?;
    if vertical {
        guidance.coupler = true;
    }
    let flight = guidance.flight.as_mut().ok_or_else(|| message("pilot"))?;
    flight.boosters = 0;
    flight.stage_request = false;
    let core_report = airframe::inspect(&core.body.blocks)?;
    flight.change_deck(
        core_report.thrust,
        core.body.mass.total_mass / source.body.mass.total_mass,
    );
    if vertical {
        flight.lift_fee = 0;
        flight.recovering = Some(next.next_id.checked_add(1).ok_or_else(|| error("limit"))?);
        // A short axial impulse opens a gap before the two gimbals take over.
        core.body.velocity[1] +=
            1.6 * (1. - core.body.mass.total_mass / source.body.mass.total_mass);
    }
    flight.area = core_report.area;
    flight.drag_area = core_report.drag_area;
    let mut snapshots = vec![core.snapshot(None)];
    let mut count = core.cargo.len();
    next.vessels.insert(id, core);
    next.viewers.retain(|_, (ship, _)| *ship != id);
    for group in departing {
        next.next_id = next.next_id.checked_add(1).ok_or_else(|| error("limit"))?;
        let mut side = rebuild(&source, &group.cells, next.next_id, group.offset);
        count += side.cargo.len();
        side.pilot = None;
        side.pilot_seat = None;
        side.last_input = PilotInput::default();
        side.input_lifetime = 0;
        side.name.clear();
        if vertical {
            // Debit the captured lower tanks only, inside this persisted split.
            // A failed write leaves the original vehicle and both feeds intact.
            spend(&mut side.cargo, lift_fee)?;
            side.body.velocity[1] -=
                1.6 * (1. - side.body.mass.total_mass / source.body.mass.total_mass);
        } else {
            let [x, _, z] = group.offset.map(f64::from);
            let length = x.hypot(z).max(1.);
            side.body.velocity =
                v_add(side.body.velocity, [1.8 * x / length, 0., 1.8 * z / length]);
        }
        side.guidance = Some(Guidance {
            phase: Phase::Descent,
            anchor: b::at(plan.anchor, group.offset),
            ticks: 0,
            destination: source.dimension.clone(),
            fare: 0,
            flight: None,
            owner: 0,
            ..plan.clone()
        });
        snapshots.push(side.snapshot(None));
        next.vessels.insert(next.next_id, side);
    }
    if count != source.cargo.len() {
        return Err(error("cargo"));
    }
    persist(host, &next)?;
    *lock() = next;
    for snap in snapshots {
        broadcast_msg(host, &ServerMsg::Snapshot(snap));
    }
    if let Some(level) = host.level(&source.dimension) {
        let _ = level.play_sound(
            host,
            "minecraft:block.piston.contract",
            source.body.position,
            SoundSource::Blocks,
            1.0,
            0.65,
        );
    }
    log::info!(
        "Aeronautics: rocket {id} released {}",
        if vertical {
            "its lower stage"
        } else {
            "its boosters"
        }
    );
    Ok(())
}
