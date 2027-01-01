//! Authoritative 20 TPS server simulation, assembly/disassembly, interactions, and `/aero` commands.

pub(crate) mod analog;
pub(crate) mod auger;
pub(crate) mod aviate;
pub(crate) mod ballast;
mod borehead;
pub(crate) mod burner;
pub(crate) mod cannon;
pub(crate) mod dock;
mod dye;
pub(crate) mod gearshift;
mod gimbal;
pub(crate) mod gust;
mod honey;
pub(crate) mod inductor;
pub(crate) mod items;
pub(crate) mod magnet;
mod merging;
pub(crate) mod nameplate;
mod navigation;
pub(crate) mod optics;
mod pilot;
mod plunger;
pub(crate) mod portable_engine;
pub(crate) mod receiver;
mod rope;
mod sails;
pub(crate) mod sensors;
mod smart;
mod spring;
pub(crate) mod steam_vent;
mod sublevel;
pub(crate) mod swivel;
mod tanks;
pub(crate) mod tires;
pub(crate) mod torsion;
pub(crate) mod typewriter;

use crate::transfer::{self, CargoBlock, Cell, Edit, error};
use create_kinetics::rules::{
    chassis,
    contraption::{State as CreateState, Transform},
    super_glue::{GlueBox, GlueSet, minimised},
};
use create_kinetics::{Axis, Dir};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use aeronautics_physics::math::{Quat, Vec3, v_add, v_len, v_scale, v_sub};
use aeronautics_physics::{
    BlockCell, Facing, GrabTarget, PilotInput, Pos, RigidContraption, StepTelemetry, TireKind,
    VesselDrive, WorldBlockSample, assembly::scan_connected, burner_state_for_heat,
};
use mod_api::{
    BlockMetadata, BlockState, BlockStateRecord, BlockUpdateFlags, Command as GameCommand,
    CommandInvocation, CommandSource, EquipmentSlot, Flow, Hand, HostBlockStates, HostTransaction,
    InteractionResult, ItemStack, PayloadBytes, PayloadId, PlayerRef, RightClickBlockEvent,
    RightClickItemEvent, ServerHost, SoundSource, Text,
};

use crate::net::{
    ACTION_BURNER_DOWN, ACTION_BURNER_UP, ACTION_DISASSEMBLE, ACTION_GLUE_RESIZE,
    ACTION_INTERACT_VESSEL, ACTION_STAFF_THROW, ACTION_TOGGLE_PILOT, ClientMsg, PAYLOAD_ID,
    PilotPacket, ServerMsg, VesselPoseUpdate, snapshot_from,
};

const USAGES: [(&str, u8); 5] = [
    ("aero", 0),
    ("aero assemble", 0),
    ("aero land", 0),
    ("aero pilot", 0),
    ("aero status", 0),
];
pub(crate) const MAX_BLOCKS: usize = 2048;

#[derive(Clone, Debug)]
struct VesselGrab {
    vessel_id: u64,
    /// `None` is the creative staff. A block index identifies a Simulated handle.
    handle_index: Option<usize>,
    grab_local: Vec3,
    hold_dist: f64,
}

#[derive(Clone, Serialize, Deserialize)]
struct ActiveVessel {
    dimension: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    name: String,
    body: RigidContraption,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bearing: Option<swivel::Mount>,
    #[serde(skip)]
    bearing_drive: Option<aeronautics_physics::SwivelDrive>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    boreheads: std::collections::BTreeMap<usize, borehead::Drive>,
    cargo: Vec<CargoBlock>,
    // Earlier vessels kept absolute tank controller positions in cargo.
    #[serde(default)]
    local_tanks: bool,
    glue: Vec<[Pos; 2]>,
    #[serde(default)]
    super_glue: Vec<[Pos; 2]>,
    // Derived from the owning pair on load, never a cargo block.
    #[serde(skip)]
    merge_end: Option<crate::spring::Anchor>,
    #[serde(skip)]
    telemetry: StepTelemetry,
    #[serde(skip)]
    pilot: Option<u128>,
    #[serde(skip)]
    pilot_seat: Option<Pos>,
    #[serde(skip)]
    last_input: PilotInput,
    #[serde(skip)]
    input_lifetime: u8,
    #[serde(skip)]
    hull: Option<Arc<crate::entity_collision::Hull>>,
    #[serde(skip)]
    pending_impulse: Vec3,
    #[serde(skip)]
    pending_ang_impulse: Vec3,
    #[serde(skip)]
    recoil: cannon::Recoil,
    #[serde(skip)]
    last_broadcast_pos: Vec3,
    #[serde(skip)]
    last_broadcast_ori: Quat,
    #[serde(skip)]
    last_broadcast_prop: f32,
    #[serde(skip)]
    last_broadcast_tick: u64,
    #[serde(skip)]
    last_broadcast_grab: Option<u128>,
}

/// Output is always port 1. The receiving block determines the input port.
pub(crate) fn hose_ports(id: &str) -> (bool, Option<u8>) {
    use aviate::hose::Kind;
    match aviate::hose::kind(id) {
        Some(Kind::Hook) => (true, Some(0)),
        Some(Kind::Radiator) => (true, None),
        Some(Kind::Engine) => (false, Some(7)),
        None => (false, None),
    }
}

fn hose_visuals(blocks: &[BlockCell], cargo: &[CargoBlock]) -> Vec<(u16, u16)> {
    use aviate::hose::link;
    use mod_api::Tag;

    // Decode each relevant cargo record once. Iterate outputs in hull order
    // so an input and output on the same hook remain independent.
    let mut inputs = HashMap::new();
    let mut outputs = Vec::new();
    for (index, (block, cargo)) in blocks.iter().zip(cargo).take(MAX_BLOCKS).enumerate() {
        let (output, input) = hose_ports(&block.id);
        if !output && input.is_none() {
            continue;
        }
        let Ok(Some(data)) = cargo.data() else {
            continue;
        };
        let pos = block.local;
        if output && let Some(target) = link(&data, pos, 1) {
            outputs.push((index as u16, pos, target));
        }
        if let Some(port) = input
            && (port != 7
                || matches!(
                    data.get(&"EngineManifold".into()),
                    Some(Tag::Byte(1) | Tag::Int(1))
                ))
            && let Some((source, 1)) = link(&data, pos, port)
        {
            inputs.insert((pos, port), (index as u16, source));
        }
    }
    outputs
        .into_iter()
        .filter_map(|(index, pos, target)| {
            let &(peer, source) = inputs.get(&target)?;
            (source == pos).then_some((index, peer))
        })
        .collect()
}

impl ActiveVessel {
    // Collision resolves the walking entity. Only explicit controls drive a vessel.
    fn take_drive(&mut self, grab: Option<GrabTarget>) -> VesselDrive {
        let mut drive = VesselDrive {
            swivel: self.bearing_drive,
            input: if self.seated() {
                self.last_input
            } else {
                PilotInput::default()
            },
            grab,
            spring: Default::default(),
            impulse_linear: std::mem::take(&mut self.pending_impulse),
            impulse_angular: std::mem::take(&mut self.pending_ang_impulse),
        };
        self.recoil.apply(&self.body, &mut drive);
        drive
    }

    fn has_valid_cargo(&self) -> bool {
        let blocks = &self.body.blocks;
        if !(1..=MAX_BLOCKS).contains(&blocks.len()) || blocks.len() != self.cargo.len() {
            return false;
        }
        let mut positions = HashSet::with_capacity(blocks.len());
        blocks.iter().zip(&self.cargo).all(|(block, cargo)| {
            let name = cargo.state.split('[').next().unwrap_or_default();
            name == block.id && positions.insert(block.local)
        })
    }

    fn cannon_visuals(&self) -> Vec<crate::net::CannonVisual> {
        self.cargo
            .iter()
            .enumerate()
            .filter(|(index, _)| self.body.blocks[*index].id == cannon::BLOCK)
            .filter_map(|(index, cargo)| cannon::visual(index, cargo))
            .collect()
    }

    fn snapshot(&self, grabbed_by: Option<u128>) -> crate::net::VesselSnapshot {
        let mut snap = snapshot_from(&self.body, &self.dimension, self.pilot, self.telemetry);
        snap.pilot_seat = self.pilot_seat;
        snap.grabbed_by = grabbed_by;
        snap.cannon_visuals = self.cannon_visuals().into();
        snap.receiver_visuals = receiver::visuals(self);
        snap.hose_visuals = hose_visuals(&self.body.blocks, &self.cargo);
        snap.engine_speeds = self
            .body
            .blocks
            .iter()
            .enumerate()
            .filter_map(|(i, cell)| {
                if !portable_engine::handles(&cell.id) {
                    return None;
                }
                let rpm = cell.machine.as_ref()?.generated as i32;
                Some((i as u16, portable_engine::directed_rpm(rpm, cell.facing)))
            })
            .collect();
        for (block, cargo) in snap.blocks.iter_mut().zip(&self.cargo) {
            if cargo.state != block.block_id {
                block.state = Some(cargo.state.clone());
            }
            if block.block_id == inductor::BLOCK {
                block.inductor_signal = cargo
                    .data()
                    .ok()
                    .flatten()
                    .map(|data| inductor::output(&data));
            }
        }
        dock::append_heads(&mut snap, &self.body);
        if let Some(end) = self.merge_end {
            merging::append_visual(&mut snap, end);
        }
        if let Some(mount) = self.bearing {
            snap.blocks.push(mount.link());
        }
        snap
    }

    fn ensure_hull(&mut self, grabbed_by: Option<u128>) -> Arc<crate::entity_collision::Hull> {
        if let Some(h) = &self.hull {
            return Arc::clone(h);
        }
        let snap = self.snapshot(grabbed_by);
        let h = Arc::new(crate::entity_collision::Hull::new(&snap));
        self.hull = Some(Arc::clone(&h));
        h
    }

    fn pose_update(&self, grabbed_by: Option<u128>) -> VesselPoseUpdate {
        VesselPoseUpdate {
            id: self.body.id,
            position: self.body.position,
            velocity: self.body.velocity,
            orientation: self.body.orientation,
            angular_velocity: self.body.angular_velocity,
            engine_rpm: self.body.engine_rpm,
            burner_heat: self.body.burner_heat,
            propeller_angle: self.body.propeller_angle,
            grabbed_by,
            wheel_visuals: self.body.wheel_visuals.clone(),
            telemetry: self.telemetry,
            cannon_visuals: self.cannon_visuals(),
        }
    }

    fn pose_only_snapshot(&self, grabbed_by: Option<u128>) -> crate::net::VesselSnapshot {
        crate::net::VesselSnapshot {
            id: self.body.id,
            dimension: self.dimension.clone(),
            position: self.body.position,
            velocity: self.body.velocity,
            orientation: self.body.orientation,
            angular_velocity: self.body.angular_velocity,
            center_of_mass: self.body.mass.center_of_mass,
            engine_rpm: self.body.engine_rpm,
            burner_heat: self.body.burner_heat,
            pilot_uuid: self.pilot,
            pilot_seat: self.pilot_seat,
            grabbed_by,
            propeller_angle: self.body.propeller_angle,
            wheel_visuals: Vec::new(),
            telemetry: self.telemetry,
            blocks: Vec::new(),
            cannon_visuals: Default::default(),
            receiver_visuals: Default::default(),
            engine_speeds: Vec::new(),
            hose_visuals: Vec::new(),
        }
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
struct State {
    next_id: u64,
    vessels: HashMap<u64, ActiveVessel>,
    #[serde(skip)]
    pilots: HashMap<u128, u64>,
    #[serde(skip)]
    passengers: HashMap<u128, (u64, Pos)>,
    #[serde(skip)]
    viewers: HashMap<u128, (u64, usize)>,
    #[serde(skip)]
    receiver_editors: HashMap<u128, receiver::Editor>,
    #[serde(skip)]
    typewriters: HashMap<u128, typewriter::Session>,
    #[serde(skip)]
    typewriter_links: HashSet<typewriter::Link>,
    #[serde(skip)]
    typewriter_lamps: Vec<mod_api::BlockEntityRef>,
    #[serde(skip)]
    grabs: HashMap<u128, VesselGrab>,
    #[serde(with = "position_map")]
    mounted_tires: HashMap<(String, Pos), TireKind>,
    #[serde(with = "position_map")]
    burner_heat: HashMap<(String, Pos), u8>,
    #[serde(
        default,
        with = "position_map",
        skip_serializing_if = "HashMap::is_empty"
    )]
    blend_crystals: HashMap<(String, Pos), items::Crystal>,
    #[serde(
        default,
        with = "position_map",
        skip_serializing_if = "HashMap::is_empty"
    )]
    landed_names: HashMap<(String, Pos), String>,
    #[serde(
        default,
        deserialize_with = "spring::read_links",
        skip_serializing_if = "Vec::is_empty"
    )]
    springs: Vec<spring::Link>,
    #[serde(
        default,
        deserialize_with = "rope::read_links",
        skip_serializing_if = "Vec::is_empty"
    )]
    ropes: Vec<crate::rope::Link>,
    #[serde(
        default,
        deserialize_with = "plunger::read_pairs",
        skip_serializing_if = "Vec::is_empty"
    )]
    plungers: Vec<plunger::Pair>,
    #[serde(skip)]
    next_plunger: u64,
    #[serde(skip)]
    plunger_cooldown: HashMap<u128, i64>,
    #[serde(skip)]
    rope_start: HashMap<u128, crate::rope::Start>,
    #[serde(skip)]
    spring_start: HashMap<u128, spring::Start>,
    /// True after manual detachment until the cog comes to rest.
    #[serde(
        default,
        with = "position_map",
        skip_serializing_if = "HashMap::is_empty"
    )]
    bearings: HashMap<(String, Pos), bool>,
    // Index stationary bases and extension cells independently across chunk borders.
    #[serde(
        default,
        with = "position_map",
        skip_serializing_if = "HashMap::is_empty"
    )]
    docks: HashMap<(String, Pos), dock::Part>,
    #[serde(
        default,
        with = "position_map",
        skip_serializing_if = "HashMap::is_empty"
    )]
    dock_strokes: HashMap<(String, Pos), dock::Stroke>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    dock_locks: HashMap<String, aeronautics_physics::docking::Locks>,
    #[serde(skip)]
    dock_outputs: HashMap<(String, Pos), u8>,
    #[serde(skip)]
    dock_clamps: HashMap<String, dock::Clamps>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    dock_feet: HashMap<String, Vec<crate::net::DockFoot>>,
    #[serde(skip)]
    dock_foot_updates: HashMap<String, dock::Clamps>,
    #[serde(skip)]
    torsion_outputs: HashMap<(String, Pos), (Dir, u8)>,
    #[serde(skip)]
    engine_outputs: HashMap<(String, Pos), u8>,
    #[serde(skip)]
    merge_start: HashMap<u128, crate::spring::Anchor>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "merging::read_pairs"
    )]
    merging: Vec<merging::Pair>,
    #[serde(skip)]
    glue_first_corner: HashMap<u128, (String, Pos)>,
    #[serde(skip)]
    last_block_click: HashMap<u128, i64>,
    #[serde(skip)]
    last_auger_edit: HashMap<u128, i64>,
    #[serde(skip)]
    ground_augers: HashMap<mod_api::LevelRef, std::collections::BTreeMap<Pos, auger::ground::Tick>>,
    #[serde(skip)]
    ground_magnets: HashMap<mod_api::LevelRef, std::collections::BTreeMap<Pos, magnet::Reading>>,
    #[serde(skip)]
    smart: HashMap<u128, smart::Preview>,
    #[serde(skip)]
    smart_token: u64,
    #[serde(skip)]
    glue_release: HashMap<u128, u64>,
    glued_boxes: HashMap<String, Vec<[Pos; 2]>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    hose_returns: Vec<aviate::hose_returns::Pending>,
    #[serde(skip)]
    loaded: bool,
}

// JSON object keys cannot represent (dimension, block position).
mod position_map {
    use super::*;
    pub fn serialize<T: Serialize, S: serde::Serializer>(
        map: &HashMap<(String, Pos), T>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        s.collect_seq(map.iter())
    }
    pub fn deserialize<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
        d: D,
    ) -> Result<HashMap<(String, Pos), T>, D::Error> {
        Ok(Vec::<((String, Pos), T)>::deserialize(d)?
            .into_iter()
            .collect())
    }
}

fn save_path() -> mod_api::ConfigPath {
    mod_api::ConfigPath::new("vessels-v1.json").expect("static path")
}

pub(crate) fn load(host: &dyn ServerHost) {
    typewriter::reset();
    inductor::clear();
    receiver::clear();
    sensors::clear();
    optics::clear();
    gust::clear();
    burner::clear();
    items::clear();
    WORLD_RUNNING.store(true, Ordering::Relaxed);
    let result = match host.world_data_files().read(&save_path()) {
        Ok(bytes) => serde_json::from_slice::<State>(&bytes).map_err(|e| e.to_string()),
        Err(mod_api::ConfigFileError::NotFound) => Ok(State::default()),
        Err(err) => Err(err.to_string()),
    };
    let mut s = lock();
    *s = State::default();
    match result {
        Ok(mut saved)
            if saved.vessels.iter().all(|(id, v)| {
                *id != 0
                    && *id <= saved.next_id
                    && *id == v.body.id
                    && v.has_valid_cargo()
                    && crate::net::valid_name(&v.name)
            }) && saved
                .landed_names
                .values()
                .all(|name| crate::net::valid_name(name)) =>
        {
            for v in saved.vessels.values_mut() {
                if let Some(mount) = v.bearing {
                    saved
                        .bearings
                        .insert((v.dimension.clone(), mount.base), false);
                    v.bearing_drive = Some(mount.drive(0.0, false, None));
                }
                let restored = if v.local_tanks {
                    Ok(())
                } else {
                    tanks::capture(&v.body.blocks, &mut v.cargo, None)
                };
                v.local_tanks = true;
                if restored
                    .and_then(|()| sublevel::restore(host, &mut v.body, &mut v.cargo))
                    .is_err()
                {
                    log::error!(
                        "Aeronautics: invalid machine data in vessel {}, saves disabled",
                        v.body.id
                    );
                    return;
                }
                borehead::restore(v);
                v.body.ensure_caches();
            }
            merging::restore(&mut saved);
            dock::restore_clamps(&mut saved);
            spring::validate_save(&mut saved);
            rope::validate_save(&mut saved);
            plunger::validate_save(&mut saved);
            saved.loaded = true;
            *s = saved;
        }
        Ok(_) => log::error!("Aeronautics: inconsistent vessel or cargo records; saves disabled"),
        Err(err) => log::error!("Aeronautics: could not load vessel save: {err}; saves disabled"),
    }
}

fn persist(host: &dyn ServerHost, s: &State) -> Result<(), Text> {
    if !s.loaded {
        return Err(error("save"));
    }
    let bytes = serde_json::to_vec(s).map_err(|_| error("save"))?;
    host.world_data_files()
        .write(&save_path(), &bytes)
        .map_err(|e| {
            log::error!("Aeronautics vessel save: {e}");
            error("save")
        })
}

fn commit_transfer(
    host: &mut dyn ServerHost,
    next: &State,
    before: &GlueSet,
    after: &GlueSet,
) -> Result<(), Text> {
    if before == after {
        return persist(host, next);
    }
    mod_create::write_super_glue(host, after).map_err(|_| error("write"))?;
    if let Err(e) = persist(host, next) {
        mod_create::write_super_glue(host, before).map_err(|_| error("rollback"))?;
        return Err(e);
    }
    Ok(())
}

pub(crate) fn save(host: &dyn ServerHost) {
    let s = lock();
    if s.loaded {
        let _ = persist(host, &s);
    }
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);
static WORLD_RUNNING: AtomicBool = AtomicBool::new(true);

pub(crate) fn set_world_running(running: bool) {
    WORLD_RUNNING.store(running, Ordering::Relaxed);
}

fn lock() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn clear() {
    typewriter::reset();
    inductor::clear();
    receiver::clear();
    sensors::clear();
    optics::clear();
    gust::clear();
    burner::clear();
    items::clear();
    WORLD_RUNNING.store(true, Ordering::Relaxed);
    *lock() = State::default();
}

fn grabber_of(grabs: &HashMap<u128, VesselGrab>, vessel_id: u64) -> Option<u128> {
    grabs.iter().find_map(|(&uuid, g)| {
        (g.vessel_id == vessel_id && g.handle_index.is_none()).then_some(uuid)
    })
}

