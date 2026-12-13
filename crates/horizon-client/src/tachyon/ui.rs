//! The design system's widgets for the launcher (`docs/design-system.md`):
//! type does the work, lists instead of cards, one accent for the main action.
//! Immediate mode: a frame lays out and draws every widget, and a widget that
//! a finger tapped this frame says so.
use super::brand::{P, SPECULAR};
use super::draw::{Canvas, Face, Rect, hex};

pub const GUTTER: f32 = 24.0;
pub const ROW: f32 = 56.0;
pub const CONTROL: f32 = if cfg!(target_os = "android") {
    48.0
} else {
    36.0
};

/// Where the finger is, and the tap the frame should act on.
#[derive(Default)]
pub struct Pointer {
    /// Down at, now at, and whether it moved far enough to be a drag.
    pub down: Option<((f32, f32), (f32, f32), bool)>,
    /// Released without dragging: a tap, for this frame.
    pub tap: Option<(f32, f32)>,
    /// Drag distance since the last frame, for scrolling.
    pub scroll: f32,
    /// Where a mouse points while no button is down (the desktop).
    pub hover: Option<(f32, f32)>,
}

impl Pointer {
    pub fn press(&mut self, at: (f32, f32)) {
        self.down = Some((at, at, false));
    }
    pub fn moved(&mut self, at: (f32, f32)) {
        if let Some((start, now, dragged)) = &mut self.down {
            self.scroll += at.1 - now.1;
            *now = at;
            if (at.0 - start.0).hypot(at.1 - start.1) > 12.0 {
                *dragged = true;
            }
        }
    }
    pub fn release(&mut self) {
        if let Some((_, at, dragged)) = self.down.take()
            && !dragged
        {
            self.tap = Some(at);
        }
    }
    pub fn cancel(&mut self) {
        self.down = None;
    }
}

pub struct Ui<'c, 'a> {
    pub c: &'c mut Canvas<'a>,
    pointer: &'c Pointer,
    /// The tap, until a widget takes it.
    tap: Option<(f32, f32)>,
    /// The part of the window the widgets laid out now are seen in: a list
    /// scrolled under a header drawn over it takes no taps there.
    pub clip: Option<Rect>,
}

impl<'c, 'a> Ui<'c, 'a> {
    pub fn new(c: &'c mut Canvas<'a>, pointer: &'c Pointer) -> Self {
        let tap = pointer.tap;
        Self {
            c,
            pointer,
            tap,
            clip: None,
        }
    }

    fn seen(&self, at: (f32, f32)) -> bool {
        self.clip.is_none_or(|clip| clip.contains(at))
    }

    /// Whether the tap of this frame landed in `r` (once).
    pub fn tapped(&mut self, r: Rect) -> bool {
        if self.tap.is_some_and(|t| r.contains(t) && self.seen(t)) {
            self.tap = None;
            true
        } else {
            false
        }
    }

    /// Whether the mouse is over `r`.
    pub fn hovered(&self, r: Rect) -> bool {
        self.pointer
            .hover
            .is_some_and(|at| r.contains(at) && self.seen(at))
    }

    pub fn pressed(&self, r: Rect) -> bool {
        self.pointer.down.is_some_and(|(start, now, dragged)| {
            !dragged && r.contains(start) && r.contains(now) && self.seen(start)
        })
    }

    pub fn text(
        &mut self,
        x: f32,
        y: f32,
        text: &str,
        face: Face,
        size: f32,
        color: [f32; 4],
    ) -> f32 {
        self.c.text(x, y, text, face, size, color)
    }

    /// Text centred in `r`.
    pub fn centred(&mut self, r: Rect, text: &str, face: Face, size: f32, color: [f32; 4]) {
        let w = self.c.measure(text, face, size);
        let h = self.c.line(face, size);
        self.c.text(
            r.x + (r.w - w) / 2.0,
            r.y + (r.h - h) / 2.0,
            text,
            face,
            size,
            color,
        );
    }

    /// A crisp rounded button: Cherenkov cyan for the screen's main action,
    /// deep-space plate with hairline specular border otherwise.
    pub fn button(&mut self, r: Rect, label: &str, primary: bool, enabled: bool) -> bool {
        let pressed = enabled && self.pressed(r);
        let alpha = if !enabled {
            horizon_theme::DISABLED
        } else if pressed {
            horizon_theme::PRESSED
        } else {
            1.0
        };
        let radius = 9.0f32.min(r.h / 2.0);
        let (fill, text, border) = if !enabled {
            (
                hex(P.surface, 0.85),
                hex(P.muted, 0.9),
                Some(hex(P.rule, 0.65)),
            )
        } else if primary {
            (
                hex(P.accent, alpha),
                hex(P.on_accent, 1.0),
                Some(hex(P.ink, 0.25 * alpha)),
            )
        } else {
            (
                hex(P.plate_soft, alpha),
                hex(P.ink, 1.0),
                Some(hex(SPECULAR, 0.95)),
            )
        };
        self.c.rect(r, radius, fill);
        if let Some(ring_color) = border {
            self.c.ring(r, radius, 1.0, ring_color);
        }
        self.centred(r, label, Face::Medium, horizon_theme::UI.px, text);
        enabled && self.tapped(r)
    }

