//! The game on Android (`android_main.rs` starts it after the launcher): the
//! touch screen, the soft keyboard, a gamepad, the gyroscope, the back
//! gesture and the window that goes away while the app is in the background.
//!
//! Starling is the default. Screens accept direct taps unless the player
//! enables the virtual mouse or chooses Zalith. All three share
//! the floating menu, hotbar and long-press handling.
use super::touch_input::{Engine, Source};
use super::*;
use horizon_client::controls::editor::{Editor, Outcome};
use horizon_client::controls::menu::{
    Choice, Menu, Profile, Settings as TouchSettings, next_scheme,
};
use horizon_client::controls::{
    self, Claim, Controls, Event as ControlEvent, Screen as ControlScreen,
};
use horizon_client::gamepad::{Button as PadButton, PadState};
use horizon_client::osk;
use horizon_client::tachyon_touch::{TouchContext, TouchControls, TouchFeedback, TouchScreen};
use horizon_client::ui_theme::{preference, set_preference};
use mod_aeronautics::assembler::{self, TouchIntent};
use mod_aeronautics::touch as flight_pad;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use winit::event::{Touch as Finger, TouchPhase};
use winit::keyboard::NativeKeyCode;

/// What the soft keyboard typed, in order, until the game takes it.
#[derive(Debug, PartialEq)]
pub enum Typed {
    Text(String),
    Backspace,
    Enter,
    /// The back gesture.
    Back,
}

/// The app's JNI glue (`android/jni.rs` beside `android_main.rs`), which this
/// library holds no unsafe code for: it hands its calls over once at start.
pub struct Platform {
    /// `TachyonActivity.platform(op, arg)`; `None` when it returned null or failed.
    pub platform: fn(&str, &str) -> Option<String>,
    /// How far the phone turned, in radians, since the last call.
    pub take_gyro: fn() -> (f32, f32),
    /// Whether the soft keyboard came up or went away since the last call.
    pub take_keyboard: fn() -> Option<(bool, i32)>,
    pub take_typed: fn() -> Vec<Typed>,
}

static PLATFORM: std::sync::OnceLock<Platform> = std::sync::OnceLock::new();

pub fn install(platform: Platform) {
    if PLATFORM.set(platform).is_err() {
        log::warn!("Tachyon: Android platform calls already installed");
    }
}

/// The calls the game makes to the activity, through [`Platform`].
mod jni {
    use super::Typed;

    fn get() -> Option<&'static super::Platform> {
        super::PLATFORM.get()
    }

    pub(super) fn platform(op: &str, arg: &str) -> Option<String> {
        get().and_then(|p| (p.platform)(op, arg))
    }

    pub(super) fn gyroscope(on: bool) {
        platform("gyroscope", if on { "1" } else { "0" });
    }

    pub(super) fn take_gyro() -> (f32, f32) {
        get().map_or((0.0, 0.0), |p| (p.take_gyro)())
    }

    pub(super) fn show_keyboard(show: bool) {
        platform("keyboard", if show { "1" } else { "0" });
    }

    pub(super) fn take_keyboard() -> Option<(bool, i32)> {
        get().and_then(|p| (p.take_keyboard)())
    }

    pub(super) fn take_typed() -> Vec<Typed> {
        get().map_or_else(Vec::new, |p| (p.take_typed)())
    }

    pub(super) fn vibrate(millis: u32) {
        platform("vibrate", &millis.to_string());
    }
}

/// Zalith's long press and double tap timeouts.
const LONG_PRESS: Duration = Duration::from_millis(300);
const DOUBLE_TAP: Duration = Duration::from_millis(300);
/// How far a finger moves before a tap is a drag, in dp.
const SLOP: f32 = 8.0;
/// Mouse counts per radian the phone turns with the gyroscope on.
const GYRO: f32 = 380.0;

/// What the HUD draws for touch, kept for `draw_touch`.
struct Overlay {
    engine: Engine,
    controls: Controls,
    bedrock: TouchControls,
    /// Starling's controls (`Engine::Starling`).
    starling: horizon_client::touch::TouchControls,
    feedback: TouchFeedback,
    menu: Menu,
    editor: Option<Editor>,
    layout: Option<controls::bedrock_editor::Layout>,
    settings: TouchSettings,
    screen: ControlScreen,
    in_game: bool,
    /// The menu's mouse pointer, physical pixels, while a screen is open.
    pointer: Option<(f32, f32)>,
    shown: bool,
}

thread_local! {
    pub(super) static IME_BOTTOM: Cell<i32> = const { Cell::new(0) };
    static OVERLAY: RefCell<Option<Overlay>> = const { RefCell::new(None) };
    /// The gamepad as the activity's events left it.
    static GAMEPAD: Cell<PadState> = Cell::new(PadState::default());
    /// Starling's touch controls' pad state, from the last frame.
    static STARLING_PAD: Cell<PadState> = Cell::new(PadState::default());
    /// Where text at the screen's edges stays clear of, physical pixels:
    /// left, top, right, bottom.
    static HUD_MARGINS: Cell<[f32; 4]> = const { Cell::new([0.0; 4]) };
}

/// The margins the debug screen keeps from the edges (`game/debug_keys.rs`).
pub(crate) fn hud_margins() -> [f32; 4] {
    HUD_MARGINS.with(Cell::get)
}

/// Reserve the lower part of the screen for the left thumb. Do not move
/// the interactive chat, the flight overlay or a hidden control scheme.
pub(crate) fn chat_bottom() -> Option<f32> {
    with_overlay(|o| {
        if !o.shown || !o.in_game || o.settings.controls_hidden || o.settings.opacity <= 0. {
            return None;
        }
        use horizon_client::touch::Control;
        let aspect = o.screen.width / o.screen.height;
        let mut bottom = 1.0_f32;
        for key in Control::ALL {
            let [x, y, w, h] = match o.engine {
                Engine::Starling if o.starling.visible_for_state(key, false) => {
                    o.starling.placement(key).rect(aspect)
                }
                Engine::Bedrock if o.bedrock.visible(key) => o.bedrock.placement(key).rect(aspect),
                _ => continue,
            };
            if x < 0.5 && x + w > 0. && y + h > 0.5 {
                bottom = bottom.min(y);
            }
        }
        (bottom < 1.).then_some((bottom - 0.045).max(0.35))
    })
    .flatten()
}

/// The gamepad, for the game's controller support (`game/pad.rs`): the
/// activity's, and Starling's touch controls'.
pub(crate) fn gamepad() -> PadState {
    GAMEPAD.with(Cell::get).merge(&STARLING_PAD.with(Cell::get))
}

/// Whether Starling's touch controls drive the pad now, which the pad reads
/// even with controllers off in the options.
pub(crate) fn touch_pad() -> bool {
    if flight_pad::piloting() {
        return false;
    }
    STARLING_PAD.with(Cell::get) != PadState::default()
        || with_overlay(|o| o.engine == Engine::Starling && o.in_game).unwrap_or(false)
}

/// The touch controls, the menu ball and the menu's pointer over the HUD.
pub(crate) fn draw_touch(batch: &mut HudBatch, atlas: &horizon_client::hud::HudAtlas) {
    OVERLAY.with(|o| {
        let Some(o) = &mut *o.borrow_mut() else {
            return;
        };
        if !o.shown {
            return;
        }
        if let Some(layout) = &o.layout {
            layout.draw(batch, atlas, o.screen, &o.bedrock);
            return;
        }
        if let Some(editor) = &mut o.editor {
            editor.draw(batch, atlas, o.screen);
            return;
        }
        if !o.settings.controls_hidden && !(o.in_game && flight_pad::piloting()) {
            match o.engine {
                Engine::Bedrock if o.in_game => {
                    o.bedrock
                        .draw(batch, atlas, None, o.feedback, o.settings.opacity);
                }
                Engine::Starling if o.in_game => {
                    o.starling.hud_opacity_scale = o.settings.opacity.clamp(0.0, 1.0);
                    o.starling.draw(batch, atlas);
                }
                Engine::Zalith => {
                    o.controls
                        .draw(batch, atlas, o.in_game, o.screen, o.settings.opacity)
                }
                _ => {}
            }
        }
        let profile = match o.engine {
            Engine::Starling => Profile::Starling(&o.starling.settings),
            Engine::Bedrock => Profile::Bedrock(&o.bedrock.settings),
            Engine::Zalith => Profile::Zalith,
        };
        o.menu.draw(batch, atlas, o.screen, o.settings, profile);
        if let Some(at) = o.pointer
            && !o.engine.direct_touch(if o.engine == Engine::Bedrock {
                o.bedrock.settings.virtual_mouse
            } else {
                o.starling.settings.virtual_mouse_enabled
            })
        {
            controls::draw_pointer(batch, atlas, at, 24.0 * o.screen.density);
        }
    });
}

fn with_overlay<R>(f: impl FnOnce(&mut Overlay) -> R) -> Option<R> {
    OVERLAY.with(|o| o.borrow_mut().as_mut().map(f))
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    /// A control, the menu or the editor has it.
    Control,
    /// Looking around in the world; `held` is the button a gesture's hold
    /// pressed. `bedrock` is Some for the Bedrock-style gestures, true when
    /// they aim at the finger rather than the crosshair.
    Look {
        gestures: bool,
        held: Option<MouseButton>,
        bedrock: Option<bool>,
    },
    /// This finger can become a fast camera swipe before capture, never a mine.
    Assembler {
        target: mod_aeronautics::assembler::Target,
        held: bool,
    },
    /// Moving the menu's pointer; `held` once a long press pressed the button.
    Pointer { move_only: bool, held: bool },
    /// On the hotbar, over `slot`.
    Hotbar { slot: usize, dropped: bool },
}

struct Contact {
    role: Role,
    start: (f32, f32),
    at: (f32, f32),
    since: Instant,
    moved: bool,
}

pub struct AndroidGame {
    app: App,
    home: PathBuf,
    contacts: HashMap<u64, Contact>,
    /// Mouse buttons the controls hold down.
    buttons: Vec<(MouseButton, bool)>,
    /// Clicks a gesture tap made, released a moment later.
    releases: Vec<(u64, MouseButton, Instant)>,
    /// When the touched point stops aiming, after a tap's click was taken.
    aim_clear: Option<Instant>,
    /// A launcher scroll event held: the direction and the next wheel step.
    scrolling: Option<(f32, Instant)>,
    /// The last tap on the hotbar, for a double tap.
    last_slot_tap: Option<(usize, Instant)>,
    /// Whether the game asks for the soft keyboard, and when it last did.
    keyboard: bool,
    keyboard_asked: Instant,
    /// Whether it shows, as Android last told; none before it ever did.
    keyboard_shown: Option<bool>,
    /// The player hid it while a field wanted it: it stays hidden until the
    /// field closes or the IME button is pressed.
    keyboard_dismissed: bool,
    /// The IME button opened the keyboard without a field.
    forced_keyboard: bool,
    enabled: bool,
    surface: tachyon_surface::WindowState,
    /// Physical pixels per dp.
    dp: f32,
    dark: bool,
    /// Caller-owned monotonic clock for the pure touch engine.
    touch_epoch: Instant,
    was_in_game: bool,
    was_piloting: bool,
    was_screen: Option<Screen>,
    /// When the last status line was logged (`Tachyon status`).
    last_status: Instant,
    /// How many frames, CPU and GPU times the stats held at the last status line.
    stats_mark: [usize; 3],
    /// The first frame rate measured in a world this session ("60 FPS").
    first_fps: Option<String>,
}

