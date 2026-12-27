//! The client's half of using a value box: holding the right button on a box, and the value board that opens
//! (`ValueSettingsClient`, `ValueSettingsScreen`, `ValueSettingsPacket`). The box looked at, what a held click
//! decides and the layout of the board are rules (`create_kinetics::rules::value_box*`); this reads the buttons and
//! the pointer, draws the board on a mod screen of its own (`Host::mod_screen_open`) and sends the answer to the
//! server (`create:value_box`).
//!
//! Known differences from Create, for the README (the board's look is `rules::value_box_board`'s note):
//! - The board is drawn with Create's `value_settings.png` (brass frames, bars, milestones, cursor; imported from the player's
//!   jar at staging, layout in `rules::gui_textures`) and falls back to flat rectangles where the sheet is missing. The board
//!   doesn't fade in, and an option's icon (`ScrollOptionSettingsFormatter.getIcon`) is still its name.
//! - Horizon can't move the pointer, so the board doesn't open with the pointer on the box's current value: the
//!   current value is marked on the bar and stays selected until the pointer moves (or the wheel is turned); then
//!   the value under the pointer is the one set.

use std::sync::{Mutex, PoisonError, mpsc};

use crate::compat::{
    ClientTickPostEvent, Flow, Hooks, Host, KeyEvent, NativeScreenKind, ScreenClosingEvent,
    ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent,
    ScreenMouseScrolledPreEvent, ScreenRenderPostEvent,
};
use create_kinetics::rules::gui_textures as tex;
use create_kinetics::rules::ui_sounds::HoverSound;
use create_kinetics::rules::value_box::Slot;
use create_kinetics::rules::value_box_blocks::{BoxDef, Kind};
use create_kinetics::rules::value_box_board::{self as board, Behaviour, Layout, Settings};
use create_kinetics::rules::value_box_input::{self as input, Held, Hold, Message};
use create_kinetics::{Dir, Pos};

use super::gui_draw::{blit, blit_all};
use super::value_box_draw::{Shown, looked_at, say, shown};

/// The mod's own screens belong to mod `create` (Ponder's too: only one is open at a time).
const MOD: &str = "create";
/// `GLFW_MOUSE_BUTTON_LEFT` / `GLFW_MOUSE_BUTTON_RIGHT`.
const LEFT: i32 = 0;
const RIGHT: i32 = 1;
const TOUCH_BAR_H: f32 = 20.0;

struct Screen;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Screen)
}

/// The box a hold or an open board is about.
#[derive(Clone)]
struct Target {
    pos: Pos,
    side: Dir,
    def: &'static BoxDef,
}

impl Target {
    fn side_id(&self) -> u8 {
        Dir::ALL.iter().position(|d| *d == self.side).unwrap_or(1) as u8
    }

    fn same_as(&self, other: &Shown, pos: Pos, side: Dir) -> bool {
        self.pos == pos && self.side == side && std::ptr::eq(self.def, other.def)
    }
}

enum Destination {
    Create(Target),
    // Another mod owns the target and its network protocol. Dropping an
    // unconfirmed board disconnects the receiver without submitting anything.
    External(mpsc::Sender<Settings>),
}

/// The open value board.
struct Open {
    destination: Destination,
    behaviour: Behaviour,
    max_stack: i32,
    title: String,
    layout: Option<Layout>,
    /// What the box holds now.
    current: Settings,
    /// What would be set if the button were let go.
    selected: Settings,
    /// Whether the pointer chooses (it moved since the board opened or the wheel last turned).
    pointer_drives: bool,
    dragging: bool,
    last_mouse: Option<[f32; 2]>,
    /// Opened by touch / sticky mode: lifting the button keeps the board open until `OK` or `X`.
    sticky: bool,
    /// The right button was let go (or `OK`/`X` pressed): the board closes on the next tick.
    closing: bool,
    /// `ValueSettingsScreen`'s hover tick (`ticksOpen`, `soundCoolDown`, `lastHovered`).
    hover: HoverSound,
}

impl Open {
    fn new(
        destination: Destination,
        behaviour: Behaviour,
        max_stack: i32,
        title: String,
        current: Settings,
        sticky: bool,
    ) -> Self {
        Self {
            destination,
            behaviour,
            max_stack,
            title,
            layout: None,
            current,
            selected: current,
            pointer_drives: false,
            dragging: false,
            last_mouse: None,
            sticky,
            closing: false,
            hover: HoverSound::default(),
        }
    }

    fn begin_drag(&mut self, mouse: [f32; 2], shift: bool) {
        let Some(layout) = self.layout.as_ref() else {
            return;
        };
        let x = (layout.gui_left + layout.max_label_width + 10) as f32;
        let bar = [
            x,
            layout.gui_top as f32 - 4.,
            layout.value_bar_width as f32 + 16.,
            layout.window_height as f32 + 8.,
        ];
        self.dragging = !self.closing && in_rect(mouse, bar);
        self.drag(mouse, shift, false);
    }

