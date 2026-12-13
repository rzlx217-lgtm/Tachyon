//! Vessel diagram, ValueBox settings and onboard container inventory.

mod diagram;
use diagram::Diagram;
pub(crate) use diagram::DiagramData;

use std::sync::{LazyLock, Mutex, PoisonError};

use mod_api::{
    ClientHost, DrawContext, Flow, Identifier, PayloadBytes, PayloadId, ScreenClosingEvent,
    ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseButtonReleasedPreEvent, ScreenMouseScrolledPreEvent, ScreenRenderPostEvent,
};

use crate::interact::{
    VALUE_ALTITUDE_MAX, VALUE_ALTITUDE_MIN, VALUE_STEERING_LIMIT, VALUE_THROTTLE_TRIM,
    VALUE_VELOCITY_MAX, VALUE_WHEEL_STIFFNESS,
};
use crate::net::{ClientMsg, PAYLOAD_ID};

const LEFT_MOUSE: i32 = 0;
const RIGHT_MOUSE: i32 = 1;

const BG_DIM: u32 = 0x60_101010;
const PANEL_BG: u32 = 0xEE_241C14;
const PANEL_INNER: u32 = 0xFF_31251B;
const BRASS: u32 = 0xFF_C49A45;
const TEXT_LIGHT: u32 = 0xFF_F5E9CE;
const TEXT_MUTED: u32 = 0xFF_BDA882;
const BAR_BG: u32 = 0xFF_3C2D20;
const BAR_FILL: u32 = 0xFF_D79B3A;
const BTN_NEUTRAL: u32 = 0xFF_4B3826;
const BTN_OK: u32 = 0xFF_39753D;
const BTN_CLOSE: u32 = 0xFF_8C3737;
const SLOT_BG: u32 = 0xFF_382B20;
const SLOT_HOVER: u32 = 0x55_FFE07A;

#[derive(Clone, Debug)]
struct ValueBoxUi {
    vessel_id: u64,
    block_index: u32,
    kind: u8,
    value: i32,
    min: i32,
    max: i32,
    step: i32,
    dragging: bool,
}

#[derive(Clone, Debug)]
struct CargoUi {
    vessel_id: u64,
    block_index: u32,
    title: String,
    cargo_slots: Vec<(u8, String, u32)>,
    player_slots: Vec<(u8, String, u32)>,
}

#[derive(Clone, Debug)]
enum ActiveUi {
    Diagram(Diagram),
    ValueBox(ValueBoxUi),
    Cargo(CargoUi),
}

#[derive(Default)]
struct UiState {
    active: Option<ActiveUi>,
    want_open: bool,
    want_close: bool,
    last_screen: [f32; 2],
    outbox: Vec<ClientMsg>,
}

static UI: LazyLock<Mutex<UiState>> = LazyLock::new(Mutex::default);

fn lock() -> std::sync::MutexGuard<'static, UiState> {
    UI.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn clear() {
    *lock() = UiState::default();
}

pub(crate) fn queue_diagram(vessel_id: u64, block_index: u32, mass_kg: f64, glue_zones: u32) {
    let mut s = lock();
    if matches!(s.active, Some(ActiveUi::Cargo(_))) {
        s.outbox.push(ClientMsg::CargoClose);
    }
    s.active = Some(ActiveUi::Diagram(Diagram::new(vessel_id, block_index, mass_kg, glue_zones)));
    s.want_open = true;
    s.want_close = false;
}

pub(crate) fn queue_value_box(
    vessel_id: u64,
    block_index: u32,
    kind: u8,
    current: i32,
    min: i32,
    max: i32,
    step: i32,
) {
    let mut s = lock();
    s.active = Some(ActiveUi::ValueBox(ValueBoxUi {
        vessel_id,
        block_index,
        kind,
        value: snap_value(current, min, max, step),
        min,
        max,
        step: step.max(1),
        dragging: false,
    }));
    s.want_open = true;
    s.want_close = false;
}

