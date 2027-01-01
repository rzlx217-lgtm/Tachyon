//! Flight deck for a built-up airframe. Atmospheric forces are resolved by
//! Rapier and orbital burns by a three-axis central gravity integrator. The
//! player keeps the same seat and the same hull through both boundaries.
use super::*;
use crate::net::{FlightMode, FlightPanel};
use aeronautics_physics::rocket::orbit::Orbit;
pub(super) const SEPARATION: f64 = 12.;
const STAGING_HOLD: f64 = 21.;
pub(super) const UPPER_RELEASE: f64 = 26.;
const INTERSTAGE_HOLD: f64 = 34.;
const SAFE_VELOCITY: f64 = 3.;
const ORBIT_MIN_TICKS: u16 = 240;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Flight {
    origin: String,
    arrival: String,
    berth: Pos,
    apron: Pos,
    outer: bool,
    pub(super) boosters: u8,
    #[serde(default)]
    pub(super) lift_fee: i32,
    #[serde(default)]
    pub(super) recovering: Option<u64>,
    pub(super) thrust: usize,
    pub(super) area: usize,
    #[serde(default)]
    pub(super) drag_area: f64,
    assisted: bool,
    started: bool,
    power: f64,
    transfer: bool,
    #[serde(default)]
    hold_orbit: bool,
    #[serde(default)]
    brake_latched: bool,
    divert: bool,
    descent: bool,
    contact_speed: f64,
    trim: [f64; 2],
    pub(super) stage_request: bool,
    orbit: Option<Orbit>,
}

impl Flight {
    fn climb(&self) -> f64 {
        f64::from(if self.origin == HOME {
            b::CLIMB
        } else {
            b::VACUUM_CLIMB
        })
    }
    /// Each deck has a different thrust-to-mass ratio. Preserve commanded
    /// acceleration across a staging impulse, including zero at cutoff.
    pub(super) fn change_deck(&mut self, thrust: usize, mass_fraction: f64) {
        self.power =
            (self.power * mass_fraction * self.thrust as f64 / thrust as f64).clamp(0., 1.);
        self.thrust = thrust;
    }

    fn separation(&self) -> Option<(f64, f64)> {
        if self.boosters > 0 {
            Some((SEPARATION, STAGING_HOLD))
        } else if self.lift_fee > 0 {
            Some((UPPER_RELEASE, INTERSTAGE_HOLD))
        } else {
            None
        }
    }
}

pub(super) fn arm(g: &mut Guidance, r: airframe::Report, origin: &str, outer: bool) {
    g.flight = Some(Flight {
        origin: origin.into(),
        arrival: g.destination.clone(),
        berth: g.target_pad,
        apron: g.target_exit,
        outer,
        boosters: r.stages.len() as u8,
        lift_fee: r.stack.as_ref().map_or(0, |s| s.lift_fee),
        recovering: None,
        thrust: r.thrust,
        area: r.area,
        drag_area: r.drag_area,
        assisted: false,
        started: false,
        power: 0.,
        transfer: false,
        hold_orbit: false,
        brake_latched: false,
        divert: false,
        descent: false,
        contact_speed: 0.,
        trim: [0.; 2],
        stage_request: false,
        orbit: None,
    });
    g.destination = b::ORBIT.into();
    g.target_pad = b::DOCK;
    g.target_exit = b::at(b::DOCK, [0, 1, 0]);
}

pub(in crate::server) fn action(id: u64, action: u8) {
    use crate::net::*;
    let mut s = lock();
    let Some(v) = s.vessels.get_mut(&id) else {
        return;
    };
    let Some(g) = v.guidance.as_mut() else {
        return;
    };
    if g.phase == Phase::Pending || v.pilot != Some(g.owner) {
        return;
    }
    let Some(f) = g.flight.as_mut() else {
        return;
    };
    match action {
        ACTION_ASSIST => {
            f.assisted = !f.assisted;
            if f.assisted {
                f.hold_orbit = false;
                f.started = true;
                f.trim = [0.; 2];
            }
        }
        ACTION_LAUNCH if g.phase == Phase::Ascent => f.started = true,
        ACTION_CUTOFF => {
            f.power = 0.;
            f.assisted = false;
            f.descent = true;
        }
        ACTION_STAGE
            if g.phase == Phase::Ascent
                && f.separation()
                    .is_some_and(|(at, _)| v.body.position[1] - f64::from(g.anchor[1]) >= at) =>
        {
            f.stage_request = true;
        }
        ACTION_STAGE
            if g.phase == Phase::Orbit
                && f.orbit
                    .is_some_and(|o| o.age >= ORBIT_MIN_TICKS && o.aligned()) =>
        {
            f.transfer = true
        }
        ACTION_WARP
            if g.phase == Phase::Orbit
                && let Some(o) = f.orbit.as_mut() =>
        {
            o.warp = !o.warp;
        }
        _ => {}
    }
}

