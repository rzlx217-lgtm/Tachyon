//! Create Aeronautics (`aeronautics`, `simulated`, `offroad`) Horizon native runtime for Tachyon.

pub mod assembler;
mod attachment;
mod cabin;
mod config;
mod engine_dye;
mod entity_collision;
mod fx;
mod glue;
mod guide;
mod inductor_panel;
mod interact;
pub mod net;
mod placement;
mod plunger;
mod render;
mod rope;
mod server;
pub mod shapes;
pub mod solid;
mod spring;
pub mod touch;
mod transfer;
mod ui;
pub use attachment::attachment_boxes;
pub use render::dock::dock_distances;
use render::rotor_id;
pub use render::{
    ACTIVE_ASSEMBLER, CANNON_BARREL, CANNON_BELLOW, CANNON_COG, CannonAnimation, SMART_HINGE,
    cannon_base_model, rotor_models, smart_hinge,
};

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use aeronautics_physics::PilotInput;
use mod_api::{
    ClientHost, ClientTickPostEvent, Flow, Hooks, HostSide, IPayloadContext, IPayloadHandler,
    InputKeyEvent, KeyAction, KeyMappingPreEvent, MouseScrollingEvent, MovementInputEvent,
    PayloadBytes, PayloadContextError, PayloadDirection, PayloadHandleError, PayloadId,
    PlayerLoggedInEvent, PlayerLoggedOutEvent, RegisterCommandsEvent, Registrar,
    RegistrationContext, RenderGuiPostEvent, RightClickBlockEvent, RightClickItemEvent,
    RunModCommandEvent, ServerHost, ServerStoppedEvent, ServerStoppingEvent,
    SubmitCustomGeometryEvent,
};

pub const ID: &str = "tachyon_aeronautics";
const CANNON: &str = "aeronautics:mounted_potato_cannon";
pub const VERSION: &str = "0.1.0";

/// The bundled blocks are `simulated:<dye>_nameplate`.
pub fn is_nameplate(id: &str) -> bool {
    id.strip_prefix("simulated:")
        .and_then(|path| path.strip_suffix("_nameplate"))
        .is_some_and(|dye| create_kinetics::belt::DYE_COLORS.contains(&dye))
}

pub use ui::{cancel_value_drag, nameplate_pad_click, nameplate_typing, value_box_open};

fn pilot_station(id: &str) -> bool {
    aeronautics_physics::is_seat(id)
}

/// Static registration record matching `tachyon/content/tachyon_aeronautics/horizon-mod.toml`.
pub const BUILT: mod_api::__private::native::BuiltMod = mod_api::__private::native::BuiltMod {
    id: ID,
    version: VERSION,
    side: mod_api::Side::Both,
};

static LATEST_INPUT: LazyLock<Mutex<PilotInput>> = LazyLock::new(Mutex::default);
static MOUSE_STEER_ANCHOR: LazyLock<Mutex<Option<(f32, f32)>>> = LazyLock::new(Mutex::default);
static SNEAK_DISMOUNT_SENT: AtomicBool = AtomicBool::new(false);
static PENDING_DISMOUNT: AtomicBool = AtomicBool::new(false);
static USE_CLICK_TRACKED: AtomicBool = AtomicBool::new(false);
static BRAKING: AtomicBool = AtomicBool::new(false);

// Client-side only. The server receives the usual bounded control packets and
// its input timeout still clears the controls if the pilot loses connection.
#[derive(Default)]
struct ThrottleHold {
    steps: i8,
    brake_tap: bool,
}

impl ThrottleHold {
    fn step(&mut self, delta: i8) {
        self.steps = self.steps.saturating_add(delta).clamp(-4, 4);
    }

    fn press(&mut self, key: &str) {
        match key {
            "key.keyboard.comma" => self.step(-1),
            "key.keyboard.period" => self.step(1),
            "key.keyboard.b" => {
                self.steps = 0;
                // A press and release can both arrive between movement updates.
                self.brake_tap = true;
            }
            "key.keyboard.v" | "key.keyboard.x" => *self = Self::default(),
            _ => {}
        }
    }

    fn apply(&mut self, packet: Option<&mut net::PilotPacket>, manual: bool) {
        let Some(p) = packet.filter(|p| p.action == net::ACTION_CONTROL) else {
            *self = Self::default();
            return;
        };
        p.input.brake |= std::mem::take(&mut self.brake_tap);
        if p.input.brake {
            self.steps = 0;
            p.input.throttle = 0.;
        } else if manual {
            self.steps = 0;
        } else {
            p.input.throttle = f32::from(self.steps) * 0.25;
        }
    }
}

const ROLL_KEYS: [&str; 2] = ["key.keyboard.q", "key.keyboard.e"];

/// Q and E also drop the held item and open the inventory. A mission cancels
/// those presses, and a canceled key never reads as held, so follow the pair here.
#[derive(Default)]
struct RollHold([bool; 2]);

impl RollHold {
    fn key(&mut self, key: &str, action: KeyAction, flying: bool) {
        let Some(i) = ROLL_KEYS.iter().position(|k| *k == key) else {
            return;
        };
        match action {
            KeyAction::Press => self.0[i] = flying,
            KeyAction::Release => self.0[i] = false,
            _ => {}
        }
    }

    /// `None` for every key that is not part of the pair.
    fn held(&self, key: &str) -> Option<bool> {
        let i = ROLL_KEYS.iter().position(|k| *k == key)?;
        Some(self.0[i])
    }
}

fn roll_hold() -> std::sync::MutexGuard<'static, RollHold> {
    static HOLD: LazyLock<Mutex<RollHold>> = LazyLock::new(Mutex::default);
    HOLD.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// From the countdown until touchdown. On the pad the pilot can still sort cargo.