pub(crate) fn queue_cargo(
    vessel_id: u64,
    block_index: u32,
    title: String,
    cargo_slots: Vec<(u8, String, u32)>,
    player_slots: Vec<(u8, String, u32)>,
) {
    let mut s = lock();
    let already_cargo = matches!(s.active, Some(ActiveUi::Cargo(_)));
    s.active = Some(ActiveUi::Cargo(CargoUi {
        vessel_id,
        block_index,
        title,
        cargo_slots,
        player_slots,
    }));
    if !already_cargo {
        s.want_open = true;
    }
    s.want_close = false;
}

pub(crate) fn tick(host: &mut dyn ClientHost) {
    let (open_now, close_now, msgs) = {
        let mut s = lock();
        let open_now = std::mem::take(&mut s.want_open);
        let close_now = std::mem::take(&mut s.want_close);
        let msgs = std::mem::take(&mut s.outbox);
        (open_now, close_now, msgs)
    };
    for msg in msgs {
        let _ = host.send_payload_to_server(
            &PayloadId(PAYLOAD_ID.to_owned()),
            PayloadBytes(msg.encode()),
        );
    }
    if close_now && host.mod_screen() == Some(crate::ID) {
        host.mod_screen_close(crate::ID);
    } else if open_now && host.mod_screen() != Some(crate::ID) && !host.mod_screen_open(crate::ID) {
        let mut s = lock();
        if s.active.is_some() {
            s.want_open = false;
        }
    }
}

fn snap_value(raw: i32, min: i32, max: i32, step: i32) -> i32 {
    let step = step.max(1);
    let clamped = raw.clamp(min, max);
    let offset = ((clamped - min) as f32 / step as f32).round() as i32 * step;
    (min + offset).clamp(min, max)
}

fn format_value(kind: u8, value: i32) -> (&'static str, String) {
    match kind {
        VALUE_STEERING_LIMIT => ("Steering Wheel Limit", format!("{value}°")),
        VALUE_WHEEL_STIFFNESS => ("Wheel Suspension", format!("{value}%")),
        VALUE_THROTTLE_TRIM => ("Throttle Trim", format!("{value:+}%")),
        VALUE_ALTITUDE_MIN => ("Altitude Min (Y)", format!("Y {value}")),
        VALUE_ALTITUDE_MAX => ("Altitude Max (Y)", format!("Y {value}")),
        VALUE_VELOCITY_MAX => ("Velocity Max", format!("{value} b/s")),
        _ => ("Setting", value.to_string()),
    }
}

fn value_box_rects(screen: [f32; 2]) -> ([f32; 4], [f32; 4], [f32; 4], [f32; 4], [f32; 4], [f32; 4]) {
    let pw = 256.0_f32.min((screen[0] - 24.0).max(196.0));
    let ph = 98.0_f32;
    let x = ((screen[0] - pw) * 0.5).floor();
    let y = ((screen[1] - ph) * 0.5).floor();
    let panel = [x, y, pw, ph];
    let bar = [x + 16.0, y + 40.0, pw - 32.0, 14.0];
    let minus_btn = [x + 16.0, y + 64.0, 34.0, 22.0];
    let plus_btn = [x + 56.0, y + 64.0, 34.0, 22.0];
    let ok_btn = [x + pw - 92.0, y + 64.0, 44.0, 22.0];
    let cancel_btn = [x + pw - 42.0, y + 64.0, 26.0, 22.0];
    (panel, bar, minus_btn, plus_btn, ok_btn, cancel_btn)
}

fn cargo_panel_rect(screen: [f32; 2]) -> ([f32; 4], [f32; 4]) {
    let pw = 186.0_f32;
    let ph = 200.0_f32;
    let x = ((screen[0] - pw) * 0.5).floor();
    let y = ((screen[1] - ph) * 0.5).floor();
    ([x, y, pw, ph], [x + pw - 20.0, y + 5.0, 14.0, 14.0])
}

