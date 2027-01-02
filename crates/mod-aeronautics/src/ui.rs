//! Vessel diagram, ValueBox settings and onboard container inventory.

mod altitude;
mod computer;
mod diagram;
mod nameplate;
mod receiver;
mod typewriter;
use altitude::{AltitudeSensor, ClickAction as AltitudeClickAction};
use computer::Computer;
use diagram::Diagram;
pub(crate) use diagram::DiagramData;
use nameplate::{EditAction, NameplateScreen};
use typewriter::LinkedTypewriter;

use std::sync::{LazyLock, Mutex, PoisonError};

use create_kinetics::rules::gui_textures as tex;
use mod_api::{
    ClientHost, DrawContext, Flow, Identifier, PayloadBytes, PayloadId, ScreenClosingEvent,
    ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent,
    ScreenMouseScrolledPreEvent, ScreenRenderPostEvent,
};

use crate::interact::{
    VALUE_ALTITUDE_MAX, VALUE_ALTITUDE_MIN, VALUE_STEERING_LIMIT, VALUE_THROTTLE_TRIM,
    VALUE_VELOCITY_MAX, VALUE_WHEEL_STIFFNESS,
};
use crate::net::{ClientMsg, PAYLOAD_ID, ReceiverReading};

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
enum ValueBoxTarget {
    Vessel { vessel_id: u64, block_index: u32 },
    Ground { dimension: String, pos: [i32; 3] },
}

#[derive(Clone, Debug)]
struct ValueBoxUi {
    target: ValueBoxTarget,
    kind: u8,
    value: i32,
    min: i32,
    max: i32,
    step: i32,
    dragging: bool,
    last_shown: i32,
}

impl ValueBoxUi {
    fn setting_message(&self) -> ClientMsg {
        match &self.target {
            ValueBoxTarget::Vessel {
                vessel_id,
                block_index,
            } => ClientMsg::SetBlockSetting {
                vessel_id: *vessel_id,
                block_index: *block_index,
                kind: self.kind,
                value: self.value,
            },
            ValueBoxTarget::Ground { dimension, pos } => ClientMsg::SetGroundSetting {
                dimension: dimension.clone(),
                pos: *pos,
                kind: self.kind,
                value: self.value,
            },
        }
    }

    fn set_pointer(&mut self, bar: [f32; 4], mouse_x: f32) {
        if !self.dragging || !mouse_x.is_finite() {
            return;
        }
        let fraction = ((mouse_x - bar[0] - 4.) / (bar[2] - 8.).max(1.)).clamp(0., 1.);
        self.value = snap_value(
            self.min + ((self.max - self.min) as f32 * fraction).round() as i32,
            self.min,
            self.max,
            self.step,
        );
    }

    fn release(&mut self, bar: [f32; 4], mouse_x: f32) {
        self.set_pointer(bar, mouse_x);
        self.dragging = false;
    }

    fn step_by(&mut self, direction: i32) {
        self.dragging = false;
        self.value = snap_value(
            self.value + direction * self.step,
            self.min,
            self.max,
            self.step,
        );
    }
}

#[derive(Clone, Debug)]
struct CargoUi {
    revision: u64,
    vessel_id: u64,
    block_index: u32,
    title: String,
    cargo_slots: Vec<(u8, String, u32)>,
    player_slots: Vec<(u8, String, u32)>,
}

#[derive(Debug)]
enum ActiveUi {
    Computer(Computer),
    Diagram(Diagram),
    AltitudeSensor(AltitudeSensor),
    LinkedTypewriter(LinkedTypewriter),
    Nameplate(NameplateScreen),
    Receiver(receiver::ReceiverRange),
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
    open_diagram(Diagram::new(vessel_id, block_index, mass_kg, glue_zones));
}

pub(crate) fn queue_ground_diagram(data: crate::net::GroundDiagram) {
    open_diagram(Diagram::ground(data));
}

pub(crate) fn queue_flight_computer(survey: crate::net::Survey) {
    let mut s = lock();
    s.close_active();
    s.active = Some(ActiveUi::Computer(Computer::new(survey)));
    s.want_open = true;
    s.want_close = false;
}

fn open_diagram(diagram: Diagram) {
    let mut s = lock();
    s.close_active();
    s.active = Some(ActiveUi::Diagram(diagram));
    s.want_open = true;
    s.want_close = false;
}

/// Android sends the primary press immediately on a slider screen.
pub fn value_box_open() -> bool {
    matches!(
        &lock().active,
        Some(ActiveUi::ValueBox(_) | ActiveUi::AltitudeSensor(_) | ActiveUi::Receiver(_))
    )
}

/// Drop capture without moving a slider or submitting a setting on focus loss.
pub fn cancel_value_drag() {
    if let Some(screen) = lock().active.as_mut() {
        screen.cancel_drag();
    }
}

