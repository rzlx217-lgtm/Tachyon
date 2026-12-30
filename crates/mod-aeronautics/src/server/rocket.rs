//! Native Quantum Voyages bridge. A launch uses the ordinary Aeronautics lift,
//! seat, physics scene, cargo and landing transaction. In particular there is
//! exactly one authoritative hull, even while a dimension request is pending.
use super::*;
use aeronautics_physics::{
    IDENTITY_QUAT,
    rocket::{Burn, PAYLOAD_KG},
};
use mod_api::{Compound, LevelRef, Tag};
use mod_quantum_voyages::rocket::{self as q, CARGO, ENGINE, FIN, HOME, HUB, PAD, TANK};
pub(super) use q::COCKPIT;

const CLIMB: i32 = 24;
const DESCENT: i32 = 14;
const IGNITION: u16 = 30;
const TIMEOUT: u16 = 280;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Phase {
    Ascent,
    Pending,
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
    matches!(id, COCKPIT | ENGINE | TANK | FIN | CARGO)
}

pub(super) fn coupling(host: &dyn ServerHost, level: LevelRef, a: Pos, b: Pos) -> Option<bool> {
    let other = block(host, level, b)?;
    if matches!(other.as_str(), PAD | HUB) {
        return Some(false);
    }
    (module(&other) && module(&block(host, level, a)?)).then_some(true)
}

