//! Client-side registry of live vessels + local player riding & deck collision.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use aeronautics_physics::math::{
    Quat, Vec3, quat_canonical, quat_rotate, quat_rotate_inv, quat_slerp, v_add, v_len, v_sub,
};
pub use aeronautics_physics::{Facing, TireKind};
use aeronautics_physics::{StepTelemetry, WheelVisualState};

use crate::entity_collision::{self, Hull};
use crate::net::{ReceiverVisuals, RenderBlock, VesselPoseUpdate, VesselSnapshot};
use create_kinetics::rules::collider::EntityBody;
use std::sync::Arc;

/// Local player state handed over by `remote_send_state` (`remote/mod.rs`).
pub use mod_create::solid::client::LocalPlayer;

#[derive(Clone, Debug)]
pub(crate) struct ClientVessel {
    rocket: Option<crate::net::RocketReadout>,
    passengers: Vec<(u128, [i32; 3])>,
    local_passenger: Option<[i32; 3]>,
    cabin: bool,
    has_inductor: bool,
    nozzles: Arc<[Vec3]>,
    drive_sequence: u64,
    drives: Arc<Vec<crate::net::DriveReading>>,
    pub snapshot: VesselSnapshot,
    receivers: Option<Arc<ReceiverVisuals>>,
    cogs: Arc<Vec<crate::render::CannonCog>>,
    cutters: Option<Arc<crate::render::borehead::Cutters>>,
    name: Arc<str>,
    pub blocks: Arc<Vec<RenderBlock>>,
    pub prev_position: Vec3,
    pub prev_orientation: Quat,
    pub prev_propeller_angle: f32,
    pub prev_wheel_visuals: Vec<WheelVisualState>,
    pub render_position: Vec3,
    pub render_orientation: Quat,
    pub render_propeller_angle: f32,
    pub render_wheel_visuals: Vec<WheelVisualState>,
    pub target_position: Vec3,
    pub target_orientation: Quat,
    pub target_propeller_angle: f32,
    pub target_wheel_visuals: Vec<WheelVisualState>,
    pub lerp_steps: u8,
    hull: Arc<Hull>,
    // An established rider consumes all pose changes since their last movement tick.
    carry_from: Option<(Vec3, Quat)>,
    supported_at: Option<Vec3>,
}

const TELEPORT_SNAP_DISTANCE: f64 = 12.0;

/// Interpolated vessel snapshot exported for `horizon-client` textured 6-DOF block rendering.
#[derive(Clone, Debug)]
pub struct RenderVessel {
    pub drives: Arc<Vec<crate::net::DriveReading>>,
    pub id: u64,
    pub name: Arc<str>,
    pub position: Vec3,
    pub orientation: Quat,
    pub center_of_mass: Vec3,
    pub engine_rpm: f32,
    pub burner_heat: u8,
    pub propeller_angle: f32,
    pub wheel_visuals: Vec<WheelVisualState>,
    pub(crate) cannons: crate::render::CannonFrame,
    pub blocks: Arc<Vec<RenderBlock>>,
}

/// Each sail or cutting wheel keeps its grid position in the save. The renderer and ray tests
/// apply this secondary rotation before transforming the complete vessel.
pub type RotorTransform = ([f32; 3], [f32; 3], f32);

/// Keep the same axis-angle representation for server ray tests and the
/// game renderer, including a tilted socket with zero spin.
pub(crate) fn rotor_transform(
    pos: [i32; 3],
    normal: Vec3,
    angle: f32,
    tilt: Option<Vec3>,
) -> RotorTransform {
    let pivot = pos.map(|n| n as f32 + 0.5);
    if tilt.is_some() {
        let [w, x, y, z] = quat_canonical(aeronautics_physics::gyro::rotation(normal, angle, tilt));
        let len = v_len([x, y, z]);
        if len > 1e-9 {
            return (
                pivot,
                [x, y, z].map(|n| (n / len) as f32),
                (2. * len.atan2(w)) as f32,
            );
        }
    }
    (pivot, normal.map(|n| n as f32), angle)
}

pub fn rotor_transforms(vessel: &RenderVessel, partial: f32) -> HashMap<usize, RotorTransform> {
    let mut result = HashMap::new();
    let blocks = vessel
        .blocks
        .iter()
        .enumerate()
        .map(|(i, b)| (i, b.local, b.block_id.as_str(), b.facing));
    for (i, members) in aeronautics_physics::aero::borehead::cutting_faces(blocks.clone()) {
        let bearing = &vessel.blocks[i];
        let Ok(j) = vessel.drives.binary_search_by_key(&(i as u16), |r| r.index) else {
            continue;
        };
        let angle = vessel.drives[j].rotation(partial);
        let transform = rotor_transform(bearing.local, bearing.facing.unit(), angle, None);
        result.extend(members.into_iter().map(|m| (m, transform)));
    }
    for (i, members) in aeronautics_physics::aero::sail_rotors(blocks) {
        let bearing = &vessel.blocks[i];
        let drive = vessel
            .drives
            .binary_search_by_key(&(i as u16), |r| r.index)
            .ok()
            .map(|j| vessel.drives[j]);
        let transform = rotor_transform(
            bearing.local,
            bearing.facing.unit(),
            drive.map_or(vessel.propeller_angle, |r| r.rotation(partial)),
            drive.and_then(|r| r.gyro).map(|v| v.map(f64::from)),
        );
        result.extend(members.into_iter().map(|m| (m, transform)));
    }
    result
}

fn rotor_orientation(axis: [f32; 3], angle: f32) -> Quat {
    aeronautics_physics::aero::rotor_rotation(axis.map(f64::from), angle)
}

pub(crate) fn rotor_point(rotor: Option<RotorTransform>, p: Vec3) -> Vec3 {
    let Some((pivot, axis, angle)) = rotor else {
        return p;
    };
    let center = pivot.map(f64::from);
    v_add(
        center,
        quat_rotate(rotor_orientation(axis, angle), v_sub(p, center)),
    )
}

pub(crate) fn rotor_look(rotor: Option<RotorTransform>, look: Vec3) -> Vec3 {
    let Some((_, axis, angle)) = rotor else {
        return look;
    };
    quat_rotate_inv(rotor_orientation(axis, angle), look)
}

fn lerp_angle(prev: f32, next: f32, t: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let delta = (next - prev).rem_euclid(tau);
    let shortest = if delta > std::f32::consts::PI {
        delta - tau
    } else {
        delta
    };
    (prev + shortest * t).rem_euclid(tau)
}

fn interpolate_wheels(
    prev: &[WheelVisualState],
    next: &[WheelVisualState],
    t: f32,
) -> Vec<WheelVisualState> {
    next.iter()
        .map(|nw| {
            if let Some(pw) = prev.iter().find(|w| w.local == nw.local) {
                WheelVisualState {
                    local: nw.local,
                    compression: pw.compression + (nw.compression - pw.compression) * t,
                    rest_length: nw.rest_length,
                    steer_rad: pw.steer_rad + (nw.steer_rad - pw.steer_rad) * t,
                    spin_rad: lerp_angle(pw.spin_rad, nw.spin_rad, t),
                    grounded: nw.grounded,
                }
            } else {
                *nw
            }
        })
        .collect()
}

/// Returns all live vessels in `dimension` with poses interpolated by `partial`.
pub fn render_vessels(dimension: &str, partial: f64) -> Vec<RenderVessel> {
    let t = partial.clamp(0.0, 1.0) as f32;
    let map = vessels();
    map.values()
        .filter(|v| v.snapshot.dimension == dimension)
        .map(|v| {
            let (position, orientation) = interpolated_pose(v, partial);
            let propeller_angle = lerp_angle(v.prev_propeller_angle, v.render_propeller_angle, t);
            let wheel_visuals =
                interpolate_wheels(&v.prev_wheel_visuals, &v.render_wheel_visuals, t);
            RenderVessel {
                drives: Arc::clone(&v.drives),
                id: v.snapshot.id,
                name: Arc::clone(&v.name),
                position,
                orientation,
                center_of_mass: v.snapshot.center_of_mass,
                engine_rpm: v.snapshot.engine_rpm,
                burner_heat: v.snapshot.burner_heat,
                propeller_angle,
                wheel_visuals,
                cannons: crate::render::CannonFrame::new(&v.snapshot.cannon_visuals, &v.cogs),
                blocks: Arc::clone(&v.blocks),
            }
        })
        .collect()
}

pub(crate) fn set_engine_speeds(id: u64, speeds: Vec<(u16, i8)>) {
    let mut map = vessels();
    let Some(v) = map.get_mut(&id) else { return };
    if speeds.iter().all(|&(index, _)| {
        v.blocks
            .get(usize::from(index))
            .is_some_and(|b| crate::server::portable_engine::handles(&b.block_id))
    }) {
        v.snapshot.engine_speeds = speeds;
    }
}

/// Copy only the live engine decks. Geometry submission and sound playback
/// never run inside the vessel lock.
pub(crate) fn burning_rockets(dim: &str, partial: f64) -> Vec<crate::fx::plume::Cluster> {
    use mod_quantum_voyages::rocket::{blueprint::ORBIT, relative_gravity};
    let pilot = local_pilot_vessel_id();
    let gravity = relative_gravity(dim);
    vessels()
        .values()
        .filter_map(|v| {
            let s = &v.snapshot;
            if s.dimension != dim || v.nozzles.is_empty() {
                return None;
            }
            // In orbit the stationary rendering frame has its own holding force.
            // Only a commanded orbital manoeuvre should light the nozzles.
            let force = if dim == ORBIT {
                v_len(v.rocket?.flight?.orbit?.thrust) / 3.6
            } else {
                s.telemetry.lift_ratio * gravity.unwrap_or(1.)
            };
            if !force.is_finite() || force <= 0.0001 {
                return None;
            }
            let (pos, ori) = interpolated_pose(v, partial);
            Some(crate::fx::plume::Cluster {
                id: s.id,
                local: pilot == Some(s.id),
                vacuum: gravity.is_some(),
                pos,
                ori,
                com: s.center_of_mass,
                jets: Arc::clone(&v.nozzles),
                power: force.sqrt().min(1.8),
            })
        })
        .collect()
}

