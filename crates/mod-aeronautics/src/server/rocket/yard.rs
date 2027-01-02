//! The flight computer is a read-only survey instrument unless a wrench
//! explicitly requests fuel. It can never place or replace a hull block.
use super::*;
use crate::net::{Notice, Rating, Survey};

fn visit(
    host: &mut dyn ServerHost,
    level: LevelRef,
    player: PlayerRef,
    pos: Pos,
    id: &str,
    held: &str,
    mut sheet: Option<&mut Survey>,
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
    if let Some(sheet) = sheet.as_deref_mut() {
        let count = |id: &str| cells.iter().filter(|c| c.id == id).count() as u16;
        sheet.parts = [
            count(COCKPIT),
            count(ENGINE) + count(b::HEAVY),
            count(b::CHAMBER),
            count(TANK),
            count(b::HATCH),
            count(b::SEAT),
            0,
        ];
        sheet.outline(&cells);
        weigh(sheet, &cells);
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
            tanks.push((world, c.local[1], q::fuel(&data)));
        }
    }
    if let Some(sheet) = sheet.as_deref_mut() {
        // Cargo has been read by now. Weigh the hull again with its load.
        weigh(sheet, &cells);
    }
    let height = foot(&cells)?;
    let pad = pad_at(origin, height);
    let report = airframe::inspect(&cells)?;
    let (cut, extra) = report
        .stack
        .as_ref()
        .map_or((i32::MIN, 0), |stack| (stack.cut, stack.lift_fee));
    let charge = |lower: bool| -> [i32; 2] {
        let stage = tanks.iter().filter(|(_, y, _)| (*y < cut) == lower);
        stage.fold([0, 0], |[held, room], (.., q)| {
            [held + q, room + q::CELL_QE]
        })
    };
    let ([below, below_room], upper) = (charge(true), charge(false));
    let lower = report.stack.as_ref().map(|_| [below, below_room, extra]);
    if held == "create:wrench" {
        let tanks = feeding_order(&tanks, cut, extra);
        let mut result = q::fill_manifold(host, level, pad, &tanks).map_err(|e| *e)?;
        if cells.iter().any(|c| c.id == b::FUEL_MANIFOLD) {
            // A manifold keeps feeding the next tank until the drive runs low.
            for _ in 1..tanks.len() {
                let Ok(next) = q::fill_manifold(host, level, pad, &tanks) else {
                    break;
                };
                result = next;
            }
        }
        let _ = player.action_bar(host, result);
        return Ok(());
    }
    let mass = aeronautics_physics::compute_mass_properties(&cells).total_mass;
    if let Some(sheet) = sheet {
        let gravity = aeronautics_physics::GRAVITY * q::relative_gravity(dimension).unwrap_or(1.);
        let lift = report.thrust as f64 * ENGINE_NEWTONS / (mass * gravity) * 100.;
        sheet.parts[6] = report.stages.len() as u16;
        sheet.rating = Some(Rating {
            lift: [
                lift.floor().min(9999.) as i32,
                (airframe::MIN_TWR * 100.).round() as i32,
            ],
            margin: report.margin_mm,
            fuel: upper,
            lower,
            fare: report.cost,
        });
        // One line stays in the chat as a record once the screen is closed.
        let _ = player.tell(
            host,
            reading(
                "summary",
                &[
                    cells.len() as i32,
                    mass.ceil() as i32,
                    extra + report.cost,
                    extra + report.cost * 2,
                ],
            ),
        );
    }
    if !matches!(block(host, level, pad).as_deref(), Some(PAD | HUB)) {
        return Err(reading("pad_at", &pad));
    }
    let body = RigidContraption::from_blocks(0, origin.map(f64::from), cells);
    clear(host, level, pad, &body, height, true)?;
    exit(host, level, pad, &body)?;
    Ok(())
}

/// The first stage's reserve, then the tanks that fly on, then spare capacity
/// below. Fuller tanks go first, so the reserve needs as few fills as possible.
fn feeding_order(tanks: &[(Pos, i32, i32)], cut: i32, reserve: i32) -> Vec<Pos> {
    let (mut below, above): (Vec<&(Pos, i32, i32)>, Vec<_>) =
        tanks.iter().partition(|(_, y, _)| *y < cut);
    below.sort_by_key(|(.., charge)| -charge);
    let mut held: i32 = below.iter().map(|(.., charge)| charge).sum();
    let (first, spare): (Vec<_>, Vec<_>) = below.into_iter().partition(|(.., charge)| {
        let needed = held < reserve && *charge < q::CELL_QE;
        if needed {
            held += q::CELL_QE - charge;
        }
        needed
    });
    [first, above, spare]
        .into_iter()
        .flatten()
        .map(|(pos, ..)| *pos)
        .collect()
}

#[test]
fn a_manifold_fills_the_reserve_then_the_orbital_tanks_then_the_rest() {
    let order = |charges: [i32; 5]| {
        let tanks: Vec<_> = charges
            .iter()
            .enumerate()
            .map(|(i, &q)| ([i as i32, 0, 0], if i < 3 { -20 } else { -5 }, q))
            .collect();
        feeding_order(&tanks, -10, 8_000)
            .into_iter()
            .map(|p| p[0])
            .collect::<Vec<_>>()
    };
    // Two of the three lower tanks cover the reserve. The third can wait.
    assert_eq!(order([0; 5]), [0, 1, 3, 4, 2]);
    // A partly used tank comes before an empty one.
    assert_eq!(order([0, 0, 3_000, 0, 0]), [2, 0, 3, 4, 1]);
    // With the reserve in place the orbital tanks are next.
    assert_eq!(order([4_000, 0, 4_000, 0, 0])[..2], [3, 4]);
    // A single stage has no reserve and keeps its own order.
    let one = [([7, 0, 0], -3, 0), ([8, 0, 0], -2, 0)];
    assert_eq!(feeding_order(&one, i32::MIN, 0), [[7, 0, 0], [8, 0, 0]]);
}

fn weigh(sheet: &mut Survey, cells: &[BlockCell]) {
    let m = aeronautics_physics::compute_mass_properties(cells);
    sheet.mass = m.total_mass.ceil() as i32;
    sheet.size = v_sub(m.bounds_max, m.bounds_min).map(|v| v.round() as i32);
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
    let reads = id == b::COMPUTER && held.is_empty();
    let mut sheet = reads.then(|| Survey::new(host.dimension()));
    let result = visit(host, level, player, pos, id, held, sheet.as_mut());
    match sheet.filter(|s| !s.hull.is_empty()) {
        Some(mut sheet) => {
            sheet.notice = result.err().map(Notice::from);
            let screen = ServerMsg::OpenFlightComputer(Box::new(sheet));
            send_to_player(host, player.uuid(), &screen);
        }
        None => {
            if let Err(reason) = result {
                let _ = player.tell(host, reason);
            }
        }
    }
    true
}