    /// Pointer capture continues outside the track. The release can carry
    /// the final sample even when no render ran between press and release.
    fn drag(&mut self, mouse: [f32; 2], shift: bool, release: bool) {
        if !self.dragging || self.closing {
            return;
        }
        if let Some(layout) = &self.layout
            && mouse.iter().all(|v| v.is_finite())
        {
            self.selected = layout.closest(mouse, shift);
            self.last_mouse = Some(mouse);
            self.pointer_drives = false;
        }
        self.dragging = !release;
    }

    /// Desktop right-button holds can end between frames. Use the position
    /// on release too, keeping wheel adjustments until the pointer moves.
    fn held_pointer(&mut self, mouse: [f32; 2], shift: bool) {
        if self.sticky || self.closing || !mouse.iter().all(|v| v.is_finite()) {
            return;
        }
        match self.last_mouse {
            None => self.last_mouse = Some(mouse),
            // The scaled RPM and angle tracks can have several values in
            // a single GUI pixel. Preserve fractional movement on release.
            Some(last) if mouse != last => {
                self.pointer_drives = true;
                self.last_mouse = Some(mouse);
            }
            Some(_) => {}
        }
        if let Some(layout) = &self.layout
            && self.pointer_drives
        {
            self.selected = layout.closest(mouse, shift);
        }
    }

    fn cancel_drag(&mut self) {
        self.dragging = false;
        self.pointer_drives = false;
        self.last_mouse = None;
    }

    // Reserve the full track and buttons first. On a short screen remove
    // the hint, then the title, before squeezing any interactive controls.
    fn panel_rows(&self, layout: &Layout) -> (i32, i32, bool) {
        let icon = layout.board.icon_mode;
        let content = layout.window_height
            + if icon { 17 } else { 4 }
            + if self.sticky { TOUCH_BAR_H as i32 } else { 0 };
        let available = layout.screen[1] - 2;
        let header = if content + 17 <= available {
            17
        } else if icon {
            7
        } else {
            5
        };
        let tip = content + header + 12 <= available;
        (header, content + header + if tip { 12 } else { 0 }, tip)
    }

    fn layout_for(&self, host: &dyn Host, size: [i32; 2]) -> Layout {
        let words = |key: &str| say(host, key);
        let spec = board::board(self.behaviour, self.max_stack, &words);
        let label_width = spec
            .rows
            .iter()
            .map(|row| host.text_width(row) as i32)
            .max()
            .unwrap_or(0);
        let mut layout = Layout::new(spec, label_width, size);
        // Centre the entire panel, including the extra row for touch buttons.
        let (header, height, _) = self.panel_rows(&layout);
        layout.gui_top = (size[1] - height) / 2 + header;
        layout
    }

    fn confirm(&mut self) -> Option<Message> {
        if std::mem::replace(&mut self.closing, true) {
            return None;
        }
        match &self.destination {
            Destination::Create(target) => Some(Message::Set {
                pos: target.pos,
                net_id: target.def.net_id,
                side: target.side_id(),
                row: self.selected.row,
                value: self.selected.value,
            }),
            Destination::External(sender) => {
                let _ = sender.send(self.selected);
                None
            }
        }
    }
}

/// Open Create's board for a target managed by another mod. A mouse drag
/// commits on release. A mapped key or touch uses explicit confirmation.
/// The receiver yields at most one selection and disconnects on cancellation.
pub fn open_value_board(
    host: &mut dyn mod_api::ClientHost,
    behaviour: Behaviour,
    values: &board::Values,
    label: &str,
) -> Option<mpsc::Receiver<Settings>> {
    if !host.playing() || client().open.is_some() {
        return None;
    }
    let title = say(&crate::compat::Adapter::Client(host), label);
    let sticky = cfg!(target_os = "android") || !client().right_down;
    if !host.mod_screen_open(MOD) {
        return None;
    }
    let (sender, receiver) = mpsc::channel();
    let mut c = client();
    c.hold = None;
    c.open = Some(Open::new(
        Destination::External(sender),
        behaviour,
        values.max_stack,
        title,
        board::settings_of(behaviour, values),
        sticky,
    ));
    Some(receiver)
}

#[derive(Default)]
struct Client {
    right_down: bool,
    hold: Option<(Hold, Target)>,
    open: Option<Open>,
    outbox: Vec<Message>,
}

static CLIENT: Mutex<Client> = Mutex::new(Client {
    right_down: false,
    hold: None,
    open: None,
    outbox: Vec::new(),
});

fn client() -> std::sync::MutexGuard<'static, Client> {
    CLIENT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Distinguish the board from Create's other mod screens for direct touch.
pub fn value_board_open() -> bool {
    client().open.is_some()
}

/// End pointer capture on focus loss or a cancelled Android gesture.
/// Keep the last valid edit without accepting the OS cancellation coordinates.
pub fn cancel_value_drag() {
    if let Some(open) = client().open.as_mut() {
        open.cancel_drag();
    }
}

fn uses_mapped_input(def: &BoxDef) -> bool {
    matches!(def.slot, Slot::Swivel | Slot::Torsion)
        || matches!(def.behaviour(), Some(Behaviour::Kinetic { .. }))
}

