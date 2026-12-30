//! The app's folders, and the game's resources: Tachyon's APK carries them
//! ready made (`resources.zip`, prepared from Minecraft 26.3 by the build), so
//! the first start only unpacks them. No Java runs on the phone.
use crate::tachyon::brand;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use winit::platform::android::activity::AndroidApp;

/// The app's folders.
#[derive(Clone, Debug)]
pub struct Paths {
    /// The launcher's own data: the player's name.
    pub data: PathBuf,
    /// Where the resources are unpacked (`horizon-client/26.3` inside).
    pub root: PathBuf,
    /// The game's folder: worlds, options, logs. In the app's internal
    /// storage: the external one may not hold the worlds' session locks.
    pub home: PathBuf,
    /// A folder a computer reaches over USB: control layouts in and out.
    pub shared: PathBuf,
    pub cache: PathBuf,
    /// The content mods Tachyon carries built in (`content.zip`, from
    /// `tachyon/content`): apart from the resources, so a new mod doesn't
    /// unpack Minecraft's again.
    pub content: PathBuf,
}

impl Paths {
    pub fn new(app: &AndroidApp) -> Self {
        let internal = app
            .internal_data_path()
            .unwrap_or_else(|| PathBuf::from("/data/local/tmp/tachyon"));
        let shared = app
            .external_data_path()
            .filter(|p| fs::create_dir_all(p).is_ok())
            .unwrap_or_else(|| internal.join("shared"));
        Self {
            data: internal.join("launcher"),
            root: internal.join("resources"),
            home: internal.join("game"),
            shared,
            cache: internal.join("cache"),
            content: internal.join(brand::CONTENT),
        }
    }
    pub fn resources(&self) -> PathBuf {
        self.root
            .join("horizon-client")
            .join(horizon_core::VANILLA_VERSION)
    }
    /// The unpacked resources' id, written once they are all there.
    fn stamp(&self) -> PathBuf {
        self.root.join(".unpacked")
    }
    pub fn prepared(&self) -> bool {
        self.resources().join("horizon-resources.json").is_file() && self.stamp().is_file()
    }
}

/// A step on its own thread: the last line it logged, how far it is, and how it ended.
#[derive(Clone, Default)]
pub struct Progress {
    pub line: String,
    pub fraction: Option<f32>,
    pub done: Option<Result<(), String>>,
}

pub struct Task {
    pub what: &'static str,
    state: Arc<Mutex<Progress>>,
}

/// What a task's work reports through.
pub struct Report<'a> {
    state: &'a Mutex<Progress>,
}

impl Report<'_> {
    pub fn line(&self, line: String) {
        log::info!("Tachyon launcher: {line}");
        let mut state = self.state.lock().unwrap();
        state.line = line;
        state.fraction = None;
    }
    pub fn fraction(&self, fraction: f32) {
        self.state.lock().unwrap().fraction = Some(fraction);
    }
}

impl Task {
    pub fn spawn(
        what: &'static str,
        work: impl FnOnce(&Report) -> Result<(), String> + Send + 'static,
    ) -> Self {
        let state = Arc::new(Mutex::new(Progress::default()));
        let thread_state = state.clone();
        std::thread::spawn(move || {
            let report = Report {
                state: &thread_state,
            };
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&report)))
                .unwrap_or_else(|_| Err("The launcher's worker stopped unexpectedly".into()));
            if let Err(e) = &result {
                log::warn!("Tachyon launcher: {what} failed: {e}");
            }
            thread_state.lock().unwrap().done = Some(result);
        });
        Self { what, state }
    }
    pub fn progress(&self) -> Progress {
        self.state.lock().unwrap().clone()
    }
}

/// A small text asset of the APK.
fn asset_text(app: &AndroidApp, name: &str) -> Option<String> {
    let file = std::ffi::CString::new(name).ok()?;
    let mut asset = app.asset_manager().open(&file)?;
    let mut text = String::new();
    std::io::Read::read_to_string(&mut asset, &mut text).ok()?;
    Some(text.trim().to_owned())
}

/// Whether the resources the APK carries are unpacked already (the same id),
/// and its built-in content.
pub fn up_to_date(app: &AndroidApp, paths: &Paths) -> bool {
    paths.prepared()
        && unpacked(app, "resources", &paths.root)
        && unpacked(app, "content", &paths.content)
}

/// Whether `<name>.zip` is unpacked in `dir` already: its `.unpacked` holds
/// `<name>.id`. An APK without that asset has nothing to unpack.
fn unpacked(app: &AndroidApp, name: &str, dir: &Path) -> bool {
    asset_text(app, &format!("{name}.id"))
        .is_none_or(|id| fs::read_to_string(dir.join(".unpacked")).is_ok_and(|s| s.trim() == id))
}

