//! Shared Android hit regions and HUD. All coordinates are fractions of the viewport.
//! Own a finger until release, even if it slides out, so it cannot click the world.
use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use crate::{net, solid};
use aeronautics_physics::PilotInput;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Pilot,
    Forward,
    Reverse,
    Left,
    Right,
    Up,
    Down,
    PitchUp,
    PitchDown,
    RollLeft,
    RollRight,
    Brake,
    Exit,
    HeatUp,
    HeatDown,
    HoldLess,
    HoldMore,
    Land,
    Launch,
    Stage,
    Assist,
    Warp,
    Cutoff,
}

#[derive(Clone, Copy)]
pub(crate) struct Button {
    key: Key,
    pub label: &'static str,
    pub rect: [f32; 4],
}

impl Button {
    fn contains(self, [x, y]: [f32; 2]) -> bool {
        let [l, t, w, h] = self.rect;
        (l..l + w).contains(&x) && (t..t + h).contains(&y)
    }
}

const fn button(key: Key, label: &'static str, col: u8, row: u8) -> Button {
    let x = [0.025, 0.161, 0.713, 0.849][col as usize];
    Button {
        key,
        label,
        rect: [x, 0.282 + (row as f32) * 0.139, 0.126, 0.125],
    }
}

const PASSENGER: [Button; 1] = [button(Key::Exit, "exit", 3, 0)];
const ENTER: [Button; 1] = [Button {
    key: Key::Pilot,
    label: "enter",
    rect: [0.415, 0.625, 0.17, 0.115],
}];
const CONTROLS: [Button; 17] = [
    Button {
        key: Key::HoldLess,
        label: "hold_less",
        rect: [0.297, 0.282, 0.126, 0.125],
    },
    Button {
        key: Key::HoldMore,
        label: "hold_more",
        rect: [0.577, 0.282, 0.126, 0.125],
    },
    button(Key::HeatDown, "cool", 0, 0),
    button(Key::HeatUp, "heat", 1, 0),
    button(Key::Forward, "forward", 0, 1),
    button(Key::Reverse, "reverse", 1, 1),
    button(Key::Left, "left", 0, 2),
    button(Key::Right, "right", 1, 2),
    Button {
        key: Key::Brake,
        label: "brake",
        rect: [0.025, 0.699, 0.262, 0.125],
    },
    button(Key::Land, "land", 2, 0),
    button(Key::Exit, "exit", 3, 0),
    button(Key::Up, "up", 2, 1),
    button(Key::Down, "down", 3, 1),
    button(Key::PitchUp, "pitch_up", 2, 2),
    button(Key::PitchDown, "pitch_down", 3, 2),
    button(Key::RollLeft, "roll_left", 2, 3),
    button(Key::RollRight, "roll_right", 3, 3),
];

// A rocket has no burner, ailerons or helm-release buttons during a
// mission. Keep the axes fixed while the two stage-specific actions change.
const ROCKET: [Button; 11] = [
    button(Key::Assist, "aid", 0, 0),
    button(Key::Launch, "ignition", 1, 0),
    button(Key::Forward, "forward", 0, 1),
    button(Key::Reverse, "reverse", 1, 1),
    button(Key::Left, "left", 0, 2),
    button(Key::Right, "right", 1, 2),
    button(Key::Brake, "abort", 0, 3),
    button(Key::Stage, "drop", 2, 0),
    button(Key::Cutoff, "cut", 3, 0),
    button(Key::Up, "more", 2, 1),
    button(Key::Down, "less", 3, 1),
];
const ORBIT: [Button; 11] = [
    ROCKET[0],
    button(Key::Warp, "warp", 1, 0),
    button(Key::Forward, "pro", 0, 1),
    button(Key::Reverse, "retro", 1, 1),
    button(Key::Left, "normal", 0, 2),
    button(Key::Right, "anti", 1, 2),
    ROCKET[6],
    button(Key::Stage, "jump", 2, 0),
    ROCKET[8],
    button(Key::Up, "out", 2, 1),
    button(Key::Down, "in", 3, 1),
];

