//! The app around the game: logcat, the activity's Java side, the folders,
//! and Tachyon's launcher that runs before the game in the same window.
mod controls;
pub mod install;
pub mod jni;
mod launcher;
mod logcat;
mod shell;

use crate::tachyon::brand;
use winit::event_loop::EventLoop;
use winit::platform::android::EventLoopBuilderExtAndroid;
use winit::platform::android::activity::AndroidApp;

/// This build of the app, as the build names it (`TACHYON_BUILD`).
pub const BUILD: &str = match option_env!("TACHYON_BUILD") {
    Some(build) => build,
    None => env!("CARGO_PKG_VERSION"),
};

/// Tachyon's lighter settings for a phone, applied once per version of them
/// (`tachyon-defaults` in the game folder): Horizon's Performance preset (8
/// chunks, fast clouds and leaves, fewer particles), 75% resolution and 4
/// worker threads for a phone's few big cores on a first start; since
/// version 3, VSync at most 60 FPS in a world and 30 in menus (battery
/// mode): a phone kept at 120 heats up and slows down after a while; since
/// version 4, no menu background blur: blurring the whole frame every frame
/// behind the pause menu lags a phone.
fn phone_defaults(home: &std::path::Path) {
    const VERSION: u32 = 4;
    let marker = home.join("tachyon-defaults");
    let had = std::fs::read_to_string(&marker).ok();
    let was: u32 = had
        .as_deref()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0);
    if was >= VERSION {
        return;
    }
    let options = home.join("options.txt");
    let mut settings = horizon_client::settings::Settings::load(&options);
    // An earlier version's choices stay; only what changed since it.
    if had.is_none() {
        horizon_client::graphics::apply_preset(
            horizon_client::graphics::Preset::Performance,
            &mut settings,
        );
        settings.horizon.resolution_scale = 75;
        settings.horizon.workers = 4;
    }
    if was < 3 {
        settings.max_fps = 60;
        settings.vsync = true;
        settings.horizon.battery = true;
    }
    settings.menu_blur = 0;
    settings.save(&options);
    let _ = std::fs::write(marker, VERSION.to_string());
    log::info!("Tachyon: phone defaults {VERSION} applied");
}

/// The last game's crash, written when it stopped with an error.
fn take_crash(paths: &install::Paths) -> Option<String> {
    let file = paths.data.join("last-crash.txt");
    let text = std::fs::read_to_string(&file).ok()?;
    let _ = std::fs::remove_file(file);
    Some(text)
}

#[cfg(target_arch = "x86_64")]
fn quantum_smoke() -> bool {
    option_env!("TACHYON_QUANTUM_SMOKE") == Some("1")
        && jni::platform("intent_extra", "tachyon.smoke_ui").is_some()
}

#[allow(unsafe_code)]
pub fn main(app: AndroidApp) {
    logcat::redirect();
    jni::set_activity(&app);
    let paths = install::Paths::new(&app);
    for dir in [&paths.data, &paths.home, &paths.cache] {
        let _ = std::fs::create_dir_all(dir);
    }
    // SAFETY: no other thread reads the environment yet (the logcat thread
    // only copies a pipe).
    unsafe { std::env::set_var("HORIZON_HOME", &paths.home) };
    // SAFETY: as above.
    unsafe { std::env::set_var("TMPDIR", &paths.cache) };
    // SAFETY: same startup boundary as HORIZON_HOME above. These paths live
    // in the new emulator's private app directory and disappear with the AVD.
    #[cfg(target_arch = "x86_64")]
    if quantum_smoke() {
        unsafe {
            for key in [
                "HORIZON_LAUNCHER_HOME",
                "HORIZON_LAUNCHER_TRASH",
                "HORIZON_LAUNCHER_CLIPBOARD",
                "HORIZON_LAUNCHER_DESKTOP",
                "XDG_DATA_HOME",
                "XDG_CONFIG_HOME",
            ] {
                std::env::set_var(key, paths.cache.join(key));
            }
            std::env::set_var("HORIZON_LAUNCHER_NO_SELF_UPDATE", "1");
            std::env::set_var("HORIZON_NO_AUDIO", "1");
        }
    }
    // The GPU timer costs a phone frame bandwidth: only for the graph overlay.
    let graphics = horizon_client::graphics::Graphics::load(&paths.home);
    if graphics.overlay == horizon_client::graphics::Overlay::Graph {
        // SAFETY: as above.
        unsafe { std::env::set_var("TACHYON_GPU_TIMER", "1") };
    }
    // Tachyon is not Horizon: no "playing now" ping to Horizon's servers.
    // SAFETY: as above.
    unsafe { std::env::set_var("HORIZON_NO_HEARTBEAT", "1") };
    let _ = std::env::set_current_dir(&paths.home);
    horizon_client::telemetry::mark_start();
    horizon_client::logging::init(&paths.home, "Render thread");
    horizon_client::crash::install(paths.home.clone(), "client");
    jni::install_clipboard();
    jni::install_game();
    horizon_client::spans::startup::init(std::time::Instant::now());
    horizon_client::entry::install_hooks();
    horizon_client::brand::set(brand::NAME);
    horizon_client::brand::set_content(paths.content.clone());
    phone_defaults(&paths.home);
    crate::tachyon::mods::settle(&paths.home);
    crate::tachyon::create_port::refresh(
        &paths
            .home
            .join(horizon_client::mod_list::DIR)
            .join("create"),
        Some(
            &paths
                .root
                .join("cache")
                .join(crate::tachyon::fetch::CREATE.file),
        ),
    );
    crate::tachyon::aeronautics_port::refresh_all(
        &paths.home,
        Some(
            &paths
                .root
                .join("cache")
                .join(crate::tachyon::fetch::AERONAUTICS.file),
        ),
    );
    log::info!(
        "{} {BUILD} on {}",
        brand::NAME,
        jni::platform("model", "").unwrap_or_default()
    );
    let crash = take_crash(&paths);
    let event_loop = match EventLoop::builder().with_android_app(app.clone()).build() {
        Ok(event_loop) => event_loop,
        Err(e) => {
            log::error!("Tachyon: no event loop: {e}");
            return;
        }
    };
    jni::set_wake(event_loop.create_proxy());
    let data = paths.data.clone();
    let home = paths.home.clone();
    let mut shell = shell::Shell::new(launcher::Launcher::new(app, paths, crash));
    if let Err(e) = event_loop.run_app(&mut shell) {
        log::error!("Tachyon: the event loop stopped: {e}");
    }
    if let Some(error) = shell.error.take() {
        log::error!("Horizon: {error}");
        horizon_client::crash::report_error(&home, "client", &*error);
        let _ = std::fs::write(data.join("last-crash.txt"), error.to_string());
    }
    horizon_client::logging::flush();
    // A finished activity's process may host the next one, which needs a new
    // event loop: winit makes only one per process. `_exit` skips the C++
    // exit handlers, which the activity's UI threads still running crash in.
    // SAFETY: the game saved and the log is flushed; nothing is left to run.
    unsafe { libc::_exit(0) }
}