fn fuel(cargo: &[CargoBlock]) -> Result<i32, Text> {
    cargo
        .iter()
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
        || !blocks
            .iter()
            .any(|b| b.id == ENGINE && b.local == [0, lowest, 0])
        || !blocks.iter().any(|b| b.id == TANK)
        || blocks.iter().filter(|b| b.id == COCKPIT).count() != 1
        || blocks
            .iter()
            .any(|b| b.id == ENGINE && b.local[1] != lowest)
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

fn exit(host: &dyn ServerHost, level: LevelRef, [x, y, z]: Pos) -> Result<Pos, Text> {
    let border = level.world_border(host).ok_or_else(|| error("unloaded"))?;
    for [dx, dz] in [
        [0, 2],
        [2, 0],
        [-2, 0],
        [0, -2],
        [1, 2],
        [-1, 2],
        [2, 1],
        [-2, 1],
    ] {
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
    let rise = if launching { CLIMB + 5 } else { DESCENT };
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
                return Err(message("blocked"));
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

fn validate(body: &RigidContraption) -> Result<i32, Text> {
    let height = foot(&body.blocks)?;
    let engines = body.blocks.iter().filter(|c| c.id == ENGINE).count();
    if body.mass.total_mass > PAYLOAD_KG * engines as f64 {
        return Err(reading(
            "heavy",
            &[
                body.mass.total_mass.ceil() as i32,
                (PAYLOAD_KG * engines as f64) as i32,
            ],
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
    let held = held_item_id(host, player);
    let available = fuel(&v.cargo)?;
    if held.is_empty() {
        return if available > 0 {
            Ok(())
        } else {
            Err(message("empty"))
        };
    }
    let (route, cost) = q::chart(&held).ok_or_else(|| message("chart"))?;
    // Only integrally latched parts can cross a dimension boundary. Never
    // move a stationary tether, bearing or an additional rider between levels.
    if height > 10
        || v.body.blocks.iter().any(|b| {
            let [x, y, z] = b.local;
            !module(&b.id) || x.abs() > 1 || z.abs() > 1 || y > 0
        })
    {
        return Err(message("size"));
    }
    let start = pad_at(origin, height);
    let (destination, target_pad, fare) = if v.dimension == HOME {
        if block(host, level, start).as_deref() != Some(PAD) {
            return Err(message("pad"));
        }
        (route, q::LANDING_PAD, cost)
    } else if v.dimension == route {
        if !matches!(block(host, level, start).as_deref(), Some(HUB | PAD)) {
            return Err(message("pad"));
        }
        let nbt = cockpit(&mut v.cargo)?
            .data()?
            .ok_or_else(|| error("cargo"))?;
        let home = return_pad(&nbt, route).ok_or_else(|| message("ticket"))?;
        (HOME, home, 0)
    } else {
        return Err(message("chart"));
    };
    if available < fare {
        return Err(reading("fuel", &[available, fare]));
    }
    let departure = exit(host, level, start)?;
    clear(host, level, start, &v.body, height, true)?;
    let border = level.world_border(host).ok_or_else(|| error("unloaded"))?;
    let [x, y, z] = target_pad;
    if !inside([x - 2, y, z - 2], border) || !inside([x + 2, y, z + 2], border) {
        return Err(message("blocked"));
    }
    // The first visit creates a level only after accepting the transfer.
    // Always check again in the destination hook, including for a parked world.
    let mut target_exit = [x, y + 1, z + 2];
    if let Some(other) = host
        .level(destination)
        .filter(|l| l.is_loaded(host, target_pad))
    {
        clear(host, other, target_pad, &v.body, height, false)?;
        target_exit = exit(host, other, target_pad)?;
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
    });
    Ok(())
}

pub(super) fn drive(v: &mut ActiveVessel, drive: &mut VesselDrive) {
    v.firing = false;
    if let Some(g) = &mut v.guidance {
        let pilot = v.pilot == Some(g.owner);
        if (drive.input.brake || !pilot || g.ticks > TIMEOUT) && g.phase != Phase::Descent {
            g.phase = Phase::Descent;
            g.ticks = 0;
        }
        drive.input = PilotInput::default();
        g.ticks = g.ticks.saturating_add(1);
        if g.phase == Phase::Ascent && g.ticks <= IGNITION {
            return;
        }
        let engines = v.body.blocks.iter().filter(|b| b.id == ENGINE).count();
        drive.rocket = Burn::guided(
            &v.body,
            engines,
            g.anchor.map(f64::from),
            g.phase == Phase::Ascent,
        );
    } else if v.pilot_seat.is_some_and(|seat| {
        v.body
            .blocks
            .iter()
            .any(|b| b.id == COCKPIT && b.local == seat)
    }) && v.seated()
        && v.bearing.is_none()
        && drive.grab.is_none()
    {
        let engines = v.body.blocks.iter().filter(|b| b.id == ENGINE).count();
        if let Some(burn) = Burn::manual(&v.body, engines, drive.input) {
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
        g.phase = Phase::Descent;
        g.ticks = 0;
    }
}

fn travel(host: &mut dyn ServerHost, id: u64, g: &Guidance) -> Result<(), Text> {
    let player = host.player(g.owner).ok_or_else(|| error("missing"))?;
    {
        let mut s = lock();
        if s.passengers.values().any(|&(ship, _)| ship == id)
            || s.grabs.values().any(|grab| grab.vessel_id == id)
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
    // Do not publish or charge the destination hull until the server confirms
    // the exact move. Other mods can veto a queued level transfer.
    if !player
        .entity()
        .teleport_to_level(host, &g.destination, center(g.target_exit), None)
    {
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
    if !matches!(block(host, level, g.target_pad).as_deref(), Some(PAD | HUB))
        || !q::safe_exit(host, level, g.target_exit)
        || next.vessels.values().any(|other| {
            other.dimension == g.destination
                && (other.body.position[0] - f64::from(x)).abs() < 3.
                && (other.body.position[2] - f64::from(z)).abs() < 3.
        })
    {
        return Err(message("blocked"));
    }
    next.leave(g.owner);
    next.viewers.retain(|_, (ship, _)| *ship != id);
    let v = next.vessels.get_mut(&id).ok_or_else(|| error("missing"))?;
    let height = validate(&v.body)?;
    clear(host, level, g.target_pad, &v.body, height, false)?;
    spend(&mut v.cargo, g.fare)?;
    let cabin = cockpit(&mut v.cargo)?;
    let mut data = cabin.data()?.ok_or_else(|| error("cargo"))?;
    if g.destination == HOME {
        data.remove(&"ReturnPad".into());
        data.remove(&"ReturnRoute".into());
    } else {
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
    let anchor = [x, y + height, z];
    v.dimension.clone_from(&g.destination);
    v.body.position = [x, y + height + DESCENT, z].map(f64::from);
    v.body.orientation = IDENTITY_QUAT;
    v.body.velocity = [0.; 3];
    v.body.angular_velocity = [0.; 3];
    v.body.grounded = false;
    v.firing = false;
    v.telemetry = StepTelemetry::default();
    v.hull = None;
    v.guidance = Some(Guidance {
        phase: Phase::Descent,
        ticks: 0,
        anchor,
        exit: g.target_exit,
        ..g.clone()
    });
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
            // The pilot arrives on the adjacent apron and sees their rocket
            // complete its powered descent. No stale helm across the level swap.
            send_to_player(host, g.owner, &ServerMsg::SetLocalPilot(0));
            broadcast_msg(host, &ServerMsg::Remove(id));
            broadcast_msg(host, &ServerMsg::Snapshot(snap));
            q::remember_home(host, player, (g.destination != HOME).then_some(g.exit));
            player.entity().reset_fall_distance(host);
            let _ = player.action_bar(host, message("descent"));
        }
        Err(reason) => {
            abort(id);
            let _ = player.tell(host, reason);
            let _ = player
                .entity()
                .teleport_to_level(host, from, center(g.exit), None);
        }
    }
}

fn touchdown(host: &mut dyn ServerHost, level: LevelRef, id: u64, g: &Guidance) {
    let seated = {
        let mut s = lock();
        let Some(v) = s.vessels.get_mut(&id) else {
            return;
        };
        v.guidance = None;
        v.pilot
    };
    if let Some(uuid) = seated
        && let Some(p) = host.player(uuid)
        && player_dim(host, p) == host.dimension()
    {
        if q::safe_exit(host, level, g.exit) {
            let _ = p.entity().teleport_to(host, center(g.exit), None);
        }
        p.entity().reset_fall_distance(host);
    }
    match disassemble_vessel(host, id, None) {
        Ok(_) => {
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
                let key = if host.dimension() == g.destination {
                    "landed"
                } else {
                    "aborted"
                };
                let _ = player.action_bar(host, message(key));
            }
        }
        Err(reason) => tell_error(host, g.owner, reason),
    }
}

fn exhaust(host: &mut dyn ServerHost, level: LevelRef, jets: Vec<Vec3>, tick: u64) {
    for (i, pos) in jets.into_iter().take(8).enumerate() {
        if let Some(&key) = crate::fx::FLAME.get() {
            let _ = level.send_particles(
                host,
                &mod_api::ParticleOptions::simple(key),
                None,
                pos,
                [0., -0.85, 0.],
                0.42,
                0,
            );
        }
        if let Some(&key) = crate::fx::SMOKE.get() {
            let _ = level.send_particles(
                host,
                &mod_api::ParticleOptions::simple(key),
                None,
                v_add(pos, [0., -0.7, 0.]),
                [0.15, 0.28, 0.15],
                0.04,
                3,
            );
        }
        if i == 0 && tick.is_multiple_of(12) {
            let _ = level.play_sound(
                host,
                "minecraft:entity.firework_rocket.launch",
                pos,
                SoundSource::Blocks,
                0.32,
                0.56,
            );
        }
    }
}

/// Called after publishing the final pose for this tick. No packet or world
/// mutation can re-enter the vessel mutex.
pub(super) fn tick(host: &mut dyn ServerHost, level: LevelRef, id: u64, tick: u64) {
    let (plan, pilot, pos, grounded, remaining, jets) = {
        let s = lock();
        let Some(v) = s.vessels.get(&id) else { return };
        if v.guidance.is_none()
            && !v.firing
            && !(tick.is_multiple_of(20)
                && v.pilot_seat.is_some_and(|seat| {
                    v.body
                        .blocks
                        .iter()
                        .any(|b| b.id == COCKPIT && b.local == seat)
                }))
        {
            return;
        }
        let mut jets = Vec::new();
        if v.firing && tick.is_multiple_of(2) {
            for c in v.body.blocks.iter().filter(|b| b.id == ENGINE) {
                let [x, y, z] = c.local.map(f64::from);
                jets.push(v.body.local_to_world([x + 0.5, y - 0.1, z + 0.5]));
            }
        }
        let remaining = if v.guidance.is_none() && tick.is_multiple_of(20) {
            fuel(&v.cargo).ok()
        } else {
            None
        };
        (
            v.guidance.clone(),
            v.pilot,
            v.body.position,
            v.body.grounded,
            remaining,
            jets,
        )
    };
    exhaust(host, level, jets, tick);
    let Some(g) = plan else {
        if let (Some(player), Some(qe)) = (pilot.and_then(|id| host.player(id)), remaining) {
            let _ = player.action_bar(host, reading("manual", &[qe]));
        }
        return;
    };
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
        Phase::Descent if grounded || g.ticks > TIMEOUT => {
            touchdown(host, level, id, &g);
        }
        _ => {}
    }
}