struct Contact {
    button: Button,
    inside: bool,
    sampled: bool,
}

#[derive(Default)]
struct Pad {
    deck: Option<net::FlightMode>,
    visible: bool,
    nearby: bool,
    passenger: Option<u64>,
    pilot: Option<u64>,
    fingers: BTreeMap<u64, Contact>,
    // A brief trim or braking burn can start and end between client ticks.
    // Keep at most one pulse per axis direction for the next pilot packet.
    pulses: Vec<Key>,
    action: Option<u8>,
    steps: i8,
    brake_tap: bool,
    manual_tap: bool,
}

impl Pad {
    fn layout(&self) -> &'static [Button] {
        if !self.visible {
            &[]
        } else if self.passenger.is_some() {
            &PASSENGER
        } else if self.pilot.is_some() {
            match self.deck {
                Some(net::FlightMode::Orbit) => &ORBIT,
                Some(_) => &ROCKET,
                None => &CONTROLS,
            }
        } else if self.nearby {
            &ENTER
        } else {
            &[]
        }
    }
    fn held(&self, key: Key) -> bool {
        self.fingers
            .values()
            .any(|finger| finger.inside && finger.button.key == key)
    }
    fn clear(&mut self) {
        self.fingers.clear();
        self.pulses.clear();
        self.action = None;
        self.steps = 0;
        self.brake_tap = false;
        self.manual_tap = false;
    }
    fn sync(&mut self, pilot: Option<u64>, nearby: bool) {
        if self.pilot != pilot || (!nearby && self.nearby) {
            self.clear();
        }
        self.pilot = pilot;
        self.nearby = nearby;
    }
    fn start(&mut self, finger: u64, point: [f32; 2]) -> bool {
        self.fingers.remove(&finger);
        let Some(b) = self.layout().iter().find(|b| b.contains(point)) else {
            return false;
        };
        self.brake_tap |= b.key == Key::Brake;
        self.manual_tap |= matches!(b.key, Key::Forward | Key::Reverse);
        self.fingers.insert(
            finger,
            Contact {
                button: *b,
                inside: true,
                sampled: false,
            },
        );
        true
    }
    fn update(&mut self, finger: u64, point: [f32; 2], end: bool) -> bool {
        let Some(contact) = self.fingers.get_mut(&finger) else {
            return false;
        };
        contact.inside = contact.button.contains(point);
        if end {
            let Contact {
                button: b,
                inside,
                sampled,
            } = self.fingers.remove(&finger).unwrap();
            if self.deck.is_some()
                && inside
                && !sampled
                && matches!(
                    b.key,
                    Key::Forward | Key::Reverse | Key::Left | Key::Right | Key::Up | Key::Down
                )
                && !self.pulses.contains(&b.key)
            {
                self.pulses.push(b.key);
            } else if inside && matches!(b.key, Key::HoldMore | Key::HoldLess) {
                self.steps = self
                    .steps
                    .saturating_add(if b.key == Key::HoldMore { 1 } else { -1 });
            } else if inside && self.action.is_none() {
                self.action = match b.key {
                    Key::Pilot | Key::Exit => Some(net::ACTION_TOGGLE_PILOT),
                    Key::HeatUp => Some(net::ACTION_BURNER_UP),
                    Key::HeatDown => Some(net::ACTION_BURNER_DOWN),
                    Key::Land => Some(net::ACTION_DISASSEMBLE),
                    Key::Launch => Some(net::ACTION_LAUNCH),
                    Key::Stage => Some(net::ACTION_STAGE),
                    Key::Assist => Some(net::ACTION_ASSIST),
                    Key::Warp => Some(net::ACTION_WARP),
                    Key::Cutoff => Some(net::ACTION_CUTOFF),
                    _ => None,
                };
            }
        }
        true
    }
    fn adjust(&mut self, hold: &mut crate::ThrottleHold) {
        let delta = std::mem::take(&mut self.steps);
        if std::mem::take(&mut self.manual_tap)
            || self.held(Key::Forward)
            || self.held(Key::Reverse)
        {
            hold.steps = 0;
        } else {
            hold.step(delta);
        }
    }
    fn read(&mut self, pilot: Option<u64>) -> (PilotInput, Option<u8>) {
        if !self.visible || self.pilot != pilot {
            return Default::default();
        }
        for contact in self.fingers.values_mut() {
            contact.sampled |= contact.inside;
        }
        let down = |key| self.held(key) || self.pulses.contains(&key);
        let axis = |plus, minus| crate::axis(down(plus), down(minus));
        let input = PilotInput {
            throttle: axis(Key::Forward, Key::Reverse),
            yaw: axis(Key::Left, Key::Right),
            vertical: axis(Key::Up, Key::Down),
            pitch: axis(Key::PitchUp, Key::PitchDown),
            roll: axis(Key::RollLeft, Key::RollRight),
            brake: self.held(Key::Brake) || self.brake_tap,
        };
        self.brake_tap = false;
        self.pulses.clear();
        (input, self.action.take())
    }
}

