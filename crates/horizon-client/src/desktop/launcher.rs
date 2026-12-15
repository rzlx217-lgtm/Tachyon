//! Tachyon's Aether & Gears desktop launcher. The game runs as a child
//! process in the selected installation's folder.
use super::store::{self, Account, Installation, Store};
use super::{ERROR_FILE, GAME, Paths};
use crate::tachyon::brand::{self, BRASS, Language, P, SPECULAR};
use crate::tachyon::draw::{self, Face, Image, Rect, Renderer, hex};
use crate::tachyon::flight::Flight;
use crate::tachyon::ui::{Pointer, Ui};
use crate::tachyon::{fetch, import};
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{CursorIcon, Window, WindowId};

const ACTIVE_BG: u32 = 0x163c48;
const PAGES: [Page; 5] = [
    Page::Play,
    Page::Installations,
    Page::Notes,
    Page::Settings,
    Page::Accounts,
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Play,
    Installations,
    Accounts,
    Notes,
    Settings,
}

impl Page {
    fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Play => lang.text("Home", "Beranda"),
            Self::Installations => lang.text("Installations", "Instalasi"),
            Self::Accounts => lang.text("Accounts", "Akun"),
            Self::Notes => lang.text("Patch notes", "Catatan rilis"),
            Self::Settings => lang.text("Settings", "Pengaturan"),
        }
    }
}

fn indonesian_options(options: &str) -> bool {
    options.lines().any(|line| line.trim() == "lang:id_id")
}

/// Keep the wordmark in the dark part of the panorama. The selector and
/// its popover share one anchor even when Windows changes the DPI.
struct Home {
    title: Rect,
    version: Rect,
    play: Rect,
    selector: Rect,
}

impl Home {
    fn new(screen: Rect) -> Self {
        let cx = screen.w * 0.26;
        let w = (screen.w * 0.36).min(screen.h * 0.68).min(510.0);
        let gap = (screen.h * 0.03).clamp(13.0, 26.0);
        let controls = (w * 0.83).clamp(240.0, 376.0);
        let x = cx - controls / 2.0;
        let h = w / 3.1;
        let y = (screen.h - h - 2.0 * gap - 136.0) * 0.49;
        let title = Rect::new(cx - w / 2.0, y, w, h);
        let version = Rect::new(x, title.bottom() + gap, controls, 22.0);
        let play = Rect::new(x, version.bottom() + gap, controls, 56.0);
        let selector = Rect::new(x, play.bottom() + 16.0, controls, 42.0);
        Self {
            title,
            version,
            play,
            selector,
        }
    }

    fn popover(&self, screen: Rect, installations: usize) -> (Rect, Vec<Rect>) {
        let anchor = self.selector;
        let above = anchor.y - 82.0;
        let below = screen.bottom() - anchor.bottom() - 26.0;
        let capacity = ((above.max(below) - 12.0) / 52.0).floor().clamp(2.0, 6.0) as usize;
        let n = (installations + 1).min(capacity);
        let h = n as f32 * 52.0 + 12.0;
        let y = if below >= h {
            anchor.bottom() + 8.0
        } else {
            anchor.y - h - 8.0
        };
        let frame = Rect::new(anchor.x, y, anchor.w, h);
        let items = (0..n)
            .map(|i| {
                Rect::new(
                    frame.x + 8.0,
                    y + 8.0 + i as f32 * 52.0,
                    frame.w - 16.0,
                    48.0,
                )
            })
            .collect();
        (frame, items)
    }
}

/// The last row always manages installations. Keep the cursor in view when
/// there are more profiles than fit on screen.
fn menu_start(cursor: usize, count: usize, visible: usize) -> usize {
    cursor
        .saturating_sub(visible / 2)
        .min(count.saturating_sub(visible))
}

/// What changed in Tachyon, newest first. The newest entry is localised
/// alongside the navigation. Earlier releases keep their original text.
const NOTES: &[(&str, &str, &[&str])] = &[
    (
        "Horizon 26.3 & Cherenkov UI",
        "November 15, 2026",
        &[
            "Synced Tachyon with Horizon 26.3 rendering, shader 0.2, and native engine hooks.",
            "Redesigned the desktop launcher in a Deep Space & Cherenkov Cyan 3-pane workspace with atmospheric showcase.",
            "Added Fluid Valve, Smart Fluid Pipe, Hose Pulley, Item Vault, Redstone Link, and brass diodes to the Create 6.0.10 port.",
        ],
    ),
    (
        "Create, Kinetica & Chronicles",
        "November 8, 2026",
        &[
            "Kinetic rotation network, mechanical arms, deployers, saws, and belts in Rust.",
            "Chronicles quest progression, Orbital Laser integration, and Modrinth drop-in asset importing for Create mods.",
            "Each installation isolates its worlds, options, resource packs, and ported mods inside its own folder.",
        ],
    ),
    (
        "Mobile & Touch Profiles",
        "October 29, 2026",
        &[
            "Java Edition 26.3 running natively on Windows & Android with Zalith touch profiles.",
            "Tachyon loading overlay and reduced tile-GPU defaults on phones up to 120 FPS.",
        ],
    ),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Account,
    Name,
    Dir,
    Width,
    Height,
}

/// The fields of the installation form, in Tab's order.
const FORM: [Field; 4] = [Field::Name, Field::Dir, Field::Width, Field::Height];

/// The installation being edited (`index`), or a new one.
#[derive(Default)]
struct Edit {
    index: Option<usize>,
    name: String,
    dir: String,
    width: String,
    height: String,
}

impl Edit {
    fn of(index: usize, i: &Installation) -> Self {
        let size = |n: u32| if n > 0 { n.to_string() } else { String::new() };
        Self {
            index: Some(index),
            name: i.name.clone(),
            dir: i.dir.clone(),
            width: size(i.width),
            height: size(i.height),
        }
    }
}

/// The game, started by Play.
struct Running {
    child: Child,
    started: Instant,
    home: PathBuf,
}

/// Pictures of every page, for CI (`TACHYON_SNAPSHOTS`, a folder): the
/// launcher shows each in turn with made-up accounts, saves it and quits.
struct Snapshots {
    dir: PathBuf,
    step: usize,
    frames: u32,
    started: Instant,
}

const SHOTS: [&str; 8] = [
    "1-play",
    "2-play-menu",
    "3-installations",
    "4-edit",
    "5-accounts",
    "6-notes",
    "7-settings",
    "8-drop",
];

/// What can be imported.
fn kinds(lang: Language) -> &'static str {
    lang.text(
        "Worlds or resource packs (.zip), Horizon mods (.hmod), or Java mods (.jar).",
        "Dunia atau paket sumber daya (.zip), mod Horizon (.hmod), atau mod Java (.jar).",
    )
}

/// Frames a page is shown before its picture, for the window to settle.
const SHOT_FRAMES: u32 = 30;

/// A file dropped on the window, being installed into an installation.
struct Importing {
    line: Arc<std::sync::Mutex<String>>,
    work: std::thread::JoinHandle<Result<import::Imported, String>>,
}

/// A message over the page: an error stays until dismissed.
struct Note {
    text: String,
    error: bool,
    at: Instant,
}

pub struct Launcher {
    paths: Paths,
    store: Store,
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    pointer: Pointer,
    wheel: f32,
    modifiers: ModifiersState,
    page: Page,
    history: Vec<Page>,
    history_pos: usize,
    scroll: f32,
    focus: Option<Field>,
    account_input: String,
    edit: Option<Edit>,
    /// Keyboard cursor. The final entry manages installations.
    menu: Option<usize>,
    note: Option<Note>,
    started: Instant,
    flight: Flight,
    language: Language,
    faces: HashMap<&'static str, Option<Image>>,
    game: Option<Running>,
    occluded: bool,
    cursor: CursorIcon,
    wanted_cursor: CursorIcon,
    snapshots: Option<Snapshots>,
    done: bool,
    dropping: bool,
    importing: Option<Importing>,
    fetch_ask: Option<usize>,
}

fn inset_uv(w: u32, h: u32) -> [f32; 4] {
    let ex = 0.5 / w.max(1) as f32;
    let ey = 0.5 / h.max(1) as f32;
    [ex, ey, 1.0 - ex, 1.0 - ey]
}

fn inset(size: u32) -> [f32; 4] {
    inset_uv(size, size)
}