    /// The width a button needs for `label`.
    pub fn button_width(&mut self, label: &str) -> f32 {
        self.c.measure(label, Face::Medium, horizon_theme::UI.px) + 32.0
    }

    /// A button at the right end of a row, vertically centred on it.
    pub fn row_button(&mut self, row: Rect, label: &str, primary: bool, enabled: bool) -> bool {
        let w = self.button_width(label);
        let r = Rect::new(row.right() - w, row.y + (row.h - CONTROL) / 2.0, w, CONTROL);
        self.button(r, label, primary, enabled)
    }

    /// A switch at the right end of a row; returns the new value when tapped.
    pub fn switch(&mut self, row: Rect, on: bool) -> Option<bool> {
        let (w, h) = (40.0, 24.0);
        let r = Rect::new(row.right() - w, row.y + (row.h - h) / 2.0, w, h);
        self.c.rect(
            r,
            h / 2.0,
            if on {
                hex(P.accent, 1.0)
            } else {
                hex(P.plate_soft, 1.0)
            },
        );
        if !on {
            self.c.ring(r, h / 2.0, 1.0, hex(SPECULAR, 1.0));
        }
        let knob = h - 6.0;
        let x = if on {
            r.right() - knob - 3.0
        } else {
            r.x + 3.0
        };
        self.c.rect(
            Rect::new(x, r.y + 3.0, knob, knob),
            knob / 2.0,
            if on {
                hex(P.on_accent, 1.0)
            } else {
                hex(P.ink_soft, 0.9)
            },
        );
        self.tapped(Rect::new(row.x, row.y, row.w, row.h))
            .then_some(!on)
    }

    /// One row of a numbered list: the mono index, the name, a description
    /// under it, the rule below. Returns the area right of the text for the
    /// row's control.
    pub fn row(&mut self, r: Rect, index: usize, name: &str, detail: &str, control: f32) -> Rect {
        self.row_inner(r, index, name, detail, control, true)
    }

    /// Same numbered row without the trailing bottom divider (for the last row
    /// inside a bordered card).
    pub fn row_ruleless(
        &mut self,
        r: Rect,
        index: usize,
        name: &str,
        detail: &str,
        control: f32,
    ) -> Rect {
        self.row_inner(r, index, name, detail, control, false)
    }

    fn row_inner(
        &mut self,
        r: Rect,
        index: usize,
        name: &str,
        detail: &str,
        control: f32,
        draw_rule: bool,
    ) -> Rect {
        if !cfg!(target_os = "android") {
            let index_text = format!("{index:02}");
            self.c.text(
                r.x,
                r.y + (r.h - self.c.line(Face::Mono, 12.0)) / 2.0,
                &index_text,
                Face::Mono,
                12.0,
                hex(P.muted, 1.0),
            );
        }
        let x = r.x
            + if cfg!(target_os = "android") {
                0.0
            } else {
                40.0
            };
        let width = (r.right() - control - 16.0 - x).max(40.0);
        let name_size = horizon_theme::UI.px + 1.0;
        let detail_size = horizon_theme::CAPTION.px;
        let name_h = self.c.line(Face::Medium, name_size);
        let detail_h = self.c.line(Face::Regular, detail_size);
        // As many description lines as the row has room for: two in a normal one.
        let room = (((r.h - 12.0 - name_h) / detail_h).floor() as usize).max(2);
        let lines: Vec<String> = if detail.is_empty() {
            Vec::new()
        } else {
            self.c
                .wrap(detail, Face::Regular, detail_size, width)
                .into_iter()
                .take(room)
                .collect()
        };
        let total =
            name_h + lines.len() as f32 * detail_h + if lines.is_empty() { 0.0 } else { 2.0 };
        let mut y = r.y + (r.h - total) / 2.0;
        let name = self.c.fit(name, Face::Medium, name_size, width);
        self.c
            .text(x, y, &name, Face::Medium, name_size, hex(P.ink, 1.0));
        y += name_h + 2.0;
        for line in lines {
            let line = self.c.fit(&line, Face::Regular, detail_size, width);
            self.c
                .text(x, y, &line, Face::Regular, detail_size, hex(P.muted, 1.0));
            y += detail_h;
        }
        if draw_rule {
            self.c.rule(r.x, r.bottom(), r.w, hex(P.rule, 1.0));
        }
        Rect::new(r.right() - control, r.y, control, r.h)
    }

    /// A thin progress track; `None` is a part that moves while the length is unknown.
    pub fn progress(&mut self, r: Rect, fraction: Option<f32>, time: f32) {
        self.c.rect(r, r.h / 2.0, hex(P.rule, 1.0));
        match fraction {
            Some(f) => {
                let w = r.w * f.clamp(0.0, 1.0);
                self.c
                    .rect(Rect::new(r.x, r.y, w, r.h), r.h / 2.0, hex(P.accent, 1.0));
            }
            None => {
                let part = r.w * 0.25;
                let t = (time * 0.6).fract();
                let x = r.x - part + (r.w + part) * t;
                let x0 = x.max(r.x);
                let x1 = (x + part).min(r.right());
                if x1 > x0 {
                    self.c.rect(
                        Rect::new(x0, r.y, x1 - x0, r.h),
                        r.h / 2.0,
                        hex(P.accent, 1.0),
                    );
                }
            }
        }
    }
}
