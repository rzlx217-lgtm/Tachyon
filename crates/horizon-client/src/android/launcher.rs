//! Tachyon's launcher: the wordmark, Play, the player's name and the touch
//! controls, drawn in the game's window before the game takes it over. The
//! first start unpacks the resources the APK carries.
#[path = "scenery.rs"]
mod scenery;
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
const ICONS: &[u8] = include_bytes!("menu.png");
const WING: &[u8] = include_bytes!("../tachyon/wing.png");

#[derive(Clone, Copy)]
struct Language(bool);

impl Language {
    fn text(self, en: &'static str, id: &'static str) -> &'static str {
        if self.0 { id } else { en }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Page {
    Play,
    Mods,
    Settings,
    Profile,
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
    ship: Option<Image>,
    train: Option<Image>,
    title: Option<Image>,
    icons: Option<Image>,
    player: Option<String>,
    ready: bool,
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
    page_since: Instant,
    launching: bool,
    /// The game's last crash.
    crash: Option<String>,
    /// The last session's performance line (`tachyon-performance.txt`).
    performance: Option<String>,
    /// A fetch (`fetch::ALL`) the player asked for, waiting for their yes.
    fetch_ask: Option<usize>,
    /// The display cutout's margins in pixels, asked again when the window changes.
    insets: Option<[f32; 4]>,
    /// Set by Play: the arguments the game starts with.
    pub play: Option<Vec<String>>,
    /// The emulator test's arguments (the intent extra `tachyon.smoke`,
    /// comma separated): the game starts with them once the resources are ready.
    smoke: Option<Vec<String>>,
    /// The interactive emulator run taps the actual buttons before entering its world.
    smoke_ui: bool,
    targets_logged: bool,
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
            ship: None,
            train: None,
            wing: None,
            title: None,
            icons: None,
            player: None,
            ready: false,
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
            page_since: Instant::now(),
            launching: false,
            crash,
            performance: None,
            fetch_ask: None,
            insets: None,
            play: None,
            smoke: None,
            smoke_ui: jni::platform("intent_extra", "tachyon.smoke_ui").is_some(),
            targets_logged: false,
        };
        launcher.smoke = jni::platform("intent_extra", "tachyon.smoke")
            .map(|text| text.split(',').map(str::to_owned).collect());
        launcher.performance =
            std::fs::read_to_string(launcher.paths.home.join("tachyon-performance.txt")).ok();
        launcher.player = install::player_name(&launcher.paths);
        launcher.ready = install::up_to_date(&launcher.app, &launcher.paths);
        if !launcher.ready {
            launcher.unpack();
        }
        launcher
    }

    fn unpack(&mut self) {
        let (app, paths) = (self.app.clone(), self.paths.clone());
        self.ready = false;
        self.error = None;
        self.note = None;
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
                    self.cover = image(&mut r, scenery::SKY);
                    self.ship = image(&mut r, scenery::SHIP);
                    self.train = image(&mut r, scenery::TRAIN);
                    self.title = image(&mut r, scenery::TITLE);
                    self.icons = image(&mut r, ICONS);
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
        self.launching = false;
        self.error = Some(error);
    }

    /// Keyboard text for the name being edited, and the back gesture.
    fn typed(&mut self) {
        let typed = jni::take_typed();
        if typed.contains(&jni::Typed::Back) {
            if self.editing.take().is_some() {
                jni::show_keyboard(false);
            } else {
                self.navigate(Page::Play);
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
            Ok(()) => {
                self.player = Some(name);
                self.error = None;
            }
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
                    Ok(()) => self.ready = install::up_to_date(&self.app, &self.paths),
                }
                self.task = None;
                self.scroll = 0.0;
            }
        }
        match jni::take_picked() {
            Some(jni::Picked::File { path, name }) => self.import(path, name),
            Some(jni::Picked::Failed(why)) => self.error = Some(why),
            Some(jni::Picked::Cancelled) => self.note = None,
            None => {}
        }
        if !self.busy() && self.ready && self.on_screen() {
            if self.smoke.is_some() && !self.smoke_ui {
                self.launching = true;
            }
            if self.launching {
                // Present a loading frame before the synchronous game renderer creation.
                self.draw();
                let mut args = install::game_args(&self.paths);
                if let Some(extra) = self.smoke.take() {
                    log::info!("Tachyon launcher: smoke test, playing with {extra:?}");
                    args.extend(extra);
                }
                self.play = Some(args);
                return;
            }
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

    fn navigate(&mut self, page: Page) {
        if self.page != page {
            self.page_since = Instant::now();
            log::info!("Tachyon launcher: page {page:?}");
        }
        self.page = page;
        self.scroll = 0.0;
        self.fetch_ask = None;
        if self.editing.take().is_some() {
            jni::show_keyboard(false);
        }
    }

    fn icon(&self, ui: &mut Ui, index: usize, r: Rect) {
        if let Some(image) = self.icons {
            let u = index as f32 / 6.0;
            ui.c.image(image, r, [u, 0.0, u + 1.0 / 6.0, 1.0], [1.; 4]);
        }
    }

    fn smoke_target(&self, ui: &Ui, name: &str, r: Rect) {
        if self.smoke_ui
            && !self.targets_logged
            && self.smoke.is_some()
            && self.ready
            && self.page == Page::Play
        {
            let x = ((r.x + r.w * 0.5) * ui.c.scale).round() as u32;
            let y = ((r.y + r.h * 0.5) * ui.c.scale).round() as u32;
            log::info!("Tachyon launcher: target {name} {x},{y}");
        }
    }

    fn navigation(&mut self, ui: &mut Ui, bar: Rect) {
        let lang = self.language;
        let compact = bar.w < 510.0;
        let mut x = bar.x;
        if !compact && let Some(wing) = self.wing {
            ui.c.image(
                wing,
                Rect::new(x, bar.y + 8.0, 32.0, 32.0),
                [0., 0., 1., 1.],
                [1.; 4],
            );
            x += 48.0;
        }
        let avatar_only = bar.w < 425.0 && self.icons.is_some();
        let name = self
            .player
            .as_deref()
            .unwrap_or(lang.text("Profile", "Profil"));
        let name =
            ui.c.fit(name, Face::Medium, 14.0, (bar.w - 370.0).clamp(40.0, 156.0));
        let width = if avatar_only {
            48.0
        } else {
            ui.c.measure(&name, Face::Medium, 14.0) + 78.0
        };
        let profile = Rect::new(bar.right() - width, bar.y, width, CONTROL);
        let card = Rect::new(profile.x, bar.y + 4.0, width, 40.0);
        self.smoke_target(ui, "profile", profile);
        ui.c.rect(
            card,
            12.0,
            hex(0x102538, if ui.pressed(profile) { 0.98 } else { 0.72 }),
        );
        ui.c.ring(
            card,
            12.0,
            1.0,
            hex(
                if self.page == Page::Profile {
                    P.accent
                } else {
                    0x355069
                },
                1.0,
            ),
        );
        self.icon(
            ui,
            0,
            Rect::new(
                card.x + if avatar_only { 10.0 } else { 6.0 },
                card.y + 6.0,
                28.0,
                28.0,
            ),
        );
        if !avatar_only {
            ui.centred(
                Rect::new(card.x + 43.0, card.y, width - 78.0, 40.0),
                &name,
                Face::Medium,
                14.0,
                hex(P.ink, 1.0),
            );
            self.icon(
                ui,
                3,
                Rect::new(card.right() - 27.0, card.y + 10.0, 20.0, 20.0),
            );
        }
        if ui.tapped(profile) {
            self.navigate(if self.page == Page::Profile {
                Page::Play
            } else {
                Page::Profile
            });
        }
        let size = if bar.w < 312.0 { 12.0 } else { 14.0 };
        let labels = [
            (Page::Play, lang.text("Home", "Beranda")),
            (Page::Mods, lang.text("Mods", "Mod")),
            (Page::Settings, lang.text("Settings", "Pengaturan")),
        ];
        let widths = labels.map(|(_, label)| ui.c.measure(label, Face::Medium, size).max(CONTROL));
        let available = (profile.x - x - 8.0).max(1.0);
        let sum = widths.iter().sum::<f32>();
        let padding = ((available - sum) / 6.0).clamp(0.0, 14.0);
        let scale = (available / sum).min(1.0);
        let strip = Rect::new(x, bar.y + 4.0, sum * scale + padding * 6.0, 40.0);
        ui.c.rect(strip, 12.0, hex(0x081a2d, 0.72));
        ui.c.ring(strip, 12.0, 0.75, hex(0xb7d9ed, 0.19));
        for ((page, label), width) in labels.into_iter().zip(widths) {
            let r = Rect::new(x, bar.y, width * scale + 2.0 * padding, CONTROL);
            self.smoke_target(
                ui,
                match page {
                    Page::Play => "home",
                    Page::Mods => "mods",
                    _ => "settings",
                },
                r,
            );
            let active = self.page == page;
            if active || ui.pressed(r) {
                let tile = Rect::new(r.x + 3.0, r.y + 7.0, r.w - 6.0, 34.0);
                ui.c.rect(tile, 9.0, hex(P.accent, if active { 0.16 } else { 0.08 }));
            }
            let label = ui.c.fit(label, Face::Medium, size, r.w - 5.0);
            ui.centred(
                r,
                &label,
                Face::Medium,
                size,
                hex(if active { P.accent } else { 0xd1e1ec }, 1.0),
            );
            if ui.tapped(r) && !active {
                self.navigate(page);
            }
            x = r.right();
        }
    }

    fn layout(&mut self, ui: &mut Ui, [left, top, right, bottom]: [f32; 4]) {
        let (w, h) = (ui.c.width, ui.c.height);
        if w <= left + right || h <= top + bottom {
            return;
        }
        let screen = Rect::new(0.0, 0.0, w, h);
        let bar = Rect::new(left, top + 9.0, w - left - right, CONTROL);
        let content = Rect::new(
            left,
            bar.bottom() + 12.0,
            bar.w,
            (h - bottom - bar.bottom() - 24.0).max(1.0),
        );
        let t = self.started.elapsed().as_secs_f32();
        let scene = scenery::Scene::new(w, h, t);
        let rect = |[x, y, w, h]: [f32; 4]| Rect::new(x, y, w, h);
        for (image, area, alpha) in [
            (self.cover, scene.sky, 1.0),
            (self.train, scene.train, scene.train_alpha),
            (self.ship, scene.ship, 1.0),
        ] {
            if let Some(image) = image {
                ui.c.image(image, rect(area), [0., 0., 1., 1.], [1., 1., 1., alpha]);
            }
        }
        for (area, alpha) in scene.steam {
            ui.c.rect(rect(area), 0.0, hex(0xffdbc2, alpha));
        }
        if w < h * 1.8 {
            ui.c.gradient_across(screen, 0.0, hex(P.page, 0.75), hex(P.page, 0.0));
        }
        if self.launching || (!self.ready && self.busy()) {
            self.loading(ui, Rect::new(left, top, bar.w, h - top - bottom), t);
            return;
        }
        let fade = (1.0 - self.page_since.elapsed().as_secs_f32() / 0.24)
            .max(0.0)
            .powi(3);
        if self.page == Page::Play {
            self.scroll = 0.0;
            self.flight_panel(ui, content);
        } else {
            let width = (content.w * 0.69).max(510.0).min(670.0).min(content.w);
            let panel = Rect::new(left, content.y, width, content.h);
            ui.c.gradient(panel, 16.0, hex(0x0e2438, 0.90), hex(0x071626, 0.95));
            ui.c.ring(panel, 16.0, 0.8, hex(0xb7d9ed, 0.22));
            let pad = if width < 440.0 { 12.0 } else { 20.0 };
            let r = Rect::new(
                panel.x + pad,
                panel.y + 12.0,
                (panel.w - 2.0 * pad).max(1.0),
                (panel.h - 24.0).max(1.0),
            );
            ui.c.begin_scroll(r);
            ui.clip = Some(r);
            let start = self.task_and_error(ui, r, r.y + self.scroll);
            let end = match self.page {
                Page::Mods => self.mods_page(ui, r, start),
                Page::Settings => self.settings_page(ui, r, start),
                Page::Profile => self.profile_page(ui, r, start),
                Page::Play => unreachable!(),
            };
            ui.clip = None;
            ui.c.end_scroll();
            let overflow = (end - r.bottom()).max(0.0);
            self.scroll = self.scroll.max(-overflow);
            if overflow > 0.0 {
                let thumb = (r.h * r.h / (r.h + overflow)).max(20.0);
                let y = r.y - self.scroll / overflow * (r.h - thumb);
                ui.c.rect(
                    Rect::new(panel.right() - 8.0, y, 3.0, thumb),
                    1.5,
                    hex(P.accent, 0.56),
                );
            }
        }
        ui.c.rect(screen, 0.0, hex(P.page, fade * 0.55));
        self.navigation(ui, bar);
        if self.ready && self.page == Page::Play && self.smoke_ui {
            self.targets_logged = true;
        }
    }

    fn loading(&self, ui: &mut Ui, safe: Rect, t: f32) {
        let lang = self.language;
        let pad = (safe.w * 0.03).min(28.0);
        let x = safe.x + pad;
        let width = safe.w - 2.0 * pad;
        let bar = Rect::new(x, safe.bottom() - 40.0, width, 5.0);
        let title_w = (width * 0.44)
            .min(394.0)
            .min((safe.h - 98.0).max(0.0) * 3.1);
        if title_w > 0.0
            && let Some(title) = self.title
        {
            let y = safe.y + (safe.h - 84.0 - title_w / 3.1) * 0.49;
            ui.c.image(
                title,
                Rect::new(x, y, title_w, title_w / 3.1),
                [0., 0., 1., 1.],
                [1.; 4],
            );
        }
        let shade = Rect::new(0.0, bar.y - 104.0, ui.c.width, ui.c.height - bar.y + 104.0);
        ui.c.gradient(shade, 0.0, hex(P.page, 0.0), hex(P.page, 0.99));
        let progress = self.task.as_ref().map(Task::progress);
        let fraction = progress.as_ref().and_then(|p| p.fraction);
        let stage = if self.launching {
            lang.text("Starting game", "Memulai game")
        } else {
            match progress.as_ref().map(|p| p.line.as_str()) {
                Some("Unpacking Tachyon's mods") => lang.text("Installing mods", "Memasang mod"),
                Some("Refreshing Create assets") => {
                    lang.text("Preparing Create", "Menyiapkan Create")
                }
                _ => lang.text("Preparing game files", "Menyiapkan berkas game"),
            }
        };
        let label = ui.c.fit(stage, Face::Medium, 16.0, width - 55.0);
        ui.text(x, bar.y - 29.0, &label, Face::Medium, 16.0, hex(P.ink, 1.0));
        if let Some(f) = fraction {
            let percent = format!("{:.0}%", f.clamp(0.0, 1.0) * 100.0);
            let tw = ui.c.measure(&percent, Face::Mono, 15.0);
            ui.text(
                bar.right() - tw,
                bar.y - 28.0,
                &percent,
                Face::Mono,
                15.0,
                hex(P.accent, 1.0),
            );
        }
        ui.progress(bar, fraction, t);
    }

    fn flight_panel(&mut self, ui: &mut Ui, r: Rect) {
        let lang = self.language;
        let wide = r.w >= 340.0 && r.w > r.h * 1.05;
        let width = if wide {
            (r.w * 0.37).clamp(172.0, 350.0).min(r.w * 0.46)
        } else {
            r.w.min(270.0)
        };
        let cx = if wide {
            r.x + r.w * 0.235
        } else {
            r.x + r.w * 0.5
        };
        let status =
            self.busy() || self.error.is_some() || self.note.is_some() || self.crash.is_some();
        let extra = if status { CONTROL + 6.0 } else { 0.0 };
        let gap = (r.h * 0.057).clamp(5.0, 22.0);
        let remaining = r.h - 78.0 - extra - 2.0 * gap;
        let limit = if wide { r.w * 0.48 } else { r.w };
        let title_w = (width * 1.14).min(limit).min(remaining.max(0.0) * 3.1);
        let title_h = title_w / 3.1;
        let y = r.y + ((remaining - title_h) * if wide { 0.40 } else { 0.97 }).max(0.0);
        if !wide {
            ui.c.gradient(
                Rect::new(0.0, y - 30.0, ui.c.width, r.bottom() - y + 48.0),
                0.0,
                hex(P.page, 0.0),
                hex(P.page, 0.94),
            );
        }
        let title = Rect::new(cx - title_w / 2.0, y, title_w, title_h);
        if title_w >= 135.0
            && let Some(image) = self.title
        {
            ui.c.image(image, title, [0., 0., 1., 1.], [1.; 4]);
        } else if title_h > 16.0 {
            ui.centred(
                title,
                brand::NAME,
                Face::Medium,
                title_h.min(32.0),
                hex(P.ink, 1.0),
            );
        }
        let version = format!(
            "Minecraft {}  ·  Java Edition",
            horizon_core::VANILLA_VERSION
        );
        let meta = Rect::new(cx - width / 2.0, title.bottom() + gap, width, 18.0);
        let font_size = if width < 190.0 { 11.0 } else { 13.0 };
        let version = ui.c.fit(&version, Face::Medium, font_size, width);
        ui.centred(meta, &version, Face::Medium, font_size, hex(0xd1e2ef, 1.0));
        let play = Rect::new(meta.x, meta.bottom() + gap, width, CONTROL);
        self.smoke_target(ui, "play", play);
        let label = if self.busy() {
            if self.task.as_ref().is_some_and(|t| t.what == IMPORTING) {
                lang.text("Importing…", "Mengimpor…")
            } else {
                lang.text("Preparing…", "Menyiapkan…")
            }
        } else if self.ready {
            lang.text("Play", "Main")
        } else {
            lang.text("Retry", "Coba lagi")
        };
        let pressed = ui.pressed(play) && !self.busy();
        let mut face = play;
        if !pressed && !self.busy() {
            ui.c.glow(play, 10.0, hex(P.accent, 0.14), 10.0);
        }
        ui.c.rect(
            Rect::new(face.x, face.y + 4.0, width, face.h),
            9.0,
            hex(0x107979, 1.0),
        );
        if pressed {
            face.y += 3.0;
        }
        ui.c.gradient(face, 9.0, hex(0x87ffe0, 1.0), hex(0x43dac9, 1.0));
        ui.c.ring(face, 9.0, 1.0, hex(0xc4ffed, 0.7));
        let icon = self.icons.is_some() && !self.busy() && self.ready;
        if icon {
            let tw = ui.c.measure(label, Face::Medium, 19.0);
            self.icon(
                ui,
                1,
                Rect::new(cx - tw / 2.0 - 16.0, face.y + 12.0, 24.0, 24.0),
            );
            face.x += 12.0;
        }
        ui.centred(face, label, Face::Medium, 19.0, hex(0x062e36, 1.0));
        if let Some(task) = &self.task {
            let progress = task.progress();
            ui.progress(
                Rect::new(play.x, play.bottom() + 12.0, width, 4.0),
                progress.fraction,
                self.started.elapsed().as_secs_f32(),
            );
            let mut summary = progress.line;
            if let Some(f) = progress.fraction {
                summary = format!("{:.0}%  {summary}", f.clamp(0.0, 1.0) * 100.0);
            }
            let text = ui.c.fit(&summary, Face::Regular, 12.0, width);
            ui.text(
                play.x,
                play.bottom() + 20.0,
                &text,
                Face::Regular,
                12.0,
                hex(P.ink, 1.0),
            );
        } else if self.error.is_some() || self.note.is_some() || self.crash.is_some() {
            let msg = self
                .error
                .as_deref()
                .or(self.note.as_deref())
                .unwrap_or(lang.text("Previous crash", "Gangguan terakhir"));
            let line = ui.c.fit(msg, Face::Medium, 13.0, width - 22.0);
            let notification = Rect::new(play.x, play.bottom() + 5.0, width, CONTROL);
            let color = if self.error.is_some() || self.crash.is_some() {
                P.danger
            } else {
                P.ink
            };
            ui.centred(
                notification,
                &format!("{line}  ›"),
                Face::Medium,
                13.0,
                hex(color, 1.0),
            );
            if ui.tapped(notification) {
                self.navigate(Page::Profile);
            }
        }
        if !self.busy() && ui.tapped(play) {
            if self.ready {
                self.launching = true;
            } else {
                self.unpack();
            }
        }
        if wide {
            let import = lang.text("Import file", "Impor berkas");
            let iw = ui.button_width(import) + 18.0;
            let button = Rect::new(r.right() - iw, r.bottom() - CONTROL, iw, CONTROL);
            ui.c.rect(
                button,
                10.0,
                hex(0x0c2236, if ui.pressed(button) { 0.97 } else { 0.74 }),
            );
            ui.c.ring(button, 10.0, 1.0, hex(0x86b6c8, 0.5));
            self.icon(
                ui,
                2,
                Rect::new(button.x + 10.0, button.y + 12.0, 24.0, 24.0),
            );
            let mut label = button;
            label.x += 12.0;
            ui.centred(
                label,
                import,
                Face::Medium,
                14.0,
                hex(P.ink, if self.busy() { 0.5 } else { 1.0 }),
            );
            if !self.busy() && ui.tapped(button) {
                self.choose_file();
            }
        }
    }

    fn choose_file(&mut self) {
        self.note = Some(self.language.text("Choose a file", "Pilih berkas").into());
        self.error = None;
        jni::pick_file();
    }

    fn profile_page(&mut self, ui: &mut Ui, r: Rect, mut y: f32) -> f32 {
        let lang = self.language;
        ui.text(
            r.x,
            y,
            lang.text("Player profile", "Profil pemain"),
            Face::Medium,
            24.0,
            hex(P.ink, 1.0),
        );
        y += 40.0;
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
        let (name, detail) = match (&self.editing, self.player.clone()) {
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
                text: self.player.clone().unwrap_or_default(),
            });
            jni::take_typed();
            self.scroll = 0.0;
            jni::show_keyboard(true);
        }
        y += ROW;
        self.session_info(ui, r, y)
    }

    fn controls_row(&mut self, ui: &mut Ui, r: Rect, y: f32) -> f32 {
        let lang = self.language;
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
        y + ROW
    }

    fn session_info(&mut self, ui: &mut Ui, r: Rect, mut y: f32) -> f32 {
        let lang = self.language;
        let row = Rect::new(r.x, y, r.w, ROW);
        let detail = if self.ready {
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
        if let Some(perf) = self.performance.clone() {
            let row = Rect::new(r.x, y, r.w, ROW * 1.5);
            ui.row(
                row,
                4,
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
                self.scroll = 0.0;
            }
            y += ROW * 1.5;
        }
        y - self.scroll
    }

    fn mods_page(&mut self, ui: &mut Ui, r: Rect, mut y: f32) -> f32 {
        let lang = self.language;
        ui.text(
            r.x,
            y,
            lang.text("Mods and packs", "Mod dan paket"),
            Face::Medium,
            24.0,
            hex(P.ink, 1.0),
        );
        y += 40.0;
        let row_h = if r.w < 440.0 { ROW * 1.5 } else { ROW + 8.0 };
        let row = Rect::new(r.x, y, r.w, row_h);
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
            self.choose_file();
        }
        y += row_h;
        // 05 Create and 06 Create Aeronautics, from their own files on Modrinth
        // (their assets aren't Tachyon's to carry), after the player says yes.
        for (n, f) in fetch::ALL.into_iter().enumerate() {
            let row = Rect::new(r.x, y, r.w, row_h);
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
            let mut text_row = row;
            if r.w >= 440.0 {
                self.icon(
                    ui,
                    4 + n,
                    Rect::new(row.x, row.y + (row_h - 42.0) * 0.5, 42.0, 42.0),
                );
                text_row.x += 54.0;
                text_row.w -= 54.0;
            }
            ui.row(text_row, 5 + n, f.name, &detail, button);
            if ui.row_button(row, label, asking, !self.busy()) {
                if asking {
                    self.fetch_ask = None;
                    self.get_fetch(f);
                } else {
                    self.fetch_ask = Some(n);
                    self.note = None;
                }
            }
            y += row_h;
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
        y = self.controls_row(ui, r, y);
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
            self.navigate(Page::Play);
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