fn release_handle_grab(player_uuid: u128) {
    let mut s = lock();
    if s.grabs
        .get(&player_uuid)
        .is_some_and(|grab| grab.handle_index.is_some())
    {
        s.grabs.remove(&player_uuid);
    }
}

fn held_item_id(host: &dyn ServerHost, player: PlayerRef) -> String {
    host.living(player.entity())
        .and_then(|l| l.equipment(host, EquipmentSlot::MainHand))
        .map(|st| st.item().id(host))
        .unwrap_or_default()
}

fn release_grab(host: &mut dyn ServerHost, player_uuid: u128) -> Option<u64> {
    let grab = lock().grabs.remove(&player_uuid)?;
    send_to_player(host, player_uuid, &ServerMsg::SetLocalGrab(0));
    Some(grab.vessel_id)
}

/// A second use releases the held vessel, or places it back on the grid while sneaking.
/// Never keep a temporary STATE guard in an `if let` across the transfer or a host call.
fn finish_staff_grab(host: &mut dyn ServerHost, player_uuid: u128, sneaking: bool) -> bool {
    if !sneaking {
        return release_grab(host, player_uuid).is_some();
    }
    let Some(vid) = lock().grabs.get(&player_uuid).map(|g| g.vessel_id) else {
        return false;
    };
    // The transfer clears the grab only after the world edit and save both succeed.
    if let Err(err) = disassemble_vessel(host, vid, Some(player_uuid)) {
        tell_error(host, player_uuid, err);
    }
    true
}

pub(crate) fn player_logged_in(host: &mut dyn ServerHost, player_uuid: u128) {
    let snaps: Vec<_> = {
        let s = lock();
        s.vessels
            .values()
            .map(|v| {
                (
                    v.snapshot(grabber_of(&s.grabs, v.body.id)),
                    v.name.clone(),
                    sublevel::instruments(&v.body),
                    s.riders(v.body.id),
                )
            })
            .collect()
    };
    for (snap, name, drives, riders) in snaps {
        let vessel_id = snap.id;
        send_to_player(host, player_uuid, &ServerMsg::Snapshot(snap));
        send_to_player(host, player_uuid, &drives);
        send_to_player(host, player_uuid, &riders);
        if !name.is_empty() {
            send_to_player(
                host,
                player_uuid,
                &ServerMsg::VesselName { vessel_id, name },
            );
        }
    }
    dock::login(host, player_uuid);
    spring::login(host, player_uuid);
    rope::login(host, player_uuid);
    plunger::login(host, player_uuid);
}

pub(crate) fn player_logged_out(host: &mut dyn ServerHost, player_uuid: u128) {
    pilot::dismount_passenger(host, player_uuid, None);
    plunger::release(host, player_uuid);
    typewriter::disconnect(host, player_uuid, None);
    let updated = {
        let mut s = lock();
        s.glue_first_corner.remove(&player_uuid);
        s.spring_start.remove(&player_uuid);
        s.merge_start.remove(&player_uuid);
        s.rope_start.remove(&player_uuid);
        s.smart.remove(&player_uuid);
        s.glue_release.remove(&player_uuid);
        s.last_block_click.remove(&player_uuid);
        s.last_auger_edit.remove(&player_uuid);
        s.plunger_cooldown.remove(&player_uuid);
        s.viewers.remove(&player_uuid);
        s.receiver_editors.remove(&player_uuid);
        s.grabs.remove(&player_uuid);
        s.leave(player_uuid)
    };
    if let Some(snap) = updated {
        broadcast_msg(host, &ServerMsg::Snapshot(snap));
    }
}

fn player_dim(host: &dyn ServerHost, player: PlayerRef) -> String {
    player
        .dimension(host)
        .map_or_else(|| "minecraft:overworld".to_owned(), |id| id.to_string())
}

fn with_prop(
    host: &dyn ServerHost,
    state: BlockState,
    key: &str,
    value: &str,
) -> Option<BlockState> {
    host.block_states()
        .with(BlockStateRecord::from(&state), key, value)
        .ok()
        .map(Into::into)
}

fn tell(host: &mut dyn ServerHost, uuid: u128, msg: &str) {
    if let Some(player) = host.player(uuid) {
        let _ = player.tell(host, Text::literal(format!("[Create Aeronautics] {msg}")));
    }
}

// Old clients can keep reading the hull and instruments even if they do not
// understand a newer block entity's presentation data.
fn snapshot_extras(msg: &ServerMsg) -> impl Iterator<Item = Vec<u8>> {
    let mut extras = Vec::new();
    if let ServerMsg::Snapshot(s) = msg {
        if !s.receiver_visuals.is_empty() {
            extras.push(
                ServerMsg::ReceiverVisuals {
                    vessel_id: s.id,
                    visuals: s.receiver_visuals.clone(),
                }
                .encode(),
            );
        }
        if !s.hose_visuals.is_empty() {
            extras.push(
                ServerMsg::HoseVisuals {
                    vessel_id: s.id,
                    links: s.hose_visuals.clone(),
                }
                .encode(),
            );
        }
        if !s.engine_speeds.is_empty() {
            extras.push(
                ServerMsg::EngineSpeeds {
                    vessel_id: s.id,
                    speeds: s.engine_speeds.clone(),
                }
                .encode(),
            );
        }
    }
    extras.into_iter()
}

fn send_to_player(host: &mut dyn ServerHost, uuid: u128, msg: &ServerMsg) {
    if let Some(player) = host.player(uuid) {
        let channel = PayloadId(PAYLOAD_ID.to_owned());
        let _ = player.send_payload(host, &channel, PayloadBytes(msg.encode()));
        for bytes in snapshot_extras(msg) {
            let _ = player.send_payload(host, &channel, PayloadBytes(bytes));
        }
    }
}

fn parse_state_props(state_text: &str) -> (String, Facing, bool, String) {
    let mut parts = state_text.splitn(2, '[');
    let id = parts.next().unwrap_or("").to_owned();
    let mut facing = Facing::North;
    let mut powered = false;
    let mut variant = String::new();
    let mut ceiling: Option<bool> = None;
    let mut side = false;
    if let Some(props) = parts.next().and_then(|p| p.strip_suffix(']')) {
        for kv in props.split(',') {
            if let Some((k, v)) = kv.split_once('=') {
                if k == "facing"
                    && let Some(f) = Facing::from_name(v)
                {
                    facing = f;
                } else if k == "axis" {
                    facing = match v {
                        "x" => Facing::East,
                        "y" => Facing::Up,
                        _ => Facing::North,
                    };
                } else if k == "side" {
                    side = v == "true";
                } else if k == "ceiling" {
                    ceiling = Some(v == "true");
                } else if k == "powered" {
                    powered = v == "true";
                } else if k == "variant" {
                    variant = v.to_owned();
                }
            }
        }
    }
    if id.starts_with("create_aviate:") {
        let state = CreateState::parse(state_text);
        // The horizontal facing selects the leading edge. The pressure axis
        // is independent of property order. Tachyon uses positive lift up.
        if aeronautics_physics::is_sail(&id) {
            facing = match state.get("axis") {
                Some("x") => Facing::East,
                Some("z") => Facing::South,
                _ => Facing::Up,
            };
        } else if let Some(direction) = state.get("facing").and_then(Facing::from_name) {
            facing = direction;
        }
    }
    if id == "aeronautics:smart_propeller" {
        facing = if side {
            match (facing == Facing::East, ceiling == Some(true)) {
                (true, false) => Facing::East,
                (true, true) => Facing::West,
                (false, false) => Facing::South,
                (false, true) => Facing::North,
            }
        } else if ceiling == Some(true) {
            Facing::Down
        } else {
            Facing::Up
        };
    }
    (id, facing, powered, variant)
}

fn broadcast_msg(host: &mut dyn ServerHost, msg: &ServerMsg) {
    let extras = snapshot_extras(msg).collect::<Vec<_>>();
    let bytes = msg.encode();
    let channel = PayloadId(PAYLOAD_ID.to_owned());
    let players = host.players().server_players();
    for player in players {
        let _ = player.send_payload(host, &channel, PayloadBytes(bytes.clone()));
        for packet in &extras {
            let _ = player.send_payload(host, &channel, PayloadBytes(packet.clone()));
        }
    }
}

fn assembled(id: u64, count: usize) -> Text {
    Text::translate(
        "tachyon_aeronautics.pilot.assembled",
        vec![
            Text::literal(id.to_string()),
            Text::literal(count.to_string()),
        ],
    )
}

fn tell_error(host: &mut dyn ServerHost, uuid: u128, message: Text) {
    if let Some(player) = host.player(uuid) {
        let _ = player.tell(host, message);
    }
}

pub(crate) fn assemble_at(
    host: &mut dyn ServerHost,
    dimension: &str,
    origin: Pos,
    pilot_uuid: Option<u128>,
) -> Result<(u64, usize), Text> {
    assemble(host, dimension, origin, pilot_uuid, None)
}

fn scan_structure(
    host: &dyn ServerHost,
    level: mod_api::LevelRef,
    dimension: &str,
    origin: Pos,
    state: &State,
    create_glue: &GlueSet,
) -> Result<Vec<BlockCell>, Text> {
    let glue = state
        .glued_boxes
        .get(dimension)
        .map_or(&[][..], Vec::as_slice);
    let missing = std::cell::Cell::new(false);

    let read_block = |pos: Pos| -> Option<WorldBlockSample> {
        let Some(block_state) = level.block_state(host, pos) else {
            missing.set(true);
            return None;
        };
        let Some(text) = host.block_state_string(block_state) else {
            missing.set(true);
            return None;
        };
        let (block_id, facing, powered, variant) = parse_state_props(&text);
        if block_id.is_empty()
            || matches!(block_id.as_str(), swivel::BASE | swivel::LINK | dock::HEAD)
        {
            return None;
        }
        let key = (dimension.to_owned(), pos);
        // Older worlds kept the tire outside the block entity.
        let tire = (block_id == tires::BLOCK)
            .then(|| state.mounted_tires.get(&key).copied())
            .flatten();
        let grounded_burner = block_id == burner::BLOCK;
        // The source can change during the tick in which a ship is assembled.
        let heat = if grounded_burner {
            level.best_neighbor_signal(host, pos).map_or_else(
                || {
                    state.burner_heat.get(&key).copied().unwrap_or(if !powered {
                        0
                    } else if variant == "soulful" {
                        14
                    } else {
                        8
                    })
                },
                |signal| signal.clamp(0, 15) as u8,
            )
        } else if block_id == "create:blaze_burner" {
            8
        } else {
            0
        };
        Some(WorldBlockSample {
            id: block_id,
            facing,
            powered: if grounded_burner { heat > 0 } else { powered },
            heat,
            tire,
        })
    };

    let attached = |pos, face: Dir| {
        let Some(text) = level
            .block_state(host, pos)
            .and_then(|s| host.block_state_string(s))
        else {
            return false;
        };
        let id = text.split('[').next().unwrap_or_default();
        if crate::rope::holder(id) || receiver::is_receiver(id) {
            // The rear support travels with a receiver or rope holder in both directions.
            return CreateState::parse(&text).get("facing") == Some(face.opposite().name());
        }
        chassis::is_chassis(id) && chassis::is_sticky(&CreateState::parse(&text), face)
    };
    let attachments = spring::attachments(host, level, &state.springs, dimension);
    let connected = |a: Pos, b: Pos| {
        if attachments.contains(&(a, b)) {
            return true;
        }
        let dir =
            Dir::from_normal([0, 1, 2].map(|i| b[i] - a[i])).expect("six-neighbour traversal");
        honey::connected(glue, a, b)
            || create_glue.glued(a, dir)
            || attached(a, dir)
            || attached(b, dir.opposite())
            || sails::connected(host, level, a, b, dir)
            || auger::connected(host, level, a, b, dir)
    };
    let scanned = scan_connected(origin, MAX_BLOCKS, read_block, connected);
    if missing.get() {
        return Err(error("unloaded"));
    }
    scanned.map_err(|e| match e {
        aeronautics_physics::AssemblyError::Empty => error("empty"),
        aeronautics_physics::AssemblyError::TooLarge { .. } => error("limit"),
        aeronautics_physics::AssemblyError::BlockedByUnmovable { .. } => error("anchor"),
    })
}

fn ground_diagram(
    host: &mut dyn ServerHost,
    dimension: &str,
    origin: Pos,
) -> Result<ServerMsg, Text> {
    let level = host
        .level(dimension)
        .filter(|l| l.in_place(&*host))
        .ok_or_else(|| error("unloaded"))?;
    let create_glue = mod_create::read_super_glue(host).map_err(|_| error("save"))?;
    let s = lock();
    if !s.loaded {
        return Err(error("save"));
    }
    let cells = scan_structure(host, level, dimension, origin, &s, &create_glue)?;
    let positions: Vec<_> = cells
        .iter()
        .map(|c| [0, 1, 2].map(|i| origin[i] + c.local[i]))
        .collect();
    let zones = create_glue
        .boxes
        .iter()
        .filter(|zone| minimised(zone, &positions).is_some())
        .count();
    // Use the lift rules on a copy so an inspection never edits world glue.
    let honey_zones = s.glued_boxes.get(dimension).map_or(0, |parts| {
        honey::count(&honey::lift(&mut parts.clone(), &positions, origin))
    });
    drop(s);
    let mass = aeronautics_physics::compute_mass_properties(&cells);
    Ok(ServerMsg::OpenGroundDiagram(crate::net::GroundDiagram {
        dimension: dimension.to_owned(),
        origin,
        target_id: cells[0].id.clone(),
        mass_kg: mass.total_mass,
        center: mass.center_of_mass,
        glue_zones: (honey_zones + zones) as u32,
        blocks: cells.iter().map(crate::net::DiagramCell::from).collect(),
    }))
}

fn assemble(
    host: &mut dyn ServerHost,
    dimension: &str,
    origin: Pos,
    pilot_uuid: Option<u128>,
    bearing: Option<swivel::Mount>,
) -> Result<(u64, usize), Text> {
    let level = host
        .level(dimension)
        .filter(|l| l.in_place(&*host))
        .ok_or_else(|| error("unloaded"))?;
    let mut next = lock().clone();
    if !next.loaded {
        return Err(error("save"));
    }
    let id = next.next_id.checked_add(1).ok_or_else(|| error("save"))?;
    let create_glue = mod_create::read_super_glue(host).map_err(|_| error("save"))?;
    let cells = scan_structure(host, level, dimension, origin, &next, &create_glue)?;
    let mut contraption = RigidContraption::from_blocks(id, origin.map(f64::from), cells);
    if pilot_uuid.is_some_and(|uuid| next.passengers.contains_key(&uuid)) {
        return Err(error("occupied"));
    }
    if pilot_uuid.is_some()
        && !contraption
            .blocks
            .iter()
            .any(|b| b.local == [0; 3] && crate::pilot_station(&b.id))
    {
        return Err(error("seat"));
    }
    let air = host
        .block_state_id("minecraft:air")
        .ok_or_else(|| error("state"))?;
    let positions: Vec<Pos> = contraption
        .blocks
        .iter()
        .map(|c| [0, 1, 2].map(|i| origin[i] + c.local[i]))
        .collect();
    let mut edits = Vec::with_capacity(positions.len());
    let mut cargo = Vec::with_capacity(positions.len());
    let mut plates = Vec::new();
    let mut inductors = Vec::new();
    let mut receivers = Vec::new();
    let mut instruments = Vec::new();
    // A full collision cube need not conduct redstone (glass, for example).
    // Record conduction at comparator inputs and the back of a linked receiver.
    let conductor_positions: HashSet<Pos> = contraption
        .blocks
        .iter()
        .filter_map(|cell| {
            let side = match cell.id.as_str() {
                navigation::BLOCK if !matches!(cell.facing, Facing::Up | Facing::Down) => {
                    let [x, y, z] = cell.local;
                    return Some([x, y + 1, z]);
                }
                "minecraft:comparator" => 1,
                id if receiver::is_receiver(id) => -1,
                _ => return None,
            };
            let step = cell.facing.unit();
            Some([0, 1, 2].map(|i| cell.local[i] + side * step[i] as i32))
        })
        .collect();
    for (&pos, cell) in positions.iter().zip(&mut contraption.blocks) {
        if conductor_positions.contains(&cell.local) {
            cell.comparator_conductor = level.is_redstone_conductor(&*host, pos).unwrap_or(false);
        }
        let before = Cell::capture(host, level, pos)?;
        let boxes = level
            .block_shape(
                &*host,
                before.state,
                pos,
                mod_api::BlockShapeKind::Collision,
            )
            .ok_or_else(|| error("unloaded"))?;
        let shape: Vec<_> = boxes
            .iter()
            .filter(|b| (0..3).all(|i| b[i] < b[i + 3]))
            .map(|b| b.map(|v| v as f32))
            .collect();
        if shape != [[0., 0., 0., 1., 1., 1.]] {
            cell.shape = Some(shape);
        }
        if inductor::timed(&cell.id) {
            inductors.push((pos, before.state));
        } else if receiver::is_receiver(&cell.id) {
            receivers.push((pos, before.state));
        } else if sensors::handles(&cell.id) {
            instruments.push((pos, before.state));
        }
        let packed = before.pack(host)?;
        if cell.id == dock::BASE {
            cell.dock = Some(dock::lift(
                host,
                level,
                dimension,
                (pos, (id, cell.local)),
                &packed,
                &mut edits,
                &mut next,
            )?);
        }
        cargo.push(packed);
        edits.push(Edit {
            pos,
            before,
            after: Cell::empty(air),
        });
        next.mounted_tires.remove(&(dimension.to_owned(), pos));
        next.burner_heat.remove(&(dimension.to_owned(), pos));
        if crate::is_nameplate(&cell.id) {
            let key = (dimension.to_owned(), pos);
            if let Some(name) = next.landed_names.remove(&key) {
                plates.push((key, name));
            }
        }
    }
    if let Some(mount) = bearing {
        edits.push(mount.edit(host, level, true)?);
        next.bearings
            .insert((dimension.to_owned(), mount.base), false);
    }
    tanks::capture(&contraption.blocks, &mut cargo, Some(origin))?;
    sublevel::restore(host, &mut contraption, &mut cargo)?;
    // Ground power is local. It may come from a source left on the ground,
    // so it must not become a persistent pilot command for every burner.
    if contraption.blocks.iter().any(|b| b.id == burner::BLOCK) {
        contraption.burner_heat = 0;
    }
    contraption.refresh_structure();

    let count = contraption.blocks.len();
    let telemetry = StepTelemetry {
        altitude: contraption.position[1] + contraption.mass.center_of_mass[1],
        ..Default::default()
    };

    let mut remaining = create_glue.clone();
    let mut super_glue = Vec::new();
    remaining.boxes.retain(|zone| {
        if let Some(captured) = minimised(zone, &positions) {
            let local = captured.relative_to(origin);
            super_glue.push([local.min, local.max]);
            false
        } else {
            true
        }
    });
    let carried = next
        .glued_boxes
        .get_mut(dimension)
        .map(|parts| honey::lift(parts, &positions, origin))
        .unwrap_or_default();
    let previous = pilot_uuid.and_then(|uuid| next.leave(uuid));
    if let Some(uuid) = pilot_uuid {
        next.pilots.insert(uuid, id);
    }
    next.next_id = id;
    let seats: Vec<_> = positions
        .iter()
        .zip(&contraption.blocks)
        .filter(|(_, c)| create_kinetics::rules::seat::colour_of_block(&c.id).is_some())
        .map(|(&world, c)| (world, c.local))
        .collect();
    let init_pos = contraption.position;
    let init_ori = contraption.orientation;
    let mut vessel = ActiveVessel {
        dimension: dimension.to_owned(),
        // When combining two named builds, the first named plate reached from the seed wins.
        name: plates
            .first()
            .map(|(_, name)| name.clone())
            .unwrap_or_default(),
        body: contraption,
        bearing,
        bearing_drive: bearing.map(|mount| mount.drive(0.0, false, None)),
        boreheads: Default::default(),
        cargo,
        local_tanks: true,
        glue: carried,
        super_glue,
        merge_end: None,
        telemetry,
        pilot: pilot_uuid,
        pilot_seat: pilot_uuid.map(|_| [0; 3]),
        last_input: PilotInput::default(),
        input_lifetime: 0,
        hull: None,
        pending_impulse: [0.0; 3],
        pending_ang_impulse: [0.0; 3],
        recoil: Default::default(),
        last_broadcast_pos: init_pos,
        last_broadcast_ori: init_ori,
        last_broadcast_prop: 0.0,
        last_broadcast_tick: 0,
        last_broadcast_grab: None,
    };
    borehead::restore(&mut vessel);
    let snap = vessel.snapshot(None);
    vessel.hull = Some(Arc::new(crate::entity_collision::Hull::new(&snap)));
    let keyboards = typewriter::lifting(host, level, &next, dimension, &positions);
    let springs = spring::lift(&mut next, dimension, &positions, &vessel.body)?;
    let ropes = rope::lift(&mut next, dimension, &positions, &vessel.body);
    let plungers = plunger::lift(&mut next, dimension, &positions, &vessel.body);
    next.vessels.insert(id, vessel);
    auger::transfer_shapes(host, level, &mut edits)?;
    let _moving = gust::moving_blocks();
    if let Err(err) = transfer::apply(host, level, &edits, |host| {
        commit_transfer(host, &next, &create_glue, &remaining)
    }) {
        // Removing the plates also fired their block change hook. Restore their labels on rollback.
        lock().landed_names.extend(plates);
        typewriter::rolled_back(host, level, &keyboards);
        inductor::transferred(host, level, &inductors);
        receiver::transferred(host, level, &receivers);
        sensors::transferred(host, level, &instruments);
        return Err(err);
    }
    *lock() = next;
    for (uuid, _) in keyboards {
        typewriter::disconnect(host, uuid, None);
    }
    inductor::transferred(host, level, &inductors);
    receiver::transferred(host, level, &receivers);
    sensors::transferred(host, level, &instruments);
    if let Some(uuid) = pilot_uuid {
        release_grab(host, uuid);
    }
    if let Some(old) = previous {
        broadcast_msg(host, &ServerMsg::Snapshot(old));
    }
    broadcast_msg(host, &ServerMsg::Snapshot(snap));
    // Changing a marker before the transfer commits would eject a rider on rollback.
    for (world, local) in seats {
        if let Some(uuid) = mod_create::take_ground_seat(host, dimension, world)
            && pilot_uuid != Some(uuid)
            && let Err(reason) = pilot::board_passenger(host, uuid, id, local)
        {
            tell_error(host, uuid, reason);
        }
    }
    springs.send(host);
    ropes.send(host);
    plungers.send(host);
    if let Some((_, name)) = plates.into_iter().next() {
        broadcast_msg(
            host,
            &ServerMsg::VesselName {
                vessel_id: id,
                name,
            },
        );
    }
    if let Some(uuid) = pilot_uuid {
        send_to_player(host, uuid, &ServerMsg::SetLocalPilot(id));
    }
    Ok((id, count))
}

