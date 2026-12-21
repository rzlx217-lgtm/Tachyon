//! The game menu, after Zalith Launcher 2's floating ball: a ball over the
//! game that drags anywhere and, tapped, opens the menu (the layout editor,
//! gestures, the gyroscope, the controls' opacity, the keyboard).
use super::widgets::{self, Hits, TEXT};
use super::*;
use crate::lang::get_or;
use crate::ui_theme::{Face, color};
use crate::{tachyon_touch, touch};

/// The player's touch settings the menu changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// A tap on the world uses, a hold attacks (Zalith's gesture control).
    pub gestures: bool,
    pub gyroscope: bool,
    /// The controls' opacity, 0..1.
    pub opacity: f32,
    pub controls_hidden: bool,
    /// The controls' size; none fits the layout to the screen.
    pub size: Option<f32>,
    /// The size Auto picked, to show.
    pub fitted: f32,
    /// GUI scales past vanilla's largest (Horizon's, off by default).
    pub larger_interface: bool,
    /// Vanilla's `debugGuiScale`: -1 the GUI's, 0 half the largest, else a scale.
    pub debug_scale: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    Starling(StarlingChoice),
    /// Switch the active touch engine.
    Engine,
    /// The Bedrock-style controls' scheme: joystick or D-pad, crosshair or tap.
    Scheme,
    EditControls,
    EditBedrock,
    BedrockMouse,
    Gestures,
    Gyroscope,
    Opacity,
    HideControls,
    Size,
    Interface,
    DebugSize,
    /// Orbital Laser's laser wheel (`/orbital wheel`), which R opens on a keyboard.
    OrbitalWheel,
    Keyboard,
    Pause,
    Close,
}