pub(super) fn environment(v: &ActiveVessel) -> Environment {
    if let Some(gravity) = q::relative_gravity(&v.dimension) {
        return Environment::vacuum(gravity);
    }
    let Some(f) = v.guidance.as_ref().and_then(|g| g.flight.as_ref()) else {
        return Environment::default();
    };
    // In-flight ships from older saves only have a projected area.
    let height = v
        .guidance
        .as_ref()
        .map_or(0., |g| (v.body.position[1] - g.anchor[1] as f64).max(0.));
    let density = (-height / 58.).exp();
    Environment::atmosphere(
        density
            * if f.drag_area > 0. {
                f.drag_area
            } else {
                0.45 * f.area as f64
            },
    )
}

fn hover(body: &RigidContraption, engines: usize, surface: Environment) -> f64 {
    (body.mass.total_mass * surface.gravity() / (engines.max(1) as f64 * ENGINE_NEWTONS))
        .clamp(0., 1.)
}

pub(super) fn panel(v: &ActiveVessel) -> Option<FlightPanel> {
    use FlightMode::*;
    let g = v.guidance.as_ref()?;
    let f = g.flight.as_ref()?;
    let reference = if g.phase == Phase::Orbit {
        b::PARK
    } else {
        g.anchor
    };
    let [x, h, z] = v_sub(v.body.position, reference.map(f64::from));
    let mode = match g.phase {
        Phase::Pending => return None,
        Phase::Orbit => Orbit,
        Phase::Ascent if !f.started => Pad,
        Phase::Ascent if g.ticks <= b::START_DELAY => Countdown,
        Phase::Ascent if f.recovering.is_some() => Recovering,
        Phase::Ascent if f.boosters > 0 && h >= SEPARATION => Separate,
        Phase::Ascent if f.boosters == 0 && f.lift_fee > 0 && h >= UPPER_RELEASE => Interstage,
        Phase::Ascent => Ascent,
        Phase::Descent if f.divert => Abort,
        Phase::Descent if !f.descent => Approach,
        Phase::Descent => Landing,
    };
    Some(FlightPanel {
        mode,
        assist: f.assisted,
        seconds: b::START_DELAY.saturating_sub(g.ticks).div_ceil(20) as u8,
        boosters: f.boosters,
        throttle: (f.power * 100.).round() as u8,
        hover: (hover(&v.body, f.thrust, environment(v)) * 100.).round() as u8,
        rcs: v
            .body
            .blocks
            .iter()
            .filter(|b| b.id == b::RCS)
            .count()
            .min(16) as u8,
        landing_legs: v
            .body
            .blocks
            .iter()
            .filter(|b| b.id == b::LANDING_LEG)
            .count()
            .min(16) as u8,
        manifolds: v
            .body
            .blocks
            .iter()
            .filter(|b| b.id == b::FUEL_MANIFOLD)
            .count()
            .min(16) as u8,
        radiators: v
            .body
            .blocks
            .iter()
            .filter(|b| b.id == b::RADIATOR)
            .count()
            .min(16) as u8,
        beacons: v
            .body
            .blocks
            .iter()
            .filter(|b| b.id == b::BEACON)
            .count()
            .min(16) as u8,
        height: h as f32,
        offset: [x as f32, z as f32],
        orbit: f.orbit,
    })
}