pub(crate) fn disassemble_vessel(
    host: &mut dyn ServerHost,
    vessel_id: u64,
    actor_uuid: Option<u128>,
) -> Result<usize, Text> {
    let mut next = lock().clone();
    let mut vessel = next
        .vessels
        .remove(&vessel_id)
        .ok_or_else(|| error("missing"))?;
    let merge_updates = merging::detach(&mut next, vessel_id);
    next.viewers.retain(|_, (id, _)| *id != vessel_id);
    let mut riders: HashMap<Pos, u128> = next
        .passengers
        .iter()
        .filter_map(|(&uuid, &(id, seat))| (id == vessel_id).then_some((seat, uuid)))
        .collect();
    if let Some((uuid, seat)) = vessel.pilot.zip(vessel.pilot_seat) {
        riders.insert(seat, uuid);
    }
    next.passengers.retain(|_, (id, _)| *id != vessel_id);
    if let Some(uuid) = vessel.pilot {
        next.pilots.remove(&uuid);
    }
    let grabbers: Vec<u128> = next
        .grabs
        .iter()
        .filter_map(|(&u, g)| (g.vessel_id == vessel_id).then_some(u))
        .collect();
    for u in &grabbers {
        next.grabs.remove(u);
    }
    let level = host
        .level(&vessel.dimension)
        .filter(|l| l.in_place(&*host))
        .ok_or_else(|| error("unloaded"))?;

    let count = vessel.cargo.len();
    let mut inductors = Vec::new();
    let mut receivers = Vec::new();
    let mut instruments = Vec::new();
    let mut edits = Vec::with_capacity(count + 1);
    let transform = if let Some(mount) = vessel.bearing {
        edits.push(mount.edit(host, level, false)?);
        next.bearings
            .insert((vessel.dimension.clone(), mount.base), true);
        mount.landing(vessel.body.orientation)
    } else {
        let steps = vessel
            .body
            .snap_disassembly()
            .first()
            .ok_or_else(|| error("empty"))?
            .2;
        Transform {
            offset: vessel.body.landing_anchor(steps),
            axis: Axis::Y,
            quarters: -steps,
        }
    };
    tanks::relocate(&vessel.body.blocks, &mut vessel.cargo, &transform)?;
    let mut landed_seats = Vec::new();
    for (cell, cargo) in vessel.body.blocks.iter().zip(&vessel.cargo) {
        let pos = transform.apply(cell.local);
        if let Some(&uuid) = riders.get(&cell.local)
            && create_kinetics::rules::seat::colour_of_block(&cell.id).is_some()
        {
            landed_seats.push((pos, uuid));
        }
        let before = Cell::capture(host, level, pos)?;
        if !host.block_state_string(before.state).is_some_and(|s| {
            matches!(
                s.as_str(),
                "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
            )
        }) {
            return Err(Text::translate(
                "tachyon_aeronautics.transfer.blocked",
                pos.iter().map(|v| Text::literal(v.to_string())).collect(),
            ));
        }
        let mut after = cargo.unpack(host, &transform)?;
        if inductor::timed(&cell.id) {
            inductors.push((pos, after.state));
        } else if receiver::is_receiver(&cell.id) {
            receivers.push((pos, after.state));
        } else if sensors::handles(&cell.id) {
            instruments.push((pos, after.state));
        }
        if cell.id == dock::BASE {
            dock::land(
                host,
                &vessel.dimension,
                (vessel_id, cell.local),
                pos,
                &mut after,
                cell.dock.unwrap_or_default(),
                &mut next,
            )?;
        }
        edits.push(Edit { pos, before, after });
        if crate::is_nameplate(&cell.id) && !vessel.name.is_empty() {
            next.landed_names
                .insert((vessel.dimension.clone(), pos), vessel.name.clone());
        }
        if cell.id == "aeronautics:adjustable_burner" {
            next.burner_heat
                .insert((vessel.dimension.clone(), pos), cell.heat);
        }
    }

    dock::release_vessel(&mut next, &vessel.dimension, vessel_id);
    let springs = spring::transfer(&mut next, vessel_id, None, &transform);
    let ropes = rope::transfer(&mut next, vessel_id, None, &transform);
    let plungers = plunger::transfer(&mut next, vessel_id, None, &transform);
    let zones = next
        .glued_boxes
        .entry(vessel.dimension.clone())
        .or_default();
    for [a, b] in vessel.glue {
        let zone = GlueBox::span(a, b).transformed(&transform);
        honey::add(zones, [zone.min, zone.max]);
    }
    let create_glue = mod_create::read_super_glue(host).map_err(|_| error("save"))?;
    let mut restored = create_glue.clone();
    for [a, b] in vessel.super_glue {
        restored.add(GlueBox::span(a, b).transformed(&transform));
    }
    auger::transfer_shapes(host, level, &mut edits)?;
    let _moving = gust::moving_blocks();
    transfer::apply(host, level, &edits, |host| {
        commit_transfer(host, &next, &create_glue, &restored)
    })?;
    *lock() = next;
    typewriter::landed(host, vessel_id);
    inductor::transferred(host, level, &inductors);
    receiver::transferred(host, level, &receivers);
    sensors::transferred(host, level, &instruments);

    for (pos, uuid) in landed_seats {
        if host
            .player(uuid)
            .is_some_and(|p| player_dim(host, p) == vessel.dimension)
        {
            mod_create::queue_ground_seat(&vessel.dimension, pos, uuid);
        }
    }
    if let Some(pilot) = vessel.pilot {
        send_to_player(host, pilot, &ServerMsg::SetLocalPilot(0));
    }
    for u in grabbers {
        send_to_player(host, u, &ServerMsg::SetLocalGrab(0));
    }
    springs.send(host);
    ropes.send(host);
    plungers.send(host);
    for msg in merge_updates {
        broadcast_msg(host, &msg);
    }
    broadcast_msg(host, &ServerMsg::Remove(vessel_id));
    if let Some(uuid) = actor_uuid {
        tell(
            host,
            uuid,
            &format!("Kendaraan didaratkan ({count} blok dipasang kembali)."),
        );
    }
    Ok(count)
}

fn player_main_slots(host: &dyn ServerHost, player: PlayerRef) -> Vec<(u8, String, u32)> {
    player
        .inventory_slots(host)
        .unwrap_or_default()
        .into_iter()
        .filter(|(slot, _)| *slot < 36)
        .map(|(slot, st)| (slot as u8, st.item().id(host), st.count()))
        .collect()
}

fn player_room_for_item(
    host: &dyn ServerHost,
    player: PlayerRef,
    item: &ItemStack,
    max_stack: u32,
) -> u32 {
    let slots = player.inventory_slots(host).unwrap_or_default();
    let mut used = [false; 36];
    let mut room = 0_u32;
    for (slot, st) in slots {
        if let Some(flag) = used.get_mut(slot as usize) {
            *flag = true;
            if st.is_stackable_with(item) {
                room = room.saturating_add(max_stack.saturating_sub(st.count()));
            }
        }
    }
    for occupied in used {
        if !occupied {
            room = room.saturating_add(max_stack);
        }
    }
    room
}

fn value_box_bounds(
    kind: u8,
    cell: &aeronautics_physics::BlockCell,
) -> Option<(i32, i32, i32, i32)> {
    match kind {
        kind if crate::interact::gas_kind(&cell.id) == Some(kind) => {
            let range = crate::interact::ground_range(kind)?;
            Some((
                cell.machine.as_ref()?.target.unwrap_or(*range.end()),
                *range.start(),
                *range.end(),
                crate::interact::ground_step(kind),
            ))
        }
        kind if crate::interact::gimbal_face(kind).is_some() && cell.id == gimbal::BLOCK => {
            let face = crate::interact::gimbal_face(kind)?;
            let axis = cell
                .machine
                .as_ref()?
                .get("axis")
                .and_then(create_kinetics::Axis::from_name)
                .unwrap_or(create_kinetics::Axis::X);
            let machine = cell.machine.as_ref()?;
            let current = if gimbal::uses_primary(axis, face) {
                machine.target.unwrap_or(45)
            } else {
                machine.modifier
            };
            Some((current.clamp(-90, 90), -90, 90, 1))
        }
        crate::interact::VALUE_RPM
            if matches!(
                cell.id.as_str(),
                "create:creative_motor" | "create:rotation_speed_controller"
            ) =>
        {
            Some((
                cell.machine.as_ref()?.target.unwrap_or(16).clamp(-256, 256),
                -256,
                256,
                1,
            ))
        }
        crate::interact::VALUE_TORSION if cell.id == torsion::BLOCK => {
            let saved = cell.machine.as_ref()?.target.unwrap_or_default();
            Some((
                create_kinetics::rules::value_box_blocks::spring_limit(saved),
                1,
                360,
                1,
            ))
        }
        crate::interact::VALUE_SIGNAL if cell.id == "create:analog_lever" => {
            Some((i32::from(cell.machine.as_ref()?.signal), 0, 15, 1))
        }
        crate::interact::VALUE_STEERING_LIMIT => {
            let cur = if cell.steering_limit_deg > 0.0 {
                cell.steering_limit_deg.round() as i32
            } else {
                45
            };
            Some((cur.clamp(15, 180), 15, 180, 15))
        }
        crate::interact::VALUE_WHEEL_STIFFNESS if cell.id == tires::BLOCK => {
            let (min, max) = aeronautics_physics::wheels::STRENGTH.into_inner();
            Some((aeronautics_physics::wheels::strength(cell), min, max, 1))
        }
        crate::interact::VALUE_THROTTLE_TRIM => {
            let cur = (cell.throttle_level * 100.0).round() as i32;
            Some((cur.clamp(-100, 100), -100, 100, 25))
        }
        crate::interact::VALUE_ALTITUDE_MIN => {
            let cur = if cell.altitude_min != 0.0 {
                cell.altitude_min.round() as i32
            } else {
                64
            };
            Some((cur.clamp(-64, 384), -64, 384, 8))
        }
        crate::interact::VALUE_ALTITUDE_MAX => {
            let cur = if cell.altitude_max != 0.0 {
                cell.altitude_max.round() as i32
            } else {
                256
            };
            Some((cur.clamp(-64, 384), -64, 384, 8))
        }
        crate::interact::VALUE_VELOCITY_MAX => {
            let cur = if cell.velocity_max > 0.0 {
                cell.velocity_max.round() as i32
            } else {
                30
            };
            Some((cur.clamp(2, 64), 2, 64, 2))
        }
        _ => None,
    }
}

fn altitude_sensor_thresholds(cell: &aeronautics_physics::BlockCell) -> (i32, i32) {
    let min_raw = if cell.altitude_min_set || cell.altitude_min != 0.0 {
        cell.altitude_min.round() as i32
    } else {
        64
    };
    let min_y = snap_altitude(min_raw, -64, 376);
    let max_raw = if cell.altitude_max_set || cell.altitude_max != 0.0 {
        cell.altitude_max.round() as i32
    } else {
        256
    };
    let max_y = snap_altitude(max_raw, min_y + 8, 384);
    (min_y, max_y)
}

/// The typewriter's per-key frequency pairs padded to one entry per key.
fn typewriter_frequencies_of(cell: &aeronautics_physics::BlockCell) -> Vec<[String; 2]> {
    let mut frequencies = vec![[String::new(), String::new()]; crate::net::TYPEWRITER_KEYS.len()];
    for (i, pair) in cell
        .typewriter_frequencies
        .iter()
        .take(frequencies.len())
        .enumerate()
    {
        frequencies[i] = pair.clone();
    }
    frequencies
}

/// The link-network level index of a dimension id (Create's link levels).
fn link_level_of(dimension: &str) -> u8 {
    match dimension {
        "minecraft:the_nether" => 1,
        "minecraft:the_end" => 2,
        _ => 0,
    }
}

fn snap_altitude(value: i32, min: i32, max: i32) -> i32 {
    let clamped = value.clamp(min, max);
    let offset = clamped - min;
    min + ((offset + 4) / 8) * 8
}

fn apply_ground_setting(
    host: &mut dyn ServerHost,
    player_uuid: u128,
    dim: &str,
    pos: Pos,
    kind: u8,
    value: i32,
) {
    if !crate::interact::ground_range(kind).is_some_and(|range| range.contains(&value)) {
        return;
    }
    let face = crate::interact::gimbal_face(kind);
    let Some(player) = host.player(player_uuid) else {
        return;
    };
    let held = held_item_id(&*host, player);
    let gas = matches!(
        kind,
        crate::interact::VALUE_STEAM | crate::interact::VALUE_HOT_AIR
    );
    if player.may_build(&*host) != Some(true)
        || player.is_secondary_use_active(&*host).unwrap_or(false)
        || !(held == "create:wrench" || (gas && held.is_empty()))
    {
        return;
    }
    if player
        .dimension(host)
        .is_none_or(|id| id.to_string() != dim)
    {
        return;
    }
    let Some(level) = host.level(dim).filter(|l| l.is_loaded(&*host, pos)) else {
        return;
    };
    let Some((eye, look)) = pilot::eye_and_look(&*host, player) else {
        return;
    };
    let reach = if player
        .game_mode(&*host)
        .is_some_and(|mode| mode as i32 == 1)
    {
        5.0
    } else {
        4.5
    };
    let nearest = std::array::from_fn(|i| {
        let min = f64::from(pos[i]);
        eye[i].clamp(min, min + 1.0)
    });
    if v_len(v_sub(nearest, eye)) > reach {
        return;
    }
    let Some(clip) = level.clip(
        &*host,
        eye,
        v_add(eye, v_scale(look, reach)),
        mod_api::ClipBlock::Collider,
        mod_api::ClipFluid::None,
    ) else {
        return;
    };
    if clip.world_border
        || clip.miss
        || clip.block != pos
        || face.is_some_and(|dir| optics::block_face_dir(clip.face) != Some(dir))
    {
        return;
    }
    let distance = v_len(v_sub(clip.location, eye));
    if !(0.0..=reach).contains(&distance) {
        return;
    }
    {
        let state = lock();
        let vessels: Vec<_> = state
            .vessels
            .values()
            .filter(|v| v.dimension == dim)
            .map(|v| (v.body.id, &v.body))
            .collect();
        if crate::interact::raycast_vessel_blocks(&vessels, eye, look, distance).is_some() {
            return;
        }
    }
    let Some(block) = level.block_state(&*host, pos) else {
        return;
    };
    let Some(text) = host.block_state_string(block) else {
        return;
    };
    let state = CreateState::parse(&text);
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let Some(mut data) = entity.data(&*host) else {
        return;
    };
    let changed = match face {
        Some(face) if state.name == gimbal::BLOCK => {
            let axis = state
                .get("axis")
                .and_then(Axis::from_name)
                .unwrap_or(Axis::X);
            gimbal::configure(&mut data, axis, face, value)
        }
        None if crate::interact::gas_kind(&state.name) == Some(kind)
            && crate::interact::gas_panel(kind, pos, clip.location) =>
        {
            burner::configure(kind, &mut data, value)
        }
        None if kind == crate::interact::VALUE_WHEEL_STIFFNESS
            && state.name == tires::BLOCK
            && tires::panel_hit(pos, parse_state_props(&text).1, clip.location) =>
        {
            tires::configure(&mut data, value)
        }
        _ => false,
    };
    if !changed || entity.replace_data(host, data.clone()) != Ok(true) {
        return;
    }
    host.block_entity_sync(pos);
    if state.name == gimbal::BLOCK {
        sensors::publish(host, level, pos, &data);
    }
    let _ = level.play_sound(
        host,
        "minecraft:block.lever.click",
        pos.map(|coord| f64::from(coord) + 0.5),
        SoundSource::Blocks,
        0.45,
        1.2,
    );
}