/// The frame cap the phone's heat sets (0: none), from
/// `PowerManager.getCurrentThermalStatus` at each status line;
/// `framerate_limit` takes it.
pub(crate) static THERMAL_CAP: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
/// The thermal statuses' names, 0 to 6.
const HEAT: [&str; 7] = [
    "none",
    "light",
    "moderate",
    "severe",
    "critical",
    "emergency",
    "shutdown",
];

/// The frame cap for a thermal status: moderate 45, severe and above 30.
fn thermal_cap(status: i32) -> i32 {
    match status {
        i32::MIN..=1 => 0,
        2 => 45,
        _ => 30,
    }
}

/// The app's resident memory in MB (`/proc/self/statm`).
fn resident_mb() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/self/statm").ok()?;
    let pages: u64 = text.split_whitespace().nth(1)?.parse().ok()?;
    Some(pages * 4096 / (1024 * 1024))
}

/// The frames since `mark` in a line: FPS, frame, CPU (by phase) and GPU
/// time, render distance and resolution. The launcher shows the last one.
fn performance(game: &Game, mark: &mut [usize; 3]) -> Option<String> {
    let stats = &game.frame_stats;
    let (frames, cpu, gpu) = (stats.frame_millis(), stats.cpu_millis(), stats.gpu_millis());
    let phases = stats.phase_millis();
    let new = |all: &[f32], from: usize| all.get(from..).unwrap_or_default().to_vec();
    let (f, c, g) = (new(frames, mark[0]), new(cpu, mark[1]), new(gpu, mark[2]));
    let p: Vec<[f32; 4]> = phases
        .get(mark[1].min(phases.len())..)
        .unwrap_or_default()
        .to_vec();
    *mark = [frames.len(), cpu.len(), gpu.len()];
    if f.is_empty() {
        return None;
    }
    let avg = |v: &[f32]| v.iter().sum::<f32>() / v.len().max(1) as f32;
    let frame = avg(&f);
    let mut sorted = f.clone();
    sorted.sort_by(f32::total_cmp);
    let worst = sorted[(sorted.len() * 99 / 100).min(sorted.len() - 1)];
    let phase = |i: usize| p.iter().map(|x| x[i]).sum::<f32>() / p.len().max(1) as f32;
    let gpu = if g.is_empty() {
        "off".to_owned()
    } else {
        format!("{:.1} ms", avg(&g))
    };
    let size = game.window.as_ref().map(|w| w.inner_size());
    Some(format!(
        "{:.0} FPS (1% low {:.0}), frame {frame:.1} ms, CPU {:.1} ms [update {:.1}, tick {:.1}, prepare {:.1}, render {:.1}], GPU {gpu}; render distance {}, resolution {}% of {}",
        1000.0 / frame,
        1000.0 / worst,
        avg(&c),
        phase(0),
        phase(1),
        phase(2),
        phase(3),
        game.settings.render_distance,
        game.settings.horizon.resolution_scale,
        size.map_or_else(|| "?".to_owned(), |s| format!("{}x{}", s.width, s.height)),
    ))
}

/// The control layout the player picked (`controlLayout` in horizon.txt,
/// a file in `controls/`), else the default.
fn load_controls(home: &Path) -> Controls {
    let name = preference(home, "controlLayout").unwrap_or_default();
    if !name.is_empty() {
        let path = home.join("controls").join(format!("{name}.json"));
        match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|json| controls::layout::Layout::parse(&json))
        {
            Ok(layout) => return Controls::new(layout),
            Err(e) => log::warn!("Horizon: control layout {}: {e}", path.display()),
        }
    }
    Controls::default_layout()
}