/// During a dimension change the old level may continue to tick. Never
/// consume an input submitted for one level in the next flight phase.
pub(super) fn drive(v: &mut ActiveVessel, drive: &mut VesselDrive) {
    let input = std::mem::take(&mut drive.input);
    let Some(g) = v.guidance.as_mut() else {
        return;
    };
    let Some(f) = g.flight.as_mut() else {
        return;
    };
    let anchor = g.anchor.map(f64::from);
    let altitude = v.body.position[1] - anchor[1];
    let pilot = v.pilot == Some(g.owner);
    let on_station = v.dimension == b::ORBIT;
    if g.phase == Phase::Pending {
        g.ticks = g.ticks.saturating_add(1);
        let target = if on_station {
            b::PARK.map(f64::from)
        } else {
            v_add(anchor, [0., f.climb(), 0.])
        };
        drive.rocket = drive.environment.hold(&v.body, f.thrust, target);
        if g.ticks >= HANDOFF_TIMEOUT {
            cancel(g, on_station);
        }
        return;
    }
    if g.phase == Phase::Orbit {
        drive.rocket = drive
            .environment
            .hold(&v.body, f.thrust, b::PARK.map(f64::from));
        if !pilot {
            return;
        }
        let Some(o) = f.orbit.as_mut() else {
            return;
        };
        g.ticks = g.ticks.saturating_add(1);
        // A denied handoff cannot retry until the pilot explicitly resumes.
        if f.hold_orbit {
            if !input.brake || f.brake_latched {
                f.brake_latched = input.brake;
                f.power = 0.;
                return;
            }
            f.hold_orbit = false;
        }
        if g.ticks > 10 {
            let rcs = v.body.blocks.iter().filter(|b| b.id == b::RCS).count();
            let authority = 1. + 0.2 * rcs.min(4) as f64;
            o.step_with_authority(input, f.assisted, authority);
            if !f.assisted && !input.brake && !o.unsafe_path() {
                drive.rocket =
                    drive
                        .environment
                        .translate(&v.body, f.thrust, b::PARK.map(f64::from), input);
            }
            f.power = (v_len(o.thrust) / 3.6).clamp(0., 1.);
            if f.assisted && o.age >= ORBIT_MIN_TICKS && o.aligned() {
                f.transfer = true;
            }
            if input.brake || o.unsafe_path() {
                f.divert = true;
                f.transfer = true;
                f.assisted = true;
                g.destination = f.origin.clone();
                g.target_pad = pad_at(
                    g.anchor,
                    1 - v.body.blocks.iter().map(|c| c.local[1]).min().unwrap_or(0),
                );
                g.target_exit = g.exit;
                // Transfer skips the debit only while diverting. A refused
                // diversion can still resume the original paid route.
            }
        }
        return;
    }
    if g.phase == Phase::Ascent && (input.brake || !pilot) {
        g.phase = Phase::Descent;
        g.ticks = 0;
        f.divert = true;
        f.assisted = true;
        f.descent = true;
    }
    let automatic = f.assisted || !pilot || f.divert;
    let neutral = hover(&v.body, f.thrust, drive.environment);
    let climb = g.phase == Phase::Ascent;
    let vy = v.body.velocity[1];
    // Over the same pad as the returning first stage, keep the crew clear
    // until its captured blocks and the central docking point have landed.
    if f.recovering.is_some() {
        drive.rocket = drive
            .environment
            .hold(&v.body, f.thrust, v_add(anchor, [0., 36., 0.]));
        f.power = neutral;
        return;
    }
    // Leave the booster stack on its rail. Once clear, WASD moves the
    // gimbal target in metres, including while hovering on approach.
    let mut target = anchor;
    if !automatic && f.separation().is_none() && altitude > 6. {
        let reach = if climb {
            (altitude - 6.).min(32.)
        } else {
            ((altitude - 10.) * 0.5).clamp(0., 8.)
        };
        for (i, delta) in [-input.yaw, -input.throttle].into_iter().enumerate() {
            f.trim[i] = (f.trim[i] + 0.30 * f64::from(delta)).clamp(-reach, reach);
            target[i * 2] += f.trim[i];
        }
    }
    if climb {
        if input.vertical > 0. {
            f.started = true;
        }
        if !f.started {
            return;
        }
        g.ticks = g.ticks.saturating_add(1);
        if g.ticks <= b::START_DELAY {
            return;
        }
        if g.ticks == b::START_DELAY + 1 {
            let start = 6. * v.body.mass.total_mass / (ENGINE_NEWTONS * f.thrust.max(1) as f64);
            f.power = (neutral + start.min(0.17)).min(1.);
        }
        if let Some((release, hold)) = f.separation() {
            if altitude >= release && automatic {
                f.stage_request = true;
            }
            if altitude >= hold - 5. && f.power > 0. {
                drive.rocket =
                    drive
                        .environment
                        .hold(&v.body, f.thrust, v_add(anchor, [0., hold, 0.]));
                f.power = neutral;
                return;
            }
        }
    } else {
        g.ticks = g.ticks.saturating_add(1);
        // Contact impulses may already have reversed the velocity on the
        // tick before Rapier reports a supporting manifold. Retain the last
        // incoming velocity through contact, including a small rebound.
        if !v.body.grounded && (altitude > 0.12 || vy < -0.15) {
            f.contact_speed = (-vy).max(0.);
        }
        if input.brake {
            f.assisted = true;
        }
        if !f.descent {
            if automatic || input.vertical < 0. {
                f.descent = true;
                f.power = neutral;
            } else {
                f.power = neutral;
                drive.rocket = drive.environment.hold(
                    &v.body,
                    f.thrust,
                    v_add(target, [0., f64::from(b::DESCENT), 0.]),
                );
                return;
            }
        }
    }
    // Do not commit to the last metres over a neighbouring pad after a
    // lateral manoeuvre or an abort. Cutoff still disables manual thrust.
    if !climb
        && altitude < 11.
        && (automatic || f.power > 0.)
        && (anchor[0] - v.body.position[0]).hypot(anchor[2] - v.body.position[2]) > 0.24
    {
        drive.rocket = drive
            .environment
            .hold(&v.body, f.thrust, v_add(anchor, [0., 9., 0.]));
        f.power = neutral;
        return;
    }
    if automatic {
        drive.rocket = if climb {
            let rate = (3.6 + altitude.max(0.) * 0.042)
                .min(drive.environment.speed_limit(f.climb() - altitude + 3.));
            drive.environment.station(&v.body, f.thrust, anchor, rate)
        } else {
            drive
                .environment
                .guided(&v.body, f.thrust, anchor, false, f.climb())
        };
        f.power = drive.rocket.map_or(0., |r| {
            v_len(r.force()) / (ENGINE_NEWTONS * f.thrust as f64)
        });
        return;
    }
    // A low-power vernier range around hover makes a one-tick tap meaningful.
    let step =
        (0.45 * v.body.mass.total_mass / (ENGINE_NEWTONS * f.thrust.max(1) as f64)).min(0.0125);
    f.power = (f.power + f64::from(input.vertical) * step).clamp(0., 1.);

    // When power is cut, only the environment and the colliders can act.
    // Bound the speed well before the ceiling, especially in low gravity.
    let ceiling = if climb {
        f.separation().map_or(f.climb(), |(_, hold)| hold)
    } else {
        f64::from(b::DESCENT)
    };
    let limit = drive
        .environment
        .speed_limit(ceiling + if climb { 4. } else { 1. } - altitude)
        .min(if climb {
            5. + altitude.max(0.) * 0.06
        } else {
            f64::INFINITY
        });
    drive.rocket = if f.power > 0. && vy > limit {
        drive
            .environment
            .station(&v.body, f.thrust, target, (limit - 0.5).max(0.))
    } else {
        Burn::metered(&v.body, f.thrust, f.power, target)
    };
}

