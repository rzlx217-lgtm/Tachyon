//! Native Quantum Voyages bridge. A launch uses the ordinary Aeronautics lift,
//! seat, physics scene, cargo and landing transaction. In particular there is
//! exactly one authoritative hull, even while a dimension request is pending.
use super::*;
use aeronautics_physics::{
    IDENTITY_QUAT,
    rocket::{Burn, ENGINE_NEWTONS, Environment},
};
pub(super) use mission::action;
use mod_api::{Compound, LevelRef, Tag};
use mod_quantum_voyages::rocket::{self as q, CARGO, ENGINE, FIN, HOME, HUB, PAD, TANK};
pub(super) use q::COCKPIT;
use q::blueprint as b;
mod airframe;
mod mission;
mod stage;
mod yard;
pub(super) use yard::ground_click;

/// Payload changes the inertia as well as the launch verdict. One kilogram
/// per item, at the actual bay, rather than at the centre of the vessel.
pub(super) fn load_mass(cell: &mut BlockCell, cargo: &CargoBlock) {
    if cell.id == CARGO || b::payload(&cell.id) {
        cell.payload_kg = cargo
            .read_items()
            .into_iter()
            .filter(|(i, _, _)| *i < 27)
            .map(|(_, _, n)| n.min(99))
            .take(27)
            .sum();
    }
}

const CLIMB: i32 = 24;
const DESCENT: i32 = 14;
const IGNITION: u16 = 30;
const TIMEOUT: u16 = 280;
// World generation and the changed-dimension hook can span many origin ticks.
const HANDOFF_TIMEOUT: u16 = 1_200;
const BOARDING_TICKS: u8 = 12;