/// Bedrock has its own explicit path, never parsed as a Zalith layout or saved here.
fn load_bedrock(home: &Path) -> TouchControls {
    let path = home.join("touch/bedrock.json");
    let mut touch = TouchControls::default();
    match std::fs::read_to_string(&path) {
        Ok(json) => match horizon_client::tachyon_touch::Settings::parse(&json) {
            Ok(settings) => touch.settings = settings,
            Err(e) => log::warn!("Tachyon: touch settings {}: {e}", path.display()),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => log::warn!("Tachyon: touch settings {}: {e}", path.display()),
    }
    touch
}

/// Starling's settings, in their own file (`touch::Settings`, JSON).
fn load_starling(home: &Path) -> horizon_client::touch::TouchControls {
    let path = home.join("touch/starling.json");
    let mut touch = horizon_client::touch::TouchControls::default();
    match std::fs::read_to_string(&path) {
        Ok(json) => match serde_json::from_str::<horizon_client::touch::Settings>(&json) {
            Ok(mut settings) => {
                settings.sanitize();
                touch.settings = settings;
            }
            Err(e) => log::warn!("Tachyon: touch settings {}: {e}", path.display()),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => log::warn!("Tachyon: touch settings {}: {e}", path.display()),
    }
    touch
}

fn flag(home: &Path, key: &str, default: bool) -> bool {
    preference(home, key).map_or(default, |v| v == "true")
}

fn set_flag(home: &Path, key: &str, on: bool) {
    set_preference(home, key, Some(if on { "true" } else { "false" }));
}

/// Writes an edited layout: over the file it came from, or to a new one when
/// it was the default. Returns the file's name.
fn save_layout(home: &Path, layout: &controls::layout::Layout) -> std::io::Result<String> {
    let dir = home.join("controls");
    std::fs::create_dir_all(&dir)?;
    let mut stem = preference(home, "controlLayout").unwrap_or_default();
    if stem.is_empty() {
        stem = (1..)
            .map(|n| format!("custom-{n}"))
            .find(|s| !dir.join(format!("{s}.json")).exists())
            .unwrap_or_default();
    }
    let mut layout = layout.clone();
    if layout.info.name.default == "Default" && stem.starts_with("custom-") {
        layout.info.name.default = format!("My layout {}", stem.trim_start_matches("custom-"));
    }
    std::fs::write(dir.join(format!("{stem}.json")), layout.to_json())?;
    set_preference(home, "controlLayout", Some(&stem));
    Ok(stem)
}

impl AndroidGame {
    /// The game with `args` (`--resources`, `--name`, `--session-file`), at its loading screen.
    pub fn start(args: Vec<String>) -> Result<Self> {
        let launch = LaunchArguments::parse(
            args.into_iter(),
            &std::env::current_dir()?,
            &horizon_client::logging::game_home(),
            std::env::var_os("HORIZON_HOME").as_deref(),
        )
        .map_err(|e| super::UsageError(e.to_string()))?;
        crate::entry::runtime_environment::capture_if_unset(&launch);
        let options = Options::validate(launch)?.ok_or("no options")?;
        let mut options = Options::read(options)?;
        options.mods.native = Arc::new(crate::tachyon_native_mods::install());
        horizon_threads::put_helpers_behind();
        horizon_threads::favour_current();
        let started = Instant::now();
        let vanilla_root = options.resources.clone();
        horizon_world::datafix::set_resources(
            &std::path::absolute(&vanilla_root).unwrap_or_else(|_| vanilla_root.clone()),
        );
        let home = std::env::current_dir()?;
        let settings = Settings::load(&home.join("options.txt"));
        super::bootstrap_mods(&mut options, &settings, &vanilla_root, &home)?;
        #[cfg(target_arch = "x86_64")]
        if option_env!("TACHYON_QUANTUM_SMOKE") == Some("1") {
            for m in options.mods.native.built() {
                log::info!("Tachyon native mod loaded: {}", m.id);
            }
        }
        Behaviours::set_cache_dir(home.join(".horizon-cache"));
        let enabled = flag(&home, "touchControls", true);
        let engine = Engine::preference(preference(&home, "touchEngine").as_deref());
        let bedrock = if engine == Engine::Bedrock {
            load_bedrock(&home)
        } else {
            TouchControls::default()
        };
        let starling = if engine == Engine::Starling {
            load_starling(&home)
        } else {
            horizon_client::touch::TouchControls::default()
        };
        let dp = jni::platform("density", "")
            .and_then(|d| d.parse().ok())
            .unwrap_or(2.0);
        let dark = jni::platform("dark", "").as_deref() == Some("1");
        // Roboto for the control labels, as Zalith's, and symbols Geist lacks.
        let font = |name: &str| std::fs::read(Path::new("/system/fonts").join(name)).ok();
        horizon_client::ui_theme::set_system_fonts(
            font("RobotoStatic-Regular.ttf").or_else(|| font("Roboto-Regular.ttf")),
            [
                "NotoSansSymbols-Regular-Subsetted.ttf",
                "NotoSansSymbols-Regular-Subsetted2.ttf",
                "NotoSansSymbols2-Regular.ttf",
            ]
            .iter()
            .filter_map(|name| font(name))
            .collect(),
        );
        let mut controls = load_controls(&home);
        controls.language = jni::platform("language", "").unwrap_or_default();
        log::info!(
            "Horizon: touch controls {}, layout {:?}",
            if enabled {
                "on"
            } else {
                "off (Settings, Touch controls)"
            },
            controls.layout.info.name.default.trim()
        );
        log::info!("Tachyon: touch engine {engine:?}");
        let touch = TouchSettings {
            gestures: flag(&home, "touchGestures", false),
            gyroscope: flag(&home, "touchGyroscope", false),
            opacity: preference(&home, "touchOpacity")
                .and_then(|v| v.parse().ok())
                .filter(|v: &f32| (0.0..=1.0).contains(v))
                .unwrap_or(1.0),
            controls_hidden: false,
            size: preference(&home, "touchSize")
                .and_then(|v| v.parse().ok())
                .filter(|v: &f32| (0.3..=2.0).contains(v)),
            fitted: 1.0,
            larger_interface: flag(&home, "largerInterface", false),
            debug_scale: settings.file.int("debugGuiScale"),
        };
        // Text at the edges clears the camera's cutout and the screen's
        // rounded corners and curved sides.
        let insets: Vec<f32> = jni::platform("insets", "")
            .unwrap_or_default()
            .split(',')
            .map(|v| v.parse().unwrap_or(0.0))
            .collect();
        let inset = |i: usize| insets.get(i).copied().unwrap_or(0.0);
        HUD_MARGINS.with(|m| {
            m.set([
                inset(0).max(16.0 * dp),
                inset(1).max(6.0 * dp),
                inset(2).max(16.0 * dp),
                inset(3),
            ])
        });
        set_larger_interface(touch.larger_interface);
        let ball = preference(&home, "touchMenuBall")
            .and_then(|v| {
                let (x, y) = v.split_once(',')?;
                Some((x.parse().ok()?, y.parse().ok()?))
            })
            // Keep the draggable launcher clear of Pause and the pilot readout.
            // Migrate only the previous factory position, never a custom location.
            .filter(|pos| *pos != (0.5, 0.05))
            .unwrap_or((0.085, 0.185));
        if touch.gyroscope {
            jni::gyroscope(true);
        }
        OVERLAY.with(|o| {
            *o.borrow_mut() = Some(Overlay {
                engine,
                controls,
                bedrock,
                starling,
                feedback: TouchFeedback::default(),
                menu: Menu::new(ball),
                editor: None,
                layout: None,
                settings: touch,
                screen: ControlScreen {
                    width: 1.0,
                    height: 1.0,
                    density: dp,
                    dark,
                },
                in_game: false,
                pointer: None,
                shown: false,
            })
        });
        Ok(Self {
            app: resource_loader::loading_app(options, settings, vanilla_root, None, started)?,
            home,
            contacts: HashMap::new(),
            buttons: Vec::new(),
            releases: Vec::new(),
            aim_clear: None,
            scrolling: None,
            last_slot_tap: None,
            keyboard: false,
            keyboard_asked: Instant::now(),
            keyboard_shown: None,
            keyboard_dismissed: false,
            forced_keyboard: false,
            enabled,
            surface: tachyon_surface::WindowState::default(),
            dp,
            dark,
            touch_epoch: started,
            was_in_game: false,
            was_piloting: false,
            was_screen: None,
            last_status: Instant::now(),
            stats_mark: [0; 3],
            first_fps: None,
        })
    }

    /// The game's error once it stopped the loop.
    pub fn error(&mut self) -> Option<Box<dyn std::error::Error>> {
        match &mut self.app {
            App::Ready(game) => {
                let _ = write_report(game);
                game.error.take()
            }
            App::Loading(loading) => loading.error.take(),
        }
    }

    fn window(&self) -> Option<&Arc<Window>> {
        match &self.app {
            App::Ready(game) => game.window.as_ref(),
            App::Loading(loading) => loading.window.as_ref(),
        }
    }

    fn renderer(&mut self) -> Option<&mut Renderer> {
        match &mut self.app {
            App::Ready(game) => game.renderer.as_mut(),
            App::Loading(loading) => loading.renderer.as_mut(),
        }
    }

    fn screen(&self) -> ControlScreen {
        let size = match &self.app {
            App::Ready(game) => game
                .renderer
                .as_ref()
                .map(|r| [r.config.width, r.config.height]),
            App::Loading(loading) => loading
                .renderer
                .as_ref()
                .map(|r| [r.config.width, r.config.height]),
        }
        .or_else(|| self.window().map(|w| w.inner_size().into()))
        .unwrap_or([1, 1]);
        ControlScreen {
            width: size[0] as f32,
            height: size[1] as f32,
            density: self.dp,
            dark: self.dark,
        }
    }

    /// The world has the pointer, with nothing over it.
    fn in_game(&self) -> bool {
        let playing = match &self.app {
            App::Ready(game) => game.touch_playing(),
            App::Loading(_) => false,
        };
        self.surface.active()
            && playing
            && !with_overlay(|o| o.menu.open || o.editor.is_some() || o.layout.is_some())
                .unwrap_or(false)
    }

    fn startup_loading(&self) -> bool {
        match &self.app {
            App::Loading(loading) => loading.startup_loading.is_some(),
            App::Ready(game) => game.startup_loading.is_some(),
        }
    }

    fn editing(&self) -> bool {
        with_overlay(|o| o.editor.is_some() || o.layout.is_some()).unwrap_or(false)
    }

    fn touch_context(&self) -> TouchContext {
        let mut context = match &self.app {
            App::Ready(game) => game.touch_context(),
            App::Loading(_) => TouchContext::default(),
        };
        if !self.surface.active() {
            context.screen = TouchScreen::Inactive;
        }
        if context.screen == TouchScreen::Playing && !self.in_game() {
            context.screen = TouchScreen::Menu;
        }
        context
    }

    /// Drop unpolled work; the game ledger releases only the virtual sources
    /// already emitted. No old world release is sent as a mouse event to a new menu.
    fn cancel_touch(&mut self) {
        flight_pad::cancel();
        STARLING_PAD.with(|p| p.set(PadState::default()));
        let pointer_held = self
            .contacts
            .values()
            .any(|c| matches!(c.role, Role::Pointer { held: true, .. }))
            || self
                .buttons
                .iter()
                .any(|(button, playing)| *button == MouseButton::Left && !playing);
        self.contacts.clear();
        self.buttons.clear();
        self.releases.clear();
        self.aim_clear = None;
        self.scrolling = None;
        self.last_slot_tap = None;
        with_overlay(|o| {
            o.bedrock.clear();
            o.starling.clear();
            o.feedback = TouchFeedback::default();
            o.controls.cancel();
            o.controls.take_events();
            o.menu.cancel();
            if let Some(editor) = &mut o.editor {
                editor.cancel_input();
            }
            if let Some(layout) = &mut o.layout {
                layout.release();
            }
        });
        if let App::Ready(game) = &mut self.app {
            game.end_touch_assembler();
            game.set_touch_aim(None);
            game.cancel_touch_input();
            game.cancel_zalith_input();
            for key in std::mem::take(&mut game.touch_input.zalith_keys) {
                if !game.touch_input.keyboard_keys.contains(&key) {
                    game.physical_keys.remove(&key);
                    game.debug_key(key, horizon_client::debug_keys::KeyAction::Release);
                    game.native_panel_key_event(key, false, false);
                    game.socket_key_input(key, "up");
                }
            }
            if pointer_held && !game.physical_buttons.contains(&MouseButton::Left) {
                // Stop drags without a synthetic release that could click the new screen.
                mod_create::cancel_value_drag();
                mod_aeronautics::cancel_value_drag();
                game.reset_inventory_clicks();
                game.dragging = false;
                game.ui.options.release();
                game.creative_screen.release();
                game.station_release();
                if let Some(title) = &mut game.title {
                    title.release();
                    title.release_field();
                }
            }
        }
    }

    fn sync_touch_lifecycle(&mut self) {
        let screen = self.screen();
        let game_screen = match &self.app {
            App::Ready(game) => Some(game.screen),
            App::Loading(_) => None,
        };
        let in_game = self.in_game();
        let resized = with_overlay(|o| o.screen != screen).unwrap_or(false);
        let piloting = in_game && flight_pad::piloting();
        if in_game != self.was_in_game
            || game_screen != self.was_screen
            || resized
            || piloting != self.was_piloting
        {
            self.cancel_touch();
        }
        flight_pad::set_visible(
            self.enabled
                && in_game
                && with_overlay(|o| o.shown && !o.settings.controls_hidden).unwrap_or(false),
        );
        self.was_piloting = piloting;
        self.was_in_game = in_game;
        self.was_screen = game_screen;
        let context = self.touch_context();
        let hud_height = match &self.app {
            App::Ready(game) => {
                let inputs = game.settings.gui_scale_inputs();
                let window = [screen.width as u32, screen.height as u32];
                let size =
                    horizon_client::window::GuiSize::new(window, inputs.requested, inputs.unicode)
                        .size;
                Some(size[1])
            }
            App::Loading(_) => None,
        };
        with_overlay(|o| {
            if resized {
                o.settings.fitted = 0.0;
            }
            o.screen = screen;
            o.in_game = in_game;
            o.bedrock
                .viewport(screen.width as u32, screen.height as u32);
            o.bedrock.context = context;
            o.starling
                .viewport(screen.width as u32, screen.height as u32);
            if let Some(height) = hud_height {
                o.bedrock.set_hud_height(height);
                o.starling.set_hud_height(height);
            }
            o.starling.in_menu = !in_game;
            o.starling.in_inventory = false;
        });
    }

    /// The frame is owned before borrowing Game; feedback goes back afterwards.
    fn poll_touch(&mut self) {
        self.poll_starling();
        let frame = with_overlay(|o| {
            if o.engine == Engine::Bedrock
                && o.shown
                && o.in_game
                && !o.settings.controls_hidden
                && !flight_pad::piloting()
            {
                Some(o.bedrock.poll_frame())
            } else {
                o.bedrock.clear();
                None
            }
        })
        .flatten();
        let mut settings = false;
        if let App::Ready(game) = &mut self.app {
            if let Some(frame) = frame {
                match game.apply_touch_frame(frame) {
                    Ok(open) => settings = open,
                    Err(e) => log::warn!("Tachyon: touch input: {e}"),
                }
            } else {
                game.cancel_touch_input();
            }
        }
        if settings {
            self.cancel_touch();
            with_overlay(|o| o.menu.open = true);
        }
        self.sync_touch_lifecycle();
    }

    /// Starling's controls each frame (its `pad.rs` `poll_pads`): their pad
    /// state goes to the game as a controller's, the touched point aims, a tap
    /// attacks the entity under it or uses, a hold on an item used by holding
    /// uses it, and its buttons for chat, settings, debug and the camera act.
    fn poll_starling(&mut self) {
        let polled = with_overlay(|o| {
            if o.engine != Engine::Starling
                || !o.shown
                || !o.in_game
                || o.settings.controls_hidden
                || flight_pad::piloting()
            {
                o.starling.clear();
                return None;
            }
            let st = &mut o.starling;
            let state = st.poll_state();
            let requests = [
                std::mem::take(&mut st.chat_requested),
                std::mem::take(&mut st.settings_requested),
                std::mem::take(&mut st.debug_requested),
                std::mem::take(&mut st.perspective_requested),
            ];
            Some((
                state,
                st.aim,
                st.take_tap(),
                st.holding,
                st.holding_use,
                requests,
            ))
        })
        .flatten();
        let Some((mut state, aim, tap, holding, holding_use, requests)) = polled else {
            STARLING_PAD.with(|p| p.set(PadState::default()));
            return;
        };
        let mut settings = false;
        if let App::Ready(game) = &mut self.app {
            if aim.is_some() {
                game.set_touch_aim(aim);
            }
            if aim.is_some() && holding && (holding_use || game.touch_hold_uses()) {
                state.triggers = [1.0, 0.0];
                with_overlay(|o| o.starling.latch_use());
            }
            if let Some(held_use) = tap {
                if game.entity_targeted() {
                    state.triggers[1] = 1.0;
                } else if !held_use {
                    state.triggers[0] = 1.0;
                }
            }
            let [chat, open, debug, perspective] = requests;
            if chat {
                tap_key(game, KeyCode::KeyT);
            } else if open {
                settings = true;
            } else if debug {
                tap_key(game, KeyCode::F3);
            } else if perspective {
                tap_key(game, KeyCode::F5);
            }
        }
        STARLING_PAD.with(|p| p.set(state));
        if settings {
            self.cancel_touch();
            with_overlay(|o| o.menu.open = true);
        }
    }

    /// A finger for Starling's controls while playing: true when they took it
    /// (Starling's `game.rs` touch handler). The menu ball and the hotbar keep
    /// theirs; every other finger moves, presses or looks through them.
    fn starling_touch(&mut self, finger: &Finger, at: (f32, f32), point: [f32; 2]) -> bool {
        let started = finger.phase == TouchPhase::Started;
        let ended = matches!(finger.phase, TouchPhase::Ended | TouchPhase::Cancelled);
        let screen = self.screen();
        let owned = with_overlay(|o| o.starling.owns_pointer(finger.id)).unwrap_or(false);
        if !owned {
            if !started {
                return false;
            }
            let free = with_overlay(|o| !o.menu.down(finger.id, at, screen)).unwrap_or(false);
            if !free {
                // The menu ball took it: the ordinary path follows it from here.
                self.contacts.insert(
                    finger.id,
                    Contact {
                        role: Role::Control,
                        start: at,
                        at,
                        since: Instant::now(),
                        moved: false,
                    },
                );
                return true;
            }
            let on_control = with_overlay(|o| o.starling.control_at_point(point)).unwrap_or(false);
            if !on_control && (self.hotbar_slot(at).is_some() || self.on_minimap(at)) {
                return false;
            }
            if !on_control {
                let aim = with_overlay(|o| !o.starling.crosshair())
                    .unwrap_or(false)
                    .then_some(point);
                if let Some(role) = self.assembler_contact(aim) {
                    self.contacts.insert(
                        finger.id,
                        Contact {
                            role,
                            start: at,
                            at,
                            since: Instant::now(),
                            moved: false,
                        },
                    );
                    return true;
                }
            }
        }
        let projectile = match &self.app {
            App::Ready(game) => game.touch_hold_uses(),
            App::Loading(_) => false,
        };
        let raw = with_overlay(|o| {
            if started {
                o.starling.hold_uses_item = projectile;
            }
            o.starling.update(finger.id, point, started, ended)
        })
        .unwrap_or([0.0, 0.0]);
        if (raw[0] != 0.0 || raw[1] != 0.0)
            && let App::Ready(game) = &mut self.app
        {
            let delta = with_overlay(|o| {
                horizon_client::touch::camera_delta_with_mouse(
                    raw,
                    screen.width as u32,
                    screen.height as u32,
                    &o.starling.settings,
                    game.settings.sensitivity,
                    game.settings.invert_x,
                    game.settings.invert_y,
                    game.zoom_turn_scale() as f32,
                )
            })
            .unwrap_or([0.0, 0.0]);
            game.turn_player(f64::from(delta[0]) / 0.15, f64::from(delta[1]) / 0.15);
        }
        true
    }

    fn restore_surface(&mut self, now: Instant) {
        let detached = self.renderer().is_some_and(|r| r.detached());
        if !self.surface.should_restore(now, detached) {
            return;
        }
        let Some(window) = self.window().cloned() else {
            return;
        };
        let size = window.inner_size();
        if !self.surface.size_ready(now, size.width, size.height) {
            return;
        }
        let Some(renderer) = self.renderer() else {
            return;
        };
        if let Err(e) = renderer.recreate_surface() {
            renderer.suspended = true;
            self.surface.failed(now);
            log::warn!("Tachyon: waiting for the Android window surface: {e}");
            return;
        }
        renderer.resize(size.width, size.height);
        log::info!(
            "Tachyon: Android surface restored at {}x{}",
            size.width,
            size.height
        );
        window.request_redraw();
    }

    pub fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.surface.set_active(true);
        if self.window().is_none() {
            self.app.resumed(event_loop);
            return;
        }
        self.restore_surface(Instant::now());
        if let App::Ready(game) = &mut self.app {
            game.audio.set_output(true);
        }
        if with_overlay(|o| o.settings.gyroscope).unwrap_or(false) {
            jni::gyroscope(true);
        }
        if let Some(w) = self.window() {
            w.request_redraw();
        }
    }

    /// The app left the screen and its window with it.
    pub fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        self.surface.set_active(false);
        self.cancel_touch();
        self.ask_keyboard(false);
        jni::gyroscope(false);
        self.forced_keyboard = false;
        if let Some(renderer) = self.renderer() {
            renderer.suspend_window();
        }
        GAMEPAD.with(|g| g.set(PadState::default()));
        if let App::Ready(game) = &mut self.app {
            game.audio.set_output(false);
        }
    }

    pub fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if matches!(
            &event,
            WindowEvent::Focused(false) | WindowEvent::Resized(_)
        ) {
            self.cancel_touch();
        }
        match event {
            WindowEvent::Touch(finger) => {
                with_overlay(|o| o.controls.gamepad = false);
                self.touch(event_loop, id, finger);
            }
            WindowEvent::KeyboardInput { event: key, .. }
                if key.physical_key == PhysicalKey::Code(KeyCode::BrowserBack) =>
            {
                if key.state == ElementState::Pressed && !key.repeat {
                    self.back();
                }
            }
            WindowEvent::KeyboardInput { event: key, .. }
                if matches!(
                    key.physical_key,
                    PhysicalKey::Unidentified(NativeKeyCode::Android(_))
                ) =>
            {
                if let PhysicalKey::Unidentified(NativeKeyCode::Android(code)) = key.physical_key
                    && let Some(button) = pad_button(code)
                {
                    let down = key.state == ElementState::Pressed;
                    GAMEPAD.with(|g| {
                        let mut state = g.get();
                        state.set(button, down);
                        if button == PadButton::LeftTrigger {
                            state.triggers[0] = if down { 1.0 } else { 0.0 };
                        }
                        if button == PadButton::RightTrigger {
                            state.triggers[1] = if down { 1.0 } else { 0.0 };
                        }
                        g.set(state);
                    });
                    with_overlay(|o| o.controls.gamepad = true);
                }
            }
            event => self.app.window_event(event_loop, id, event),
        }
        self.sync_touch_lifecycle();
    }

    pub fn device_event(&mut self, event_loop: &ActiveEventLoop, id: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::Motion { axis, value } = event {
            // Android's axis numbers (MotionEvent.AXIS_*); sticks point up as minus.
            let v = value as f32;
            GAMEPAD.with(|g| {
                let mut s = g.get();
                match axis {
                    0 => s.left[0] = v,
                    1 => s.left[1] = -v,
                    11 => s.right[0] = v,
                    14 => s.right[1] = -v,
                    17 | 23 => s.triggers[0] = v.max(0.0),
                    18 | 22 => s.triggers[1] = v.max(0.0),
                    15 => {
                        s.set(PadButton::DPadLeft, v < -0.5);
                        s.set(PadButton::DPadRight, v > 0.5);
                    }
                    16 => {
                        s.set(PadButton::DPadUp, v < -0.5);
                        s.set(PadButton::DPadDown, v > 0.5);
                    }
                    _ => {}
                }
                g.set(s);
            });
            if v.abs() > 0.3 {
                with_overlay(|o| o.controls.gamepad = true);
            }
            return;
        }
        self.app.device_event(event_loop, id, event);
    }

    pub fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        self.cancel_touch();
        jni::gyroscope(false);
        self.app.exiting(event_loop);
    }

    /// The back gesture: it leaves the editor or the menu, else does what Escape does.
    pub fn back(&mut self) {
        self.cancel_touch();
        if self.startup_loading() {
            match &mut self.app {
                App::Loading(loading) => {
                    loading.menu.pending = None;
                    loading.menu.perf.cancel_world_opening();
                }
                App::Ready(game) => {
                    let _ = game.pad_back();
                }
            }
            return;
        }
        let closed = with_overlay(|o| {
            if let Some(layout) = o.layout.take() {
                layout.cancel(&mut o.bedrock);
                true
            } else if let Some(editor) = &mut o.editor {
                if !editor.finish_typing() {
                    o.editor = None;
                    o.controls = load_controls_into(&o.controls);
                }
                true
            } else if o.menu.open {
                o.menu.open = false;
                true
            } else {
                false
            }
        })
        .unwrap_or(false);
        if closed {
            self.ask_keyboard(false);
            return;
        }
        if let App::Ready(game) = &mut self.app
            && let Err(e) = game.pad_back()
        {
            log::warn!("Horizon: back: {e}");
        }
    }

    pub fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.sync_touch_lifecycle();
        let now = Instant::now();
        // A missing surface only stops presentation. Keep ticking a LAN host.
        self.restore_surface(now);
        let screen = self.screen();
        let startup_loading = self.startup_loading();
        let in_game = self.in_game() && !self.editing();
        if now.duration_since(self.last_status) >= std::time::Duration::from_secs(10) {
            self.last_status = now;
            match &self.app {
                App::Ready(game) => {
                    let state = if game.title.is_some() {
                        "title"
                    } else if game.player.is_some() {
                        "world"
                    } else {
                        "joining"
                    };
                    let at = game.player.as_ref().map(|p| p.position);
                    log::info!("Tachyon status: {state}, playing {in_game}, player at {at:?}");
                    // Where Bedrock's joystick and jump button are, in the
                    // window's pixels (the emulator test touches them).
                    let touch = with_overlay(|o| {
                        use horizon_client::tachyon_touch::Control;
                        use horizon_client::touch::Control as StarlingControl;
                        match o.engine {
                            Engine::Bedrock => {
                                let centre = |c| o.bedrock.placement(c).center;
                                Some((
                                    o.engine.name(),
                                    centre(Control::Move),
                                    centre(Control::Jump),
                                ))
                            }
                            Engine::Starling => {
                                let centre = |c| o.starling.placement(c).center;
                                Some((
                                    o.engine.name(),
                                    centre(StarlingControl::Move),
                                    centre(StarlingControl::Jump),
                                ))
                            }
                            Engine::Zalith => None,
                        }
                    })
                    .flatten();
                    if let Some((engine, m, j)) = touch.filter(|_| state == "world") {
                        let (w, h) = (screen.width, screen.height);
                        log::info!(
                            "Tachyon touch: {engine}, move at {:.0},{:.0}, jump at {:.0},{:.0}, window {w:.0}x{h:.0}",
                            m[0] * w,
                            m[1] * h,
                            j[0] * w,
                            j[1] * h
                        );
                    }
                    // A hot phone slows down: a lower frame cap until it cools.
                    let heat = jni::platform("thermal", "")
                        .and_then(|s| s.trim().parse::<i32>().ok())
                        .unwrap_or(0);
                    let cap = thermal_cap(heat);
                    let was = THERMAL_CAP.swap(cap, std::sync::atomic::Ordering::Relaxed);
                    if was != cap {
                        log::info!("Tachyon: thermal status {heat}, frame cap {cap} (0: none)");
                    }
                    let perf = performance(game, &mut self.stats_mark);
                    if let Some(perf) = perf.filter(|_| state == "world") {
                        let fps = perf.split(" FPS").next().unwrap_or("?").to_owned();
                        let first = self.first_fps.get_or_insert(fps);
                        let memory =
                            resident_mb().map_or_else(|| "?".to_owned(), |m| format!("{m} MB"));
                        let heat = HEAT.get(heat.clamp(0, 6) as usize).copied().unwrap_or("?");
                        let minutes = game.started.elapsed().as_secs() / 60;
                        let perf = format!(
                            "{perf}; memory {memory}, heat {heat}, {first} FPS at first, {minutes} min since start"
                        );
                        log::info!("Tachyon performance: {perf}");
                        let _ = std::fs::write(self.home.join("tachyon-performance.txt"), &perf);
                    }
                }
                App::Loading(_) => log::info!("Tachyon status: loading"),
            }
        }
        let enabled = self.enabled && self.surface.active();
        let gyroscope = with_overlay(|o| {
            if o.screen != screen || o.settings.fitted == 0.0 {
                // A new screen: Auto fits the layout to it again.
                o.settings.fitted = o.controls.fitting_size(screen);
            }
            o.controls.size = o.settings.size.unwrap_or(o.settings.fitted);
            o.screen = screen;
            o.in_game = in_game;
            o.shown = enabled && !startup_loading;
            if startup_loading || in_game || o.editor.is_some() {
                o.pointer = None;
            } else if o.pointer.is_none() {
                // A screen opens with the pointer in the middle, as Zalith's does.
                o.pointer = Some((screen.width / 2.0, screen.height / 2.0));
            }
            o.settings.gyroscope
        })
        .unwrap_or(false);
        let (gx, gy) = jni::take_gyro();
        if gyroscope
            && in_game
            && let App::Ready(game) = &mut self.app
        {
            game.mouse.on_move(
                0.0,
                0.0,
                f64::from(gx * GYRO),
                f64::from(-gy * GYRO),
                true,
                true,
            );
        }
        self.keyboard_changed();
        self.typed();
        self.timers(event_loop, now);
        for (owner, button, _) in self.releases.extract_if(.., |(_, _, at)| now >= *at) {
            if let App::Ready(game) = &mut self.app {
                let _ = game.input_from(
                    Source::ZalithGesture(owner, button),
                    Vec::new(),
                    false,
                    false,
                );
            }
        }
        if self.aim_clear.is_some_and(|at| now >= at) {
            self.aim_clear = None;
            let aiming = (self.contacts.values()).any(|c| {
                matches!(
                    c.role,
                    Role::Look {
                        bedrock: Some(true),
                        ..
                    }
                )
            });
            if !aiming && let App::Ready(game) = &mut self.app {
                game.set_touch_aim(None);
            }
        }
        self.apply_control_events(event_loop);
        if let Some((lines, next)) = self.scrolling
            && now >= next
        {
            self.wheel(event_loop, lines);
            self.scrolling = Some((lines, now + Duration::from_millis(80)));
        }
        let editing = self.editing();
        if startup_loading {
            self.forced_keyboard = false;
            if self.keyboard {
                self.ask_keyboard(false);
            }
        } else if let App::Ready(game) = &mut self.app {
            let typing = !editing
                && (game.pad_typing()
                    || game
                        .title
                        .as_mut()
                        .is_some_and(|t| t.focused_field().is_some()));
            if !typing {
                self.keyboard_dismissed = false;
            }
            let want = self.surface.active()
                && ((typing && !self.keyboard_dismissed)
                    || self.forced_keyboard
                    || (editing && self.keyboard));
            if want != self.keyboard {
                self.ask_keyboard(want);
            }
        }
        self.poll_touch();
        self.app.about_to_wait(event_loop);
    }

    fn ask_keyboard(&mut self, show: bool) {
        self.keyboard = show;
        self.keyboard_asked = Instant::now();
        jni::show_keyboard(show);
    }

    /// The IME button: hides the keyboard where it shows, else shows it.
    fn toggle_keyboard(&mut self) {
        if self.keyboard_shown.unwrap_or(self.keyboard) {
            self.forced_keyboard = false;
            self.keyboard_dismissed = true;
            if self.keyboard {
                self.ask_keyboard(false);
            } else {
                // It showed without the game asking.
                jni::show_keyboard(false);
            }
        } else {
            self.forced_keyboard = true;
            self.keyboard_dismissed = false;
            self.ask_keyboard(true);
        }
    }

    /// Android showed or hid the keyboard, whether or not the game asked.
    fn keyboard_changed(&mut self) {
        let Some((shown, bottom)) = jni::take_keyboard() else {
            return;
        };
        IME_BOTTOM.set(if shown { bottom.max(0) } else { 0 });
        self.keyboard_shown = Some(shown);
        // A change just after a request may still be the one before it.
        if self.keyboard_asked.elapsed() < Duration::from_millis(600) {
            return;
        }
        if !shown && self.keyboard {
            // Its own arrow or a swipe hid it.
            self.keyboard = false;
            self.forced_keyboard = false;
            self.keyboard_dismissed = true;
            with_overlay(|o| {
                if let Some(editor) = o.editor.as_mut() {
                    editor.finish_typing();
                }
            });
        } else if shown && !self.keyboard {
            jni::show_keyboard(false);
        }
    }

    fn typed(&mut self) {
        let typed = jni::take_typed();
        if self.startup_loading() {
            if typed.contains(&Typed::Back) {
                self.back();
            }
            return;
        }
        if self.editing() {
            for t in typed {
                let done = with_overlay(|o| {
                    let editor = o.editor.as_mut()?;
                    match &t {
                        Typed::Text(text) => editor.type_text(text),
                        Typed::Backspace => editor.backspace(),
                        Typed::Enter | Typed::Back => return Some(editor.finish_typing()),
                    }
                    None
                })
                .flatten();
                if done.is_some() {
                    self.ask_keyboard(false);
                }
            }
            return;
        }
        let back = typed.contains(&Typed::Back);
        let App::Ready(game) = &mut self.app else {
            return;
        };
        for t in typed {
            match t {
                Typed::Text(text) => game.pad_osk_output(osk::Output::Text(text)),
                Typed::Backspace => game.pad_osk_output(osk::Output::Backspace),
                Typed::Enter => game.pad_osk_output(osk::Output::Enter),
                Typed::Back => {}
            }
        }
        if back {
            self.back();
        }
    }

    fn assembler_contact(&mut self, aim: Option<[f32; 2]>) -> Option<Role> {
        if self
            .contacts
            .values()
            .any(|c| matches!(c.role, Role::Assembler { .. }))
        {
            return None;
        }
        let App::Ready(game) = &mut self.app else {
            return None;
        };
        if game.assembler_pull.is_some() {
            return None;
        }
        let saved = game.touch_aim;
        game.set_touch_aim(aim);
        let target = game.assembler_target();
        game.set_touch_aim(saved);
        Some(Role::Assembler {
            target: target?,
            held: false,
        })
    }

    /// Long presses: the menu pointer's button, the hotbar's drop and a gesture's hold.
    fn timers(&mut self, event_loop: &ActiveEventLoop, now: Instant) {
        let mut hold = false;
        let mut drop = false;
        let mut gestures = Vec::new();
        // Bedrock's hold uses an item that is used by holding (food, a bow,
        // a shield); otherwise it mines, as Zalith's hold attacks.
        let hold_uses = matches!(&self.app, App::Ready(game) if game.touch_hold_uses());
        for (&owner, contact) in &mut self.contacts {
            if let Role::Assembler { target, held } = &mut contact.role {
                // A timer may win the race with the next motion event. Count the
                // displacement already recorded by Moved exactly once in either path.
                let dx = contact.at.0 - contact.start.0;
                let dy = contact.at.1 - contact.start.1;
                if !*held
                    && assembler::touch_intent(now - contact.since, dx.hypot(dy) / self.dp)
                        == TouchIntent::Pull
                    && let App::Ready(game) = &mut self.app
                    && game.begin_touch_assembler(*target)
                {
                    *held = true;
                    jni::vibrate(12);
                    game.drag_touch_assembler(dx, dy, self.dp);
                }
                continue;
            }
            if contact.moved || now - contact.since < LONG_PRESS {
                continue;
            }
            match &mut contact.role {
                Role::Pointer {
                    move_only: false,
                    held,
                } if !*held => {
                    *held = true;
                    hold = true;
                }
                Role::Hotbar { dropped, .. } if !*dropped => {
                    *dropped = true;
                    drop = true;
                }
                Role::Look {
                    gestures: true,
                    held,
                    bedrock,
                } if held.is_none() => {
                    let button = if bedrock.is_some() && hold_uses {
                        MouseButton::Right
                    } else {
                        MouseButton::Left
                    };
                    *held = Some(button);
                    gestures.push((owner, button));
                }
                _ => {}
            }
        }
        let Some(id) = self.window().map(|w| w.id()) else {
            return;
        };
        if hold {
            self.menu_mouse(event_loop, id, MouseButton::Left, true);
        }
        if let App::Ready(game) = &mut self.app {
            if drop {
                tap_key(game, KeyCode::KeyQ);
                jni::vibrate(15);
            }
            for (owner, button) in gestures {
                let _ = game.input_from(
                    Source::ZalithGesture(owner, button),
                    vec![Err(button)],
                    true,
                    false,
                );
            }
        }
    }

    fn pointer(&self) -> (f32, f32) {
        with_overlay(|o| o.pointer).flatten().unwrap_or((0.0, 0.0))
    }

    /// The cursor where the menu's pointer is, and a button pressed or released there.
    fn menu_mouse(
        &mut self,
        event_loop: &ActiveEventLoop,
        id: WindowId,
        button: MouseButton,
        pressed: bool,
    ) {
        let at = self.pointer();
        let device_id = DeviceId::dummy();
        self.app.window_event(
            event_loop,
            id,
            WindowEvent::CursorMoved {
                device_id,
                position: winit::dpi::PhysicalPosition::new(f64::from(at.0), f64::from(at.1)),
            },
        );
        if let App::Ready(game) = &mut self.app {
            if !pressed && game.physical_buttons.contains(&button) {
                return;
            }
            game.touch_input.window_mouse = Some(Source::ZalithPointer(button));
        }
        self.app.window_event(
            event_loop,
            id,
            WindowEvent::MouseInput {
                device_id,
                state: if pressed {
                    ElementState::Pressed
                } else {
                    ElementState::Released
                },
                button,
            },
        );
        if let App::Ready(game) = &mut self.app {
            game.touch_input.window_mouse = None;
        }
    }

    fn move_pointer(
        &mut self,
        event_loop: &ActiveEventLoop,
        id: WindowId,
        delta: (f32, f32),
        absolute: Option<(f32, f32)>,
    ) {
        let screen = self.screen();
        let at = with_overlay(|o| {
            let p = o
                .pointer
                .unwrap_or((screen.width / 2.0, screen.height / 2.0));
            let (x, y) = absolute.unwrap_or((p.0 + delta.0, p.1 + delta.1));
            let p = (x.clamp(0.0, screen.width), y.clamp(0.0, screen.height));
            o.pointer = Some(p);
            p
        })
        .unwrap_or_default();
        self.app.window_event(
            event_loop,
            id,
            WindowEvent::CursorMoved {
                device_id: DeviceId::dummy(),
                position: winit::dpi::PhysicalPosition::new(f64::from(at.0), f64::from(at.1)),
            },
        );
    }

    fn wheel(&mut self, event_loop: &ActiveEventLoop, lines: f32) {
        let Some(id) = self.window().map(|w| w.id()) else {
            return;
        };
        self.app.window_event(
            event_loop,
            id,
            WindowEvent::MouseWheel {
                device_id: DeviceId::dummy(),
                delta: MouseScrollDelta::LineDelta(0.0, lines),
                phase: TouchPhase::Moved,
            },
        );
    }

    /// A mouse button from the controls: the game's in the world, the
    /// menu pointer's over a screen.
    fn mouse_button(&mut self, event_loop: &ActiveEventLoop, button: MouseButton, pressed: bool) {
        let destination = if pressed {
            let in_game = self.in_game();
            self.buttons.push((button, in_game));
            Some(in_game)
        } else {
            self.buttons
                .extract_if(.., |(b, _)| *b == button)
                .next()
                .map(|(_, playing)| playing)
        };
        if destination == Some(true) {
            if let App::Ready(game) = &mut self.app {
                let _ = game.input_from(
                    Source::ZalithMouse(button),
                    vec![Err(button)],
                    pressed,
                    false,
                );
            }
        } else if destination == Some(false)
            && let Some(id) = self.window().map(|w| w.id())
        {
            self.menu_mouse(event_loop, id, button, pressed);
        }
    }

    /// What the controls asked for: keys, mouse buttons, the launcher's events.
    fn apply_control_events(&mut self, event_loop: &ActiveEventLoop) {
        let events = with_overlay(|o| o.controls.take_events()).unwrap_or_default();
        if self.startup_loading() {
            // Drain queued events without activating a hidden menu or mod shortcut.
            return;
        }
        for event in events {
            match event {
                ControlEvent::Key { name, pressed } | ControlEvent::Launcher { name, pressed }
                    if mouse_button(&name).is_some() =>
                {
                    self.mouse_button(event_loop, mouse_button(&name).unwrap(), pressed);
                }
                ControlEvent::Key { name, pressed } => {
                    let Some(key) = glfw_key(&name) else {
                        log::warn!("Horizon: the control layout's key {name} has no key here");
                        continue;
                    };
                    if let App::Ready(game) = &mut self.app {
                        // As a keyboard's key goes (window_event): held for the F3
                        // combinations, the debug keys first, then the game's.
                        if pressed {
                            game.touch_input.zalith_keys.insert(key);
                            game.physical_keys.insert(key);
                        } else {
                            game.touch_input.zalith_keys.remove(&key);
                            if !game.touch_input.keyboard_keys.contains(&key) {
                                game.physical_keys.remove(&key);
                            }
                        }
                        let action = if pressed {
                            horizon_client::debug_keys::KeyAction::Press
                        } else {
                            horizon_client::debug_keys::KeyAction::Release
                        };
                        let last_owner = pressed || !game.physical_keys.contains(&key);
                        if last_owner && game.debug_key(key, action) {
                            continue;
                        }
                        // The native mods' keys (zoom, megamap, the quest book) too.
                        if last_owner {
                            game.native_panel_key_event(key, pressed, false);
                            game.socket_key_input(key, if pressed { "down" } else { "up" });
                        }
                        if key == KeyCode::Escape {
                            if pressed {
                                let _ = game.pad_back();
                            }
                        } else {
                            // Zalith's GLFW tokens stay canonical, without the
                            // keyboard rebinding that future raw custom keys use.
                            let _ = game.input_from(
                                Source::ZalithKey(key),
                                vec![Ok(key)],
                                pressed,
                                false,
                            );
                        }
                    }
                }
                ControlEvent::Launcher { name, pressed } => match name.as_str() {
                    "launcher.event.switch_ime" if pressed => self.toggle_keyboard(),
                    "launcher.event.scroll_up" | "launcher.event.scroll_down" => {
                        let lines = if name.ends_with("up") { 1.0 } else { -1.0 };
                        self.scrolling = pressed.then(|| (lines, Instant::now()));
                    }
                    "launcher.event.scroll_up.single" if pressed => self.wheel(event_loop, 1.0),
                    "launcher.event.scroll_down.single" if pressed => self.wheel(event_loop, -1.0),
                    "launcher.event.switch_menu" if pressed => {
                        with_overlay(|o| o.menu.open = !o.menu.open);
                    }
                    _ => {}
                },
                ControlEvent::SendText(text) => {
                    if let App::Ready(game) = &mut self.app {
                        if game.screen != Screen::Chat {
                            tap_key(game, KeyCode::KeyT);
                        }
                        game.pad_osk_output(osk::Output::Text(text));
                        game.pad_osk_output(osk::Output::Enter);
                    }
                }
            }
        }
    }

    /// A choice from the game menu.
    fn choose(&mut self, choice: Choice) {
        if matches!(
            choice,
            Choice::EditControls | Choice::Gestures | Choice::Size
        ) && with_overlay(|o| o.engine != Engine::Zalith).unwrap_or(false)
        {
            return;
        }
        self.cancel_touch();
        let home = self.home.clone();
        match choice {
            Choice::Engine => {
                // The other engine from the next frame; the fingers were
                // released above, so nothing stays held across the switch.
                let engine = with_overlay(|o| {
                    o.engine = o.engine.next();
                    match o.engine {
                        Engine::Bedrock => o.bedrock = load_bedrock(&home),
                        Engine::Starling => o.starling = load_starling(&home),
                        Engine::Zalith => {}
                    }
                    o.engine
                })
                .unwrap_or_default();
                set_preference(&home, "touchEngine", Some(engine.name()));
                log::info!("Tachyon: touch engine {engine:?}");
            }
            Choice::Scheme | Choice::BedrockMouse | Choice::Starling(_) => {
                with_overlay(|o| {
                    let (path, result) = match o.engine {
                        Engine::Starling => {
                            let s = &mut o.starling.settings;
                            if let Choice::Starling(action) = choice {
                                action.apply(s);
                            } else {
                                (s.mode, s.split_controls) = next_scheme(
                                    s.mode,
                                    s.split_controls,
                                    &horizon_client::touch::Mode::SCHEMES,
                                );
                            }
                            let path = home.join("touch/starling.json");
                            let result = s.save_to(&path);
                            (path, result)
                        }
                        Engine::Bedrock
                            if matches!(choice, Choice::Scheme | Choice::BedrockMouse) =>
                        {
                            let s = &mut o.bedrock.settings;
                            if choice == Choice::BedrockMouse {
                                s.virtual_mouse = !s.virtual_mouse;
                            } else {
                                (s.mode, s.split_controls) = next_scheme(
                                    s.mode,
                                    s.split_controls,
                                    &horizon_client::tachyon_touch::Mode::SCHEMES,
                                );
                            }
                            s.sanitize();
                            let path = home.join("touch/bedrock.json");
                            let result = std::fs::create_dir_all(home.join("touch"))
                                .and_then(|()| std::fs::write(&path, s.to_json()?));
                            (path, result)
                        }
                        _ => return,
                    };
                    if let Err(e) = result {
                        log::warn!("Tachyon: touch settings {}: {e}", path.display());
                    }
                });
            }
            Choice::EditBedrock => {
                with_overlay(|o| {
                    if o.engine == Engine::Bedrock {
                        o.menu.open = false;
                        o.layout = Some(controls::bedrock_editor::Layout::new(&o.bedrock));
                    }
                });
            }
            Choice::EditControls => {
                if self.in_game()
                    && let App::Ready(game) = &mut self.app
                {
                    // The world pauses behind the editor.
                    let _ = game.pad_back();
                }
                with_overlay(|o| {
                    o.menu.open = false;
                    let controls = std::mem::replace(&mut o.controls, Controls::default_layout());
                    o.editor = Some(Editor::new(controls));
                });
            }
            Choice::Gestures => {
                let on = with_overlay(|o| {
                    o.settings.gestures = !o.settings.gestures;
                    o.settings.gestures
                })
                .unwrap_or(false);
                set_flag(&home, "touchGestures", on);
            }
            Choice::Gyroscope => {
                let on = with_overlay(|o| {
                    o.settings.gyroscope = !o.settings.gyroscope;
                    o.settings.gyroscope
                })
                .unwrap_or(false);
                set_flag(&home, "touchGyroscope", on);
                jni::gyroscope(on);
            }
            Choice::Opacity => {
                let opacity = with_overlay(|o| {
                    o.settings.opacity = match o.settings.opacity {
                        v if v > 0.8 => 0.75,
                        v if v > 0.6 => 0.5,
                        v if v > 0.3 => 0.25,
                        _ => 1.0,
                    };
                    o.settings.opacity
                })
                .unwrap_or(1.0);
                set_preference(&home, "touchOpacity", Some(&opacity.to_string()));
            }
            Choice::HideControls => {
                with_overlay(|o| {
                    o.settings.controls_hidden = !o.settings.controls_hidden;
                    o.controls.release_all();
                });
            }
            Choice::Size => {
                let size = with_overlay(|o| {
                    // Auto, then the sizes from the largest down.
                    o.settings.size = match o.settings.size {
                        None => Some(1.2),
                        Some(v) if v > 0.65 => Some(((v - 0.1) * 10.0).round() / 10.0),
                        Some(_) => None,
                    };
                    o.controls.release_all();
                    o.settings.size
                })
                .flatten();
                set_preference(&home, "touchSize", size.map(|v| v.to_string()).as_deref());
            }
            Choice::Interface => {
                let on = with_overlay(|o| {
                    o.settings.larger_interface = !o.settings.larger_interface;
                    o.settings.larger_interface
                })
                .unwrap_or(false);
                set_flag(&home, "largerInterface", on);
                set_larger_interface(on);
                if let Some(w) = self.window() {
                    w.request_redraw();
                }
            }
            Choice::DebugSize => {
                let next = with_overlay(|o| {
                    o.settings.debug_scale = match o.settings.debug_scale {
                        0 => 3,
                        n @ 3..=5 => n + 1,
                        6 => -1,
                        _ => 0,
                    };
                    o.settings.debug_scale
                })
                .unwrap_or(0);
                if let App::Ready(game) = &mut self.app {
                    game.settings
                        .file
                        .set("debugGuiScale", horizon_client::options_file::V::Int(next));
                    game.settings.save(&Game::options_path());
                }
            }
            Choice::OrbitalWheel => {
                with_overlay(|o| o.menu.open = false);
                if self.in_game()
                    && let App::Ready(game) = &mut self.app
                {
                    super::orbital_glue::command(game, "orbital wheel");
                }
            }
            Choice::Keyboard => {
                self.toggle_keyboard();
                with_overlay(|o| o.menu.open = false);
            }
            Choice::Pause => {
                with_overlay(|o| o.menu.open = false);
                if let App::Ready(game) = &mut self.app {
                    let _ = game.pad_back();
                }
            }
            Choice::Close => {
                with_overlay(|o| o.menu.open = false);
            }
        }
    }

    fn touch(&mut self, event_loop: &ActiveEventLoop, id: WindowId, finger: Finger) {
        if finger.phase == TouchPhase::Cancelled {
            self.cancel_touch();
            return;
        }
        self.sync_touch_lifecycle();
        if !self.surface.active() || self.startup_loading() {
            return;
        }
        let at = (finger.location.x as f32, finger.location.y as f32);
        let now = Instant::now();
        let screen = self.screen();
        let point = [at.0 / screen.width.max(1.0), at.1 / screen.height.max(1.0)];
        let elapsed = now.saturating_duration_since(self.touch_epoch);
        if self.enabled && self.editing() {
            if with_overlay(|o| {
                let Some(layout) = &mut o.layout else {
                    return false;
                };
                if finger.phase == TouchPhase::Cancelled {
                    layout.release();
                } else if layout.touch(
                    &mut o.bedrock,
                    screen,
                    finger.id,
                    at,
                    finger.phase == TouchPhase::Started,
                    finger.phase == TouchPhase::Ended,
                    &self.home,
                ) {
                    o.layout = None;
                }
                true
            })
            .unwrap_or(false)
            {
                return;
            }
            self.edit_touch(finger.id, finger.phase, at, screen);
            return;
        }
        let in_game = self.in_game();
        // Share the HUD's hit regions between touch schemes. Keep a finger's
        // original owner until release, even when it crosses another button.
        if in_game
            && self.enabled
            && match finger.phase {
                TouchPhase::Started => flight_pad::start(finger.id, point),
                TouchPhase::Moved => flight_pad::moved(finger.id, point),
                TouchPhase::Ended => flight_pad::end(finger.id, point),
                TouchPhase::Cancelled => false,
            }
        {
            return;
        }
        let piloting = in_game && flight_pad::piloting();
        if in_game
            && self.enabled
            && !piloting
            && with_overlay(|o| o.engine == Engine::Starling && !o.settings.controls_hidden)
                .unwrap_or(false)
            && !self.contacts.contains_key(&finger.id)
            && self.starling_touch(&finger, at, point)
        {
            return;
        }
        let slop = SLOP * self.dp;
        match finger.phase {
            TouchPhase::Started => {
                let enabled = self.enabled;
                let hotbar = self.hotbar_slot(at);
                let claim = with_overlay(|o| {
                    if !enabled {
                        return Claim::None;
                    }
                    if o.menu.down(finger.id, at, screen) {
                        return Claim::Taken;
                    }
                    if piloting && hotbar.is_none() {
                        return Claim::MoveOnly;
                    }
                    if o.settings.controls_hidden || piloting {
                        return Claim::None;
                    }
                    match o.engine {
                        Engine::Zalith => o.controls.down(finger.id, at, in_game, screen),
                        Engine::Bedrock if in_game && o.bedrock.down(finger.id, point, elapsed) => {
                            Claim::Taken
                        }
                        _ => Claim::None,
                    }
                })
                .unwrap_or(Claim::None);
                // Bedrock's world gestures are off in crosshair mode unless
                // asked for; outside it a tap or a hold aims at the finger.
                let bedrock = with_overlay(|o| {
                    let s = &o.bedrock.settings;
                    (o.engine == Engine::Bedrock && (!s.crosshair() || s.crosshair_gestures))
                        .then_some(!s.crosshair())
                })
                .flatten();
                let gestures = bedrock.is_some()
                    || with_overlay(|o| o.engine == Engine::Zalith && o.settings.gestures)
                        .unwrap_or(false);
                let role = match claim {
                    Claim::Taken => Role::Control,
                    Claim::MoveOnly if in_game => Role::Look {
                        gestures: false,
                        held: None,
                        bedrock: None,
                    },
                    Claim::MoveOnly => Role::Pointer {
                        move_only: true,
                        held: false,
                    },
                    Claim::None => match hotbar {
                        Some(slot) if in_game => {
                            self.select_slot(slot);
                            Role::Hotbar {
                                slot,
                                dropped: false,
                            }
                        }
                        _ if in_game => Role::Look {
                            gestures,
                            held: None,
                            bedrock,
                        },
                        _ => Role::Pointer {
                            move_only: false,
                            held: false,
                        },
                    },
                };
                let mut role = if matches!(role, Role::Look { .. }) && !self.on_minimap(at) {
                    self.assembler_contact((bedrock == Some(true)).then_some(point))
                        .unwrap_or(role)
                } else {
                    role
                };
                if matches!(
                    role,
                    Role::Pointer {
                        move_only: false,
                        ..
                    }
                ) && enabled
                    && with_overlay(|o| {
                        o.engine.direct_touch(if o.engine == Engine::Bedrock {
                            o.bedrock.settings.virtual_mouse
                        } else {
                            o.starling.settings.virtual_mouse_enabled
                        })
                    })
                    .unwrap_or(false)
                {
                    // Keep a second finger from moving a held click or triggering another tap.
                    if self
                        .contacts
                        .values()
                        .any(|c| matches!(c.role, Role::Pointer { .. }))
                    {
                        return;
                    }
                    self.move_pointer(event_loop, id, (0.0, 0.0), Some(at));
                    // A slider needs button-down at the first finger coordinate. Ordinary
                    // menus retain tap-on-release and virtual pointer behaviour.
                    if matches!(&self.app, App::Ready(game) if game.mod_screen().is_some())
                        && (mod_create::value_board_open() || mod_aeronautics::value_box_open())
                    {
                        self.menu_mouse(event_loop, id, MouseButton::Left, true);
                        role = Role::Pointer {
                            move_only: false,
                            held: true,
                        };
                    }
                }
                if matches!(
                    role,
                    Role::Look {
                        bedrock: Some(true),
                        ..
                    }
                ) && let App::Ready(game) = &mut self.app
                {
                    game.set_touch_aim(Some(point));
                    self.aim_clear = None;
                }
                self.contacts.insert(
                    finger.id,
                    Contact {
                        role,
                        start: at,
                        at,
                        since: now,
                        moved: false,
                    },
                );
            }
            TouchPhase::Moved => {
                if self.enabled {
                    with_overlay(|o| {
                        if o.menu.holds(finger.id) {
                            o.menu.moved(finger.id, at, screen);
                        } else if o.engine == Engine::Bedrock {
                            o.bedrock.moved(finger.id, point);
                        } else {
                            o.controls.moved(finger.id, at, in_game, screen);
                        }
                    });
                }
                let hotbar = self.hotbar_slot(at);
                let Some(contact) = self.contacts.get_mut(&finger.id) else {
                    return;
                };
                let last = contact.at;
                contact.at = at;
                if !contact.moved && (at.0 - contact.start.0).hypot(at.1 - contact.start.1) > slop {
                    contact.moved = true;
                }
                let delta = (at.0 - last.0, at.1 - last.1);
                let moved = contact.moved;
                if let Role::Assembler { target, held } = &mut contact.role {
                    let stroke = (at.0 - contact.start.0, at.1 - contact.start.1);
                    let intent = assembler::touch_intent(
                        now - contact.since,
                        stroke.0.hypot(stroke.1) / self.dp,
                    );
                    if *held || intent == TouchIntent::Pull {
                        if let App::Ready(game) = &mut self.app {
                            // A coalesced drag can cross the entire track before a timer tick.
                            let motion = if *held {
                                delta
                            } else {
                                if !game.begin_touch_assembler(*target) {
                                    return;
                                }
                                *held = true;
                                jni::vibrate(12);
                                stroke
                            };
                            game.drag_touch_assembler(motion.0, motion.1, self.dp);
                            game.last_input = now;
                        }
                        return;
                    }
                    if intent == TouchIntent::Wait {
                        return;
                    }
                    contact.role = Role::Look {
                        gestures: false,
                        held: None,
                        bedrock: None,
                    };
                }
                match &mut contact.role {
                    Role::Look { bedrock, held, .. } => {
                        if let App::Ready(game) = &mut self.app {
                            // Bedrock: a drag looks around and stops aiming at the
                            // finger, unless a hold already mines or uses there.
                            if *bedrock == Some(true) && moved {
                                game.set_touch_aim(held.is_some().then_some(point));
                            }
                            // Nor does a still finger turn the view.
                            if bedrock.is_none() || moved {
                                game.mouse.on_move(
                                    0.0,
                                    0.0,
                                    f64::from(delta.0),
                                    f64::from(delta.1),
                                    true,
                                    true,
                                );
                                game.last_input = now;
                            }
                        }
                    }
                    Role::Pointer { .. } => self.move_pointer(event_loop, id, delta, None),
                    Role::Hotbar { slot, dropped } => {
                        if let Some(over) = hotbar
                            && over != *slot
                            && !*dropped
                        {
                            *slot = over;
                            contact.moved = true;
                            self.last_slot_tap = None;
                            self.select_slot(over);
                        }
                    }
                    Role::Control | Role::Assembler { .. } => {}
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                let mut choice = None;
                if self.enabled {
                    choice = with_overlay(|o| {
                        let choice = o.menu.up(finger.id, at);
                        match o.engine {
                            Engine::Bedrock => o.bedrock.up(finger.id),
                            Engine::Zalith => o.controls.up(finger.id, screen),
                            // Its fingers end in `starling_touch`.
                            Engine::Starling => {}
                        }
                        choice
                    })
                    .flatten();
                    let ball = with_overlay(|o| o.menu.ball).unwrap_or((0.5, 0.05));
                    set_preference(
                        &self.home,
                        "touchMenuBall",
                        Some(&format!("{},{}", ball.0, ball.1)),
                    );
                }
                let Some(contact) = self.contacts.remove(&finger.id) else {
                    return;
                };
                if let Some(choice) = choice {
                    self.choose(choice);
                }
                let cancelled = finger.phase == TouchPhase::Cancelled;
                let quick = !contact.moved && !cancelled && now - contact.since <= LONG_PRESS;
                match contact.role {
                    Role::Assembler { held, target } => {
                        // Android cancellation coordinates may be unrelated to the last
                        // finger position. Never turn that jump into a completed lift.
                        if cancelled {
                            if held && let App::Ready(game) = &mut self.app {
                                game.end_touch_assembler();
                            }
                            self.sync_touch_lifecycle();
                            return;
                        }
                        // Even an entire stroke delivered at finger-up must obey the
                        // same camera/lever decision as a stream of motion samples.
                        let stroke = (at.0 - contact.start.0, at.1 - contact.start.1);
                        let intent = assembler::touch_intent(
                            now - contact.since,
                            stroke.0.hypot(stroke.1) / self.dp,
                        );
                        if let App::Ready(game) = &mut self.app
                            && (held
                                || (intent == TouchIntent::Pull
                                    && game.begin_touch_assembler(target)))
                        {
                            let delta = if held {
                                (at.0 - contact.at.0, at.1 - contact.at.1)
                            } else {
                                stroke
                            };
                            game.drag_touch_assembler(delta.0, delta.1, self.dp);
                            game.end_touch_assembler();
                        }
                    }
                    Role::Pointer {
                        move_only: false,
                        held,
                    } => {
                        if held {
                            if cancelled {
                                mod_create::cancel_value_drag();
                                mod_aeronautics::cancel_value_drag();
                            } else if at != contact.at
                                && (mod_create::value_board_open()
                                    || mod_aeronautics::value_box_open())
                            {
                                self.move_pointer(
                                    event_loop,
                                    id,
                                    (at.0 - contact.at.0, at.1 - contact.at.1),
                                    None,
                                );
                            }
                            self.menu_mouse(event_loop, id, MouseButton::Left, false);
                        } else if quick {
                            self.menu_mouse(event_loop, id, MouseButton::Left, true);
                            self.menu_mouse(event_loop, id, MouseButton::Left, false);
                        }
                    }
                    Role::Look {
                        gestures,
                        held,
                        bedrock,
                    } => {
                        let tap_minimap = quick
                            && held.is_none()
                            && self.on_minimap(contact.start)
                            && self.on_minimap(at);
                        if tap_minimap {
                            super::tachyon_mods::megamap_glue::open_world_map();
                        } else if let App::Ready(game) = &mut self.app {
                            if let Some(button) = held {
                                let _ = game.input_from(
                                    Source::ZalithGesture(finger.id, button),
                                    Vec::new(),
                                    false,
                                    false,
                                );
                            } else if gestures && quick {
                                // Zalith's gesture tap is the right button. Bedrock's
                                // attacks the entity it lands on, or else uses the
                                // item, unless the item is used by holding.
                                let button = match bedrock {
                                    None => Some(MouseButton::Right),
                                    Some(_) if game.entity_targeted() => Some(MouseButton::Left),
                                    Some(_) if game.touch_hold_uses() => None,
                                    Some(_) => Some(MouseButton::Right),
                                };
                                if let Some(button) = button {
                                    let _ = game.input_from(
                                        Source::ZalithGesture(finger.id, button),
                                        vec![Err(button)],
                                        true,
                                        false,
                                    );
                                    self.releases.push((
                                        finger.id,
                                        button,
                                        now + Duration::from_millis(60),
                                    ));
                                }
                            }
                        }
                        if bedrock == Some(true) {
                            // The click is taken at the next tick, through this point.
                            self.aim_clear = Some(now + Duration::from_millis(150));
                        }
                    }
                    Role::Hotbar { slot, dropped } if !dropped && quick => {
                        let double = self
                            .last_slot_tap
                            .is_some_and(|(last, at)| last == slot && now - at < DOUBLE_TAP);
                        if double {
                            self.last_slot_tap = None;
                            if let App::Ready(game) = &mut self.app {
                                tap_key(game, KeyCode::KeyF);
                            }
                        } else {
                            self.last_slot_tap = Some((slot, now));
                        }
                    }
                    _ => {}
                }
            }
        }
        self.sync_touch_lifecycle();
    }

    /// A finger on the layout editor.
    fn edit_touch(
        &mut self,
        finger: u64,
        phase: TouchPhase,
        at: (f32, f32),
        screen: ControlScreen,
    ) {
        let outcome = with_overlay(|o| {
            let editor = o.editor.as_mut()?;
            Some(match phase {
                TouchPhase::Started => {
                    editor.down(finger, at, screen);
                    Outcome::None
                }
                TouchPhase::Moved => {
                    editor.moved(finger, at, screen);
                    Outcome::None
                }
                TouchPhase::Ended | TouchPhase::Cancelled => editor.up(finger, at, screen),
            })
        })
        .flatten()
        .unwrap_or(Outcome::None);
        match outcome {
            Outcome::None => {}
            Outcome::Keyboard(show) => self.ask_keyboard(show),
            Outcome::Save => {
                let home = self.home.clone();
                let saved = with_overlay(|o| {
                    let editor = o.editor.take()?;
                    let result = save_layout(&home, editor.layout());
                    o.controls = editor.into_controls();
                    o.settings.fitted = 0.0;
                    Some(result)
                })
                .flatten();
                match saved {
                    Some(Ok(stem)) => log::info!("Horizon: saved the control layout {stem}"),
                    Some(Err(e)) => log::warn!("Horizon: the control layout was not saved: {e}"),
                    None => {}
                }
                self.ask_keyboard(false);
            }
            Outcome::Exit => {
                let home = self.home.clone();
                with_overlay(|o| {
                    if let Some(editor) = o.editor.take() {
                        let language = editor.into_controls().language;
                        o.controls = load_controls(&home);
                        o.controls.language = language;
                        o.settings.fitted = 0.0;
                    }
                });
                self.ask_keyboard(false);
            }
        }
    }

    /// The hotbar slot under `at` (physical pixels): vanilla's 9 slots of
    /// 20 GUI pixels, centred at the bottom.
    fn hotbar_slot(&self, at: (f32, f32)) -> Option<usize> {
        let screen = self.screen();
        let inputs = match &self.app {
            App::Ready(game) => game.settings.gui_scale_inputs(),
            App::Loading(_) => horizon_client::hud::GuiScale {
                requested: 0,
                unicode: false,
            },
        };
        let scale = HudBatch::new([screen.width as u32, screen.height as u32], inputs).scale;
        let slot = 20.0 * scale;
        let left = (screen.width - 9.0 * slot) / 2.0;
        if at.1 < screen.height - slot || at.0 < left || at.0 >= left + 9.0 * slot {
            return None;
        }
        Some((((at.0 - left) / slot) as usize).min(8))
    }

    /// True when `at` (physical pixels) falls inside Megamap's last-drawn HUD minimap frame.
    fn on_minimap(&self, at: (f32, f32)) -> bool {
        let Some([x, y, w, h]) = super::tachyon_mods::megamap_glue::minimap_hud_rect() else {
            return false;
        };
        let screen = self.screen();
        let inputs = match &self.app {
            App::Ready(game) => game.settings.gui_scale_inputs(),
            App::Loading(_) => horizon_client::hud::GuiScale {
                requested: 0,
                unicode: false,
            },
        };
        let scale = HudBatch::new([screen.width as u32, screen.height as u32], inputs)
            .scale
            .max(1.0);
        let gx = at.0 / scale;
        let gy = at.1 / scale;
        gx >= x && gx <= x + w && gy >= y && gy <= y + h
    }

    fn select_slot(&mut self, slot: usize) {
        if let App::Ready(game) = &mut self.app {
            game.selected = slot;
        }
    }
}

