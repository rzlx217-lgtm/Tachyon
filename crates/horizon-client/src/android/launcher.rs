//! Tachyon's launcher: the wordmark, Play, the player's name and the touch
//! controls, drawn in the game's window before the game takes it over. The
//! first start unpacks the resources the APK carries.
use super::controls;
use super::install::{self, Paths, Task};
use super::jni;
use crate::tachyon::brand::{self, P};
use crate::tachyon::draw::{Face, Image, Rect, Renderer, decode_png, hex};
use crate::tachyon::fetch;
use crate::tachyon::ui::{CONTROL, GUTTER, Pointer, Ui};
use std::sync::Arc;
use std::time::Instant;
use winit::event::{TouchPhase, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::platform::android::activity::AndroidApp;
use winit::window::Window;

/// The task that installs an imported file.
const IMPORTING: &str = "Importing";
const ROW: f32 = 68.0;
const COVER: &[u8] = include_bytes!("../tachyon/hangar.png");
const WING: &[u8] = include_bytes!("../tachyon/wing.png");

#[derive(Clone, Copy)]
struct Language(bool);

impl Language {
    fn text(self, en: &'static str, id: &'static str) -> &'static str {
        if self.0 { id } else { en }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Play,
    Settings,
}

/// The player's name, as the soft keyboard types it.
struct Editing {
    text: String,
}

pub struct Launcher {
    app: AndroidApp,
    pub paths: Paths,
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    wing: Option<Image>,
    cover: Option<Image>,
    language: Language,
    pointer: Pointer,
    page: Page,
    scroll: f32,
    task: Option<Task>,
    /// The last task's failure or a message, until another starts.
    error: Option<String>,
    note: Option<String>,
    editing: Option<Editing>,
    /// The touch controls, kept in the game's horizon.txt.
    touch: bool,
    started: Instant,
    /// The game's last crash.
    crash: Option<String>,
    /// The last session's performance line (`tachyon-performance.txt`).
    performance: Option<String>,
    /// The player asked for Create: the download's question shows.
    /// A fetch (`fetch::ALL`) the player asked for, waiting for their yes.
    fetch_ask: Option<usize>,
    /// The display cutout's margins in pixels, asked again when the window changes.
    insets: Option<[f32; 4]>,
    /// Set by Play: the arguments the game starts with.
    pub play: Option<Vec<String>>,
    /// The emulator test's arguments (the intent extra `tachyon.smoke`,
    /// comma separated): the game starts with them once the resources are ready.
    smoke: Option<Vec<String>>,
}

/// The display cutout's margins in pixels: left, top, right, bottom.
fn insets() -> [f32; 4] {
    let mut insets = [0.0; 4];
    if let Some(text) = jni::platform("insets", "") {
        for (inset, value) in insets.iter_mut().zip(text.split(',')) {
            *inset = value.parse().unwrap_or(0.0);
        }
    }
    insets
}

fn image(renderer: &mut Renderer, png: &[u8]) -> Option<Image> {
    let (pixels, w, h) = decode_png(png)?;
    renderer.image(&pixels, w, h)
}

impl Launcher {
    pub fn new(app: AndroidApp, paths: Paths, crash: Option<String>) -> Self {
        let touch = horizon_client::ui_theme::preference(&paths.home, "touchControls")
            .is_none_or(|v| v != "false");
        let mut launcher = Self {
            app,
            paths,
            window: None,
            renderer: None,
            cover: None,
            wing: None,
            language: Language(
                jni::platform("language", "")
                    .is_some_and(|s| matches!(s.split('-').next(), Some("id" | "in"))),
            ),
            pointer: Pointer::default(),
            page: Page::Play,
            scroll: 0.0,
            task: None,
            error: None,
            note: None,
            editing: None,
            touch,
            started: Instant::now(),
            crash,
            performance: None,
            fetch_ask: None,
            insets: None,
            play: None,
            smoke: None,
        };
        launcher.smoke = jni::platform("intent_extra", "tachyon.smoke")
            .map(|text| text.split(',').map(str::to_owned).collect());
        launcher.performance =
            std::fs::read_to_string(launcher.paths.home.join("tachyon-performance.txt")).ok();
        if !install::up_to_date(&launcher.app, &launcher.paths) {
            launcher.unpack();
        }
        launcher
    }

    fn unpack(&mut self) {
        let (app, paths) = (self.app.clone(), self.paths.clone());
        self.error = None;
        self.task = Some(Task::spawn("Getting ready", move |report| {
            install::install(&app, &paths, report).map_err(|e| {
                match install::free_space(paths.root.parent().unwrap_or(&paths.root)) {
                    Some(free) if free < 1 << 30 => format!(
                        "{e}. Only {} MB are free on this phone: the resources need about 1 GB.",
                        free >> 20
                    ),
                    _ => e,
                }
            })
        }));
    }

    /// Installs the picked file into the game folder, off the UI's thread.
    fn import(&mut self, path: String, name: String) {
        if self.busy() {
            self.error = Some("Wait for the current task to finish, then import again.".into());
            return;
        }
        let home = self.paths.home.clone();
        self.error = None;
        self.note = None;
        self.task = Some(Task::spawn(IMPORTING, move |report| {
            let file = std::path::PathBuf::from(path);
            let result =
                crate::tachyon::import::import(&file, &name, &home, &|line| report.line(line));
            let _ = std::fs::remove_file(&file);
            report.line(result?.note);
            Ok(())
        }));
    }

    /// Gets Create from Modrinth into the game folder (the player said yes),
    /// off the UI's thread.
    fn get_fetch(&mut self, f: fetch::Fetch) {
        if self.busy() {
            self.error = Some("Wait for the current task to finish.".into());
            return;
        }
        let home = self.paths.home.clone();
        let cache = self.paths.root.join("cache");
        self.error = None;
        self.note = None;
        self.task = Some(Task::spawn(IMPORTING, move |report| {
            let result = fetch::get(&f, &home, &cache, &|line| report.line(line));
            report.line(result?.note);
            Ok(())
        }));
    }

    fn busy(&self) -> bool {
        self.task.is_some()
    }

    pub fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            match event_loop.create_window(Window::default_attributes().with_title(brand::NAME)) {
                Ok(w) => self.window = Some(Arc::new(w)),
                Err(e) => {
                    log::error!("Tachyon launcher: no window: {e}");
                    return;
                }
            }
        }
        if self.renderer.is_none()
            && let Some(window) = &self.window
        {
            match Renderer::new(window.clone()) {
                Ok(mut r) => {
                    self.wing = image(&mut r, WING);
                    self.cover = image(&mut r, COVER);
                    self.renderer = Some(r);
                }
                Err(e) => log::error!("Tachyon launcher: no renderer: {e}"),
            }
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// Whether the launcher has its window and draws in it: the game can
    /// only start then, as it needs the window's surface.
    pub fn on_screen(&self) -> bool {
        self.window.is_some() && self.renderer.is_some()
    }

    /// The window is going away (the app left the screen): the surface goes with it.
    pub fn suspended(&mut self) {
        self.renderer = None;
    }

    /// The window and renderer go to the game: the surface must be released first.
    pub fn hand_over(&mut self) -> Option<Arc<Window>> {
        self.renderer = None;
        jni::show_keyboard(false);
        self.window.take()
    }

    pub fn window_event(&mut self, event: WindowEvent) {
        let scale = self
            .window
            .as_ref()
            .map_or(1.0, |w| w.scale_factor() as f32);
        match event {
            WindowEvent::Resized(size) => {
                self.insets = None;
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
            WindowEvent::Touch(touch) => {
                let at = (
                    touch.location.x as f32 / scale,
                    touch.location.y as f32 / scale,
                );
                match touch.phase {
                    TouchPhase::Started => self.pointer.press(at),
                    TouchPhase::Moved => self.pointer.moved(at),
                    TouchPhase::Ended => self.pointer.release(),
                    TouchPhase::Cancelled => self.pointer.cancel(),
                }
            }
            WindowEvent::RedrawRequested => self.draw(),
            _ => {}
        }
    }

    /// A game that could not start.
    pub fn failed(&mut self, error: String) {
        self.error = Some(error);
    }

    /// Keyboard text for the name being edited, and the back gesture.
    fn typed(&mut self) {
        let typed = jni::take_typed();
        if typed.contains(&jni::Typed::Back) {
            if self.editing.take().is_some() {
                jni::show_keyboard(false);
            } else {
                self.page = Page::Play;
                self.scroll = 0.0;
            }
            return;
        }
        if self.editing.is_none() {
            return;
        }
        for t in typed {
            let Some(editing) = &mut self.editing else {
                return;
            };
            match t {
                jni::Typed::Back => {}
                jni::Typed::Text(text) => {
                    editing.text.extend(
                        text.chars()
                            .filter(|c| c.is_ascii_alphanumeric() || *c == '_'),
                    );
                    editing.text.truncate(16);
                }
                jni::Typed::Backspace => {
                    editing.text.pop();
                }
                jni::Typed::Enter => self.save_name(),
            }
        }
    }

    fn save_name(&mut self) {
        let Some(editing) = self.editing.take() else {
            return;
        };
        jni::show_keyboard(false);
        let name = editing.text.trim().to_owned();
        if !install::valid_name(&name) {
            self.error = Some(
                self.language
                    .text(
                        "Use 3–16 letters, numbers or _",
                        "Gunakan 3–16 huruf, angka atau _",
                    )
                    .into(),
            );
            return;
        }
        match install::set_player_name(&self.paths, &name) {
            Ok(()) => self.error = None,
            Err(e) => self.error = Some(format!("The name could not be saved: {e}")),
        }
    }

    pub fn about_to_wait(&mut self) {
        self.typed();
        if let Some(task) = &self.task {
            let progress = task.progress();
            if let Some(done) = progress.done {
                match done {
                    Err(e) => self.error = Some(e),
                    // An import's last line says what came in.
                    Ok(()) if task.what == IMPORTING => self.note = Some(progress.line),
                    Ok(()) => {}
                }
                self.task = None;
            }
        }
        match jni::take_picked() {
            Some(jni::Picked::File { path, name }) => self.import(path, name),
            Some(jni::Picked::Failed(why)) => self.error = Some(why),
            Some(jni::Picked::Cancelled) => self.note = None,
            None => {}
        }
        if !self.busy()
            && self.paths.prepared()
            && self.on_screen()
            && let Some(extra) = self.smoke.take()
        {
            log::info!("Tachyon launcher: smoke test, playing with {extra:?}");
            let mut args = install::game_args(&self.paths);
            args.extend(extra);
            self.play = Some(args);
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn draw(&mut self) {
        let Some(mut renderer) = self.renderer.take() else {
            return;
        };
        if self.insets.is_none() {
            self.insets = Some(insets());
        }
        let insets = self.insets.unwrap_or_default();
        let inset = |i: usize| insets[i] / renderer.scale;
        let margins = [
            inset(0).max(GUTTER),
            inset(1),
            inset(2).max(GUTTER),
            inset(3),
        ];
        let tap = std::mem::take(&mut self.pointer.tap);
        let scroll = std::mem::take(&mut self.pointer.scroll);
        self.scroll = (self.scroll + scroll).min(0.0);
        let tap_pointer = Pointer {
            down: self.pointer.down,
            tap,
            ..Pointer::default()
        };
        let result = renderer.frame(hex(P.page, 1.0), |c| {
            let mut ui = Ui::new(c, &tap_pointer);
            self.layout(&mut ui, margins);
        });
        if let Err(e) = result {
            log::warn!("Tachyon launcher: frame failed: {e}");
        }
        self.renderer = Some(renderer);
    }

    fn layout(&mut self, ui: &mut Ui, [left, top, right, bottom]: [f32; 4]) {
        let (w, h) = (ui.c.width, ui.c.height);
        let lang = self.language;
        let mut content = Rect::new(left, top + 64.0, w - left - right, h - top - bottom - 80.0);
        let split = content.w >= 580.0 && content.h >= 192.0 && self.page == Page::Play;
        if split {
            let width = (content.w * 0.42)
                .min(content.h * 1.52)
                .min(480.0)
                .max(204.0);
            let panel = Rect::new(left, content.y, width, content.h);
            self.flight_panel(ui, panel);
            content.x += width + 24.0;
            content.w -= width + 24.0;
        }
        ui.clip = Some(content);
        let mut start = content.y + self.scroll;
        if !split && self.page == Page::Play {
            self.flight_panel(ui, Rect::new(content.x, start, content.w, 200.0));
            start += 212.0;
        }
        let page_h = match self.page {
            Page::Play => self.play_page(ui, content, start),
            Page::Settings => self.settings_page(ui, content, start),
        };
        let overflow = (page_h - content.bottom()).max(0.0);
        self.scroll = self.scroll.max(-overflow);
        if overflow > 0.0 {
            let track = content.h.max(1.0);
            let thumb = (track * track / (track + overflow)).max(20.0);
            let y = content.y - self.scroll / overflow * (track - thumb);
            ui.c.rect(
                Rect::new(content.right() + 8.0, y, 3.0, thumb),
                1.5,
                hex(P.muted, 0.5),
            );
        }
        ui.clip = None;
        ui.c.rect(Rect::new(0.0, 0.0, w, content.y), 0.0, hex(P.page, 1.0));
        ui.c.rect(
            Rect::new(0.0, content.bottom(), w, bottom + 16.0),
            0.0,
            hex(P.page, 1.0),
        );
        if let Some(wing) = self.wing {
            ui.c.image(
                wing,
                Rect::new(left, top + 12.0, 36.0, 36.0),
                [0., 0., 1., 1.],
                [1.; 4],
            );
        }
        if w - left - right >= 352.0 {
            ui.text(
                left + 44.0,
                top + 16.0,
                brand::NAME,
                Face::Medium,
                21.0,
                hex(P.ink, 1.0),
            );
        }
        let mut x = content.right();
        for (page, label) in [
            (Page::Settings, lang.text("Settings", "Pengaturan")),
            (Page::Play, lang.text("Home", "Beranda")),
        ] {
            let tw = ui.c.measure(label, Face::Medium, 14.0) + 24.0;
            x -= tw;
            let r = Rect::new(x, top + 4.0, tw, CONTROL);
            if self.page == page {
                ui.c.rect(
                    Rect::new(x + 12.0, r.bottom() - 2.0, tw - 24.0, 2.0),
                    1.0,
                    hex(P.accent, 1.0),
                );
                for i in 0..3 {
                    ui.c.rect(
                        Rect::new(
                            x + tw - 9.0 - i as f32,
                            r.bottom() - 3.0 + i as f32,
                            3.0,
                            1.0,
                        ),
                        0.0,
                        hex(P.accent, 1.0),
                    );
                }
            }
            ui.centred(
                r,
                label,
                Face::Medium,
                14.0,
                hex(if self.page == page { P.ink } else { P.muted }, 1.0),
            );
            if ui.tapped(r) && self.page != page {
                self.page = page;
                self.scroll = 0.0;
                if self.editing.take().is_some() {
                    jni::show_keyboard(false);
                }
            }
            x -= 4.0;
        }
    }

    fn flight_panel(&mut self, ui: &mut Ui, r: Rect) {
        let lang = self.language;
        ui.c.rect(r, 16.0, hex(P.surface, 1.0));
        let art = Rect::new(r.x, r.y, r.w, r.h - 84.0);
        if let Some(image) = self.cover {
            let aspect = art.w / art.h;
            let width = (aspect / 1.6).min(1.0);
            let height = (1.6 / aspect).min(1.0);
            let u = (1.0 - width) * 0.46;
            let v = (1.0 - height) * 0.35;
            ui.c.image_in_frame(image, art, [u, v, u + width, v + height], r, 16.0, [1.; 4]);
        }
        let play = Rect::new(r.x + 12.0, r.bottom() - 60.0, r.w - 24.0, 48.0);
        let ready = self.paths.prepared() && !self.busy();
        let label = if self.busy() {
            lang.text("Preparing…", "Menyiapkan…")
        } else if ready {
            lang.text("Play", "Main")
        } else {
            lang.text("Retry", "Coba lagi")
        };
        let version = format!("Minecraft {}", horizon_core::VANILLA_VERSION);
        ui.text(
            play.x,
            play.y - 20.0,
            &version,
            Face::Mono,
            12.0,
            hex(P.ink_soft, 1.0),
        );
        if let Some(task) = &self.task {
            let progress = task.progress();
            ui.progress(
                Rect::new(r.x, art.bottom() - 4.0, r.w, 4.0),
                progress.fraction,
                self.started.elapsed().as_secs_f32(),
            );
            if let Some(f) = progress.fraction {
                let percent = format!("{:.0}%", f.clamp(0.0, 1.0) * 100.0);
                let width = ui.c.measure(&percent, Face::Mono, 12.0);
                ui.text(
                    play.right() - width,
                    play.y - 20.0,
                    &percent,
                    Face::Mono,
                    12.0,
                    hex(P.accent, 1.0),
                );
            }
        }
        if ui.button(play, label, true, !self.busy()) {
            if !ready {
                self.unpack();
                return;
            }
            if self.editing.is_some() {
                self.save_name();
                if self.error.is_some() {
                    return;
                }
            }
            self.play = Some(install::game_args(&self.paths));
        }
    }

    fn play_page(&mut self, ui: &mut Ui, r: Rect, mut y: f32) -> f32 {
        let lang = self.language;
        y = self.task_and_error(ui, r, y);
        if let Some(crash) = self.crash.clone() {
            let row = Rect::new(r.x, y, r.w, ROW);
            ui.c.rect(
                Rect::new(row.x - 10.0, row.y + row.h / 2.0 - 3.0, 6.0, 6.0),
                3.0,
                hex(P.danger, 1.0),
            );
            ui.row(
                row,
                0,
                lang.text("Previous crash", "Gangguan terakhir"),
                &crash,
                96.0,
            );
            if ui.row_button(row, lang.text("Dismiss", "Tutup"), false, true) {
                self.crash = None;
            }
            y += ROW;
        }
        // 01 the player's name.
        let row = Rect::new(r.x, y, r.w, ROW);
        let (name, detail) = match (&self.editing, install::player_name(&self.paths)) {
            (Some(e), _) => (
                format!("{}|", e.text),
                lang.text("3–16 letters, numbers or _", "3–16 huruf, angka atau _"),
            ),
            (None, Some(name)) => (
                name,
                lang.text("Offline and LAN profile", "Profil offline dan LAN"),
            ),
            (None, None) => (
                lang.text("Player name", "Nama pemain").to_owned(),
                lang.text(
                    "Set a name for your worlds and LAN",
                    "Pilih nama untuk dunia dan LAN",
                ),
            ),
        };
        ui.row(row, 1, &name, &detail, 90.0);
        if self.editing.is_some() {
            if ui.row_button(row, lang.text("Save", "Simpan"), true, true) {
                self.save_name();
            }
        } else if ui.row_button(row, lang.text("Edit", "Ubah"), false, true) {
            self.editing = Some(Editing {
                text: install::player_name(&self.paths).unwrap_or_default(),
            });
            jni::take_typed();
            self.scroll = 0.0;
            jni::show_keyboard(true);
        }
        y += ROW;
        // 02 the touch controls.
        let row = Rect::new(r.x, y, r.w, ROW);
        ui.row(
            row,
            2,
            lang.text("Touch controls", "Kontrol sentuh"),
            lang.text(
                "Show the joystick and buttons",
                "Tampilkan joystick dan tombol",
            ),
            48.0,
        );
        if let Some(on) = ui.switch(row, self.touch) {
            self.touch = on;
            set_preference(
                &self.paths.home,
                "touchControls",
                if on { "true" } else { "false" },
            );
        }
        y += ROW;
        // 03 the resources.
        let row = Rect::new(r.x, y, r.w, ROW);
        let detail = if self.paths.prepared() {
            lang.text("Installed on this phone", "Terpasang di perangkat ini")
        } else {
            lang.text("Unpacks on first launch", "Diekstrak saat pertama dibuka")
        };
        ui.row(
            row,
            3,
            lang.text("Game resources", "Sumber daya game"),
            detail,
            0.0,
        );
        y += ROW;
        // 04 bringing in worlds, packs and mods from the phone's files.
        let row = Rect::new(r.x, y, r.w, ROW * 1.5);
        ui.row(
            row,
            4,
            lang.text("Worlds, packs and mods", "Dunia, paket dan mod"),
            lang.text(
                "ZIP, HMOD or JAR. Java mods import content only.",
                "ZIP, HMOD atau JAR. Mod Java hanya mengimpor konten.",
            ),
            90.0,
        );
        if ui.row_button(row, lang.text("Import", "Impor"), false, !self.busy()) {
            self.note = Some(lang.text("Choose a file", "Pilih berkas").into());
            self.error = None;
            jni::pick_file();
        }
        y += ROW * 1.5;
        // 05 Create and 06 Create Aeronautics, from their own files on Modrinth
        // (their assets aren't Tachyon's to carry), after the player says yes.
        for (n, f) in fetch::ALL.into_iter().enumerate() {
            let row = Rect::new(r.x, y, r.w, ROW * 1.5);
            let asking = self.fetch_ask == Some(n);
            let size = f.size.div_ceil(1 << 20);
            let (detail, label) = if asking {
                (
                    format!(
                        "{} {size} MB {} Modrinth?",
                        lang.text("Download", "Unduh"),
                        lang.text("from", "dari")
                    ),
                    lang.text("Download", "Unduh"),
                )
            } else if fetch::installed(&f, &self.paths.home) {
                (
                    format!("{} · {}", lang.text("Installed", "Terpasang"), f.version),
                    lang.text("Reinstall", "Pasang lagi"),
                )
            } else {
                (format!("Modrinth · {size} MB"), lang.text("Get", "Pasang"))
            };
            let button = ui.button_width(label);
            ui.row(row, 5 + n, f.name, &detail, button);
            if ui.row_button(row, label, asking, !self.busy()) {
                if asking {
                    self.fetch_ask = None;
                    self.get_fetch(f);
                } else {
                    self.fetch_ask = Some(n);
                    self.note = None;
                }
            }
            y += ROW * 1.5;
        }
        // 06 how the last session ran, for reporting.
        if let Some(perf) = self.performance.clone() {
            let row = Rect::new(r.x, y, r.w, ROW * 1.5);
            ui.row(
                row,
                5 + fetch::ALL.len(),
                lang.text("Last session", "Sesi terakhir"),
                &perf,
                80.0,
            );
            if ui.row_button(row, lang.text("Copy", "Salin"), false, true) {
                jni::platform("clipboard_set", &perf);
                self.note = Some(
                    lang.text("Performance copied", "Data performa disalin")
                        .into(),
                );
            }
            y += ROW * 1.5;
        }
        y - self.scroll
    }

    fn task_and_error(&mut self, ui: &mut Ui, r: Rect, mut y: f32) -> f32 {
        if let Some(task) = &self.task {
            let progress = task.progress();
            let caption = if task.what == IMPORTING {
                self.language.text("Importing", "Mengimpor")
            } else {
                self.language.text("Preparing game", "Menyiapkan game")
            };
            ui.text(r.x, y, caption, Face::Medium, 14.0, hex(P.ink, 1.0));
            y += 24.0;
            let line = ui.c.fit(&progress.line, Face::Mono, 12.0, r.w);
            ui.text(r.x, y, &line, Face::Mono, 12.0, hex(P.muted, 1.0));
            y += 20.0;
            let t = self.started.elapsed().as_secs_f32();
            ui.progress(Rect::new(r.x, y, r.w, 3.0), progress.fraction, t);
            y += 16.0;
        }
        for (text, color) in [
            (self.note.clone(), P.ink_soft),
            (self.error.clone(), P.danger),
        ] {
            let Some(text) = text else {
                continue;
            };
            for line in ui.c.wrap(&text, Face::Regular, 13.0, r.w) {
                let line = ui.c.fit(&line, Face::Regular, 13.0, r.w);
                ui.text(r.x, y, &line, Face::Regular, 13.0, hex(color, 1.0));
                y += 20.0;
            }
            y += 8.0;
        }
        y
    }

    fn settings_page(&mut self, ui: &mut Ui, r: Rect, mut y: f32) -> f32 {
        let lang = self.language;
        y = self.task_and_error(ui, r, y);
        ui.text(
            r.x,
            y,
            lang.text("Controls and files", "Kontrol dan berkas"),
            Face::Medium,
            24.0,
            hex(P.ink, 1.0),
        );
        y += 44.0;
        ui.c.rule(r.x, y, r.w, hex(P.rule, 1.0));
        let mut index = 0;
        let mut next = |y: &mut f32| {
            index += 1;
            let row = Rect::new(r.x, *y, r.w, ROW);
            *y += ROW;
            (row, index)
        };
        // The control layout, and Zalith Launcher 2's layouts in and out.
        let (row, i) = next(&mut y);
        let layouts = controls::layouts(&self.paths.home);
        let current = controls::selected(&self.paths.home);
        let index = layouts
            .iter()
            .position(|(file, _)| *file == current)
            .unwrap_or(0);
        let name = layouts
            .get(index)
            .map_or("Default", |(_, name)| name.as_str());
        ui.row(
            row,
            i,
            lang.text("Control layout", "Tata letak kontrol"),
            &format!("{name} · {}/{}", index + 1, layouts.len()),
            112.0,
        );
        if ui.row_button(
            row,
            lang.text("Next", "Berikutnya"),
            false,
            layouts.len() > 1,
        ) {
            let (file, _) = &layouts[(index + 1) % layouts.len()];
            set_preference(&self.paths.home, "controlLayout", file);
        }
        let (row, i) = next(&mut y);
        let folder = self.paths.shared.join("controls");
        let import = lang.text("Import", "Impor");
        let export = lang.text("Export", "Ekspor");
        let import_w = ui.button_width(import);
        let export_w = ui.button_width(export);
        let narrow = r.w < 440.0;
        ui.row_ruleless(
            row,
            i,
            lang.text("Zalith layouts", "Tata letak Zalith"),
            &format!("JSON · {}", folder.display()),
            if narrow {
                0.0
            } else {
                import_w + export_w + 8.0
            },
        );
        let row = if narrow { next(&mut y).0 } else { row };
        ui.c.rule(row.x, row.bottom(), row.w, hex(P.rule, 1.0));
        let import_rect = Rect::new(
            row.right() - export_w - 8.0 - import_w,
            row.y + (row.h - CONTROL) / 2.0,
            import_w,
            CONTROL,
        );
        if ui.button(import_rect, import, false, true) {
            match controls::import(&folder, &self.paths.home) {
                Ok(0) => {
                    self.note = Some(format!(
                        "{} {}",
                        lang.text("No layouts in", "Tidak ada tata letak di"),
                        folder.display()
                    ))
                }
                Ok(n) => {
                    self.note = Some(format!(
                        "{n} {}",
                        lang.text("layouts imported", "tata letak diimpor")
                    ))
                }
                Err(e) => self.error = Some(e),
            }
        }
        if ui.row_button(row, export, false, true) {
            match controls::export(&self.paths.home, &folder) {
                Ok(file) => {
                    self.note = Some(format!(
                        "{} {}",
                        lang.text("Exported to", "Diekspor ke"),
                        file.display()
                    ))
                }
                Err(e) => self.error = Some(e),
            }
        }
        // Unpacking again, for resources that went missing.
        let (row, i) = next(&mut y);
        ui.row(
            row,
            i,
            lang.text("Resources", "Sumber daya"),
            lang.text("Restore missing game files", "Pulihkan berkas yang hilang"),
            124.0,
        );
        if ui.row_button(row, lang.text("Restore", "Pulihkan"), false, !self.busy()) {
            let _ = std::fs::remove_file(self.paths.root.join(".unpacked"));
            self.unpack();
            self.page = Page::Play;
            self.scroll = 0.0;
        }
        // About.
        let (row, i) = next(&mut y);
        ui.row(
            row,
            i,
            &format!("{} {}", brand::NAME, super::BUILD),
            &format!(
                "Horizon · Ludovic Marie · Android · MocLG · {}",
                brand::SOURCE
            ),
            0.0,
        );
        let (row, i) = next(&mut y);
        ui.row(
            row,
            i,
            lang.text("Not an official Minecraft product", "Bukan produk resmi Minecraft"),
            lang.text("Not approved by or associated with Mojang or Microsoft. For your own copy of Minecraft: Java Edition.", "Tidak disetujui atau berafiliasi dengan Mojang maupun Microsoft. Gunakan salinan Minecraft: Java Edition milik Anda."),
            0.0,
        );
        y - self.scroll
    }
}

/// One `key:value` line of the game's horizon.txt (`ui_theme::preference`).
fn set_preference(dir: &std::path::Path, key: &str, value: &str) {
    let path = dir.join("horizon.txt");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let mut lines: Vec<String> = text
        .lines()
        .filter(|l| l.split_once(':').is_none_or(|(k, _)| k.trim() != key))
        .map(str::to_owned)
        .collect();
    lines.push(format!("{key}:{value}"));
    let _ = std::fs::write(path, lines.join("\n") + "\n");
}