fn pad() -> MutexGuard<'static, Pad> {
    static PAD: LazyLock<Mutex<Pad>> = LazyLock::new(Mutex::default);
    PAD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The platform owns visibility. Screens, focus changes and hidden controls release every finger.
pub fn set_visible(visible: bool) {
    let mut p = pad();
    if p.visible && !visible {
        *crate::throttle_hold() = Default::default();
    }
    p.visible = visible;
    if !visible {
        p.clear();
    }
}
pub fn cancel() {
    *crate::throttle_hold() = Default::default();
    let mut p = pad();
    p.clear();
    p.passenger = None;
    p.sync(None, false);
}
pub fn piloting() -> bool {
    solid::local_pilot_vessel_id().is_some()
}
/// Space reserved by the active flight pad. Desktop pilots keep the normal HUD.
pub fn flight_hud() -> Option<FlightHud> {
    if !cfg!(target_os = "android") {
        return None;
    }
    let p = pad();
    (p.visible && p.pilot.is_some()).then_some(FlightHud)
}

pub struct FlightHud;

impl FlightHud {
    /// Leave a gutter around both banks of flight controls.
    pub fn chat(&self, width: f32, content: f32) -> (f32, f32) {
        let scale = (width * 0.40 / content.max(1.)).min(1.);
        ((width - content * scale) * 0.5, scale)
    }

    pub fn map_limit(&self, height: f32) -> f32 {
        (height * 0.27 - 8.).floor().max(0.)
    }
}
pub fn start(finger: u64, point: [f32; 2]) -> bool {
    pad().start(finger, point)
}
pub fn moved(finger: u64, point: [f32; 2]) -> bool {
    pad().update(finger, point, false)
}
pub fn end(finger: u64, point: [f32; 2]) -> bool {
    pad().update(finger, point, true)
}

pub(crate) fn buttons() -> Vec<(Button, bool)> {
    let p = pad();
    p.layout().iter().map(|b| (*b, p.held(b.key))).collect()
}
pub(crate) fn visible() -> bool {
    pad().visible
}