fn apply_block_setting(
    host: &mut dyn ServerHost,
    player_uuid: u128,
    vessel_id: u64,
    block_index: usize,
    kind: u8,
    value: i32,
) {
    let Some(player) = host.player(player_uuid) else {
        return;
    };
    let dim = player_dim(&*host, player);
    if kind == crate::interact::VALUE_WHEEL_STIFFNESS {
        return tires::set_onboard(host, player, &dim, vessel_id, block_index, value);
    }
    if matches!(
        kind,
        crate::interact::VALUE_STEAM | crate::interact::VALUE_HOT_AIR
    ) {
        return burner::set_onboard(host, player, &dim, vessel_id, block_index, kind, value);
    }
    let Some(eye) = player
        .entity()
        .position(&*host)
        .map(|p| [p[0], p[1] + 1.62, p[2]])
    else {
        return;
    };

    let mut snap_out = None;
    let mut world_pt = [0.0; 3];
    let mut feedback = None;
    {
        let mut s = lock();
        let grabber = grabber_of(&s.grabs, vessel_id);
        if let Some(v) = s.vessels.get_mut(&vessel_id)
            && v.dimension == dim
            && let Some(local) = v.body.blocks.get(block_index).map(|c| c.local)
        {
            let pt = v.body.local_to_world([
                f64::from(local[0]) + 0.5,
                f64::from(local[1]) + 0.5,
                f64::from(local[2]) + 0.5,
            ]);
            if v_len(v_sub(eye, pt)) > 10.0 {
                return;
            }
            let Some(cell) = v.body.blocks.get_mut(block_index) else {
                return;
            };
            match kind {
                kind if crate::interact::gimbal_face(kind).is_some()
                    && cell.id == gimbal::BLOCK =>
                {
                    let Some(face) = crate::interact::gimbal_face(kind) else {
                        return;
                    };
                    let Some(cargo) = v.cargo.get_mut(block_index) else {
                        return;
                    };
                    let Ok(Some(mut data)) = cargo.data() else {
                        return;
                    };
                    let axis = cell
                        .machine
                        .as_ref()
                        .and_then(|machine| machine.get("axis"))
                        .and_then(create_kinetics::Axis::from_name)
                        .unwrap_or(create_kinetics::Axis::X);
                    if !(-90..=90).contains(&value)
                        || !gimbal::configure(&mut data, axis, face, value)
                        || cargo.replace_data(&data).is_err()
                    {
                        return;
                    }
                    if sublevel::project(cell, cargo).is_err() {
                        return;
                    }
                }
                crate::interact::VALUE_RPM
                | crate::interact::VALUE_SIGNAL
                | crate::interact::VALUE_TORSION => {
                    let Some((_, min, max, _)) = value_box_bounds(kind, cell) else {
                        return;
                    };
                    if !(min..=max).contains(&value)
                        || sublevel::configure(cell, &mut v.cargo[block_index], value).is_err()
                    {
                        return;
                    }
                }
                crate::interact::VALUE_STEERING_LIMIT => {
                    let vdeg = value.clamp(15, 180);
                    cell.steering_limit_deg = vdeg as f32;
                    feedback = Some(format!("Sudut kemudi kapal #{vessel_id}: {vdeg}°."));
                }
                crate::interact::VALUE_THROTTLE_TRIM => {
                    let pct = value.clamp(-100, 100);
                    cell.throttle_level = pct as f32 / 100.0;
                    feedback = Some(format!("Trim throttle kapal #{vessel_id}: {pct:+}%."));
                }
                crate::interact::VALUE_ALTITUDE_MIN => {
                    let min_y = snap_altitude(value, -64, 376);
                    cell.altitude_min = min_y as f32;
                    cell.altitude_min_set = true;
                    if (cell.altitude_max_set || cell.altitude_max != 0.0)
                        && cell.altitude_max < (min_y + 8) as f32
                    {
                        cell.altitude_max = ((min_y + 8).min(384)) as f32;
                    } else if !cell.altitude_max_set && cell.altitude_max == 0.0 {
                        cell.altitude_max = 256.0_f32.max((min_y + 8) as f32);
                    }
                    feedback = Some(format!(
                        "Batas bawah sensor ketinggian kapal #{vessel_id}: Y={min_y}."
                    ));
                }
                crate::interact::VALUE_ALTITUDE_MAX => {
                    let floor = if cell.altitude_min_set || cell.altitude_min != 0.0 {
                        snap_altitude(cell.altitude_min.round() as i32, -64, 376)
                    } else {
                        64
                    };
                    let max_y = snap_altitude(value, floor + 8, 384);
                    cell.altitude_max = max_y as f32;
                    cell.altitude_max_set = true;
                    feedback = Some(format!(
                        "Batas atas sensor ketinggian kapal #{vessel_id}: Y={max_y}."
                    ));
                }
                crate::interact::VALUE_VELOCITY_MAX => {
                    let vmax = value.clamp(2, 64);
                    cell.velocity_max = vmax as f32;
                    feedback = Some(format!(
                        "Skala maks sensor kecepatan kapal #{vessel_id}: {vmax} blok/d."
                    ));
                }
                _ => return,
            }
            world_pt = pt;
            v.body.refresh_structure();
            snap_out = Some(v.snapshot(grabber));
        }
    }
    if let Some(snap) = snap_out {
        save(host);
        if let Some(level) = host.level(&dim) {
            let _ = level.play_sound(
                host,
                "minecraft:block.lever.click",
                world_pt,
                SoundSource::Blocks,
                0.7,
                1.1,
            );
        }
        broadcast_msg(host, &ServerMsg::Snapshot(snap));
        if let Some(msg) = feedback {
            tell(host, player_uuid, &msg);
        }
    }
}

fn typewriter_transition(
    cell: &mut aeronautics_physics::BlockCell,
    key: u8,
    pressed: bool,
) -> Option<&'static str> {
    if cell.typewriter_pressed.contains(&key) == pressed {
        return None;
    }
    if pressed {
        cell.typewriter_pressed.push(key);
        Some("simulated:block.linked_typewriter.tap")
    } else {
        cell.typewriter_pressed.retain(|k| *k != key);
        Some("simulated:block.linked_typewriter.untap")
    }
}

/// Called inside the player inventory transaction. A competing viewer or a
/// machine may have changed this slot since the menu was drawn.
fn commit_cargo(
    host: &dyn ServerHost,
    state: &mut State,
    player: u128,
    target: (u64, usize),
    mut cargo: CargoBlock,
) -> Result<(), ()> {
    if state.viewers.get(&player) != Some(&target) {
        return Err(());
    }
    let (id, index) = target;
    let current = state
        .vessels
        .get_mut(&id)
        .and_then(|v| v.cargo.get_mut(index))
        .ok_or(())?;
    if current.revision != cargo.revision {
        return Err(());
    }
    cargo.revision += 1;
    let old = std::mem::replace(current, cargo);
    if persist(host, state).is_err() {
        state.vessels.get_mut(&id).unwrap().cargo[index] = old;
        return Err(());
    }
    Ok(())
}

fn handle_cargo_click(
    host: &mut dyn ServerHost,
    player_uuid: u128,
    vessel_id: u64,
    block_index: usize,
    revision: u64,
    from_player: bool,
    slot: u8,
    half: bool,
) {
    let Some(player) = host.player(player_uuid) else {
        return;
    };
    let dim = player_dim(&*host, player);
    let Some(eye) = player
        .entity()
        .position(&*host)
        .map(|p| [p[0], p[1] + 1.62, p[2]])
    else {
        return;
    };

    let (id, mut cargo) = {
        let s = lock();
        if s.viewers.get(&player_uuid) != Some(&(vessel_id, block_index)) {
            return;
        }
        let Some(v) = s.vessels.get(&vessel_id) else {
            return;
        };
        if v.dimension != dim {
            return;
        }
        let Some(cell) = v.body.blocks.get(block_index) else {
            return;
        };
        let Some(cargo_block) = v.cargo.get(block_index) else {
            return;
        };
        if cargo_block.revision != revision {
            return;
        }
        if !transfer::is_container_block(&cell.id) {
            return;
        }
        let pt = v.body.local_to_world([
            f64::from(cell.local[0]) + 0.5,
            f64::from(cell.local[1]) + 0.5,
            f64::from(cell.local[2]) + 0.5,
        ]);
        if v_len(v_sub(eye, pt)) > 10.0 {
            return;
        }
        (cell.id.clone(), cargo_block.clone())
    };
    let Some(change) =
        sublevel::move_stack(&*host, player, &mut cargo, &id, from_player, slot, half)
    else {
        return;
    };
    let cargo_slots = cargo.read_items();
    let result = host.transaction(|host, _| -> Result<(), ()> {
        match change {
            sublevel::Move::Give(stack) => player.give_stack(host, stack),
            sublevel::Move::Set(stack) => player.set_inventory_slot(host, u32::from(slot), stack),
        }
        .map_err(|_| ())?;
        commit_cargo(
            host,
            &mut lock(),
            player_uuid,
            (vessel_id, block_index),
            cargo,
        )
    });
    if result.is_ok() {
        let player_slots = player_main_slots(&*host, player);
        send_to_player(
            host,
            player_uuid,
            &ServerMsg::CargoUpdate {
                vessel_id,
                block_index: block_index as u32,
                revision: revision + 1,
                slots: cargo_slots,
                player: Some(player_slots),
            },
        );
    }
}

pub(crate) fn on_client_packet(host: &mut dyn ServerHost, player_uuid: u128, data: &[u8]) {
    if let Some(msg) = ClientMsg::decode(data) {
        match msg {
            ClientMsg::Inductor {
                vessel_id,
                pos,
                settings,
            } => inductor::use_panel(host, player_uuid, vessel_id, pos, settings),
            ClientMsg::PullAssembler { vessel_id, pos } => {
                pull_assembler(host, player_uuid, vessel_id, pos)
            }
            ClientMsg::VesselReceiverRange { session, range } => {
                receiver::configure_vessel(host, player_uuid, session, range);
            }
            ClientMsg::SetReceiverRange {
                dimension,
                pos,
                range,
            } => {
                receiver::configure(host, player_uuid, &dimension, pos, range);
            }
            ClientMsg::SetBlockSetting {
                vessel_id,
                block_index,
                kind,
                value,
            } => apply_block_setting(
                host,
                player_uuid,
                vessel_id,
                block_index as usize,
                kind,
                value,
            ),
            ClientMsg::SetGroundSetting {
                dimension,
                pos,
                kind,
                value,
            } => apply_ground_setting(host, player_uuid, &dimension, pos, kind, value),
            ClientMsg::CargoClick {
                vessel_id,
                block_index,
                revision,
                from_player,
                slot,
                half,
            } => handle_cargo_click(
                host,
                player_uuid,
                vessel_id,
                block_index as usize,
                revision,
                from_player,
                slot,
                half,
            ),
            ClientMsg::CloseTypewriter {
                vessel_id,
                block_index,
            } => {
                typewriter::disconnect(host, player_uuid, Some((vessel_id, block_index as usize)));
            }
            ClientMsg::TypewriterKey {
                vessel_id,
                block_index,
                key,
                pressed,
            } => {
                typewriter::input(
                    host,
                    player_uuid,
                    (vessel_id, block_index as usize),
                    key,
                    typewriter::Input::Key(pressed),
                );
            }
            ClientMsg::SetNameplate {
                vessel_id,
                block_index,
                name,
            } => {
                nameplate::set(host, player_uuid, vessel_id, block_index, name);
            }
            ClientMsg::SetTypewriterFrequency {
                vessel_id,
                block_index,
                key,
                slot,
                item_id,
            } => {
                typewriter::input(
                    host,
                    player_uuid,
                    (vessel_id, block_index as usize),
                    key,
                    typewriter::Input::Frequency(slot, item_id),
                );
            }
            ClientMsg::ReleaseHandleGrab => release_handle_grab(player_uuid),
            ClientMsg::CargoClose => {
                lock().viewers.remove(&player_uuid);
                if let Some(player) = host.player(player_uuid)
                    && let Some(ppos) = player.entity().position(&*host)
                    && let Some(level) = host.level(&player_dim(&*host, player))
                {
                    let _ = level.play_sound(
                        host,
                        "minecraft:block.chest.close",
                        ppos,
                        SoundSource::Blocks,
                        0.45,
                        1.0,
                    );
                }
            }
        }
        return;
    }
    let Some(pkt) = PilotPacket::decode(data) else {
        return;
    };
    if matches!(
        pkt.action,
        ACTION_DISASSEMBLE | ACTION_BURNER_UP | ACTION_BURNER_DOWN
    ) {
        let Some(player) = host.player(player_uuid) else {
            return;
        };
        let dim = player_dim(host, player);
        let s = lock();
        if s.pilots.get(&player_uuid) != Some(&pkt.vessel_id)
            || !s
                .vessels
                .get(&pkt.vessel_id)
                .is_some_and(|v| v.pilot == Some(player_uuid) && v.dimension == dim && v.seated())
        {
            return;
        }
    }
    match pkt.action {
        crate::net::ACTION_GLUE_VIEW => send_glue_view(host, player_uuid),
        crate::net::ACTION_GLUE_RELEASE => {
            if host
                .player(player_uuid)
                .is_some_and(|p| crate::glue::holding(host, p))
            {
                smart::release(player_uuid, pkt.vessel_id);
            }
        }
        ACTION_GLUE_RESIZE => {
            on_glue_resize(host, player_uuid, pkt.input.throttle);
        }
        ACTION_INTERACT_VESSEL => {
            let held_id = host
                .player(player_uuid)
                .map(|p| held_item_id(&*host, p))
                .unwrap_or_default();
            if held_id == crate::plunger::ITEM {
                plunger::click(host, player_uuid);
                return;
            }
            if held_id == "simulated:creative_physics_staff" {
                let sneaking = host
                    .player(player_uuid)
                    .and_then(|p| p.is_secondary_use_active(&*host))
                    .unwrap_or(false);
                if finish_staff_grab(host, player_uuid, sneaking) {
                    return;
                }
            }
            // This packet is a fresh empty-space click. It cannot be the item
            // hook paired with the block click that set the one-shot auger
            // marker, so do not let a frozen game clock consume this input.
            lock().last_auger_edit.remove(&player_uuid);
            try_interact_vessel(host, player_uuid, None, &held_id);
        }
        ACTION_STAFF_THROW => {
            on_staff_throw(host, player_uuid);
        }
        ACTION_DISASSEMBLE => {
            let target_id = lock().pilots.get(&player_uuid).copied();
            if let Some(id) = target_id
                && let Err(e) = disassemble_vessel(host, id, Some(player_uuid))
            {
                tell_error(host, player_uuid, e);
            }
        }
        ACTION_TOGGLE_PILOT => {
            pilot::request(host, player_uuid, pkt.vessel_id);
        }
        ACTION_BURNER_UP | ACTION_BURNER_DOWN => {
            let mut snap_to_send = None;
            let mut new_heat = None;
            {
                let mut s = lock();
                if let Some(&vid) = s.pilots.get(&player_uuid) {
                    let grabber = grabber_of(&s.grabs, vid);
                    if let Some(v) = s.vessels.get_mut(&vid) {
                        if pkt.action == ACTION_BURNER_UP {
                            v.body.burner_heat = (v.body.burner_heat + 3).min(15);
                        } else {
                            v.body.burner_heat = v.body.burner_heat.saturating_sub(3);
                        }
                        new_heat = Some(v.body.burner_heat);
                        snap_to_send = Some(v.snapshot(grabber));
                    }
                }
            }
            if let Some(snap) = snap_to_send {
                broadcast_msg(host, &ServerMsg::Snapshot(snap));
            }
            if let Some(heat) = new_heat {
                let (_, variant) = burner_state_for_heat(heat);
                tell(
                    host,
                    player_uuid,
                    &format!("Daya burner: {heat}/15 ({variant})"),
                );
            }
        }
        crate::net::ACTION_CONTROL => {
            let Some(player) = host.player(player_uuid) else {
                return;
            };
            let dim = player_dim(host, player);
            lock().controls(player_uuid, &dim, pkt.vessel_id, pkt.input);
        }
        _ => {}
    }
}

fn on_staff_throw(host: &mut dyn ServerHost, player_uuid: u128) -> bool {
    let Some(player) = host.player(player_uuid) else {
        return false;
    };
    let dim = player_dim(host, player);
    let Some((eye, look)) = pilot::eye_and_look(&*host, player) else {
        return false;
    };
    let held_id = held_item_id(&*host, player);
    let is_staff = held_id == "simulated:creative_physics_staff";

    let mut launched_at: Option<(Vec3, bool)> = None;
    {
        let mut s = lock();
        if let Some(grab) = s.grabs.remove(&player_uuid) {
            if let Some(v) = s.vessels.get_mut(&grab.vessel_id) {
                let speed = if is_staff { 18.0 } else { 7.0 };
                let dir = [look[0], (look[1] + 0.14).clamp(-1.0, 1.0), look[2]];
                let impulse = v_scale(dir, speed * v.body.mass.total_mass);
                v.pending_impulse = v_add(v.pending_impulse, impulse);
                v.last_broadcast_grab = Some(u128::MAX);
                launched_at = Some((v.body.local_to_world(v.body.mass.center_of_mass), true));
            }
        } else {
            let reach = if is_staff { 8.0 } else { 4.5 };
            let hit = {
                let candidates: Vec<(u64, &RigidContraption)> = s
                    .vessels
                    .values()
                    .filter(|v| v.dimension == dim)
                    .map(|v| (v.body.id, &v.body))
                    .collect();
                crate::interact::raycast_vessel_blocks(&candidates, eye, look, reach)
            };
            if let Some(hit) = hit
                && let Some(v) = s.vessels.get_mut(&hit.vessel_id)
            {
                let mass = v.body.mass.total_mass;
                let dv = if is_staff {
                    14.0
                } else {
                    (5.0 * 150.0 / mass.max(150.0)).clamp(1.2, 5.5)
                };
                let dir = [look[0], (look[1] + 0.12).clamp(-1.0, 1.0), look[2]];
                v.pending_impulse = v_add(v.pending_impulse, v_scale(dir, dv * mass));
                let world_hit = v.body.local_to_world(hit.local_point);
                launched_at = Some((world_hit, false));
            }
        }
    }

    if let Some((pt, was_grab)) = launched_at {
        if was_grab {
            send_to_player(host, player_uuid, &ServerMsg::SetLocalGrab(0));
        }
        if let Some(level) = host.level(&dim) {
            let _ = level.play_sound(
                host,
                if is_staff {
                    "minecraft:entity.snowball.throw"
                } else {
                    "minecraft:block.wood.hit"
                },
                pt,
                SoundSource::Players,
                0.7,
                if is_staff { 1.25 } else { 0.9 },
            );
        }
        true
    } else {
        false
    }
}

pub(crate) fn left_click_block_staff(host: &mut dyn ServerHost) -> Flow {
    let Some(player) = host.players().acting_player() else {
        return Flow::Continue;
    };
    let player_uuid = player.uuid();
    let held_id = held_item_id(&*host, player);
    let has_grab = lock().grabs.contains_key(&player_uuid);
    if held_id == "simulated:creative_physics_staff" || has_grab {
        on_staff_throw(host, player_uuid);
        return Flow::Cancel;
    }
    Flow::Continue
}

fn board_station(block: &str, held: &str, sneaking: bool, simulated: bool) -> bool {
    !sneaking
        && simulated
        && !block.starts_with("create:")
        && crate::pilot_station(block)
        && !held.ends_with("_dye")
        && !matches!(
            held,
            "create:wrench"
                | "create:super_glue"
                | "simulated:honey_glue"
                | "simulated:creative_physics_staff"
        )
}

fn activate_assembler(
    host: &mut dyn ServerHost,
    player_uuid: u128,
    dimension: &str,
    pos: Pos,
    staff: bool,
) {
    let Some(player) = host.player(player_uuid) else {
        return;
    };
    let Some(level) = host.level(dimension) else {
        return;
    };
    match assemble_at(host, dimension, pos, None) {
        Ok((id, count)) => {
            let pt = [
                f64::from(pos[0]) + 0.5,
                f64::from(pos[1]) + 0.5,
                f64::from(pos[2]) + 0.5,
            ];
            crate::fx::assembler_result(host, level, pt, true, true);
            if staff {
                tell(
                    host,
                    player_uuid,
                    &format!(
                        "Blok fisika #{id} ({count} blok) siap! Klik bloknya untuk mengangkat & menggerakkan, pukul untuk melempar, Jongkok+klik untuk pasang kembali."
                    ),
                );
            } else {
                let _ = player.tell(host, assembled(id, count));
            }
        }
        Err(err) => {
            crate::fx::assembler_result(host, level, pos.map(|n| f64::from(n) + 0.5), true, false);
            tell_error(host, player_uuid, err);
        }
    }
}
fn land_with_sound(host: &mut dyn ServerHost, player_uuid: u128, dim: &str, vessel_id: u64) {
    let sound_pos = {
        let s = lock();
        s.vessels
            .get(&vessel_id)
            .map(|v| v.body.local_to_world(v.body.mass.center_of_mass))
    };
    let result = disassemble_vessel(host, vessel_id, Some(player_uuid));
    if let (Some(level), Some(pt)) = (host.level(dim), sound_pos) {
        crate::fx::assembler_result(host, level, pt, false, result.is_ok());
    }
    if let Err(err) = result {
        tell_error(host, player_uuid, err);
    }
}