fn cargo_slot_rect(panel: [f32; 4], from_player: bool, slot: u8) -> Option<[f32; 4]> {
    let sx = panel[0] + 12.0;
    let (row, col) = if !from_player {
        if slot >= 27 {
            return None;
        }
        (usize::from(slot / 9), usize::from(slot % 9))
    } else if slot < 9 {
        (7, usize::from(slot))
    } else if slot < 36 {
        (usize::from((slot - 9) / 9) + 3, usize::from(slot % 9))
    } else {
        return None;
    };
    let y_base = match row {
        0..=2 => panel[1] + 24.0 + row as f32 * 18.0,
        3..=5 => panel[1] + 92.0 + (row - 3) as f32 * 18.0,
        7 => panel[1] + 150.0,
        _ => return None,
    };
    Some([sx + col as f32 * 18.0, y_base, 18.0, 18.0])
}

fn cargo_slot_at(panel: [f32; 4], mouse: [f32; 2]) -> Option<(bool, u8)> {
    for s in 0_u8..27 {
        if let Some(r) = cargo_slot_rect(panel, false, s)
            && in_rect(mouse, r)
        {
            return Some((false, s));
        }
    }
    for s in 0_u8..36 {
        if let Some(r) = cargo_slot_rect(panel, true, s)
            && in_rect(mouse, r)
        {
            return Some((true, s));
        }
    }
    None
}

fn in_rect(p: [f32; 2], r: [f32; 4]) -> bool {
    p[0] >= r[0] && p[0] <= r[0] + r[2] && p[1] >= r[1] && p[1] <= r[1] + r[3]
}

fn draw_box(draw: &mut dyn DrawContext, rect: [f32; 4], bg: u32, border: u32) {
    let [x, y, w, h] = rect;
    draw.fill(rect, bg);
    draw.fill([x, y, w, 1.0], border);
    draw.fill([x, y + h - 1.0, w, 1.0], border);
    draw.fill([x, y, 1.0, h], border);
    draw.fill([x + w - 1.0, y, 1.0, h], border);
}

fn draw_button(draw: &mut dyn DrawContext, rect: [f32; 4], label: &str, bg: u32, hovered: bool) {
    let border = if hovered { 0xFF_FFF0C2 } else { BRASS };
    draw_box(draw, rect, bg, border);
    let tw = draw.text_width(label);
    draw.text(
        label,
        [rect[0] + (rect[2] - tw) * 0.5, rect[1] + (rect[3] - 8.0) * 0.5],
        TEXT_LIGHT,
        true,
    );
}

fn draw_slot_grid(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    panel: [f32; 4],
    from_player: bool,
    slots: &[(u8, String, u32)],
    range: std::ops::Range<u8>,
    mouse: [f32; 2],
) {
    for idx in range {
        let Some(r) = cargo_slot_rect(panel, from_player, idx) else { continue };
        draw_box(draw, r, SLOT_BG, 0xFF_5C4936);
        if in_rect(mouse, r) {
            draw.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], SLOT_HOVER);
        }
        if let Some((_, id, count)) = slots.iter().find(|(s, _, c)| *s == idx && *c > 0) {
            if let Ok(ident) = Identifier::parse(id)
                && let Some(key) = host.item_key(&ident)
            {
                let _ = draw.item(key, [r[0] + 1.0, r[1] + 1.0], 16.0);
            } else {
                draw.fill([r[0] + 4.0, r[1] + 4.0, 10.0, 10.0], BRASS);
            }
            if *count > 1 {
                let txt = count.to_string();
                let tw = draw.text_width(&txt);
                draw.text(&txt, [r[0] + r[2] - tw - 1.5, r[1] + r[3] - 9.0], TEXT_LIGHT, true);
            }
        }
    }
}