pub enum Profile<'a> {
    Zalith,
    Bedrock(&'a tachyon_touch::Settings),
    Starling(&'a touch::Settings),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StarlingChoice {
    LeftHanded,
    Offhand,
    ButtonSize,
    VirtualMouse,
}

impl StarlingChoice {
    pub fn apply(self, settings: &mut touch::Settings) {
        match self {
            Self::LeftHanded => settings.left_handed = !settings.left_handed,
            Self::Offhand => settings.offhand_button = !settings.offhand_button,
            Self::VirtualMouse => settings.virtual_mouse_enabled = !settings.virtual_mouse_enabled,
            Self::ButtonSize => {
                settings.button_scale = [0.8, 0.9, 1.0, 1.1, 1.2, 1.3]
                    .into_iter()
                    .find(|&size| size > settings.button_scale + 0.001)
                    .unwrap_or(0.8);
            }
        }
    }
}

fn scheme_index<T: PartialEq>(mode: T, split: bool, schemes: &[(T, bool, &str)]) -> Option<usize> {
    schemes
        .iter()
        .position(|(m, s, _)| mode == *m && *s == split)
}

pub fn next_scheme<T: Copy + PartialEq>(
    mode: T,
    split: bool,
    schemes: &[(T, bool, &str); 4],
) -> (T, bool) {
    let i = scheme_index(mode, split, schemes).map_or(0, |i| (i + 1) % schemes.len());
    (schemes[i].0, schemes[i].1)
}

fn scheme_label<T: PartialEq>(mode: T, split: bool, schemes: &[(T, bool, &str); 4]) -> String {
    let i = scheme_index(mode, split, schemes).unwrap_or(0);
    get_or(&format!("tachyon.touch.scheme.{i}"), schemes[i].2)
}

pub struct Menu {
    /// The ball's centre as a share of the screen.
    pub ball: (f32, f32),
    pub open: bool,
    hits: Hits<Choice>,
    /// A finger on the ball: where it landed, and whether it dragged.
    on_ball: Option<(u64, (f32, f32), bool)>,
    pending: Option<(u64, Choice)>,
}

fn inset(r: Rect, pad: f32) -> Rect {
    Rect {
        x: r.x + pad,
        y: r.y + pad,
        w: r.w - 2. * pad,
        h: r.h - 2. * pad,
    }
}

impl Menu {
    pub fn new(ball: (f32, f32)) -> Self {
        Self {
            ball,
            open: false,
            hits: Hits::new(),
            on_ball: None,
            pending: None,
        }
    }

    fn ball_disc(&self, screen: Screen) -> (f32, f32, f32) {
        (
            self.ball.0 * screen.width,
            self.ball.1 * screen.height,
            20.0 * screen.density,
        )
    }

    /// Whether the menu takes a finger landing at `at`.
    pub fn down(&mut self, finger: u64, at: (f32, f32), screen: Screen) -> bool {
        let (x, y, r) = self.ball_disc(screen);
        // The sheet is above the ball, even when it was dragged to the centre.
        if self.open
            && let Some(choice) = self.hits.at(at)
        {
            if self.pending.is_none() {
                self.pending = Some((finger, choice));
            }
            return true;
        }
        if (at.0 - x).hypot(at.1 - y) <= r * 1.3 {
            self.on_ball = Some((finger, at, false));
            return true;
        }
        self.open
    }

    pub fn moved(&mut self, finger: u64, at: (f32, f32), screen: Screen) {
        if let Some((f, start, dragged)) = &mut self.on_ball
            && *f == finger
        {
            if !*dragged && (at.0 - start.0).hypot(at.1 - start.1) > 8.0 * screen.density {
                *dragged = true;
            }
            if *dragged {
                self.ball = (
                    (at.0 / screen.width).clamp(0.02, 0.98),
                    (at.1 / screen.height).clamp(0.03, 0.97),
                );
            }
        }
    }

    /// The choice a lifted finger made, if any. A tap on the ball opens or closes the menu.
    pub fn up(&mut self, finger: u64, at: (f32, f32)) -> Option<Choice> {
        if let Some((f, _, dragged)) = self.on_ball
            && f == finger
        {
            self.on_ball = None;
            if !dragged {
                self.open = !self.open;
            }
            return None;
        }
        let (f, choice) = self.pending?;
        if f != finger {
            return None;
        }
        self.pending = None;
        (f == finger && self.hits.at(at) == Some(choice)).then_some(choice)
    }

    pub fn holds(&self, finger: u64) -> bool {
        self.on_ball.is_some_and(|(f, _, _)| f == finger)
            || self.pending.is_some_and(|(f, _)| f == finger)
    }

    /// Cancellation is not an up: it never toggles the ball or accepts a choice.
    pub fn cancel(&mut self) {
        self.on_ball = None;
        self.pending = None;
    }

    pub fn draw(
        &mut self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        screen: Screen,
        settings: Settings,
        profile: Profile<'_>,
    ) {
        let mut ui = Ui::new(atlas, batch, (0.0, 0.0));
        self.hits.clear();
        let d = screen.density;
        let (x, y, r) = self.ball_disc(screen);
        let half = r * 0.75;
        let handle = Rect {
            x: x - half,
            y: y - half,
            w: 2. * half,
            h: 2. * half,
        };
        let lit = self.on_ball.is_some() || self.open;
        widgets::plate(&mut ui, handle, 2. * d, color::hex(0x0e1011, 174));
        ui.border_px(
            handle.x.round(),
            handle.y.round(),
            (x + half).round(),
            (y + half).round(),
            [2. * d; 4],
            d.round().max(1.),
            if lit {
                color::hex(0xaff47b, 255)
            } else {
                color::hex(0xe3e6e3, 165)
            },
        );
        // The handle stays draggable at its original touch radius.
        let u = (half / 5.).round().max(1.);
        let (x, y) = (x.round(), y.round());
        let ink = if lit {
            color::hex(0xaff47b, 255)
        } else {
            color::hex(0xffffff, 215)
        };
        widgets::plate(
            &mut ui,
            Rect {
                x: x - 3. * u,
                y: y - 3. * u,
                w: 6. * u,
                h: 2. * u,
            },
            0.,
            ink,
        );
        widgets::plate(
            &mut ui,
            Rect {
                x: x - u,
                y: y - u,
                w: 2. * u,
                h: 4. * u,
            },
            0.,
            ink,
        );
        if self.open {
            let toggle = |name: String, enabled: bool| {
                let value = if enabled {
                    get_or("options.on", "On")
                } else {
                    get_or("options.off", "Off")
                };
                format!("{name}  {value}")
            };
            let percent = |name: String, value: f32| format!("{name}  {:.0}%", value * 100.0);
            let mut items = Vec::with_capacity(16);
            let engine = match profile {
                Profile::Zalith => "Zalith",
                Profile::Bedrock(_) => "Bedrock",
                Profile::Starling(_) => "Starling",
            };
            items.push((
                format!("{}  {engine}", get_or("tachyon.touch.controls", "Controls")),
                Choice::Engine,
            ));
            match profile {
                Profile::Starling(s) => {
                    use StarlingChoice::*;
                    items.push((
                        scheme_label(s.mode, s.split_controls, &touch::Mode::SCHEMES),
                        Choice::Scheme,
                    ));
                    items.push((
                        percent(
                            get_or("tachyon.touch.buttons", "Button size"),
                            s.button_scale,
                        ),
                        Choice::Starling(ButtonSize),
                    ));
                    items.push((
                        toggle(get_or("tachyon.touch.left", "Left-handed"), s.left_handed),
                        Choice::Starling(LeftHanded),
                    ));
                    items.push((
                        toggle(
                            get_or("tachyon.touch.offhand", "Offhand button"),
                            s.offhand_button,
                        ),
                        Choice::Starling(Offhand),
                    ));
                    items.push((
                        toggle(
                            get_or("tachyon.touch.mouse", "Virtual mouse"),
                            s.virtual_mouse_enabled,
                        ),
                        Choice::Starling(VirtualMouse),
                    ));
                }
                Profile::Bedrock(s) => {
                    items.push((
                        scheme_label(s.mode, s.split_controls, &tachyon_touch::Mode::SCHEMES),
                        Choice::Scheme,
                    ));
                    items.push((
                        get_or("tachyon.touch.edit", "Edit controls"),
                        Choice::EditBedrock,
                    ));
                    items.push((
                        toggle(
                            get_or("tachyon.touch.mouse", "Virtual mouse"),
                            s.virtual_mouse,
                        ),
                        Choice::BedrockMouse,
                    ));
                }
                Profile::Zalith => {
                    items.push((
                        get_or("tachyon.touch.edit", "Edit controls"),
                        Choice::EditControls,
                    ));
                    let name = get_or("tachyon.touch.size", "Controls size");
                    let size = match settings.size {
                        None => percent(
                            format!("{}  {}", name, get_or("options.generic_value.auto", "Auto")),
                            settings.fitted,
                        ),
                        Some(size) => percent(name, size),
                    };
                    items.push((size, Choice::Size));
                    items.push((
                        toggle(
                            get_or("tachyon.touch.gestures", "Gestures"),
                            settings.gestures,
                        ),
                        Choice::Gestures,
                    ));
                }
            }
            let debug = match settings.debug_scale {
                -1 => get_or("tachyon.touch.match", "Match GUI"),
                0 => get_or("tachyon.touch.default", "Default"),
                n => n.to_string(),
            };
            items.extend([
                (
                    percent(get_or("tachyon.touch.opacity", "Opacity"), settings.opacity),
                    Choice::Opacity,
                ),
                (
                    toggle(
                        get_or("tachyon.touch.gyroscope", "Gyroscope"),
                        settings.gyroscope,
                    ),
                    Choice::Gyroscope,
                ),
                (
                    toggle(
                        get_or("tachyon.touch.large", "Larger interface"),
                        settings.larger_interface,
                    ),
                    Choice::Interface,
                ),
                (
                    format!("{}  {debug}", get_or("tachyon.touch.debug", "Debug scale")),
                    Choice::DebugSize,
                ),
                (
                    if settings.controls_hidden {
                        get_or("tachyon.touch.show", "Show controls")
                    } else {
                        get_or("tachyon.touch.hide", "Hide controls")
                    },
                    Choice::HideControls,
                ),
                (
                    get_or("tachyon.touch.wheel", "Orbital Laser wheel"),
                    Choice::OrbitalWheel,
                ),
                (
                    get_or("tachyon.touch.keyboard", "Keyboard"),
                    Choice::Keyboard,
                ),
                (get_or("tachyon.touch.pause", "Pause"), Choice::Pause),
                (get_or("gui.close", "Close"), Choice::Close),
            ]);
            let rows = items.len().div_ceil(2);
            let d = d
                .min(screen.width / 580.0)
                .min(screen.height / (60.0 + 44.0 * rows as f32));
            let w = 560.0 * d;
            let row = 44.0 * d;
            let h = row * rows as f32 + 44.0 * d;
            let p = Rect {
                x: (screen.width - w) / 2.0,
                y: (screen.height - h) / 2.0,
                w,
                h,
            };
            let font_scale = d / ui.density;
            let black = color::hex(0x101212, 255);
            let green = color::hex(0x87d45a, 255);
            widgets::plate(
                &mut ui,
                Rect {
                    x: 0.,
                    y: 0.,
                    w: screen.width,
                    h: screen.height,
                },
                0.,
                color::hex(0x000000, 95),
            );
            widgets::plate(&mut ui, p, 0., black);
            widgets::plate(&mut ui, inset(p, 2. * d), 0., color::hex(0x303432, 250));
            let header = Rect {
                x: p.x + 2. * d,
                y: p.y + 2. * d,
                w: p.w - 4. * d,
                h: 30. * d,
            };
            widgets::plate(&mut ui, header, 0., color::hex(0x1b1d1c, 255));
            let title = get_or("tachyon.touch.title", "Touch controls");
            let title_size = 16. * font_scale;
            let fit = ((header.w - 30. * d)
                / widgets::text_width(&ui, title_size, Face::SemiBold, &title).max(1.))
            .min(1.);
            widgets::centred(
                &mut ui,
                header,
                title_size * fit,
                Face::SemiBold,
                TEXT,
                &title,
            );
            let column = (p.w - 30.0 * d) / 2.0;
            for (n, (label, choice)) in items.into_iter().enumerate() {
                let close = choice == Choice::Close;
                let pressed = self.pending.is_some_and(|(_, c)| c == choice);
                let b = Rect {
                    x: p.x + 12.0 * d + (n % 2) as f32 * (column + 6.0 * d),
                    y: p.y + 38.0 * d + (n / 2) as f32 * row,
                    w: if close { w - 24.0 * d } else { column },
                    h: row - 6.0 * d,
                };
                let enabled = match (&profile, choice) {
                    (Profile::Starling(s), Choice::Starling(StarlingChoice::LeftHanded)) => {
                        Some(s.left_handed)
                    }
                    (Profile::Starling(s), Choice::Starling(StarlingChoice::Offhand)) => {
                        Some(s.offhand_button)
                    }
                    (Profile::Starling(s), Choice::Starling(StarlingChoice::VirtualMouse)) => {
                        Some(s.virtual_mouse_enabled)
                    }
                    (_, Choice::Gyroscope) => Some(settings.gyroscope),
                    (_, Choice::Interface) => Some(settings.larger_interface),
                    (_, Choice::Gestures) => Some(settings.gestures),
                    _ => None,
                };
                let primary = close || pressed;
                let depth = if pressed { 0. } else { 3. * d };
                widgets::plate(&mut ui, b, 0., black);
                let inner = inset(b, 1.5 * d);
                widgets::plate(
                    &mut ui,
                    inner,
                    0.,
                    color::hex(if primary { 0x215812 } else { 0x575b58 }, 255),
                );
                let face = Rect {
                    h: inner.h - depth,
                    ..inner
                };
                widgets::plate(
                    &mut ui,
                    face,
                    0.,
                    color::hex(if primary { 0x4a9525 } else { 0xd6d8d5 }, 255),
                );
                widgets::plate(
                    &mut ui,
                    Rect { h: 1.5 * d, ..face },
                    0.,
                    if primary {
                        green
                    } else {
                        color::hex(0xffffff, 255)
                    },
                );
                if let Some(on) = enabled {
                    let mark = Rect {
                        x: face.x + 8. * d,
                        y: face.y + face.h * 0.5 - 5. * d,
                        w: 10. * d,
                        h: 10. * d,
                    };
                    widgets::plate(&mut ui, mark, 0., black);
                    widgets::plate(
                        &mut ui,
                        inset(mark, 1.5 * d),
                        0.,
                        if on { green } else { color::hex(0x777d78, 255) },
                    );
                }
                let size = 14.0 * font_scale;
                let width = widgets::text_width(&ui, size, Face::SemiBold, &label).max(1.);
                let pad = if enabled.is_some() { 44. } else { 16. };
                let fit = ((face.w - pad * d) / width).min(1.);
                widgets::centred(
                    &mut ui,
                    face,
                    size * fit,
                    Face::SemiBold,
                    if primary { TEXT } else { black },
                    &label,
                );
                self.hits.push(choice, b);
            }
        }
        ui.finish();
    }
}