pub(crate) fn poll(host: &dyn mod_api::ClientHost, pilot: Option<u64>) -> (PilotInput, Option<u8>) {
    if !visible() {
        return Default::default();
    }
    let passenger = solid::local_passenger_vessel_id();
    let nearby = passenger.is_none()
        && pilot.is_none()
        && host.local_player().is_some_and(|player| {
            let entity = player.entity();
            let Some(mut pos) = entity.position(host) else {
                return false;
            };
            pos[1] += entity.eye_height(host).unwrap_or(1.62);
            let reach = if player.game_mode(host).is_some_and(|mode| mode as i32 == 1) {
                5.0
            } else {
                4.5
            };
            solid::near_station(host.dimension(), pos, reach)
        });
    let deck = pilot.and_then(solid::flight).map(|f| f.mode);
    let mut p = pad();
    if p.deck.map(|d| d == net::FlightMode::Orbit) != deck.map(|d| d == net::FlightMode::Orbit) {
        p.clear();
    }
    p.deck = deck;
    if p.passenger != passenger {
        p.clear();
        p.passenger = passenger;
    }
    p.sync(pilot, nearby);
    if pilot.is_some() && (p.manual_tap || p.steps != 0) {
        p.adjust(&mut crate::throttle_hold());
    }
    p.read(pilot)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mission_fingers_keep_axes_live_and_release_only_the_chosen_action() {
        let mut p = Pad {
            visible: true,
            pilot: Some(9),
            ..Pad::default()
        };
        for (phase, key, action) in [
            (net::FlightMode::Pad, Key::Launch, net::ACTION_LAUNCH),
            (net::FlightMode::Separate, Key::Stage, net::ACTION_STAGE),
            (net::FlightMode::Interstage, Key::Stage, net::ACTION_STAGE),
            (net::FlightMode::Orbit, Key::Warp, net::ACTION_WARP),
            (net::FlightMode::Orbit, Key::Stage, net::ACTION_STAGE),
            (net::FlightMode::Landing, Key::Assist, net::ACTION_ASSIST),
            (net::FlightMode::Landing, Key::Cutoff, net::ACTION_CUTOFF),
        ] {
            p.deck = Some(phase);
            let point = |key| {
                let [x, y, w, h] = p.layout().iter().find(|b| b.key == key).unwrap().rect;
                [x + w * 0.5, y + h * 0.5]
            };
            let (axis, action_button) = (point(Key::Down), point(key));
            assert!(p.start(1, axis));
            assert!(p.start(2, action_button));
            assert!(p.update(2, action_button, true));
            let (keys, tap) = p.read(Some(9));
            assert_eq!((keys.vertical, tap), (-1., Some(action)));
            assert_eq!(p.read(Some(9)).1, None);
            p.clear();
        }
    }

    #[test]
    fn brief_landing_burn_and_orbital_trim_survive_one_poll_without_extending_a_hold() {
        let pilot = Some(42);
        let mut p = Pad {
            visible: true,
            pilot,
            deck: Some(net::FlightMode::Landing),
            ..Default::default()
        };
        let up = at(Key::Up);
        let left = at(Key::Left);
        assert!(p.start(1, up) && p.update(1, up, true));
        assert_eq!(p.read(pilot).0.vertical, 1.);
        assert_eq!(p.read(pilot), Default::default());
        assert!(p.start(1, up));
        assert_eq!(p.read(pilot).0.vertical, 1.);
        assert!(p.update(1, up, true));
        assert_eq!(p.read(pilot), Default::default());
        p.deck = Some(net::FlightMode::Orbit);
        assert!(p.start(1, left) && p.update(1, left, true));
        assert!(p.start(2, up) && p.update(2, [0.5, 0.5], true));
        let input = p.read(pilot).0;
        assert_eq!((input.yaw, input.vertical), (1., 0.));
        assert_eq!(p.read(pilot), Default::default());
        assert!(p.start(3, left) && p.update(3, left, true));
        p.sync(Some(43), false);
        assert_eq!(p.read(Some(43)), Default::default());
    }

    #[test]
    fn passenger_touch_only_exposes_exit() {
        let mut pad = Pad {
            visible: true,
            passenger: Some(7),
            ..Pad::default()
        };
        assert_eq!(pad.layout().len(), 1);
        assert_eq!(pad.layout()[0].key, Key::Exit);
        assert!(pad.start(2, at(Key::Exit)));
        pad.update(2, at(Key::Exit), true);
        assert_eq!(pad.read(None).1, Some(net::ACTION_TOGGLE_PILOT));
        assert_eq!(pad.read(None).1, None);
    }

    fn at(key: Key) -> [f32; 2] {
        let [x, y, w, h] = ENTER
            .iter()
            .chain(&CONTROLS)
            .find(|b| b.key == key)
            .unwrap()
            .rect;
        [x + w / 2., y + h / 2.]
    }
    #[test]
    fn separate_fingers_release_and_cancel_without_clicking_the_world() {
        let mut p = Pad {
            visible: true,
            ..Default::default()
        };
        assert!(!p.start(1, at(Key::Forward)));
        p.sync(Some(4), false);
        for (i, key) in [
            Key::Forward,
            Key::Right,
            Key::Up,
            Key::PitchDown,
            Key::RollLeft,
            Key::Brake,
        ]
        .into_iter()
        .enumerate()
        {
            assert!(p.start(i as u64, at(key)));
        }
        let (input, action) = p.read(Some(4));
        assert_eq!(action, None);
        assert_eq!(
            input,
            PilotInput {
                throttle: 1.,
                yaw: -1.,
                pitch: -1.,
                roll: 1.,
                vertical: 1.,
                brake: true
            }
        );
        assert!(p.update(1, [0.5; 2], false));
        assert_eq!(p.read(Some(4)).0.yaw, 0.);
        assert!(p.update(1, at(Key::Exit), true));
        assert!(p.update(5, at(Key::Brake), true));
        assert!(!p.read(Some(4)).0.brake);
        assert_eq!(p.read(Some(4)).0.throttle, 1.);
        p.sync(Some(8), false);
        assert_eq!(p.read(Some(8)), Default::default());
        assert!(p.start(10, at(Key::Reverse)));
        assert_eq!(p.read(Some(8)).0.throttle, -1.);
        p.clear();
        assert_eq!(p.read(Some(8)), Default::default());
    }
    #[test]
    fn trim_taps_require_release_inside_and_a_quick_brake_is_not_lost_between_ticks() {
        let pilot = Some(42);
        let mut p = Pad {
            visible: true,
            pilot,
            ..Default::default()
        };
        for (i, key) in [Key::HoldLess, Key::HoldLess, Key::HoldMore, Key::HeatUp]
            .into_iter()
            .enumerate()
        {
            assert!(p.start(i as u64, at(key)) && p.update(i as u64, at(key), true));
        }
        assert!(p.start(5, at(Key::HoldMore)) && p.update(5, [0.5; 2], true));
        let mut hold = crate::ThrottleHold::default();
        p.adjust(&mut hold);
        assert_eq!(hold.steps, -1);
        p.adjust(&mut hold);
        assert_eq!(hold.steps, -1);
        assert!(p.start(7, at(Key::Forward)) && p.update(7, at(Key::Forward), true));
        p.adjust(&mut hold);
        assert_eq!(hold.steps, 0);
        assert_eq!(p.read(pilot).1, Some(net::ACTION_BURNER_UP));
        assert!(p.start(6, at(Key::Brake)) && p.update(6, at(Key::Brake), true));
        assert!(p.read(pilot).0.brake);
        assert!(!p.read(pilot).0.brake);
        assert!(p.start(8, at(Key::HoldLess)) && p.update(8, at(Key::HoldLess), true));
        p.sync(Some(22), false);
        assert_eq!(p.steps, 0);
    }
    #[test]
    fn burner_taps_keep_steering_and_brakes_until_release() {
        let pilot = Some(42);
        let mut p = Pad {
            visible: true,
            pilot,
            ..Default::default()
        };
        assert!(p.start(1, at(Key::Forward)) && p.start(2, at(Key::Left)));
        assert!(p.start(3, at(Key::Brake)));
        for (key, action, braking) in [
            (Key::HeatUp, net::ACTION_BURNER_UP, true),
            (Key::HeatDown, net::ACTION_BURNER_DOWN, false),
        ] {
            assert!(p.start(4, at(key)) && p.update(4, at(key), true));
            let (held, tap) = p.read(pilot);
            let [Some(drive), Some(heat)] =
                crate::pilot_packets(pilot, PilotInput::default(), held, tap, false)
            else {
                panic!()
            };
            let keyboard =
                crate::keyboard_controls(1., 1., false, |k| braking && k == "key.keyboard.b");
            assert_eq!(drive.action, net::ACTION_CONTROL);
            assert_eq!(
                drive.input,
                crate::merge_controls(keyboard, PilotInput::default())
            );
            assert_eq!(
                (drive.vessel_id, heat.vessel_id, heat.action),
                (42, 42, action)
            );
            for packet in [drive, heat] {
                assert_eq!(net::PilotPacket::decode(&packet.encode()), Some(packet));
            }
            assert_eq!(p.read(pilot), (held, None));
            if braking {
                assert!(p.update(3, at(Key::Brake), true));
            }
        }
        let held = p.read(pilot).0;
        for (tap, exit, expected) in [
            (net::ACTION_BURNER_UP, true, net::ACTION_TOGGLE_PILOT),
            (net::ACTION_DISASSEMBLE, false, net::ACTION_DISASSEMBLE),
        ] {
            let [Some(one), None] =
                crate::pilot_packets(pilot, PilotInput::default(), held, Some(tap), exit)
            else {
                panic!()
            };
            assert_eq!((one.action, one.input), (expected, PilotInput::default()));
        }
        assert_eq!(
            crate::pilot_packets(None, held, held, None, true),
            [None, None]
        );
    }

    #[test]
    fn bank_buttons_and_u_o_lower_the_same_wing() {
        use aeronautics_physics::{BlockCell, Facing, RigidContraption, quat_rotate};
        let pilot = Some(1);
        for (button, key, wing) in [
            (Key::RollLeft, "key.keyboard.u", -1.),
            (Key::RollRight, "key.keyboard.o", 1.),
        ] {
            let mut p = Pad {
                visible: true,
                pilot,
                ..Default::default()
            };
            assert!(p.start(1, at(button)));
            let (input, _) = p.read(pilot);
            assert_eq!(input, crate::keyboard_controls(0., 0., false, |k| k == key));
            let mut ship = RigidContraption::from_blocks(
                1,
                [0., 64., 0.],
                vec![BlockCell::new(
                    [0; 3],
                    "minecraft:oak_planks",
                    Facing::North,
                )],
            );
            let telemetry = ship.step(0.05, input, |_| false);
            assert!(quat_rotate(ship.orientation, [wing, 0., 0.])[1] < 0.);
            assert!(telemetry.roll_deg * wing > 0.);
        }
    }

    #[test]
    fn pilot_and_exit_require_a_release_inside_and_never_repeat() {
        let mut p = Pad {
            visible: true,
            ..Default::default()
        };
        assert!(!p.start(1, at(Key::Pilot)));
        for (pilot, key) in [(None, Key::Pilot), (Some(42), Key::Exit)] {
            p.sync(pilot, pilot.is_none());
            assert!(p.start(1, at(key)));
            assert_eq!(p.read(pilot).1, None);
            assert!(p.update(1, [0.5; 2], true));
            assert_eq!(p.read(pilot).1, None);
            assert!(p.start(1, at(key)) && p.update(1, at(key), true));
            assert_eq!(p.read(pilot).1, Some(net::ACTION_TOGGLE_PILOT));
            assert_eq!(p.read(pilot).1, None);
        }
    }
    #[test]
    fn flight_overlays_clear_all_finger_targets() {
        for (width, height) in [(320., 180.), (600., 270.), (400., 300.)] {
            let map = FlightHud.map_limit(height);
            for button in CONTROLS {
                let [_, top, _, _] = button.rect;
                assert!(map + 10. < top * height);
            }
            let (x, scale) = FlightHud.chat(width, 332.);
            assert!(x >= 0. && x + 332. * scale <= width);
            for button in CONTROLS {
                let [left, top, w, h] = button.rect;
                let overlaps = x < (left + w) * width
                    && left * width < x + 332. * scale
                    && height - 40.0 < (top + h) * height
                    && top * height < height;
                assert!(!overlaps);
            }
        }
    }
    #[test]
    fn controls_fit_the_viewport_and_leave_the_hotbar_and_look_area_clear() {
        for b in &CONTROLS {
            let [x, y, w, h] = b.rect;
            assert!(
                x >= 0.
                    && y >= 0.
                    && x + w <= 1.
                    && y + h < 0.84
                    && w * 320. >= 40.
                    && h * 180. >= 20.
            );
            assert!(!b.contains([0.5; 2]));
            for other in CONTROLS.iter().filter(|o| o.key != b.key) {
                let [l, t, a, b] = other.rect;
                assert!(x + w <= l || y + h <= t || x >= l + a || y >= t + b);
            }
        }
    }
}