pub(crate) fn screen_render_post(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    if event.screen.id != "mod" || host.mod_screen() != Some(crate::ID) {
        return;
    }
    let active = {
        let mut s = lock();
        s.last_screen = event.draw.size();
        s.active.clone()
    };
    let Some(ui) = active else { return };
    let screen = event.draw.size();
    let mouse = event.screen.mouse;
    event.draw.fill([0.0, 0.0, screen[0], screen[1]], BG_DIM);

    match ui {
        ActiveUi::Diagram(diagram) => {
            diagram.render(host, event.draw, mouse);
        }
        ActiveUi::ValueBox(vb) => {
            let (panel, bar, minus_btn, plus_btn, ok_btn, cancel_btn) = value_box_rects(screen);
            draw_box(event.draw, panel, PANEL_BG, BRASS);
            let _ = event.draw.sprite(
                "create:gui/value_settings",
                [0.0, 0.0, 16.0, 16.0],
                [panel[0] + 4.0, panel[1] + 4.0, 12.0, 12.0],
                None,
            );
            let (title, val_label) = format_value(vb.kind, vb.value);
            event.draw.text(title, [panel[0] + 20.0, panel[1] + 8.0], TEXT_LIGHT, true);
            let vw = event.draw.text_width(&val_label);
            event.draw.text(&val_label, [panel[0] + panel[2] - vw - 14.0, panel[1] + 8.0], BAR_FILL, true);

            let frac = if vb.max > vb.min {
                (vb.value - vb.min) as f32 / (vb.max - vb.min) as f32
            } else {
                0.0
            }
            .clamp(0.0, 1.0);
            draw_box(event.draw, bar, BAR_BG, 0xFF_6E5333);
            event.draw.fill(
                [bar[0] + 2.0, bar[1] + 2.0, (bar[2] - 4.0) * frac, bar[3] - 4.0],
                BAR_FILL,
            );
            let knob_x = bar[0] + 2.0 + (bar[2] - 8.0) * frac;
            event.draw.fill([knob_x, bar[1] - 2.0, 4.0, bar[3] + 4.0], TEXT_LIGHT);

            draw_button(event.draw, minus_btn, "-", BTN_NEUTRAL, in_rect(mouse, minus_btn));
            draw_button(event.draw, plus_btn, "+", BTN_NEUTRAL, in_rect(mouse, plus_btn));
            draw_button(event.draw, ok_btn, "OK", BTN_OK, in_rect(mouse, ok_btn));
            draw_button(event.draw, cancel_btn, "X", BTN_CLOSE, in_rect(mouse, cancel_btn));

            if vb.dragging && in_rect(mouse, [bar[0], bar[1] - 8.0, bar[2], bar[3] + 16.0]) {
                let f = ((mouse[0] - bar[0]) / bar[2]).clamp(0.0, 1.0);
                let next = snap_value(
                    vb.min + ((vb.max - vb.min) as f32 * f).round() as i32,
                    vb.min,
                    vb.max,
                    vb.step,
                );
                if let Some(ActiveUi::ValueBox(live)) = lock().active.as_mut() {
                    live.value = next;
                }
            }
        }
        ActiveUi::Cargo(cargo) => {
            let (panel, close_btn) = cargo_panel_rect(screen);
            draw_box(event.draw, panel, PANEL_BG, BRASS);
            draw_box(event.draw, [panel[0] + 6.0, panel[1] + 21.0, panel[2] - 12.0, 152.0], PANEL_INNER, 0xFF_5A452C);
            event.draw.text(&cargo.title, [panel[0] + 12.0, panel[1] + 8.0], TEXT_LIGHT, true);
            draw_button(event.draw, close_btn, "X", BTN_CLOSE, in_rect(mouse, close_btn));
            draw_slot_grid(host, event.draw, panel, false, &cargo.cargo_slots, 0..27, mouse);
            event.draw.text("Inventory", [panel[0] + 12.0, panel[1] + 81.0], TEXT_MUTED, true);
            draw_slot_grid(host, event.draw, panel, true, &cargo.player_slots, 9..36, mouse);
            draw_slot_grid(host, event.draw, panel, true, &cargo.player_slots, 0..9, mouse);
            event.draw.text("L-Click: Stack | R-Click: 1/2", [panel[0] + 12.0, panel[1] + 178.0], TEXT_MUTED, false);
        }
    }
}

pub(crate) fn screen_closing(_host: &dyn ClientHost, event: &mut ScreenClosingEvent<'_>) {
    if event.screen.id == "mod" {
        let mut s = lock();
        if matches!(s.active, Some(ActiveUi::Cargo(_))) {
            s.outbox.push(ClientMsg::CargoClose);
        }
        s.active = None;
        s.want_open = false;
        s.want_close = false;
    }
}