/// The engine generates its own speed even on an overloaded or externally
/// driven shaft. Older servers only publish the measured shaft speed.
pub(crate) fn running_engines(dimension: &str) -> Vec<crate::fx::engine::EngineSource> {
    let mut sources = Vec::new();
    for v in vessels()
        .values()
        .filter(|v| v.snapshot.dimension == dimension)
    {
        let mut sample = |index: u16, rpm: f32| {
            let Some(b) = v.blocks.get(usize::from(index)) else {
                return;
            };
            if !crate::server::portable_engine::handles(&b.block_id)
                || !b.state.as_deref().is_some_and(|s| s.contains("lit=true"))
                || rpm == 0.
                || !rpm.is_finite()
            {
                return;
            }
            let at = to_world(
                v.render_position,
                v.render_orientation,
                v.snapshot.center_of_mass,
                b.local.map(|n| f64::from(n) + 0.5),
            );
            sources.push(crate::fx::engine::EngineSource {
                grid: v.snapshot.id,
                local: b.local,
                at,
                rpm,
                forward: quat_rotate(v.render_orientation, b.facing.unit()),
                up: quat_rotate(v.render_orientation, Facing::Up.unit()),
            });
        };
        if v.snapshot.engine_speeds.is_empty() {
            for drive in v.drives.iter() {
                sample(drive.index, drive.rpm);
            }
        } else {
            for &(index, rpm) in &v.snapshot.engine_speeds {
                sample(index, f32::from(rpm));
            }
        }
    }
    sources
}

/// Read once per hull. A grid replacement between pose sampling and model
/// submission must never attach items to a different block.
pub fn render_receivers(vessel: &RenderVessel) -> Option<Arc<ReceiverVisuals>> {
    let map = vessels();
    let current = map.get(&vessel.id)?;
    if !Arc::ptr_eq(&current.blocks, &vessel.blocks) {
        return None;
    }
    current.receivers.clone()
}

/// A newer block snapshot can arrive between collecting the vessel poses and
/// submitting models. Never index its cutting faces into a different grid.
pub(crate) fn render_cutters(
    vessel: &RenderVessel,
) -> Option<Arc<crate::render::borehead::Cutters>> {
    let map = vessels();
    let current = map.get(&vessel.id)?;
    if !Arc::ptr_eq(&current.blocks, &vessel.blocks) {
        return None;
    }
    current.cutters.clone()
}

static VESSELS: LazyLock<Mutex<HashMap<u64, ClientVessel>>> = LazyLock::new(Mutex::default);
static LOCAL_PASSENGER_VESSEL: AtomicU64 = AtomicU64::new(0);
static LOCAL_PILOT_VESSEL: AtomicU64 = AtomicU64::new(0);
static LOCAL_GRAB_VESSEL: AtomicU64 = AtomicU64::new(0);

fn vec_finite_safe(v: &[f64]) -> bool {
    v.iter().all(|x| x.is_finite() && x.abs() <= 30_000_000.0)
}

fn vessels() -> MutexGuard<'static, HashMap<u64, ClientVessel>> {
    VESSELS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn switch_pilot(id: u64) {
    if LOCAL_PILOT_VESSEL.swap(id, Ordering::Relaxed) != id {
        crate::reset_pilot_inputs();
    }
}

pub(crate) fn set_local_pilot_vessel(id: u64, player: Option<u128>) {
    if id == 0
        || vessels().get(&id).is_some_and(|v| {
            v.snapshot.pilot_uuid == player && helm_local_pos(&v.snapshot).is_some()
        })
    {
        switch_pilot(id);
    }
}

pub(crate) fn local_pilot_vessel_id() -> Option<u64> {
    let id = LOCAL_PILOT_VESSEL.load(Ordering::Relaxed);
    (id != 0).then_some(id)
}

pub fn local_riding() -> bool {
    local_pilot_vessel_id().is_some() || local_passenger_vessel_id().is_some()
}

pub fn local_passenger_vessel_id() -> Option<u64> {
    let id = LOCAL_PASSENGER_VESSEL.load(Ordering::Relaxed);
    (id != 0).then_some(id)
}

pub(crate) fn update_riders(id: u64, passengers: Vec<(u128, [i32; 3])>, player: Option<u128>) {
    let mut map = vessels();
    let Some(v) = map.get_mut(&id) else { return };
    if passengers.iter().any(|&(uuid, seat)| {
        Some(uuid) == v.snapshot.pilot_uuid
            || Some(seat) == v.snapshot.pilot_seat
            || seat_point(&v.snapshot, seat).is_none()
    }) {
        return;
    }
    v.local_passenger = passengers
        .iter()
        .find_map(|&(uuid, seat)| (Some(uuid) == player).then_some(seat));
    v.passengers = passengers;
    if v.local_passenger.is_some() {
        LOCAL_PASSENGER_VESSEL.store(id, Ordering::Relaxed);
    } else if local_passenger_vessel_id() == Some(id) {
        LOCAL_PASSENGER_VESSEL.store(0, Ordering::Relaxed);
    }
}

pub(crate) fn set_local_grab_vessel(id: u64) {
    LOCAL_GRAB_VESSEL.store(id, Ordering::Relaxed);
}

pub(crate) fn local_grab_vessel_id() -> Option<u64> {
    let id = LOCAL_GRAB_VESSEL.load(Ordering::Relaxed);
    (id != 0).then_some(id)
}

pub(crate) fn local_grab_info() -> Option<(u64, usize)> {
    let id = local_grab_vessel_id()?;
    let map = vessels();
    map.get(&id).map(|v| (id, v.blocks.len()))
}

pub(crate) fn set_name(id: u64, name: String) {
    if let Some(v) = vessels().get_mut(&id) {
        v.name = name.into();
    }
}

pub fn grabbed_orientation() -> Option<[f32; 4]> {
    let id = local_grab_vessel_id()?;
    let [w, x, y, z] = vessels().get(&id)?.render_orientation;
    Some([x, y, z, w].map(|v| v as f32))
}

pub(crate) fn set_drives(id: u64, sequence: u64, readings: Vec<crate::net::DriveReading>) {
    let mut map = vessels();
    if let Some(v) = map.get_mut(&id)
        && (sequence > v.drive_sequence || (sequence == 0 && v.drive_sequence == 0))
        && readings.iter().all(|r| {
            v.blocks
                .get(usize::from(r.index))
                .is_some_and(|block| r.gyro.is_none() || r.gyro_tilt(block).is_some())
        })
    {
        v.drive_sequence = sequence;
        v.drives = Arc::new(readings);
    }
}

pub(crate) fn set_receivers(id: u64, visuals: ReceiverVisuals) {
    let mut map = vessels();
    let Some(v) = map.get_mut(&id) else { return };
    let matches = v
        .blocks
        .iter()
        .filter(|b| {
            visuals
                .get(&b.local)
                .is_some_and(|visual| visual.matches(&b.block_id))
        })
        .count();
    if matches != visuals.len() || matches == 0 {
        return;
    }
    if let Some(old) = &mut v.receivers {
        Arc::make_mut(old).extend(visuals);
    } else {
        v.receivers = Some(Arc::new(visuals));
    }
}

/// The decoder validates strict address order. Rebuild once per moving vessel,
/// keeping the rest of its current snapshot, drives and interpolated pose intact.
pub(crate) fn apply_dock_motion(dimension: &str, steps: &[crate::net::DockMotion]) {
    let mut map = vessels();
    for batch in steps.chunk_by(|a, b| a.0.0 == b.0.0) {
        let ((id, _), _, _) = batch[0];
        if id == 0 {
            continue;
        }
        let Some(v) = map.get_mut(&id) else { continue };
        if v.snapshot.dimension != dimension {
            continue;
        }
        let mut changed = false;
        for (i, block) in v.snapshot.blocks.iter_mut().enumerate() {
            if block.block_id != aeronautics_physics::docking::CONNECTOR {
                continue;
            }
            let Ok(k) = batch.binary_search_by_key(&block.local, |&((_, pos), _, _)| pos) else {
                continue;
            };
            let shape = crate::net::dock_shape(block.facing, batch[k].2);
            if block.shape != shape {
                block.shape = shape;
                Arc::make_mut(&mut v.blocks)[i]
                    .shape
                    .clone_from(&block.shape);
                changed = true;
            }
        }
        if changed {
            v.hull = Arc::new(Hull::new(&v.snapshot));
        }
    }
}

