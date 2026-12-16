//! Edit only the active Bedrock scheme. Use the HUD's own physical bounds,
//! including the fitted factory placements, for picking up controls.
use super::{HudAtlas, HudBatch, Rect, Screen, Ui, widgets};
use crate::lang::get_or;
use crate::tachyon_touch::{Control, Settings, TouchControls, TouchFeedback};
use crate::ui_theme::{Face, color};
use std::path::Path;

pub struct Layout {
    original: Settings,
    drag: Option<(u64, Control, [f32; 2])>,
    failed: bool,
}

fn toolbar(s: Screen) -> [Rect; 3] {
    let d = s.density.min(s.width / 640.).min(s.height / 340.);
    let w = 104. * d;
    std::array::from_fn(|i| Rect {
        x: (s.width - w) / 2. + (i as f32 - 1.) * (w + 6. * d),
        y: s.height * 0.27,
        w,
        h: 38. * d,
    })
}

impl Layout {
    pub fn new(c: &TouchControls) -> Self {
        Self {
            original: c.settings.clone(),
            drag: None,
            failed: false,
        }
    }
    pub fn cancel(self, c: &mut TouchControls) {
        c.settings = self.original;
    }
    pub fn release(&mut self) {
        self.drag = None;
    }
    pub fn draw(&self, b: &mut HudBatch, a: &HudAtlas, screen: Screen, c: &TouchControls) {
        let mut ui = Ui::new(a, b, (0., 0.));
        widgets::plate(
            &mut ui,
            Rect {
                x: 0.,
                y: 0.,
                w: screen.width,
                h: screen.height,
            },
            0.,
            color::hex(0x0b1112, 104),
        );
        c.draw(b, a, None, TouchFeedback::default(), 1.);
        let mut ui = Ui::new(a, b, (0., 0.));
        let buttons = toolbar(screen);
        let d = buttons[0].h / 38.;
        let labels = [
            get_or("gui.done", "Done"),
            get_or("gui.cancel", "Cancel"),
            get_or("controls.reset", "Reset"),
        ];
        let hint = if self.failed {
            get_or("tachyon.touch.save_error", "Could not save controls")
        } else {
            get_or("tachyon.touch.drag", "Drag controls to move them")
        };
        let panel = Rect {
            x: buttons[0].x - 5. * d,
            y: buttons[0].y - 30. * d,
            w: buttons[2].x + buttons[2].w - buttons[0].x + 10. * d,
            h: 73. * d,
        };
        widgets::plate(&mut ui, panel, 0., color::hex(0x171b1a, 240));
        let size = 14. * d / ui.density;
        let fit = ((panel.w - 10. * d)
            / widgets::text_width(&ui, size, Face::SemiBold, &hint).max(1.))
        .min(1.);
        widgets::centred(
            &mut ui,
            Rect {
                h: 30. * d,
                ..panel
            },
            size * fit,
            Face::SemiBold,
            widgets::TEXT,
            &hint,
        );
        for (i, r) in buttons.into_iter().enumerate() {
            widgets::plate(
                &mut ui,
                r,
                0.,
                color::hex(if i == 0 { 0x367b25 } else { 0x484f4c }, 255),
            );
            let fit = ((r.w - 8. * d)
                / widgets::text_width(&ui, size, Face::SemiBold, &labels[i]).max(1.))
            .min(1.);
            widgets::centred(
                &mut ui,
                r,
                size * fit,
                Face::SemiBold,
                widgets::TEXT,
                &labels[i],
            );
        }
    }

    /// Returns true only after cancellation or a successful write.
    pub fn touch(
        &mut self,
        c: &mut TouchControls,
        screen: Screen,
        id: u64,
        at: (f32, f32),
        start: bool,
        end: bool,
        home: &Path,
    ) -> bool {
        let point = [at.0 / screen.width, at.1 / screen.height];
        let buttons = toolbar(screen);
        if start && self.drag.is_none() {
            if buttons[0].contains(at) {
                let path = home.join("touch/bedrock.json");
                let saved = std::fs::create_dir_all(home.join("touch")).and_then(|()| {
                    let tmp = path.with_extension("tmp");
                    std::fs::write(&tmp, c.settings.to_json()?)?;
                    std::fs::rename(tmp, path)
                });
                self.failed = saved.is_err();
                return !self.failed;
            }
            if buttons[1].contains(at) {
                c.settings = self.original.clone();
                return true;
            }
            if buttons[2].contains(at) {
                let mode = c.settings.mode.index();
                c.settings.layouts[mode] = Settings::default().layouts[mode];
            } else if let Some(key) = c.control_at(point) {
                let [x, y] = c.placement(key).center;
                self.drag = Some((id, key, [x - point[0], y - point[1]]));
            }
        } else if let Some((owner, key, delta)) = self.drag
            && owner == id
        {
            let p = c.placement(key);
            let half = p.size / 2.;
            let dx = half * screen.height / screen.width;
            let x = (point[0] + delta[0]).clamp(dx, 1. - dx);
            let y = (point[1] + delta[1]).clamp(half, 1. - half);
            let clear = buttons.iter().all(|r| {
                (x * screen.width - r.x - r.w / 2.).abs() > r.w / 2. + half * screen.height
                    || (y * screen.height - r.y - r.h / 2.).abs() > r.h / 2. + half * screen.height
            });
            if clear
                && ((x - p.center[0]).abs() * screen.width > 1.
                    || (y - p.center[1]).abs() * screen.height > 1.)
            {
                let slot = c.settings.slot(key);
                let index = c.settings.mode.index();
                let saved = &mut c.settings.layouts[index][slot];
                saved.center = [if c.settings.left_handed { 1. - x } else { x }, y];
                saved.size = (p.size / c.settings.button_scale).clamp(0.045, 0.45);
            }
            if end {
                self.release();
            }
        }
        false
    }
}

#[test]
fn tachyon_editor_drag_respects_owner_cancel_and_other_schemes() {
    let mut c = TouchControls::default();
    c.viewport(2400, 1080);
    c.set_hud_height(270);
    let screen = Screen {
        width: 2400.,
        height: 1080.,
        density: 3.,
        dark: true,
    };
    let before = c.settings.clone();
    let mut editor = Layout::new(&c);
    let [x, y] = c.placement(Control::Jump).center;
    let home = Path::new(".");
    editor.touch(&mut c, screen, 1, (x * 2400., y * 1080.), true, false, home);
    editor.touch(&mut c, screen, 2, (1700., 760.), false, true, home);
    assert_eq!(c.settings, before);
    editor.touch(&mut c, screen, 1, (1700., 760.), false, true, home);
    assert_eq!(
        c.control_at([1700. / 2400., 760. / 1080.]),
        Some(Control::Jump)
    );
    for i in 0..3 {
        if i != before.mode.index() {
            assert_eq!(c.settings.layouts[i], before.layouts[i]);
        }
    }
    editor.cancel(&mut c);
    assert_eq!(c.settings, before);
}