pub(crate) fn screen_key_pressed_pre(
    host: &dyn ClientHost,
    event: &mut ScreenKeyPressedPreEvent<'_>,
) -> Flow {
    if event.screen.id != "mod" || host.mod_screen() != Some(crate::ID) {
        return Flow::Continue;
    }
    let mut s = lock();
    match s.active.take() {
        Some(ActiveUi::Diagram(mut diagram)) => {
            match event.key {
                "key.keyboard.escape" | "key.keyboard.e" => {
                    s.want_close = true;
                    return Flow::Cancel;
                }
                "key.keyboard.left" => diagram.cycle(-1),
                "key.keyboard.right" => diagram.cycle(1),
                _ => {
                    s.active = Some(ActiveUi::Diagram(diagram));
                    return Flow::Continue;
                }
            }
            s.active = Some(ActiveUi::Diagram(diagram));
            return Flow::Cancel;
        }
        Some(ActiveUi::ValueBox(vb)) => {
            if event.key == "key.keyboard.enter" || event.key == "key.keyboard.kp.enter" {
                s.outbox.push(ClientMsg::SetBlockSetting {
                    vessel_id: vb.vessel_id,
                    block_index: vb.block_index,
                    kind: vb.kind,
                    value: vb.value,
                });
                s.want_close = true;
                return Flow::Cancel;
            }
            if event.key == "key.keyboard.escape" {
                s.want_close = true;
                return Flow::Cancel;
            }
            s.active = Some(ActiveUi::ValueBox(vb));
        }
        Some(ActiveUi::Cargo(cargo)) => {
            if event.key == "key.keyboard.escape" || event.key == "key.keyboard.e" {
                s.outbox.push(ClientMsg::CargoClose);
                s.want_close = true;
                return Flow::Cancel;
            }
            s.active = Some(ActiveUi::Cargo(cargo));
        }
        None => {}
    }
    Flow::Continue
}

pub(crate) fn screen_mouse_button_pressed_pre(
    host: &dyn ClientHost,
    event: &mut ScreenMouseButtonPressedPreEvent<'_>,
) -> Flow {
    if event.screen.id != "mod" || host.mod_screen() != Some(crate::ID) {
        return Flow::Continue;
    }
    let mouse = event.screen.mouse;
    let mut s = lock();
    let view = if s.last_screen[0] > 1.0 && s.last_screen[1] > 1.0 {
        s.last_screen
    } else {
        [
            event.screen.rect[0] * 2.0 + event.screen.rect[2],
            event.screen.rect[1] * 2.0 + event.screen.rect[3],
        ]
    };
    match s.active.as_mut() {
        Some(ActiveUi::Diagram(diagram)) => {
            if event.button == LEFT_MOUSE && diagram.click(view, mouse) {
                s.active = None;
                s.want_close = true;
            }
            Flow::Cancel
        }
        Some(ActiveUi::ValueBox(vb)) => {
            let (panel, bar, minus_btn, plus_btn, ok_btn, cancel_btn) = value_box_rects(view);
            if event.button == LEFT_MOUSE {
                if in_rect(mouse, bar) {
                    let f = ((mouse[0] - bar[0]) / bar[2]).clamp(0.0, 1.0);
                    vb.value = snap_value(
                        vb.min + ((vb.max - vb.min) as f32 * f).round() as i32,
                        vb.min,
                        vb.max,
                        vb.step,
                    );
                    vb.dragging = true;
                    return Flow::Cancel;
                }
                if in_rect(mouse, minus_btn) {
                    vb.value = snap_value(vb.value - vb.step, vb.min, vb.max, vb.step);
                    return Flow::Cancel;
                }
                if in_rect(mouse, plus_btn) {
                    vb.value = snap_value(vb.value + vb.step, vb.min, vb.max, vb.step);
                    return Flow::Cancel;
                }
                if in_rect(mouse, ok_btn) {
                    let msg = ClientMsg::SetBlockSetting {
                        vessel_id: vb.vessel_id,
                        block_index: vb.block_index,
                        kind: vb.kind,
                        value: vb.value,
                    };
                    s.outbox.push(msg);
                    s.active = None;
                    s.want_close = true;
                    return Flow::Cancel;
                }
                if in_rect(mouse, cancel_btn) || !in_rect(mouse, panel) {
                    s.active = None;
                    s.want_close = true;
                    return Flow::Cancel;
                }
            }
            Flow::Cancel
        }
        Some(ActiveUi::Cargo(cargo)) => {
            let (panel, close_btn) = cargo_panel_rect(view);
            let (vid, bidx) = (cargo.vessel_id, cargo.block_index);
            if event.button == LEFT_MOUSE && (in_rect(mouse, close_btn) || !in_rect(mouse, panel)) {
                s.outbox.push(ClientMsg::CargoClose);
                s.active = None;
                s.want_close = true;
                return Flow::Cancel;
            }
            if matches!(event.button, LEFT_MOUSE | RIGHT_MOUSE)
                && let Some((from_player, slot)) = cargo_slot_at(panel, mouse)
            {
                s.outbox.push(ClientMsg::CargoClick {
                    vessel_id: vid,
                    block_index: bidx,
                    from_player,
                    slot,
                    half: event.button == RIGHT_MOUSE,
                });
                return Flow::Cancel;
            }
            Flow::Cancel
        }
        None => Flow::Continue,
    }
}