pub(crate) fn apply_snapshot(mut snap: VesselSnapshot) {
    if !crate::net::cannons_match_blocks(&snap.cannon_visuals, &snap.blocks)
        || !vec_finite_safe(&snap.position)
        || !vec_finite_safe(&snap.velocity)
        || !snap.orientation.iter().all(|v| v.is_finite())
        || !snap.angular_velocity.iter().all(|v| v.is_finite())
    {
        return;
    }
    snap.orientation = quat_canonical(snap.orientation);
    if snap.grabbed_by.is_none() && LOCAL_GRAB_VESSEL.load(Ordering::Relaxed) == snap.id {
        LOCAL_GRAB_VESSEL.store(0, Ordering::Relaxed);
    }

    let mut map = vessels();
    if local_pilot_vessel_id() == Some(snap.id) {
        if helm_local_pos(&snap).is_none()
            || map
                .get(&snap.id)
                .is_none_or(|v| v.snapshot.pilot_uuid != snap.pilot_uuid)
        {
            switch_pilot(0);
        } else if map
            .get(&snap.id)
            .is_some_and(|v| v.snapshot.pilot_seat != snap.pilot_seat)
        {
            crate::reset_pilot_inputs();
        }
    }
    let unchanged_blocks = map
        .get(&snap.id)
        .filter(|old| old.snapshot.blocks == snap.blocks);
    let has_inductor = unchanged_blocks.map_or_else(
        || {
            snap.blocks
                .iter()
                .any(|b| b.block_id == crate::server::inductor::BLOCK)
        },
        |v| v.has_inductor,
    );
    let nozzles = unchanged_blocks.map_or_else(
        || crate::fx::plume::nozzles(&snap.blocks),
        |old| Arc::clone(&old.nozzles),
    );
    let hull = unchanged_blocks
        .map(|old| Arc::clone(&old.hull))
        .unwrap_or_else(|| Arc::new(Hull::new(&snap)));
    let blocks = unchanged_blocks
        .map(|old| Arc::clone(&old.blocks))
        .unwrap_or_else(|| Arc::new(snap.blocks.clone()));
    let (
        prev_position,
        prev_orientation,
        prev_propeller_angle,
        prev_wheel_visuals,
        render_position,
        render_orientation,
        render_propeller_angle,
        render_wheel_visuals,
        lerp_steps,
        supported_at,
        carry_from,
    ) = match map.get(&snap.id) {
        Some(old) => {
            let snap_far =
                v_len(v_sub(snap.position, old.render_position)) > TELEPORT_SNAP_DISTANCE;
            let supported = old.supported_at;
            let carry = old
                .carry_from
                .filter(|_| supported.is_some())
                .unwrap_or((old.snapshot.position, old.snapshot.orientation));
            if snap_far {
                (
                    snap.position,
                    snap.orientation,
                    snap.propeller_angle,
                    snap.wheel_visuals.clone(),
                    snap.position,
                    snap.orientation,
                    snap.propeller_angle,
                    snap.wheel_visuals.clone(),
                    0,
                    supported,
                    Some(carry),
                )
            } else {
                (
                    old.prev_position,
                    old.prev_orientation,
                    old.prev_propeller_angle,
                    old.prev_wheel_visuals.clone(),
                    old.render_position,
                    old.render_orientation,
                    old.render_propeller_angle,
                    old.render_wheel_visuals.clone(),
                    1,
                    supported,
                    Some(carry),
                )
            }
        }
        None => (
            snap.position,
            snap.orientation,
            snap.propeller_angle,
            snap.wheel_visuals.clone(),
            snap.position,
            snap.orientation,
            snap.propeller_angle,
            snap.wheel_visuals.clone(),
            0,
            None,
            None,
        ),
    };
    // Power and obstruction can replace the block state without replacing the cog.
    let cogs = map
        .get(&snap.id)
        .filter(|old| {
            crate::render::same_mounts(&old.snapshot.cannon_visuals, &snap.cannon_visuals)
                && snap.cannon_visuals.iter().all(|c| {
                    let i = usize::from(c.block_index);
                    old.blocks.get(i).map(|b| b.local) == blocks.get(i).map(|b| b.local)
                })
        })
        .map(|old| Arc::clone(&old.cogs))
        .unwrap_or_else(|| Arc::new(vec![Default::default(); snap.cannon_visuals.len()]));
    let target_position = snap.position;
    let target_orientation = snap.orientation;
    let target_propeller_angle = snap.propeller_angle;
    let target_wheel_visuals = snap.wheel_visuals.clone();
    // Name updates are separate. A new block or pilot snapshot keeps the current label.
    let name = map
        .get(&snap.id)
        .map(|v| Arc::clone(&v.name))
        .unwrap_or_default();
    let drive_sequence = map.get(&snap.id).map_or(0, |v| v.drive_sequence);
    let drives = unchanged_blocks
        .map(|v| Arc::clone(&v.drives))
        .unwrap_or_default();
    let cutters = unchanged_blocks.map_or_else(
        || crate::render::borehead::Cutters::new(&blocks).map(Arc::new),
        |v| v.cutters.clone(),
    );
    // Power and structural updates can replace or reorder the block list.
    let receivers = if !snap.receiver_visuals.is_empty() {
        Some(Arc::new(snap.receiver_visuals.clone()))
    } else {
        map.get(&snap.id).and_then(|old| {
            let previous = old.receivers.as_ref()?;
            if unchanged_blocks.is_some() {
                return Some(Arc::clone(previous));
            }
            let retained: ReceiverVisuals = blocks
                .iter()
                .filter_map(|b| {
                    let visual = previous.get(&b.local)?;
                    visual
                        .matches(&b.block_id)
                        .then(|| (b.local, visual.clone()))
                })
                .collect();
            (!retained.is_empty()).then(|| Arc::new(retained))
        })
    };
    let mut passengers = map
        .get(&snap.id)
        .map(|v| v.passengers.clone())
        .unwrap_or_default();
    passengers.retain(|&(uuid, seat)| {
        Some(uuid) != snap.pilot_uuid
            && Some(seat) != snap.pilot_seat
            && seat_point(&snap, seat).is_some()
    });
    let local_passenger = map
        .get(&snap.id)
        .and_then(|v| v.local_passenger)
        .filter(|seat| passengers.iter().any(|(_, p)| p == seat));
    if local_passenger.is_none() && local_passenger_vessel_id() == Some(snap.id) {
        LOCAL_PASSENGER_VESSEL.store(0, Ordering::Relaxed);
    }
    let rocket = map
        .get(&snap.id)
        .filter(|old| {
            old.snapshot.pilot_uuid == snap.pilot_uuid
                && old.snapshot.pilot_seat == snap.pilot_seat
                && old.snapshot.dimension == snap.dimension
        })
        .and_then(|v| v.rocket);
    map.insert(
        snap.id,
        ClientVessel {
            cabin: crate::cabin::local(&snap, [0; 3]).is_some(),
            rocket,
            passengers,
            local_passenger,
            has_inductor,
            nozzles,
            drive_sequence,
            drives,
            cogs,
            cutters,
            receivers,
            snapshot: snap,
            name,
            blocks,
            prev_position,
            prev_orientation,
            prev_propeller_angle,
            prev_wheel_visuals,
            render_position,
            render_orientation,
            render_propeller_angle,
            render_wheel_visuals,
            target_position,
            target_orientation,
            target_propeller_angle,
            target_wheel_visuals,
            lerp_steps,
            hull,
            carry_from,
            supported_at,
        },
    );
}

pub(crate) fn apply_pose_update(mut upd: VesselPoseUpdate) {
    if !vec_finite_safe(&upd.position)
        || !vec_finite_safe(&upd.velocity)
        || !upd.orientation.iter().all(|v| v.is_finite())
        || !upd.angular_velocity.iter().all(|v| v.is_finite())
    {
        return;
    }
    upd.orientation = quat_canonical(upd.orientation);
    if upd.grabbed_by.is_none() && LOCAL_GRAB_VESSEL.load(Ordering::Relaxed) == upd.id {
        LOCAL_GRAB_VESSEL.store(0, Ordering::Relaxed);
    }
    let mut map = vessels();
    let Some(v) = map.get_mut(&upd.id) else {
        return;
    };
    if v.supported_at.is_some() {
        v.carry_from
            .get_or_insert((v.snapshot.position, v.snapshot.orientation));
    } else {
        v.carry_from = Some((v.snapshot.position, v.snapshot.orientation));
    }
    v.snapshot.position = upd.position;
    v.snapshot.velocity = upd.velocity;
    v.snapshot.orientation = upd.orientation;
    v.snapshot.angular_velocity = upd.angular_velocity;
    v.snapshot.engine_rpm = upd.engine_rpm;
    v.snapshot.burner_heat = upd.burner_heat;
    v.snapshot.propeller_angle = upd.propeller_angle;
    v.snapshot.grabbed_by = upd.grabbed_by;
    v.snapshot.telemetry = upd.telemetry;
    v.snapshot.wheel_visuals = upd.wheel_visuals.clone();
    if crate::net::cannons_match_blocks(&upd.cannon_visuals, &v.blocks)
        && *v.snapshot.cannon_visuals != upd.cannon_visuals
    {
        if !crate::render::same_mounts(&v.snapshot.cannon_visuals, &upd.cannon_visuals) {
            v.cogs = Arc::new(vec![Default::default(); upd.cannon_visuals.len()]);
        }
        v.snapshot.cannon_visuals = upd.cannon_visuals.into();
    }

    v.target_position = upd.position;
    v.target_orientation = upd.orientation;
    v.target_propeller_angle = upd.propeller_angle;
    v.target_wheel_visuals = upd.wheel_visuals;
    if v_len(v_sub(v.target_position, v.render_position)) > TELEPORT_SNAP_DISTANCE {
        v.prev_position = v.target_position;
        v.prev_orientation = v.target_orientation;
        v.prev_propeller_angle = v.target_propeller_angle;
        v.prev_wheel_visuals = v.target_wheel_visuals.clone();
        v.render_position = v.target_position;
        v.render_orientation = v.target_orientation;
        v.render_propeller_angle = v.target_propeller_angle;
        v.render_wheel_visuals = v.target_wheel_visuals.clone();
        v.lerp_steps = 0;
    } else {
        v.lerp_steps = 1;
    }
}

/// Advances monotonic render interpolation once per client tick (`prev = render; render -> target`).
/// Keeping `prev` tick-locked prevents sawtooth backward-teleport flicker when resting or between packets.
pub fn client_tick() {
    let mut map = vessels();
    for v in map.values_mut() {
        for (cog, cannon) in Arc::make_mut(&mut v.cogs)
            .iter_mut()
            .zip(v.snapshot.cannon_visuals.iter())
        {
            let rpm = v
                .drives
                .binary_search_by_key(&cannon.block_index, |r| r.index)
                .map_or(0., |i| v.drives[i].rpm);
            cog.tick(cannon, rpm);
        }
        if let Some(cutters) = &mut v.cutters {
            Arc::make_mut(cutters).tick(&v.drives);
        }
        for r in Arc::make_mut(&mut v.drives) {
            r.angle =
                (r.angle + r.rpm * std::f32::consts::TAU / 1200.).rem_euclid(std::f32::consts::TAU);
        }
        v.prev_position = v.render_position;
        v.prev_orientation = v.render_orientation;
        v.prev_propeller_angle = v.render_propeller_angle;
        v.prev_wheel_visuals = v.render_wheel_visuals.clone();

        if v.lerp_steps == 0 {
            continue;
        }
        if v_len(v_sub(v.target_position, v.render_position)) > TELEPORT_SNAP_DISTANCE {
            v.prev_position = v.target_position;
            v.prev_orientation = v.target_orientation;
            v.prev_propeller_angle = v.target_propeller_angle;
            v.prev_wheel_visuals = v.target_wheel_visuals.clone();
            v.render_position = v.target_position;
            v.render_orientation = v.target_orientation;
            v.render_propeller_angle = v.target_propeller_angle;
            v.render_wheel_visuals = v.target_wheel_visuals.clone();
            v.lerp_steps = 0;
            continue;
        }
        let frac = 1.0 / f64::from(v.lerp_steps);
        let frac32 = frac as f32;
        v.render_position = [
            v.render_position[0] + (v.target_position[0] - v.render_position[0]) * frac,
            v.render_position[1] + (v.target_position[1] - v.render_position[1]) * frac,
            v.render_position[2] + (v.target_position[2] - v.render_position[2]) * frac,
        ];
        v.render_orientation = quat_slerp(v.render_orientation, v.target_orientation, frac);
        v.render_propeller_angle =
            lerp_angle(v.render_propeller_angle, v.target_propeller_angle, frac32);
        v.render_wheel_visuals =
            interpolate_wheels(&v.render_wheel_visuals, &v.target_wheel_visuals, frac32);
        v.lerp_steps -= 1;
    }
}