fn flying(panel: Option<net::FlightPanel>) -> bool {
    panel.is_some_and(|f| f.mode != net::FlightMode::Pad)
}

fn mission_flying() -> bool {
    flying(solid::local_pilot_vessel_id().and_then(solid::flight))
}

/// Only the two vanilla actions that share the roll keys are refused, and only
/// when a roll key made the press. Rebound keys keep working in flight.
fn refuses_press(mapping: &str, roll_key_down: bool, flying: bool) -> bool {
    flying && roll_key_down && matches!(mapping, "key.drop" | "key.inventory")
}

fn throttle_hold() -> std::sync::MutexGuard<'static, ThrottleHold> {
    static HOLD: LazyLock<Mutex<ThrottleHold>> = LazyLock::new(Mutex::default);
    HOLD.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn reset_pilot_inputs() {
    PENDING_DISMOUNT.store(false, Ordering::Relaxed);
    SNEAK_DISMOUNT_SENT.store(false, Ordering::Relaxed);
    BRAKING.store(false, Ordering::Relaxed);
    *roll_hold() = RollHold::default();
    *MOUSE_STEER_ANCHOR
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    *LATEST_INPUT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = PilotInput::default();
    touch::cancel();
}

fn steer(mut input: PilotInput, from: (f32, f32), look: [f32; 2]) -> PilotInput {
    let dyaw = (look[0] - from.0 + 180.).rem_euclid(360.) - 180.;
    let dpitch = look[1] - from.1;
    if dyaw.abs() > 1.75 {
        input.yaw = -dyaw / 35.;
    }
    if dpitch.abs() > 1.5 && input.pitch == 0. {
        input.pitch = -dpitch / 30.;
    }
    input.clamped()
}

fn axis(plus: bool, minus: bool) -> f32 {
    (i8::from(plus) - i8::from(minus)) as f32
}

fn keyboard_controls(
    forward: f32,
    strafe: f32,
    jump: bool,
    down: impl Fn(&str) -> bool,
) -> PilotInput {
    PilotInput {
        throttle: forward,
        yaw: strafe,
        pitch: axis(down("key.keyboard.i"), down("key.keyboard.k")),
        // U/O remain documented legacy bindings. Q/E are the familiar
        // spacecraft roll pair and make a ninety-degree bank discoverable.
        roll: axis(
            down("key.keyboard.u") || down("key.keyboard.q"),
            down("key.keyboard.o") || down("key.keyboard.e"),
        ),
        vertical: axis(
            jump,
            down("key.keyboard.c") || down("key.keyboard.left.control"),
        ),
        brake: down("key.keyboard.b"),
    }
    .clamped()
}

fn merge_controls(keys: PilotInput, pad: PilotInput) -> PilotInput {
    let brake = keys.brake || pad.brake;
    PilotInput {
        throttle: if brake {
            0.
        } else {
            keys.throttle + pad.throttle
        },
        pitch: keys.pitch + pad.pitch,
        yaw: keys.yaw + pad.yaw,
        roll: keys.roll + pad.roll,
        vertical: keys.vertical + pad.vertical,
        brake,
    }
    .clamped()
}

// A passenger may leave their own seat but cannot send helm controls.
fn passenger_packets(id: u64, tap: Option<u8>, dismount: bool) -> [Option<net::PilotPacket>; 2] {
    let exit = dismount || tap == Some(net::ACTION_TOGGLE_PILOT);
    [
        exit.then(|| net::PilotPacket {
            vessel_id: id,
            action: net::ACTION_TOGGLE_PILOT,
            input: PilotInput::default(),
        }),
        None,
    ]
}

#[test]
fn passengers_can_only_request_dismount() {
    for tap in [
        None,
        Some(net::ACTION_CONTROL),
        Some(net::ACTION_DISASSEMBLE),
    ] {
        assert!(
            passenger_packets(42, tap, false)
                .iter()
                .all(Option::is_none)
        );
    }
    for (tap, sneak) in [(Some(net::ACTION_TOGGLE_PILOT), false), (None, true)] {
        let [Some(packet), None] = passenger_packets(42, tap, sneak) else {
            panic!()
        };
        assert_eq!(packet.vessel_id, 42);
        assert_eq!(packet.action, net::ACTION_TOGGLE_PILOT);
    }
}

// A burner tap is independent of the held axes, just like a bracket key.
// Changing seats or disassembling must never send another drive for that seat.
fn pilot_packets(
    pilot: Option<u64>,
    keys: PilotInput,
    pad: PilotInput,
    tap: Option<u8>,
    dismount: bool,
) -> [Option<net::PilotPacket>; 2] {
    let packet = |action, input| net::PilotPacket {
        vessel_id: pilot.unwrap_or(0),
        input,
        action,
    };
    let once = |action| packet(action, PilotInput::default());
    if tap == Some(net::ACTION_TOGGLE_PILOT) || (pilot.is_some() && dismount) {
        return [Some(once(net::ACTION_TOGGLE_PILOT)), None];
    }
    if pilot.is_none() {
        return [None, None];
    }
    if tap == Some(net::ACTION_DISASSEMBLE) {
        return [Some(once(net::ACTION_DISASSEMBLE)), None];
    }
    let drive = packet(net::ACTION_CONTROL, merge_controls(keys, pad));
    [Some(drive), tap.map(once)]
}