/// The box with a board that the crosshair is on, if any (`ValueSettingsInputHandler`'s first hit that takes a value).
fn board_target(host: &dyn Host) -> Option<(Target, Shown)> {
    let looked = looked_at(host)?;
    let item = shown(host, &looked).into_iter().find(|s| s.hovered)?;
    let takes = match item.def.kind {
        Kind::Value { .. } => true,
        Kind::Filter { .. } => item.counts,
    };
    takes.then(|| {
        (
            Target {
                pos: looked.pos,
                side: looked.hit.side,
                def: item.def,
            },
            item,
        )
    })
}

fn playing(host: &dyn Host) -> bool {
    host.client_state()
        .is_some_and(|client| client.screen == NativeScreenKind::Playing)
}

/// Touch, controller and remapped keys open RPM and swivel boards. Raw mouse state only
/// distinguishes a desktop drag from a tap here.
pub(crate) fn kinetic_use(host: &dyn Host, press: bool) -> bool {
    if host.sneaking() || !playing(host) {
        return false;
    }
    let Some((target, _)) = board_target(host) else {
        return false;
    };
    if !uses_mapped_input(target.def) {
        return false;
    }
    let mut c = client();
    if press && c.hold.is_none() && c.open.is_none() {
        c.hold = Some((Hold::start(), target));
    }
    c.hold.is_some()
}

fn board_action(outcome: Held, def: &BoxDef, touch: bool) -> (Held, bool) {
    if outcome == Held::Short && !def.is_filter() && (touch || uses_mapped_input(def)) {
        (Held::Open, true)
    } else {
        (outcome, touch)
    }
}

pub(crate) fn dragged(
    host: &dyn mod_api::ClientHost,
    event: &mut mod_api::ScreenMouseDraggedPreEvent<'_>,
) -> Flow {
    if event.screen.id != "mod"
        || host.mod_screen() != Some(MOD)
        || !matches!(event.button, LEFT | RIGHT)
    {
        return Flow::Continue;
    }
    let mut c = client();
    let Some(open) = c.open.as_mut() else {
        return Flow::Continue;
    };
    let shift = crate::compat::Adapter::Client(host).has_shift_down();
    if event.button == LEFT {
        open.drag(event.screen.mouse, shift, false);
    } else if !open.dragging {
        open.held_pointer(event.screen.mouse, shift);
    }
    Flow::Cancel
}

impl Hooks for Screen {
    /// `ValueSettingsInputHandler` + `startInteractionWith`: a right click on a box with a board starts the hold.
    fn key(&self, host: &mut dyn Host, event: &mut KeyEvent<'_>) {
        if !host.window() || event.key != "key.mouse.right" {
            return;
        }
        let mut c = client();
        c.right_down = event.pressed;
        if !event.pressed || c.hold.is_some() || !playing(&*host) || host.sneaking() {
            return;
        }
        drop(c);
        if let Some((target, _)) = board_target(&*host)
            && !uses_mapped_input(target.def)
        {
            client().hold = Some((Hold::start(), target));
        }
    }

    /// `ValueSettingsClient.tick`: a short click, or the board after six ticks.
    fn client_tick_post(&self, host: &mut dyn Host, _: &mut ClientTickPostEvent) {
        if !host.window() {
            return;
        }
        // What the board's hooks, which have no `&mut Host`, asked for.
        let (messages, close) = {
            let mut c = client();
            let close = c.open.as_ref().is_some_and(|open| open.closing);
            (std::mem::take(&mut c.outbox), close)
        };
        for message in messages {
            let _ = host.net_send_to_server(input::CHANNEL, &message.encode());
        }
        if let Some(open) = client().open.as_mut() {
            open.hover.tick();
        }
        if close && host.mod_screen() == Some(MOD) {
            host.mod_screen_close(MOD);
        }
        let Some((mut hold, target)) = client().hold.take() else {
            return;
        };
        let down = client().right_down;
        let now = board_target(&*host);
        let valid = !host.sneaking()
            && now
                .as_ref()
                .is_some_and(|(t, item)| target.same_as(item, t.pos, t.side));
        let (outcome, sticky) = board_action(
            hold.tick(valid, down),
            target.def,
            cfg!(target_os = "android"),
        );
        match outcome {
            Held::Waiting => client().hold = Some((hold, target)),
            Held::Cancelled => {}
            Held::Short => {
                let message = Message::Short {
                    pos: target.pos,
                    net_id: target.def.net_id,
                    side: target.side_id(),
                };
                let _ = host.net_send_to_server(input::CHANNEL, &message.encode());
            }
            Held::Open => {
                let Some((_, item)) = now else {
                    return;
                };
                let Some(behaviour) = target.def.behaviour() else {
                    return;
                };
                let current = board::settings_of(behaviour, &item.values);
                let title = match target.def.kind {
                    Kind::Filter { .. } => say(&*host, "create.logistics.filter.extracted_amount"),
                    Kind::Value { .. } => say(&*host, target.def.label()),
                };
                if host.mod_screen_open(MOD) {
                    client().open = Some(Open::new(
                        Destination::Create(target),
                        behaviour,
                        item.values.max_stack,
                        title,
                        current,
                        sticky,
                    ));
                }
            }
        }
    }