pub(crate) fn remove_vessel(id: u64) {
    if local_passenger_vessel_id() == Some(id) {
        LOCAL_PASSENGER_VESSEL.store(0, Ordering::Relaxed);
    }
    if LOCAL_PILOT_VESSEL.load(Ordering::Relaxed) == id {
        switch_pilot(0);
    }
    if LOCAL_GRAB_VESSEL.load(Ordering::Relaxed) == id {
        LOCAL_GRAB_VESSEL.store(0, Ordering::Relaxed);
    }
    vessels().remove(&id);
}

pub fn clear() {
    LOCAL_PASSENGER_VESSEL.store(0, Ordering::Relaxed);
    switch_pilot(0);
    LOCAL_GRAB_VESSEL.store(0, Ordering::Relaxed);
    vessels().clear();
}

pub fn has_vessels_in(dimension: &str) -> bool {
    vessels()
        .values()
        .any(|v| v.snapshot.dimension == dimension)
}

/// Avoid raycasting every hull every frame when no vessel carries this panel.
pub(crate) fn has_inductors_in(dimension: &str) -> bool {
    vessels()
        .values()
        .any(|v| v.has_inductor && v.snapshot.dimension == dimension)
}

/// Lightweight copies for the rope solver. Release the vessel registry before
/// any terrain queries and share the immutable collider with player movement.
pub(crate) struct MovingHull {
    pub hull: Arc<Hull>,
    pub com: Vec3,
    pub previous: (Vec3, Quat),
    pub current: (Vec3, Quat),
}

pub(crate) fn moving_hulls(dimension: &str) -> Vec<MovingHull> {
    let map = vessels();
    let mut hulls: Vec<_> = map
        .values()
        .filter(|v| v.snapshot.dimension == dimension)
        .collect();
    hulls.sort_unstable_by_key(|v| v.snapshot.id);
    hulls
        .into_iter()
        .map(|v| MovingHull {
            hull: Arc::clone(&v.hull),
            com: v.snapshot.center_of_mass,
            previous: (v.prev_position, v.prev_orientation),
            current: (v.render_position, v.render_orientation),
        })
        .collect()
}

/// Resolve a socket at the current tick without copying the hull, wheels or drives.
pub(crate) fn socket_position(dimension: &str, id: u64, local: Vec3) -> Option<Vec3> {
    let map = vessels();
    let v = map.get(&id).filter(|v| v.snapshot.dimension == dimension)?;
    let point = to_world(
        v.render_position,
        v.render_orientation,
        v.snapshot.center_of_mass,
        local,
    );
    point.iter().all(|n| n.is_finite()).then_some(point)
}

/// Copy only the instrument readings. The diagram shares the existing render geometry.
pub(crate) fn diagram_data(
    id: u64,
    dimension: &str,
    target: usize,
) -> Option<crate::ui::DiagramData> {
    let map = vessels();
    let v = map.get(&id)?;
    let snap = &v.snapshot;
    (snap.dimension == dimension).then(|| crate::ui::DiagramData {
        drive: v
            .drives
            .iter()
            .find(|r| usize::from(r.index) == target)
            .copied(),
        blocks: Arc::clone(&v.blocks),
        center: snap.center_of_mass,
        altitude: snap.position[1] + snap.center_of_mass[1],
        speed: v_len(snap.velocity),
        rpm: snap.engine_rpm,
    })
}

pub(crate) fn interpolated_pose(v: &ClientVessel, partial: f64) -> (Vec3, Quat) {
    let t = partial.clamp(0.0, 1.0);
    let pos = [
        v.prev_position[0] + (v.render_position[0] - v.prev_position[0]) * t,
        v.prev_position[1] + (v.render_position[1] - v.prev_position[1]) * t,
        v.prev_position[2] + (v.render_position[2] - v.prev_position[2]) * t,
    ];
    let ori = quat_slerp(v.prev_orientation, v.render_orientation, t);
    (pos, ori)
}

pub(crate) fn to_world(pos: Vec3, ori: Quat, com: Vec3, local: Vec3) -> Vec3 {
    let cm_world = v_add(pos, com);
    let rel = v_sub(local, com);
    v_add(cm_world, quat_rotate(ori, rel))
}

pub(crate) fn to_local(pos: Vec3, ori: Quat, com: Vec3, world: Vec3) -> Vec3 {
    let cm_world = v_add(pos, com);
    let rel = quat_rotate_inv(ori, v_sub(world, cm_world));
    v_add(rel, com)
}

fn helm_local_pos(snap: &VesselSnapshot) -> Option<Vec3> {
    snap.pilot_uuid?;
    seat_point(snap, snap.pilot_seat?)
}

fn seat_point(snap: &VesselSnapshot, pos: [i32; 3]) -> Option<Vec3> {
    if let Some(feet) = crate::cabin::local(snap, pos) {
        return Some(feet);
    }
    snap.blocks
        .iter()
        .find(|b| b.local == pos && crate::pilot_station(&b.block_id))?;
    Some([
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.56,
        f64::from(pos[2]) + 0.5,
    ])
}

/// Small mesh separation shared by the hull renderer and its attached camera.
pub fn render_origin(id: u64, position: Vec3) -> Vec3 {
    v_add(
        position,
        [
            ((id % 5) as f64 - 2.) * 0.00025,
            0.0014 + (id % 3) as f64 * 0.0002,
            (((id / 5) % 5) as f64 - 2.) * 0.00025,
        ],
    )
}

/// Create seats have a lower sitting pose than a standing helm station.
pub fn rider_on_create_seat(dimension: &str, player: u128) -> bool {
    vessels()
        .values()
        .filter(|v| v.snapshot.dimension == dimension)
        .any(|v| {
            let seat = if v.snapshot.pilot_uuid == Some(player) {
                v.snapshot.pilot_seat
            } else {
                v.passengers
                    .iter()
                    .find_map(|&(id, p)| (id == player).then_some(p))
            };
            seat.is_some_and(|p| {
                v.cabin
                    || v.snapshot.blocks.iter().any(|b| {
                        b.local == p
                            && b.block_id.starts_with("create:")
                            && aeronautics_physics::is_seat(&b.block_id)
                    })
            })
        })
}

/// Both pilot and passengers use the same interpolated rigid transform as
/// the rendered hull. The quaternion includes pitch and roll, in wxyz order.
pub fn rider_render_pose(dimension: &str, partial: f64, player: u128) -> Option<(Vec3, Quat)> {
    let map = vessels();
    map.values()
        .filter(|v| v.snapshot.dimension == dimension)
        .find_map(|v| {
            let seat = if v.snapshot.pilot_uuid == Some(player) {
                v.snapshot.pilot_seat?
            } else {
                v.passengers.iter().find(|(uuid, _)| *uuid == player)?.1
            };
            let point = rider_feet(v, seat)?;
            let (position, orientation) = interpolated_pose(v, partial);
            let feet = to_world(
                render_origin(v.snapshot.id, position),
                orientation,
                v.snapshot.center_of_mass,
                point,
            );
            vec_finite_safe(&feet).then_some((feet, orientation))
        })
}

fn local_seat(v: &ClientVessel) -> Option<[i32; 3]> {
    if local_pilot_vessel_id() == Some(v.snapshot.id) {
        v.snapshot.pilot_uuid?;
        v.snapshot.pilot_seat
    } else {
        v.local_passenger
    }
}

fn rider_feet(v: &ClientVessel, seat: [i32; 3]) -> Option<Vec3> {
    if let Some(feet) = crate::cabin::local(&v.snapshot, seat) {
        return Some(feet);
    }
    let snap = &v.snapshot;
    let block = snap.blocks.iter().find(|b| b.local == seat)?;
    crate::interact::rider_feet(seat, &block.block_id)
}

/// Position the eye on the very same frame used for the client preview ray.
pub(crate) fn local_rider_eye(frame: &[RenderVessel], height: f64) -> Option<Vec3> {
    let id = local_pilot_vessel_id().or_else(local_passenger_vessel_id)?;
    let pose = frame.iter().find(|v| v.id == id)?;
    let map = vessels();
    let v = map
        .get(&id)
        .filter(|v| Arc::ptr_eq(&pose.blocks, &v.blocks))?;
    let mut local = rider_feet(v, local_seat(v)?)?;
    local[1] += height;
    let eye = to_world(
        render_origin(id, pose.position),
        pose.orientation,
        pose.center_of_mass,
        local,
    );
    vec_finite_safe(&eye).then_some(eye)
}

/// Use the same frame and rotation about the centre of mass as the hull. The
/// collision pass intentionally keeps using the authoritative tick position.
pub fn pilot_render_position(dimension: &str, partial: f64) -> Option<Vec3> {
    let id = local_pilot_vessel_id().or_else(local_passenger_vessel_id)?;
    let map = vessels();
    let v = map.get(&id).filter(|v| v.snapshot.dimension == dimension)?;
    let local = rider_feet(v, local_seat(v)?)?;
    let (position, orientation) = interpolated_pose(v, partial);
    let seat = to_world(
        render_origin(id, position),
        orientation,
        v.snapshot.center_of_mass,
        local,
    );
    vec_finite_safe(&seat).then_some(seat)
}

pub(crate) fn near_station(dimension: &str, eye: Vec3, reach: f64) -> bool {
    vessels().values().any(|v| {
        let s = &v.snapshot;
        s.dimension == dimension
            && s.blocks.iter().any(|b| {
                (crate::pilot_station(&b.block_id)
                    || (b.block_id == mod_quantum_voyages::rocket::blueprint::HATCH
                        && (v.cabin
                            || s.blocks.iter().any(|b| {
                                b.block_id == mod_quantum_voyages::rocket::blueprint::SEAT
                            }))
                        && v.passengers.len() < 2
                        && s.pilot_uuid.is_some()
                        && s.velocity[1].abs() < 0.1))
                    && s.pilot_seat != Some(b.local)
                    && !v.passengers.iter().any(|(_, seat)| *seat == b.local)
                    && v_len(v_sub(
                        to_world(
                            s.position,
                            s.orientation,
                            s.center_of_mass,
                            b.local.map(|n| f64::from(n) + 0.5),
                        ),
                        eye,
                    )) <= reach
            })
    })
}