/// The controls as they were before an editing that was left unsaved.
fn load_controls_into(current: &Controls) -> Controls {
    let home = std::env::current_dir().unwrap_or_default();
    let mut controls = load_controls(&home);
    controls.language = current.language.clone();
    controls
}

/// GUI scales past vanilla's largest, for a phone's small screen: the GUI's
/// smallest height goes from vanilla's 240 GUI pixels to 160.
fn set_larger_interface(on: bool) {
    horizon_client::hud::GUI_MIN_HEIGHT.store(if on { 160 } else { 240 }, Ordering::Relaxed);
}

fn tap_key(game: &mut Game, key: KeyCode) {
    let source = Source::ZalithAction(key);
    let _ = game.input_from(source, vec![Ok(key)], true, false);
    let _ = game.input_from(source, Vec::new(), false, false);
}

/// Android's gamepad key codes (KeyEvent.KEYCODE_BUTTON_*) as the pad's buttons.
fn pad_button(code: u32) -> Option<PadButton> {
    Some(match code {
        96 => PadButton::South,
        97 => PadButton::East,
        99 => PadButton::West,
        100 => PadButton::North,
        102 => PadButton::LeftBumper,
        103 => PadButton::RightBumper,
        104 => PadButton::LeftTrigger,
        105 => PadButton::RightTrigger,
        106 => PadButton::LeftStick,
        107 => PadButton::RightStick,
        108 => PadButton::Start,
        109 | 110 => PadButton::Select,
        _ => return None,
    })
}