    /// `ValueSettingsScreen.renderWindow`.
    fn screen_render_post(&self, host: &dyn Host, event: &mut ScreenRenderPostEvent<'_>) {
        if event.screen.id != "mod" || host.mod_screen() != Some(MOD) {
            return;
        }
        let mut c = client();
        let Some(open) = c.open.as_mut() else {
            return;
        };
        let (w, h) = (event.batch.width, event.batch.height);
        let layout = open.layout_for(host, [w as i32, h as i32]);
        open.layout = Some(layout.clone());
        let mouse = event.screen.mouse;
        if open.dragging {
            open.drag(mouse, host.has_shift_down(), false);
        } else {
            open.held_pointer(mouse, host.has_shift_down());
        }
        // The tick of a new value under the pointer (`AllSoundEvents.SCROLL_VALUE`, played at the next client tick).
        if let Some(sound) = open.hover.hovered(open.selected, layout.board.max_value) {
            super::soundscape::ui_sound(sound);
        }
        draw(host, event, open, &layout);
    }

    /// Touch & pointer taps on buttons or directly on the value bar when `sticky` is active.
    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn Host,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if event.screen.id != "mod" || host.mod_screen() != Some(MOD) || event.button != LEFT {
            return Flow::Continue;
        }
        let mut c = client();
        let Some(open) = c.open.as_mut() else {
            return Flow::Continue;
        };
        // Closing is deferred to the next client tick. A second tap must not
        // submit the selection twice or turn a cancellation into a confirmation.
        if open.closing {
            return Flow::Cancel;
        }
        let Some(layout) = open.layout.clone() else {
            return Flow::Cancel;
        };
        let words = |key: &str| say(host, key);
        let geom = panel_geometry(host, open, &layout, &words);
        let mouse = event.screen.mouse;
        let sticky = open.sticky;
        for (btn, rect_box) in touch_buttons(&geom).into_iter().filter(|_| sticky) {
            if in_rect(mouse, rect_box) {
                match btn {
                    TouchButton::Step(delta, milestone) => {
                        open.dragging = false;
                        open.selected = layout.scrolled(open.selected, delta, milestone);
                        open.pointer_drives = false;
                        open.last_mouse = Some(mouse);
                    }
                    TouchButton::Confirm => {
                        if let Some(message) = open.confirm() {
                            c.outbox.push(message);
                        }
                    }
                    TouchButton::Cancel => {
                        open.closing = true;
                    }
                }
                return Flow::Cancel;
            }
        }
        open.begin_drag(mouse, host.has_shift_down());
        Flow::Cancel
    }

    /// `ValueSettingsScreen.mouseReleased`: letting go of the right button sets the value under the pointer.
    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn Host,
        event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        if event.screen.id != "mod"
            || host.mod_screen() != Some(MOD)
            || !matches!(event.button, LEFT | RIGHT)
        {
            return Flow::Continue;
        }
        let mut c = client();
        let Some(open) = c.open.as_mut() else {
            return Flow::Continue;
        };
        if event.button == LEFT {
            open.drag(event.screen.mouse, host.has_shift_down(), true);
            return Flow::Cancel;
        }
        if open.sticky || open.closing {
            return Flow::Cancel;
        }
        open.held_pointer(event.screen.mouse, host.has_shift_down());
        if let Some(message) = open.confirm() {
            c.outbox.push(message);
        }
        Flow::Cancel
    }

    /// `ValueSettingsScreen.mouseScrolled`: the wheel steps the value, Shift by the marked ones.
    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn Host,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        if event.screen.id != "mod" || host.mod_screen() != Some(MOD) {
            return Flow::Continue;
        }
        let mut c = client();
        let Some(open) = c.open.as_mut() else {
            return Flow::Continue;
        };
        if let Some(layout) = &open.layout
            && !open.closing
            && event.scroll[1].is_finite()
            && event.scroll[1] != 0.
        {
            open.dragging = false;
            open.selected = layout.scrolled(open.selected, event.scroll[1], host.has_shift_down());
            open.pointer_drives = false;
            open.last_mouse = Some(event.screen.mouse);
        }
        Flow::Cancel
    }

    fn screen_closing(&self, _: &dyn Host, event: &mut ScreenClosingEvent<'_>) {
        if event.screen.id == "mod" {
            let mut c = client();
            c.open = None;
            c.right_down = false;
            c.hold = None;
        }
    }
}

// --- drawing the board ----------------------------------------------------------------------------------------

const DIM: u32 = 0x50_101010;
const PANEL: u32 = 0xF0_2B2118;
const FRAME: u32 = 0xFF_B8924A;
const BAR_BG: u32 = 0xFF_3A2C1E;
const BAR: u32 = 0xFF_8A6B3C;
const MILESTONE: u32 = 0xFF_E8D08A;
const LABEL_BG: u32 = 0xFF_D9B96A;
const CURSOR: u32 = 0xFF_F0D890;
const INK: u32 = 0x44_2000;
const BTN_BG: u32 = 0xFF_5C4328;
const BTN_OK: u32 = 0xFF_2F6B3B;
const BTN_CANCEL: u32 = 0xFF_7A3131;

#[derive(Clone, Copy)]
enum TouchButton {
    Step(f64, bool),
    Confirm,
    Cancel,
}