/// A player is moved from the outside hatch to the cockpit over several server
/// ticks. Keeping this state on the vessel also prevents engines or guidance
/// from starting while the player is still in the passage.
#[derive(Clone, Copy, Debug)]
pub(super) struct Boarding {
    pub player: u128,
    pub ticks: u8,
    pub hatch: Vec3,
    pub feet: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Phase {
    Ascent,
    Pending,
    Orbit,
    Descent,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Guidance {
    owner: u128,
    phase: Phase,
    ticks: u16,
    /// Coordinates of the cockpit when landed, in the current dimension.
    anchor: Pos,
    /// Adjacent floor where the pilot can safely leave the ship.
    exit: Pos,
    destination: String,
    target_pad: Pos,
    target_exit: Pos,
    fare: i32,
    /// A split upper stage must come back to a real cradle, even after a reload.
    #[serde(default)]
    coupler: bool,
    /// Retain the original cargo and guidance when a landing write is rejected.
    #[serde(default)]
    retry: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    flight: Option<mission::Flight>,
}

pub(super) fn message(key: &str) -> Text {
    Text::translate(format!("create_quantum.rocket.{key}"), vec![])
}

fn reading(key: &str, values: &[i32]) -> Text {
    Text::translate(
        format!("create_quantum.rocket.{key}"),
        values
            .iter()
            .map(|v| Text::literal(v.to_string()))
            .collect(),
    )
}

pub(super) fn block(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> Option<String> {
    let state = host.block_state_string(level.block_state(host, pos)?)?;
    Some(state.split('[').next()?.to_owned())
}

fn module(id: &str) -> bool {
    matches!(id, COCKPIT | ENGINE | TANK | FIN | CARGO) || b::structural(id)
}

fn flight_block(id: &str) -> bool {
    module(id) || b::cladding(id) || b::payload(id)
}

pub(super) fn coupling(host: &dyn ServerHost, level: LevelRef, a: Pos, b: Pos) -> Option<bool> {
    let other = block(host, level, b)?;
    if matches!(other.as_str(), PAD | HUB) {
        return Some(false);
    }
    let source = block(host, level, a)?;
    if b::payload(&other) || b::payload(&source) {
        return Some(
            (source == b::RACK && b == b::at(a, [0, 1, 0]))
                || (other == b::RACK && a == b::at(b, [0, 1, 0])),
        );
    }
    (module(&other) && module(&source)).then_some(true)
}

fn fuel(cargo: &[CargoBlock]) -> Result<i32, Text> {
    fuel_in(cargo)
}

fn fuel_in<'a>(cargo: impl IntoIterator<Item = &'a CargoBlock>) -> Result<i32, Text> {
    cargo
        .into_iter()
        .filter(|c| c.state.split('[').next() == Some(TANK))
        .try_fold(0, |sum, c| {
            let data = c.data()?.ok_or_else(|| error("cargo"))?;
            Ok(sum + q::fuel(&data))
        })
}

/// Stage all affected tanks before committing. Even a malformed second tank
/// must leave the first tank at its original charge.
fn spend(cargo: &mut [CargoBlock], mut due: i32) -> Result<(), Text> {
    if due == 0 {
        return Ok(());
    }
    let mut debits = Vec::new();
    for (index, tank) in cargo.iter().enumerate() {
        if tank.state.split('[').next() != Some(TANK) {
            continue;
        }
        let mut nbt = tank.data()?.ok_or_else(|| error("cargo"))?;
        let available = q::fuel(&nbt);
        if available == 0 {
            continue;
        }
        let amount = available.min(due);
        let mut changed = tank.clone();
        q::set_fuel(&mut nbt, available - amount);
        changed.replace_data(&nbt)?;
        changed.state = format!("{TANK}[fuel={}]", q::gauge(available - amount));
        debits.push((index, changed));
        due -= amount;
        if due == 0 {
            for (i, tank) in debits {
                cargo[i] = tank;
            }
            return Ok(());
        }
    }
    Err(message("empty"))
}

fn foot(blocks: &[BlockCell]) -> Result<i32, Text> {
    let lowest = blocks.iter().map(|b| b.local[1]).min().unwrap_or(0);
    if lowest >= -1
        || !blocks.iter().any(|b| b::engine(&b.id))
        || (!airframe::advanced(blocks)
            && !blocks
                .iter()
                .any(|b| b::engine(&b.id) && b.local == [0, lowest, 0]))
        || !blocks.iter().any(|b| b.id == TANK)
        || blocks.iter().filter(|b| b.id == COCKPIT).count() != 1
        || (!blocks.iter().any(|c| c.id == b::INTERSTAGE)
            && blocks
                .iter()
                .any(|b| b::engine(&b.id) && b.local[1] != lowest))
    {
        return Err(message("layout"));
    }
    Ok(1 - lowest)
}

fn pad_at([x, y, z]: Pos, height: i32) -> Pos {
    [x, y - height, z]
}

fn inside(pos: Pos, border: [f64; 4]) -> bool {
    f64::from(pos[0]) >= border[0]
        && f64::from(pos[0] + 1) <= border[2]
        && f64::from(pos[2]) >= border[1]
        && f64::from(pos[2] + 1) <= border[3]
}

fn offset(body: &RigidContraption) -> i32 {
    body.blocks
        .iter()
        .filter(|c| c.local[0] == 0)
        .map(|c| c.local[2] + 2)
        .max()
        .unwrap_or(2)
        .max(2)
}

fn exit(
    host: &dyn ServerHost,
    level: LevelRef,
    [x, y, z]: Pos,
    body: &RigidContraption,
) -> Result<Pos, Text> {
    let border = level.world_border(host).ok_or_else(|| error("unloaded"))?;
    let ring = offset(body);
    let filled: HashSet<_> = body
        .blocks
        .iter()
        .map(|c| (c.local[0], c.local[2]))
        .collect();
    let outer = (2..=9).flat_map(|r| {
        [
            [0, r],
            [r, 0],
            [0, -r],
            [-r, 0],
            [r, r],
            [-r, r],
            [-r, -r],
            [r, -r],
        ]
    });
    for [dx, dz] in [
        [0, ring],
        [2, 0],
        [-2, 0],
        [0, -2],
        [1, 2],
        [-1, 2],
        [2, 1],
        [-2, 1],
    ]
    .into_iter()
    .chain(outer)
    {
        if filled.contains(&(dx, dz)) {
            continue;
        }
        for dy in [1, 0, 2, -1] {
            let p = [x + dx, y + dy, z + dz];
            if inside(p, border) && q::safe_exit(host, level, p) {
                return Ok(p);
            }
        }
    }
    Err(message("blocked"))
}

/// Sweep only the hull's actual columns, plus pilot headroom. The departure
/// column already contains the ship. The destination must be completely empty.
fn clear(
    host: &dyn ServerHost,
    level: LevelRef,
    pad: Pos,
    body: &RigidContraption,
    height: i32,
    launching: bool,
) -> Result<(), Text> {
    let border = level.world_border(host).ok_or_else(|| error("unloaded"))?;
    let (bottom, span) = level.height(host).ok_or_else(|| error("unloaded"))?;
    // The orbital rescue platform is only for the travel handshake.
    // Check the space the ship will occupy at its actual parking altitude.
    let orbit = !launching && host.dimension() == b::ORBIT && pad == b::DOCK;
    let pad = if orbit { pad_at(b::PARK, height) } else { pad };
    let rise = if orbit {
        1
    } else {
        match (airframe::advanced(&body.blocks), launching) {
            (false, true) => CLIMB + 5,
            (false, false) => DESCENT,
            (true, true) if host.dimension() == HOME => b::CLIMB + 6,
            (true, true) => b::VACUUM_CLIMB + 6,
            (true, false) => b::DESCENT + 2,
        }
    };
    let mut columns = std::collections::BTreeMap::new();
    let mut occupied = HashSet::new();
    for c in &body.blocks {
        let [x, y, z] = c.local;
        let col = columns.entry((x, z)).or_insert((y, y));
        col.0 = col.0.min(y);
        col.1 = col.1.max(y);
        occupied.insert(c.local);
    }
    let head = columns.get_mut(&(0, 0)).ok_or_else(|| message("layout"))?;
    head.1 = head.1.max(2);
    for ((x, z), (lo, hi)) in columns {
        // A missing chamber disconnects its nozzle completely. It is below
        // the swept section and would otherwise be left firing into the hull.
        if launching {
            for y in 1 - height..lo {
                let p = [pad[0] + x, pad[1] + height + y, pad[2] + z];
                if block(host, level, p).as_deref().is_some_and(module) {
                    return Err(reading("loose", &p));
                }
            }
        }
        for y in lo..=hi + rise {
            if launching && occupied.contains(&[x, y, z]) {
                continue;
            }
            let p = [pad[0] + x, pad[1] + height + y, pad[2] + z];
            if !(bottom..bottom + span).contains(&p[1])
                || !inside(p, border)
                || !matches!(
                    block(host, level, p).as_deref(),
                    Some("minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
                )
            {
                return Err(reading("obstacle", &p));
            }
        }
    }
    Ok(())
}

fn cockpit(cargo: &mut [CargoBlock]) -> Result<&mut CargoBlock, Text> {
    cargo
        .iter_mut()
        .find(|c| c.state.split('[').next() == Some(COCKPIT))
        .ok_or_else(|| error("cargo"))
}

fn return_pad(data: &Compound, dimension: &str) -> Option<Pos> {
    let Tag::String(route) = data.get(&"ReturnRoute".into())? else {
        return None;
    };
    if route.to_string_lossy() != dimension {
        return None;
    }
    let Tag::IntArray(coords) = data.get(&"ReturnPad".into())? else {
        return None;
    };
    let [x, y, z]: Pos = coords.as_slice().try_into().ok()?;
    ((-30_000_000..30_000_000).contains(&x)
        && (-30_000_000..30_000_000).contains(&z)
        && (-2032..2032).contains(&y))
    .then_some([x, y, z])
}

/// A missing outer support can tip a returning multi-engine stage. Check
/// the pad again in the destination level before committing any cargo.
fn berth(
    host: &dyn ServerHost,
    level: LevelRef,
    pad: Pos,
    body: &RigidContraption,
    coupler: bool,
) -> Result<(), Text> {
    if !coupler {
        return matches!(block(host, level, pad).as_deref(), Some(PAD | HUB))
            .then_some(())
            .ok_or_else(|| message("blocked"));
    }
    for p in std::iter::once(pad).chain(
        body.blocks
            .iter()
            .filter(|c| b::engine(&c.id))
            .map(|c| b::at(pad, [c.local[0], 0, c.local[2]])),
    ) {
        if block(host, level, p).as_deref() != Some(b::INTERSTAGE) {
            return Err(reading("cradle", &p));
        }
    }
    Ok(())
}

fn validate(body: &RigidContraption) -> Result<i32, Text> {
    let height = foot(&body.blocks)?;
    let engines = airframe::power(&body.blocks);
    let capacity = airframe::mass_limit(engines);
    if body.mass.total_mass > capacity {
        return Err(reading(
            "heavy",
            &[body.mass.total_mass.ceil() as i32, capacity.floor() as i32],
        ));
    }
    Ok(height)
}

pub(super) fn prepare(
    host: &dyn ServerHost,
    level: LevelRef,
    v: &mut ActiveVessel,
    origin: Pos,
) -> Result<(), Text> {
    if !v
        .body
        .blocks
        .iter()
        .any(|b| b.id == COCKPIT && b.local == [0; 3])
    {
        return Ok(());
    }
    let Some(uuid) = v.pilot else { return Ok(()) };
    let player = host.player(uuid).ok_or_else(|| error("missing"))?;
    if player.may_build(host) != Some(true)
        || player.is_spectator(host) != Some(false)
        || player.is_fake(host) != Some(false)
        || player.entity().is_passenger(host) == Some(true)
        || player.entity().is_vehicle(host) == Some(true)
    {
        return Err(message("pilot"));
    }
    let height = validate(&v.body)?;
    let report = if airframe::advanced(&v.body.blocks) {
        Some(airframe::inspect(&v.body.blocks)?)
    } else {
        None
    };
    let held = held_item_id(host, player);
    let available = fuel(&v.cargo)?;
    let stack = report.as_ref().and_then(|r| r.stack.as_ref());
    let (route, cost) = if held.is_empty() {
        if let Some(ticket) = q::return_route(&v.dimension) {
            // Check the route and coordinates against the actual cockpit below.
            ticket
        } else if stack.is_some() {
            return Err(message("chart"));
        } else if available > 0 {
            return Ok(());
        } else {
            return Err(message("empty"));
        }
    } else {
        q::chart(&held).ok_or_else(|| message("chart"))?
    };
    // Only latched hardware or inert, glued cladding may cross a boundary. Never
    // move a stationary tether, bearing or an additional rider between levels.
    if height > q::MAX_HEIGHT || v.body.blocks.iter().any(|c| !flight_block(&c.id)) {
        return Err(message("size"));
    }
    let start = pad_at(origin, height);
    let mut saved_exit = None;
    let mut coupler = false;
    let (destination, target_pad, fare) = if v.dimension == HOME {
        if block(host, level, start).as_deref() != Some(PAD) {
            return Err(message("pad"));
        }
        if let Some(ref r) = report {
            (route, b::BERTH, r.cost * (cost / q::CELL_QE))
        } else {
            (route, q::LANDING_PAD, cost)
        }
    } else if v.dimension == route {
        if !matches!(block(host, level, start).as_deref(), Some(HUB | PAD)) {
            return Err(message("pad"));
        }
        let nbt = cockpit(&mut v.cargo)?
            .data()?
            .ok_or_else(|| error("cargo"))?;
        let home = return_pad(&nbt, route).ok_or_else(|| message("ticket"))?;
        coupler = matches!(nbt.get(&"ReturnCoupler".into()), Some(Tag::Byte(1)));
        if let Some(Tag::IntArray(feet)) = nbt.get(&"ReturnExit".into())
            && let Ok(p) = <[i32; 3]>::try_from(feet.as_slice())
            && p[0].abs_diff(home[0]) <= 10
            && p[2].abs_diff(home[2]) <= 10
            && p[1].abs_diff(home[1]) <= (q::MAX_HEIGHT + 2) as u32
        {
            saved_exit = Some(p);
        }
        (HOME, home, 0)
    } else {
        return Err(message("chart"));
    };
    if let Some(s) = stack {
        let lift = fuel_in(s.base.cells.iter().map(|&i| &v.cargo[i]))?;
        let orbit = fuel_in(s.top.iter().map(|&i| &v.cargo[i]))?;
        if lift < s.lift_fee || orbit < fare {
            return Err(reading("stage_fuel", &[lift, s.lift_fee, orbit, fare]));
        }
    }
    if available < fare {
        return Err(reading("fuel", &[available, fare]));
    }
    let departure = exit(host, level, start, &v.body)?;
    clear(host, level, start, &v.body, height, true)?;
    let border = level.world_border(host).ok_or_else(|| error("unloaded"))?;
    let [x, y, z] = target_pad;
    let r = if report.is_some() { b::RADIUS } else { 2 };
    if !inside([x - r, y, z - r], border) || !inside([x + r, y, z + r], border) {
        return Err(message("blocked"));
    }
    // The first visit creates a level only after accepting the transfer.
    // Always check again in the destination hook, including for a parked world.
    let mut target_exit = saved_exit.unwrap_or([x, y + 1, z + offset(&v.body)]);
    if let Some(other) = host
        .level(destination)
        .filter(|l| l.is_loaded(host, target_pad))
    {
        if destination == HOME && other.in_place(host) {
            berth(host, other, target_pad, &v.body, coupler)?;
        }
        if let Some(s) = stack {
            let upper = RigidContraption::from_blocks(
                0,
                [0.; 3],
                s.top.iter().map(|&i| v.body.blocks[i].clone()).collect(),
            );
            clear(host, other, target_pad, &upper, foot(&upper.blocks)?, false)?;
        } else {
            clear(host, other, target_pad, &v.body, height, false)?;
        }
        if saved_exit.is_none() || !q::safe_exit(host, other, target_exit) {
            target_exit = exit(host, other, target_pad, &v.body)?;
        }
    }
    v.guidance = Some(Guidance {
        owner: uuid,
        phase: Phase::Ascent,
        ticks: 0,
        anchor: origin,
        exit: departure,
        destination: destination.into(),
        target_pad,
        target_exit,
        fare,
        coupler,
        retry: 0,
        flight: None,
    });
    if let (Some(r), Some(g)) = (report, v.guidance.as_mut()) {
        mission::arm(g, r, &v.dimension, cost > q::CELL_QE);
    }
    Ok(())
}

pub(super) fn drive(v: &mut ActiveVessel, drive: &mut VesselDrive) {
    v.firing = false;
    if v.guidance.is_some()
        || v.pilot_seat.is_some_and(|p| {
            v.body
                .blocks
                .iter()
                .any(|c| c.local == p && c.id == COCKPIT)
        })
    {
        drive.environment = mission::environment(v);
    }
    if v.guidance.as_ref().is_some_and(|g| g.flight.is_some()) {
        mission::drive(v, drive);
        v.firing = drive.rocket.is_some()
            && v.guidance
                .as_ref()
                .is_some_and(|g| g.phase != Phase::Pending && g.phase != Phase::Orbit);
        return;
    }
    if let Some(g) = &mut v.guidance {
        // Expiring the helm is normal after change_level. The level transfer
        // remains in flight until the 5x5 destination region is lit and the
        // server reports the move. A late input packet cannot cancel that move.
        let cancel = match g.phase {
            Phase::Ascent => drive.input.brake || v.pilot != Some(g.owner) || g.ticks > TIMEOUT,
            Phase::Pending => g.ticks >= HANDOFF_TIMEOUT,
            Phase::Descent | Phase::Orbit => false,
        };
        if cancel {
            g.phase = Phase::Descent;
            g.ticks = 0;
        }
        drive.input = PilotInput::default();
        g.ticks = g.ticks.saturating_add(1);
        if g.phase == Phase::Ascent && g.ticks <= IGNITION {
            return;
        }
        let engines = airframe::power(&v.body.blocks);
        let mut anchor = g.anchor.map(f64::from);
        drive.rocket = if g.phase == Phase::Pending {
            anchor[1] += f64::from(CLIMB);
            drive.environment.hold(&v.body, engines, anchor)
        } else {
            drive.environment.guided(
                &v.body,
                engines,
                anchor,
                g.phase == Phase::Ascent,
                f64::from(CLIMB),
            )
        };
    } else if v.pilot_seat.is_some_and(|seat| {
        v.body
            .blocks
            .iter()
            .any(|b| b.id == COCKPIT && b.local == seat)
    }) && v.seated()
        && v.bearing.is_none()
        && drive.grab.is_none()
    {
        let engines = airframe::power(&v.body.blocks);
        if let Some(burn) = drive.environment.manual(&v.body, engines, drive.input) {
            let power = burn.cost();
            if spend(&mut v.cargo, power).is_ok() {
                drive.rocket = Some(burn);
            } else if let Ok(last) = fuel(&v.cargo)
                && last > 0
            {
                // Less than one tick of energy remains. Let the tank accept the next cell.
                let _ = spend(&mut v.cargo, last);
            }
        }
    }
    v.firing = drive.rocket.is_some();
}

fn center([x, y, z]: Pos) -> Vec3 {
    [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5]
}

fn abort(id: u64) {
    if let Some(v) = lock().vessels.get_mut(&id)
        && let Some(g) = v.guidance.as_mut()
    {
        mission::cancel(g, v.dimension == b::ORBIT);
    }
}

pub(super) fn boarding(v: &ActiveVessel) -> bool {
    mission::panel(v).is_some_and(|f| f.mode == crate::net::FlightMode::Pad)
}
pub(super) fn boarding_exit(v: &ActiveVessel) -> Option<Vec3> {
    Some(center(v.guidance.as_ref()?.exit))
}

pub(super) fn begin_boarding(host: &mut dyn ServerHost, id: u64) -> Result<(), Text> {
    let (uuid, position) = {
        let s = lock();
        let v = s.vessels.get(&id).ok_or_else(|| error("missing"))?;
        let boarding = v.boarding.ok_or_else(|| error("pilot"))?;
        (boarding.player, boarding.hatch)
    };
    let player = host.player(uuid).ok_or_else(|| error("missing"))?;
    player.entity().reset_fall_distance(host);
    if !player.entity().teleport_to(host, position, None) {
        return Err(message("blocked"));
    }
    let _ = player.action_bar(host, reading("boarding", &[BOARDING_TICKS as i32]));
    Ok(())
}

fn board_tick(host: &mut dyn ServerHost, id: u64) -> bool {
    let (dimension, boarding, pilot) = {
        let s = lock();
        let Some(v) = s.vessels.get(&id) else {
            return false;
        };
        let Some(boarding) = v.boarding else {
            return false;
        };
        (v.dimension.clone(), boarding, v.pilot)
    };
    if pilot != Some(boarding.player) {
        if let Some(v) = lock().vessels.get_mut(&id) {
            v.boarding = None;
        }
        return true;
    }
    let Some(player) = host.player(boarding.player) else {
        if let Some(v) = lock().vessels.get_mut(&id) {
            v.boarding = None;
        }
        return true;
    };
    if player_dim(host, player) != dimension {
        if let Some(v) = lock().vessels.get_mut(&id) {
            v.boarding = None;
        }
        return true;
    }
    if boarding.ticks >= BOARDING_TICKS {
        if let Some(v) = lock().vessels.get_mut(&id) {
            v.boarding = None;
        }
        player.entity().reset_fall_distance(host);
        let _ = player.entity().teleport_to(host, boarding.feet, None);
        send_to_player(host, boarding.player, &ServerMsg::SetLocalPilot(id));
        let _ = player.action_bar(host, message("boarding_ready"));
        return true;
    }
    let fraction = f64::from(boarding.ticks + 1) / f64::from(BOARDING_TICKS);
    let position = std::array::from_fn(|i| {
        boarding.hatch[i] + (boarding.feet[i] - boarding.hatch[i]) * fraction
    });
    player.entity().reset_fall_distance(host);
    let _ = player.entity().teleport_to(host, position, None);
    if boarding.ticks == 0 || (boarding.ticks + 1).is_multiple_of(3) {
        let left = i32::from(BOARDING_TICKS - boarding.ticks - 1);
        let _ = player.action_bar(host, reading("boarding", &[left]));
    }
    if let Some(v) = lock().vessels.get_mut(&id)
        && v.boarding.is_some_and(|b| b.player == boarding.player)
    {
        v.boarding.as_mut().unwrap().ticks += 1;
    }
    true
}
fn crew(id: u64) -> Vec<(u128, Pos)> {
    lock()
        .passengers
        .iter()
        .filter_map(|(&uuid, &(ship, pos))| (ship == id).then_some((uuid, pos)))
        .collect()
}
fn travel(host: &mut dyn ServerHost, id: u64, g: &Guidance) -> Result<(), Text> {
    let player = host.player(g.owner).ok_or_else(|| error("missing"))?;
    {
        let mut s = lock();
        if s.passengers.values().any(|&(ship, seat)| {
            ship == id
                && (g.flight.is_none() || s.vessels.get(&id).and_then(|v| v.cabin(seat)).is_none())
        }) || s.grabs.values().any(|grab| grab.vessel_id == id)
            || s.pilots.get(&g.owner) != Some(&id)
        {
            return Err(message("pilot"));
        }
        let v = s.vessels.get_mut(&id).ok_or_else(|| error("missing"))?;
        if !v.seated() || v.pilot != Some(g.owner) || player_dim(host, player) != v.dimension {
            return Err(message("pilot"));
        }
        let plan = v.guidance.as_mut().ok_or_else(|| message("pilot"))?;
        plan.phase = Phase::Pending;
        plan.ticks = 0;
    }
    // Stop helm traffic before the connection switches its player to another
    // level. A mod can veto the request, so keep the server seat until the
    // actual move and give control back if the request is rejected.
    send_to_player(host, g.owner, &ServerMsg::SetLocalPilot(0));
    log::info!(
        "Aeronautics: rocket {id} requesting a transfer to {}",
        g.destination
    );
    player.entity().reset_fall_distance(host);
    if !player
        .entity()
        .teleport_to_level(host, &g.destination, center(g.target_exit), None)
    {
        send_to_player(host, g.owner, &ServerMsg::SetLocalPilot(id));
        return Err(message("blocked"));
    }
    Ok(())
}

fn transfer(
    host: &dyn ServerHost,
    id: u64,
    g: &Guidance,
) -> Result<crate::net::VesselSnapshot, Text> {
    let level = host
        .level(&g.destination)
        .filter(|l| l.in_place(host))
        .ok_or_else(|| error("unloaded"))?;
    let mut next = lock().clone();
    let [x, y, z] = g.target_pad;
    let hull = &next.vessels.get(&id).ok_or_else(|| error("missing"))?.body;
    berth(
        host,
        level,
        g.target_pad,
        hull,
        g.coupler && g.destination == HOME,
    )?;
    let landing_exit = if q::safe_exit(host, level, g.target_exit) {
        g.target_exit
    } else {
        exit(host, level, g.target_pad, hull)?
    };
    if next.vessels.values().any(|other| {
        other.dimension == g.destination
            && (other.body.position[0] - f64::from(x)).abs() < 3.
            && (other.body.position[2] - f64::from(z)).abs() < 3.
    }) {
        return Err(message("blocked"));
    }
    if next.pilots.get(&g.owner) == Some(&id) {
        next.leave(g.owner);
    }
    next.viewers.retain(|_, (ship, _)| *ship != id);
    let v = next.vessels.get_mut(&id).ok_or_else(|| error("missing"))?;
    if v.pilot.is_some()
        || next
            .passengers
            .values()
            .any(|&(ship, seat)| ship == id && v.cabin(seat).is_none())
    {
        return Err(message("pilot"));
    }
    let height = validate(&v.body)?;
    clear(host, level, g.target_pad, &v.body, height, false)?;
    let insertion = g.destination == b::ORBIT;
    if !insertion && !mission::diverted(g) {
        spend(&mut v.cargo, g.fare)?;
        let cabin = cockpit(&mut v.cargo)?;
        let mut data = cabin.data()?.ok_or_else(|| error("cargo"))?;
        data.remove(&"ReturnCoupler".into());
        if g.destination == HOME {
            data.remove(&"ReturnPad".into());
            data.remove(&"ReturnRoute".into());
            data.remove(&"ReturnExit".into());
        } else {
            if g.coupler {
                data.insert("ReturnCoupler".into(), Tag::Byte(1));
            }
            if g.flight.is_some() {
                data.insert("ReturnExit".into(), Tag::IntArray(g.exit.to_vec()));
            }
            data.insert(
                "ReturnPad".into(),
                Tag::IntArray(pad_at(g.anchor, height).to_vec()),
            );
            data.insert(
                "ReturnRoute".into(),
                Tag::String(g.destination.as_str().into()),
            );
        }
        cabin.replace_data(&data)?;
    }
    let anchor = if insertion {
        g.anchor
    } else {
        [x, y + height, z]
    };
    v.dimension.clone_from(&g.destination);
    let descent = if g.flight.is_some() {
        b::DESCENT
    } else {
        DESCENT
    };
    v.body.position = [x, y + height + descent, z].map(f64::from);
    v.body.orientation = IDENTITY_QUAT;
    v.body.velocity = [0.; 3];
    v.body.angular_velocity = [0.; 3];
    v.body.grounded = false;
    v.firing = false;
    v.telemetry = StepTelemetry::default();
    v.hull = None;
    let mut plan = Guidance {
        phase: Phase::Descent,
        ticks: 0,
        anchor,
        exit: if insertion { g.exit } else { landing_exit },
        ..g.clone()
    };
    if plan.flight.is_some() {
        mission::arrive(v, &mut plan);
        next.pilots.insert(g.owner, id);
    }
    v.guidance = Some(plan);
    let snap = v.snapshot(None);
    persist(host, &next)?;
    *lock() = next;
    Ok(snap)
}

pub(crate) fn arrived(host: &mut dyn ServerHost, uuid: u128, from: &str, to: &str) {
    let pending = {
        let s = lock();
        s.vessels.values().find_map(|v| {
            let g = v.guidance.as_ref()?;
            (v.dimension == from
                && g.phase == Phase::Pending
                && g.owner == uuid
                && g.destination == to)
                .then(|| (v.body.id, g.clone()))
        })
    };
    let Some((id, g)) = pending else { return };
    let Some(player) = host.player(g.owner) else {
        return;
    };
    if !player
        .entity()
        .position(host)
        .is_some_and(|p| v_len(v_sub(p, center(g.target_exit))) < 0.25)
    {
        abort(id);
        return;
    }
    match transfer(host, id, &g) {
        Ok(snap) => {
            // Reset the old level's helm before presenting the new hull to the client.
            let advanced = g.flight.is_some();
            let seat = crate::cabin::pilot(&snap);
            // Only move crew once the destination accepted and persisted the hull.
            for (uuid, station) in crew(id) {
                let Some(local) = crate::cabin::local(&snap, station) else {
                    continue;
                };
                if let Some(p) = host.player(uuid)
                    && player_dim(host, p) == from
                {
                    p.entity().reset_fall_distance(host);
                    if !p
                        .entity()
                        .teleport_to_level(host, to, v_add(snap.position, local), None)
                    {
                        lock().passengers.remove(&uuid);
                        let _ = p.entity().teleport_to(host, center(g.exit), None);
                        tell_error(host, uuid, message("blocked"));
                    }
                }
            }
            send_to_player(host, g.owner, &ServerMsg::SetLocalPilot(0));
            broadcast_msg(host, &ServerMsg::Remove(id));
            broadcast_msg(host, &ServerMsg::Snapshot(snap));
            let riders = lock().riders(id);
            broadcast_msg(host, &riders);
            if advanced {
                let _ = player.entity().teleport_to(host, seat, None);
                send_to_player(host, g.owner, &ServerMsg::SetLocalPilot(id));
            }
            log::info!("Aeronautics: rocket {id} arrived in {to}");
            if to == HOME || from == HOME || (from == b::ORBIT && !mission::diverted(&g)) {
                q::remember_home(host, player, (g.destination != HOME).then_some(g.exit));
            }
            player.entity().reset_fall_distance(host);
            if !advanced {
                let _ = player.action_bar(host, message("descent"));
            }
        }
        Err(reason) => {
            abort(id);
            log::warn!("Aeronautics: rocket {id} could not land in {to}, returning to {from}");
            let _ = player.tell(host, reason);
            if from == b::ORBIT {
                let _ = player.tell(host, message("orbit_hold"));
            }
            let _ = player.entity().teleport_to_level(
                host,
                from,
                center(if from == b::ORBIT {
                    b::at(b::DOCK, [0, 1, 0])
                } else {
                    g.exit
                }),
                None,
            );
        }
    }
}

// The Aeronautics seat is inside the canopy. Once it is a solid block again,
// move the pilot onto the apron, or onto the cockpit if there is no apron.
pub(super) fn disembark(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pilot: u128,
    cockpit: Pos,
    body: &RigidContraption,
) {
    let Some(player) = host
        .player(pilot)
        .filter(|p| player_dim(host, *p) == host.dimension())
    else {
        return;
    };
    let [x, y, z] = cockpit;
    let top = [x, y + 1, z];
    let destination = foot(&body.blocks)
        .ok()
        .and_then(|height| exit(host, level, pad_at(cockpit, height), body).ok())
        .or_else(|| q::safe_exit(host, level, top).then_some(top));
    if let Some(pos) = destination {
        let _ = player.entity().teleport_to(host, center(pos), None);
        player.entity().reset_fall_distance(host);
    }
}

fn recovery_owner(s: &State, id: u64, g: &Guidance) -> u128 {
    s.vessels
        .values()
        .filter_map(|v| v.guidance.as_ref())
        .find(|plan| {
            plan.flight
                .as_ref()
                .is_some_and(|f| f.recovering == Some(id))
        })
        .map_or(g.owner, |plan| plan.owner)
}

fn touchdown(host: &mut dyn ServerHost, level: LevelRef, id: u64, g: &Guidance) -> bool {
    {
        let mut s = lock();
        let Some(v) = s.vessels.get_mut(&id) else {
            return false;
        };
        if let Some(plan) = &mut v.guidance
            && plan.retry > 0
        {
            plan.retry -= 1;
            return false;
        }
        // Contact on a neighbouring clamp or a newly placed obstacle is not
        // a landing. Keep the ship, pilot and cargo together until the deck
        // can actually snap to its assigned pad. Report the obstruction only
        // at the normal recovery retry cadence.
        if v.body.landing_anchor(0) != g.anchor {
            if let Some(plan) = &mut v.guidance {
                plan.retry = 39;
            }
            let owner = recovery_owner(&s, id, g);
            drop(s);
            tell_error(host, owner, message("blocked"));
            return false;
        }
        v.guidance = None;
    }
    let riders = crew(id);
    match disassemble_vessel(host, id, None) {
        Ok(_) => {
            for (uuid, _) in riders {
                if let Some(p) = host.player(uuid)
                    && player_dim(host, p) == host.dimension()
                    && q::safe_exit(host, level, g.exit)
                {
                    let _ = p.entity().teleport_to(host, center(g.exit), None);
                    p.entity().reset_fall_distance(host);
                }
            }
            log::info!("Aeronautics: rocket {id} landed in {}", host.dimension());
            let _ = level.play_sound(
                host,
                "minecraft:block.iron_door.close",
                center(g.anchor),
                SoundSource::Blocks,
                0.8,
                0.65,
            );
            if let Some(player) = host.player(g.owner)
                && player_dim(host, player) == host.dimension()
            {
                if g.flight.is_some() && q::safe_exit(host, level, g.exit) {
                    let _ = player.entity().teleport_to(host, center(g.exit), None);
                    player.entity().reset_fall_distance(host);
                }
                let key = if host.dimension() == g.destination && !mission::diverted(g) {
                    "landed"
                } else {
                    "aborted"
                };
                let _ = player.action_bar(host, message(key));
            }
            true
        }
        Err(reason) => {
            // Disassembly is transactional. Without guidance a recoverable
            // first stage would be stranded, keeping the pilot in a hold.
            let owner = {
                let mut s = lock();
                let Some(v) = s.vessels.get_mut(&id) else {
                    return false;
                };
                v.guidance = Some(Guidance {
                    retry: 39,
                    ..g.clone()
                });
                recovery_owner(&s, id, g)
            };
            tell_error(host, owner, reason);
            false
        }
    }
}

// A few atmospheric puffs at the nozzle. The client renders continuous
// exhaust from pose telemetry and mixes one sound per vehicle.
fn exhaust(host: &mut dyn ServerHost, level: LevelRef, jets: Vec<Vec3>) {
    if let Some(&key) = crate::fx::SMOKE.get() {
        for pos in jets {
            let _ = level.send_particles(
                host,
                &mod_api::ParticleOptions::simple(key),
                None,
                v_add(pos, [0., -1.8, 0.]),
                [0.16, 0.28, 0.16],
                0.04,
                2,
            );
        }
    }
}

/// /aero status also makes the HUD readings available in chat.
pub(super) fn status(v: &ActiveVessel) -> Option<Vec<Text>> {
    let f = mission::panel(v)?;
    let label = |key: &str| Text::translate(format!("tachyon_aeronautics.pilot.{key}"), vec![]);
    let mut lines = vec![Text::translate(
        "create_quantum.rocket.deck",
        vec![
            label(f.mode.label()),
            label(if f.assist { "assisted" } else { "manual" }),
            Text::literal(v.body.blocks.len().to_string()),
            Text::literal(f.boosters.to_string()),
            Text::literal(fuel(&v.cargo).ok()?.to_string()),
            Text::literal(format!(
                "{:.1}",
                f.orbit.map_or(f64::from(f.height), |o| o.track().radius
                    - aeronautics_physics::rocket::orbit::RADIUS)
            )),
            Text::literal(format!(
                "{:.1}",
                f.orbit.map_or(v.body.velocity[1], |o| o.track().speed)
            )),
            Text::literal(f.throttle.to_string()),
        ],
    )];
    if let Some(o) = f.orbit {
        let t = o.track();
        let alt = |r: f64| {
            if r.is_finite() {
                Text::literal(format!(
                    "{:.0}",
                    r - aeronautics_physics::rocket::orbit::RADIUS
                ))
            } else {
                label("escape")
            }
        };
        lines.push(Text::translate(
            "create_quantum.rocket.orbit_status",
            vec![
                alt(t.apoapsis),
                alt(t.periapsis),
                Text::literal(format!("{:.1}", t.inclination)),
                Text::literal(format!("{:.1}", o.remaining)),
                Text::literal(if o.warp { "8" } else { "1" }),
            ],
        ));
    }
    Some(lines)
}

pub(super) fn readout(v: &ActiveVessel) -> Option<ServerMsg> {
    let capacity = v.body.blocks.iter().filter(|b| b.id == TANK).count() as i32 * q::CELL_QE;
    if capacity == 0 {
        return None;
    }
    Some(ServerMsg::Rocket {
        vessel_id: v.body.id,
        readout: crate::net::RocketReadout {
            remaining: fuel(&v.cargo).ok()?,
            capacity,
            guided: v.guidance.is_some(),
            flight: mission::panel(v),
        },
    })
}

/// Called after publishing the final pose for this tick. No packet or world
/// mutation can re-enter the vessel mutex.
pub(super) fn tick(host: &mut dyn ServerHost, level: LevelRef, id: u64, tick: u64) {
    if board_tick(host, id) {
        return;
    }
    let (plan, pilot, pos, grounded, panel, jets) = {
        let s = lock();
        let Some(v) = s.vessels.get(&id) else { return };
        let update = v.pilot.is_some()
            && match &v.guidance {
                Some(g) if g.flight.is_some() => {
                    g.phase != Phase::Pending && (g.ticks == 1 || tick.is_multiple_of(3))
                }
                Some(g) => g.phase == Phase::Ascent && (g.ticks == 1 || g.ticks.is_multiple_of(20)),
                None => {
                    tick.is_multiple_of(5)
                        && v.pilot_seat.is_some_and(|seat| {
                            v.body
                                .blocks
                                .iter()
                                .any(|b| b.id == COCKPIT && b.local == seat)
                        })
                }
            };
        if v.guidance.is_none() && !v.firing && !update {
            return;
        }
        let mut jets = Vec::new();
        if v.firing && tick.is_multiple_of(4) && v.dimension == HOME {
            let engines = v
                .body
                .blocks
                .iter()
                .filter(|b| b::engine(&b.id) || b.id == b::BELL);
            let base = engines.clone().map(|c| c.local[1]).min();
            for c in engines.filter(|c| Some(c.local[1]) == base).take(8) {
                let [x, y, z] = c.local.map(f64::from);
                jets.push(v.body.local_to_world([x + 0.5, y - 0.1, z + 0.5]));
            }
        }
        let panel = if update { readout(v) } else { None };
        (
            v.guidance.clone(),
            v.pilot,
            v.body.position,
            v.body.grounded,
            panel,
            jets,
        )
    };
    exhaust(host, level, jets);
    if let (Some(uuid), Some(msg)) = (pilot, panel) {
        send_to_player(host, uuid, &msg);
        for (rider, _) in crew(id) {
            send_to_player(host, rider, &msg);
        }
    }
    let Some(g) = plan else { return };
    if g.flight.is_some() {
        mission::tick(host, level, id, &g, pos, grounded, pilot);
        return;
    }
    let altitude = pos[1] - f64::from(g.anchor[1]);
    match g.phase {
        Phase::Ascent if altitude >= f64::from(CLIMB) => {
            if let Err(reason) = travel(host, id, &g) {
                abort(id);
                tell_error(host, g.owner, reason);
            }
        }
        Phase::Ascent if g.ticks == 1 || g.ticks.is_multiple_of(10) => {
            if let Some(player) = host.player(g.owner) {
                let line = if g.ticks <= IGNITION {
                    message("ignition")
                } else {
                    reading("climb", &[altitude.max(0.) as i32, CLIMB])
                };
                let _ = player.action_bar(host, line);
            }
        }
        // A mod veto may leave the owner in the original world even though
        // the teleport request itself was accepted. Keep the rider safe.
        Phase::Pending
            if g.ticks == 5
                && pilot == Some(g.owner)
                && host
                    .player(g.owner)
                    .is_some_and(|p| player_dim(host, p) == host.dimension()) =>
        {
            abort(id);
            send_to_player(host, g.owner, &ServerMsg::SetLocalPilot(id));
            tell_error(host, g.owner, message("blocked"));
        }
        Phase::Descent if grounded || g.ticks > TIMEOUT => {
            touchdown(host, level, id, &g);
        }
        _ => {}
    }
}
