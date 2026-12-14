//! Create Aeronautics (`aeronautics`, `simulated`, `offroad`) Horizon native runtime for Tachyon.

pub mod net;
mod entity_collision;
mod fx;
mod glue;
mod interact;
mod render;
mod server;
mod transfer;
mod ui;
pub mod solid;
pub use render::{ACTIVE_ASSEMBLER, rotor_models};
use render::rotor_id;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use aeronautics_physics::PilotInput;
use mod_api::{
    ClientHost, ClientTickPostEvent, Flow, Hooks, HostSide, IPayloadContext, IPayloadHandler,
    InputKeyEvent, KeyAction, MouseScrollingEvent, MovementInputEvent, PayloadBytes,
    PayloadContextError, PayloadDirection, PayloadHandleError, PayloadId, PlayerLoggedInEvent,
    PlayerLoggedOutEvent, RegisterCommandsEvent, Registrar, RegistrationContext,
    RenderGuiPostEvent, RightClickBlockEvent, RightClickItemEvent, RunModCommandEvent,
    ServerHost, ServerStoppedEvent, ServerStoppingEvent, SubmitCustomGeometryEvent,
};

pub const ID: &str = "tachyon_aeronautics";
pub const VERSION: &str = "0.1.0";

/// The bundled blocks are `simulated:<dye>_nameplate`.
pub fn is_nameplate(id: &str) -> bool {
    id.strip_prefix("simulated:")
        .and_then(|path| path.strip_suffix("_nameplate"))
        .is_some_and(|dye| create_kinetics::belt::DYE_COLORS.contains(&dye))
}

pub use ui::{nameplate_pad_click, nameplate_typing};

struct SymmetricSail;