fn enclosed(v: &ClientVessel, dimension: &str) -> Option<u128> {
    let seat = v.snapshot.pilot_seat?;
    (v.snapshot.dimension == dimension
        && v.blocks
            .iter()
            .any(|b| b.local == seat && b.block_id == mod_quantum_voyages::rocket::COCKPIT))
    .then_some(v.snapshot.pilot_uuid)
    .flatten()
}

/// Render the fittings at the same interpolated pose as the surrounding shell.
pub(crate) fn draw_deck(dim: &str, event: &mut mod_api::RenderLevelStageEvent<'_>) {
    let Some(id) = local_pilot_vessel_id().or_else(local_passenger_vessel_id) else {
        return;
    };
    let (pos, ori, com, installed) = {
        let map = vessels();
        let Some(v) = map
            .get(&id)
            .filter(|v| v.cabin && v.snapshot.dimension == dim)
        else {
            return;
        };
        let (pos, ori) = interpolated_pose(v, event.view.partial_tick as f64);
        (
            render_origin(id, pos),
            ori,
            v.snapshot.center_of_mass,
            v.blocks
                .iter()
                .any(|b| b.block_id == mod_quantum_voyages::rocket::blueprint::SEAT),
        )
    };
    crate::cabin::draw(event, installed, |p| to_world(pos, ori, com, p));
}

/// Only the current crew sees the transition. Spectators on the ground
/// retain their chunks, weather and clouds, including on an integrated server.
pub fn terrain_fade(dimension: &str) -> f32 {
    use mod_quantum_voyages::rocket::{HOME, blueprint::ORBIT};
    let Some(id) = local_pilot_vessel_id().or_else(local_passenger_vessel_id) else {
        return 0.;
    };
    let map = vessels();
    let Some(v) = map.get(&id).filter(|v| v.snapshot.dimension == dimension) else {
        return 0.;
    };
    let Some(f) = v.rocket.and_then(|r| r.flight) else {
        return 0.;
    };
    match dimension {
        HOME => atmosphere(f.height),
        ORBIT => 1.,
        _ => 0.,
    }
}