pub(super) fn diverted(g: &Guidance) -> bool {
    g.flight.as_ref().is_some_and(|f| f.divert)
}

pub(super) fn arrive(v: &mut ActiveVessel, g: &mut Guidance) {
    let Some(f) = g.flight.as_mut() else {
        return;
    };
    if g.destination == b::ORBIT {
        v.body.position = b::PARK.map(f64::from);
        g.phase = Phase::Orbit;
        g.destination = f.arrival.clone();
        g.target_pad = f.berth;
        g.target_exit = f.apron;
        f.orbit = Some(Orbit::new(f.outer));
    } else {
        f.orbit = None;
        g.phase = Phase::Descent;
        f.descent = false;
        f.trim = [0.; 2];
        f.power = hover(&v.body, f.thrust, environment(v));
    }
    f.transfer = false;
    g.ticks = 0;
    v.pilot = Some(g.owner);
    v.pilot_seat = Some([0; 3]);
    v.last_input = PilotInput::default();
    v.input_lifetime = 0;
}

pub(super) fn cancel(g: &mut Guidance, in_orbit: bool) {
    g.ticks = 0;
    g.phase = if in_orbit {
        Phase::Orbit
    } else {
        Phase::Descent
    };
    if let Some(f) = g.flight.as_mut() {
        f.transfer = false;
        f.hold_orbit = in_orbit;
        f.brake_latched = in_orbit;
        if let Some(o) = f.orbit.as_mut() {
            o.thrust = [0.; 3];
            o.warp = false;
        }
        f.assisted = !in_orbit;
        f.divert = !in_orbit;
        if in_orbit {
            g.destination = f.arrival.clone();
            g.target_pad = f.berth;
            g.target_exit = f.apron;
        }
    }
}