#[test]
fn mouse_wraps_in_both_directions_and_keeps_keyboard_trim() {
    let keys = PilotInput {
        throttle: -1.,
        pitch: 1.,
        yaw: -1.,
        ..Default::default()
    };
    let pad = PilotInput {
        throttle: -1.,
        vertical: -1.,
        roll: 1.,
        ..Default::default()
    };
    let mut input = merge_controls(keys, pad);
    assert_eq!((input.throttle, input.vertical, input.roll), (-1., -1., 1.));
    assert_eq!(steer(input, (0., 0.), [0.5, 0.5]), input);
    assert_eq!(steer(input, (1080., 0.), [-35., 50.]).yaw, 1.);
    assert_eq!(steer(input, (-1080., 0.), [35., 50.]).yaw, -1.);
    assert_eq!(steer(input, (179., 0.), [-179., 30.]).pitch, 1.);
    assert!(steer(input, (179., 0.), [-179., 30.]).yaw.abs() < 0.06);
    input.pitch = 0.;
    assert_eq!(steer(input, (0., 0.), [0., 40.]).pitch, -1.);
    input.brake = true;
    assert_eq!(merge_controls(keys, input).throttle, 0.);
}

#[test]
fn q_and_e_are_spacecraft_roll_controls() {
    let q = keyboard_controls(0., 0., false, |key| key == "key.keyboard.q");
    let e = keyboard_controls(0., 0., false, |key| key == "key.keyboard.e");
    assert_eq!(q.roll, 1.);
    assert_eq!(e.roll, -1.);
}

#[test]
fn a_mission_rolls_with_q_and_e_without_dropping_the_chart_or_opening_the_inventory() {
    let panel = |mode| {
        Some(net::FlightPanel {
            mode,
            assist: false,
            seconds: 0,
            boosters: 0,
            throttle: 0,
            hover: 0,
            rcs: 0,
            landing_legs: 0,
            manifolds: 0,
            radiators: 0,
            beacons: 0,
            height: 0.,
            offset: [0.; 2],
            orbit: None,
        })
    };
    assert!(!flying(None) && !flying(panel(net::FlightMode::Pad)));
    let orbit = flying(panel(net::FlightMode::Orbit));
    for mapping in ["key.drop", "key.inventory"] {
        assert!(refuses_press(mapping, true, orbit));
        assert!(!refuses_press(mapping, true, false));
        assert!(!refuses_press(mapping, false, orbit));
    }
    assert!(!refuses_press("key.forward", true, orbit));

    let mut hold = RollHold::default();
    hold.key(ROLL_KEYS[0], KeyAction::Press, false);
    assert_eq!(hold.held(ROLL_KEYS[0]), Some(false));
    hold.key(ROLL_KEYS[0], KeyAction::Press, orbit);
    hold.key(ROLL_KEYS[0], KeyAction::Repeat, orbit);
    let input = keyboard_controls(0., 0., false, |key| hold.held(key).unwrap_or(false));
    assert_eq!(input.roll, 1.);
    hold.key(ROLL_KEYS[0], KeyAction::Release, false);
    assert_eq!(hold.held(ROLL_KEYS[0]), Some(false));
    assert_eq!(hold.held("key.keyboard.u"), None);
}

#[test]
fn held_throttle_steps_both_ways_and_keeps_steering_and_burner_packets() {
    let mut hold = ThrottleHold::default();
    let mut input = PilotInput {
        yaw: -1.,
        vertical: 1.,
        ..Default::default()
    };
    for (delta, expected) in [
        (1, 0.25),
        (1, 0.5),
        (5, 1.),
        (-4, 0.),
        (-1, -0.25),
        (-7, -1.),
    ] {
        hold.step(delta);
        let mut pair = pilot_packets(
            Some(12),
            input,
            PilotInput::default(),
            Some(net::ACTION_BURNER_DOWN),
            false,
        );
        hold.apply(pair[0].as_mut(), false);
        let drive = pair[0].unwrap();
        assert_eq!(
            drive.input,
            PilotInput {
                throttle: expected,
                ..input
            }
        );
        assert_eq!(net::PilotPacket::decode(&drive.encode()), Some(drive));
        assert_eq!(pair[1].unwrap().input, PilotInput::default());
    }
    input.throttle = 1.;
    let mut pair = pilot_packets(Some(12), input, Default::default(), None, false);
    hold.apply(pair[0].as_mut(), true);
    assert_eq!(pair[0].unwrap().input, input);
    assert_eq!(hold.steps, 0);
}

#[test]
fn keyboard_brake_tap_between_ticks_overrides_forward_once() {
    let mut hold = ThrottleHold::default();
    hold.press("key.keyboard.period");
    hold.press("key.keyboard.period");
    hold.press("key.keyboard.comma");
    assert_eq!(hold.steps, 1);
    hold.press("key.keyboard.b");
    for (brake, throttle) in [(true, 0.), (false, 1.)] {
        let keys = PilotInput {
            throttle: 1.,
            ..Default::default()
        };
        let mut pair = pilot_packets(Some(12), keys, Default::default(), None, false);
        hold.apply(pair[0].as_mut(), true);
        let input = pair[0].unwrap().input;
        assert_eq!((input.brake, input.throttle), (brake, throttle));
    }
    assert_eq!(hold.steps, 0);
}

#[test]
fn brake_and_seat_actions_clear_held_throttle_before_the_next_drive() {
    for (action, brake) in [
        (None, true),
        (Some(net::ACTION_TOGGLE_PILOT), false),
        (Some(net::ACTION_DISASSEMBLE), false),
    ] {
        let mut hold = ThrottleHold::default();
        hold.step(4);
        let mut pair = pilot_packets(
            Some(12),
            Default::default(),
            PilotInput {
                brake,
                ..Default::default()
            },
            action,
            false,
        );
        hold.apply(pair[0].as_mut(), false);
        assert_eq!(pair[0].unwrap().input.throttle, 0.);
        assert_eq!(hold.steps, 0);
    }
}

