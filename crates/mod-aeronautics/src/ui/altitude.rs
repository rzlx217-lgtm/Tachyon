//! Touch-friendly settings for an onboard altitude sensor.

use mod_api::{ClientHost, DrawContext};

use super::{
    BRASS, BTN_CLOSE, BTN_NEUTRAL, BTN_OK, PANEL_BG, TEXT_LIGHT, TEXT_MUTED, draw_box, draw_button,
    in_rect,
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
}

#[derive(Clone, Copy)]
struct Row {
    label: [f32; 2],
    value: [f32; 2],
    minus: [f32; 4],
    bar: [f32; 4],
    plus: [f32; 4],
}

struct Layout {
    panel: [f32; 4],
    close: [f32; 4],
    min: Row,
    max: Row,
    apply: [f32; 4],
}

impl Layout {
    fn new(screen: [f32; 2]) -> Self {
        let w = (screen[0] - 16.0).clamp(232.0, 360.0);
        let h = 168.0;
        let x = ((screen[0] - w) * 0.5).floor();
        let y = ((screen[1] - h) * 0.5).floor();
        let row = |top: f32| Row {
            label: [x + 12.0, top],
            value: [x + w - 74.0, top],
            minus: [x + 12.0, top + 15.0, 24.0, 22.0],
            bar: [x + 42.0, top + 22.0, w - 84.0, 8.0],
            plus: [x + w - 36.0, top + 15.0, 24.0, 22.0],
        };
        Self {
            panel: [x, y, w, h],
            close: [x + w - 28.0, y + 5.0, 22.0, 20.0],
            min: row(y + 31.0),
            max: row(y + 76.0),
            apply: [x + w - 96.0, y + h - 29.0, 84.0, 22.0],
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
        &self,
        host: &dyn ClientHost,
        draw: &mut dyn DrawContext,
        mouse: [f32; 2],
    ) {
        let layout = Layout::new(draw.size());
        let tr = |suffix: &str| {
            let key = format!("tachyon_aeronautics.altitude.{suffix}");
            host.translate(&key).unwrap_or(key)
        };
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
        draw.text(&title, [x + 10.0, y + 10.0], TEXT_LIGHT, true);

        self.draw_row(
            draw,
            &layout.min,
            &tr("min"),
            self.min_y,
            MIN_Y,
            MAX_Y - GAP,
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

        let hint = tr("hint");
        draw.text(&hint, [x + 12.0, y + 122.0], TEXT_MUTED, false);
        draw_button(
            draw,
            layout.apply,
            &tr("apply"),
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
        draw.text(label, row.label, TEXT_MUTED, false);
        let value_label = format!("Y {value}");
        let value_x = row.value[0] + 62.0 - draw.text_width(&value_label);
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
        if in_rect(mouse, layout.close) || !in_rect(mouse, layout.panel) {
            return Some(ClickAction::Close);
        }
        if in_rect(mouse, layout.apply) {
            return Some(ClickAction::Apply);
        }
        self.click_row(&layout.min, Threshold::Min, mouse);
        self.click_row(&layout.max, Threshold::Max, mouse);
        None
    }

    fn click_row(&mut self, row: &Row, threshold: Threshold, mouse: [f32; 2]) {
        match threshold {
            Threshold::Min => {
                if in_rect(mouse, row.minus) {
                    self.set_min(self.min_y - STEP);
                } else if in_rect(mouse, row.plus) {
                    self.set_min(self.min_y + STEP);
                } else if in_rect(mouse, row.bar) {
                    self.min_y = value_at(mouse, row.bar, MIN_Y, MAX_Y - GAP);
                    self.set_min(self.min_y);
                }
            }
            Threshold::Max => {
                if in_rect(mouse, row.minus) {
                    self.set_max(self.max_y - STEP);
                } else if in_rect(mouse, row.plus) {
                    self.set_max(self.max_y + STEP);
                } else if in_rect(mouse, row.bar) {
                    self.max_y = value_at(mouse, row.bar, self.min_y + GAP, MAX_Y);
                    self.set_max(self.max_y);
                }
            }
        }
    }

    pub(super) fn scroll(&mut self, screen: [f32; 2], mouse: [f32; 2], direction: i32) -> bool {
        if direction == 0 {
            return false;
        }
        let layout = Layout::new(screen);
        let delta = direction.signum() * STEP;
        if in_rect(mouse, layout.min.bar) {
            self.set_min(self.min_y + delta);
            true
        } else if in_rect(mouse, layout.max.bar) {
            self.set_max(self.max_y + delta);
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

fn value_at(mouse: [f32; 2], bar: [f32; 4], min: i32, max: i32) -> i32 {
    let fraction = ((mouse[0] - bar[0]) / bar[2]).clamp(0.0, 1.0);
    snap(
        min + ((max - min) as f32 * fraction).round() as i32,
        min,
        max,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