impl TouchButton {
    fn label(self) -> &'static str {
        match self {
            TouchButton::Step(d, true) if d < 0.0 => "<<",
            TouchButton::Step(d, false) if d < 0.0 => "<",
            TouchButton::Step(_, false) => ">",
            TouchButton::Step(_, true) => ">>",
            TouchButton::Confirm => "OK",
            TouchButton::Cancel => "X",
        }
    }

    fn bg(self) -> u32 {
        match self {
            TouchButton::Confirm => BTN_OK,
            TouchButton::Cancel => BTN_CANCEL,
            TouchButton::Step(_, _) => BTN_BG,
        }
    }
}

struct PanelGeometry {
    left: f32,
    top: f32,
    bg_width: f32,
    bg_height: f32,
    tip: String,
    tip_y: f32,
    buttons_y: f32,
}

fn fit(host: &dyn Host, label: &str, limit: f32) -> String {
    let mut text = label.to_owned();
    if host.text_width(&text) <= limit {
        return text;
    }
    let remaining = limit - host.text_width("\u{2026}");
    while !text.is_empty() && host.text_width(&text) > remaining {
        text.pop();
    }
    text.push('\u{2026}');
    text
}

fn panel_geometry<F: Fn(&str) -> String>(
    host: &dyn Host,
    open: &Open,
    layout: &Layout,
    words: &F,
) -> PanelGeometry {
    let b = &layout.board;
    let y = layout.gui_top as f32;
    let icon = b.icon_mode;
    let (header, height, show_tip) = open.panel_rows(layout);
    let tip = if !show_tip {
        String::new()
    } else if open.sticky
        && matches!(&open.destination, Destination::Create(t) if t.def.slot == Slot::Swivel)
    {
        words("tachyon_aeronautics.swivel.confirm")
    } else if open.sticky {
        words("gui.done")
    } else {
        words("create.gui.value_settings.release_to_confirm")
            .replace("%1$s", &words("key.mouse.right"))
    };
    let mut fattest = host.text_width(&tip).max(host.text_width(&open.title));
    if open.sticky {
        fattest = fattest.max(132.0);
    }
    if icon {
        for value in 0..=b.max_value {
            let text = board::format(
                open.behaviour,
                open.max_stack,
                Settings { row: 0, value },
                words,
            );
            fattest = fattest.max(host.text_width(&text));
        }
    }
    let width = layout.screen[0] as f32;
    let bg_width = (layout.window_width as f32 + 24.0)
        .max(fattest + 10.0)
        .min(width - 4.);
    let left = ((width - bg_width) / 2.).floor();
    let tip = fit(host, &tip, bg_width - 8.);
    let top = y - header as f32;
    let bg_height = height as f32;
    let tip_y = y + layout.window_height as f32 + if icon { 19. } else { 6. };
    let buttons_y = top + bg_height - TOUCH_BAR_H + 2.0;
    PanelGeometry {
        left,
        top,
        bg_width,
        bg_height,
        tip,
        tip_y,
        buttons_y,
    }
}

fn touch_buttons(geom: &PanelGeometry) -> [(TouchButton, [f32; 4]); 6] {
    let defs = [
        TouchButton::Step(-1.0, true),
        TouchButton::Step(-1.0, false),
        TouchButton::Step(1.0, false),
        TouchButton::Step(1.0, true),
        TouchButton::Confirm,
        TouchButton::Cancel,
    ];
    let pad = 6.0;
    let gap = if geom.bg_width < 108. { 1. } else { 3. };
    let usable = geom.bg_width - pad * 2.0;
    let btn_w = (usable - gap * 5.0) / 6.0;
    let btn_h = TOUCH_BAR_H - 5.0;
    let start_x = geom.left + (geom.bg_width - (btn_w * 6.0 + gap * 5.0)) / 2.0;
    std::array::from_fn(|i| {
        let bx = start_x + i as f32 * (btn_w + gap);
        (defs[i], [bx, geom.buttons_y, btn_w, btn_h])
    })
}

fn in_rect(mouse: [f32; 2], r: [f32; 4]) -> bool {
    mouse[0] >= r[0] && mouse[0] <= r[0] + r[2] && mouse[1] >= r[1] && mouse[1] <= r[1] + r[3]
}

fn rect(
    host: &dyn Host,
    event: &mut ScreenRenderPostEvent<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    argb: u32,
) {
    host.fill(event.batch, [x, y, w, h], argb);
}