/// The pointer can move outside the handle as it is pulled. Re-evaluate the
/// locked target from the player's current eye, including intervening hulls.
fn pull_assembler(host: &mut dyn ServerHost, uuid: u128, vessel_id: u64, pos: Pos) {
    let Some(player) = host.player(uuid) else {
        return;
    };
    if player.may_build(host) != Some(true)
        || !crate::assembler::can_pull(
            &held_item_id(host, player),
            player.is_secondary_use_active(host).unwrap_or(false),
        )
    {
        return;
    }
    let dim = player_dim(host, player);
    let Some(level) = host.level(&dim) else {
        return;
    };
    let Some((eye, _)) = pilot::eye_and_look(host, player) else {
        return;
    };
    let reach = if player.game_mode(host).is_some_and(|mode| mode as i32 == 1) {
        5.
    } else {
        4.5
    };
    let center = pos.map(|x| f64::from(x) + 0.5);
    let (target, contact) = {
        let state = lock();
        let target = if vessel_id == 0 {
            center
        } else {
            let Some(v) = state.vessels.get(&vessel_id).filter(|v| v.dimension == dim) else {
                return;
            };
            // The centre of the cell sits in the gap between the two lever rails.
            // Revalidate against the solid foot of this mount, in vessel space.
            let Some(index) = v
                .body
                .blocks
                .iter()
                .position(|c| c.local == pos && c.id == crate::assembler::ID)
            else {
                return;
            };
            let Some(cargo) = v.cargo.get(index) else {
                return;
            };
            let Some(anchor) = crate::assembler::mount_anchor(pos, &cargo.state) else {
                return;
            };
            v.body.local_to_world(anchor)
        };
        let delta = v_sub(target, eye);
        let distance = v_len(delta);
        if !(0.001..=reach + 0.87).contains(&distance) {
            return;
        }
        let vessels: Vec<_> = state
            .vessels
            .values()
            .filter(|v| v.dimension == dim)
            .map(|v| (v.body.id, &v.body))
            .collect();
        (
            target,
            crate::interact::raycast_vessel_blocks(
                &vessels,
                eye,
                v_scale(delta, distance.recip()),
                distance,
            ),
        )
    };
    let Some(clip) = level.clip(
        host,
        eye,
        target,
        mod_api::ClipBlock::Collider,
        mod_api::ClipFluid::None,
    ) else {
        return;
    };
    if clip.world_border {
        return;
    }
    let terrain = v_len(v_sub(clip.location, eye));
    if vessel_id == 0 {
        if clip.miss
            || clip.block != pos
            || terrain > reach
            || contact.is_some_and(|hit| hit.distance < terrain)
            || !level.is_loaded(host, pos)
        {
            return;
        }
        let Some(state) = level
            .block_state(host, pos)
            .and_then(|b| host.block_state_string(b))
        else {
            return;
        };
        if state.split('[').next() == Some(crate::assembler::ID) {
            activate_assembler(host, uuid, &dim, pos, false);
        }
    } else if let Some(hit) = contact
        && hit.vessel_id == vessel_id
        && hit.local == pos
        && hit.block_id == crate::assembler::ID
        && hit.distance <= reach
        && (clip.miss || hit.distance < terrain)
    {
        land_with_sound(host, uuid, &dim, vessel_id);
    }
}

fn captures_assembly_use(block_id: &str, held_id: &str, sneaking: bool) -> bool {
    if held_id == "simulated:creative_physics_staff" {
        return true;
    }
    block_id == crate::assembler::ID && crate::assembler::can_pull(held_id, sneaking)
}