struct NetHandler;

impl IPayloadHandler for NetHandler {
    fn handle(
        &self,
        payload: PayloadBytes,
        context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        // A main-thread payload blocks the ordered reader until its next frame.
        // At low frame rates a single ship sends more poses than that reader
        // can process, delaying the level change and even the next keepalive.
        // Queue the owned bytes in order, retaining the original connection's
        // budget. All decoding and world access still happen on its main thread.
        context
            .enqueue_work(Arc::new(VesselMessage(payload)))
            .map_err(|e| PayloadHandleError::Failed(format!("vessel queue: {e:?}")))?;
        Ok(())
    }
}

struct VesselMessage(PayloadBytes);

impl mod_api::PayloadWork for VesselMessage {
    fn run(&self, context: &mut dyn IPayloadContext) -> Result<(), String> {
        let payload = &self.0;
        let failed = |e: PayloadContextError| format!("{e:?}");
        match context.flow() {
            PayloadDirection::ToServer => {
                let player = context.player().map_err(failed)?.uuid();
                let host = context.server_host().map_err(failed)?;
                server::on_client_packet(host, player, &payload.0);
            }
            _ => {
                if let Some(msg) = net::ServerMsg::decode(&payload.0) {
                    match msg {
                        net::ServerMsg::Rocket { vessel_id, readout } => {
                            solid::set_rocket(vessel_id, readout);
                        }
                        net::ServerMsg::DockFeet { dimension, feet } => {
                            render::dock::receive_feet(dimension, feet);
                        }
                        net::ServerMsg::DockTravel { dimension, steps } => {
                            solid::apply_dock_motion(&dimension, &steps);
                            render::dock::receive_motion(dimension, steps);
                        }
                        net::ServerMsg::DockClamps {
                            dimension,
                            ends,
                            locked,
                            initial,
                        } => {
                            render::dock::receive(dimension, ends, locked, initial);
                        }
                        net::ServerMsg::EngineSpeeds { vessel_id, speeds } => {
                            solid::set_engine_speeds(vessel_id, speeds)
                        }
                        net::ServerMsg::Drives {
                            vessel_id,
                            sequence,
                            readings,
                        } => solid::set_drives(vessel_id, sequence, readings),
                        net::ServerMsg::CargoUpdate {
                            vessel_id,
                            block_index,
                            revision,
                            slots,
                            player,
                        } => ui::update_cargo(vessel_id, block_index, revision, slots, player),
                        net::ServerMsg::Snapshot(snap) => solid::apply_snapshot(snap),
                        net::ServerMsg::ReceiverVisuals { vessel_id, visuals } => {
                            solid::set_receivers(vessel_id, visuals)
                        }
                        net::ServerMsg::PoseUpdate(upd) => solid::apply_pose_update(upd),
                        net::ServerMsg::Spring(update) => spring::apply(update),
                        net::ServerMsg::Plunger(update) => plunger::apply(update),
                        net::ServerMsg::Rope(update) => rope::apply(update),
                        net::ServerMsg::Glue(view) => glue::update(Some(view)),
                        net::ServerMsg::Remove(id) => solid::remove_vessel(id),
                        net::ServerMsg::Riders {
                            vessel_id,
                            passengers,
                        } => {
                            let player = context
                                .client_host()
                                .map_err(failed)?
                                .local_player()
                                .map(|p| p.uuid());
                            solid::update_riders(vessel_id, passengers, player);
                        }
                        net::ServerMsg::SetLocalPilot(id) => {
                            let uuid = context
                                .client_host()
                                .map_err(failed)?
                                .local_player()
                                .map(|p| p.uuid());
                            solid::set_local_pilot_vessel(id, uuid);
                        }
                        net::ServerMsg::SetLocalGrab(id) => solid::set_local_grab_vessel(id),
                        net::ServerMsg::VesselName { vessel_id, name } => {
                            solid::set_name(vessel_id, name)
                        }
                        net::ServerMsg::OpenNameplate {
                            vessel_id,
                            block_index,
                            name,
                        } => {
                            ui::queue_nameplate(
                                context.client_host().map_err(failed)?,
                                vessel_id,
                                block_index,
                                &name,
                            );
                        }
                        net::ServerMsg::OpenDiagram {
                            vessel_id,
                            block_index,
                            mass_kg,
                            glue_zones,
                        } => {
                            ui::queue_diagram(vessel_id, block_index, mass_kg, glue_zones);
                        }
                        net::ServerMsg::OpenGroundDiagram(diagram) => {
                            if context.client_host().map_err(failed)?.dimension()
                                == diagram.dimension
                            {
                                ui::queue_ground_diagram(diagram);
                            }
                        }
                        net::ServerMsg::OpenFlightComputer(survey) => {
                            if context.client_host().map_err(failed)?.dimension()
                                == survey.dimension
                            {
                                ui::queue_flight_computer(*survey);
                            }
                        }
                        net::ServerMsg::OpenVesselReceiver {
                            session,
                            dimension,
                            range,
                            reading,
                        } => {
                            if context.client_host().map_err(failed)?.dimension() == dimension {
                                ui::queue_vessel_receiver(dimension, session, range, reading);
                            }
                        }
                        net::ServerMsg::VesselReceiverUpdate { session, reading } => {
                            ui::update_vessel_receiver(session, reading);
                        }
                        net::ServerMsg::OpenReceiverRange {
                            dimension,
                            pos,
                            range,
                            closest,
                        } => {
                            if context.client_host().map_err(failed)?.dimension() == dimension {
                                ui::queue_receiver_range(dimension, pos, range, closest);
                            }
                        }
                        net::ServerMsg::OpenAltitudeSensor {
                            vessel_id,
                            block_index,
                            min_y,
                            max_y,
                        } => {
                            ui::queue_altitude_sensor(vessel_id, block_index, min_y, max_y);
                        }
                        net::ServerMsg::CloseTypewriter {
                            vessel_id,
                            block_index,
                        } => {
                            ui::close_typewriter(vessel_id, block_index);
                        }
                        net::ServerMsg::OpenLinkedTypewriter {
                            vessel_id,
                            block_index,
                            held_item,
                            frequencies,
                        } => {
                            ui::queue_linked_typewriter(
                                vessel_id,
                                block_index,
                                held_item,
                                frequencies,
                            );
                        }
                        net::ServerMsg::OpenGroundValueBox {
                            dimension,
                            pos,
                            kind,
                            current,
                        } => {
                            if context.client_host().map_err(failed)?.dimension() == dimension {
                                ui::queue_ground_value_box(dimension, pos, kind, current);
                            }
                        }
                        net::ServerMsg::OpenValueBox {
                            vessel_id,
                            block_index,
                            kind,
                            current,
                            min,
                            max,
                            step,
                        } => ui::queue_value_box(
                            vessel_id,
                            block_index,
                            kind,
                            current,
                            min,
                            max,
                            step,
                        ),
                        net::ServerMsg::OpenCargo {
                            vessel_id,
                            block_index,
                            revision,
                            title,
                            cargo_slots,
                            player_slots,
                        } => ui::queue_cargo(
                            vessel_id,
                            block_index,
                            revision,
                            title,
                            cargo_slots,
                            player_slots,
                        ),
                    }
                }
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn data_map_types(&self, _: &mut dyn ServerHost, event: &mut mod_api::DataMapTypesEvent<'_>) {
        if fx::engine::registered() {
            server::portable_engine::fuel_maps(event);
        }
    }

    fn data_pack_files(&self, _: &mut dyn ServerHost, event: &mut mod_api::DataPackFilesEvent<'_>) {
        if fx::engine::registered() {
            server::portable_engine::fuel_defaults(event);
        }
    }

    fn component_types(
        &self,
        cx: &RegistrationContext,
        event: &mut mod_api::ComponentTypesEvent<'_>,
    ) {
        if cx.mods().get("aeronautics").is_some() {
            event.types.push("aeronautics:levitating".into());
            event.types.push("aeronautics:converter".into());
        }
    }

    fn fluid_tick(
        &self,
        host: &dyn mod_api::LevelHost,
        event: &mut mod_api::FluidTickEvent<'_>,
    ) -> mod_api::Flow {
        server::items::fluid_tick(host, event)
    }

    fn register_fluid_models(
        &self,
        cx: &RegistrationContext,
        event: &mut mod_api::RegisterFluidModelsEvent<'_>,
    ) {
        if cx.mods().get("aeronautics").is_some() {
            server::items::register_fluid_models(event);
        }
    }

    fn register(&self, r: &mut dyn Registrar, cx: &RegistrationContext) {
        glue::register(r);
        fx::register(r);
        if cx.mods().get("aeronautics").is_some() {
            fx::burner::register(r);
            server::steam_vent::register(r);

            server::cannon::register(r);
            server::gust::register(r);
        }
        if cx.mods().get("simulated").is_some() {
            engine_dye::register(r);
            server::torsion::register(r);
            server::typewriter::register(r);
            server::inductor::register(r);
            server::gearshift::register(r);
            server::analog::register(r);
            server::auger::register(r);
            server::dock::register(r);
            server::portable_engine::register(r);
            server::receiver::register(r);
            server::optics::register(r);
            server::sensors::register(r);
            server::magnet::register(r);
        }
        if cx.mods().get("create_submarine").is_some() {
            server::ballast::register(r);
        }
        if cx.mods().get("offroad").is_some() {
            server::tires::register(r);
        }
        r.block_part_tag("simulated:nameplate_blocks", server::nameplate::Plate);
        r.block_part_tag("simulated:swivel_bearings", server::swivel::Bearing);
        r.block_part_tag("simulated:docking_connectors", server::dock::Connector);
        // The native hooks load even before the optional Simulated pack is imported.
        placement::register(r);
        let mut handlers = r.payload_handlers();
        let mut view = handlers
            .registrar("1")
            .executes_on(mod_api::HandlerThread::Network);
        let handler = Arc::new(NetHandler);
        view.play_bidirectional(
            PayloadId(net::PAYLOAD_ID.to_owned()),
            handler.clone(),
            Some(handler),
        );
    }

    fn register_configs(&self, _: HostSide, event: &mut mod_api::RegisterConfigsEvent<'_>) {
        event.configs.push(config::server_file());
    }

    fn config_loading(&self, _: HostSide, event: &mut mod_api::ConfigLoadingEvent<'_>) {
        config::read(event.config);
    }

    fn config_reloading(&self, _: HostSide, event: &mut mod_api::ConfigReloadingEvent<'_>) {
        config::read(event.config);
    }

    fn config_unloading(
        &self,
        _: &mut dyn ServerHost,
        event: &mut mod_api::ConfigUnloadingEvent<'_>,
    ) {
        config::unload(event.config);
    }

    fn server_started(&self, host: &mut dyn ServerHost, _event: &mut mod_api::ServerStartedEvent) {
        server::load(host);
    }

    fn level_save(&self, host: &mut dyn ServerHost, _event: &mut mod_api::LevelSaveEvent<'_>) {
        server::save(host);
    }

    fn server_stopping(&self, host: &mut dyn ServerHost, _event: &mut ServerStoppingEvent) {
        server::save(host);
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        server::clear();
    }

    fn client_chunk_load(
        &self,
        _: &mut dyn ClientHost,
        event: &mut mod_api::ClientChunkLoadEvent<'_>,
    ) {
        fx::burner::invalidate(event.dimension, event.chunk);
    }

    fn client_chunk_unload(
        &self,
        _: &mut dyn ClientHost,
        event: &mut mod_api::ClientChunkUnloadEvent<'_>,
    ) {
        fx::burner::invalidate(event.dimension, event.chunk);
    }

    fn client_disconnecting(
        &self,
        host: &dyn ClientHost,
        _: &mut mod_api::ClientDisconnectingEvent,
    ) {
        fx::disconnect(host);
        render::dock::clear();
        solid::clear();
        glue::update(None);
        guide::publish(None);
        inductor_panel::clear();
        spring::apply(spring::Update::Reset);
        plunger::apply(plunger::Update::Reset);
        rope::apply(rope::Update::Reset);
        ui::clear();
        reset_pilot_inputs();
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        server::player_logged_in(host, event.player);
    }

    fn player_logged_out(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        server::player_logged_out(host, event.player);
    }

    fn player_changed_dimension(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::PlayerChangedDimensionEvent<'_>,
    ) {
        server::rocket::arrived(host, event.player, event.from, event.to);
    }

    fn server_tick(&self, _host: &mut dyn ServerHost, event: &mut mod_api::ServerTickEvent<'_>) {
        if let mod_api::ServerTickPhase::ServerTickStart { world_running } = event.phase {
            server::set_world_running(world_running);
        }
    }

    fn level_tick_post(&self, host: HostSide<'_>, event: &mut mod_api::LevelTickPostEvent) {
        if let HostSide::Server(host) = host {
            server::level_tick(host, event.level);
        }
    }

    fn right_click_block(&self, host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
        match host {
            HostSide::Server(server_host) => server::right_click_block(server_host, event),
            HostSide::Client(client_host) => {
                placement::right_click_sail_client(&*client_host, event)
            }
        }
    }

    fn right_click_item(&self, host: HostSide<'_>, event: &mut RightClickItemEvent<'_>) -> Flow {
        match host {
            HostSide::Server(server_host) => server::right_click_item(server_host, event),
            HostSide::Client(_) => Flow::Continue,
        }
    }

    fn player_destroyed_block(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::PlayerDestroyedBlockEvent,
    ) {
        server::dock::player_destroyed(host, event);
    }

    fn left_click_block(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::LeftClickBlockEvent,
    ) -> Flow {
        if server::remove_glue(host, event.pos) == Flow::Cancel {
            return Flow::Cancel;
        }
        server::left_click_block_staff(host)
    }

    fn left_click_empty(
        &self,
        host: &mut dyn ClientHost,
        _event: &mut mod_api::LeftClickEmptyEvent,
    ) {
        if solid::local_grab_vessel_id().is_some() || solid::has_vessels_in(host.dimension()) {
            let pkt = net::PilotPacket {
                vessel_id: 0,
                input: PilotInput::default(),
                action: net::ACTION_STAFF_THROW,
            };
            let _ = host.send_payload_to_server(
                &PayloadId(net::PAYLOAD_ID.to_owned()),
                PayloadBytes(pkt.encode()),
            );
        }
    }

    fn standalone_models(
        &self,
        _cx: &RegistrationContext,
        event: &mut mod_api::StandaloneModelsEvent<'_>,
    ) {
        render::register_models(event);
        server::receiver::register_models(event);
    }

    fn register_render_pipelines(
        &self,
        _cx: &RegistrationContext,
        event: &mut mod_api::RegisterRenderPipelinesEvent<'_>,
    ) {
        event.pipelines.push(glue::pipeline());
        placement::register_pipelines(event);
        spring::register_pipelines(event);
    }

    fn model_baking_completed(
        &self,
        host: &mut dyn ClientHost,
        _event: &mut mod_api::ModelBakingCompletedEvent,
    ) {
        render::on_models_baked(host);
        server::receiver::on_models_baked(host);
    }

    fn right_click_empty(
        &self,
        host: &mut dyn ClientHost,
        event: &mut mod_api::RightClickEmptyEvent,
    ) {
        if event.hand == mod_api::Hand::Main && solid::has_vessels_in(host.dimension()) {
            let pkt = net::PilotPacket {
                vessel_id: 0,
                input: PilotInput::default(),
                action: net::ACTION_INTERACT_VESSEL,
            };
            let _ = host.send_payload_to_server(
                &PayloadId(net::PAYLOAD_ID.to_owned()),
                PayloadBytes(pkt.encode()),
            );
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        server::register_commands(event.commands);
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        server::run_mod_command(host, event.source, event.command)
    }

    fn movement_input(&self, host: &dyn ClientHost, event: &mut MovementInputEvent) {
        let passenger = solid::local_passenger_vessel_id().is_some();
        if !passenger && solid::local_pilot_vessel_id().is_none() {
            return;
        }
        if !host.playing() || !host.window_focused() {
            reset_pilot_inputs();
        } else if event.sneak {
            if !SNEAK_DISMOUNT_SENT.swap(true, Ordering::Relaxed) {
                PENDING_DISMOUNT.store(true, Ordering::Relaxed);
            }
        } else {
            SNEAK_DISMOUNT_SENT.store(false, Ordering::Relaxed);
            if passenger {
                event.forward = 0.;
                event.strafe = 0.;
                event.jump = false;
                return;
            }
            let roll = roll_hold();
            let mut input = keyboard_controls(event.forward, event.strafe, event.jump, |key| {
                roll.held(key).unwrap_or_else(|| host.is_key_down(key))
            });
            drop(roll);
            let mut anchor = MOUSE_STEER_ANCHOR
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if matches!(host.mapping("key.use"), Ok(Some(m)) if m.down)
                && let Some(look) = host.local_player().and_then(|p| p.entity().rotation(host))
            {
                input = steer(input, *anchor.get_or_insert((look[0], look[1])), look);
            } else {
                *anchor = None;
            }
            *LATEST_INPUT
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = input;
        }
        // Keep player movement from fighting vessel helm seat while piloting.
        event.forward = 0.0;
        event.strafe = 0.0;
        event.jump = false;
        event.sneak = false;
    }

    fn key_mapping_pre(&self, host: &mut dyn ClientHost, event: &mut KeyMappingPreEvent) -> Flow {
        let roll = || ROLL_KEYS.iter().any(|key| host.is_key_down(key));
        if event.pressed && refuses_press(&event.mapping, roll(), mission_flying()) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        roll_hold().key(
            event.key,
            event.action,
            host.playing() && host.window_focused() && mission_flying(),
        );
        if event.action != KeyAction::Press || !host.playing() || !host.window_focused() {
            return;
        }
        if solid::local_pilot_vessel_id().is_none()
            && host.local_player().is_some_and(|p| glue::holding(host, p))
            && let Some(delta) = match event.key {
                "key.keyboard.right.bracket" => Some(1.0_f32),
                "key.keyboard.left.bracket" => Some(-1.0_f32),
                _ => None,
            }
        {
            let pkt = net::PilotPacket {
                vessel_id: 0,
                input: PilotInput {
                    throttle: delta,
                    ..PilotInput::default()
                },
                action: net::ACTION_GLUE_RESIZE,
            };
            let _ = host.send_payload_to_server(
                &PayloadId(net::PAYLOAD_ID.to_owned()),
                PayloadBytes(pkt.encode()),
            );
            return;
        }
        if solid::local_pilot_vessel_id().is_some() {
            throttle_hold().press(event.key);
        }
        let mission = solid::local_pilot_vessel_id().filter(|id| solid::flight(*id).is_some());
        let action = match event.key {
            "key.keyboard.g" => mission.map(|id| (id, net::ACTION_ASSIST)),
            // Horizon Quests opens its quest book on J even when piloting.
            "key.keyboard.y" => mission.map(|id| (id, net::ACTION_STAGE)),
            "key.keyboard.r" => mission.map(|id| (id, net::ACTION_WARP)),
            "key.keyboard.z" => mission.map(|id| (id, net::ACTION_CUTOFF)),
            "key.keyboard.space" => mission.map(|id| (id, net::ACTION_LAUNCH)),
            "key.keyboard.v" => Some((
                solid::local_pilot_vessel_id().unwrap_or(0),
                net::ACTION_TOGGLE_PILOT,
            )),
            "key.keyboard.right.bracket" => {
                solid::local_pilot_vessel_id().map(|id| (id, net::ACTION_BURNER_UP))
            }
            "key.keyboard.left.bracket" => {
                solid::local_pilot_vessel_id().map(|id| (id, net::ACTION_BURNER_DOWN))
            }
            "key.keyboard.x" => {
                solid::local_pilot_vessel_id().map(|id| (id, net::ACTION_DISASSEMBLE))
            }
            _ => None,
        };
        if let Some((vessel_id, action)) = action {
            let pkt = net::PilotPacket {
                vessel_id,
                input: PilotInput::default(),
                action,
            };
            let _ = host.send_payload_to_server(
                &PayloadId(net::PAYLOAD_ID.to_owned()),
                PayloadBytes(pkt.encode()),
            );
        }
    }

    fn mouse_scrolling(&self, host: &mut dyn ClientHost, event: &mut MouseScrollingEvent) -> Flow {
        if !host.playing() || event.scroll[1] == 0.0 {
            return Flow::Continue;
        }
        let ctrl = host.is_key_down("key.keyboard.left.control")
            || host.is_key_down("key.keyboard.right.control");
        if ctrl && host.local_player().is_some_and(|p| glue::holding(host, p)) {
            let pkt = net::PilotPacket {
                vessel_id: 0,
                input: PilotInput {
                    throttle: event.scroll[1].signum() as f32,
                    ..PilotInput::default()
                },
                action: net::ACTION_GLUE_RESIZE,
            };
            let _ = host.send_payload_to_server(
                &PayloadId(net::PAYLOAD_ID.to_owned()),
                PayloadBytes(pkt.encode()),
            );
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn interaction_key_mapping_triggered(
        &self,
        host: &mut dyn ClientHost,
        event: &mut mod_api::InteractionKeyMappingTriggeredEvent,
    ) -> Flow {
        if event.key == mod_api::InteractionKey::Use
            && event.hand == mod_api::Hand::Main
            && inductor_panel::use_key(host, event.attempt == mod_api::InteractionAttempt::Press)
        {
            event.swing_hand = false;
            return Flow::Cancel;
        }
        if event.key == mod_api::InteractionKey::Use
            && event.hand == mod_api::Hand::Main
            && event.attempt == mod_api::InteractionAttempt::Press
        {
            USE_CLICK_TRACKED.store(true, Ordering::Relaxed);
        }
        Flow::Continue
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        let use_down = matches!(host.mapping("key.use"), Ok(Some(mapping)) if mapping.down);
        if USE_CLICK_TRACKED.load(Ordering::Relaxed) && !use_down {
            USE_CLICK_TRACKED.store(false, Ordering::Relaxed);
            let _ = host.send_payload_to_server(
                &PayloadId(net::PAYLOAD_ID.to_owned()),
                PayloadBytes(net::ClientMsg::ReleaseHandleGrab.encode()),
            );
        }
        inductor_panel::tick(host);
        placement::client_tick(host);
        solid::client_tick();
        render::dock::tick();
        fx::client_tick(host);
        rope::client_tick(host);
        spring::client_tick();
        glue::tick(host);
        ui::tick(host);
        let pilot = solid::local_pilot_vessel_id();
        let (pad, tap) = if host.playing() && host.window_focused() {
            touch::poll(host, pilot)
        } else {
            reset_pilot_inputs();
            Default::default()
        };
        let keys = std::mem::take(
            &mut *LATEST_INPUT
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        let dismount = PENDING_DISMOUNT.swap(false, Ordering::Relaxed);
        let mut packets = if let Some(id) = solid::local_passenger_vessel_id() {
            passenger_packets(id, tap, dismount)
        } else {
            pilot_packets(pilot, keys, pad, tap, dismount)
        };
        if pilot.is_some() {
            let manual = keys.throttle != 0.
                || pad.throttle != 0.
                || (throttle_hold().steps != 0
                    && ["key.forward", "key.back"]
                        .iter()
                        .any(|key| matches!(host.mapping(key), Ok(Some(m)) if m.down)));
            throttle_hold().apply(packets[0].as_mut(), manual);
        }
        BRAKING.store(packets[0].is_some_and(|p| p.input.brake), Ordering::Relaxed);
        for pkt in packets.into_iter().flatten() {
            // Guidance owns thrust. Avoid queuing an unneeded controls packet
            // every frame while the server is preparing a different dimension.
            if pkt.action == net::ACTION_CONTROL
                && !pkt.input.brake
                && solid::guided_rocket(pkt.vessel_id)
            {
                continue;
            }
            let _ = host.send_payload_to_server(
                &PayloadId(net::PAYLOAD_ID.to_owned()),
                PayloadBytes(pkt.encode()),
            );
        }
    }

    fn render_player_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::RenderPlayerPreEvent<'_>,
    ) -> Flow {
        let inside = if event.who.local {
            solid::rocket_camera(host.dimension()).is_some()
        } else {
            solid::enclosed_remote(host, event.player.id)
        };
        if inside { Flow::Cancel } else { Flow::Continue }
    }

    fn camera_pose(&self, host: &dyn ClientHost, event: &mut mod_api::CameraPoseEvent<'_>) {
        if solid::local_pilot_vessel_id().is_some()
            && host.camera_type() != mod_api::CameraType::FirstPerson
            && let Some(pitch) =
                solid::rocket_pitch(host.dimension(), *event.position, f64::from(event.partial))
        {
            event.pitch = pitch;
        }
    }

    fn camera_distance(&self, host: &dyn ClientHost, event: &mut mod_api::CameraDistanceEvent<'_>) {
        if let Some(distance) = solid::rocket_camera(host.dimension()) {
            event.distance = event.distance.max(distance);
        }
    }

    fn render_level_stage(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::RenderLevelStageEvent<'_>,
    ) {
        if event.stage == mod_api::RenderLevelStage::AfterTranslucentBlocks {
            solid::draw_deck(host.dimension(), event);
            fx::plume::draw(host.dimension(), event);
        }
        if event.stage == mod_api::RenderLevelStage::AfterSky {
            use aeronautics_physics::rocket::orbit::{PARKING, RADIUS};
            use mod_quantum_voyages::rocket::{
                HOME,
                blueprint::{CLIMB, ORBIT},
            };
            let flight = solid::local_pilot_vessel_id()
                .or_else(solid::local_passenger_vessel_id)
                .and_then(solid::flight);
            let (position, coverage, climb) = if host.dimension() == ORBIT {
                (
                    flight
                        .and_then(|p| p.orbit)
                        .map_or([PARKING, 0., 0.], |o| o.position),
                    flight.and_then(|p| p.orbit).map_or(1., |o| {
                        // Fade the star field and planetary horizon in over
                        // four seconds after the dimension handoff.
                        let t = (f32::from(o.age) / 80.).clamp(0., 1.);
                        t * t * (3. - 2. * t)
                    }),
                    1.,
                )
            } else if host.dimension() == HOME
                && let Some(f) = flight
                && f.height > 20.
            {
                let t = ((f.height as f64 - 20.) / (CLIMB as f64 - 20.)).clamp(0., 1.);
                let altitude = 5. + (PARKING - RADIUS - 5.) * t * t;
                ([RADIUS + altitude, 0., 0.], solid::atmosphere(f.height), t)
            } else {
                return;
            };
            mod_quantum_voyages::orbital_sky(host, event, position, RADIUS, coverage, climb);
        }
    }

    fn submit_custom_geometry(
        &self,
        host: &dyn ClientHost,
        event: &mut SubmitCustomGeometryEvent<'_>,
    ) {
        glue::draw(host, event);
        placement::draw(host, event);
        render::draw_animated_parts(host, event);
    }

    fn render_gui_post(&self, host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        render::render_gui_post(host, event);
    }

    fn screen_render_post(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenRenderPostEvent<'_>,
    ) {
        ui::screen_render_post(host, event);
    }

    fn screen_closing(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenClosingEvent<'_>) {
        ui::screen_closing(host, event);
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        ui::screen_key_pressed_pre(host, event)
    }

    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        ui::screen_char_typed_pre(host, event)
    }

    fn screen_mouse_dragged_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseDraggedPreEvent<'_>,
    ) -> Flow {
        ui::screen_mouse_dragged_pre(host, event)
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        ui::screen_mouse_button_pressed_pre(host, event)
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        ui::screen_mouse_button_released_pre(host, event)
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        ui::screen_mouse_scrolled_pre(host, event)
    }
}
