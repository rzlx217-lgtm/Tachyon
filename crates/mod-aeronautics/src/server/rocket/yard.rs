//! The flight computer is a read-only survey instrument unless a wrench
//! explicitly requests fuel. It can never place or replace a hull block.
use super::*;

fn visit(
    host: &mut dyn ServerHost,
    level: LevelRef,
    player: PlayerRef,
    pos: Pos,
    id: &str,
    held: &str,
) -> Result<(), Text> {
    if player.may_build(host) != Some(true)
        || player.is_spectator(host) != Some(false)
        || player.is_fake(host) != Some(false)
    {
        return Err(message("pilot"));
    }
    let dimension = host.dimension();
    let glue = mod_create::read_super_glue(host).map_err(|_| error("save"))?;
    let mut cells = scan_structure(host, level, dimension, pos, &lock(), &glue)?;
    // Survey even an unfinished structure, before the first fatal check.
    if id == b::COMPUTER && held.is_empty() {
        let count = |id: &str| cells.iter().filter(|c| c.id == id).count() as i32;
        let _ = player.tell(
            host,
            reading(
                "survey",
                &[
                    count(COCKPIT),
                    count(TANK),
                    count(ENGINE) + count(b::HEAVY),
                    count(b::CHAMBER),
                    count(b::SEAT),
                ],
            ),
        );
    }
    let seat = cells
        .iter()
        .find(|c| c.id == COCKPIT)
        .ok_or_else(|| message("no_cockpit"))?
        .local;
    let origin = b::at(pos, seat);
    if id == b::HATCH {
        let (vessel, _) =
            crate::server::assemble_boarding_at(host, dimension, origin, player.uuid(), pos)?;
        // The player starts at the hatch and is moved through the passage by
        // the vessel tick before the local helm packet is sent.
        if let Err(reason) = begin_boarding(host, vessel) {
            let _ = crate::server::disassemble_vessel(host, vessel, Some(player.uuid()));
            return Err(reason);
        }
        return Ok(());
    }
    let mut tanks = Vec::new();
    let mut energy = 0;
    let mut levels = Vec::new();
    for c in &mut cells {
        c.local = b::base(c.local, seat);
        let world = b::at(origin, c.local);
        if c.id == CARGO || b::payload(&c.id) {
            load_mass(c, &Cell::capture(host, level, world)?.pack(host)?);
        }
        if c.id == TANK {
            let data = host
                .block_entity(level, world)
                .and_then(|be| be.data(host))
                .ok_or_else(|| error("cargo"))?;
            tanks.push(world);
            energy += q::fuel(&data);
            levels.push((c.local[1], q::fuel(&data)));
        }
    }
    let height = foot(&cells)?;
    let pad = pad_at(origin, height);
    let report = airframe::inspect(&cells)?;
    let mut extra = 0;
    if let Some(stack) = &report.stack {
        let base_charge = levels
            .iter()
            .filter(|(y, _)| *y < stack.cut)
            .map(|(_, q)| *q)
            .sum::<i32>();
        extra = stack.lift_fee;
        if held != "create:wrench" {
            let _ = player.tell(
                host,
                reading(
                    "stack_info",
                    &[
                        height + stack.cut,
                        base_charge,
                        extra,
                        energy - base_charge,
                        report.cost,
                        report.cost * 2,
                    ],
                ),
            );
        }
        // Fuel the first-stage reserve, then the orbital tanks. Additional
        // lower capacity can be topped up afterwards.
        tanks.sort_by_key(|p| (p[1] < origin[1] + stack.cut) == (base_charge >= stack.lift_fee));
    }
    if held == "create:wrench" {
        let result = q::fill_manifold(host, level, pad, &tanks).map_err(|e| *e)?;
        let _ = player.action_bar(host, result);
        return Ok(());
    }
    let mass = aeronautics_physics::compute_mass_properties(&cells);
    let [dx, dy, dz] = v_sub(mass.bounds_max, mass.bounds_min).map(|v| v as i32);
    let twr = (report.thrust as f64 * ENGINE_NEWTONS
        / (mass.total_mass
            * aeronautics_physics::GRAVITY
            * q::relative_gravity(dimension).unwrap_or(1.))
        * 100.)
        .floor() as i32;
    let engines = cells.iter().filter(|c| b::engine(&c.id)).count() as i32;
    let chambers = cells.iter().filter(|c| c.id == b::CHAMBER).count() as i32;
    let hatches = cells.iter().filter(|c| c.id == b::HATCH).count() as i32;
    for line in [
        reading(
            "spec",
            &[
                cells.len() as i32,
                dx,
                dy,
                dz,
                mass.total_mass.ceil() as i32,
            ],
        ),
        reading(
            "thrust",
            &[
                cells
                    .iter()
                    .filter(|c| b::engine(&c.id) && c.local[1] == 1 - height)
                    .count() as i32,
                twr,
                report.margin_mm,
                report.area as i32,
            ],
        ),
        reading(
            "helper",
            &[engines, chambers, tanks.len() as i32, hatches, twr],
        ),
        reading(
            "coast",
            &[
                (100. * q::relative_gravity(dimension).unwrap_or(1.)).round() as i32,
                if dimension == HOME {
                    (0.5 * 1.225 * report.drag_area * 100.).round() as i32
                } else {
                    0
                },
            ],
        ),
        reading(
            "stages",
            &[
                report.stages.len() as i32,
                energy,
                tanks.len() as i32 * q::CELL_QE,
            ],
        ),
        reading("budget", &[extra + report.cost, extra + report.cost * 2]),
    ] {
        let _ = player.tell(host, line);
    }
    if !matches!(block(host, level, pad).as_deref(), Some(PAD | HUB)) {
        return Err(reading("pad_at", &pad));
    }
    let body = RigidContraption::from_blocks(0, origin.map(f64::from), cells);
    clear(host, level, pad, &body, height, true)?;
    exit(host, level, pad, &body)?;
    let _ = player.action_bar(host, message("certified"));
    Ok(())
}

pub(in crate::server) fn ground_click(
    host: &mut dyn ServerHost,
    level: LevelRef,
    player: PlayerRef,
    pos: Pos,
    id: &str,
    held: &str,
) -> bool {
    if !((id == b::HATCH && (held.is_empty() || q::chart(held).is_some()))
        || (id == b::COMPUTER && matches!(held, "" | "create:wrench")))
    {
        return false;
    }
    if let Err(reason) = visit(host, level, player, pos, id, held) {
        let _ = player.tell(host, reason);
    }
    true
}