#[mod_api::horizon_part]
impl mod_api::BlockPart for SymmetricSail {
    fn state_for_placement(
        &self,
        level: &dyn mod_api::LevelHost,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<mod_api::BlockState>> {
        let ctx = event.context;
        let axis = create_kinetics::rules::funnel::nearest_looking(ctx.yaw, ctx.pitch)[0].axis();
        level.state_with_property(event.state, "axis", axis.name()).map(Some)
    }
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

struct NetHandler;

impl IPayloadHandler for NetHandler {
    fn handle(
        &self,
        payload: PayloadBytes,
        context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let failed = |e: PayloadContextError| PayloadHandleError::Failed(format!("{e:?}"));
        match context.flow() {
            PayloadDirection::ToServer => {
                let player = context.player().map_err(failed)?.uuid();
                let host = context.server_host().map_err(failed)?;
                server::on_client_packet(host, player, &payload.0);
            }
            _ => {
                if let Some(msg) = net::ServerMsg::decode(&payload.0) {
                    match msg {
                        net::ServerMsg::Drives { vessel_id, sequence, readings } => solid::set_drives(vessel_id, sequence, readings),
                        net::ServerMsg::CargoUpdate { vessel_id, block_index, revision, slots, player } => ui::update_cargo(vessel_id, block_index, revision, slots, player),
                        net::ServerMsg::Snapshot(snap) => solid::apply_snapshot(snap),
                        net::ServerMsg::PoseUpdate(upd) => solid::apply_pose_update(upd),
                        net::ServerMsg::Glue(view) => glue::update(Some(view)),
                        net::ServerMsg::Remove(id) => solid::remove_vessel(id),
                        net::ServerMsg::SetLocalPilot(id) => solid::set_local_pilot_vessel(id),
                        net::ServerMsg::SetLocalGrab(id) => solid::set_local_grab_vessel(id),
                        net::ServerMsg::VesselName { vessel_id, name } => solid::set_name(vessel_id, name),
                        net::ServerMsg::OpenNameplate { vessel_id, block_index, name } => {
                            ui::queue_nameplate(context.client_host().map_err(failed)?, vessel_id, block_index, &name);
                        }
                        net::ServerMsg::OpenDiagram { vessel_id, block_index, mass_kg, glue_zones } => {
                            ui::queue_diagram(vessel_id, block_index, mass_kg, glue_zones);
                        }
                        net::ServerMsg::OpenAltitudeSensor { vessel_id, block_index, min_y, max_y } => {
                            ui::queue_altitude_sensor(vessel_id, block_index, min_y, max_y);
                        }
                        net::ServerMsg::OpenLinkedTypewriter { vessel_id, block_index, held_item, frequencies } => {
                            ui::queue_linked_typewriter(vessel_id, block_index, held_item, frequencies);
                        }
                        net::ServerMsg::OpenValueBox {
                            vessel_id,
                            block_index,
                            kind,
                            current,
                            min,
                            max,
                            step,
                        } => ui::queue_value_box(vessel_id, block_index, kind, current, min, max, step),
                        net::ServerMsg::OpenCargo {
                            vessel_id,
                            block_index,
                            revision,
                            title,
                            cargo_slots,
                            player_slots,
                        } => ui::queue_cargo(vessel_id, block_index, revision, title, cargo_slots, player_slots),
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
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        glue::register(r);
        fx::register(r);
        r.block_part_tag("simulated:nameplate_blocks", server::nameplate::Plate);
        for dye in create_kinetics::rules::windmill::COLOURS {
            let key = r.block_key(&format!("simulated:{dye}_symmetric_sail"));
            r.block_part(key, SymmetricSail);
        }
        let mut handlers = r.payload_handlers();
        let mut view = handlers.registrar("1");
        let handler = Arc::new(NetHandler);
        view.play_bidirectional(
            PayloadId(net::PAYLOAD_ID.to_owned()),
            handler.clone(),
            Some(handler),
        );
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

    fn client_disconnecting(&self, _host: &dyn ClientHost, _: &mut mod_api::ClientDisconnectingEvent) {
        solid::clear();
        glue::update(None);
        ui::clear();
        PENDING_DISMOUNT.store(false, Ordering::Relaxed);
        SNEAK_DISMOUNT_SENT.store(false, Ordering::Relaxed);
        *MOUSE_STEER_ANCHOR.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        *LATEST_INPUT.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = PilotInput::default();
    }

    fn player_logged_in(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerLoggedInEvent<'_>,
    ) {
        server::player_logged_in(host, event.player);
    }

    fn player_logged_out(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerLoggedOutEvent<'_>,
    ) {
        server::player_logged_out(host, event.player);
    }

    fn server_tick(&self, _host: &mut dyn ServerHost, event: &mut mod_api::ServerTickEvent<'_>) {
        if let mod_api::ServerTickPhase::ServerTickStart { world_running } = event.phase {
            server::set_world_running(world_running);
        }
    }

    fn level_tick_post(&self, host: HostSide<'_>, event: &mut mod_api::LevelTickPostEvent) {
        if let HostSide::Server(host) = host { server::level_tick(host, event.level); }
    }

    fn right_click_block(
        &self,
        host: HostSide<'_>,
        event: &mut RightClickBlockEvent<'_>,
    ) -> Flow {
        match host {
            HostSide::Server(server_host) => server::right_click_block(server_host, event),
            HostSide::Client(_) => Flow::Continue,
        }
    }

    fn right_click_item(
        &self,
        host: HostSide<'_>,
        event: &mut RightClickItemEvent<'_>,
    ) -> Flow {
        match host {
            HostSide::Server(server_host) => server::right_click_item(server_host, event),
            HostSide::Client(_) => Flow::Continue,
        }
    }

    fn left_click_block(&self, host: &mut dyn ServerHost, event: &mut mod_api::LeftClickBlockEvent) -> Flow {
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
    }

    fn register_render_pipelines(
        &self,
        _cx: &RegistrationContext,
        event: &mut mod_api::RegisterRenderPipelinesEvent<'_>,
    ) {
        event.pipelines.push(glue::pipeline());
    }

    fn model_baking_completed(
        &self,
        host: &mut dyn ClientHost,
        _event: &mut mod_api::ModelBakingCompletedEvent,
    ) {
        render::on_models_baked(host);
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

    fn register_commands(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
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
        let Some(_vid) = solid::local_pilot_vessel_id() else {
            SNEAK_DISMOUNT_SENT.store(false, Ordering::Relaxed);
            *MOUSE_STEER_ANCHOR.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
            return;
        };
        if event.sneak {
            if !SNEAK_DISMOUNT_SENT.swap(true, Ordering::Relaxed) {
                PENDING_DISMOUNT.store(true, Ordering::Relaxed);
            }
            event.forward = 0.0;
            event.strafe = 0.0;
            event.jump = false;
            event.sneak = false;
            return;
        }
        SNEAK_DISMOUNT_SENT.store(false, Ordering::Relaxed);
        let descend = host.is_key_down("key.keyboard.left.control")
            || host.is_key_down("key.keyboard.c");
        let vertical = if event.jump {
            1.0
        } else if descend {
            -1.0
        } else {
            0.0
        };
        let mut pitch = match (host.is_key_down("key.keyboard.r"), host.is_key_down("key.keyboard.f")) {
            (true, false) => 1.0,
            (false, true) => -1.0,
            _ => 0.0,
        };
        let mut yaw = event.strafe.clamp(-1.0, 1.0);
        // Hold right-click (`key.use`) while piloting to steer yaw/pitch smoothly via look delta.
        let use_down = host.playing()
            && matches!(host.mapping("key.use"), Ok(Some(m)) if m.down);
        if use_down
            && let Some([look_yaw, look_pitch]) =
                host.local_player().and_then(|p| p.entity().rotation(host))
        {
            let mut guard = MOUSE_STEER_ANCHOR.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let (ay, ap) = *guard.get_or_insert((look_yaw, look_pitch));
            let dyaw = ((look_yaw - ay + 540.0) % 360.0) - 180.0;
            let dpitch = look_pitch - ap;
            let mouse_yaw = (-dyaw / 35.0).clamp(-1.0, 1.0) as f32;
            let mouse_pitch = (-dpitch / 30.0).clamp(-1.0, 1.0) as f32;
            if mouse_yaw.abs() > 0.05 {
                yaw = mouse_yaw;
            }
            if mouse_pitch.abs() > 0.05 && pitch == 0.0 {
                pitch = mouse_pitch;
            }
        } else {
            *MOUSE_STEER_ANCHOR.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        }
        let roll = match (host.is_key_down("key.keyboard.q"), host.is_key_down("key.keyboard.e")) {
            (true, false) => -1.0,
            (false, true) => 1.0,
            _ => 0.0,
        };
        let brake = host.is_key_down("key.keyboard.b");
        let input = PilotInput {
            throttle: event.forward.clamp(-1.0, 1.0),
            pitch,
            yaw,
            roll,
            vertical,
            brake,
        };
        if let Ok(mut guard) = LATEST_INPUT.lock() {
            *guard = input;
        }
        // Keep player movement from fighting vessel helm seat while piloting.
        event.forward = 0.0;
        event.strafe = 0.0;
        event.jump = false;
        event.sneak = false;
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        if event.action != KeyAction::Press || !host.playing() {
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
        let action = match event.key {
            "key.keyboard.v" => Some((solid::local_pilot_vessel_id().unwrap_or(0), net::ACTION_TOGGLE_PILOT)),
            "key.keyboard.right.bracket" => solid::local_pilot_vessel_id().map(|id| (id, net::ACTION_BURNER_UP)),
            "key.keyboard.left.bracket" => solid::local_pilot_vessel_id().map(|id| (id, net::ACTION_BURNER_DOWN)),
            "key.keyboard.x" => solid::local_pilot_vessel_id().map(|id| (id, net::ACTION_DISASSEMBLE)),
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

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        solid::client_tick();
        glue::tick(host);
        ui::tick(host);
        let Some(vid) = solid::local_pilot_vessel_id() else {
            PENDING_DISMOUNT.store(false, Ordering::Relaxed);
            return;
        };
        if PENDING_DISMOUNT.swap(false, Ordering::Relaxed) {
            let pkt = net::PilotPacket {
                vessel_id: vid,
                input: PilotInput::default(),
                action: net::ACTION_TOGGLE_PILOT,
            };
            let _ = host.send_payload_to_server(
                &PayloadId(net::PAYLOAD_ID.to_owned()),
                PayloadBytes(pkt.encode()),
            );
            return;
        }
        let input = LATEST_INPUT
            .lock()
            .map(|g| *g)
            .unwrap_or_default();
        let pkt = net::PilotPacket {
            vessel_id: vid,
            input,
            action: net::ACTION_CONTROL,
        };
        let _ = host.send_payload_to_server(
            &PayloadId(net::PAYLOAD_ID.to_owned()),
            PayloadBytes(pkt.encode()),
        );
    }

    fn submit_custom_geometry(
        &self,
        host: &dyn ClientHost,
        event: &mut SubmitCustomGeometryEvent<'_>,
    ) {
        glue::draw(host, event);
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