impl ActiveUi {
    fn cancel_drag(&mut self) {
        match self {
            Self::ValueBox(vb) => vb.dragging = false,
            Self::AltitudeSensor(sensor) => sensor.cancel_drag(),
            Self::Receiver(receiver) => receiver.cancel_drag(),
            _ => {}
        }
    }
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
    s.close_active();
    s.active = Some(ActiveUi::ValueBox(ValueBoxUi {
        target: ValueBoxTarget::Vessel {
            vessel_id,
            block_index,
        },
        kind,
        value: snap_value(current, min, max, step),
        min,
        max,
        step: step.max(1),
        dragging: false,
        last_shown: snap_value(current, min, max, step),
    }));
    s.want_open = true;
    s.want_close = false;
}

pub(crate) fn queue_ground_value_box(dimension: String, pos: [i32; 3], kind: u8, current: i32) {
    let Some(range) = crate::interact::ground_range(kind) else {
        return;
    };
    let (min, max) = range.into_inner();
    let value = current.clamp(min, max);
    let mut s = lock();
    s.close_active();
    s.active = Some(ActiveUi::ValueBox(ValueBoxUi {
        target: ValueBoxTarget::Ground { dimension, pos },
        kind,
        value,
        min,
        max,
        step: 1,
        dragging: false,
        last_shown: value,
    }));
    s.want_open = true;
    s.want_close = false;
}

pub(crate) fn queue_receiver_range(
    dimension: String,
    pos: [i32; 3],
    range: [i32; 2],
    closest: f64,
) {
    queue_receiver(receiver::ReceiverRange::new(dimension, pos, range, closest));
}

pub(crate) fn queue_vessel_receiver(
    dimension: String,
    session: u64,
    range: [i32; 2],
    reading: ReceiverReading,
) {
    queue_receiver(receiver::ReceiverRange::aboard(
        dimension, session, range, reading,
    ));
}

pub(crate) fn update_vessel_receiver(session: u64, reading: Option<ReceiverReading>) {
    let mut s = lock();
    if let Some(ActiveUi::Receiver(screen)) = s.active.as_mut()
        && !screen.update(session, reading)
    {
        // Reject any unsent changes when the server invalidates this editor.
        s.active = None;
        s.want_open = false;
        s.want_close = true;
    }
}

fn queue_receiver(screen: receiver::ReceiverRange) {
    let mut s = lock();
    s.close_active();
    s.active = Some(ActiveUi::Receiver(screen));
    s.want_open = true;
    s.want_close = false;
}

pub(crate) fn queue_altitude_sensor(vessel_id: u64, block_index: u32, min_y: i32, max_y: i32) {
    let mut s = lock();
    s.close_active();
    s.active = Some(ActiveUi::AltitudeSensor(AltitudeSensor::new(
        vessel_id,
        block_index,
        min_y,
        max_y,
    )));
    s.want_open = true;
    s.want_close = false;
}

pub(crate) fn close_typewriter(vessel_id: u64, block_index: u32) {
    let mut s = lock();
    if let Some(ActiveUi::LinkedTypewriter(screen)) = &s.active
        && screen.target() == (vessel_id, block_index)
    {
        // The server already revoked control. Do not echo a close on a new session.
        s.active = None;
        s.want_open = false;
        s.want_close = true;
    }
}

pub(crate) fn queue_linked_typewriter(
    vessel_id: u64,
    block_index: u32,
    held_item: String,
    frequencies: Vec<[String; 2]>,
) {
    let mut s = lock();
    s.close_active();
    s.active = Some(ActiveUi::LinkedTypewriter(LinkedTypewriter::new(
        vessel_id,
        block_index,
        held_item,
        frequencies,
    )));
    s.want_open = true;
    s.want_close = false;
}

pub(crate) fn queue_nameplate(host: &dyn ClientHost, vessel_id: u64, block_index: u32, name: &str) {
    let screen = NameplateScreen::new(host, vessel_id, block_index, name);
    let mut s = lock();
    s.close_active();
    s.active = Some(ActiveUi::Nameplate(screen));
    s.want_open = true;
    s.want_close = false;
}

/// Used by the game's IME and controller/touch keyboard while our screen is open.
pub fn nameplate_typing() -> bool {
    matches!(lock().active.as_ref(), Some(ActiveUi::Nameplate(screen)) if screen.typing())
}

/// A controller activates a drawn widget without firing the mod mouse hooks.
pub fn nameplate_pad_click(host: &dyn ClientHost, at: [f32; 2]) -> bool {
    let mut s = lock();
    let view = s.last_screen;
    let Some(ActiveUi::Nameplate(plate)) = s.active.as_mut() else {
        return false;
    };
    if view[0] > 1.0 && view[1] > 1.0 {
        let action = plate.click(host, view, at, LEFT_MOUSE, 0);
        plate.widgets.mouse_released(LEFT_MOUSE);
        s.nameplate_action(action);
    }
    true
}

