//! Touch-friendly settings for an onboard altitude sensor.

use mod_api::{ClientHost, DrawContext};

use super::{
    BRASS, BTN_CLOSE, BTN_NEUTRAL, BTN_OK, PANEL_BG, TEXT_LIGHT, TEXT_MUTED, draw_box, draw_button,
    fit_label, in_rect,
};
use crate::interact::{VALUE_ALTITUDE_MAX, VALUE_ALTITUDE_MIN};
use crate::net::ClientMsg;

const MIN_Y: i32 = -64;
const MAX_Y: i32 = 384;
const STEP: i32 = 8;
const GAP: i32 = 8;
const BAR_BG: u32 = 0xFF_3C2D20;
const BAR_FILL: u32 = 0xFF_D79B3A;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Threshold {
    Min,
    Max,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ClickAction {
    Apply,
    Close,
}

#[derive(Clone, Debug)]
pub(super) struct AltitudeSensor {
    vessel_id: u64,
    block_index: u32,
    min_y: i32,
    max_y: i32,
    dragging: Option<Threshold>,
    last_shown: [i32; 2],
}

#[derive(Clone, Copy)]
struct Row {
    label: [f32; 2],
    value: [f32; 2],
    minus: [f32; 4],
    bar: [f32; 4],
    plus: [f32; 4],
}

impl Row {
    // Accept the full height of the step buttons, including the overhanging thumb.
    fn on_track(&self, mouse: [f32; 2]) -> bool {
        in_rect(
            mouse,
            [
                self.bar[0] - 2.,
                self.minus[1],
                self.bar[2] + 4.,
                self.minus[3],
            ],
        )
    }
}

struct Layout {
    panel: [f32; 4],
    close: [f32; 4],
    min: Row,
    max: Row,
    apply: [f32; 4],
    title_width: f32,
    hint_y: Option<f32>,
}

impl Layout {
    fn new(screen: [f32; 2]) -> Self {
        let w = (screen[0] - 8.).clamp(120., 360.).floor();
        let h = (screen[1] - 6.).clamp(78., 168.).floor();
        let x = ((screen[0] - w) * 0.5).floor();
        let y = ((screen[1] - h) * 0.5).floor();
        // Move Apply to the header on short screens. Never shrink a row's
        // pointer area to the eight pixels of the painted track.
        let compact = h < 128.;
        let close = [x + w - 27., y + 4., 22., 18.];
        let apply = if compact {
            let width = (w / 3.).min(72.).floor();
            [close[0] - width - 4., y + 4., width, 18.]
        } else {
            [x + w - 96., y + h - 28., 84., 22.]
        };
        let hint_y = (h >= 152.).then_some(apply[1] - 14.);
        let top = y + 26.;
        let bottom = if compact {
            y + h - 2.
        } else {
            hint_y.unwrap_or(apply[1]) - 2.
        };
        let pitch = ((bottom - top) / 2.).floor();
        let button_h = (pitch - 13.).min(22.);
        let row = |top: f32| Row {
            label: [x + 8., top],
            value: [x + w - 8., top],
            minus: [x + 8., top + 11., 22., button_h],
            bar: [
                x + 35.,
                top + 11. + ((button_h - 8.) / 2.).floor(),
                w - 70.,
                8.,
            ],
            plus: [x + w - 30., top + 11., 22., button_h],
        };
        Self {
            panel: [x, y, w, h],
            close,
            min: row(top),
            max: row(top + pitch),
            apply,
            title_width: (if compact { apply[0] } else { close[0] }) - x - 14.,
            hint_y,
        }
    }
}

impl AltitudeSensor {
    pub(super) fn new(vessel_id: u64, block_index: u32, min_y: i32, max_y: i32) -> Self {
        let min_y = snap(min_y, MIN_Y, MAX_Y - GAP);
        let max_y = snap(max_y, min_y + GAP, MAX_Y);
        Self {
            vessel_id,
            block_index,
            min_y,
            max_y,
            dragging: None,
            last_shown: [min_y, max_y],
        }
    }

    pub(super) fn messages(&self) -> [ClientMsg; 2] {
        [
            ClientMsg::SetBlockSetting {
                vessel_id: self.vessel_id,
                block_index: self.block_index,
                kind: VALUE_ALTITUDE_MIN,
                value: self.min_y,
            },
            ClientMsg::SetBlockSetting {
                vessel_id: self.vessel_id,
                block_index: self.block_index,
                kind: VALUE_ALTITUDE_MAX,
                value: self.max_y,
            },
        ]
    }

    pub(super) fn render(
        &mut self,
        host: &dyn ClientHost,
        draw: &mut dyn DrawContext,
        mouse: [f32; 2],
    ) {
        for (old, value) in self.last_shown.iter_mut().zip([self.min_y, self.max_y]) {
            if *old != value {
                crate::fx::slider_step(host, value, MIN_Y, MAX_Y);
                *old = value;
            }
        }
        self.draw_panel(draw, mouse, |suffix| {
            let key = format!("tachyon_aeronautics.altitude.{suffix}");
            host.translate(&key).unwrap_or(key)
        });
    }

    fn draw_panel(&self, draw: &mut dyn DrawContext, mouse: [f32; 2], tr: impl Fn(&str) -> String) {
        let layout = Layout::new(draw.size());
        let [x, y, _, _] = layout.panel;
        draw_box(draw, layout.panel, PANEL_BG, BRASS);
        draw_button(
            draw,
            layout.close,
            "X",
            BTN_CLOSE,
            in_rect(mouse, layout.close),
        );
        let title = format!("{} #{}", tr("title"), self.vessel_id);
        let title = fit_label(draw, &title, layout.title_width);
        draw.text(&title, [x + 8., y + 9.], TEXT_LIGHT, true);

        self.draw_row(
            draw,
            &layout.min,
            &tr("min"),
            self.min_y,
            MIN_Y,
            self.max_y - GAP,
            mouse,
        );
        self.draw_row(
            draw,
            &layout.max,
            &tr("max"),
            self.max_y,
            self.min_y + GAP,
            MAX_Y,
            mouse,
        );

        if let Some(hint_y) = layout.hint_y {
            let hint = fit_label(draw, &tr("hint"), layout.panel[2] - 16.);
            draw.text(&hint, [x + 8., hint_y], TEXT_MUTED, false);
        }
        let apply = fit_label(draw, &tr("apply"), layout.apply[2] - 6.);
        draw_button(
            draw,
            layout.apply,
            &apply,
            BTN_OK,
            in_rect(mouse, layout.apply),
        );
    }

    fn draw_row(
        &self,
        draw: &mut dyn DrawContext,
        row: &Row,
        label: &str,
        value: i32,
        min: i32,
        max: i32,
        mouse: [f32; 2],
    ) {
        let value_label = format!("Y {value}");
        let value_x = row.value[0] - draw.text_width(&value_label);
        let label = fit_label(draw, label, value_x - row.label[0] - 4.);
        draw.text(&label, row.label, TEXT_MUTED, false);
        draw.text(&value_label, [value_x, row.value[1]], TEXT_LIGHT, true);

        draw_box(draw, row.bar, BAR_BG, 0xFF_6E5333);
        let fraction = if max > min {
            (value - min) as f32 / (max - min) as f32
        } else {
            0.0
        }
        .clamp(0.0, 1.0);
        draw.fill(
            [
                row.bar[0] + 1.0,
                row.bar[1] + 1.0,
                (row.bar[2] - 2.0) * fraction,
                row.bar[3] - 2.0,
            ],
            BAR_FILL,
        );
        draw.fill(
            [
                row.bar[0] + (row.bar[2] - 4.0) * fraction,
                row.bar[1] - 2.0,
                4.0,
                row.bar[3] + 4.0,
            ],
            TEXT_LIGHT,
        );
        draw_button(draw, row.minus, "-", BTN_NEUTRAL, in_rect(mouse, row.minus));
        draw_button(draw, row.plus, "+", BTN_NEUTRAL, in_rect(mouse, row.plus));
    }

    pub(super) fn mouse_click(&mut self, screen: [f32; 2], mouse: [f32; 2]) -> Option<ClickAction> {
        let layout = Layout::new(screen);
        self.dragging = None;
        if in_rect(mouse, layout.close) || !in_rect(mouse, layout.panel) {
            return Some(ClickAction::Close);
        }
        if in_rect(mouse, layout.apply) {
            return Some(ClickAction::Apply);
        }
        for (row, threshold) in [(&layout.min, Threshold::Min), (&layout.max, Threshold::Max)] {
            if row.on_track(mouse) {
                self.dragging = Some(threshold);
                self.drag(screen, mouse[0], false);
            } else if in_rect(mouse, row.minus) {
                self.step(threshold, -STEP);
            } else if in_rect(mouse, row.plus) {
                self.step(threshold, STEP);
            }
        }
        None
    }

    /// The initial contact owns its row even if the finger leaves the track.
    /// A release can be the only movement delivered between two frames.
    pub(super) fn cancel_drag(&mut self) {
        self.dragging = None;
    }

    pub(super) fn drag(&mut self, screen: [f32; 2], x: f32, release: bool) {
        let Some(threshold) = self.dragging else {
            return;
        };
        if release {
            self.dragging = None;
        }
        if x.is_finite() {
            let layout = Layout::new(screen);
            match threshold {
                Threshold::Min => {
                    self.set_min(value_at(x, layout.min.bar, MIN_Y, self.max_y - GAP))
                }
                Threshold::Max => {
                    self.set_max(value_at(x, layout.max.bar, self.min_y + GAP, MAX_Y))
                }
            }
        }
    }

    fn step(&mut self, threshold: Threshold, delta: i32) {
        self.dragging = None;
        match threshold {
            Threshold::Min => self.set_min(self.min_y + delta),
            Threshold::Max => self.set_max(self.max_y + delta),
        }
    }

    pub(super) fn scroll(&mut self, screen: [f32; 2], mouse: [f32; 2], direction: i32) -> bool {
        if direction == 0 {
            return false;
        }
        let layout = Layout::new(screen);
        let delta = direction.signum() * STEP;
        if layout.min.on_track(mouse) {
            self.step(Threshold::Min, delta);
            true
        } else if layout.max.on_track(mouse) {
            self.step(Threshold::Max, delta);
            true
        } else {
            false
        }
    }

    fn set_min(&mut self, value: i32) {
        self.min_y = snap(value, MIN_Y, (self.max_y - GAP).clamp(MIN_Y, MAX_Y - GAP));
    }

    fn set_max(&mut self, value: i32) {
        self.max_y = snap(value, self.min_y + GAP, MAX_Y);
    }
}

fn snap(value: i32, min: i32, max: i32) -> i32 {
    let min = min.clamp(MIN_Y, MAX_Y);
    let max = max.clamp(min, MAX_Y);
    let offset = value.clamp(min, max) - min;
    min + ((offset + STEP / 2) / STEP) * STEP
}

fn value_at(x: f32, bar: [f32; 4], min: i32, max: i32) -> i32 {
    // Inverse of the four-pixel thumb centre in draw_row.
    let fraction = ((x - bar[0] - 2.) / (bar[2] - 4.)).clamp(0., 1.);
    min + (((max - min) / STEP) as f32 * fraction).round() as i32 * STEP
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensor_rows_capture_drag_until_release_and_use_their_own_available_range() {
        for size in [[128., 80.], [160., 96.], [320., 180.], [640., 360.]] {
            let layout = Layout::new(size);
            let mut sensor = AltitudeSensor::new(1, 4, 64, 256);
            let [x, _, w, _] = layout.min.bar;
            let mid = x + w / 2.;
            sensor.mouse_click(size, [mid, layout.min.minus[1] + 1.]);
            assert_eq!((sensor.min_y, sensor.max_y), (96, 256));
            sensor.drag(size, size[0] + 30., false);
            assert_eq!((sensor.min_y, sensor.max_y), (248, 256));
            sensor.drag(size, -15., true);
            sensor.drag(size, mid, false);
            assert_eq!((sensor.min_y, sensor.max_y), (-64, 256));

            sensor.mouse_click(size, [mid, layout.max.bar[1]]);
            sensor.drag(size, x + w, true);
            assert_eq!((sensor.min_y, sensor.max_y), (-64, 384));
            sensor.mouse_click(size, [mid, layout.max.bar[1]]);
            let old = sensor.max_y;
            assert!(sensor.scroll(size, [mid, layout.max.bar[1]], -1));
            sensor.drag(size, 0., true);
            assert_eq!(sensor.max_y, old - STEP);
        }
    }

    #[test]
    fn compact_sensor_keeps_long_labels_and_controls_within_the_viewport() {
        struct Canvas([f32; 2]);
        impl DrawContext for Canvas {
            fn size(&self) -> [f32; 2] {
                self.0
            }
            fn text_width(&self, text: &str) -> f32 {
                text.chars().count() as f32 * 6.
            }
            fn text(&mut self, text: &str, [x, y]: [f32; 2], _: u32, _: bool) {
                self.fill([x, y, self.text_width(text), 8.], 0);
            }
            fn fill(&mut self, [x, y, w, h]: [f32; 4], _: u32) {
                assert!(x >= 0. && w >= 0. && x + w <= self.0[0]);
                assert!(y >= 0. && h >= 0. && y + h <= self.0[1]);
            }
        }
        for height in [80., 96., 120., 134., 158., 180.] {
            for width in [128., 160., 240., 420.] {
                let size = [width, height];
                let mut sensor = AltitudeSensor::new(u64::MAX, 4, MIN_Y, MAX_Y);
                sensor.draw_panel(&mut Canvas(size), [0.; 2], |key| key.repeat(40));
                let layout = Layout::new(size);
                for row in [layout.min, layout.max] {
                    for button in [row.minus, row.plus] {
                        assert_eq!(sensor.mouse_click(size, [button[0], button[1]]), None);
                    }
                }
                assert_eq!(
                    sensor.mouse_click(size, [layout.apply[0], layout.apply[1]]),
                    Some(ClickAction::Apply)
                );
            }
        }
    }

    #[test]
    fn threshold_adjustments_keep_the_full_eight_y_gap() {
        let mut screen = AltitudeSensor::new(12, 4, 64, 72);
        screen.set_min(384);
        assert_eq!((screen.min_y, screen.max_y), (64, 72));

        screen.set_max(-64);
        assert_eq!((screen.min_y, screen.max_y), (64, 72));
        screen.set_min(0);
        screen.set_max(8);
        assert_eq!((screen.min_y, screen.max_y), (0, 8));

        let [min, max] = screen.messages();
        assert!(matches!(
            min,
            ClientMsg::SetBlockSetting {
                kind: VALUE_ALTITUDE_MIN,
                value: 0,
                ..
            }
        ));
        assert!(matches!(
            max,
            ClientMsg::SetBlockSetting {
                kind: VALUE_ALTITUDE_MAX,
                value: 8,
                ..
            }
        ));
    }

    #[test]
    fn pointer_controls_select_thresholds_and_apply_or_close() {
        let screen_size = [640.0, 360.0];
        let layout = Layout::new(screen_size);
        let mut screen = AltitudeSensor::new(12, 4, 64, 256);
        let plus = layout.min.plus;
        assert_eq!(
            screen.mouse_click(screen_size, [plus[0] + 2.0, plus[1] + 2.0]),
            None
        );
        assert_eq!(screen.min_y, 72);
        let apply = layout.apply;
        assert_eq!(
            screen.mouse_click(screen_size, [apply[0] + 2.0, apply[1] + 2.0]),
            Some(ClickAction::Apply)
        );
        assert_eq!(
            screen.mouse_click(screen_size, [1.0, 1.0]),
            Some(ClickAction::Close)
        );
    }
}