/// Unpacks `resources.zip` from the APK into the resources folder, and
/// `content.zip` into the content folder, unless the same ones are there
/// already. A new APK with others replaces them; the worlds and settings
/// live elsewhere and stay.
pub fn install(app: &AndroidApp, paths: &Paths, report: &Report) -> Result<(), String> {
    if !(paths.prepared() && unpacked(app, "resources", &paths.root)) {
        report.line("Unpacking Minecraft's resources (the first start only)".into());
        unpack(app, "resources", &paths.root, report)?;
    }
    if !unpacked(app, "content", &paths.content) {
        report.line("Unpacking Tachyon's mods".into());
        unpack(app, "content", &paths.content, report)?;
        report.line("Refreshing Create assets".into());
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
    }
    // The dedicated emulator test exercises the same hash-pinned import as
    // the launcher's Mods page. The ARM64 build never downloads on launch.
    #[cfg(target_arch = "x86_64")]
    if super::quantum_smoke() {
        use crate::tachyon::fetch;
        let cache = paths.root.join("cache");
        if let Err(error) = fetch::get(&fetch::AERONAUTICS, &paths.home, &cache, &|line| {
            report.line(line);
        }) {
            log::error!("Tachyon emulator test: mod import failed: {error}");
            return Err(error);
        }
        for id in ["create", "simulated", "aeronautics", "offroad"] {
            let file = paths
                .home
                .join(horizon_client::mod_list::DIR)
                .join(id)
                .join("horizon-mod.toml");
            if !file.is_file() {
                return Err(format!("Missing emulator fixture {id}"));
            }
        }
    }
    report.line("Ready".into());
    Ok(())
}

/// Unpacks the APK's `<name>.zip` into `dir` (replaced whole), and stamps it
/// with `<name>.id`.
fn unpack(app: &AndroidApp, name: &str, dir: &Path, report: &Report) -> Result<(), String> {
    let id = asset_text(app, &format!("{name}.id")).ok_or(format!(
        "This build of Tachyon carries no {name} ({name}.id is missing)"
    ))?;
    let partial = dir.with_extension("partial");
    let _ = fs::remove_dir_all(&partial);
    fs::create_dir_all(&partial).map_err(|e| e.to_string())?;
    let file = std::ffi::CString::new(format!("{name}.zip")).map_err(|e| e.to_string())?;
    let asset = app
        .asset_manager()
        .open(&file)
        .ok_or(format!("This build of Tachyon carries no {name}.zip"))?;
    let mut zip = zip::ZipArchive::new(asset).map_err(|e| format!("{name}.zip: {e}"))?;
    let count = zip.len();
    for i in 0..count {
        let mut entry = zip.by_index(i).map_err(|e| format!("{name}.zip: {e}"))?;
        let Some(relative) = entry.enclosed_name() else {
            continue;
        };
        let out = partial.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut file = fs::File::create(&out).map_err(|e| format!("{}: {e}", out.display()))?;
        std::io::copy(&mut entry, &mut file).map_err(|e| format!("{}: {e}", out.display()))?;
        if i % 64 == 0 {
            report.fraction(i as f32 / count as f32);
        }
    }
    report.fraction(1.0);
    let _ = fs::remove_dir_all(dir);
    fs::rename(&partial, dir).map_err(|e| e.to_string())?;
    fs::write(dir.join(".unpacked"), id).map_err(|e| e.to_string())
}

/// The player's name, kept by the launcher.
pub fn player_name(paths: &Paths) -> Option<String> {
    let name = fs::read_to_string(paths.data.join("name.txt")).ok()?;
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

pub fn set_player_name(paths: &Paths, name: &str) -> Result<(), String> {
    fs::create_dir_all(&paths.data).map_err(|e| e.to_string())?;
    fs::write(paths.data.join("name.txt"), name.trim()).map_err(|e| e.to_string())
}

/// A name vanilla accepts for an offline player: 3 to 16 of `A-Z a-z 0-9 _`.
pub fn valid_name(name: &str) -> bool {
    (3..=16).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The game's arguments for Play: the resources and the player's name.
pub fn game_args(paths: &Paths) -> Vec<String> {
    let mut args = vec![
        "--resources".to_owned(),
        paths.resources().display().to_string(),
    ];
    #[cfg(target_arch = "x86_64")]
    if super::quantum_smoke() {
        args.extend(["--game-dir".into(), paths.home.display().to_string()]);
    }
    if let Some(name) = player_name(paths) {
        args.push("--name".into());
        args.push(name);
    }
    args
}

/// Bytes free where the resources go, if the system says.
pub fn free_space(dir: &Path) -> Option<u64> {
    let dir = std::ffi::CString::new(dir.as_os_str().as_encoded_bytes()).ok()?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: a valid C string and a statvfs to fill.
    #[allow(unsafe_code)]
    let ok = unsafe { libc::statvfs(dir.as_ptr(), stat.as_mut_ptr()) } == 0;
    // SAFETY: statvfs filled it.
    #[allow(unsafe_code)]
    let stat = unsafe { stat.assume_init() };
    ok.then(|| stat.f_bavail as u64 * stat.f_frsize as u64)
}