impl UiState {
    fn close_active(&mut self) {
        match self.active.take() {
            Some(ActiveUi::Cargo(_)) => self.outbox.push(ClientMsg::CargoClose),
            Some(ActiveUi::Receiver(screen)) => screen.close(&mut self.outbox),
            Some(ActiveUi::LinkedTypewriter(typewriter)) => typewriter.close(&mut self.outbox),
            _ => {}
        }
    }

    fn nameplate_action(&mut self, action: EditAction) {
        match action {
            EditAction::Editing => return,
            EditAction::Apply(msg) => self.outbox.push(msg),
            EditAction::Cancel => {}
        }
        self.active = None;
        self.want_close = true;
    }
}

pub(crate) fn update_cargo(
    id: u64,
    index: u32,
    revision: u64,
    slots: Vec<(u8, String, u32)>,
    player: Option<Vec<(u8, String, u32)>>,
) {
    if let Some(ActiveUi::Cargo(cargo)) = lock().active.as_mut()
        && (cargo.vessel_id, cargo.block_index) == (id, index)
        && revision >= cargo.revision
    {
        cargo.revision = revision;
        cargo.cargo_slots = slots;
        if let Some(player) = player {
            cargo.player_slots = player;
        }
    }
}

pub(crate) fn queue_cargo(
    vessel_id: u64,
    block_index: u32,
    revision: u64,
    title: String,
    cargo_slots: Vec<(u8, String, u32)>,
    player_slots: Vec<(u8, String, u32)>,
) {
    let mut s = lock();
    let already_cargo = matches!(s.active, Some(ActiveUi::Cargo(_)));
    if !already_cargo {
        s.close_active();
    }
    s.active = Some(ActiveUi::Cargo(CargoUi {
        revision,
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
    // Physical typewriter keys are polled: the screen events only report presses.
    let poll_msgs = {
        let mut s = lock();
        match s.active.as_mut() {
            Some(ActiveUi::LinkedTypewriter(typewriter)) => typewriter.poll(host),
            Some(ActiveUi::Computer(screen)) if !screen.in_dimension(host.dimension()) => {
                s.active = None;
                s.want_open = false;
                s.want_close = true;
                Vec::new()
            }
            Some(ActiveUi::Diagram(diagram)) if !diagram.in_dimension(host.dimension()) => {
                // Ground diagrams are snapshots of one dimension and cannot follow a world change.
                s.active = None;
                s.want_open = false;
                s.want_close = true;
                Vec::new()
            }
            Some(ActiveUi::Receiver(receiver::ReceiverRange { dimension, .. }))
            | Some(ActiveUi::ValueBox(ValueBoxUi {
                target: ValueBoxTarget::Ground { dimension, .. },
                ..
            })) if dimension.as_str() != host.dimension() => {
                // Do not commit an edit to matching coordinates in another world.
                s.active = None;
                s.want_open = false;
                s.want_close = true;
                Vec::new()
            }
            Some(ActiveUi::Receiver(screen)) => screen.tick(host).into_iter().collect(),
            _ => Vec::new(),
        }
    };
    if !poll_msgs.is_empty() {
        lock().outbox.extend(poll_msgs);
    }
    let (open_now, close_now, msgs) = {
        let mut s = lock();
        let open_now = std::mem::take(&mut s.want_open);
        let close_now = std::mem::take(&mut s.want_close);
        let msgs = std::mem::take(&mut s.outbox);
        (open_now, close_now, msgs)
    };
    for msg in msgs {
        if let ClientMsg::SetReceiverRange { dimension, .. }
        | ClientMsg::SetGroundSetting { dimension, .. } = &msg
            && dimension != host.dimension()
        {
            continue;
        }
        let _ = host.send_payload_to_server(
            &PayloadId(PAYLOAD_ID.to_owned()),
            PayloadBytes(msg.encode()),
        );
    }
    if close_now && host.mod_screen() == Some(crate::ID) {
        host.mod_screen_close(crate::ID);
    } else if open_now && host.mod_screen() != Some(crate::ID) && !host.mod_screen_open(crate::ID) {
        let mut s = lock();
        if matches!(s.active, Some(ActiveUi::LinkedTypewriter(_))) {
            // A refused screen must not reserve a machine or keep polling keys.
            s.close_active();
        }
        s.want_open = false;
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
        VALUE_WHEEL_STIFFNESS => (
            "offroad.scroll_option.suspension_strength",
            value.to_string(),
        ),
        VALUE_THROTTLE_TRIM => ("Throttle Trim", format!("{value:+}%")),
        VALUE_ALTITUDE_MIN => ("Altitude Min (Y)", format!("Y {value}")),
        VALUE_ALTITUDE_MAX => ("Altitude Max (Y)", format!("Y {value}")),
        VALUE_VELOCITY_MAX => ("Velocity Max", format!("{value} b/s")),
        kind if crate::interact::gimbal_face(kind).is_some() => {
            ("tachyon_aeronautics.gimbal.tilt_limit", format!("{value}°"))
        }
        _ => ("Setting", value.to_string()),
    }
}

fn value_box_rects(
    screen: [f32; 2],
) -> ([f32; 4], [f32; 4], [f32; 4], [f32; 4], [f32; 4], [f32; 4]) {
    let pw = (screen[0] - 8.).clamp(88., 256.).floor();
    let ph = (screen[1] - 6.).clamp(58., 98.).floor();
    let x = ((screen[0] - pw) * 0.5).floor();
    let y = ((screen[1] - ph) * 0.5).floor();
    let panel = [x, y, pw, ph];
    // Compact screens keep the number, full brass track and four buttons.
    let track_y = if ph < 74. { 15. } else { (ph * 0.39).floor() };
    let bar = [x + 10., y + track_y, pw - 20., 16.];
    let button_w = ((pw - 32.) / 4.).floor();
    let button_y = (y + ph - 26.).max(bar[1] + bar[3] + 4.);
    let button = |i: f32| {
        [
            x + 10. + i * (button_w + 4.),
            button_y,
            button_w,
            (y + ph - button_y - 3.).min(20.),
        ]
    };
    (panel, bar, button(0.), button(1.), button(2.), button(3.))
}

/// Render the same complete brass frame and centre tiles as the Create
/// board. A cropped 16x16 corner of this sheet spans unrelated sprites.
fn draw_slider(draw: &mut dyn DrawContext, bar: [f32; 4], vb: &ValueBoxUi) {
    let [x, y, w, h] = bar.map(|v| v as i32);
    let width = w - 8;
    let blit =
        |draw: &mut dyn DrawContext, b: tex::Blit| draw.sprite(&b.sprite, b.src, b.dst, b.tint());
    let textured = blit(
        draw,
        tex::VALUE_SETTINGS_BAR_BG.stretched(x + 3, y + 3, w - 6, h - 6),
    );
    let fraction =
        |value| ((value - vb.min) as f32 / (vb.max - vb.min).max(1) as f32).clamp(0., 1.);
    let at = |value| bar[0] + 4. + width as f32 * fraction(value);
    if textured {
        for b in tex::brass_frame(x, y, w, h)
            .into_iter()
            .chain(tex::bar_tiles(x + 4, y + 4, width))
        {
            blit(draw, b);
        }
    } else {
        draw_box(draw, bar, BAR_BG, BRASS);
        draw.fill(
            [
                bar[0] + 4.,
                bar[1] + 4.,
                width as f32 * fraction(vb.value),
                8.,
            ],
            BAR_FILL,
        );
    }
    let interval = match vb.kind {
        crate::interact::VALUE_TORSION => 45,
        crate::interact::VALUE_RPM => 32,
        crate::interact::VALUE_SIGNAL => 5,
        _ => ((vb.max - vb.min) / 8).max(vb.step),
    };
    let first = vb.min + (-vb.min).rem_euclid(interval);
    for value in (first..=vb.max).step_by(interval as usize) {
        let mark = (at(value).round() as i32 - 3).clamp(x + 4, x + w - 11);
        if textured {
            blit(draw, tex::VALUE_SETTINGS_MILESTONE.render(mark, y + 4));
        } else {
            draw.fill([mark as f32 + 3., bar[1] + 9., 1., 3.], BRASS);
        }
    }
    let cx = at(vb.value);
    if textured {
        let (cursor, _) = tex::cursor(0., cx, bar[1] + 8.);
        for b in cursor {
            blit(draw, b);
        }
    } else {
        draw.fill([cx - 2., bar[1] + 1., 4., 14.], TEXT_LIGHT);
    }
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

fn fit_label(draw: &dyn DrawContext, text: &str, available: f32) -> String {
    let mut label = text.to_owned();
    if draw.text_width(text) > available {
        let max = available - draw.text_width("\u{2026}");
        if max < 0. {
            return String::new();
        }
        while !label.is_empty() && draw.text_width(&label) > max {
            label.pop();
        }
        label.push('\u{2026}');
    }
    label
}

pub(super) fn draw_box(draw: &mut dyn DrawContext, rect: [f32; 4], bg: u32, border: u32) {
    let [x, y, w, h] = rect;
    draw.fill(rect, bg);
    draw.fill([x, y, w, 1.0], border);
    draw.fill([x, y + h - 1.0, w, 1.0], border);
    draw.fill([x, y, 1.0, h], border);
    draw.fill([x + w - 1.0, y, 1.0, h], border);
}

pub(super) fn draw_button(
    draw: &mut dyn DrawContext,
    rect: [f32; 4],
    label: &str,
    bg: u32,
    hovered: bool,
) {
    let border = if hovered { 0xFF_FFF0C2 } else { BRASS };
    draw_box(draw, rect, bg, border);
    let tw = draw.text_width(label);
    draw.text(
        label,
        [
            rect[0] + (rect[2] - tw) * 0.5,
            rect[1] + (rect[3] - 8.0) * 0.5,
        ],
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
        let Some(r) = cargo_slot_rect(panel, from_player, idx) else {
            continue;
        };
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
                draw.text(
                    &txt,
                    [r[0] + r[2] - tw - 1.5, r[1] + r[3] - 9.0],
                    TEXT_LIGHT,
                    true,
                );
            }
        }
    }
}

pub(crate) fn screen_render_post(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    if event.screen.id != "mod" || host.mod_screen() != Some(crate::ID) {
        return;
    }
    let screen = event.draw.size();
    let mut s = lock();
    s.last_screen = screen;
    // Drawing the live field retains its scroll offset and glyph edges for pointer selection.
    let Some(ui) = s.active.as_mut() else { return };
    let mouse = event.screen.mouse;
    event.draw.fill([0.0, 0.0, screen[0], screen[1]], BG_DIM);

    match ui {
        ActiveUi::Nameplate(plate) => plate.render(host, event.draw, mouse),
        ActiveUi::Receiver(panel) => {
            panel.render(host, event.draw, mouse, event.screen.partial_tick)
        }
        ActiveUi::Computer(computer) => {
            // Structural messages belong to the add-on and carry their full key.
            let tr = |key: &str| {
                let key = if key.contains('.') {
                    key.to_owned()
                } else {
                    format!("tachyon_aeronautics.computer.{key}")
                };
                host.translate(&key).unwrap_or(key)
            };
            computer.render(&tr, event.draw, mouse);
        }
        ActiveUi::Diagram(diagram) => {
            diagram.render(host, event.draw, mouse);
        }
        ActiveUi::AltitudeSensor(sensor) => {
            sensor.drag(screen, mouse[0], false);
            sensor.render(host, event.draw, mouse);
        }
        ActiveUi::LinkedTypewriter(typewriter) => {
            typewriter.render(host, event.draw, mouse);
        }
        ActiveUi::ValueBox(vb) => {
            let (panel, bar, minus_btn, plus_btn, ok_btn, cancel_btn) = value_box_rects(screen);
            draw_box(event.draw, panel, PANEL_BG, BRASS);
            vb.set_pointer(bar, mouse[0]);
            if vb.last_shown != vb.value {
                crate::fx::slider_step(host, vb.value, vb.min, vb.max);
                vb.last_shown = vb.value;
            }
            let translated;
            let (title, val_label) = match vb.kind {
                crate::interact::VALUE_TORSION => {
                    let key = create_kinetics::rules::value_box_blocks::ANGLE_LABEL;
                    translated = host.translate(key).unwrap_or_else(|| key.into());
                    let unit = host
                        .translate("tachyon_aeronautics.torsion.degrees")
                        .unwrap_or_default();
                    (translated.as_str(), format!("{}{unit}", vb.value))
                }
                crate::interact::VALUE_RPM | crate::interact::VALUE_SIGNAL => {
                    let key = if vb.kind == crate::interact::VALUE_RPM {
                        "tachyon_aeronautics.drive.rpm"
                    } else {
                        "tachyon_aeronautics.drive.signal"
                    };
                    translated = host.translate(key).unwrap_or_else(|| key.into());
                    (translated.as_str(), vb.value.to_string())
                }
                kind if crate::interact::ground_range(kind).is_some() => {
                    let (key, value) = format_value(vb.kind, vb.value);
                    translated = host.translate(key).unwrap_or_else(|| key.into());
                    (translated.as_str(), value)
                }
                _ => format_value(vb.kind, vb.value),
            };
            let label = fit_label(event.draw, title, panel[2] - 14.);
            let val_label = fit_label(event.draw, &val_label, panel[2] - 14.);
            let middle = panel[0] + panel[2] * 0.5;
            let value_y = if panel[3] >= 74. {
                let title_x = middle - event.draw.text_width(&label) * 0.5;
                event
                    .draw
                    .text(&label, [title_x, panel[1] + 6.], TEXT_LIGHT, true);
                panel[1] + 17.
            } else {
                panel[1] + 4.
            };
            let value_x = middle - event.draw.text_width(&val_label) * 0.5;
            event
                .draw
                .text(&val_label, [value_x, value_y], BAR_FILL, true);
            draw_slider(event.draw, bar, vb);

            draw_button(
                event.draw,
                minus_btn,
                "-",
                BTN_NEUTRAL,
                in_rect(mouse, minus_btn),
            );
            draw_button(
                event.draw,
                plus_btn,
                "+",
                BTN_NEUTRAL,
                in_rect(mouse, plus_btn),
            );
            draw_button(event.draw, ok_btn, "OK", BTN_OK, in_rect(mouse, ok_btn));
            draw_button(
                event.draw,
                cancel_btn,
                "X",
                BTN_CLOSE,
                in_rect(mouse, cancel_btn),
            );
        }
        ActiveUi::Cargo(cargo) => {
            let (panel, close_btn) = cargo_panel_rect(screen);
            draw_box(event.draw, panel, PANEL_BG, BRASS);
            draw_box(
                event.draw,
                [panel[0] + 6.0, panel[1] + 21.0, panel[2] - 12.0, 152.0],
                PANEL_INNER,
                0xFF_5A452C,
            );
            event.draw.text(
                &cargo.title,
                [panel[0] + 12.0, panel[1] + 8.0],
                TEXT_LIGHT,
                true,
            );
            draw_button(
                event.draw,
                close_btn,
                "X",
                BTN_CLOSE,
                in_rect(mouse, close_btn),
            );
            draw_slot_grid(
                host,
                event.draw,
                panel,
                false,
                &cargo.cargo_slots,
                0..27,
                mouse,
            );
            event.draw.text(
                "Inventory",
                [panel[0] + 12.0, panel[1] + 81.0],
                TEXT_MUTED,
                true,
            );
            draw_slot_grid(
                host,
                event.draw,
                panel,
                true,
                &cargo.player_slots,
                9..36,
                mouse,
            );
            draw_slot_grid(
                host,
                event.draw,
                panel,
                true,
                &cargo.player_slots,
                0..9,
                mouse,
            );
            event.draw.text(
                "L-Click: Stack | R-Click: 1/2",
                [panel[0] + 12.0, panel[1] + 178.0],
                TEXT_MUTED,
                false,
            );
        }
    }
}

pub(crate) fn screen_closing(_host: &dyn ClientHost, event: &mut ScreenClosingEvent<'_>) {
    if event.screen.id == "mod" {
        let mut s = lock();
        s.close_active();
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
        Some(ActiveUi::Receiver(panel)) => {
            if matches!(
                event.key,
                "key.keyboard.enter"
                    | "key.keyboard.kp.enter"
                    | "key.keyboard.escape"
                    | "key.keyboard.e"
            ) {
                panel.close(&mut s.outbox);
                s.want_close = true;
                return Flow::Cancel;
            }
            s.active = Some(ActiveUi::Receiver(panel));
        }
        Some(ActiveUi::Nameplate(mut plate)) => {
            let action = plate.key(host, event.key, event.modifiers);
            s.active = Some(ActiveUi::Nameplate(plate));
            s.nameplate_action(action);
            return Flow::Cancel;
        }
        Some(ActiveUi::Computer(computer)) => {
            if matches!(event.key, "key.keyboard.escape" | "key.keyboard.e") {
                s.want_close = true;
                return Flow::Cancel;
            }
            s.active = Some(ActiveUi::Computer(computer));
        }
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
                s.outbox.push(vb.setting_message());
                s.want_close = true;
                return Flow::Cancel;
            }
            if event.key == "key.keyboard.escape" {
                s.want_close = true;
                return Flow::Cancel;
            }
            s.active = Some(ActiveUi::ValueBox(vb));
        }
        Some(ActiveUi::AltitudeSensor(sensor)) => {
            if event.key == "key.keyboard.enter" || event.key == "key.keyboard.kp.enter" {
                s.outbox.extend(sensor.messages());
                s.want_close = true;
                return Flow::Cancel;
            }
            if event.key == "key.keyboard.escape" || event.key == "key.keyboard.e" {
                s.want_close = true;
                return Flow::Cancel;
            }
            s.active = Some(ActiveUi::AltitudeSensor(sensor));
        }
        Some(ActiveUi::LinkedTypewriter(typewriter)) => {
            // E is a typewriter key here (polled in `tick`), never a close key.
            if event.key == "key.keyboard.escape"
                || event.key == "key.keyboard.enter"
                || event.key == "key.keyboard.kp.enter"
            {
                typewriter.close(&mut s.outbox);
                s.want_close = true;
                return Flow::Cancel;
            }
            s.active = Some(ActiveUi::LinkedTypewriter(typewriter));
            return Flow::Cancel;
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

pub(crate) fn screen_char_typed_pre(
    host: &dyn ClientHost,
    event: &mut mod_api::ScreenCharTypedPreEvent<'_>,
) -> Flow {
    if event.screen.id == "mod"
        && host.mod_screen() == Some(crate::ID)
        && let Some(ActiveUi::Nameplate(plate)) = lock().active.as_mut()
    {
        plate.type_char(host, event.c);
        return Flow::Cancel;
    }
    Flow::Continue
}

pub(crate) fn screen_mouse_dragged_pre(
    host: &dyn ClientHost,
    event: &mut mod_api::ScreenMouseDraggedPreEvent<'_>,
) -> Flow {
    if event.screen.id == "mod" && host.mod_screen() == Some(crate::ID) {
        let mut state = lock();
        let size = state.last_screen;
        match state.active.as_mut() {
            Some(ActiveUi::Nameplate(plate)) => {
                plate
                    .widgets
                    .mouse_dragged(host, event.screen.mouse, event.button);
                return Flow::Cancel;
            }
            Some(ActiveUi::Receiver(panel)) if event.button == LEFT_MOUSE => {
                panel.drag(size, event.screen.mouse, false);
                return Flow::Cancel;
            }
            Some(ActiveUi::ValueBox(vb)) if event.button == LEFT_MOUSE => {
                vb.set_pointer(value_box_rects(size).1, event.screen.mouse[0]);
                return Flow::Cancel;
            }
            Some(ActiveUi::AltitudeSensor(sensor)) if event.button == LEFT_MOUSE => {
                sensor.drag(size, event.screen.mouse[0], false);
                return Flow::Cancel;
            }
            _ => {}
        }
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
    if let Some(ActiveUi::AltitudeSensor(sensor)) = s.active.as_mut() {
        let action = if event.button == LEFT_MOUSE {
            sensor.mouse_click(view, mouse)
        } else {
            None
        };
        match action {
            Some(AltitudeClickAction::Apply) => {
                let messages = sensor.messages();
                s.outbox.extend(messages);
                s.active = None;
                s.want_close = true;
            }
            Some(AltitudeClickAction::Close) => {
                s.active = None;
                s.want_close = true;
            }
            None => {}
        }
        return Flow::Cancel;
    }
    if matches!(s.active, Some(ActiveUi::LinkedTypewriter(_))) {
        let outcome = if event.button == LEFT_MOUSE {
            match s.active.as_mut() {
                Some(ActiveUi::LinkedTypewriter(typewriter)) => {
                    Some(typewriter.mouse_click(view, mouse))
                }
                _ => None,
            }
        } else {
            None
        };
        if let Some(outcome) = outcome {
            s.outbox.extend(outcome.msgs);
            if outcome.close {
                s.close_active();
                s.want_close = true;
            }
        }
        return Flow::Cancel;
    }
    match s.active.as_mut() {
        Some(ActiveUi::Receiver(panel)) => {
            if event.button == LEFT_MOUSE && panel.click(view, mouse) {
                s.close_active();
                s.want_close = true;
            }
            Flow::Cancel
        }
        Some(ActiveUi::Nameplate(plate)) => {
            let action = plate.click(host, view, mouse, event.button, event.modifiers);
            s.nameplate_action(action);
            Flow::Cancel
        }
        Some(ActiveUi::Computer(computer)) => {
            if event.button == LEFT_MOUSE && computer.click(view, mouse) {
                s.active = None;
                s.want_close = true;
            }
            Flow::Cancel
        }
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
                if in_rect(mouse, [bar[0] - 2., bar[1] - 3., bar[2] + 4., bar[3] + 6.]) {
                    vb.dragging = true;
                    vb.set_pointer(bar, mouse[0]);
                    return Flow::Cancel;
                }
                if in_rect(mouse, minus_btn) {
                    vb.step_by(-1);
                    return Flow::Cancel;
                }
                if in_rect(mouse, plus_btn) {
                    vb.step_by(1);
                    return Flow::Cancel;
                }
                if in_rect(mouse, ok_btn) {
                    let msg = vb.setting_message();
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
        Some(ActiveUi::AltitudeSensor(_)) | Some(ActiveUi::LinkedTypewriter(_)) => Flow::Cancel,
        Some(ActiveUi::Cargo(cargo)) => {
            let (panel, close_btn) = cargo_panel_rect(view);
            let (vid, bidx, revision) = (cargo.vessel_id, cargo.block_index, cargo.revision);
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
                    revision,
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
    if let Some(ActiveUi::Nameplate(plate)) = s.active.as_mut() {
        plate.widgets.mouse_released(event.button);
        return Flow::Cancel;
    }
    let size = s.last_screen;
    if let Some(ActiveUi::Receiver(panel)) = s.active.as_mut() {
        if event.button == LEFT_MOUSE {
            panel.drag(size, event.screen.mouse, true);
        }
        return Flow::Cancel;
    }
    if let Some(ActiveUi::AltitudeSensor(sensor)) = s.active.as_mut() {
        if event.button == LEFT_MOUSE {
            sensor.drag(size, event.screen.mouse[0], true);
        }
        return Flow::Cancel;
    }
    if let Some(ActiveUi::ValueBox(vb)) = s.active.as_mut() {
        if event.button == LEFT_MOUSE {
            vb.release(value_box_rects(size).1, event.screen.mouse[0]);
        }
        return Flow::Cancel;
    }
    if let Some(ActiveUi::LinkedTypewriter(typewriter)) = s.active.as_mut() {
        let released = typewriter.mouse_release();
        s.outbox.extend(released);
        return Flow::Cancel;
    }
    Flow::Continue
}

pub(crate) fn screen_mouse_scrolled_pre(
    host: &dyn ClientHost,
    event: &mut ScreenMouseScrolledPreEvent<'_>,
) -> Flow {
    if event.screen.id != "mod"
        || host.mod_screen() != Some(crate::ID)
        || !event.scroll[1].is_finite()
        || event.scroll[1] == 0.0
    {
        return Flow::Continue;
    }
    let mut s = lock();
    if let Some(ActiveUi::Diagram(diagram)) = s.active.as_mut() {
        diagram.cycle(if event.scroll[1] > 0.0 { -1 } else { 1 });
        return Flow::Cancel;
    }
    if let Some(ActiveUi::ValueBox(vb)) = s.active.as_mut() {
        vb.step_by(if event.scroll[1] > 0. { 1 } else { -1 });
        return Flow::Cancel;
    }
    let screen = s.last_screen;
    let mouse = event.screen.mouse;
    let direction = if event.scroll[1] > 0.0 { 1 } else { -1 };
    if let Some(ActiveUi::Receiver(panel)) = s.active.as_mut() {
        let shift = host.is_key_down("key.keyboard.left.shift")
            || host.is_key_down("key.keyboard.right.shift");
        panel.scroll(screen, mouse, direction, shift);
        return Flow::Cancel;
    }
    if let Some(ActiveUi::AltitudeSensor(sensor)) = s.active.as_mut() {
        sensor.scroll(screen, mouse, direction);
        return Flow::Cancel;
    }
    Flow::Continue
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vessel_slider_handles_release_only_travel_and_limits_on_compact_screens() {
        let mut vb = ValueBoxUi {
            target: ValueBoxTarget::Vessel {
                vessel_id: 1,
                block_index: 0,
            },
            kind: crate::interact::VALUE_RPM,
            value: 0,
            min: -256,
            max: 256,
            step: 4,
            dragging: false,
            last_shown: 0,
        };
        for screen in [
            [96., 64.],
            [128., 72.],
            [160., 84.],
            [210., 122.],
            [640., 360.],
        ] {
            let (panel, bar, minus, plus, ok, cancel) = value_box_rects(screen);
            assert!(panel[0] >= 0. && panel[1] >= 0.);
            assert!(panel[0] + panel[2] <= screen[0] && panel[1] + panel[3] <= screen[1]);
            assert!(bar[1] + bar[3] + 3. < ok[1]);
            for [x, y, w, h] in [bar, minus, plus, ok, cancel] {
                assert!(in_rect([x, y], panel) && in_rect([x + w, y + h], panel));
            }
            assert!(minus[0] + minus[2] < plus[0] && plus[0] + plus[2] < ok[0]);
            vb.dragging = true;
            vb.set_pointer(bar, bar[0] - 32.);
            assert_eq!(vb.value, -256);
            vb.set_pointer(bar, bar[0] + bar[2] / 2.);
            assert_eq!(vb.value, 0);
            vb.release(bar, bar[0] + bar[2] + 30.);
            vb.set_pointer(bar, 0.);
            assert_eq!(vb.value, 256);
            vb.step_by(-1);
            assert_eq!(vb.value, 252);
            vb.dragging = true;
            let mut active = ActiveUi::ValueBox(vb.clone());
            active.cancel_drag();
            let ActiveUi::ValueBox(mut cancelled) = active else {
                unreachable!()
            };
            cancelled.release(bar, 0.);
            assert_eq!(cancelled.value, 252);
        }
    }

    #[test]
    fn value_box_snaps_and_cargo_slot_grid_hits_accurately() {
        assert_eq!(snap_value(47, 15, 180, 15), 45);
        assert_eq!(snap_value(200, 15, 180, 15), 180);
        assert_eq!(snap_value(-5, 15, 180, 15), 15);
        assert_eq!(snap_value(-19, -64, 384, 8), -16);
        assert_eq!(
            format_value(VALUE_ALTITUDE_MIN, -16),
            ("Altitude Min (Y)", "Y -16".to_owned())
        );
        assert_eq!(
            format_value(VALUE_ALTITUDE_MAX, 320),
            ("Altitude Max (Y)", "Y 320".to_owned())
        );
        assert_eq!(
            format_value(VALUE_VELOCITY_MAX, 24),
            ("Velocity Max", "24 b/s".to_owned())
        );

        let (panel, _) = cargo_panel_rect([640.0, 360.0]);
        let r_cargo = cargo_slot_rect(panel, false, 5).expect("cargo slot 5");
        assert_eq!(
            cargo_slot_at(panel, [r_cargo[0] + 4.0, r_cargo[1] + 4.0]),
            Some((false, 5))
        );
        let r_hotbar = cargo_slot_rect(panel, true, 3).expect("hotbar slot 3");
        assert_eq!(
            cargo_slot_at(panel, [r_hotbar[0] + 4.0, r_hotbar[1] + 4.0]),
            Some((true, 3))
        );
    }
}