pub(crate) fn atmosphere(height: f32) -> f32 {
    let t = ((height - 20.) / 40.).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

#[test]
fn ascent_departs_terrain_progressively_before_the_orbital_boundary() {
    assert_eq!(atmosphere(18.), 0.);
    assert_eq!(atmosphere(40.), 0.5);
    assert_eq!(atmosphere(60.), 1.);
    assert_eq!(atmosphere(144.), 1.);
}

pub(crate) fn rocket_camera(dimension: &str) -> Option<f32> {
    let id = local_pilot_vessel_id().or_else(local_passenger_vessel_id)?;
    let map = vessels();
    let v = map.get(&id)?;
    enclosed(v, dimension)?;
    let height = v
        .blocks
        .iter()
        .map(|b| i64::from(b.local[1]).abs())
        .max()
        .unwrap_or(0);
    Some((6. + height as f32 * if height > 8 { 1.28 } else { 1. }).clamp(7., 64.))
}

/// Keep both ends of a tall stage in frame after the collision-tested
/// camera has been placed. Bisect their actual sight angles, so a pilot
/// in the nose or near the base gets the same framing. Never move the eye
/// through a wall or change the pilot's aim.
pub(crate) fn rocket_pitch(dim: &str, eye: Vec3, partial: f64) -> Option<f32> {
    let id = local_pilot_vessel_id().or_else(local_passenger_vessel_id)?;
    let map = vessels();
    let v = map.get(&id)?;
    enclosed(v, dim)?;
    let (bottom, top) = v.blocks.iter().fold((0, 1), |(min, max), b| {
        (min.min(b.local[1]), max.max(b.local[1].saturating_add(1)))
    });
    if top.saturating_sub(bottom) < 9 {
        return None;
    }
    let (position, rotation) = interpolated_pose(v, partial);
    let elevation = |y| {
        let p = to_world(
            position,
            rotation,
            v.snapshot.center_of_mass,
            [0.5, f64::from(y), 0.5],
        );
        let [x, h, z] = v_sub(eye, p);
        h.atan2(x.hypot(z))
    };
    let angle = (elevation(top) + elevation(bottom)) * 0.5;
    angle.is_finite().then_some(angle.to_degrees() as f32)
}

pub(crate) fn enclosed_remote(host: &dyn mod_api::ClientHost, entity: u32) -> bool {
    let dim = host.dimension();
    let pilots: Vec<_> = vessels()
        .values()
        .filter(|v| !v.cabin)
        .filter_map(|v| enclosed(v, dim))
        .collect();
    pilots
        .into_iter()
        .any(|id| host.player(id).is_some_and(|p| p.entity().id() == entity))
}

pub(crate) fn set_rocket(id: u64, reading: crate::net::RocketReadout) {
    if let Some(v) = vessels().get_mut(&id)
        && v.snapshot.pilot_seat.is_some_and(|seat| {
            v.blocks
                .iter()
                .any(|b| b.local == seat && b.block_id == mod_quantum_voyages::rocket::COCKPIT)
        })
    {
        v.rocket = Some(reading);
    }
}

pub(crate) fn guided_rocket(id: u64) -> bool {
    rocket_readout(id).is_some_and(|r| r.guided && r.flight.is_none())
}

pub(crate) fn flight_blocks(id: u64) -> Option<Arc<Vec<RenderBlock>>> {
    vessels().get(&id).map(|v| Arc::clone(&v.blocks))
}

pub(crate) fn rocket_readout(id: u64) -> Option<crate::net::RocketReadout> {
    vessels().get(&id)?.rocket
}

pub(crate) fn flight(id: u64) -> Option<crate::net::FlightPanel> {
    rocket_readout(id)?.flight
}

pub(crate) struct Instruments {
    pub rocket: Option<crate::net::RocketReadout>,
    pub telemetry: StepTelemetry,
    pub heat: u8,
    pub engine_rpm: f32,
    pub drive: Option<crate::net::DriveReading>,
}

/// Prefer a driven propeller or wheel. Surface stalls even if a second network still runs.
pub(crate) fn instruments(id: u64, dimension: &str) -> Option<Instruments> {
    let map = vessels();
    let v = map.get(&id)?;
    let s = &v.snapshot;
    if s.dimension != dimension {
        return None;
    }
    let drive = v
        .drives
        .iter()
        .max_by_key(|r| {
            let block = &v.blocks[usize::from(r.index)].block_id;
            (
                r.stalled,
                crate::rotor_id(block) || block == "offroad:wheel_mount",
                r.rpm != 0.0,
            )
        })
        .copied();
    Some(Instruments {
        rocket: v.rocket,
        telemetry: s.telemetry,
        heat: s.burner_heat,
        engine_rpm: s.engine_rpm,
        drive,
    })
}

/// Keeps the local player riding cleanly on the helm seat when piloting or standing on a vessel deck.
pub fn local_player_pass(player: &mut LocalPlayer) -> bool {
    player_pass(None, player, &mut |motion, _| motion)
}

pub fn local_player_pass_in(
    dimension: &str,
    player: &mut LocalPlayer,
    allowed: &mut dyn FnMut(Vec3, [Vec3; 2]) -> Vec3,
) -> bool {
    player_pass(Some(dimension), player, allowed)
}

fn player_pass(
    dimension: Option<&str>,
    player: &mut LocalPlayer,
    allowed: &mut dyn FnMut(Vec3, [Vec3; 2]) -> Vec3,
) -> bool {
    if player.passenger {
        return false;
    }
    let mut map = vessels();
    if map.is_empty() {
        return false;
    }

    if let Some(pilot_id) = local_pilot_vessel_id().or_else(local_passenger_vessel_id)
        && let Some(v) = map.get(&pilot_id)
        && dimension.is_none_or(|dim| dim == v.snapshot.dimension)
        && let Some(seat) = local_seat(v)
        && let Some(local) = if v.cabin {
            rider_feet(v, seat)
        } else {
            seat_point(&v.snapshot, seat)
        }
    {
        let seat = to_world(
            v.snapshot.position,
            v.snapshot.orientation,
            v.snapshot.center_of_mass,
            local,
        );
        if vec_finite_safe(&seat) {
            player.position = seat;
            player.velocity = [0.0, 0.0, 0.0];
            player.on_ground = true;
            player.fall_distance = 0.0;
        }
        return true;
    }

    let mut body = EntityBody::new(player.position, player.width, player.height);
    body.motion = player.velocity;
    body.on_ground = player.on_ground;
    body.fall_distance = player.fall_distance;
    body.max_up_step = player.max_up_step;
    let mut changed = false;
    for vessel in map
        .values_mut()
        .filter(|v| dimension.is_none_or(|d| d == v.snapshot.dimension))
    {
        let snap = &vessel.snapshot;
        let previous = vessel
            .carry_from
            .take()
            .unwrap_or((snap.position, snap.orientation));
        let mut clip = |motion, bb: &create_kinetics::rules::collider_obb::Aabb| {
            allowed(motion, [bb.min, bb.max])
        };
        if let Some(foot) = vessel.supported_at.take() {
            changed |= vessel
                .hull
                .rescue(snap, previous, foot, &mut body, &mut clip);
        }
        let contact = entity_collision::collide(&vessel.hull, snap, previous, &mut body, &mut clip);
        if contact == Some(entity_collision::Contact::Support) {
            vessel.supported_at = Some(to_local(
                snap.position,
                snap.orientation,
                snap.center_of_mass,
                body.position,
            ));
        }
        changed |= entity_collision::collide_rotors(
            &vessel.hull,
            snap,
            |index, _| {
                vessel
                    .drives
                    .binary_search_by_key(&(index as u16), |r| r.index)
                    .map_or((snap.propeller_angle, 0., None), |i| {
                        let d = vessel.drives[i];
                        (d.angle, d.rpm, d.gyro.map(|axis| axis.map(f64::from)))
                    })
            },
            &mut body,
            &mut clip,
        );
        changed |= contact.is_some();
    }
    if vec_finite_safe(&body.position) && body.motion.iter().all(|v| v.is_finite()) {
        player.position = body.position;
        player.velocity = body.motion;
        player.on_ground = body.on_ground;
        player.fall_distance = body.fall_distance;
        changed
    } else {
        false
    }
}

#[cfg(test)]
pub(crate) static SOLID_TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::{RenderBlock, encode_role};
    use aeronautics_physics::{BlockRole, Facing, IDENTITY_QUAT, StepTelemetry};

    #[test]
    fn motion_updates_both_client_docks_without_replacing_the_ship() {
        use aeronautics_physics::{BlockCell, RigidContraption, docking::CONNECTOR};
        let _guard = SOLID_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        clear();
        let dim = "minecraft:overworld";
        let body = RigidContraption::from_blocks(
            11,
            [0., 64., 0.],
            vec![
                BlockCell::new([0; 3], CONNECTOR, Facing::West),
                BlockCell::new([2, 0, 0], CONNECTOR, Facing::East),
            ],
        );
        apply_snapshot(crate::net::snapshot_from(
            &body,
            dim,
            None,
            StepTelemetry::default(),
        ));
        let hits = |x| {
            moving_hulls(dim)[0]
                .hull
                .clip_knot([x, 2., 0.5], [x, -1., 0.5], 0.01, &mut Vec::new())
                .is_some()
        };
        let batch = [
            ((0, [0; 3]), 4, 5),
            ((11, [0; 3]), 4, 5),
            ((11, [2, 0, 0]), 8, 9),
        ];
        apply_dock_motion("minecraft:the_nether", &batch);
        assert!(!hits(-0.4) && !hits(3.9));
        apply_dock_motion(dim, &batch);
        assert!(hits(-0.4) && !hits(-0.6) && hits(3.9));
        apply_dock_motion(dim, &[((11, [0; 3]), 5, 4)]);
        assert!(!hits(-0.4) && hits(3.9));
        apply_dock_motion(dim, &[((11, [0; 3]), 1, 0)]);
        assert!(!hits(-0.1) && hits(0.1));
        clear();
    }

    #[test]
    fn only_an_occupied_rocket_cockpit_changes_the_camera_and_controls() {
        use aeronautics_physics::{BlockCell, RigidContraption};
        let _guard = SOLID_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        clear();
        let dim = "minecraft:overworld";
        let body = RigidContraption::from_blocks(
            12,
            [0., 64., 0.],
            vec![
                BlockCell::new([0; 3], mod_quantum_voyages::rocket::COCKPIT, Facing::North),
                BlockCell::new(
                    [0, -3, 0],
                    mod_quantum_voyages::rocket::ENGINE,
                    Facing::North,
                ),
                BlockCell::new([1, 0, 0], "create:red_seat", Facing::North),
            ],
        );
        let mut s = crate::net::snapshot_from(&body, dim, Some(6), StepTelemetry::default());
        s.pilot_seat = Some([0; 3]);
        apply_snapshot(s.clone());
        assert_eq!(rocket_camera(dim), None);
        set_local_pilot_vessel(12, Some(6));
        let reading = crate::net::RocketReadout {
            flight: None,
            remaining: 4000,
            capacity: 8000,
            guided: true,
        };
        set_rocket(12, reading);
        assert_eq!(rocket_camera(dim), Some(9.));
        assert_eq!(rocket_pitch(dim, [0.5, 66., -8.5], 1.), None);
        assert_eq!(rocket_camera("create_quantum:moon"), None);
        let mut tall = s.clone();
        let mut nose = tall.blocks[0].clone();
        nose.local = [1, 43, 0];
        nose.block_id = mod_quantum_voyages::rocket::blueprint::PANEL.into();
        tall.blocks.push(nose);
        apply_snapshot(tall);
        assert!(rocket_camera(dim).unwrap() > 55.);
        let aim = rocket_pitch(dim, [0.5, 66., -59.5], 1.).unwrap();
        // With the cockpit near the base the outside view should look up.
        assert!((-16.0..-14.0).contains(&aim), "{aim}");
        assert_eq!(
            rocket_pitch("create_quantum:moon", [0.5, 66., -59.5], 1.),
            None
        );
        assert!(guided_rocket(12));
        apply_snapshot(s.clone());
        assert_eq!(instruments(12, dim).unwrap().rocket, Some(reading));
        s.pilot_seat = Some([1, 0, 0]);
        apply_snapshot(s);
        set_rocket(12, reading);
        assert_eq!(instruments(12, dim).unwrap().rocket, None);
        assert_eq!(rocket_camera(dim), None);
        assert!(!guided_rocket(12));
        clear();
    }

    #[test]
    fn a_passenger_tracks_their_own_tilted_seat_and_detaches_on_landing() {
        use aeronautics_physics::{BlockCell, RigidContraption, quat_from_euler};
        let _guard = SOLID_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        clear();
        let dim = "minecraft:overworld";
        let mut body = RigidContraption::from_blocks(
            11,
            [10., 60., 1.],
            vec![
                BlockCell::new([0; 3], "create:red_seat", Facing::North),
                BlockCell::new([2, 0, 0], "create:blue_seat", Facing::North),
            ],
        );
        body.orientation = quat_from_euler(0.3, 0.6, -0.4);
        let mut s = crate::net::snapshot_from(&body, dim, Some(5), StepTelemetry::default());
        s.pilot_seat = Some([0; 3]);
        apply_snapshot(s.clone());
        update_riders(11, vec![(6, [0; 3])], Some(6));
        assert_eq!(local_passenger_vessel_id(), None);
        update_riders(11, vec![(6, [2, 0, 0])], Some(6));
        apply_snapshot(s);
        assert_eq!(local_pilot_vessel_id(), None);
        assert_eq!(local_passenger_vessel_id(), Some(11));
        let (feet, q) = rider_render_pose(dim, 0.5, 6).unwrap();
        assert_eq!(pilot_render_position(dim, 0.5), Some(feet));
        let frame = render_vessels(dim, 0.5);
        let eye = local_rider_eye(&frame, 1.62).unwrap();
        let expected = v_add(feet, quat_rotate(q, [0., 1.62, 0.]));
        assert!(v_len(v_sub(eye, expected)) < 1e-8);
        assert!(local_rider_eye(&[], 1.62).is_none());
        let (pilot, orientation) = rider_render_pose(dim, 0.5, 5).unwrap();
        assert_eq!(orientation, q);
        assert!(v_len(v_sub(v_sub(feet, pilot), quat_rotate(q, [2., 0., 0.]))) < 1e-8);
        assert!(rider_render_pose(dim, 0.5, 7).is_none());
        assert!(rider_on_create_seat(dim, 5));
        assert!(rider_on_create_seat(dim, 6));
        assert!(!rider_on_create_seat(dim, 7));
        remove_vessel(11);
        assert_eq!(local_passenger_vessel_id(), None);
        clear();
    }

    #[test]
    fn only_the_assigned_pilot_attaches_to_a_real_station() {
        use aeronautics_physics::{BlockCell, RigidContraption};
        let _guard = SOLID_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        clear();
        let dim = "minecraft:overworld";
        let body = RigidContraption::from_blocks(
            9,
            [10., 60., 1.],
            vec![
                BlockCell::new([0; 3], "minecraft:stone", Facing::North),
                BlockCell::new([0, 1, 0], "create:red_seat", Facing::North),
                BlockCell::new([2, 1, 0], "simulated:steering_wheel", Facing::North),
            ],
        );
        let mut s = crate::net::snapshot_from(&body, dim, None, StepTelemetry::default());
        apply_snapshot(s.clone());
        assert!(near_station(dim, [10.5, 61.5, 1.5], 4.5));
        assert!(!near_station("nether", [10.5, 61.5, 1.5], 4.5));
        assert!(!near_station(dim, [0.; 3], 4.5));
        s.pilot_uuid = Some(42);
        for invalid in [None, Some([0; 3]), Some([2, 1, 0]), Some([200; 3])] {
            s.pilot_seat = invalid;
            apply_snapshot(s.clone());
            set_local_pilot_vessel(9, Some(42));
            assert_eq!(local_pilot_vessel_id(), None);
        }
        {
            let (pos, y) = ([0, 1, 0], 1.56);
            s.pilot_seat = Some(pos);
            apply_snapshot(s.clone());
            assert!(!near_station(dim, [10.5, 61.5, 1.5], 4.5));
            set_local_pilot_vessel(9, Some(41));
            assert_eq!(local_pilot_vessel_id(), None);
            set_local_pilot_vessel(9, Some(42));
            assert_eq!(local_pilot_vessel_id(), Some(9));
            let mut player = LocalPlayer {
                position: [0.; 3],
                velocity: [1.; 3],
                width: 0.6,
                height: 1.8,
                max_up_step: 0.6,
                on_ground: false,
                fall_distance: 3.,
                passenger: false,
            };
            assert!(local_player_pass(&mut player));
            assert_eq!(player.position, [10.5 + f64::from(pos[0]), 60. + y, 1.5]);
            assert_eq!(player.velocity, [0.; 3]);
            assert!(pilot_render_position("elsewhere", 0.5).is_none());
            {
                let mut map = vessels();
                let v = map.get_mut(&9).unwrap();
                v.render_position[0] += 6.;
                v.render_orientation = [0., 0., 1., 0.];
            }
            let frame = &render_vessels(dim, 0.5)[0];
            let expected = to_world(
                render_origin(9, frame.position),
                frame.orientation,
                frame.center_of_mass,
                [
                    0.5,
                    1. + create_kinetics::rules::seat::MARKER_HEIGHT - 0.6,
                    0.5,
                ],
            );
            assert_eq!(pilot_render_position(dim, 0.5), Some(expected));
            assert_ne!(expected, player.position);
            let mut taken = s.clone();
            taken.pilot_uuid = Some(43);
            apply_snapshot(taken);
            assert_eq!(local_pilot_vessel_id(), None);
        }
        clear();
    }

    #[test]
    fn instruments_show_manual_rpm_and_prioritize_rotors_unless_a_network_stalls() {
        use crate::net::DriveReading;
        use aeronautics_physics::{BlockCell, RigidContraption};
        let _guard = SOLID_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        clear();
        let dim = "minecraft:overworld";
        let body = RigidContraption::from_blocks(
            10,
            [0.; 3],
            vec![
                BlockCell::new([0; 3], "aeronautics:wooden_propeller", Facing::South),
                BlockCell::new([0, 0, 1], "create:creative_motor", Facing::North),
            ],
        );
        let mut snap = crate::net::snapshot_from(&body, dim, None, StepTelemetry::default());
        snap.engine_rpm = 32.;
        snap.burner_heat = 8;
        apply_snapshot(snap);
        assert!(instruments(10, "minecraft:the_nether").is_none());
        let manual = instruments(10, dim).unwrap();
        assert_eq!(
            (manual.drive, manual.engine_rpm, manual.heat),
            (None, 32., 8)
        );
        let rotor = DriveReading {
            rpm: -64.,
            stress: 16.,
            capacity: 32.,
            ..Default::default()
        };
        let motor = DriveReading {
            index: 1,
            rpm: 64.,
            ..rotor
        };
        set_drives(10, 1, vec![rotor, motor]);
        assert_eq!(instruments(10, dim).unwrap().drive, Some(rotor));
        let stalled = DriveReading {
            stalled: true,
            rpm: 0.,
            stress: 48.,
            ..motor
        };
        set_drives(10, 2, vec![stalled, rotor]);
        assert_eq!(instruments(10, dim).unwrap().drive, Some(stalled));
        remove_vessel(10);
        assert!(instruments(10, dim).is_none());
    }

    #[test]
    fn borehead_rotation_uses_its_own_phase_for_render_and_selection() {
        use aeronautics_physics::aero::borehead::{BEARING, WHEEL};
        use aeronautics_physics::{BlockCell, RigidContraption};
        let _guard = SOLID_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        clear();
        let dim = "minecraft:overworld";
        let mut body = RigidContraption::from_blocks(
            8,
            [4., 65., 15.],
            vec![
                BlockCell::new([0; 3], BEARING, Facing::South),
                BlockCell::new([0, 0, 1], WHEEL, Facing::South),
                BlockCell::new([1, 0, 1], WHEEL, Facing::South),
                BlockCell::new([3, 0, 1], WHEEL, Facing::South),
                BlockCell::new([-1, 0, 0], "minecraft:chest", Facing::Up),
            ],
        );
        body.propeller_angle = 3.;
        body.rotor_angles.push(([0; 3], 0.2));
        body.orientation = aeronautics_physics::quat_from_euler(0.32, 0.17, -0.5);
        apply_snapshot(crate::net::snapshot_from(
            &body,
            dim,
            None,
            StepTelemetry::default(),
        ));
        assert!(rotor_transforms(&render_vessels(dim, 0.)[0], 0.).is_empty());
        let angle = std::f32::consts::FRAC_PI_2;
        let rpm = -40.;
        body.set_cutter_drives(vec![([0; 3], rpm, angle, false)]);
        set_drives(
            8,
            1,
            vec![crate::net::DriveReading {
                index: 0,
                angle,
                rpm,
                ..Default::default()
            }],
        );
        let vessel = &render_vessels(dim, 0.)[0];
        let transformed = rotor_transforms(vessel, 0.);
        assert_eq!(transformed, crate::interact::body_rotors(&body));
        assert_eq!(transformed.len(), 2);
        assert!(!transformed.contains_key(&3));
        let p = rotor_point(Some(transformed[&2]), [1.5, 0.5, 1.5]);
        assert!(v_len(v_sub(p, [0.5, 1.5, 1.5])) < 1e-6);
        let predicted = rotor_transforms(vessel, 0.5)[&2].2;
        assert!((predicted - angle + std::f32::consts::PI / 30.).abs() < 1e-6);
        let aim = |p| {
            crate::interact::raycast_vessel_blocks(
                &[(8, &body)],
                body.local_to_world(p),
                quat_rotate(body.orientation, [0., 0., -1.]),
                4.,
            )
        };
        assert!(aim([1.5, 0.5, 3.]).is_none());
        assert_eq!(aim([0.5, 1.5, 3.]).unwrap().local, [1, 0, 1]);
        assert_eq!(aim([3.5, 0.5, 3.]).unwrap().local, [3, 0, 1]);
        clear();
    }

    #[test]
    fn canvas_and_pick_ray_use_the_same_tilted_rotor_frame() {
        let tip = [2.5, 1.5, 0.5];
        let axis = [0.1, 0.99_f64.sqrt(), 0.];
        let (p, n, a) = rotor_transform(
            [0; 3],
            [0., 1., 0.],
            std::f32::consts::FRAC_PI_2,
            Some(axis),
        );
        let point = rotor_point(Some((p, n, a)), tip);
        assert!(v_len(v_sub(point, [0.6, 0.5 + axis[1], -1.5])) < 1e-6);
        assert!(v_len(v_sub(rotor_point(Some((p, n, -a)), point), tip)) < 1e-6);
        assert!(v_len(v_sub(rotor_look(Some((p, n, a)), axis), [0., 1., 0.])) < 1e-6);
    }

    #[test]
    fn only_lit_vessel_engines_follow_their_own_drive_and_dimension() {
        let _guard = SOLID_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        clear();
        let dim = "minecraft:overworld";
        let name = "simulated:black_portable_engine";
        let mut body = aeronautics_physics::RigidContraption::from_blocks(
            8,
            [2., 65., 8.],
            vec![
                aeronautics_physics::BlockCell::new([0; 3], name, Facing::East),
                aeronautics_physics::BlockCell::new([1, 0, 0], name, Facing::East),
            ],
        );
        body.orientation = aeronautics_physics::quat_from_euler(0.3, 1.2, -0.5);
        let mut snap = crate::net::snapshot_from(&body, dim, None, StepTelemetry::default());
        snap.blocks[0].state = Some(format!("{name}[facing=east,lit=false]"));
        snap.blocks[1].state = Some(format!("{name}[facing=east,lit=true]"));
        apply_snapshot(snap);
        set_drives(
            8,
            1,
            vec![
                crate::net::DriveReading {
                    rpm: 32.,
                    ..Default::default()
                },
                crate::net::DriveReading {
                    index: 1,
                    rpm: -64.,
                    ..Default::default()
                },
            ],
        );
        assert!(running_engines("minecraft:the_nether").is_empty());
        let engines = running_engines(dim);
        assert_eq!(engines.len(), 1);
        let crate::fx::engine::EngineSource {
            grid: id,
            local: pos,
            at,
            rpm,
            forward,
            up,
        } = engines[0];
        assert!(
            v_len(v_sub(
                v_add(at, forward),
                body.local_to_world([2.5, 0.5, 0.5])
            )) < 1e-6
        );
        assert!(v_len(v_sub(v_add(at, up), body.local_to_world([1.5, 1.5, 0.5]))) < 1e-6);
        assert_eq!((id, pos, rpm), (8, [1, 0, 0], -64.));
        assert!(v_len(v_sub(at, body.local_to_world([1.5, 0.5, 0.5]))) < 1e-6);
        set_engine_speeds(8, vec![(0, 0), (1, 32)]);
        set_drives(
            8,
            100,
            vec![crate::net::DriveReading {
                index: 1,
                rpm: 0.,
                stalled: true,
                ..Default::default()
            }],
        );
        assert_eq!(running_engines(dim)[0].rpm, 32.);
        set_engine_speeds(8, vec![(1, -64), (5, 32)]);
        assert_eq!(running_engines(dim)[0].rpm, 32.);
        set_engine_speeds(8, vec![(1, 0)]);
        assert!(running_engines(dim).is_empty());
        remove_vessel(8);
        assert!(running_engines(dim).is_empty());
    }

    #[test]
    fn received_stroke_advances_in_reverse_and_rejects_late_or_invalid_readings() {
        use crate::net::{DriveReading, ServerMsg};
        let _guard = SOLID_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        clear();
        let dim = "minecraft:overworld";
        let body = aeronautics_physics::RigidContraption::from_blocks(
            8,
            [0.0; 3],
            vec![aeronautics_physics::BlockCell::new(
                [0; 3],
                "create:mechanical_press",
                Facing::North,
            )],
        );
        let snap = crate::net::snapshot_from(&body, dim, None, StepTelemetry::default());
        apply_snapshot(snap.clone());
        let reading = DriveReading {
            rpm: -60.0,
            angle: 2.0,
            stroke: Some((120, 1)),
            ..Default::default()
        };
        let bytes = ServerMsg::Drives {
            vessel_id: 8,
            sequence: 2,
            readings: vec![reading],
        }
        .encode();
        assert!(ServerMsg::decode(&bytes[..bytes.len() - 1]).is_none());
        let Some(ServerMsg::Drives {
            vessel_id,
            sequence,
            readings,
        }) = ServerMsg::decode(&bytes)
        else {
            panic!()
        };
        set_drives(vessel_id, sequence, readings);
        client_tick();
        apply_snapshot(snap);
        set_drives(8, 1, vec![]);
        set_drives(
            8,
            3,
            vec![DriveReading {
                index: 1,
                ..reading
            }],
        );
        let r = render_vessels(dim, 0.5)[0].drives[0];
        assert!((r.rotation(0.5) - (2.0 - 0.15 * std::f32::consts::PI)).abs() < 0.0001);
        assert!(r.press_offset(0.0) > 0.0);
        remove_vessel(8);
        set_drives(8, 4, vec![reading]);
        assert!(render_vessels(dim, 1.0).is_empty());
    }

    #[test]
    fn vessel_label_follows_snapshot_updates_and_clears_on_removal() {
        let _guard = SOLID_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        clear();
        let dim = "minecraft:overworld";
        let body = aeronautics_physics::RigidContraption::from_blocks(
            7,
            [0.0; 3],
            vec![aeronautics_physics::BlockCell::new(
                [0; 3],
                "simulated:white_nameplate",
                Facing::North,
            )],
        );
        let mut snap = crate::net::snapshot_from(&body, dim, None, StepTelemetry::default());
        apply_snapshot(snap.clone());
        set_name(7, "Angkasa".into());
        snap.position[0] = 3.0;
        snap.pilot_uuid = Some(42);
        apply_snapshot(snap.clone());
        assert_eq!(&*render_vessels(dim, 0.5)[0].name, "Angkasa");
        set_name(7, String::new());
        assert!(render_vessels(dim, 1.0)[0].name.is_empty());
        set_name(7, "Past".into());
        remove_vessel(7);
        set_name(7, "Late".into());
        apply_snapshot(snap);
        assert!(render_vessels(dim, 1.0)[0].name.is_empty());
        clear();
    }

    #[test]
    fn standing_on_vessel_deck_carries_player_with_vessel() {
        let _guard = SOLID_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        clear();
        let snap1 = VesselSnapshot {
            id: 1,
            dimension: "minecraft:overworld".into(),
            position: [0.0, 70.0, 0.0],
            velocity: [1.0, 0.5, 0.0],
            orientation: IDENTITY_QUAT,
            angular_velocity: [0.0; 3],
            center_of_mass: [0.5, 0.5, 0.5],
            engine_rpm: 64.0,
            burner_heat: 8,
            pilot_uuid: None,
            pilot_seat: None,
            grabbed_by: None,
            propeller_angle: 0.0,
            cannon_visuals: Default::default(),
            receiver_visuals: Default::default(),
            engine_speeds: Vec::new(),
            wheel_visuals: Vec::new(),
            telemetry: StepTelemetry::default(),
            blocks: vec![RenderBlock {
                inductor_interval: None,
                inductor_signal: None,
                state: None,
                local: [0, 0, 0],
                block_id: "minecraft:oak_planks".into(),
                role_code: encode_role(BlockRole::Hull),
                facing: Facing::North,
                rgb: 0xAA_AAAA,
                tire: None,
                shape: None,
            }],
        };
        apply_snapshot(snap1.clone());

        let mut snap2 = snap1;
        snap2.position = [0.5, 70.25, 0.0];
        apply_snapshot(snap2.clone());

        let mut player = LocalPlayer {
            position: [0.5, 71.2, 0.5],
            velocity: [0.0, -0.2, 0.0],
            width: 0.6,
            height: 1.8,
            max_up_step: 0.6,
            on_ground: false,
            fall_distance: 2.0,
            passenger: false,
        };
        assert!(local_player_pass(&mut player));
        assert!(player.on_ground);
        assert_eq!(player.fall_distance, 0.0);
        assert!((player.position[0] - 1.0).abs() < 1e-6);
        // Create separates resting shapes by 1e-4 block.
        assert!((player.position[1] - 71.25).abs() < 0.0002);
        // A LAN client can receive two server ticks before its next movement tick.
        for x in [0.7, 0.9] {
            snap2.position[0] = x;
            apply_snapshot(snap2.clone());
        }
        player.velocity[1] = -0.08;
        assert!(local_player_pass(&mut player));
        assert!(
            (player.position[0] - 1.4).abs() < 1e-6,
            "lost deck motion: {:?}",
            player.position
        );
        // At 40 blocks/s a single-block deck moves past its entire previous footprint.
        snap2.position[0] += 2.;
        apply_snapshot(snap2);
        player.velocity[1] = -0.08;
        assert!(local_player_pass(&mut player));
        assert!((player.position[0] - 3.4).abs() < 1e-6);
        clear();
    }

    #[test]
    fn pose_update_preserves_blocks_arc_and_rejects_non_finite() {
        let _guard = SOLID_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        clear();
        let snap = VesselSnapshot {
            id: 5,
            dimension: "minecraft:overworld".into(),
            position: [1.0, 64.0, 2.0],
            velocity: [0.0; 3],
            orientation: IDENTITY_QUAT,
            angular_velocity: [0.0; 3],
            center_of_mass: [0.5, 0.5, 0.5],
            engine_rpm: 0.0,
            burner_heat: 0,
            pilot_uuid: None,
            pilot_seat: None,
            grabbed_by: None,
            propeller_angle: 0.0,
            cannon_visuals: Default::default(),
            receiver_visuals: Default::default(),
            engine_speeds: Vec::new(),
            wheel_visuals: Vec::new(),
            telemetry: StepTelemetry::default(),
            blocks: vec![RenderBlock {
                inductor_interval: None,
                inductor_signal: None,
                state: None,
                local: [0, 0, 0],
                block_id: "minecraft:oak_planks".into(),
                role_code: encode_role(BlockRole::Hull),
                facing: Facing::North,
                rgb: 0xAA_AAAA,
                tire: None,
                shape: None,
            }],
        };
        apply_snapshot(snap);
        let first_ptr = Arc::as_ptr(&render_vessels("minecraft:overworld", 1.0)[0].blocks);

        apply_pose_update(VesselPoseUpdate {
            id: 5,
            position: [3.0, 66.0, 4.0],
            velocity: [1.0, 0.5, 0.0],
            orientation: IDENTITY_QUAT,
            angular_velocity: [0.0; 3],
            engine_rpm: 48.0,
            burner_heat: 10,
            propeller_angle: 1.25,
            grabbed_by: Some(42),
            cannon_visuals: Default::default(),
            wheel_visuals: Vec::new(),
            telemetry: StepTelemetry {
                altitude: 66.5,
                speed_mps: 1.1,
                ..StepTelemetry::default()
            },
        });
        client_tick();
        let rendered = render_vessels("minecraft:overworld", 1.0);
        assert_eq!(rendered.len(), 1);
        assert_eq!(rendered[0].position, [3.0, 66.0, 4.0]);
        assert_eq!(Arc::as_ptr(&rendered[0].blocks), first_ptr);

        // Non-finite updates must be ignored cleanly so NaN never reaches LocalPlayer.
        apply_pose_update(VesselPoseUpdate {
            id: 5,
            position: [f64::NAN, 66.0, 4.0],
            velocity: [0.0; 3],
            orientation: IDENTITY_QUAT,
            angular_velocity: [0.0; 3],
            engine_rpm: 0.0,
            burner_heat: 0,
            propeller_angle: 0.0,
            grabbed_by: None,
            cannon_visuals: Default::default(),
            wheel_visuals: Vec::new(),
            telemetry: StepTelemetry::default(),
        });
        client_tick();
        assert_eq!(
            render_vessels("minecraft:overworld", 1.0)[0].position,
            [3.0, 66.0, 4.0]
        );
        clear();
    }

    #[test]
    fn resting_vessel_never_jumps_backward_when_updates_stop() {
        let _guard = SOLID_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        clear();
        let make_snap = |x: f64| VesselSnapshot {
            id: 9,
            dimension: "minecraft:overworld".into(),
            position: [x, 64.0, 0.0],
            velocity: [0.0; 3],
            orientation: IDENTITY_QUAT,
            angular_velocity: [0.0; 3],
            center_of_mass: [0.5, 0.5, 0.5],
            engine_rpm: 0.0,
            burner_heat: 0,
            pilot_uuid: None,
            pilot_seat: None,
            grabbed_by: None,
            propeller_angle: 0.0,
            cannon_visuals: Default::default(),
            receiver_visuals: Default::default(),
            engine_speeds: Vec::new(),
            wheel_visuals: Vec::new(),
            telemetry: StepTelemetry::default(),
            blocks: vec![RenderBlock {
                inductor_interval: None,
                inductor_signal: None,
                state: None,
                local: [0, 0, 0],
                block_id: "minecraft:oak_planks".into(),
                role_code: encode_role(BlockRole::Hull),
                facing: Facing::North,
                rgb: 0xAA_AAAA,
                tire: None,
                shape: None,
            }],
        };
        apply_snapshot(make_snap(0.0));
        apply_pose_update(VesselPoseUpdate {
            id: 9,
            position: [1.0, 64.0, 0.0],
            velocity: [0.0; 3],
            orientation: IDENTITY_QUAT,
            angular_velocity: [0.0; 3],
            engine_rpm: 0.0,
            burner_heat: 0,
            propeller_angle: 0.0,
            grabbed_by: None,
            cannon_visuals: Default::default(),
            wheel_visuals: Vec::new(),
            telemetry: StepTelemetry::default(),
        });
        client_tick();
        let mid = render_vessels("minecraft:overworld", 0.5)[0].position[0];
        assert!((mid - 0.5).abs() < 1e-6);

        // Next tick with NO network packet (e.g., server resting sleep): must lock cleanly at 1.0.
        client_tick();
        let at_0 = render_vessels("minecraft:overworld", 0.0)[0].position[0];
        let at_1 = render_vessels("minecraft:overworld", 1.0)[0].position[0];
        assert!((at_0 - 1.0).abs() < 1e-6);
        assert!((at_1 - 1.0).abs() < 1e-6);
        clear();
    }

    #[test]
    fn multiple_packets_in_one_tick_never_jump_backward() {
        let _guard = SOLID_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        clear();
        let mut snap = VesselSnapshot {
            id: 11,
            dimension: "minecraft:overworld".into(),
            position: [0.0, 64.0, 0.0],
            velocity: [1.0, 0.0, 0.0],
            orientation: IDENTITY_QUAT,
            angular_velocity: [0.0; 3],
            center_of_mass: [0.5, 0.5, 0.5],
            engine_rpm: 0.0,
            burner_heat: 0,
            pilot_uuid: None,
            pilot_seat: None,
            grabbed_by: None,
            propeller_angle: 0.0,
            cannon_visuals: Default::default(),
            receiver_visuals: Default::default(),
            engine_speeds: Vec::new(),
            wheel_visuals: Vec::new(),
            telemetry: StepTelemetry::default(),
            blocks: Vec::new(),
        };
        apply_snapshot(snap.clone());
        for x in [0.4, 0.9] {
            snap.position[0] = x;
            apply_pose_update(VesselPoseUpdate {
                id: 11,
                position: snap.position,
                velocity: [1.0, 0.0, 0.0],
                orientation: IDENTITY_QUAT,
                angular_velocity: [0.0; 3],
                engine_rpm: 0.0,
                burner_heat: 0,
                propeller_angle: 0.0,
                grabbed_by: None,
                cannon_visuals: Default::default(),
                wheel_visuals: Vec::new(),
                telemetry: StepTelemetry::default(),
            });
            // Before client_tick(), mid-tick arrival must never regress partial=1.0 back toward 0.4.
            assert_eq!(
                render_vessels("minecraft:overworld", 1.0)[0].position[0],
                0.0
            );
        }
        client_tick();
        assert!((render_vessels("minecraft:overworld", 1.0)[0].position[0] - 0.9).abs() < 1e-6);
        clear();
    }
}