/// A skin's face (the head's front with the hat over it), its 8 pixels
/// grown to 64 so they stay sharp.
fn skin_face(root: &Path, skin: &str) -> Option<Vec<u8>> {
    let file = root
        .join("assets/minecraft/textures")
        .join(format!("{skin}.png"));
    let (rgba, w, h) = draw::decode_png(&std::fs::read(file).ok()?)?;
    if w < 64 || h < 16 {
        return None;
    }
    let px = |x: u32, y: u32| {
        let i = ((y * w + x) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    };
    let mut face = Vec::with_capacity(8 * 8 * 4);
    for y in 0..8 {
        for x in 0..8 {
            let (base, hat) = (px(8 + x, 8 + y), px(40 + x, 8 + y));
            let a = u32::from(hat[3]);
            let over =
                |i: usize| ((u32::from(hat[i]) * a + u32::from(base[i]) * (255 - a)) / 255) as u8;
            face.extend([over(0), over(1), over(2), 255]);
        }
    }
    Some(draw::resize_nearest(&face, 8, 8, 64, 64))
}

impl Launcher {
    fn language(store: &Store, paths: &Paths) -> Language {
        let home = store.installations[store.selected_index()].folder(&paths.data);
        Language(
            std::fs::read_to_string(home.join("options.txt"))
                .is_ok_and(|text| indonesian_options(&text)),
        )
    }

    pub fn new(paths: Paths) -> Self {
        let snapshots = std::env::var_os("TACHYON_SNAPSHOTS").map(|dir| Snapshots {
            dir: PathBuf::from(dir),
            step: 0,
            frames: 0,
            started: Instant::now(),
        });
        let store = if snapshots.is_some() {
            Self::made_up_store()
        } else {
            Store::load(&paths.data)
        };
        let first = store.accounts.is_empty();
        let start_page = if first { Page::Accounts } else { Page::Play };
        Self {
            language: Self::language(&store, &paths),
            paths,
            store,
            window: None,
            renderer: None,
            pointer: Pointer::default(),
            wheel: 0.0,
            modifiers: ModifiersState::default(),
            page: start_page,
            history: vec![start_page],
            history_pos: 0,
            scroll: 0.0,
            focus: first.then_some(Field::Account),
            account_input: String::new(),
            edit: None,
            menu: None,
            note: None,
            started: Instant::now(),
            flight: Flight::default(),
            faces: HashMap::new(),
            game: None,
            occluded: false,
            cursor: CursorIcon::Default,
            wanted_cursor: CursorIcon::Default,
            snapshots,
            done: false,
            dropping: false,
            importing: None,
            fetch_ask: None,
        }
    }

    /// Installs a file dropped on the window into the selected installation.
    fn import(&mut self, file: PathBuf) {
        if self.importing.is_some() {
            self.note(
                "Wait for the current import to finish, then drop the file again.",
                true,
            );
            return;
        }
        let installation = self.store.installations[self.store.selected_index()].clone();
        let home = installation.folder(&self.paths.data);
        let name = file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        log::info!(
            "Tachyon launcher: importing {} into {}",
            file.display(),
            home.display()
        );
        let line = Arc::new(std::sync::Mutex::new(format!(
            "Importing {name} into {}",
            installation.name
        )));
        let said = line.clone();
        let work = std::thread::spawn(move || {
            let _ = std::fs::create_dir_all(&home);
            import::import(&file, &name, &home, &|l| *said.lock().unwrap() = l)
        });
        self.importing = Some(Importing { line, work });
    }

    /// Gets Create from Modrinth into the selected installation (the player
    /// said yes), off the window's thread, as an import.
    fn get_fetch(&mut self, f: fetch::Fetch) {
        if self.importing.is_some() {
            self.note("Wait for the current import to finish.", true);
            return;
        }
        let installation = self.store.installations[self.store.selected_index()].clone();
        let home = installation.folder(&self.paths.data);
        let cache = self.paths.data.join("cache");
        log::info!(
            "Tachyon launcher: getting {} into {}",
            f.name,
            home.display()
        );
        let line = Arc::new(std::sync::Mutex::new(format!(
            "Getting {} for {}",
            f.name, installation.name
        )));
        let said = line.clone();
        let work = std::thread::spawn(move || {
            let _ = std::fs::create_dir_all(&home);
            fetch::get(&f, &home, &cache, &|l| *said.lock().unwrap() = l)
        });
        self.importing = Some(Importing { line, work });
    }

    /// Notices an import ending, and says how it went.
    fn watch_import(&mut self) {
        let Some(importing) = &self.importing else {
            return;
        };
        if !importing.work.is_finished() {
            let line = importing.line.lock().unwrap().clone();
            self.note = Some(Note {
                text: format!("{line}..."),
                error: false,
                at: Instant::now(),
            });
            return;
        }
        let Some(importing) = self.importing.take() else {
            return;
        };
        match importing.work.join() {
            Ok(Ok(imported)) => {
                log::info!("Tachyon launcher: imported {}", imported.name);
                self.note(imported.note, false);
            }
            Ok(Err(e)) => self.note(e, true),
            Err(_) => self.note("The import stopped with an error.", true),
        }
    }

    /// Accounts and installations for the snapshots (never saved).
    fn made_up_store() -> Store {
        let mut store = Store::default();
        store.add_account("Alex_77");
        store.add_account("Steve");
        store.installations[0].last_played = store::now() - 2 * 86400;
        store.installations.push(Installation {
            id: "installation-1".into(),
            name: "Creative builds".into(),
            width: 1600,
            height: 900,
            ..Installation::default()
        });
        store
    }

    /// The launcher as the snapshot `step` shows it.
    fn snapshot_step(&mut self, step: usize) {
        self.menu = None;
        self.note = None;
        self.edit = None;
        self.focus = None;
        self.dropping = false;
        match step {
            0 => self.set_page(Page::Play),
            1 => {
                self.set_page(Page::Play);
                self.menu = Some(self.store.selected_index());
            }
            2 => self.set_page(Page::Installations),
            3 => {
                self.set_page(Page::Installations);
                self.edit = self.store.installations.get(1).map(|i| Edit::of(1, i));
                self.focus = Some(Field::Name);
            }
            4 => {
                self.set_page(Page::Accounts);
                self.account_input = "Notch".into();
                self.focus = Some(Field::Account);
                self.note(
                    self.language
                        .text("Playing as Steve.", "Bermain sebagai Steve."),
                    false,
                );
            }
            5 => self.set_page(Page::Notes),
            6 => self.set_page(Page::Settings),
            _ => {
                self.set_page(Page::Installations);
                self.dropping = true;
            }
        }
    }

    /// Steps the snapshots on by a frame; asks `renderer` for the picture
    /// when a page has settled.
    fn snapshot_frame(&mut self, renderer: &mut Renderer) {
        let Some(shots) = &mut self.snapshots else {
            return;
        };
        if shots.started.elapsed() > Duration::from_secs(120) {
            log::warn!("Tachyon launcher: snapshots took too long");
            self.done = true;
            return;
        }
        shots.frames += 1;
        let (step, frames) = (shots.step, shots.frames);
        if frames > SHOT_FRAMES {
            shots.step += 1;
            shots.frames = 0;
            if shots.step == SHOTS.len() {
                log::info!("Tachyon launcher: snapshots taken");
                self.done = true;
            }
            return;
        }
        if frames == SHOT_FRAMES {
            let _ = std::fs::create_dir_all(&shots.dir);
            let path = shots.dir.join(format!("{}.png", SHOTS[step]));
            if !renderer.capture(path) {
                log::warn!("Tachyon launcher: this window's frames cannot be copied");
                self.done = true;
            }
        }
        if frames == 1 {
            self.snapshot_step(step);
        }
    }

    fn note(&mut self, text: impl Into<String>, error: bool) {
        let text = text.into();
        if error {
            log::warn!("Tachyon launcher: {text}");
        }
        self.note = Some(Note {
            text,
            error,
            at: Instant::now(),
        });
    }

    fn save(&mut self) {
        if self.snapshots.is_some() {
            return;
        }
        if let Err(e) = self.store.save(&self.paths.data) {
            self.note(
                format!("The launcher's settings could not be saved: {e}"),
                true,
            );
        }
    }

    fn set_page(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.scroll = 0.0;
            self.edit = None;
            self.focus = None;
            self.menu = None;
            self.history.truncate(self.history_pos + 1);
            self.history.push(page);
            self.history_pos = self.history.len() - 1;
        }
    }

    fn go_history(&mut self, delta: isize) {
        let next = self.history_pos as isize + delta;
        if next >= 0 && (next as usize) < self.history.len() {
            self.history_pos = next as usize;
            self.page = self.history[self.history_pos];
            self.scroll = 0.0;
            self.edit = None;
            self.focus = None;
            self.menu = None;
        }
    }

    /// The faces of the accounts' skins not in the atlas yet.
    fn load_faces(&mut self, renderer: &mut Renderer) {
        let Some(root) = self.paths.resources.clone() else {
            return;
        };
        for account in &self.store.accounts {
            let skin = horizon_client::tab_list::default_skin(account.uuid());
            if !self.faces.contains_key(skin) {
                let face = skin_face(&root, skin).and_then(|rgba| renderer.image(&rgba, 64, 64));
                self.faces.insert(skin, face);
            }
        }
    }

    fn face(&self, account: &Account) -> Option<Image> {
        let skin = horizon_client::tab_list::default_skin(account.uuid());
        self.faces.get(skin).copied().flatten()
    }

    fn play(&mut self, index: usize) {
        self.menu = None;
        if self.game.is_some() || self.importing.is_some() {
            return;
        }
        let Some(account) = self.store.account().cloned() else {
            self.set_page(Page::Accounts);
            self.focus = Some(Field::Account);
            self.note(
                self.language.text(
                    "Add an offline account first. All you need is a name.",
                    "Tambahkan akun offline dulu. Cukup masukkan nama pemain.",
                ),
                false,
            );
            return;
        };
        let Some(resources) = self.paths.resources.clone() else {
            self.note(
                "Minecraft's resources are missing: keep the resources folder next to Tachyon.exe.",
                true,
            );
            return;
        };
        let Some(installation) = self.store.installations.get(index).cloned() else {
            return;
        };
        let home = installation.folder(&self.paths.data);
        if let Err(e) = std::fs::create_dir_all(&home) {
            self.note(format!("{} could not be made: {e}", home.display()), true);
            return;
        }
        let mut args: Vec<OsString> = vec![
            "--resources".into(),
            resources.into(),
            "--name".into(),
            account.name.clone().into(),
        ];
        if installation.width > 0 {
            args.extend(["--width".into(), installation.width.to_string().into()]);
        }
        if installation.height > 0 {
            args.extend(["--height".into(), installation.height.to_string().into()]);
        }
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(e) => {
                self.note(format!("The game could not start: {e}"), true);
                return;
            }
        };
        log::info!(
            "Tachyon launcher: playing {} as {} in {}",
            installation.name,
            account.name,
            home.display()
        );
        let mut command = Command::new(exe);
        if self.store.still {
            command.env("TACHYON_STILL", "1");
        }
        let spawned = command
            .args(&args)
            .current_dir(&home)
            .env(GAME, "1")
            .env("HORIZON_HOME", &home)
            // Tachyon is not Horizon: no "playing now" ping to Horizon's servers,
            // and no "Playing Horizon" (Horizon's Discord application) on Discord.
            .env("HORIZON_NO_HEARTBEAT", "1")
            .env("HORIZON_NO_DISCORD", "1")
            .stdin(Stdio::null())
            .spawn();
        match spawned {
            Ok(child) => {
                self.game = Some(Running {
                    child,
                    started: Instant::now(),
                    home,
                });
                self.store.selected = installation.id.clone();
                self.language = Self::language(&self.store, &self.paths);
                if let Some(i) = self.store.installations.get_mut(index) {
                    i.last_played = store::now();
                }
                self.save();
                self.note = None;
                if !self.store.keep_open
                    && let Some(w) = &self.window
                {
                    w.set_visible(false);
                }
            }
            Err(e) => self.note(format!("The game could not start: {e}"), true),
        }
    }

    fn stop_game(&mut self) {
        if let Some(running) = &mut self.game {
            let _ = running.child.kill();
        }
    }

    /// Notices the game stopping: the launcher comes back, with why if it failed.
    fn watch_game(&mut self) {
        let Some(running) = &mut self.game else {
            return;
        };
        let status = match running.child.try_wait() {
            Ok(Some(status)) => status,
            Ok(None) => return,
            Err(e) => {
                log::warn!("Tachyon launcher: the game's state is unknown: {e}");
                return;
            }
        };
        let Some(running) = self.game.take() else {
            return;
        };
        log::info!(
            "Tachyon launcher: the game stopped ({status}) after {} s",
            running.started.elapsed().as_secs()
        );
        if !status.success() {
            let why = std::fs::read_to_string(running.home.join(ERROR_FILE))
                .ok()
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty());
            let text = match why {
                Some(why) => format!("The game stopped: {why}"),
                None => format!(
                    "The game stopped unexpectedly ({status}). Its log is in {}.",
                    running.home.join("logs").display()
                ),
            };
            self.note(text, true);
        }
        self.language = Self::language(&self.store, &self.paths);
        if let Some(w) = &self.window {
            w.set_visible(true);
            w.focus_window();
            w.request_redraw();
        }
    }

    fn add_account(&mut self) {
        let name = self.account_input.trim().to_owned();
        if !store::valid_name(&name) {
            self.note(
                self.language.text(
                    "A name is 3 to 16 letters, digits or _.",
                    "Gunakan 3–16 huruf, angka, atau garis bawah.",
                ),
                true,
            );
            return;
        }
        self.store.add_account(&name);
        self.account_input.clear();
        self.focus = None;
        self.save();
        let active = self.store.active.clone();
        self.note(
            format!(
                "{} {active}.",
                self.language.text("Playing as", "Bermain sebagai")
            ),
            false,
        );
    }

    fn save_edit(&mut self) {
        let Some(edit) = self.edit.take() else {
            return;
        };
        let size = |s: &str| {
            s.trim()
                .parse::<u32>()
                .ok()
                .filter(|n| (200..=16384).contains(n))
                .unwrap_or(0)
        };
        let mut installation = match edit.index.and_then(|i| self.store.installations.get(i)) {
            Some(i) => i.clone(),
            None => Installation {
                id: self.store.new_id(),
                ..Installation::default()
            },
        };
        let name = edit.name.trim();
        installation.name = if name.is_empty() {
            self.language
                .text("Unnamed installation", "Instalasi tanpa nama")
                .into()
        } else {
            name.into()
        };
        installation.dir = edit.dir.trim().to_owned();
        installation.width = size(&edit.width);
        installation.height = size(&edit.height);
        match edit.index {
            Some(i) if i < self.store.installations.len() => {
                self.store.installations[i] = installation
            }
            _ => self.store.installations.push(installation),
        }
        self.language = Self::language(&self.store, &self.paths);
        self.focus = None;
        self.save();
    }

    fn text(&self, field: Field) -> &str {
        match field {
            Field::Account => &self.account_input,
            _ => {
                let Some(edit) = &self.edit else {
                    return "";
                };
                match field {
                    Field::Name => &edit.name,
                    Field::Dir => &edit.dir,
                    Field::Width => &edit.width,
                    _ => &edit.height,
                }
            }
        }
    }

    fn text_mut(&mut self, field: Field) -> Option<&mut String> {
        match field {
            Field::Account => Some(&mut self.account_input),
            Field::Name => self.edit.as_mut().map(|e| &mut e.name),
            Field::Dir => self.edit.as_mut().map(|e| &mut e.dir),
            Field::Width => self.edit.as_mut().map(|e| &mut e.width),
            Field::Height => self.edit.as_mut().map(|e| &mut e.height),
        }
    }

    /// Typed or pasted text, as much of it as the field takes.
    fn insert(&mut self, field: Field, text: &str) {
        let (allowed, max): (fn(char) -> bool, usize) = match field {
            Field::Account => (|c| c.is_ascii_alphanumeric() || c == '_', 16),
            Field::Name => (|c| !c.is_control(), 32),
            Field::Dir => (|c| !c.is_control(), 260),
            Field::Width | Field::Height => (|c| c.is_ascii_digit(), 5),
        };
        let Some(target) = self.text_mut(field) else {
            return;
        };
        for c in text.chars().filter(|c| allowed(*c)) {
            if target.chars().count() >= max {
                break;
            }
            target.push(c);
        }
    }

    fn choose_installation(&mut self, index: usize) {
        self.menu = None;
        if let Some(installation) = self.store.installations.get(index) {
            self.store.selected = installation.id.clone();
            self.language = Self::language(&self.store, &self.paths);
            self.save();
        } else {
            self.set_page(Page::Installations);
        }
    }

    fn move_selection(&mut self, forward: bool) {
        let count = self.store.installations.len() + 1;
        self.menu = Some(match self.menu {
            None => self.store.selected_index(),
            Some(i) if forward => (i + 1) % count,
            Some(i) => (i + count - 1) % count,
        });
    }

    fn key(&mut self, event: &KeyEvent) {
        match &event.logical_key {
            Key::Named(key @ (NamedKey::ArrowLeft | NamedKey::ArrowRight))
                if self.modifiers.alt_key() =>
            {
                self.go_history(if *key == NamedKey::ArrowLeft { -1 } else { 1 });
                return;
            }
            Key::Named(key @ (NamedKey::ArrowDown | NamedKey::ArrowUp))
                if self.page == Page::Play =>
            {
                self.move_selection(*key == NamedKey::ArrowDown);
                return;
            }
            Key::Named(NamedKey::Escape) => {
                if self.menu.take().is_some() {
                    return;
                }
                if self.focus.is_some() {
                    self.focus = None;
                } else if self.edit.is_some() {
                    self.edit = None;
                } else if self.note.is_some() {
                    self.note = None;
                } else {
                    self.set_page(Page::Play);
                }
                return;
            }
            Key::Named(NamedKey::Enter) => {
                if event.repeat {
                    return;
                }
                if let Some(index) = self.menu {
                    self.choose_installation(index);
                    return;
                }
                match self.focus {
                    Some(Field::Account) => self.add_account(),
                    Some(_) => self.save_edit(),
                    None if self.page == Page::Play && self.game.is_none() => self.start_game(),
                    None => {}
                }
                return;
            }
            Key::Named(NamedKey::Tab) => {
                if self.menu.is_some() {
                    self.move_selection(!self.modifiers.shift_key());
                } else if self.edit.is_some() {
                    let n = FORM.len();
                    let at = self.focus.and_then(|f| FORM.iter().position(|o| *o == f));
                    let next = match at {
                        None => 0,
                        Some(i) if self.modifiers.shift_key() => (i + n - 1) % n,
                        Some(i) => (i + 1) % n,
                    };
                    self.focus = Some(FORM[next]);
                } else {
                    let i = PAGES.iter().position(|p| *p == self.page).unwrap_or(0);
                    let step = if self.modifiers.shift_key() {
                        PAGES.len() - 1
                    } else {
                        1
                    };
                    self.set_page(PAGES[(i + step) % PAGES.len()]);
                    if self.page == Page::Accounts {
                        self.focus = Some(Field::Account);
                    }
                }
                return;
            }
            Key::Named(NamedKey::Backspace) => {
                if let Some(field) = self.focus
                    && let Some(text) = self.text_mut(field)
                {
                    text.pop();
                }
                return;
            }
            _ => {}
        }
        let Some(field) = self.focus else {
            return;
        };
        let shortcut = (self.modifiers.control_key() && !self.modifiers.alt_key())
            || self.modifiers.super_key();
        if shortcut {
            let letter =
                horizon_client::clipboard::shortcut_letter(&event.logical_key, event.physical_key);
            if letter == Some('v') {
                use horizon_client::clipboard::Clipboard as _;
                let pasted = horizon_client::clipboard::SystemClipboard::default().get();
                self.insert(field, &pasted);
            }
            return;
        }
        if let Some(text) = &event.text {
            let text = text.to_string();
            self.insert(field, &text);
        }
    }

    fn draw(&mut self) {
        let Some(mut renderer) = self.renderer.take() else {
            return;
        };
        self.load_faces(&mut renderer);
        self.snapshot_frame(&mut renderer);
        let tap = self.pointer.tap.take();
        if tap.is_some() {
            self.focus = None;
        }
        let wheel = std::mem::take(&mut self.wheel);
        if self.menu.is_some() && wheel != 0.0 {
            self.move_selection(wheel < 0.0);
        } else {
            self.scroll = (self.scroll + wheel).min(0.0);
        }
        let pointer = Pointer {
            down: self.pointer.down,
            tap,
            hover: self.pointer.hover,
            ..Pointer::default()
        };
        self.wanted_cursor = CursorIcon::Default;
        let result = renderer.frame(hex(P.page, 1.0), |c| {
            let mut ui = Ui::new(c, &pointer);
            self.layout(&mut ui);
        });
        if let Err(e) = result {
            log::warn!("Tachyon launcher: frame failed: {e}");
        }
        self.renderer = Some(renderer);
        if self.wanted_cursor != self.cursor {
            self.cursor = self.wanted_cursor;
            if let Some(w) = &self.window {
                w.set_cursor(self.cursor);
            }
        }
    }

    // Widgets & crisp vector iconography.

    fn clickable(&mut self, ui: &mut Ui, r: Rect) -> (bool, bool) {
        let hover = ui.hovered(r);
        if hover {
            self.wanted_cursor = CursorIcon::Pointer;
        }
        (hover, ui.tapped(r))
    }

    fn button(&mut self, ui: &mut Ui, r: Rect, label: &str, primary: bool, enabled: bool) -> bool {
        let hover = enabled && ui.hovered(r);
        if hover {
            self.wanted_cursor = CursorIcon::Pointer;
        }
        let pressed = ui.pressed(r);
        let clicked = ui.button(r, label, primary, enabled);
        if hover && !pressed {
            ui.c.rect(r, 9.0f32.min(r.h / 2.0), hex(0xffffff, 0.06));
        }
        clicked
    }

    fn danger_button(&mut self, ui: &mut Ui, r: Rect, label: &str) -> bool {
        let (hover, clicked) = self.clickable(ui, r);
        ui.c.rect(r, 9.0, hex(P.danger, if hover { 0.22 } else { 0.10 }));
        ui.c.ring(r, 9.0, 1.0, hex(P.danger, if hover { 0.7 } else { 0.4 }));
        ui.centred(r, label, Face::Medium, 13.5, hex(P.danger, 1.0));
        clicked
    }

    fn field(&mut self, ui: &mut Ui, r: Rect, field: Field, placeholder: &str) {
        let (hover, clicked) = self.clickable(ui, r);
        if hover {
            self.wanted_cursor = CursorIcon::Text;
        }
        if clicked {
            self.focus = Some(field);
        }
        let focused = self.focus == Some(field);
        ui.c.rect(r, 9.0, hex(P.page, 1.0));
        let border = if focused {
            P.accent
        } else if hover {
            P.muted
        } else {
            SPECULAR
        };
        ui.c.ring(r, 9.0, if focused { 1.5 } else { 1.0 }, hex(border, 1.0));
        let size = 14.0;
        let y = r.y + (r.h - ui.c.line(Face::Regular, size)) / 2.0;
        let room = r.w - 28.0;
        let text = self.text(field).to_owned();
        if text.is_empty() && !focused {
            let shown = ui.c.fit(placeholder, Face::Regular, size, room);
            ui.text(
                r.x + 14.0,
                y,
                &shown,
                Face::Regular,
                size,
                hex(P.muted, 1.0),
            );
            return;
        }
        let mut shown = text.as_str();
        while !shown.is_empty() && ui.c.measure(shown, Face::Regular, size) > room {
            let mut chars = shown.chars();
            chars.next();
            shown = chars.as_str();
        }
        let w = ui.text(r.x + 14.0, y, shown, Face::Regular, size, hex(P.ink, 1.0));
        if focused && (self.started.elapsed().as_millis() / 530) % 2 == 0 {
            ui.c.rect(
                Rect::new(r.x + 15.0 + w, r.y + 11.0, 1.5, r.h - 22.0),
                0.0,
                hex(P.accent, 1.0),
            );
        }
    }

    fn label(ui: &mut Ui, x: f32, y: f32, text: &str) {
        ui.text(x, y, text, Face::Mono, 11.0, hex(P.muted, 1.0));
    }

    fn avatar(&self, ui: &mut Ui, account: Option<&Account>, r: Rect) {
        let radius = (r.w * 0.25).min(6.0);
        match account.and_then(|a| self.face(a)) {
            Some(face) => {
                ui.c.image_rounded(face, r, inset(64), radius, [1.0; 4]);
                ui.c.ring(r, radius, 1.0, hex(SPECULAR, 0.9));
            }
            None => {
                ui.c.rect(r, radius, hex(P.plate_soft, 1.0));
                ui.c.ring(r, radius, 1.0, hex(SPECULAR, 1.0));
                let initial = account
                    .and_then(|a| a.name.chars().next())
                    .map_or_else(|| "?".to_owned(), |c| c.to_ascii_uppercase().to_string());
                ui.centred(
                    r,
                    &initial,
                    Face::Medium,
                    (r.h * 0.48).max(10.0),
                    hex(P.ink_soft, 1.0),
                );
            }
        }
    }

    fn draw_emblem(&self, ui: &mut Ui, r: Rect) {
        if let Some(wing) = self.flight.wing {
            ui.c.image(wing, r, [0., 0., 1., 1.], [1.; 4]);
        }
    }

    fn chevron(ui: &mut Ui, cx: f32, cy: f32, up: bool, color: [f32; 4]) {
        for i in 0..5 {
            let t = i as f32 * 0.9;
            let dy = if up { 1.8 - t * 0.85 } else { -1.8 + t * 0.85 };
            ui.c.rect(
                Rect::new(cx - 3.6 + t - 0.7, cy + dy - 0.7, 1.5, 1.5),
                0.6,
                color,
            );
            ui.c.rect(
                Rect::new(cx + 3.6 - t - 0.8, cy + dy - 0.7, 1.5, 1.5),
                0.6,
                color,
            );
        }
    }

    fn draw_arrow_left(ui: &mut Ui, cx: f32, cy: f32, color: [f32; 4]) {
        for i in 0..5 {
            let x = cx - 3.0 + i as f32 * 1.1;
            let dy = i as f32 * 1.1;
            ui.c.rect(Rect::new(x, cy - dy - 0.7, 1.5, 1.5), 0.5, color);
            ui.c.rect(Rect::new(x, cy + dy - 0.7, 1.5, 1.5), 0.5, color);
        }
    }

    fn draw_arrow_right(ui: &mut Ui, cx: f32, cy: f32, color: [f32; 4]) {
        for i in 0..5 {
            let x = cx + 2.0 - i as f32 * 1.1;
            let dy = i as f32 * 1.1;
            ui.c.rect(Rect::new(x, cy - dy - 0.7, 1.5, 1.5), 0.5, color);
            ui.c.rect(Rect::new(x, cy + dy - 0.7, 1.5, 1.5), 0.5, color);
        }
    }

    fn draw_folder_icon(ui: &mut Ui, cx: f32, cy: f32, color: [f32; 4]) {
        ui.c.rect(Rect::new(cx - 6.0, cy - 5.5, 5.2, 2.2), 0.7, color);
        ui.c.ring(Rect::new(cx - 6.0, cy - 3.5, 12.0, 9.0), 1.6, 1.3, color);
    }

    fn layout(&mut self, ui: &mut Ui) {
        let (w, h) = (ui.c.width, ui.c.height);
        if w < 1.0 || h < 1.0 {
            return;
        }
        let screen = Rect::new(0.0, 0.0, w, h);
        let pad = (w * 0.035).clamp(18.0, 72.0);
        let bar = Rect::new(pad, 22.0, w - pad * 2.0, 46.0);
        let home = Home::new(screen);
        let t = if self.store.still {
            0.0
        } else {
            self.started.elapsed().as_secs_f32()
        };
        self.flight.draw(ui.c, t);

        // Floating overlays take taps before anything beneath.
        let note = self.note_rect(ui, screen);
        if let Some(r) = note
            && ui.tapped(r)
        {
            self.note = None;
        }
        let menu = self.menu.map(|cursor| {
            let count = self.store.installations.len();
            let (frame, items) = home.popover(screen, count);
            let first = menu_start(cursor, count, items.len() - 1);
            (frame, items, first)
        });
        if let Some((frame, items, first)) = &menu {
            self.menu_taps(ui, *frame, items, *first, screen);
        }

        if self.page == Page::Play {
            self.scroll = 0.0;
            self.play_page(ui, &home, screen, pad);
        } else {
            let width = (w * 0.69).clamp(735.0, 960.0).min(bar.w);
            let panel = Rect::new(pad, bar.bottom() + 16.0, width, (h - 108.0).max(1.0));
            ui.c.gradient(panel, 16.0, hex(0x0e2438, 0.94), hex(P.page, 0.97));
            ui.c.ring(panel, 16.0, 1.0, hex(SPECULAR, 0.85));
            let content = Rect::new(panel.x, panel.y + 8.0, panel.w, (panel.h - 16.0).max(1.0));
            ui.clip = Some(content);
            ui.c.begin_scroll(content);
            let page_h = match self.page {
                Page::Installations => self.installations_page(ui, content),
                Page::Accounts => self.accounts_page(ui, content),
                Page::Notes => self.notes_page(ui, content),
                Page::Settings => self.settings_page(ui, content),
                Page::Play => unreachable!(),
            };
            ui.c.end_scroll();
            ui.clip = None;
            let overflow = (page_h - content.h).max(0.0);
            self.scroll = self.scroll.max(-overflow);
            if overflow > 0.0 {
                let thumb = (content.h * content.h / page_h).max(20.0);
                let y = content.y - self.scroll / overflow * (content.h - thumb);
                ui.c.rect(
                    Rect::new(content.right() - 10.0, y, 3.0, thumb),
                    1.5,
                    hex(P.accent, 0.56),
                );
            }
        }
        self.navigation(ui, bar);

        if let Some((frame, items, first)) = &menu
            && self.menu.is_some()
        {
            self.draw_menu(ui, *frame, items, *first);
        }
        if let Some(r) = note {
            self.draw_note(ui, r);
        }
        if self.dropping {
            self.drop_overlay(ui, w, h);
        }
    }

    fn navigation(&mut self, ui: &mut Ui, bar: Rect) {
        let lang = self.language;
        let cy = bar.y + bar.h / 2.0;
        let logo = Rect::new(bar.x, cy - 19.0, 38.0, 38.0);
        self.draw_emblem(ui, logo);
        if self.clickable(ui, logo).1 {
            self.set_page(Page::Play);
        }
        let x = logo.right() + 16.0;
        let mut tabs = Vec::with_capacity(4);
        let mut left = x + 5.0;
        for page in PAGES.into_iter().filter(|p| *p != Page::Accounts) {
            let text = page.label(lang);
            let width = ui.c.measure(text, Face::Medium, 15.0) + 36.0;
            let tab = Rect::new(left, bar.y + 5.0, width, bar.h - 10.0);
            tabs.push((page, text, tab));
            left += width + 4.0;
        }
        let nav = Rect::new(x, bar.y, left - x + 1.0, bar.h);
        ui.c.rect(nav, 14.0, hex(P.page, 0.79));
        ui.c.ring(nav, 14.0, 1.0, hex(SPECULAR, 0.76));
        for (page, label, r) in tabs {
            let (hover, click) = self.clickable(ui, r);
            let active = self.page == page;
            if active || hover {
                ui.c.rect(
                    r,
                    10.0,
                    hex(if active { ACTIVE_BG } else { P.plate_soft }, 1.0),
                );
            }
            let ink = if active {
                P.accent
            } else if hover {
                P.ink
            } else {
                P.ink_soft
            };
            ui.centred(r, label, Face::Medium, 15.0, hex(ink, 1.0));
            if click {
                if page == Page::Installations {
                    self.edit = None;
                    self.scroll = 0.0;
                }
                self.set_page(page);
            }
        }

        let account = self.store.account().cloned();
        let name = account
            .as_ref()
            .map_or(lang.text("Add account", "Tambah akun"), |a| a.name.as_str());
        let name = ui.c.fit(name, Face::Medium, 15.0, 155.0);
        let width = ui.c.measure(&name, Face::Medium, 15.0) + 88.0;
        let profile = Rect::new(bar.right() - width, bar.y, width, bar.h);
        let (hover, click) = self.clickable(ui, profile);
        let active = self.page == Page::Accounts;
        ui.c.rect(
            profile,
            14.0,
            hex(
                if active || hover {
                    ACTIVE_BG
                } else {
                    P.surface
                },
                0.88,
            ),
        );
        ui.c.ring(
            profile,
            14.0,
            1.0,
            hex(if hover || active { P.accent } else { SPECULAR }, 0.9),
        );
        self.avatar(
            ui,
            account.as_ref(),
            Rect::new(profile.x + 10.0, cy - 14.0, 28.0, 28.0),
        );
        ui.text(
            profile.x + 48.0,
            cy - 10.0,
            &name,
            Face::Medium,
            15.0,
            hex(P.ink, 1.0),
        );
        Self::chevron(ui, profile.right() - 19.0, cy, active, hex(P.ink_soft, 1.0));
        if click {
            let page = if active { Page::Play } else { Page::Accounts };
            self.set_page(page);
            if page == Page::Accounts && self.store.account().is_none() {
                self.focus = Some(Field::Account);
            }
        }

        if nav.right() + 94.0 < profile.x && self.history.len() > 1 {
            for (i, enabled) in [
                self.history_pos > 0,
                self.history_pos + 1 < self.history.len(),
            ]
            .into_iter()
            .enumerate()
            {
                let r = Rect::new(nav.right() + 12.0 + 34.0 * i as f32, cy - 16.0, 32.0, 32.0);
                if enabled {
                    let (hover, click) = self.clickable(ui, r);
                    if hover {
                        ui.c.rect(r, 8.0, hex(P.plate_soft, 0.9));
                    }
                    if click {
                        self.go_history(if i == 0 { -1 } else { 1 });
                    }
                }
                let arrow = if i == 0 {
                    Self::draw_arrow_left
                } else {
                    Self::draw_arrow_right
                };
                arrow(
                    ui,
                    r.x + 16.0,
                    cy,
                    hex(P.ink, if enabled { 1.0 } else { 0.38 }),
                );
            }
        }
    }

    fn start_game(&mut self) {
        if self.paths.resources.is_none() {
            self.set_page(Page::Settings);
            self.note(
                self.language.text(
                    "Place the resources folder beside Tachyon.exe or set TACHYON_RESOURCES.",
                    "Taruh folder resources di sebelah Tachyon.exe atau atur TACHYON_RESOURCES.",
                ),
                true,
            );
        } else {
            self.play(self.store.selected_index());
        }
    }

    fn play_page(&mut self, ui: &mut Ui, home: &Home, screen: Rect, pad: f32) {
        let lang = self.language;
        if let Some(title) = self.flight.title {
            ui.c.image(title, home.title, [0., 0., 1., 1.], [1.; 4]);
        } else {
            ui.centred(home.title, brand::NAME, Face::Medium, 40.0, hex(P.ink, 1.0));
        }
        let version = format!(
            "Minecraft {}  ·  Java Edition",
            horizon_core::VANILLA_VERSION
        );
        ui.centred(
            home.version,
            &version,
            Face::Medium,
            16.0,
            hex(0xd1e2ef, 1.0),
        );
        let running = self.game.is_some();
        let ready = self.paths.resources.is_some();
        let busy = self.importing.is_some() && !running;
        let label = if running {
            lang.text("Stop game", "Hentikan game")
        } else if busy {
            lang.text("Importing…", "Mengimpor…")
        } else if !ready {
            lang.text("Prepare resources", "Siapkan berkas")
        } else if self.store.account().is_none() {
            lang.text("Add account", "Tambah akun")
        } else {
            lang.text("Play", "Main")
        };
        self.flight.play_button(
            ui,
            home.play,
            label,
            ready && !running && self.store.account().is_some(),
            busy,
        );
        if !busy && self.clickable(ui, home.play).1 {
            if running {
                self.stop_game();
            } else {
                self.start_game();
            }
        }

        let r = home.selector;
        let (hover, click) = self.clickable(ui, r);
        let lit = hover || self.menu.is_some();
        ui.c.rect(r, 10.0, hex(if lit { ACTIVE_BG } else { P.surface }, 0.88));
        ui.c.ring(
            r,
            10.0,
            1.0,
            hex(if lit { P.accent } else { SPECULAR }, 0.9),
        );
        self.flight
            .icon(ui.c, 4, Rect::new(r.x + 12.0, r.y + 10.0, 22.0, 22.0));
        let selected = self.store.selected_index();
        let name = ui.c.fit(
            &self.store.installations[selected].name,
            Face::Medium,
            14.0,
            r.w - 80.0,
        );
        ui.text(
            r.x + 44.0,
            r.y + 12.0,
            &name,
            Face::Medium,
            14.0,
            hex(P.ink, 1.0),
        );
        Self::chevron(
            ui,
            r.right() - 20.0,
            r.y + 21.0,
            self.menu.is_some(),
            hex(P.ink_soft, 1.0),
        );
        if click {
            self.menu = Some(selected);
        }

        let folder = lang.text("Open data folder", "Buka folder data");
        let fw = ui.c.measure(folder, Face::Medium, 14.0) + 56.0;
        let button = Rect::new(screen.right() - pad - fw, screen.bottom() - 72.0, fw, 44.0);
        let (hover, click) = self.clickable(ui, button);
        ui.c.rect(
            button,
            10.0,
            hex(if hover { ACTIVE_BG } else { P.surface }, 0.84),
        );
        ui.c.ring(
            button,
            10.0,
            1.0,
            hex(if hover { P.accent } else { SPECULAR }, 1.0),
        );
        Self::draw_folder_icon(ui, button.x + 21.0, button.y + 22.0, hex(P.ink, 1.0));
        ui.text(
            button.x + 38.0,
            button.y + 13.0,
            folder,
            Face::Medium,
            14.0,
            hex(P.ink, 1.0),
        );
        if click {
            super::open_folder(&self.paths.data);
        }
        if self.menu.is_some() {
            return;
        }
        let hint = lang.text(
            "Drop a mod, world or resource pack here to import",
            "Seret mod, dunia, atau paket sumber daya ke sini untuk mengimpor",
        );
        self.flight
            .icon(ui.c, 2, Rect::new(pad, button.y + 11.0, 22.0, 22.0));
        ui.text(
            pad + 32.0,
            button.y + 14.0,
            hint,
            Face::Regular,
            13.0,
            hex(P.ink_soft, 1.0),
        );
    }

    fn draw_tag_pill(ui: &mut Ui, r: Rect, label: &str, size: f32) {
        ui.c.rect(r, 6.0, hex(ACTIVE_BG, 1.0));
        ui.c.ring(r, 6.0, 1.0, hex(P.accent, 0.55));
        ui.centred(r, label, Face::Mono, size, hex(P.accent, 1.0));
    }

    fn menu_taps(&mut self, ui: &mut Ui, frame: Rect, items: &[Rect], first: usize, window: Rect) {
        let last = items.len() - 1;
        for (i, r) in items.iter().enumerate() {
            if ui.tapped(*r) {
                self.choose_installation(if i == last {
                    self.store.installations.len()
                } else {
                    first + i
                });
                return;
            }
        }
        if !ui.tapped(frame) && ui.tapped(window) {
            self.menu = None;
        }
    }

    fn draw_menu(&mut self, ui: &mut Ui, frame: Rect, items: &[Rect], first: usize) {
        let shadow = Rect::new(frame.x - 4.0, frame.y + 4.0, frame.w + 8.0, frame.h + 12.0);
        ui.c.rect(shadow, 16.0, hex(0x02040a, 0.72));
        ui.c.rect(frame, 12.0, hex(P.surface, 1.0));
        ui.c.ring(frame, 12.0, 1.0, hex(SPECULAR, 1.0));
        let last = items.len() - 1;
        let selected = self.store.selected_index();
        for (i, r) in items.iter().enumerate() {
            let index = if i == last {
                self.store.installations.len()
            } else {
                first + i
            };
            let hover = ui.hovered(*r);
            if hover {
                self.wanted_cursor = CursorIcon::Pointer;
            }
            if hover || self.menu == Some(index) {
                ui.c.rect(*r, 8.0, hex(P.plate_soft, 1.0));
            }
            if i == last {
                ui.c.rect(
                    Rect::new(r.x + 6.0, r.y, r.w - 12.0, 1.0),
                    0.0,
                    hex(P.rule, 1.0),
                );
                ui.text(
                    r.x + 14.0,
                    r.y + 17.0,
                    self.language
                        .text("Manage installations...", "Kelola instalasi..."),
                    Face::Medium,
                    13.0,
                    hex(P.accent, 1.0),
                );
                continue;
            }
            let Some(installation) = self.store.installations.get(index) else {
                continue;
            };
            if self.menu == Some(index) && !hover {
                ui.c.rect(*r, 8.0, hex(ACTIVE_BG, 0.75));
                ui.c.ring(*r, 8.0, 1.0, hex(P.accent, 0.35));
            }
            self.draw_emblem(ui, Rect::new(r.x + 10.0, r.y + 10.0, 28.0, 28.0));
            let name = ui.c.fit(&installation.name, Face::Medium, 13.5, r.w - 94.0);
            ui.text(
                r.x + 48.0,
                r.y + 6.0,
                &name,
                Face::Medium,
                13.5,
                hex(P.ink, 1.0),
            );
            let folder = installation.folder(&self.paths.data).display().to_string();
            let folder = ui.c.fit(&folder, Face::Regular, 11.0, r.w - 94.0);
            ui.text(
                r.x + 48.0,
                r.y + 25.0,
                &folder,
                Face::Regular,
                11.0,
                hex(P.muted, 1.0),
            );
            if index == selected {
                ui.c.rect(
                    Rect::new(r.right() - 20.0, r.y + r.h / 2.0 - 4.0, 8.0, 8.0),
                    4.0,
                    hex(P.accent, 1.0),
                );
            }
        }
    }

    /// Over everything while a file is dragged over the window.
    fn drop_overlay(&self, ui: &mut Ui, w: f32, h: f32) {
        let lang = self.language;
        let installation = &self.store.installations[self.store.selected_index()].name;
        ui.c.rect(Rect::new(0.0, 0.0, w, h), 0.0, hex(P.page, 0.86));
        let card_w = 620.0f32.min(w - 48.0);
        let lines = ui.c.wrap(kinds(lang), Face::Regular, 12.5, card_w - 64.0);
        let card_h = 148.0 + lines.len().max(1) as f32 * 18.0;
        let card = Rect::new((w - card_w) / 2.0, (h - card_h) / 2.0, card_w, card_h);
        ui.c.glow(card, 16.0, hex(P.accent, 0.16), 20.0);
        ui.c.rect(card, 16.0, hex(P.surface, 0.98));
        ui.c.ring(card, 16.0, 1.5, hex(P.accent, 0.92));
        let title = format!(
            "{} {installation}",
            lang.text("Drop to import into", "Lepaskan untuk mengimpor ke")
        );
        let title = ui.c.fit(&title, Face::Medium, 21.0, card.w - 48.0);
        ui.centred(
            Rect::new(card.x + 24.0, card.y + 30.0, card.w - 48.0, 32.0),
            &title,
            Face::Medium,
            21.0,
            hex(P.ink, 1.0),
        );
        let mut ly = card.y + 72.0;
        for line in lines {
            ui.centred(
                Rect::new(card.x + 32.0, ly, card.w - 64.0, 18.0),
                &line,
                Face::Regular,
                12.5,
                hex(P.ink_soft, 1.0),
            );
            ly += 18.0;
        }
        let mut bx = card.x + (card.w - (64.0 * 3.0 + 16.0)) / 2.0;
        for ext in [".ZIP", ".HMOD", ".JAR"] {
            Self::draw_tag_pill(ui, Rect::new(bx, ly + 14.0, 64.0, 26.0), ext, 11.0);
            bx += 72.0;
        }
    }

    fn installations_page(&mut self, ui: &mut Ui, content: Rect) -> f32 {
        if self.edit.is_some() {
            return self.edit_page(ui, content);
        }
        let lang = self.language;
        let x = content.x + 32.0;
        let w = (content.w - 64.0).min(920.0);
        let top = content.y + self.scroll;
        let mut y = top + 28.0;

        ui.text(
            x,
            y,
            Page::Installations.label(lang),
            Face::Medium,
            21.0,
            hex(P.ink, 1.0),
        );
        let new = Rect::new(x + w - 168.0, y - 4.0, 168.0, 36.0);
        if self.button(
            ui,
            new,
            lang.text("New installation", "Instalasi baru"),
            true,
            true,
        ) {
            self.edit = Some(Edit::default());
            self.scroll = 0.0;
            self.focus = Some(Field::Name);
        }
        y += 32.0;
        ui.text(
            x,
            y,
            lang.text("Each installation isolates its worlds, options, resource packs, and ported mods.", "Tiap instalasi menyimpan dunia, pengaturan, paket sumber daya, dan mod secara terpisah."),
            Face::Regular,
            13.0,
            hex(P.muted, 1.0),
        );
        y += 30.0;

        // Drop zone card.
        let zone = Rect::new(x, y, w, 66.0);
        ui.c.rect(
            zone,
            12.0,
            hex(if self.dropping { ACTIVE_BG } else { P.page }, 1.0),
        );
        ui.c.ring(
            zone,
            12.0,
            1.0,
            hex(if self.dropping { P.accent } else { SPECULAR }, 1.0),
        );
        ui.c.rect(
            Rect::new(zone.x + 1.0, zone.y + 15.0, 3.0, zone.h - 30.0),
            1.5,
            hex(BRASS, 0.85),
        );
        let selected_name = self.store.installations[self.store.selected_index()]
            .name
            .clone();
        let drop_label = format!(
            "{} {selected_name}",
            lang.text(
                "Drop a file here to import into",
                "Seret berkas ke sini untuk mengimpor ke"
            )
        );
        let drop_label = ui.c.fit(&drop_label, Face::Medium, 13.5, zone.w - 40.0);
        ui.text(
            zone.x + 20.0,
            zone.y + 13.0,
            &drop_label,
            Face::Medium,
            13.5,
            hex(P.ink, 1.0),
        );
        let kinds = ui.c.fit(kinds(lang), Face::Regular, 12.0, zone.w - 40.0);
        ui.text(
            zone.x + 20.0,
            zone.y + 36.0,
            &kinds,
            Face::Regular,
            12.0,
            hex(P.muted, 1.0),
        );
        y += 84.0;

        // Modrinth fetch cards (Create & Create Aeronautics).
        Self::label(ui, x, y, lang.text("MODRINTH CONTENT", "KONTEN MODRINTH"));
        y += 20.0;
        let home = self.store.installations[self.store.selected_index()].folder(&self.paths.data);
        for (n, f) in fetch::ALL.into_iter().enumerate() {
            let have = fetch::installed(&f, &home);
            let asking = self.fetch_ask == Some(n);
            let card = Rect::new(x, y, w, 64.0);
            ui.c.rect(card, 12.0, hex(P.surface, 1.0));
            ui.c.ring(card, 12.0, 1.0, hex(P.rule, 1.0));
            let what = if f.inner.is_empty() {
                lang.text(
                    "Blocks, items, recipes, textures and sounds",
                    "Blok, item, resep, tekstur, dan suara",
                )
            } else {
                lang.text(
                    "Blocks, items, recipes and 6-DOF vehicle physics",
                    "Blok, item, resep, dan fisika kendaraan 6-DOF",
                )
            };
            let (title, detail) = if asking {
                (
                    if lang.0 {
                        format!(
                            "Unduh {} dari Modrinth ({} MB)?",
                            f.name,
                            f.size.div_ceil(1 << 20)
                        )
                    } else {
                        f.ask()
                    },
                    lang.text(
                        "Kept locally for offline use. Java mod code never executes.",
                        "Berkas disimpan untuk akses offline. Kode Java mod tidak dijalankan.",
                    )
                    .to_owned(),
                )
            } else if have {
                (
                    format!(
                        "{} {} {selected_name}",
                        f.name,
                        lang.text("installed in", "terpasang di")
                    ),
                    format!(
                        "{what} {}",
                        lang.text("imported from Modrinth.", "diimpor dari Modrinth.")
                    ),
                )
            } else {
                (
                    format!(
                        "{} {} {} {selected_name}",
                        lang.text("Get", "Pasang"),
                        f.name,
                        lang.text("for", "di")
                    ),
                    format!("{what} {}", lang.text("from Modrinth.", "dari Modrinth.")),
                )
            };
            let room = card.w - 36.0 - if asking { 220.0 } else { 120.0 };
            let title = ui.c.fit(&title, Face::Medium, 13.5, room);
            ui.text(
                card.x + 18.0,
                card.y + 13.0,
                &title,
                Face::Medium,
                13.5,
                hex(P.ink, 1.0),
            );
            let detail = ui.c.fit(&detail, Face::Regular, 12.0, room);
            ui.text(
                card.x + 18.0,
                card.y + 35.0,
                &detail,
                Face::Regular,
                12.0,
                hex(P.muted, 1.0),
            );
            let free = self.importing.is_none();
            let by = card.y + (card.h - 34.0) / 2.0;
            if asking {
                let cancel = Rect::new(card.right() - 16.0 - 86.0, by, 86.0, 34.0);
                if self.button(ui, cancel, lang.text("Cancel", "Batal"), false, true) {
                    self.fetch_ask = None;
                }
                let download = Rect::new(cancel.x - 8.0 - 106.0, by, 106.0, 34.0);
                if self.button(ui, download, lang.text("Download", "Unduh"), true, free) {
                    self.fetch_ask = None;
                    self.get_fetch(f);
                }
            } else {
                let label = if have {
                    lang.text("Re-sync", "Sinkronkan")
                } else {
                    lang.text("Get", "Pasang")
                };
                let get = Rect::new(card.right() - 16.0 - 104.0, by, 104.0, 34.0);
                if self.button(ui, get, label, !have, free) {
                    self.fetch_ask = Some(n);
                }
            }
            y += 74.0;
        }

        y += 10.0;
        Self::label(ui, x, y, lang.text("PROFILES", "PROFIL"));
        y += 20.0;
        let now = store::now();
        let selected = self.store.selected_index();
        let installations = self.store.installations.clone();
        for (i, installation) in installations.iter().enumerate() {
            let row = Rect::new(x, y, w, 74.0);
            let hover = ui.hovered(row);
            let is_sel = i == selected;
            ui.c.rect(
                row,
                12.0,
                hex(if hover { P.plate_soft } else { P.surface }, 1.0),
            );
            ui.c.ring(
                row,
                12.0,
                1.0,
                hex(
                    if is_sel { P.accent } else { P.rule },
                    if is_sel { 0.65 } else { 1.0 },
                ),
            );
            if is_sel {
                ui.c.rect(
                    Rect::new(row.x + 1.0, row.y + 14.0, 3.0, row.h - 28.0),
                    1.5,
                    hex(P.accent, 1.0),
                );
            }
            self.draw_emblem(ui, Rect::new(row.x + 18.0, row.y + 16.0, 40.0, 40.0));
            let tx = row.x + 72.0;
            let buttons = 78.0 + 8.0 + 72.0 + 8.0 + 82.0 + 16.0 + 16.0;
            let room = (row.right() - buttons - tx).max(80.0);
            let name = ui.c.fit(&installation.name, Face::Medium, 15.0, room);
            let nw = ui.text(tx, row.y + 15.0, &name, Face::Medium, 15.0, hex(P.ink, 1.0));
            if is_sel && tx + nw + 80.0 < row.right() - buttons {
                Self::draw_tag_pill(
                    ui,
                    Rect::new(tx + nw + 10.0, row.y + 16.0, 72.0, 20.0),
                    lang.text("ACTIVE", "AKTIF"),
                    10.0,
                );
            }
            let played = if installation.last_played > 0 {
                store::ago(installation.last_played, now, lang)
            } else {
                lang.text("Never played", "Belum dimainkan").to_owned()
            };
            let folder = installation.folder(&self.paths.data).display().to_string();
            let detail = format!(
                "Horizon {}  ·  {played}  ·  {folder}",
                horizon_core::VANILLA_VERSION
            );
            let detail = ui.c.fit(&detail, Face::Regular, 12.0, room);
            ui.text(
                tx,
                row.y + 42.0,
                &detail,
                Face::Regular,
                12.0,
                hex(P.muted, 1.0),
            );
            let by = row.y + (row.h - 34.0) / 2.0;
            let mut bx = row.right() - 16.0;
            bx -= 82.0;
            if self.button(ui, Rect::new(bx, by, 82.0, 34.0), "Folder", false, true) {
                super::open_folder(&installation.folder(&self.paths.data));
            }
            bx -= 72.0 + 8.0;
            if self.button(
                ui,
                Rect::new(bx, by, 72.0, 34.0),
                lang.text("Edit", "Ubah"),
                false,
                true,
            ) {
                self.edit = Some(Edit::of(i, installation));
                self.scroll = 0.0;
            }
            bx -= 78.0 + 8.0;
            let can_play =
                self.game.is_none() && self.importing.is_none() && self.paths.resources.is_some();
            if self.button(
                ui,
                Rect::new(bx, by, 78.0, 34.0),
                lang.text("Play", "Main"),
                true,
                can_play,
            ) {
                self.play(i);
            }
            y += 84.0;
        }
        y - top + 24.0
    }

    fn edit_page(&mut self, ui: &mut Ui, content: Rect) -> f32 {
        let lang = self.language;
        let x = content.x + 32.0;
        let w = (content.w - 64.0).min(680.0);
        let top = content.y + self.scroll;
        let mut y = top + 28.0;
        let index = self.edit.as_ref().and_then(|e| e.index);
        let existing = index.and_then(|i| self.store.installations.get(i)).cloned();
        let title = if existing.is_some() {
            lang.text("Edit installation", "Ubah instalasi")
        } else {
            lang.text("New installation", "Instalasi baru")
        };
        ui.text(x, y, title, Face::Medium, 21.0, hex(P.ink, 1.0));
        y += 30.0;
        ui.text(
            x,
            y,
            lang.text(
                "Configure profile name, isolated game directory, and default launch resolution.",
                "Atur nama profil, folder game, dan resolusi awal.",
            ),
            Face::Regular,
            13.0,
            hex(P.muted, 1.0),
        );
        y += 30.0;

        let panel = Rect::new(x, y, w, 392.0);
        ui.c.rect(panel, 14.0, hex(P.surface, 1.0));
        ui.c.ring(panel, 14.0, 1.0, hex(P.rule, 1.0));

        let fx = panel.x + 24.0;
        let fw = panel.w - 48.0;
        let mut fy = panel.y + 24.0;
        Self::label(ui, fx, fy, lang.text("NAME", "NAMA"));
        self.field(
            ui,
            Rect::new(fx, fy + 18.0, fw, 42.0),
            Field::Name,
            lang.text("Unnamed installation", "Instalasi tanpa nama"),
        );
        fy += 82.0;
        Self::label(ui, fx, fy, lang.text("GAME DIRECTORY", "FOLDER GAME"));
        let own = existing.clone().unwrap_or_else(|| Installation {
            id: self.store.new_id(),
            ..Installation::default()
        });
        let default = own.own_folder(&self.paths.data).display().to_string();
        self.field(ui, Rect::new(fx, fy + 18.0, fw, 42.0), Field::Dir, &default);
        ui.text(
            fx,
            fy + 68.0,
            lang.text(
                "Leave empty for an isolated folder inside Tachyon's directory.",
                "Kosongkan untuk memakai folder terpisah di dalam folder Tachyon.",
            ),
            Face::Regular,
            12.0,
            hex(P.muted, 1.0),
        );
        fy += 106.0;
        Self::label(
            ui,
            fx,
            fy,
            lang.text("WINDOW RESOLUTION", "RESOLUSI JENDELA"),
        );
        self.field(
            ui,
            Rect::new(fx, fy + 18.0, 120.0, 42.0),
            Field::Width,
            lang.text("Auto", "Otomatis"),
        );
        ui.text(
            fx + 132.0,
            fy + 29.0,
            "x",
            Face::Mono,
            14.0,
            hex(P.muted, 1.0),
        );
        self.field(
            ui,
            Rect::new(fx + 152.0, fy + 18.0, 120.0, 42.0),
            Field::Height,
            lang.text("Auto", "Otomatis"),
        );
        ui.text(
            fx + 286.0,
            fy + 31.0,
            lang.text("Default: 1280 x 720", "Bawaan: 1280 x 720"),
            Face::Regular,
            12.0,
            hex(P.muted, 1.0),
        );

        fy += 96.0;
        if self.button(
            ui,
            Rect::new(fx, fy, 112.0, 38.0),
            lang.text("Save", "Simpan"),
            true,
            true,
        ) {
            self.save_edit();
        }
        if self.button(
            ui,
            Rect::new(fx + 122.0, fy, 100.0, 38.0),
            lang.text("Cancel", "Batal"),
            false,
            true,
        ) {
            self.edit = None;
            self.focus = None;
        }
        if let (Some(i), Some(installation)) = (index, &existing) {
            if self.button(
                ui,
                Rect::new(fx + 232.0, fy, 122.0, 38.0),
                lang.text("Open folder", "Buka folder"),
                false,
                true,
            ) {
                super::open_folder(&installation.folder(&self.paths.data));
            }
            if installation.id != store::DEFAULT_ID
                && self.danger_button(
                    ui,
                    Rect::new(fx + fw - 108.0, fy, 108.0, 38.0),
                    lang.text("Delete", "Hapus"),
                )
            {
                let name = installation.name.clone();
                if i < self.store.installations.len() {
                    self.store.remove_installation(&installation.id);
                    self.language = Self::language(&self.store, &self.paths);
                }
                self.edit = None;
                self.focus = None;
                self.save();
                self.note(
                    format!(
                        "{name} {}",
                        lang.text(
                            "removed from list. Its folder and worlds stay on disk.",
                            "dihapus dari daftar. Folder dan dunianya tetap tersimpan."
                        )
                    ),
                    false,
                );
            }
        }
        y + panel.h + 24.0 - top
    }

    fn accounts_page(&mut self, ui: &mut Ui, content: Rect) -> f32 {
        let lang = self.language;
        let x = content.x + 32.0;
        let w = (content.w - 64.0).min(860.0);
        let top = content.y + self.scroll;
        let mut y = top + 28.0;
        ui.text(
            x,
            y,
            Page::Accounts.label(lang),
            Face::Medium,
            21.0,
            hex(P.ink, 1.0),
        );
        y += 34.0;
        let about = lang.text("Offline accounts define your player name, UUID, and default skin for singleplayer worlds and offline/LAN servers.", "Akun offline menentukan nama, UUID, dan skin bawaan saat bermain sendiri atau di server offline dan LAN.");
        for line in ui.c.wrap(about, Face::Regular, 13.0, w) {
            ui.text(x, y, &line, Face::Regular, 13.0, hex(P.muted, 1.0));
            y += 20.0;
        }
        y += 16.0;
        let accounts = self.store.accounts.clone();
        if accounts.is_empty() {
            let r = Rect::new(x, y, w, 64.0);
            ui.c.rect(r, 12.0, hex(P.surface, 1.0));
            ui.c.ring(r, 12.0, 1.0, hex(P.rule, 1.0));
            ui.text(
                r.x + 20.0,
                r.y + 22.0,
                lang.text(
                    "No account yet: add a player name below to play.",
                    "Masukkan nama pemain di bawah untuk mulai bermain.",
                ),
                Face::Regular,
                13.5,
                hex(P.muted, 1.0),
            );
            y += 74.0;
        }
        let mut remove = None;
        for account in &accounts {
            let row = Rect::new(x, y, w, 72.0);
            let hover = ui.hovered(row);
            let is_active = account.name == self.store.active;
            ui.c.rect(
                row,
                12.0,
                hex(if hover { P.plate_soft } else { P.surface }, 1.0),
            );
            ui.c.ring(
                row,
                12.0,
                1.0,
                hex(
                    if is_active { P.accent } else { P.rule },
                    if is_active { 0.65 } else { 1.0 },
                ),
            );
            if is_active {
                ui.c.rect(
                    Rect::new(row.x + 1.0, row.y + 14.0, 3.0, row.h - 28.0),
                    1.5,
                    hex(P.accent, 1.0),
                );
            }
            self.avatar(
                ui,
                Some(account),
                Rect::new(row.x + 18.0, row.y + 16.0, 40.0, 40.0),
            );
            let tx = row.x + 74.0;
            ui.text(
                tx,
                row.y + 15.0,
                &account.name,
                Face::Medium,
                15.0,
                hex(P.ink, 1.0),
            );
            let detail = format!("Offline  ·  {}", account.uuid_text());
            ui.text(
                tx,
                row.y + 40.0,
                &detail,
                Face::Mono,
                11.0,
                hex(P.muted, 1.0),
            );
            let by = row.y + (row.h - 34.0) / 2.0;
            let remove_r = Rect::new(row.right() - 16.0 - 92.0, by, 92.0, 34.0);
            if self.button(ui, remove_r, lang.text("Remove", "Hapus"), false, true) {
                remove = Some(account.name.clone());
            }
            let use_r = Rect::new(remove_r.x - 8.0 - 82.0, by, 82.0, 34.0);
            if is_active {
                Self::draw_tag_pill(ui, use_r, lang.text("ACTIVE", "AKTIF"), 10.5);
            } else if self.button(ui, use_r, lang.text("Use", "Pakai"), true, true) {
                self.store.active = account.name.clone();
                self.save();
            }
            y += 82.0;
        }
        if let Some(name) = remove {
            self.store.remove_account(&name);
            self.save();
        }
        y += 14.0;
        Self::label(
            ui,
            x,
            y,
            lang.text("ADD AN OFFLINE ACCOUNT", "TAMBAH AKUN OFFLINE"),
        );
        self.field(
            ui,
            Rect::new(x, y + 18.0, 320.0, 42.0),
            Field::Account,
            lang.text("Player name", "Nama pemain"),
        );
        let valid = store::valid_name(self.account_input.trim());
        if self.button(
            ui,
            Rect::new(x + 332.0, y + 18.0, 96.0, 42.0),
            lang.text("Add", "Tambah"),
            true,
            valid,
        ) {
            self.add_account();
        }
        ui.text(
            x,
            y + 68.0,
            lang.text(
                "3 to 16 letters, digits or _.",
                "Gunakan 3–16 huruf, angka, atau garis bawah.",
            ),
            Face::Regular,
            12.0,
            hex(P.muted, 1.0),
        );
        y += 108.0;
        y - top
    }

    fn notes_page(&mut self, ui: &mut Ui, content: Rect) -> f32 {
        let lang = self.language;
        let x = content.x + 32.0;
        let w = (content.w - 64.0).min(820.0);
        let top = content.y + self.scroll;
        let mut y = top + 28.0;
        ui.text(
            x,
            y,
            Page::Notes.label(lang),
            Face::Medium,
            21.0,
            hex(P.ink, 1.0),
        );
        y += 42.0;
        let bullet_colors = [P.accent, BRASS, P.success];
        let highlights = [
            lang.text("The airship and train now appear in the Windows launcher and loading screen.", "Kapal udara dan kereta kini hadir di launcher Windows dan layar pemuatan."),
            lang.text("Use Tab to change pages. On Home, select an installation with the arrow keys and press Enter to confirm.", "Tekan Tab untuk berpindah halaman. Di Beranda, pilih instalasi dengan tombol panah dan tekan Enter untuk mengonfirmasi."),
            lang.text("Turn off Animate scenery in Settings to freeze the background.", "Matikan Animasi latar di Pengaturan untuk menghentikan gerakan latar."),
        ];
        let latest = (
            "Aether & Gears",
            lang.text("December 14, 2026", "14 Desember 2026"),
            highlights.as_slice(),
        );
        for (i, (title, date, points)) in std::iter::once(&latest).chain(NOTES).enumerate() {
            let lines: Vec<Vec<String>> = points
                .iter()
                .map(|p| ui.c.wrap(p, Face::Regular, 13.5, w - 60.0))
                .collect();
            let body: f32 = lines.iter().map(|l| l.len() as f32 * 20.0 + 8.0).sum();
            let card = Rect::new(x, y, w, 72.0 + body + 12.0);
            ui.c.rect(card, 14.0, hex(P.surface, 1.0));
            ui.c.ring(
                card,
                14.0,
                1.0,
                hex(
                    if i == 0 { P.accent } else { P.rule },
                    if i == 0 { 0.50 } else { 1.0 },
                ),
            );
            let date = date.to_uppercase();
            Self::label(ui, card.x + 22.0, card.y + 20.0, &date);
            if i == 0 {
                let dw = ui.c.measure(&date, Face::Mono, 11.0);
                Self::draw_tag_pill(
                    ui,
                    Rect::new(card.x + 22.0 + dw + 10.0, card.y + 17.0, 58.0, 20.0),
                    lang.text("LATEST", "TERBARU"),
                    10.0,
                );
            }
            ui.text(
                card.x + 22.0,
                card.y + 40.0,
                title,
                Face::Medium,
                17.0,
                hex(P.ink, 1.0),
            );
            let bullet = bullet_colors[i % bullet_colors.len()];
            let mut ly = card.y + 72.0;
            for point in lines {
                ui.c.rect(
                    Rect::new(card.x + 24.0, ly + 7.0, 5.0, 5.0),
                    2.5,
                    hex(bullet, 1.0),
                );
                for line in point {
                    ui.text(
                        card.x + 40.0,
                        ly,
                        &line,
                        Face::Regular,
                        13.5,
                        hex(P.ink_soft, 1.0),
                    );
                    ly += 20.0;
                }
                ly += 8.0;
            }
            y += card.h + 14.0;
        }
        y - top + 16.0
    }

    fn settings_page(&mut self, ui: &mut Ui, content: Rect) -> f32 {
        let lang = self.language;
        let x = content.x + 32.0;
        let w = (content.w - 64.0).min(860.0);
        let top = content.y + self.scroll;
        let mut y = top + 28.0;
        ui.text(
            x,
            y,
            Page::Settings.label(lang),
            Face::Medium,
            21.0,
            hex(P.ink, 1.0),
        );
        y += 42.0;

        let card = Rect::new(x, y, w, 5.0 * 74.0 + 96.0 + 16.0);
        ui.c.rect(card, 14.0, hex(P.surface, 1.0));
        ui.c.ring(card, 14.0, 1.0, hex(P.rule, 1.0));

        let rx = card.x + 22.0;
        let rw = card.w - 44.0;
        let mut ry = card.y + 8.0;

        let r = Rect::new(rx, ry, rw, 74.0);
        ui.row(
            r,
            1,
            lang.text(
                "Keep the launcher open while playing",
                "Biarkan launcher terbuka saat bermain",
            ),
            lang.text(
                "Otherwise it hides while the game runs and returns when the game exits.",
                "Jika dimatikan, launcher akan muncul kembali saat kamu keluar dari game.",
            ),
            60.0,
        );
        if ui.hovered(r) {
            self.wanted_cursor = CursorIcon::Pointer;
        }
        if let Some(on) = ui.switch(r, self.store.keep_open) {
            self.store.keep_open = on;
            self.save();
        }
        ry += 74.0;

        let r = Rect::new(rx, ry, rw, 74.0);
        ui.row(
            r,
            2,
            lang.text("Animate scenery", "Animasi latar"),
            lang.text(
                "Move the airship and train in the launcher and on the loading screen.",
                "Gerakkan kapal udara dan kereta di launcher dan layar pemuatan.",
            ),
            60.0,
        );
        if ui.hovered(r) {
            self.wanted_cursor = CursorIcon::Pointer;
        }
        if let Some(on) = ui.switch(r, !self.store.still) {
            self.store.still = !on;
            self.save();
        }
        ry += 74.0;

        let r = Rect::new(rx, ry, rw, 74.0);
        let data = self.paths.data.display().to_string();
        ui.row(
            r,
            3,
            lang.text("Tachyon's folder", "Folder Tachyon"),
            &data,
            100.0,
        );
        if self.row_button(ui, r, lang.text("Open", "Buka")) {
            super::open_folder(&self.paths.data);
        }
        ry += 74.0;

        let r = Rect::new(rx, ry, rw, 74.0);
        let resources = match &self.paths.resources {
            Some(dir) => format!("Minecraft {}  ·  {}", horizon_core::VANILLA_VERSION, dir.display()),
            None => {
                lang.text("Not found. Place resources beside Tachyon.exe or set TACHYON_RESOURCES.", "Berkas tidak ditemukan. Taruh folder resources di sebelah Tachyon.exe atau atur TACHYON_RESOURCES.").to_owned()
            }
        };
        ui.row(r, 4, lang.text("Resources", "Berkas game"), &resources, 0.0);
        ry += 74.0;

        let r = Rect::new(rx, ry, rw, 74.0);
        ui.row(
            r,
            5,
            lang.text("Launcher log", "Log launcher"),
            lang.text(
                "Diagnostic log written to logs/latest.log inside Tachyon's folder.",
                "Log diagnostik disimpan di logs/latest.log dalam folder Tachyon.",
            ),
            100.0,
        );
        if self.row_button(ui, r, lang.text("Open", "Buka")) {
            super::open_folder(&self.paths.data.join("logs"));
        }
        ry += 74.0;

        let r = Rect::new(rx, ry, rw, 92.0);
        let about = format!(
            "{} {}. {}",
            brand::NAME,
            super::BUILD,
            lang.text("Built on Horizon (horizon-rust/horizon). Unofficial Minecraft client, unaffiliated with Mojang or Microsoft.", "Berbasis Horizon (horizon-rust/horizon). Klien Minecraft tidak resmi dan tidak berafiliasi dengan Mojang atau Microsoft.")
        );
        ui.row_ruleless(r, 6, lang.text("About", "Tentang"), &about, 0.0);
        card.bottom() + 24.0 - top
    }

    fn row_button(&mut self, ui: &mut Ui, row: Rect, label: &str) -> bool {
        let w = ui.button_width(label);
        let r = Rect::new(row.right() - w, row.y + (row.h - 34.0) / 2.0, w, 34.0);
        self.button(ui, r, label, false, true)
    }

    fn note_rect(&mut self, ui: &mut Ui, content: Rect) -> Option<Rect> {
        let note = self.note.as_ref()?;
        if !note.error && note.at.elapsed() > Duration::from_secs(6) {
            self.note = None;
            return None;
        }
        let w = 420.0f32.min(content.w - 48.0);
        let lines =
            ui.c.wrap(&note.text, Face::Regular, 13.5, w - 60.0)
                .len()
                .max(1);
        let h = 26.0 + lines as f32 * 20.0;
        Some(Rect::new(
            content.right() - w - 24.0,
            content.bottom() - h - 18.0,
            w,
            h,
        ))
    }

    fn draw_note(&mut self, ui: &mut Ui, r: Rect) {
        let Some(note) = &self.note else {
            return;
        };
        let text = note.text.clone();
        let color = if note.error { P.danger } else { P.success };
        if ui.hovered(r) {
            self.wanted_cursor = CursorIcon::Pointer;
        }
        let shadow = Rect::new(r.x - 4.0, r.y + 3.0, r.w + 8.0, r.h + 10.0);
        ui.c.rect(shadow, 14.0, hex(0x02040a, 0.65));
        ui.c.rect(r, 11.0, hex(P.surface, 1.0));
        ui.c.ring(r, 11.0, 1.0, hex(SPECULAR, 1.0));
        ui.c.rect(
            Rect::new(r.x + 12.0, r.y + 13.0, 3.0, r.h - 26.0),
            1.5,
            hex(color, 1.0),
        );
        let mut y = r.y + 13.0;
        for line in ui.c.wrap(&text, Face::Regular, 13.5, r.w - 60.0) {
            ui.text(r.x + 26.0, y, &line, Face::Regular, 13.5, hex(P.ink, 1.0));
            y += 20.0;
        }
        ui.text(
            r.right() - 24.0,
            r.y + 11.0,
            "×",
            Face::Regular,
            15.0,
            hex(P.muted, 1.0),
        );
    }
}