fn mouse_button(name: &str) -> Option<MouseButton> {
    Some(match name {
        "GLFW_MOUSE_BUTTON_LEFT" | "GLFW_MOUSE_BUTTON_1" => MouseButton::Left,
        "GLFW_MOUSE_BUTTON_RIGHT" | "GLFW_MOUSE_BUTTON_2" => MouseButton::Right,
        "GLFW_MOUSE_BUTTON_MIDDLE" | "GLFW_MOUSE_BUTTON_3" => MouseButton::Middle,
        "GLFW_MOUSE_BUTTON_4" => MouseButton::Back,
        "GLFW_MOUSE_BUTTON_5" => MouseButton::Forward,
        _ => return None,
    })
}

/// A GLFW key name (`GLFW_KEY_E`) as the key it names.
fn glfw_key(name: &str) -> Option<KeyCode> {
    use KeyCode as K;
    let key = name.strip_prefix("GLFW_KEY_")?;
    if key.len() == 1 {
        let c = key.as_bytes()[0];
        return Some(match c {
            b'A'..=b'Z' => [
                K::KeyA,
                K::KeyB,
                K::KeyC,
                K::KeyD,
                K::KeyE,
                K::KeyF,
                K::KeyG,
                K::KeyH,
                K::KeyI,
                K::KeyJ,
                K::KeyK,
                K::KeyL,
                K::KeyM,
                K::KeyN,
                K::KeyO,
                K::KeyP,
                K::KeyQ,
                K::KeyR,
                K::KeyS,
                K::KeyT,
                K::KeyU,
                K::KeyV,
                K::KeyW,
                K::KeyX,
                K::KeyY,
                K::KeyZ,
            ][usize::from(c - b'A')],
            b'0'..=b'9' => [
                K::Digit0,
                K::Digit1,
                K::Digit2,
                K::Digit3,
                K::Digit4,
                K::Digit5,
                K::Digit6,
                K::Digit7,
                K::Digit8,
                K::Digit9,
            ][usize::from(c - b'0')],
            _ => return None,
        });
    }
    if let Some(n) = key.strip_prefix('F').and_then(|n| n.parse::<usize>().ok()) {
        return [
            K::F1,
            K::F2,
            K::F3,
            K::F4,
            K::F5,
            K::F6,
            K::F7,
            K::F8,
            K::F9,
            K::F10,
            K::F11,
            K::F12,
            K::F13,
            K::F14,
            K::F15,
            K::F16,
            K::F17,
            K::F18,
            K::F19,
            K::F20,
            K::F21,
            K::F22,
            K::F23,
            K::F24,
            K::F25,
        ]
        .get(n.wrapping_sub(1))
        .copied();
    }
    if let Some(n) = key
        .strip_prefix("KP_")
        .and_then(|n| n.parse::<usize>().ok())
    {
        return [
            K::Numpad0,
            K::Numpad1,
            K::Numpad2,
            K::Numpad3,
            K::Numpad4,
            K::Numpad5,
            K::Numpad6,
            K::Numpad7,
            K::Numpad8,
            K::Numpad9,
        ]
        .get(n)
        .copied();
    }
    Some(match key {
        "SPACE" => K::Space,
        "APOSTROPHE" => K::Quote,
        "COMMA" => K::Comma,
        "MINUS" => K::Minus,
        "PERIOD" => K::Period,
        "SLASH" => K::Slash,
        "SEMICOLON" => K::Semicolon,
        "EQUAL" => K::Equal,
        "LEFT_BRACKET" => K::BracketLeft,
        "BACKSLASH" => K::Backslash,
        "RIGHT_BRACKET" => K::BracketRight,
        "GRAVE_ACCENT" => K::Backquote,
        "WORLD_1" | "WORLD_2" => K::IntlBackslash,
        "ESCAPE" => K::Escape,
        "ENTER" => K::Enter,
        "TAB" => K::Tab,
        "BACKSPACE" => K::Backspace,
        "INSERT" => K::Insert,
        "DELETE" => K::Delete,
        "RIGHT" => K::ArrowRight,
        "LEFT" => K::ArrowLeft,
        "DOWN" => K::ArrowDown,
        "UP" => K::ArrowUp,
        "PAGE_UP" => K::PageUp,
        "PAGE_DOWN" => K::PageDown,
        "HOME" => K::Home,
        "END" => K::End,
        "CAPS_LOCK" => K::CapsLock,
        "SCROLL_LOCK" => K::ScrollLock,
        "NUM_LOCK" => K::NumLock,
        "PRINT_SCREEN" => K::PrintScreen,
        "PAUSE" => K::Pause,
        "KP_DECIMAL" => K::NumpadDecimal,
        "KP_DIVIDE" => K::NumpadDivide,
        "KP_MULTIPLY" => K::NumpadMultiply,
        "KP_SUBTRACT" => K::NumpadSubtract,
        "KP_ADD" => K::NumpadAdd,
        "KP_ENTER" => K::NumpadEnter,
        "KP_EQUAL" => K::NumpadEqual,
        "LEFT_SHIFT" => K::ShiftLeft,
        "LEFT_CONTROL" => K::ControlLeft,
        "LEFT_ALT" => K::AltLeft,
        "LEFT_SUPER" => K::SuperLeft,
        "RIGHT_SHIFT" => K::ShiftRight,
        "RIGHT_CONTROL" => K::ControlRight,
        "RIGHT_ALT" => K::AltRight,
        "RIGHT_SUPER" => K::SuperRight,
        "MENU" => K::ContextMenu,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glfw_names_map_to_keys() {
        assert_eq!(glfw_key("GLFW_KEY_E"), Some(KeyCode::KeyE));
        assert_eq!(glfw_key("GLFW_KEY_7"), Some(KeyCode::Digit7));
        assert_eq!(glfw_key("GLFW_KEY_F3"), Some(KeyCode::F3));
        assert_eq!(glfw_key("GLFW_KEY_F25"), Some(KeyCode::F25));
        assert_eq!(glfw_key("GLFW_KEY_F26"), None);
        assert_eq!(glfw_key("GLFW_KEY_KP_5"), Some(KeyCode::Numpad5));
        assert_eq!(
            glfw_key("GLFW_KEY_LEFT_CONTROL"),
            Some(KeyCode::ControlLeft)
        );
        assert_eq!(glfw_key("GLFW_KEY_UNKNOWN"), None);
        assert_eq!(
            mouse_button("GLFW_MOUSE_BUTTON_RIGHT"),
            Some(MouseButton::Right)
        );
        assert_eq!(pad_button(96), Some(PadButton::South));
    }
}

/// The app's game is Horizon's splitscreen around the first player's: the
/// phone has one player, so the overlay reaches that game through it.
impl<'a> std::ops::Deref for super::split::Split<'a> {
    type Target = super::Game<'a>;
    fn deref(&self) -> &Self::Target {
        &self.host
    }
}
impl std::ops::DerefMut for super::split::Split<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.host
    }
}