pub(crate) fn right_click_block(
    host: &mut dyn ServerHost,
    event: &mut RightClickBlockEvent<'_>,
) -> Flow {
    if event.click.hand != Hand::Main {
        if let Some(stack) = event.click.stack
            && burner::offhand(
                host,
                event.click.player,
                stack.item(),
                Some(event.click.hit.point),
            )
        {
            *event.cancellation_result = InteractionResult::Consume;
            return Flow::Cancel;
        }
        return crate::placement::right_click_sail_server(host, event);
    }
    let pos = event.click.pos;
    let player_uuid = event.click.player;
    lock().last_auger_edit.remove(&player_uuid);
    let Some(player) = host.player(player_uuid) else {
        return Flow::Continue;
    };
    let dimension = player_dim(host, player);
    let Some(level) = host.level(&dimension) else {
        return Flow::Continue;
    };
    let Some(state) = level.block_state(&*host, pos) else {
        return Flow::Continue;
    };
    let Some(state_str) = host.block_state_string(state) else {
        return Flow::Continue;
    };
    let (block_id, _, _, _) = parse_state_props(&state_str);
    let held_id = event
        .click
        .stack
        .map(|st| st.item().id(&*host))
        .unwrap_or_default();
    if let Some(tick) = level.game_time(&*host) {
        lock().last_block_click.insert(player_uuid, tick);
    }

    if items::catalyze(host, player, &held_id) {
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    if held_id == crate::interact::DIAGRAM_ITEM {
        let block_dist = pilot::eye_and_look(&*host, player)
            .map(|(eye, _)| v_len(v_sub(event.click.hit.point, eye)));
        if !try_interact_vessel(host, player_uuid, block_dist, &held_id) {
            match ground_diagram(host, &dimension, pos) {
                Ok(diagram) => send_to_player(host, player_uuid, &diagram),
                Err(message) => tell_error(host, player_uuid, message),
            }
        }
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    let sneaking = player.is_secondary_use_active(&*host).unwrap_or(false);
    if aviate::ground(host, player, level, pos, &block_id, &held_id, sneaking) {
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    if block_id == tires::BLOCK && tires::ground(host, player, level, pos, event.click.hit.face) {
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    if block_id == cannon::BLOCK && cannon::interact_world(host, player_uuid, level, pos) {
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    if held_id == crate::plunger::ITEM {
        plunger::click(host, player_uuid);
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    if block_id == swivel::BASE && held_id == "create:wrench" {
        if let Err(message) = swivel::wrench(host, &dimension, pos, &state_str, player_uuid) {
            tell_error(host, player_uuid, message);
        }
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    if held_id == "simulated:creative_physics_staff"
        && finish_staff_grab(host, player_uuid, sneaking)
    {
        if !sneaking {
            let _ = level.play_sound(
                host,
                "minecraft:entity.item.pickup",
                event.click.hit.point,
                SoundSource::Players,
                0.45,
                0.75,
            );
        }
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }

    if held_id != "simulated:honey_glue" {
        let block_dist = pilot::eye_and_look(&*host, player)
            .map(|(eye, _)| v_len(v_sub(event.click.hit.point, eye)));
        if try_interact_vessel(host, player_uuid, block_dist, &held_id) {
            *event.cancellation_result = InteractionResult::Consume;
            return Flow::Cancel;
        }
    }

    if block_id == typewriter::BLOCK
        && held_id.is_empty()
        && typewriter::open_ground(host, player, level, pos)
    {
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    if !sneaking && portable_engine::handles(&block_id) && held_id == portable_engine::CREATIVE_CAKE
    {
        if let Err(message) = portable_engine::cycle_world(host, player, level, pos) {
            tell_error(host, player_uuid, message);
        }
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    let gas = crate::interact::gas_kind(&block_id).filter(|&kind| {
        crate::interact::gas_tool(&held_id)
            && crate::interact::gas_panel(kind, pos, event.click.hit.point)
    });
    if (gas.is_some()
        || (held_id == "create:wrench"
            && (block_id == gimbal::BLOCK
                || (block_id == tires::BLOCK
                    && tires::panel_hit(
                        pos,
                        parse_state_props(&state_str).1,
                        event.click.hit.point,
                    )))))
        && !sneaking
        && player.may_build(&*host) == Some(true)
        && let Some(face) = Dir::from_normal(event.click.hit.face)
        && let Some(entity) = host.block_entity(level, pos)
        && let Some(data) = entity.data(&*host)
    {
        let (kind, current) = if let Some(kind) = gas {
            (kind, burner::volume(kind, &data))
        } else if block_id == tires::BLOCK {
            (
                crate::interact::VALUE_WHEEL_STIFFNESS,
                tires::setting(&data),
            )
        } else {
            let axis = CreateState::parse(&state_str)
                .get("axis")
                .and_then(Axis::from_name)
                .unwrap_or(Axis::X);
            (
                crate::interact::gimbal_kind(face),
                gimbal::setting(&data, axis, face),
            )
        };
        send_to_player(
            host,
            player_uuid,
            &ServerMsg::OpenGroundValueBox {
                dimension,
                pos,
                kind,
                current,
            },
        );
        let _ = level.play_sound(
            host,
            "minecraft:block.lever.click",
            event.click.hit.point,
            SoundSource::Blocks,
            0.45,
            1.2,
        );
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    if block_id == navigation::BLOCK
        && !sneaking
        && navigation::ground(host, player, level, pos, event.click.hand)
    {
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    if receiver::is_receiver(&block_id) && receiver::interact_world(host, player, level, pos, event)
    {
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    if optics::interact_world(host, player, level, pos, event) {
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    if let Some(colour) = dye::colour(&block_id, &held_id) {
        if let Err(message) = dye::ground(host, level, player, pos, event.click.hit.point, colour) {
            tell_error(host, player_uuid, message);
        }
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    // A sail behind the vessel must not steal the nearer placement.
    if let Flow::Cancel = crate::placement::right_click_sail_server(host, event) {
        return Flow::Cancel;
    }
    if rope::handles(&held_id, &block_id, sneaking) {
        rope::click(host, player, &dimension, None, pos, &held_id, sneaking);
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    if held_id == spring::BLOCK || (block_id == spring::BLOCK && held_id == "create:wrench") {
        spring::click(
            host,
            event,
            player,
            &dimension,
            block_id == spring::BLOCK,
            sneaking,
        );
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }

    if !sneaking && held_id == "create:wrench" && crate::interact::reversible_propeller(&block_id) {
        let reversed = !CreateState::parse(&state_str).flag("reversed");
        if let Some(next) = with_prop(
            host,
            state,
            "reversed",
            if reversed { "true" } else { "false" },
        ) {
            let _ = level.set_block(
                host,
                pos,
                next,
                BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
            );
            *event.cancellation_result = InteractionResult::Consume;
            return Flow::Cancel;
        }
    }

    if held_id == "simulated:honey_glue" {
        let editing = {
            let s = lock();
            s.smart.contains_key(&player_uuid) || s.glue_release.contains_key(&player_uuid)
        };
        if sneaking || editing {
            match smart::interact(host, player_uuid, &dimension, pos, sneaking) {
                Ok(Some(text)) | Err(text) => tell_error(host, player_uuid, text),
                Ok(None) => {}
            }
            send_glue_view(host, player_uuid);
            *event.cancellation_result = InteractionResult::Consume;
            return Flow::Cancel;
        }
        let mut s = lock();
        if !s.loaded {
            drop(s);
            tell_error(host, player_uuid, error("save"));
            *event.cancellation_result = InteractionResult::Consume;
            return Flow::Cancel;
        }
        if let Some((first_dim, first)) = s.glue_first_corner.remove(&player_uuid)
            && first_dim == dimension
        {
            let lo = [
                first[0].min(pos[0]),
                first[1].min(pos[1]),
                first[2].min(pos[2]),
            ];
            let hi = [
                first[0].max(pos[0]),
                first[1].max(pos[1]),
                first[2].max(pos[2]),
            ];
            let dx = hi[0] - lo[0] + 1;
            let dy = hi[1] - lo[1] + 1;
            let dz = hi[2] - lo[2] + 1;
            if dx <= 32 && dy <= 32 && dz <= 32 {
                let Ok(count) = honey::edit(host, &mut s, &dimension, |parts| {
                    honey::add(parts, [lo, hi]);
                    honey::count(parts)
                }) else {
                    drop(s);
                    tell_error(host, player_uuid, error("save"));
                    *event.cancellation_result = InteractionResult::Consume;
                    return Flow::Cancel;
                };
                drop(s);
                crate::glue::applied(host, level, pos);
                tell(
                    host,
                    player_uuid,
                    &format!(
                        "Honey Glue merekatkan area {dx}x{dy}x{dz} blok (total zona lem: {count})."
                    ),
                );
            } else {
                drop(s);
                tell(
                    host,
                    player_uuid,
                    "Area Honey Glue terlalu besar (maks 32 blok per sisi).",
                );
            }
        } else {
            s.glue_first_corner.insert(player_uuid, (dimension, pos));
            drop(s);
            tell(
                host,
                player_uuid,
                &format!(
                    "Honey Glue: titik pertama di [{}, {}, {}]. Klik titik kedua untuk merekatkan area.",
                    pos[0], pos[1], pos[2]
                ),
            );
        }
        send_glue_view(host, player_uuid);
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }

    if captures_assembly_use(&block_id, &held_id, sneaking) {
        if held_id == "simulated:creative_physics_staff" {
            activate_assembler(host, player_uuid, &dimension, pos, true);
        }
        // A normal Use only captures the lever. The drag sends PullAssembler.
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }

    if inductor::timed(&block_id)
        && inductor::can_toggle(&*host, player, &held_id, sneaking)
        && inductor::interact_world(host, level, pos, &state_str)
    {
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }

    if crate::pilot_station(&block_id)
        && board_station(
            &block_id,
            &held_id,
            sneaking,
            !block_id.starts_with("create:")
                || host.block_state_id("simulated:physics_assembler").is_some(),
        )
    {
        match assemble_at(host, &dimension, pos, Some(player_uuid)) {
            Ok(_) => {
                let pt = pos.map(|c| f64::from(c) + 0.5);
                let _ = level.play_sound(
                    host,
                    "minecraft:block.lever.click",
                    pt,
                    SoundSource::Blocks,
                    0.65,
                    1.2,
                );
            }
            Err(err) => tell_error(host, player_uuid, err),
        }
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }

    Flow::Continue
}

fn send_glue_view(host: &mut dyn ServerHost, uuid: u128) {
    let Some(player) = host.player(uuid) else {
        return;
    };
    if !crate::glue::holding(host, player) {
        return;
    }
    let Some(pos) = player.entity().position(&*host) else {
        return;
    };
    let dimension = player_dim(host, player);
    let s = lock();
    let release = s.glue_release.get(&uuid).copied();
    let smart = s
        .smart
        .get(&uuid)
        .filter(|p| p.dimension == dimension)
        .map(|p| p.view.clone());
    let zones = s
        .glued_boxes
        .get(&dimension)
        .filter(|_| smart.is_none())
        .map(|parts| honey::nearby(parts, pos))
        .unwrap_or_default();
    let first = s
        .glue_first_corner
        .get(&uuid)
        .filter(|(d, _)| d == &dimension)
        .map(|(_, p)| *p);
    drop(s);
    send_to_player(
        host,
        uuid,
        &ServerMsg::Glue(crate::glue::GlueView {
            dimension,
            zones,
            first,
            smart,
            release,
        }),
    );
}

pub(crate) fn remove_glue(host: &mut dyn ServerHost, pos: Pos) -> Flow {
    let Some(player) = host.players().acting_player() else {
        return Flow::Continue;
    };
    if !crate::glue::holding(host, player) {
        return Flow::Continue;
    }
    let dimension = player_dim(host, player);
    let mut s = lock();
    if !s.loaded {
        drop(s);
        tell_error(host, player.uuid(), error("save"));
        return Flow::Cancel;
    }
    if s.smart.remove(&player.uuid()).is_some() {
        drop(s);
        send_glue_view(host, player.uuid());
        return Flow::Cancel;
    }
    if let Some(zones) = s.glued_boxes.get(&dimension)
        && let Some(i) = zones
            .iter()
            .rposition(|[a, b]| GlueBox::span(*a, *b).contains(pos))
    {
        if let Err(err) = honey::edit(host, &mut s, &dimension, |parts| honey::remove(parts, i)) {
            drop(s);
            tell_error(host, player.uuid(), err);
            return Flow::Cancel;
        }
        drop(s);
        if let Some(level) = host.level(&dimension) {
            crate::glue::effect(host, level, pos);
            let _ = level.play_sound(
                host,
                "minecraft:block.honey_block.break",
                [
                    f64::from(pos[0]) + 0.5,
                    f64::from(pos[1]) + 0.5,
                    f64::from(pos[2]) + 0.5,
                ],
                SoundSource::Blocks,
                0.8,
                1.0,
            );
        }
        send_glue_view(host, player.uuid());
        return Flow::Cancel;
    }
    Flow::Continue
}

fn check_vessel_sight(
    host: &dyn ServerHost,
    player: PlayerRef,
    level: mod_api::LevelRef,
    hit: &crate::interact::VesselHit,
) -> Result<(), Text> {
    let (eye, look) = pilot::eye_and_look(host, player).ok_or_else(|| error("write"))?;
    let end = v_add(eye, v_scale(look, hit.distance));
    let clip = level
        .clip(
            host,
            eye,
            end,
            mod_api::ClipBlock::Collider,
            mod_api::ClipFluid::None,
        )
        .ok_or_else(|| error("unloaded"))?;
    if !clip.miss || clip.world_border {
        return Err(error("occupied"));
    }
    Ok(())
}

fn try_interact_vessel(
    host: &mut dyn ServerHost,
    player_uuid: u128,
    max_dist_limit: Option<f64>,
    held_id: &str,
) -> bool {
    let Some(player) = host.player(player_uuid) else {
        return false;
    };
    let dim = player_dim(host, player);
    // The block-click hook may be followed by an item-click hook for the same
    // input. Consume that one marker once, even while /tick freeze holds time.
    if max_dist_limit.is_none()
        && let Some(tick) = host.level(&dim).and_then(|level| level.game_time(host))
        && lock().last_auger_edit.remove(&player_uuid) == Some(tick)
    {
        return true;
    }
    let Some((eye, look)) = pilot::eye_and_look(&*host, player) else {
        return false;
    };
    let default_reach = if held_id == "simulated:creative_physics_staff" {
        8.0
    } else if player.game_mode(&*host).is_some_and(|m| m as i32 == 1) {
        5.0
    } else {
        4.5
    };
    let reach = max_dist_limit.map_or(default_reach, |d| d.min(default_reach));
    let sneaking = player.is_secondary_use_active(&*host).unwrap_or(false);

    let hit = {
        let s = lock();
        let candidates: Vec<(u64, &RigidContraption)> = s
            .vessels
            .values()
            .filter(|v| v.dimension == dim)
            .map(|v| (v.body.id, &v.body))
            .collect();
        crate::interact::raycast_vessel_blocks(&candidates, eye, look, reach)
    };
    if let Some(item) = merging::held(host, player, held_id) {
        if sneaking {
            return merging::cancel(host, player_uuid);
        }
        if let Some(hit) = hit {
            if let Err(msg) = merging::click(host, player, &dim, &hit, eye, look, item) {
                tell_error(host, player_uuid, msg);
            }
            return true;
        }
        if max_dist_limit.is_some() {
            tell_error(
                host,
                player_uuid,
                merging::message("only_between_sub_levels"),
            );
        }
        return false;
    }
    let Some(hit) = hit else { return false };
    if auger::handles(&hit, held_id, sneaking) {
        let result = auger::onboard(host, player, &dim, &hit, held_id, eye, look);
        if max_dist_limit.is_some()
            && let Some(tick) = host.level(&dim).and_then(|level| level.game_time(host))
        {
            lock().last_auger_edit.insert(player_uuid, tick);
        }
        if let Err(message) = result {
            tell_error(host, player_uuid, message);
        }
        return true;
    }
    if let Some(result) = burner::onboard(host, player, &hit, held_id, Hand::Main) {
        if let Err(message) = result {
            tell_error(host, player_uuid, message);
        }
        return true;
    }
    if !sneaking
        && portable_engine::handles(&hit.block_id)
        && held_id == portable_engine::CREATIVE_CAKE
    {
        if let Err(message) = portable_engine::cycle_vessel(host, player, &hit) {
            tell_error(host, player_uuid, message);
        }
        return true;
    }
    if !sneaking && navigation::onboard(host, player, &dim, &hit) {
        return true;
    }
    if receiver::onboard(host, player, &dim, &hit) {
        return true;
    }
    if let Some(colour) = dye::colour(&hit.block_id, held_id) {
        if let Err(message) = dye::onboard(host, player, &dim, &hit, colour) {
            tell_error(host, player_uuid, message);
        }
        return true;
    }
    if aeronautics_physics::is_sail(held_id) {
        if let Err(message) = sails::place(host, player, &dim, &hit, held_id, look, sneaking) {
            tell_error(host, player_uuid, message);
        }
        return true;
    }
    if aviate::onboard(host, player, &dim, &hit, held_id, sneaking) {
        return true;
    }
    if tires::onboard(host, player, &dim, &hit) {
        return true;
    }
    if cannon::interact_vessel(host, player_uuid, &hit) {
        return true;
    }
    if rope::handles(held_id, &hit.block_id, sneaking) {
        rope::click(
            host,
            player,
            &dim,
            Some(hit.vessel_id),
            hit.local,
            held_id,
            sneaking,
        );
        return true;
    }
    if held_id == spring::BLOCK || (hit.block_id == spring::BLOCK && held_id == "create:wrench") {
        spring::onboard(host, player_uuid, &dim, &hit, held_id, sneaking);
        return true;
    }
    let Some(action) = crate::interact::classify_hit(&hit, held_id, sneaking) else {
        return false;
    };

    match action {
        crate::interact::VesselInteraction::Crank {
            vessel_id,
            block_index,
        } => {
            let mut state = lock();
            let Some(v) = state.vessels.get_mut(&vessel_id) else {
                return false;
            };
            sublevel::configure(
                &mut v.body.blocks[block_index],
                &mut v.cargo[block_index],
                if sneaking { -1 } else { 1 },
            )
            .is_ok()
        }
        crate::interact::VesselInteraction::OpenNameplate {
            vessel_id,
            block_index,
        } => {
            let Some(name) = lock().vessels.get(&vessel_id).map(|v| v.name.clone()) else {
                return false;
            };
            send_to_player(
                host,
                player_uuid,
                &ServerMsg::OpenNameplate {
                    vessel_id,
                    block_index: block_index as u32,
                    name,
                },
            );
            true
        }
        crate::interact::VesselInteraction::OpenDiagram {
            vessel_id,
            block_index,
        } => {
            let msg = {
                let s = lock();
                let Some(vessel) = s.vessels.get(&vessel_id) else {
                    return false;
                };
                ServerMsg::OpenDiagram {
                    vessel_id,
                    block_index: block_index as u32,
                    mass_kg: vessel.body.mass.total_mass,
                    glue_zones: (honey::count(&vessel.glue) + vessel.super_glue.len()) as u32,
                }
            };
            send_to_player(host, player_uuid, &msg);
            true
        }
        crate::interact::VesselInteraction::OpenAltitudeSensor {
            vessel_id,
            block_index,
        } => {
            let (msg, world_pt) = {
                let s = lock();
                let Some(vessel) = s.vessels.get(&vessel_id) else {
                    return false;
                };
                let Some(cell) = vessel.body.blocks.get(block_index) else {
                    return false;
                };
                let (min_y, max_y) = altitude_sensor_thresholds(cell);
                let world_pt = vessel.body.local_to_world([
                    f64::from(cell.local[0]) + 0.5,
                    f64::from(cell.local[1]) + 0.5,
                    f64::from(cell.local[2]) + 0.5,
                ]);
                (
                    ServerMsg::OpenAltitudeSensor {
                        vessel_id,
                        block_index: block_index as u32,
                        min_y,
                        max_y,
                    },
                    world_pt,
                )
            };
            if let Some(level) = host.level(&dim) {
                let _ = level.play_sound(
                    host,
                    "minecraft:block.lever.click",
                    world_pt,
                    SoundSource::Blocks,
                    0.45,
                    1.2,
                );
            }
            send_to_player(host, player_uuid, &msg);
            true
        }
        crate::interact::VesselInteraction::OpenLinkedTypewriter {
            vessel_id,
            block_index,
        } => typewriter::open(host, player, (vessel_id, block_index)),
        crate::interact::VesselInteraction::Lever => true,
        crate::interact::VesselInteraction::Disassemble { vessel_id } => {
            land_with_sound(host, player_uuid, &dim, vessel_id);
            true
        }
        crate::interact::VesselInteraction::GrabToggle {
            vessel_id,
            hit_point_local,
            distance,
        } => {
            let mut released_other: Option<u128> = None;
            let mut now_grabbed = false;
            {
                let mut s = lock();
                if s.pilots.contains_key(&player_uuid) || s.passengers.contains_key(&player_uuid) {
                    return true;
                }
                let same = s
                    .grabs
                    .get(&player_uuid)
                    .is_some_and(|g| g.vessel_id == vessel_id);
                if same {
                    s.grabs.remove(&player_uuid);
                    if let Some(v) = s.vessels.get_mut(&vessel_id) {
                        v.last_broadcast_grab = Some(u128::MAX);
                    }
                } else {
                    s.grabs.retain(|&u, g| {
                        if g.vessel_id == vessel_id && u != player_uuid {
                            released_other = Some(u);
                            false
                        } else {
                            true
                        }
                    });
                    s.grabs.insert(
                        player_uuid,
                        VesselGrab {
                            vessel_id,
                            handle_index: None,
                            grab_local: hit_point_local,
                            hold_dist: distance.clamp(2.5, 7.5),
                        },
                    );
                    if let Some(v) = s.vessels.get_mut(&vessel_id) {
                        v.last_broadcast_grab = Some(u128::MAX);
                    }
                    now_grabbed = true;
                }
            }
            if let Some(other) = released_other {
                send_to_player(host, other, &ServerMsg::SetLocalGrab(0));
            }
            send_to_player(
                host,
                player_uuid,
                &ServerMsg::SetLocalGrab(if now_grabbed { vessel_id } else { 0 }),
            );
            if let Some(level) = host.level(&dim) {
                let _ = level.play_sound(
                    host,
                    "minecraft:entity.experience_orb.pickup",
                    v_add(eye, v_scale(look, hit.distance)),
                    SoundSource::Players,
                    0.45,
                    if now_grabbed { 1.35 } else { 0.85 },
                );
            }
            if now_grabbed {
                tell(
                    host,
                    player_uuid,
                    &format!(
                        "Mengangkat kapal #{vessel_id} — geser kamera untuk memindahkan, klik untuk melepas, pukul untuk melempar."
                    ),
                );
            }
            true
        }
        crate::interact::VesselInteraction::HandleGrabToggle {
            vessel_id,
            block_index,
            hit_point_local,
            distance,
        } => {
            let mut released_staff: Option<u128> = None;
            let mut released_self_staff = false;
            let mut now_grabbed = false;
            {
                let mut s = lock();
                if s.pilots.contains_key(&player_uuid) || s.passengers.contains_key(&player_uuid) {
                    return true;
                }
                let valid =
                    s.vessels.get(&vessel_id).is_some_and(|vessel| {
                        vessel.dimension == dim
                            && vessel.body.blocks.get(block_index).is_some_and(|cell| {
                                aeronautics_physics::handle::is_handle(&cell.id)
                            })
                    });
                if !valid {
                    return false;
                }
                let same = s.grabs.get(&player_uuid).is_some_and(|grab| {
                    grab.vessel_id == vessel_id && grab.handle_index == Some(block_index)
                });
                if same {
                    s.grabs.remove(&player_uuid);
                } else {
                    released_self_staff = s
                        .grabs
                        .get(&player_uuid)
                        .is_some_and(|grab| grab.handle_index.is_none());
                    s.grabs.retain(|&other, grab| {
                        if grab.vessel_id == vessel_id && other != player_uuid {
                            if grab.handle_index.is_none() {
                                released_staff = Some(other);
                            }
                            false
                        } else {
                            true
                        }
                    });
                    s.grabs.insert(
                        player_uuid,
                        VesselGrab {
                            vessel_id,
                            handle_index: Some(block_index),
                            grab_local: hit_point_local,
                            hold_dist: distance.clamp(0.5, 7.5),
                        },
                    );
                    now_grabbed = true;
                }
            }
            if let Some(other) = released_staff {
                send_to_player(host, other, &ServerMsg::SetLocalGrab(0));
            }
            if released_self_staff {
                send_to_player(host, player_uuid, &ServerMsg::SetLocalGrab(0));
            }
            if let Some(level) = host.level(&dim) {
                let _ = level.play_sound(
                    host,
                    "minecraft:block.wooden_button.click_on",
                    v_add(eye, v_scale(look, hit.distance)),
                    SoundSource::Players,
                    0.45,
                    if now_grabbed { 1.25 } else { 0.85 },
                );
            }
            if now_grabbed {
                tell_error(
                    host,
                    player_uuid,
                    Text::translate(
                        "tachyon_aeronautics.handle.grabbed",
                        vec![Text::literal(vessel_id.to_string())],
                    ),
                );
            }
            true
        }
        crate::interact::VesselInteraction::CycleBurner { vessel_id } => {
            let mut snap_out = None;
            let mut world_pt = [0.0; 3];
            let mut heat_out = 0;
            {
                let mut s = lock();
                let grabber = grabber_of(&s.grabs, vessel_id);
                if let Some(v) = s.vessels.get_mut(&vessel_id) {
                    v.body.burner_heat = match v.body.burner_heat {
                        0 => 5,
                        1..=5 => 10,
                        6..=10 => 15,
                        _ => 0,
                    };
                    heat_out = v.body.burner_heat;
                    world_pt = v.body.local_to_world([
                        f64::from(hit.local[0]) + 0.5,
                        f64::from(hit.local[1]) + 0.5,
                        f64::from(hit.local[2]) + 0.5,
                    ]);
                    snap_out = Some(v.snapshot(grabber));
                }
            }
            if let Some(snap) = snap_out {
                if let Some(level) = host.level(&dim) {
                    let _ = level.play_sound(
                        host,
                        "minecraft:item.flintandsteel.use",
                        world_pt,
                        SoundSource::Blocks,
                        0.8,
                        1.0,
                    );
                }
                broadcast_msg(host, &ServerMsg::Snapshot(snap));
                let (_, variant) = burner_state_for_heat(heat_out);
                tell(
                    host,
                    player_uuid,
                    &format!("Burner kapal #{vessel_id}: {heat_out}/15 ({variant})."),
                );
                true
            } else {
                false
            }
        }
        crate::interact::VesselInteraction::ToggleBlock {
            vessel_id,
            block_index,
        } => {
            let mut snap_out = None;
            let mut world_pt = [0.0; 3];
            let mut sound_name: &'static str = "minecraft:block.lever.click";
            let mut sound_pitch: f32 = 1.0;
            let mut volume = 0.7;
            if inductor::timed(&hit.block_id) {
                if !inductor::can_toggle(&*host, player, held_id, sneaking) {
                    return false;
                }
                return inductor::interact_aboard(host, &dim, &hit, None);
            } else if hit.block_id == "minecraft:comparator"
                && player.may_build(&*host) != Some(true)
            {
                return false;
            }
            {
                let mut s = lock();
                let grabber = grabber_of(&s.grabs, vessel_id);
                if let Some(v) = s.vessels.get_mut(&vessel_id)
                    && let Some(cargo_entry) = v.cargo.get_mut(block_index)
                    && let Some(cell) = v.body.blocks.get_mut(block_index)
                    && let Some((new_state, active_now, snd, pitch)) =
                        toggle_onboard_block_state(&cell.id, &cargo_entry.state)
                {
                    let local = cell.local;
                    let cell_id = cell.id.clone();
                    cargo_entry.state = new_state.clone();
                    if matches!(
                        cell_id.as_str(),
                        "minecraft:lever" | "simulated:throttle_lever"
                    ) || cell_id.ends_with("_button")
                    {
                        cell.powered = active_now;
                    }
                    let parsed = CreateState::parse(&new_state);
                    if cell_id == "minecraft:comparator" {
                        volume = 0.3;
                    }
                    if cell_id == "minecraft:comparator"
                        || crate::interact::reversible_propeller(&cell_id)
                    {
                        cell.machine.get_or_insert_with(Default::default).properties =
                            parsed.props.clone();
                    }
                    if cell_id.ends_with("_door")
                        && let Some(half) = parsed.get("half")
                    {
                        let partner_y = if half == "upper" {
                            local[1] - 1
                        } else {
                            local[1] + 1
                        };
                        let partner_pos = [local[0], partner_y, local[2]];
                        if let Some(j) = v
                            .body
                            .blocks
                            .iter()
                            .position(|b| b.local == partner_pos && b.id == cell_id)
                            && let Some(pc) = v.cargo.get_mut(j)
                        {
                            let mut pst = CreateState::parse(&pc.state);
                            pst.set("open", if active_now { "true" } else { "false" });
                            pc.state = pst.text();
                        }
                    }
                    world_pt = v.body.local_to_world([
                        f64::from(local[0]) + 0.5,
                        f64::from(local[1]) + 0.5,
                        f64::from(local[2]) + 0.5,
                    ]);
                    v.hull = None;
                    sound_name = snd;
                    sound_pitch = pitch;
                    snap_out = Some(v.snapshot(grabber));
                }
            }
            if let Some(snap) = snap_out {
                if let Some(level) = host.level(&dim) {
                    let _ = level.play_sound(
                        host,
                        sound_name,
                        world_pt,
                        SoundSource::Blocks,
                        volume,
                        sound_pitch,
                    );
                }
                broadcast_msg(host, &ServerMsg::Snapshot(snap));
                true
            } else {
                false
            }
        }
        crate::interact::VesselInteraction::ConfigureOptics {
            vessel_id: _,
            block_index: _,
        } => {
            if let Err(message) = optics::onboard_item(host, player, &dim, &hit, held_id) {
                tell_error(host, player_uuid, message);
            }
            true
        }
        crate::interact::VesselInteraction::OpenContainer {
            vessel_id,
            block_index,
        } => {
            let Some(player) = host.player(player_uuid) else {
                return false;
            };
            let (title, revision, cargo_slots, world_pt, sound_name) = {
                let s = lock();
                let Some(v) = s.vessels.get(&vessel_id) else {
                    return false;
                };
                let Some(cell) = v.body.blocks.get(block_index) else {
                    return false;
                };
                let Some(cargo) = v.cargo.get(block_index) else {
                    return false;
                };
                let world_pt = v.body.local_to_world([
                    f64::from(cell.local[0]) + 0.5,
                    f64::from(cell.local[1]) + 0.5,
                    f64::from(cell.local[2]) + 0.5,
                ]);
                let snd = if cell.id == "minecraft:barrel" {
                    "minecraft:block.barrel.open"
                } else {
                    "minecraft:block.chest.open"
                };
                let title = format!(
                    "{} #{vessel_id}",
                    cell.id.split(':').next_back().unwrap_or("Cargo")
                );
                (title, cargo.revision, cargo.read_items(), world_pt, snd)
            };
            if let Some(level) = host.level(&dim) {
                let _ = level.play_sound(host, sound_name, world_pt, SoundSource::Blocks, 0.5, 1.0);
            }
            let player_slots = player_main_slots(&*host, player);
            lock().viewers.insert(player_uuid, (vessel_id, block_index));
            send_to_player(
                host,
                player_uuid,
                &ServerMsg::OpenCargo {
                    vessel_id,
                    block_index: block_index as u32,
                    revision,
                    title,
                    cargo_slots,
                    player_slots,
                },
            );
            true
        }
        crate::interact::VesselInteraction::OpenValueBox {
            vessel_id,
            block_index,
            kind,
        } => {
            if matches!(
                kind,
                crate::interact::VALUE_STEAM | crate::interact::VALUE_HOT_AIR
            ) && (player.may_build(host) != Some(true)
                || !host
                    .level(&dim)
                    .is_some_and(|level| check_vessel_sight(host, player, level, &hit).is_ok()))
            {
                return false;
            }
            let (bounds, world_pt) = {
                let s = lock();
                let Some(v) = s.vessels.get(&vessel_id) else {
                    return false;
                };
                let Some(cell) = v.body.blocks.get(block_index) else {
                    return false;
                };
                if kind == crate::interact::VALUE_WHEEL_STIFFNESS
                    && !tires::panel_hit(cell.local, cell.facing, hit.local_point)
                {
                    return false;
                }
                if kind == crate::interact::VALUE_TORSION && !torsion::panel_hit(&hit, cell) {
                    return false;
                }
                if kind == crate::interact::VALUE_RPM
                    && !crate::inductor_panel::rpm_panel_hit(&hit, cell)
                {
                    return false;
                }
                let Some(b) = value_box_bounds(kind, cell) else {
                    return false;
                };
                let world_pt = v.body.local_to_world([
                    f64::from(cell.local[0]) + 0.5,
                    f64::from(cell.local[1]) + 0.5,
                    f64::from(cell.local[2]) + 0.5,
                ]);
                (b, world_pt)
            };
            if let Some(level) = host.level(&dim) {
                let _ = level.play_sound(
                    host,
                    "minecraft:block.lever.click",
                    world_pt,
                    SoundSource::Blocks,
                    0.45,
                    1.2,
                );
            }
            send_to_player(
                host,
                player_uuid,
                &ServerMsg::OpenValueBox {
                    vessel_id,
                    block_index: block_index as u32,
                    kind,
                    current: bounds.0,
                    min: bounds.1,
                    max: bounds.2,
                    step: bounds.3,
                },
            );
            true
        }
        crate::interact::VesselInteraction::Steer => true,
        crate::interact::VesselInteraction::TogglePilot { vessel_id, seat } => {
            pilot::mount(host, player_uuid, &dim, vessel_id, seat);
            true
        }
    }
}

pub(crate) fn right_click_item(
    host: &mut dyn ServerHost,
    event: &mut RightClickItemEvent<'_>,
) -> Flow {
    if event.click.hand != Hand::Main {
        if burner::offhand(host, event.click.player, event.click.stack.item(), None) {
            *event.cancellation_result = InteractionResult::Consume;
            return Flow::Cancel;
        }
        return Flow::Continue;
    }
    let held_id = event.click.stack.item().id(&*host);
    let player_uuid = event.click.player;
    // A separate item-click event is never the block-click duplicate after
    // this hook has classified the input. Clear any stale one-shot marker so
    // frozen worlds cannot eat a later item interaction.
    lock().last_auger_edit.remove(&player_uuid);
    let at_block = host
        .player(player_uuid)
        .and_then(|p| host.level(&player_dim(host, p)))
        .and_then(|l| l.game_time(&*host))
        .is_some_and(|tick| {
            lock()
                .last_block_click
                .get(&player_uuid)
                .is_some_and(|&t| (0..=1).contains(&(tick - t)))
        });
    if !at_block
        && let Some(player) = host.player(player_uuid)
        && items::catalyze(host, player, &held_id)
    {
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    let sneaking = host
        .player(player_uuid)
        .and_then(|p| p.is_secondary_use_active(&*host))
        .unwrap_or(false);
    if held_id == crate::plunger::ITEM {
        if !at_block {
            plunger::click(host, player_uuid);
        }
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    if !at_block
        && held_id == "simulated:creative_physics_staff"
        && finish_staff_grab(host, player_uuid, sneaking)
    {
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    if !at_block
        && held_id != "simulated:honey_glue"
        && try_interact_vessel(host, player_uuid, None, &held_id)
    {
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    if !at_block && held_id == crate::rope::COUPLING && sneaking && rope::cancel(host, player_uuid)
    {
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    if !at_block && held_id == spring::BLOCK && sneaking && spring::cancel(host, player_uuid) {
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    if held_id != "simulated:creative_physics_staff" && held_id != "create:wrench" {
        return Flow::Continue;
    }
    if !sneaking {
        return Flow::Continue;
    }
    let active_vid = lock().pilots.get(&player_uuid).copied();
    if let Some(vid) = active_vid {
        if let Err(err) = disassemble_vessel(host, vid, Some(player_uuid)) {
            tell_error(host, player_uuid, err);
        }
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    }
    Flow::Continue
}

fn vessel_active(
    host: &dyn ServerHost,
    level: mod_api::LevelRef,
    body: &RigidContraption,
    bottom: i32,
    height: i32,
) -> bool {
    let mut pos = body.position.map(|v| v.floor() as i32);
    pos[1] = pos[1].clamp(bottom, bottom + height - 1);
    level.is_loaded(host, pos) && level.block_state(host, pos).is_some()
}

pub(crate) fn level_tick(host: &mut dyn ServerHost, level: mod_api::LevelRef) {
    if !WORLD_RUNNING.load(Ordering::Relaxed) {
        return;
    }
    let dimension = host.dimension();
    let Some((bottom, height)) = level.height(&*host) else {
        return;
    };
    let build_height = bottom..bottom.saturating_add(height);
    aviate::hose_returns::tick(host, level, dimension);
    auger::ground::tick(host, level);
    burner::tick(host, level, dimension);
    gust::tick(host, level, dimension);
    items::tick(host, level, dimension, bottom, height);
    tires::migrate_landed(host, level, dimension);
    swivel::tick(host, level, dimension);
    merging::tick(host, level, dimension, bottom, height);
    let springs = spring::tick(host, level, dimension, bottom, height);
    plunger::tick(host, level, dimension, bottom, height);
    let mut dock_steps = Vec::new();
    let mut docks = dock::prepare(host, level, dimension, &mut dock_steps);
    merging::constrain(&mut docks, dimension);

    typewriter::tick(host, dimension);

    // Resolve air states once per tick so build_terrain_colliders skips air without hitting block_shape.
    let air_states: Vec<_> = ["minecraft:air", "minecraft:cave_air", "minecraft:void_air"]
        .into_iter()
        .filter_map(|id| host.block_state_id(id))
        .collect();

    let riders = lock().expire_passengers(&dimension, |uuid| {
        host.player(uuid)
            .is_some_and(|p| player_dim(host, p) == dimension)
    });
    for update in riders {
        broadcast_msg(host, &update);
    }
    let departures = lock().expire_controls(&dimension, |uuid| {
        host.player(uuid)
            .is_some_and(|p| player_dim(host, p) == dimension)
    });
    for (uuid, snap) in departures {
        broadcast_msg(host, &ServerMsg::Snapshot(snap));
        send_to_player(host, uuid, &ServerMsg::SetLocalPilot(0));
    }

    // Validate active grabs and compute world pull targets.
    let mut dropped_grabs: Vec<u128> = Vec::new();
    let mut grab_targets: HashMap<u64, (u128, GrabTarget)> = HashMap::new();
    let mut handle_targets: HashMap<u64, usize> = HashMap::new();
    {
        let mut s = lock();
        let mut to_remove = Vec::new();
        for (&player_uuid, grab) in &s.grabs {
            let Some(v) = s.vessels.get(&grab.vessel_id) else {
                to_remove.push(player_uuid);
                continue;
            };
            if v.dimension != dimension {
                continue;
            }
            let Some(player) = host.player(player_uuid) else {
                to_remove.push(player_uuid);
                continue;
            };
            let invalid_handle = grab.handle_index.is_some_and(|index| {
                !v.body
                    .blocks
                    .get(index)
                    .is_some_and(|cell| aeronautics_physics::handle::is_handle(&cell.id))
            });
            let missing_staff = grab.handle_index.is_none()
                && held_item_id(&*host, player) != "simulated:creative_physics_staff";
            if player_dim(host, player) != dimension
                || s.pilots.contains_key(&player_uuid)
                || s.passengers.contains_key(&player_uuid)
                || invalid_handle
                || missing_staff
            {
                to_remove.push(player_uuid);
                continue;
            }
            let Some((eye, look)) = crate::interact::player_eye_and_look(&*host, player) else {
                to_remove.push(player_uuid);
                continue;
            };
            let vcenter = v.body.local_to_world(v.body.mass.center_of_mass);
            if v_len(v_sub(eye, vcenter)) > 24.0 {
                to_remove.push(player_uuid);
                continue;
            }
            grab_targets.insert(
                grab.vessel_id,
                (
                    player_uuid,
                    GrabTarget {
                        target_world: v_add(eye, v_scale(look, grab.hold_dist)),
                        grab_local: grab.grab_local,
                    },
                ),
            );
            if let Some(block_index) = grab.handle_index {
                handle_targets.insert(grab.vessel_id, block_index);
            }
        }
        for u in to_remove {
            if let Some(g) = s.grabs.remove(&u)
                && let Some(v) = s.vessels.get_mut(&g.vessel_id)
            {
                v.last_broadcast_grab = Some(u128::MAX);
            }
            dropped_grabs.push(u);
        }
    }
    for u in dropped_grabs {
        send_to_player(host, u, &ServerMsg::SetLocalGrab(0));
    }

    struct Moving {
        body: RigidContraption,
        machines: sublevel::Batch,
        previous: (Vec3, Quat),
        swivel: Option<aeronautics_physics::SwivelDrive>,
        telemetry: StepTelemetry,
        grabbed_by: Option<u128>,
        handle_index: Option<usize>,
    }
    let mut moving: Vec<_> = {
        let s = lock();
        s.vessels
            .values()
            .filter(|v| v.dimension == dimension)
            .filter(|v| vessel_active(&*host, level, &v.body, bottom, height))
            .map(|v| {
                let vid = v.body.id;
                let grab = grab_targets.get(&vid);
                Moving {
                    machines: sublevel::Batch::capture(v),
                    previous: (v.body.position, v.body.orientation),
                    body: v.body.clone(),
                    swivel: v.bearing_drive,
                    telemetry: v.telemetry,
                    grabbed_by: grab
                        .filter(|_| !handle_targets.contains_key(&vid))
                        .map(|&(u, _)| u),
                    handle_index: handle_targets.get(&vid).copied(),
                }
            })
            .collect()
    };
    moving.sort_unstable_by_key(|v| v.body.id);

    // The moving part occupies air until the separate head appears. Never
    // replace a real block placed in front of a retracting connector.
    let mut terrain = HashMap::<Pos, Option<std::rc::Rc<[[f64; 6]]>>>::new();
    for (pos, boxes) in docks.ground_shapes() {
        if !boxes.is_empty()
            && level
                .block_state(&*host, pos)
                .is_some_and(|state| air_states.contains(&state))
        {
            terrain.insert(pos, Some(std::rc::Rc::from(boxes)));
        }
    }
    let terrain = std::cell::RefCell::new(terrain);
    let empty: std::rc::Rc<[[f64; 6]]> = std::rc::Rc::from([]);

    let step_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        for m in &mut moving {
            for cell in &mut m.body.blocks {
                aeronautics_physics::handle::set_active(cell, false);
            }
            if let Some(index) = m.handle_index
                && let Some(cell) = m.body.blocks.get_mut(index)
            {
                aeronautics_physics::handle::set_active(cell, true);
            }
            sublevel::sample_water(&mut m.body, &*host, level);
            aeronautics_physics::rapier_world::prepare_onboard(&mut m.body, m.swivel);
            m.machines.sample_steam(&mut m.body);
        }
        let cables = rope::tick(host, level, dimension, bottom, height, |id, pos| {
            moving
                .binary_search_by_key(&id, |v| v.body.id)
                .ok()
                .and_then(|i| moving[i].body.onboard.solution.speeds.get(&pos).copied())
                .unwrap_or(0.)
        });
        // Include the damping impulses that rope::tick just deposited.
        let drives: Vec<_> = {
            let mut state = lock();
            moving
                .iter()
                .map(|m| {
                    let id = m.body.id;
                    let grab = grab_targets.get(&id).map(|(_, g)| *g);
                    state
                        .vessels
                        .get_mut(&id)
                        .map(|v| v.take_drive(grab))
                        .unwrap_or_default()
                })
                .collect()
        };
        let mut refs: Vec<&mut RigidContraption> = moving.iter_mut().map(|m| &mut m.body).collect();
        let shapes = |pos: Pos| {
            if !build_height.contains(&pos[1]) {
                return empty.clone();
            }
            terrain
                .borrow_mut()
                .entry(pos)
                .or_insert_with(|| {
                    let state = level.block_state(&*host, pos)?;
                    if air_states.contains(&state) {
                        return Some(empty.clone());
                    }
                    let boxes = level.block_shape(
                        &*host,
                        state,
                        pos,
                        mod_api::BlockShapeKind::Collision,
                    )?;
                    Some(boxes.into())
                })
                .clone()
                .unwrap_or_else(|| empty.clone())
        };
        let magnets = magnet::take_ground(host, level);
        aeronautics_physics::rapier_world::step_prepared_with_surfaces(
            &mut refs,
            &drives,
            &mut docks,
            &cables,
            &springs,
            &magnets,
            0.05,
            &shapes,
            &|pos| tires::terrain_friction(host, level, pos),
        )
    }));
    let telemetries = match step_result {
        Ok(t) => t,
        Err(_) => {
            log::error!("Aeronautics: caught physics step panic in {dimension}; skipping tick");
            return;
        }
    };
    dock::publish(host, level, dimension, &mut docks);
    for (m, t) in moving.iter_mut().zip(telemetries) {
        m.telemetry = t;
    }
    let tick = level.game_time(&*host).unwrap_or(0) as u64;
    // Cast against a single post-physics view of the entire dimension. No hull is
    // cloned, and a receiver never depends on the iteration order of the vessels.
    let rays: Vec<_> = {
        let vessels: Vec<_> = moving.iter().map(|v| (v.body.id, &v.body)).collect();
        moving
            .iter()
            .map(|v| v.machines.sample_optics(host, level, &v.body, &vessels))
            .collect()
    };
    let pointers: Vec<_> = rays.iter().flat_map(optics::VesselRays::readings).collect();
    optics::publish_onboard_pointers(dimension, pointers.clone());
    for (mut v, rays) in moving.into_iter().zip(rays) {
        let id = v.body.id;
        let changes = v
            .machines
            .tick_with_optics(host, &mut v.body, &rays, &pointers);
        let mining = v.body.blocks.iter().any(|b| b.id == borehead::BEARING);
        crate::fx::tick_vessel_fx(host, level, &v.body, tick);
        if v.grabbed_by.is_some() {
            crate::fx::tick_grab_fx(host, level, &v.body, tick);
        }
        let mut to_broadcast = None;
        let mut geometry = None;
        let mut instruments = None;
        let mut cargo_updates = Vec::new();
        let mut dock_sounds = Vec::new();
        let mut hose_pulses = Vec::new();
        let (hull, pose_snap, rotor_angles, gyro_axes) = {
            let mut s = lock();
            if let Ok(batch) = &changes
                && let Some(first) = batch.first_removal()
            {
                s.viewers
                    .retain(|_, (vessel, i)| *vessel != id || *i < first);
            }
            let watching: Vec<_> = s
                .viewers
                .iter()
                .filter_map(|(&uuid, &(id, i))| (id == v.body.id).then_some((uuid, i)))
                .collect();
            let Some(active) = s.vessels.get_mut(&v.body.id) else {
                continue;
            };
            let cannon_changed = changes
                .as_ref()
                .is_ok_and(|batch| batch.updates_cannon(&v.body));
            let rpm_changed = active.body.onboard.drives != v.body.onboard.drives
                || active.body.blade_rpms != v.body.blade_rpms;
            let stroke_changed = active
                .body
                .blocks
                .iter()
                .zip(&v.body.blocks)
                .any(|(old, new)| {
                    old.machine.as_ref().and_then(|m| m.stroke)
                        != new.machine.as_ref().and_then(|m| m.stroke)
                });
            // A fuel change can leave the block lit while changing the overlay and cadence.
            let heat_changed = active.body.blocks.iter().zip(&v.body.blocks).any(|(a, b)| {
                a.machine.as_ref().map(|m| m.generated) != b.machine.as_ref().map(|m| m.generated)
                    && portable_engine::handles(&a.id)
            });
            let solution_changed = active.body.onboard.solution != v.body.onboard.solution;
            let previous_steps = dock_steps.len();
            let tip_changed =
                dock::motion(&active.body, &v.body, &mut dock_sounds, &mut dock_steps);
            let piston_moved = dock_steps.len() != previous_steps;
            active.body = v.body;
            let mut changed = match changes {
                Ok(mut batch) => {
                    if batch.first_removal().is_none() {
                        hose_pulses = std::mem::take(&mut batch.hose_pulses);
                    }
                    batch.apply(active)
                }
                Err(_) => {
                    if tick % 200 == 0 {
                        log::error!("Aeronautics: invalid machine cargo on vessel {}", id);
                    }
                    false
                }
            };
            let dock_changed =
                dock::update_cargo(&mut active.cargo, &mut active.body) || tip_changed;
            changed |= dock_changed;
            if changed
                || rpm_changed
                || stroke_changed
                || solution_changed
                || (!active.body.onboard.solution.speeds.is_empty() && tick % 40 == 0)
            {
                instruments = Some(sublevel::instruments(&active.body));
            }
            active.telemetry = v.telemetry;
            if tick % 5 == 0 {
                for (uuid, i) in watching {
                    if let Some(cargo) = active.cargo.get(i) {
                        let pos = active.body.local_to_world(
                            active.body.blocks[i].local.map(|a| f64::from(a) + 0.5),
                        );
                        cargo_updates.push((
                            uuid,
                            pos,
                            ServerMsg::CargoUpdate {
                                vessel_id: active.body.id,
                                block_index: i as u32,
                                revision: cargo.revision,
                                slots: cargo.read_items(),
                                player: None,
                            },
                        ));
                    }
                }
            }
            if changed || heat_changed {
                let snapshot = active.snapshot(v.grabbed_by);
                if dock_changed || piston_moved {
                    active.hull = Some(Arc::new(crate::entity_collision::Hull::new(&snapshot)));
                }
                geometry = Some(snapshot);
            } else if piston_moved {
                // Rebuild locally below. Clients already receive the step delta.
                active.hull = None;
            }

            let pos_delta = v_len(v_sub(active.body.position, active.last_broadcast_pos));
            let ori_dot = (0..4)
                .map(|i| active.body.orientation[i] * active.last_broadcast_ori[i])
                .sum::<f64>()
                .abs()
                .min(1.0);
            let ori_delta = 1.0 - ori_dot;
            let prop_delta = (active.body.propeller_angle - active.last_broadcast_prop).abs();
            let grab_changed = active.last_broadcast_grab != v.grabbed_by;
            let vel_len = v_len(active.body.velocity);
            let due_heartbeat = tick.saturating_sub(active.last_broadcast_tick) >= 40;
            if pos_delta > 1e-4
                || ori_delta > 1e-6
                || prop_delta > 1e-3
                || vel_len > 1e-2
                || grab_changed
                || rpm_changed
                || (cannon_changed && !changed)
                || due_heartbeat
            {
                active.last_broadcast_pos = active.body.position;
                active.last_broadcast_ori = active.body.orientation;
                active.last_broadcast_prop = active.body.propeller_angle;
                active.last_broadcast_grab = v.grabbed_by;
                active.last_broadcast_tick = tick;
                to_broadcast = Some(active.pose_update(v.grabbed_by));
            }
            let hull = active.ensure_hull(v.grabbed_by);
            let snap = active.pose_only_snapshot(v.grabbed_by);
            let angles = if hull.has_rotors() {
                active
                    .body
                    .rotor_angles
                    .iter()
                    .map(|&(pos, angle)| (pos, angle, active.body.blade_rpm(pos).unwrap_or(0.)))
                    .collect()
            } else {
                Vec::new()
            };
            (hull, snap, angles, active.body.gyro_axes.clone())
        };
        for (at, extended) in dock_sounds {
            dock::extension_sound(host, level, at, extended);
        }
        let _ = auger::tick(host, id);
        if mining {
            let changed = borehead::tick(host, level, id, &build_height, &air_states);
            if changed || instruments.is_some() {
                instruments = lock()
                    .vessels
                    .get(&id)
                    .map(|v| sublevel::instruments(&v.body));
            }
        }
        crate::entity_collision::server_pass_with_hull(
            host,
            level,
            &hull,
            &pose_snap,
            v.previous,
            &rotor_angles,
            &gyro_axes,
        );
        if let Some(snap) = geometry {
            broadcast_msg(host, &ServerMsg::Snapshot(snap));
        }
        if !hose_pulses.is_empty() {
            broadcast_msg(
                host,
                &ServerMsg::HoseFlow {
                    vessel_id: id,
                    links: hose_pulses,
                },
            );
        }
        if let Some(msg) = instruments {
            broadcast_msg(host, &msg);
        }
        for (uuid, pos, msg) in cargo_updates {
            if let Some(player) = host.player(uuid)
                && player_dim(host, player) == dimension
                && player
                    .entity()
                    .position(&*host)
                    .is_some_and(|p| v_len(v_sub(p, pos)) <= 12.)
            {
                send_to_player(host, uuid, &msg);
            } else {
                lock().viewers.remove(&uuid);
            }
        }
        if let Some(upd) = to_broadcast {
            broadcast_msg(host, &ServerMsg::PoseUpdate(upd));
        }
    }
    dock::sync_motion(host, dimension, &mut dock_steps);
    if tick % 5 == 0 {
        receiver::sync_editors(host, dimension);
    }
}

pub(crate) fn register_commands(commands: &mut Vec<GameCommand>) {
    for (usage, level) in USAGES {
        commands.push(if level == 0 {
            GameCommand::new(usage)
        } else {
            GameCommand::op(usage, level)
        });
    }
}

pub(crate) fn run_mod_command(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    invocation: &CommandInvocation,
) -> Flow {
    if invocation.literals.first().map(String::as_str) != Some("aero") {
        return Flow::Continue;
    }
    let CommandSource::Player { player, .. } = source else {
        let _ = host
            .commands()
            .feedback(Text::literal("Jalankan /aero sebagai pemain."));
        return Flow::Cancel;
    };
    let uuid = player.uuid();
    let sub = invocation
        .literals
        .get(1)
        .map(String::as_str)
        .unwrap_or("help");
    let reply = match sub {
        "assemble" => {
            let dim = player_dim(host, *player);
            if let Some(pos) = player.entity().position(host) {
                let target = [
                    pos[0].floor() as i32,
                    (pos[1] - 1.0).floor() as i32,
                    pos[2].floor() as i32,
                ];
                match assemble_at(host, &dim, target, None) {
                    Ok((id, count)) => {
                        let _ = host.commands().feedback(assembled(id, count));
                        return Flow::Cancel;
                    }
                    Err(e) => {
                        let _ = host.commands().feedback(e);
                        return Flow::Cancel;
                    }
                }
            } else {
                "Posisi pemain tidak terbaca.".to_owned()
            }
        }
        "land" => {
            let dim = player_dim(host, *player);
            let ppos = player.entity().position(host);
            let vid = find_land_vessel(uuid, &dim, ppos);
            match vid {
                Some(id) => match disassemble_vessel(host, id, Some(uuid)) {
                    Ok(c) => format!("Kendaraan #{id} mendarat ({c} blok)."),
                    Err(e) => {
                        let _ = host.commands().feedback(e);
                        return Flow::Cancel;
                    }
                },
                None => "Tidak ada kendaraan aktif.".to_owned(),
            }
        }
        "pilot" => {
            let current = {
                let s = lock();
                s.pilots
                    .get(&uuid)
                    .copied()
                    .or_else(|| s.passengers.get(&uuid).map(|r| r.0))
                    .unwrap_or(0)
            };
            pilot::request(host, uuid, current);
            String::new()
        }
        "status" => {
            let s = lock();
            if let Some(vid) = s.pilots.get(&uuid).copied()
                && let Some(v) = s.vessels.get(&vid)
            {
                let t = &v.telemetry;
                format!(
                    "Kapal #{vid}: {} blok | ALT {:.1}m | SPD {:.1} m/s | LIFT {:.2}x | Grounded={}",
                    v.body.blocks.len(),
                    t.altitude,
                    t.speed_mps,
                    t.lift_ratio,
                    t.grounded
                )
            } else {
                format!("Total kendaraan aktif di server: {}", s.vessels.len())
            }
        }
        _ => "Create Aeronautics: /aero assemble | /aero pilot | /aero land | /aero status"
            .to_owned(),
    };
    if !reply.is_empty() {
        let _ = host.commands().feedback(Text::literal(reply));
    }
    Flow::Cancel
}

fn find_land_vessel(player_uuid: u128, dim: &str, player_pos: Option<Vec3>) -> Option<u64> {
    let s = lock();
    if let Some(&vid) = s.pilots.get(&player_uuid) {
        return Some(vid);
    }
    let ppos = player_pos?;
    s.vessels
        .values()
        .filter(|v| {
            v.dimension == dim && v.pilot.is_none() && v_len(v_sub(ppos, v.body.position)) <= 14.
        })
        .min_by(|a, b| {
            v_len(v_sub(ppos, a.body.position)).total_cmp(&v_len(v_sub(ppos, b.body.position)))
        })
        .map(|v| v.body.id)
}

pub(crate) fn resize_glue_zone(
    zone: [Pos; 2],
    axis: usize,
    positive: bool,
    delta: i32,
) -> Option<[Pos; 2]> {
    if axis >= 3 || delta == 0 {
        return None;
    }
    let step = delta.signum();
    let mut lo = [0, 1, 2].map(|i| zone[0][i].min(zone[1][i]));
    let mut hi = [0, 1, 2].map(|i| zone[0][i].max(zone[1][i]));
    if positive {
        hi[axis] += step;
    } else {
        lo[axis] -= step;
    }
    let span = hi[axis] - lo[axis] + 1;
    if !(1..=32).contains(&span) {
        return None;
    }
    Some([lo, hi])
}

pub(crate) fn toggle_onboard_block_state(
    block_id: &str,
    state_str: &str,
) -> Option<(String, bool, &'static str, f32)> {
    let mut st = CreateState::parse(state_str);
    if inductor::timed(&block_id) {
        let (inverted, pitch) = inductor::toggle(&mut st);
        return Some((st.text(), inverted, inductor::CLICK, pitch));
    }
    if block_id == "minecraft:comparator" {
        let subtract = match st.get("mode")? {
            "compare" => true,
            "subtract" => false,
            _ => return None,
        };
        st.set("mode", if subtract { "subtract" } else { "compare" });
        return Some((
            st.text(),
            subtract,
            "minecraft:block.comparator.click",
            if subtract { 0.55 } else { 0.5 },
        ));
    }
    if crate::interact::reversible_propeller(block_id) {
        let next = !st.flag("reversed");
        st.set("reversed", if next { "true" } else { "false" });
        return Some((
            st.text(),
            next,
            "minecraft:block.lever.click",
            if next { 0.65 } else { 0.5 },
        ));
    }
    if matches!(block_id, "minecraft:lever" | "simulated:throttle_lever")
        || block_id.ends_with("_button")
    {
        let next = !st.flag("powered");
        st.set("powered", if next { "true" } else { "false" });
        return Some((
            st.text(),
            next,
            "minecraft:block.lever.click",
            if next { 0.65 } else { 0.5 },
        ));
    }
    if !matches!(block_id, "minecraft:iron_door" | "minecraft:iron_trapdoor")
        && (block_id.ends_with("_door")
            || block_id.ends_with("_trapdoor")
            || block_id.ends_with("_fence_gate"))
    {
        let next = !st.flag("open");
        st.set("open", if next { "true" } else { "false" });
        let snd = if next {
            "minecraft:block.wooden_door.open"
        } else {
            "minecraft:block.wooden_door.close"
        };
        return Some((st.text(), next, snd, 1.0));
    }
    if matches!(
        block_id,
        "minecraft:redstone_lamp" | "minecraft:copper_bulb"
    ) {
        let next = !st.flag("lit");
        st.set("lit", if next { "true" } else { "false" });
        return Some((
            st.text(),
            next,
            "minecraft:block.lever.click",
            if next { 1.1 } else { 0.8 },
        ));
    }
    None
}

fn on_glue_resize(host: &mut dyn ServerHost, player_uuid: u128, scroll_dir: f32) {
    if scroll_dir.abs() < 0.1 || lock().smart.contains_key(&player_uuid) {
        return;
    }
    let Some(player) = host.player(player_uuid) else {
        return;
    };
    if !crate::glue::holding(host, player) {
        return;
    }
    let dim = player_dim(host, player);
    let Some((eye, look)) = pilot::eye_and_look(&*host, player) else {
        return;
    };
    let mut axis = 0_usize;
    if look[1].abs() > look[axis].abs() {
        axis = 1;
    }
    if look[2].abs() > look[axis].abs() {
        axis = 2;
    }
    let positive = look[axis] >= 0.0;
    let delta = if scroll_dir > 0.0 { 1 } else { -1 };

    let mut updated_info: Option<([Pos; 2], [i32; 3])> = None;
    let mut blocked_save = false;
    {
        let mut s = lock();
        if !s.loaded {
            blocked_save = true;
        } else if let Some(zones) = s.glued_boxes.get_mut(&dim) {
            // Find the zone along look ray (sampling 0.5..=8.0) or nearest zone center within 7 blocks.
            let mut target_idx: Option<usize> = None;
            for step in 1..=16 {
                let d = f64::from(step) * 0.5;
                let cell = [
                    (eye[0] + look[0] * d).floor() as i32,
                    (eye[1] + look[1] * d).floor() as i32,
                    (eye[2] + look[2] * d).floor() as i32,
                ];
                if let Some(i) = zones
                    .iter()
                    .rposition(|[a, b]| GlueBox::span(*a, *b).contains(cell))
                {
                    target_idx = Some(i);
                    break;
                }
            }
            if target_idx.is_none() {
                target_idx = zones
                    .iter()
                    .enumerate()
                    .filter_map(|(i, [a, b])| {
                        let c = [0, 1, 2].map(|k| (f64::from(a[k] + b[k]) + 1.0) * 0.5);
                        let dist = v_len(v_sub(c, eye));
                        (dist <= 7.5).then_some((i, dist))
                    })
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(i, _)| i);
            }
            if let Some(idx) = target_idx
                && let Some(resized) = resize_glue_zone(zones[idx], axis, positive, delta)
            {
                if honey::edit(host, &mut s, &dim, |parts| {
                    parts.remove(idx);
                    honey::add(parts, resized);
                })
                .is_err()
                {
                    blocked_save = true;
                }
                let dims = [0, 1, 2].map(|k| resized[1][k] - resized[0][k] + 1);
                updated_info = Some((resized, dims));
            }
        }
    }
    if blocked_save {
        tell_error(host, player_uuid, error("save"));
        return;
    }
    if let Some(([lo, hi], dims)) = updated_info {
        let mid = [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2);
        if let Some(level) = host.level(&dim) {
            crate::glue::effect(host, level, mid);
            let _ = level.play_sound(
                host,
                "minecraft:block.honey_block.slide",
                [
                    f64::from(mid[0]) + 0.5,
                    f64::from(mid[1]) + 0.5,
                    f64::from(mid[2]) + 0.5,
                ],
                SoundSource::Blocks,
                0.7,
                if delta > 0 { 1.15 } else { 0.85 },
            );
        }
        send_glue_view(host, player_uuid);
        tell(
            host,
            player_uuid,
            &format!(
                "Zona Honey Glue diubah ke {}x{}x{} blok.",
                dims[0], dims[1], dims[2]
            ),
        );
    }
}

#[cfg(test)]
static TEST_STATE: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod transfer_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use aeronautics_physics::RigidContraption;

    #[test]
    fn only_reciprocal_hoses_with_live_ports_leave_as_snapshot_extras() {
        use mod_api::{Compound, Tag};
        let blocks = vec![
            BlockCell::new([0; 3], "create_aviate:radiator", Facing::East),
            BlockCell::new([2, 0, 0], "create_aviate:wire_hook", Facing::East),
            BlockCell::new([2, 1, 0], "create_aviate:inline_engine", Facing::East),
        ];
        let mut cargo: Vec<CargoBlock> = blocks
            .iter()
            .map(|cell| serde_json::from_value(serde_json::json!({"state": cell.id})).unwrap())
            .collect();
        let body = RigidContraption::from_blocks(19, [0.; 3], blocks);
        let mut snap = snapshot_from(&body, "minecraft:overworld", None, StepTelemetry::default());
        let plain = ServerMsg::Snapshot(snap.clone());
        assert!(snapshot_extras(&plain).next().is_none());
        cargo[0]
            .replace_data(&Compound::from([(
                "TachyonHose1".into(),
                Tag::IntArray(vec![2, 0, 0, 0]),
            )]))
            .unwrap();
        assert!(hose_visuals(&body.blocks, &cargo).is_empty());
        cargo[1]
            .replace_data(&Compound::from([
                ("TachyonHose0".into(), Tag::IntArray(vec![-2, 0, 0, 1])),
                ("TachyonHose1".into(), Tag::IntArray(vec![0, 1, 0, 7])),
            ]))
            .unwrap();
        let mut engine =
            Compound::from([("TachyonHose7".into(), Tag::IntArray(vec![0, -1, 0, 1]))]);
        cargo[2].replace_data(&engine).unwrap();
        assert_eq!(hose_visuals(&body.blocks, &cargo), vec![(0, 1)]);
        engine.insert("EngineManifold".into(), Tag::Byte(1));
        cargo[2].replace_data(&engine).unwrap();
        snap.hose_visuals = hose_visuals(&body.blocks, &cargo);
        let connected = ServerMsg::Snapshot(snap);
        assert_eq!(connected.encode(), plain.encode());
        let extras: Vec<_> = snapshot_extras(&connected).collect();
        assert_eq!(extras.len(), 1);
        assert_eq!(
            ServerMsg::decode(&extras[0]),
            Some(ServerMsg::HoseVisuals {
                vessel_id: 19,
                links: vec![(0, 1), (1, 2)]
            })
        );
    }

    #[test]
    fn altitude_sensor_thresholds_keep_defaults_and_explicit_zero() {
        let mut cell = aeronautics_physics::BlockCell::new(
            [0, 0, 0],
            "simulated:altitude_sensor",
            Facing::North,
        );
        assert_eq!(altitude_sensor_thresholds(&cell), (64, 256));

        cell.altitude_min = 0.0;
        cell.altitude_min_set = true;
        cell.altitude_max = 8.0;
        cell.altitude_max_set = true;
        assert_eq!(altitude_sensor_thresholds(&cell), (0, 8));
    }

    #[test]
    fn unbound_typewriter_keys_click_only_on_press_and_release() {
        let mut cell = aeronautics_physics::BlockCell::new(
            [0; 3],
            "simulated:linked_typewriter",
            Facing::North,
        );
        assert_eq!(typewriter_transition(&mut cell, 3, false), None);
        assert_eq!(
            typewriter_transition(&mut cell, 3, true),
            Some("simulated:block.linked_typewriter.tap")
        );
        assert_eq!(typewriter_transition(&mut cell, 3, true), None);
        assert_eq!(cell.typewriter_pressed, [3]);
        assert_eq!(
            typewriter_transition(&mut cell, 3, false),
            Some("simulated:block.linked_typewriter.untap")
        );
        assert_eq!(typewriter_transition(&mut cell, 3, false), None);
        assert!(cell.typewriter_pressed.is_empty());
    }

    #[test]
    fn typewriter_frequencies_pad_to_every_key() {
        let mut cell = aeronautics_physics::BlockCell::new(
            [0, 0, 0],
            "simulated:linked_typewriter",
            Facing::North,
        );
        let padded = typewriter_frequencies_of(&cell);
        assert_eq!(padded.len(), crate::net::TYPEWRITER_KEYS.len());
        assert!(
            padded
                .iter()
                .all(|pair| pair.iter().all(|id| id.is_empty()))
        );

        cell.typewriter_frequencies = vec![["minecraft:redstone".into(), String::new()]];
        let padded = typewriter_frequencies_of(&cell);
        assert_eq!(padded[0], ["minecraft:redstone".to_owned(), String::new()]);
        assert_eq!(link_level_of("minecraft:the_nether"), 1);
        assert_eq!(link_level_of("minecraft:the_end"), 2);
        assert_eq!(link_level_of("minecraft:overworld"), 0);
    }

    #[test]
    fn find_land_vessel_for_non_pilot_does_not_deadlock() {
        let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
        clear();
        let body = RigidContraption::from_blocks(42, [10.0, 70.0, -5.0], Vec::new());
        lock().vessels.insert(
            42,
            ActiveVessel {
                dimension: "minecraft:overworld".to_owned(),
                name: String::new(),
                body,
                bearing: None,
                bearing_drive: None,
                boreheads: Default::default(),
                cargo: Vec::new(),
                local_tanks: true,
                glue: Vec::new(),
                super_glue: Vec::new(),
                merge_end: None,
                telemetry: StepTelemetry::default(),
                pilot: None,
                pilot_seat: None,
                last_input: PilotInput::default(),
                input_lifetime: 0,
                hull: None,
                pending_impulse: [0.0; 3],
                pending_ang_impulse: [0.0; 3],
                recoil: Default::default(),
                last_broadcast_pos: [10.0, 70.0, -5.0],
                last_broadcast_ori: [1.0, 0.0, 0.0, 0.0],
                last_broadcast_prop: 0.0,
                last_broadcast_tick: 0,
                last_broadcast_grab: None,
            },
        );
        let found = find_land_vessel(999, "minecraft:overworld", Some([12.0, 70.0, -4.0]));
        assert_eq!(found, Some(42));
        clear();
    }

    #[test]
    fn world_running_flag_tracks_freeze_and_resets_on_clear() {
        let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
        clear();
        assert!(WORLD_RUNNING.load(Ordering::Relaxed));
        set_world_running(false);
        assert!(!WORLD_RUNNING.load(Ordering::Relaxed));
        clear();
        assert!(WORLD_RUNNING.load(Ordering::Relaxed));
    }

    #[test]
    fn staff_impulse_and_empty_shape_fallback_step_cleanly() {
        let mut grass =
            aeronautics_physics::BlockCell::new([0, 0, 0], "minecraft:short_grass", Facing::North);
        grass.shape = Some(Vec::new());
        let mut body = RigidContraption::from_blocks(99, [0.0, 64.0, 0.0], vec![grass]);
        let floor = |p: Pos| -> &[[f64; 6]] {
            if p[1] <= 63 {
                &[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]
            } else {
                &[]
            }
        };
        let drive = VesselDrive {
            impulse_linear: [10.0 * body.mass.total_mass, 2.0 * body.mass.total_mass, 0.0],
            ..Default::default()
        };
        let mut bodies = [&mut body];
        aeronautics_physics::step_vessels_with_drives(&mut bodies, &[drive], 0.05, &floor);
        assert!(body.velocity[0] > 5.0 && body.position[0] > 0.2);
        assert!(body.position[1] >= 63.9);
    }

    #[test]
    fn honey_glue_zone_resize_expands_shrinks_and_clamps() {
        let z = [[0, 64, 0], [1, 65, 1]];
        let bigger = resize_glue_zone(z, 0, true, 1).expect("expand +X");
        assert_eq!(bigger, [[0, 64, 0], [2, 65, 1]]);
        let smaller = resize_glue_zone(bigger, 0, true, -1).expect("shrink +X");
        assert_eq!(smaller, z);
        // Shrinking a 1-block thin axis below 1 is refused cleanly.
        assert!(resize_glue_zone([[0, 64, 0], [0, 64, 0]], 1, false, -1).is_none());
        // Growing past 32 blocks per side is refused cleanly.
        assert!(resize_glue_zone([[0, 64, 0], [31, 64, 0]], 0, true, 1).is_none());
    }

    #[test]
    fn onboard_toggle_flips_lever_door_and_lamp_states() {
        let (s1, on, _, _) = toggle_onboard_block_state(
            "minecraft:lever",
            "minecraft:lever[face=floor,facing=north,powered=false]",
        )
        .expect("lever toggles");
        assert!(on && s1.contains("powered=true"));
        let (s2, open, _, _) = toggle_onboard_block_state(
            "minecraft:oak_door",
            "minecraft:oak_door[facing=east,half=lower,open=false]",
        )
        .expect("door toggles");
        assert!(open && s2.contains("open=true"));
        let (s3, lit, _, _) = toggle_onboard_block_state(
            "minecraft:redstone_lamp",
            "minecraft:redstone_lamp[lit=false]",
        )
        .expect("lamp toggles");
        assert!(lit && s3.contains("lit=true"));
        assert!(
            toggle_onboard_block_state("minecraft:iron_door", "minecraft:iron_door[open=false]")
                .is_none()
        );
    }

    #[test]
    fn shaft_sign_survives_side_mount_assembly() {
        for (axis, negative, dir) in [
            ("x", false, Facing::East),
            ("x", true, Facing::West),
            ("z", true, Facing::North),
            ("z", false, Facing::South),
        ] {
            assert_eq!(
                parse_state_props(&format!(
                    "aeronautics:smart_propeller[side=true,ceiling={negative},axis={axis}]"
                ))
                .1,
                dir
            );
        }
    }

    #[test]
    fn smart_propeller_ceiling_maps_vertical_facing_and_station_use_respects_tools() {
        let (_, f_up, _, _) =
            parse_state_props("aeronautics:smart_propeller[axis=x,ceiling=false,reversed=false]");
        let (_, f_dn, _, _) =
            parse_state_props("aeronautics:smart_propeller[axis=z,ceiling=true,reversed=true]");
        assert_eq!(f_up, Facing::Up);
        assert_eq!(f_dn, Facing::Down);

        assert!(!board_station("simulated:steering_wheel", "", false, true));
        for station in ["create:white_seat", "create:red_seat"] {
            assert!(!board_station(station, "", false, true));
            assert!(!board_station(station, "", true, true));
            for tool in [
                "minecraft:red_dye",
                "create:wrench",
                "create:super_glue",
                "simulated:honey_glue",
                "simulated:creative_physics_staff",
            ] {
                assert!(!board_station(station, tool, false, true));
            }
        }
        assert!(!board_station("create:red_seat", "", false, false));
        assert!(!board_station("minecraft:stone", "", false, true));
    }

    #[test]
    fn first_impulse_after_loading_an_old_hull_uses_all_inertia_axes() {
        use aeronautics_physics::BlockCell;
        let hull = RigidContraption::from_blocks(
            1,
            [0., 60., 0.],
            [[0, 0, 0], [3, 0, 0], [0, 0, 3]]
                .map(|p| BlockCell::new(p, "minecraft:stone", Facing::Up))
                .into(),
        );
        let mut loaded: RigidContraption =
            serde_json::from_value(serde_json::to_value(&hull).unwrap()).unwrap();
        loaded.ensure_caches();
        let kick = [hull.mass.total_mass / 3., 0., 0.];
        let [x, y, z] = loaded.mass.angular_response(kick);
        // XZ section of the three cubes' inertia per cube mass is [[6.5,3],[3,6.5]].
        assert!((x - 6.5 / 33.25).abs() < 1e-9);
        assert!(y.abs() < 1e-9);
        assert!((z + 3. / 33.25).abs() < 1e-9);
    }

    #[test]
    fn old_vessel_restores_gas_without_spin_and_preserves_both_on_next_save() {
        use aeronautics_physics::BlockCell;
        let mut body = RigidContraption::from_blocks(
            5,
            [0.; 3],
            vec![
                BlockCell::new([0; 3], "aeronautics:adjustable_burner", Facing::Up),
                BlockCell::new([0, 2, 0], "aeronautics:white_envelope", Facing::North),
                BlockCell::new([1, 3, 0], "aeronautics:white_envelope", Facing::North),
                BlockCell::new([2, 0, 0], "aeronautics:wooden_propeller", Facing::East),
            ],
        );
        body.balloons[0].gas_fill = 0.375;
        let mut saved = serde_json::to_value(&body).unwrap();
        saved.as_object_mut().unwrap().remove("blade_rpms");
        saved["balloons"][0]
            .as_object_mut()
            .unwrap()
            .remove("covariance");
        let mut loaded: RigidContraption = serde_json::from_value(saved).unwrap();
        loaded.ensure_caches();
        assert_eq!(loaded.blade_rpm([2, 0, 0]), None);
        assert_eq!(loaded.balloons[0].gas_fill, 0.375);
        assert_eq!(loaded.balloons[0].covariance, [[0.; 3]; 3]);
        loaded.refresh_structure();
        loaded.blade_rpms.push(([2, 0, 0], -86.5));
        let resumed: RigidContraption =
            serde_json::from_slice(&serde_json::to_vec(&loaded).unwrap()).unwrap();
        assert_eq!(resumed.blade_rpm([2, 0, 0]), Some(-86.5));
        assert_eq!(resumed.balloons[0].gas_fill, 0.375);
        assert!((resumed.balloons[0].covariance[0][1] - 1. / 9.).abs() < 1e-10);
    }

    #[test]
    fn physics_assembler_item_places_without_assembling() {
        assert!(!captures_assembly_use(
            "minecraft:oak_planks",
            "simulated:physics_assembler",
            false
        ));
        assert!(captures_assembly_use(
            "simulated:physics_assembler",
            "",
            false
        ));
        assert!(!captures_assembly_use(
            "simulated:physics_assembler",
            "minecraft:oak_planks",
            true
        ));
        assert!(captures_assembly_use(
            "minecraft:stone",
            "simulated:creative_physics_staff",
            false
        ));

        let legacy = r#"{"local":[0,0,0],"id":"minecraft:oak_planks","facing":"North","powered":false,"heat":0,"tire":null}"#;
        let cell: aeronautics_physics::BlockCell =
            serde_json::from_str(legacy).expect("legacy BlockCell serde");
        assert_eq!(cell.suspension_stiffness, 0.0);
        assert_eq!(cell.steering_limit_deg, 0.0);
        assert_eq!(cell.throttle_level, 0.0);
    }
}