impl ApplicationHandler for Launcher {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            let attributes = Window::default_attributes()
                .with_title(format!("{} Launcher", brand::NAME))
                .with_inner_size(LogicalSize::new(1200.0, 740.0))
                .with_min_inner_size(LogicalSize::new(1024.0, 640.0))
                .with_window_icon(horizon_client::window::icon());
            match event_loop.create_window(attributes) {
                Ok(w) => self.window = Some(Arc::new(w)),
                Err(e) => {
                    log::error!("Tachyon launcher: no window: {e}");
                    event_loop.exit();
                    return;
                }
            }
        }
        if self.renderer.is_none()
            && let Some(w) = &self.window
        {
            match Renderer::new(w.clone()) {
                Ok(mut renderer) => {
                    self.faces.clear();
                    self.flight = Flight::load(&mut renderer);
                    self.renderer = Some(renderer);
                }
                Err(e) => {
                    log::error!("Tachyon launcher: no renderer: {e}");
                    event_loop.exit();
                    return;
                }
            }
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let scale = self
            .window
            .as_ref()
            .map_or(1.0, |w| w.scale_factor() as f32);
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(r) = &mut self.renderer {
                    r.resize(size.width, size.height, scale);
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let (Some(r), Some(w)) = (&mut self.renderer, &self.window) {
                    let size = w.inner_size();
                    r.resize(size.width, size.height, scale_factor as f32);
                }
            }
            WindowEvent::Occluded(occluded) => self.occluded = occluded,
            WindowEvent::Focused(false) => self.pointer.cancel(),
            WindowEvent::CursorMoved { position, .. } => {
                let at = (position.x as f32 / scale, position.y as f32 / scale);
                self.pointer.hover = Some(at);
                self.pointer.moved(at);
                self.pointer.scroll = 0.0;
            }
            WindowEvent::CursorLeft { .. } => self.pointer.hover = None,
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed => {
                    if let Some(at) = self.pointer.hover {
                        self.pointer.press(at);
                    }
                }
                ElementState::Released => self.pointer.release(),
            },
            WindowEvent::MouseWheel { delta, .. } => {
                self.wheel += match delta {
                    MouseScrollDelta::LineDelta(_, lines) => lines * 48.0,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / scale,
                };
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                self.key(&event);
            }
            WindowEvent::HoveredFile(_) => self.dropping = true,
            WindowEvent::HoveredFileCancelled => self.dropping = false,
            WindowEvent::DroppedFile(file) => {
                self.dropping = false;
                self.import(file);
            }
            WindowEvent::RedrawRequested => self.draw(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.done {
            event_loop.exit();
            return;
        }
        self.watch_game();
        self.watch_import();
        let shown = self.game.is_none() || self.store.keep_open;
        if shown && (!self.occluded || self.snapshots.is_some()) {
            let moving = self.snapshots.is_some()
                || (self.page == Page::Play && !self.store.still)
                || self.importing.is_some();
            let delay = if moving { 33 } else { 250 };
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + Duration::from_millis(delay),
            ));
            if let Some(w) = &self.window {
                w.request_redraw();
            }
        } else {
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + Duration::from_millis(250),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_actions_stay_on_screen_at_windows_window_sizes() {
        for (width, height) in [
            (1024.0, 640.0),
            (1200.0, 740.0),
            (1920.0, 1080.0),
            (3840.0, 2160.0),
        ] {
            let screen = Rect::new(0.0, 0.0, width, height);
            let home = Home::new(screen);
            for control in [home.title, home.version, home.play, home.selector] {
                assert!(
                    control.x >= 0.0 && control.y >= 0.0,
                    "{control:?} on {screen:?}"
                );
                assert!(
                    control.right() <= screen.right(),
                    "{control:?} on {screen:?}"
                );
                assert!(
                    control.bottom() <= screen.bottom(),
                    "{control:?} on {screen:?}"
                );
            }
            let (popover, rows) = home.popover(screen, 18);
            assert!(popover.x >= 0.0 && popover.y >= 0.0, "{popover:?}");
            assert!(popover.right() <= screen.right() && popover.bottom() <= screen.bottom());
            assert_eq!(rows.len(), 6);
            let visible = rows.len() - 1;
            for cursor in [0, 9, 17] {
                let first = menu_start(cursor, 18, visible);
                assert!(cursor >= first && cursor < first + visible);
            }
            assert_eq!(menu_start(18, 18, visible) + visible, 18);
        }
    }

    #[test]
    fn launcher_language_matches_the_selected_java_profile() {
        assert!(indonesian_options("lang:id_id\nkey_key.attack:SPACE"));
        assert!(!indonesian_options("lang:en_us\n"));
        assert_eq!(Language(true).text("Home", "Beranda"), "Beranda");
        assert_eq!(Language(false).text("Home", "Beranda"), "Home");
    }
}