pub(crate) fn screen_mouse_button_released_pre(
    host: &dyn ClientHost,
    event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
) -> Flow {
    if event.screen.id != "mod" || host.mod_screen() != Some(crate::ID) {
        return Flow::Continue;
    }
    let mut s = lock();
    if let Some(ActiveUi::ValueBox(vb)) = s.active.as_mut() {
        vb.dragging = false;
        return Flow::Cancel;
    }
    Flow::Continue
}

pub(crate) fn screen_mouse_scrolled_pre(
    host: &dyn ClientHost,
    event: &mut ScreenMouseScrolledPreEvent<'_>,
) -> Flow {
    if event.screen.id != "mod" || host.mod_screen() != Some(crate::ID) || event.scroll[1] == 0.0 {
        return Flow::Continue;
    }
    let mut s = lock();
    if let Some(ActiveUi::Diagram(diagram)) = s.active.as_mut() {
        diagram.cycle(if event.scroll[1] > 0.0 { -1 } else { 1 });
        return Flow::Cancel;
    }
    if let Some(ActiveUi::ValueBox(vb)) = s.active.as_mut() {
        let delta = if event.scroll[1] > 0.0 { vb.step } else { -vb.step };
        vb.value = snap_value(vb.value + delta, vb.min, vb.max, vb.step);
        return Flow::Cancel;
    }
    Flow::Continue
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_box_snaps_and_cargo_slot_grid_hits_accurately() {
        assert_eq!(snap_value(47, 15, 180, 15), 45);
        assert_eq!(snap_value(200, 15, 180, 15), 180);
        assert_eq!(snap_value(-5, 15, 180, 15), 15);
        assert_eq!(snap_value(-19, -64, 384, 8), -16);
        assert_eq!(format_value(VALUE_ALTITUDE_MIN, -16), ("Altitude Min (Y)", "Y -16".to_owned()));
        assert_eq!(format_value(VALUE_ALTITUDE_MAX, 320), ("Altitude Max (Y)", "Y 320".to_owned()));
        assert_eq!(format_value(VALUE_VELOCITY_MAX, 24), ("Velocity Max", "24 b/s".to_owned()));

        let (panel, _) = cargo_panel_rect([640.0, 360.0]);
        let r_cargo = cargo_slot_rect(panel, false, 5).expect("cargo slot 5");
        assert_eq!(cargo_slot_at(panel, [r_cargo[0] + 4.0, r_cargo[1] + 4.0]), Some((false, 5)));
        let r_hotbar = cargo_slot_rect(panel, true, 3).expect("hotbar slot 3");
        assert_eq!(cargo_slot_at(panel, [r_hotbar[0] + 4.0, r_hotbar[1] + 4.0]), Some((true, 3)));
    }
}