/// The world owns all phase changes. No client action can skip a launch,
/// substitute an orbit or spend an unconfirmed crossing.
pub(super) fn tick(
    host: &mut dyn ServerHost,
    level: LevelRef,
    id: u64,
    g: &Guidance,
    pos: Vec3,
    grounded: bool,
    pilot: Option<u128>,
) {
    let Some(f) = g.flight.as_ref() else {
        return;
    };
    let altitude = pos[1] - f64::from(g.anchor[1]);
    let owner = pilot == Some(g.owner);
    if let Some(base) = f.recovering {
        let mut s = lock();
        if !s.vessels.contains_key(&base)
            && let Some(ship) = s.vessels.get_mut(&id)
            && let Some(state) = ship.guidance.as_mut().and_then(|plan| plan.flight.as_mut())
        {
            state.recovering = None;
            // Resume the climb on the upper engine deck, respecting its own mass.
            if !state.divert && state.power > 0. {
                state.power = (state.power
                    + 3. * ship.body.mass.total_mass / (ENGINE_NEWTONS * state.thrust as f64))
                    .min(1.);
            }
        }
        return;
    }
    match g.phase {
        Phase::Ascent if f.stage_request && f.separation().is_some() => {
            if let Err(e) = stage::separate(host, id) {
                abort(id);
                tell_error(host, g.owner, e);
            }
        }
        Phase::Ascent if f.separation().is_none() && altitude >= f.climb() => {
            if let Err(e) = travel(host, id, g) {
                abort(id);
                tell_error(host, g.owner, e);
            }
        }
        Phase::Ascent if f.started && g.ticks <= b::START_DELAY && g.ticks.is_multiple_of(20) => {
            let _ = level.play_sound(
                host,
                "minecraft:block.note_block.hat",
                pos,
                SoundSource::Blocks,
                0.9,
                if g.ticks == b::START_DELAY { 1.8 } else { 0.72 },
            );
        }
        Phase::Ascent if f.started && g.ticks > b::START_DELAY + 30 && grounded => {
            abort(id);
        }
        Phase::Orbit if !owner => {
            // Login after a save in orbit. Reattach the original pilot only.
            if let Some(p) = host
                .player(g.owner)
                .filter(|p| player_dim(host, *p) == b::ORBIT)
            {
                let Some(snap) = resume(id, g.owner) else {
                    return;
                };
                let _ = p
                    .entity()
                    .teleport_to(host, crate::cabin::pilot(&snap), None);
                broadcast_msg(host, &ServerMsg::Snapshot(snap));
                send_to_player(host, g.owner, &ServerMsg::SetLocalPilot(id));
            }
        }
        Phase::Orbit if f.transfer && owner => {
            if let Err(e) = travel(host, id, g) {
                abort(id);
                tell_error(host, g.owner, e);
            }
        }
        Phase::Pending
            if g.ticks == 60
                && owner
                && host
                    .player(g.owner)
                    .is_some_and(|p| player_dim(host, p) == host.dimension()) =>
        {
            abort(id);
            send_to_player(host, g.owner, &ServerMsg::SetLocalPilot(id));
            tell_error(host, g.owner, message("blocked"));
        }
        Phase::Descent if grounded => {
            let landing_legs = lock()
                .vessels
                .get(&id)
                .map(|v| {
                    v.body
                        .blocks
                        .iter()
                        .filter(|b| b.id == b::LANDING_LEG)
                        .count()
                })
                .unwrap_or(0);
            if touchdown(host, level, id, g)
                && !f.divert
                && let Some(p) = host.player(g.owner)
            {
                let safe_velocity = SAFE_VELOCITY + 0.75 * landing_legs.min(4) as f64;
                let key = if f.contact_speed <= safe_velocity {
                    "soft"
                } else {
                    "hard"
                };
                let _ = p.tell(
                    host,
                    reading(key, &[(f.contact_speed * 100.).round() as i32]),
                );
            }
        }
        _ => {}
    }
}

fn resume(id: u64, owner: u128) -> Option<crate::net::VesselSnapshot> {
    let mut s = lock();
    if s.pilots.contains_key(&owner) || s.passengers.contains_key(&owner) {
        return None;
    }
    let v = s.vessels.get_mut(&id)?;
    if v.pilot.is_some() {
        return None;
    }
    v.pilot = Some(owner);
    v.pilot_seat = Some([0; 3]);
    let snap = v.snapshot(None);
    s.pilots.insert(owner, id);
    Some(snap)
}