/// `ValueSettingsScreen.renderWindow` in flat rectangles + Create sprites.
fn draw(host: &dyn Host, event: &mut ScreenRenderPostEvent<'_>, open: &Open, layout: &Layout) {
    let words = |key: &str| say(host, key);
    let (w, h) = (event.batch.width, event.batch.height);
    rect(host, event, 0.0, 0.0, w, h, DIM);

    let b = &layout.board;
    let (x, y) = (layout.gui_left as f32, layout.gui_top as f32);
    let icon = b.icon_mode;
    let geom = panel_geometry(host, open, layout, &words);
    let (left, bg_width) = (geom.left, geom.bg_width);
    let panel = [left, geom.top, bg_width, geom.bg_height];
    let outer = tex::VALUE_SETTINGS_OUTER_BG;
    // `VALUE_SETTINGS_OUTER_BG` stretched over the board and as a line above it, or the flat panel.
    let textured = blit(
        host,
        event.batch,
        &outer.stretched(
            panel[0] as i32,
            panel[1] as i32,
            panel[2] as i32,
            panel[3] as i32,
        ),
    );
    if textured {
        blit(
            host,
            event.batch,
            &outer.stretched(left as i32 + 1, geom.top as i32 - 1, bg_width as i32 - 2, 1),
        );
    } else {
        rect(host, event, panel[0], panel[1], panel[2], panel[3], PANEL);
    }
    let centre = left + bg_width / 2.0;
    if y - geom.top >= 17. {
        let title = fit(host, &open.title, bg_width - 8.);
        host.text(
            event.batch,
            &title,
            [centre - host.text_width(&title) / 2.0, y - 14.0],
            0xDD_DDDD,
            false,
        );
    }
    if !geom.tip.is_empty() {
        host.text(
            event.batch,
            &geom.tip,
            [centre - host.text_width(&geom.tip) / 2.0, geom.tip_y],
            0xDD_DDDD,
            false,
        );
    }
    if open.sticky {
        for (btn, [bx, by, bw, bh]) in touch_buttons(&geom) {
            rect(host, event, bx, by, bw, bh, FRAME);
            rect(
                host,
                event,
                bx + 1.0,
                by + 1.0,
                (bw - 2.0).max(1.0),
                (bh - 2.0).max(1.0),
                btn.bg(),
            );
            let lbl = btn.label();
            let tw = host.text_width(lbl);
            host.text(
                event.batch,
                lbl,
                [bx + (bw - tw) / 2.0, by + (bh - 8.0) / 2.0],
                0xFF_FFFF,
                false,
            );
        }
    }

    let rows = b.rows.len() as f32;
    let bar_x = x + layout.max_label_width as f32 + 14.0;
    let row_count = b.rows.len() as i32;
    if textured {
        // `renderBrassFrame` round the bars, and their background.
        blit_all(
            host,
            event.batch,
            &tex::brass_frame(
                bar_x as i32,
                y as i32 - 3,
                layout.value_bar_width + 8,
                row_count * 11 + 5,
            ),
        );
        blit(
            host,
            event.batch,
            &tex::VALUE_SETTINGS_BAR_BG.stretched(
                bar_x as i32 + 3,
                y as i32,
                layout.value_bar_width + 2,
                row_count * 11 - 1,
            ),
        );
    } else {
        rect(
            host,
            event,
            bar_x,
            y - 3.0,
            layout.value_bar_width as f32 + 8.0,
            rows * 11.0 + 5.0,
            FRAME,
        );
        rect(
            host,
            event,
            bar_x + 3.0,
            y,
            layout.value_bar_width as f32 + 2.0,
            rows * 11.0 - 1.0,
            BAR_BG,
        );
    }

    let milestones = b.max_value / b.milestone_interval + 1;
    let first = bar_x + 4.0;
    for (i, label) in b.rows.iter().enumerate() {
        let row_y = y + i as f32 * 11.0;
        if !icon {
            if textured {
                let label_bg = tex::VALUE_SETTINGS_LABEL_BG.cropped(
                    x as i32 - 4,
                    row_y as i32,
                    layout.max_label_width + 8,
                    11,
                );
                blit(host, event.batch, &label_bg);
                blit_all(
                    host,
                    event.batch,
                    &tex::bar_tiles(first as i32, row_y as i32 + 1, layout.value_bar_width),
                );
            } else {
                rect(
                    host,
                    event,
                    x - 4.0,
                    row_y,
                    layout.max_label_width as f32 + 8.0,
                    11.0,
                    LABEL_BG,
                );
                rect(
                    host,
                    event,
                    first,
                    row_y + 1.0,
                    layout.value_bar_width as f32,
                    8.0,
                    BAR,
                );
            }
            let label = fit(host, label, layout.max_label_width as f32);
            host.text(event.batch, &label, [x, row_y + 1.0], INK, false);
        }
        for milestone in 0..milestones {
            let [centre, _] = layout.coordinate_of(i as i32, milestone * b.milestone_interval);
            let mark_width = if icon { 13. } else { 7. };
            let at = (centre - mark_width * 0.5).round().clamp(
                first,
                first + (layout.value_bar_width as f32 - mark_width).max(0.),
            );
            if textured {
                let mark = if icon {
                    tex::VALUE_SETTINGS_WIDE_MILESTONE
                } else {
                    tex::VALUE_SETTINGS_MILESTONE
                };
                blit(host, event.batch, &mark.render(at as i32, row_y as i32 + 1));
            } else {
                rect(
                    host,
                    event,
                    at,
                    row_y + 1.0,
                    layout.milestone_size as f32,
                    8.0,
                    MILESTONE,
                );
            }
        }
        // The value the box holds now.
        if i as i32 == open.current.row {
            let [cx, _] = layout.coordinate_of(open.current.row, open.current.value);
            rect(host, event, cx - 0.5, row_y + 1.0, 1.0, 8.0, 0xFF_FFFFFF);
        }
    }

    if textured && !icon {
        // The label column's own frame (`renderBrassFrame(x - 7, originalY - 3, ..)`).
        blit_all(
            host,
            event.batch,
            &tex::brass_frame(
                x as i32 - 7,
                y as i32 - 3,
                layout.max_label_width + 14,
                row_count * 11 + 5,
            ),
        );
    }

    let [cx, cy] = layout.coordinate_of(open.selected.row, open.selected.value);
    let text = board::format(open.behaviour, open.max_stack, open.selected, &words);
    let text = fit(host, &text, bg_width - 18.);
    let margin = if icon {
        11.
    } else {
        host.text_width(&text) / 2. + 6.
    };
    let cx = cx.max(left + margin).min(left + bg_width - margin);
    if icon {
        if textured {
            blit(host, event.batch, &tex::icon_cursor(cx, cy));
        } else {
            rect(host, event, cx - 4.0, cy - 4.0, 8.0, 8.0, CURSOR);
        }
        host.text(
            event.batch,
            &text,
            [
                left + (bg_width - host.text_width(&text)) / 2.0,
                geom.tip_y - 13.0,
            ],
            0xFB_DC7D,
            false,
        );
        return;
    }
    if textured {
        let (blits, at) = tex::cursor(host.text_width(&text), cx, cy);
        blit_all(host, event.batch, &blits);
        host.text(event.batch, &text, [at[0] as f32, at[1] as f32], INK, false);
        return;
    }
    let width = (host.text_width(&text) / 2.0).floor() * 2.0 + 3.0;
    let (cursor_x, cursor_y) = (cx.floor() - (width / 2.0).floor(), cy.floor() - 7.0);
    rect(
        host,
        event,
        cursor_x - 3.0,
        cursor_y,
        width + 6.0,
        14.0,
        CURSOR,
    );
    host.text(
        event.batch,
        &text,
        [cursor_x + 2.0, cursor_y + 3.0],
        INK,
        false,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use create_kinetics::rules::value_box_blocks::boxes;

    #[test]
    fn held_desktop_board_tracks_subpixel_motion_and_preserves_wheel_edits_at_rest() {
        let (tx, _rx) = mpsc::channel();
        let mut open = Open::new(
            Destination::External(tx),
            Behaviour::Angle,
            64,
            String::new(),
            Settings::default(),
            false,
        );
        let layout = Layout::new(
            board::board(Behaviour::Angle, 64, &str::to_string),
            8,
            [160, 80],
        );
        let a = layout.coordinate_of(0, 10);
        let b = layout.coordinate_of(0, 11);
        assert!(b[0] > a[0] && b[0] - a[0] < 1.);
        open.layout = Some(layout);
        open.selected.value = 55;
        open.held_pointer(a, false);
        open.held_pointer(a, false);
        assert_eq!(open.selected.value, 55);
        open.held_pointer(b, false);
        assert_eq!(open.selected.value, 11);
    }

    #[test]
    fn cancellation_freezes_the_last_drag_sample_until_a_new_press() {
        let (tx, _) = mpsc::channel();
        let mut open = Open::new(
            Destination::External(tx),
            Behaviour::Angle,
            64,
            String::new(),
            Settings::default(),
            true,
        );
        let layout = Layout::new(
            board::board(Behaviour::Angle, 64, &str::to_string),
            12,
            [128, 64],
        );
        open.layout = Some(layout.clone());
        open.begin_drag(layout.coordinate_of(0, 47), false);
        open.cancel_drag();
        open.drag([0., 0.], false, true);
        assert_eq!(open.selected.value, 47);
        assert!(!open.closing);
        open.begin_drag(layout.coordinate_of(0, 76), false);
        assert_eq!(open.selected.value, 76);
    }

    #[test]
    fn sticky_slider_captures_drag_samples_outside_the_bar_until_release() {
        let behaviour = Behaviour::Kinetic {
            min: -256,
            max: 256,
            default: 16,
        };
        for sticky in [false, true] {
            let (tx, _rx) = mpsc::channel();
            let mut open = Open::new(
                Destination::External(tx),
                behaviour,
                64,
                String::new(),
                Settings::default(),
                sticky,
            );
            let layout = Layout::new(board::board(behaviour, 64, &str::to_string), 8, [240, 120]);
            open.layout = Some(layout.clone());
            open.begin_drag([1., 1.], false);
            assert!(!open.dragging);
            open.begin_drag(layout.coordinate_of(0, 48), false);
            assert_eq!(open.selected, Settings { row: 0, value: 48 });
            open.drag(layout.coordinate_of(1, 90), true, false);
            assert_eq!(open.selected, Settings { row: 1, value: 96 });
            open.drag([350., 200.], false, true);
            open.drag([0., 0.], false, false);
            assert_eq!(open.selected, Settings { row: 1, value: 256 });
            assert!(!open.dragging && !open.closing);
            open.held_pointer(layout.coordinate_of(0, 16), false);
            assert_eq!(open.selected.value, if sticky { 256 } else { 16 });
        }
    }

    #[test]
    fn board_draws_complete_sprites_and_text_inside_compact_and_wide_viewports() {
        use crate::compat::{HudBatch, NativeScreenView};
        struct Canvas;
        impl Canvas {
            fn contains([x, y, w, h]: [f32; 4], width: f32, height: f32) {
                assert!(
                    x >= 0. && y >= 0. && w >= 0. && h >= 0. && x + w <= width && y + h <= height,
                    "({x},{y}) {w}x{h} exceeds {width}x{height}"
                );
            }
        }
        impl Host for Canvas {
            fn translate(&self, key: &str) -> Option<String> {
                Some(key.to_owned())
            }
            fn text_width(&self, label: &str) -> f32 {
                label.chars().count() as f32 * 6.
            }
            fn text(&self, batch: &mut HudBatch, label: &str, [x, y]: [f32; 2], _: u32, _: bool) {
                Self::contains(
                    [x, y, self.text_width(label), 8.],
                    batch.width,
                    batch.height,
                );
            }
            fn fill(&self, batch: &mut HudBatch, r: [f32; 4], _: u32) {
                Self::contains(r, batch.width, batch.height);
            }
            fn sprite(
                &self,
                batch: &mut HudBatch,
                name: &str,
                src: [f32; 4],
                dst: [f32; 4],
            ) -> bool {
                assert_eq!(name, "create:gui/value_settings");
                Self::contains(src, tex::SHEET as f32, tex::SHEET as f32);
                Self::contains(dst, batch.width, batch.height);
                true
            }
        }
        for behaviour in [
            Behaviour::Kinetic {
                min: -256,
                max: 256,
                default: 16,
            },
            Behaviour::Angle,
            Behaviour::Inductor { inverted: false },
            Behaviour::Amount,
            Behaviour::Options {
                options: &["first_option", "second_option"],
            },
        ] {
            for sticky in [true, false] {
                let (sender, _) = mpsc::channel();
                // A saved filter amount can outlive a switch to a smaller stack.
                // Both the original white marker and the moving cursor must fit.
                let values = board::Values {
                    max_stack: 16,
                    count: 64,
                    ..Default::default()
                };
                let mut open = Open::new(
                    Destination::External(sender),
                    behaviour,
                    values.max_stack,
                    "Long title ".repeat(8),
                    board::settings_of(behaviour, &values),
                    sticky,
                );
                for [width, height] in [
                    [96, 64],
                    [128, 72],
                    [128, 80],
                    [160, 96],
                    [240, 96],
                    [320, 96],
                    [640, 96],
                ] {
                    let layout = open.layout_for(&Canvas, [width, height]);
                    let geom = panel_geometry(&Canvas, &open, &layout, &str::to_string);
                    assert!(geom.top >= 1. && geom.top + geom.bg_height <= height as f32);
                    if sticky {
                        let track_end = (layout.gui_top + layout.window_height) as f32;
                        for (button, [x, y, w, h]) in touch_buttons(&geom) {
                            assert!(y > track_end + 3. && y + h <= geom.top + geom.bg_height);
                            assert!(x >= geom.left && x + w <= geom.left + geom.bg_width);
                            assert!(w >= Canvas.text_width(button.label()));
                        }
                    }
                    let mut batch = HudBatch::default();
                    batch.width = width as f32;
                    batch.height = height as f32;
                    let screen = NativeScreenView {
                        id: "mod",
                        menu: None,
                        title: None,
                        rect: [0., 0., batch.width, batch.height],
                        slots: 0,
                        mouse: [0.; 2],
                        partial_tick: 0.,
                    };
                    let mut event = ScreenRenderPostEvent {
                        batch: &mut batch,
                        screen: &screen,
                    };
                    for row in 0..layout.board.rows.len() as i32 {
                        for value in [0, layout.board.max_value] {
                            open.selected = Settings { row, value };
                            draw(&Canvas, &mut event, &open, &layout);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn external_board_returns_only_the_first_confirmed_value_and_discards_cancelled_edits() {
        use mpsc::TryRecvError;
        let (tx, rx) = mpsc::channel();
        let mut board = Open::new(
            Destination::External(tx),
            Behaviour::Inductor { inverted: true },
            64,
            String::new(),
            Settings { row: 0, value: 10 },
            false,
        );
        board.selected = Settings { row: 2, value: 15 };
        assert!(board.confirm().is_none());
        board.selected.value = 16;
        assert!(board.confirm().is_none());
        assert_eq!(rx.try_recv(), Ok(Settings { row: 2, value: 15 }));
        assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));
        let (tx, rx) = mpsc::channel();
        board.destination = Destination::External(tx);
        board.closing = true;
        assert!(board.confirm().is_none());
        drop(board);
        assert_eq!(rx.try_recv(), Err(TryRecvError::Disconnected));
    }

    #[test]
    fn mapped_use_taps_are_sticky_and_mouse_holds_still_commit_on_release() {
        for block in [
            "create:creative_motor",
            "create:rotation_speed_controller",
            "simulated:swivel_bearing",
            "simulated:torsion_spring",
        ] {
            let kind = &boxes(block)[0];
            assert_eq!(board_action(Held::Short, kind, false), (Held::Open, true));
            assert_eq!(board_action(Held::Open, kind, false), (Held::Open, false));
            assert_eq!(board_action(Held::Open, kind, true), (Held::Open, true));
            assert_eq!(
                board_action(Held::Cancelled, kind, false).0,
                Held::Cancelled
            );
        }
        assert!(boxes("create:analog_lever").is_empty());
        assert_eq!(
            board_action(Held::Short, &boxes("create:smart_chute")[0], true).0,
            Held::Short
        );
    }
}
