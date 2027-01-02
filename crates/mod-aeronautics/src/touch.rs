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
const fn flight_button(key: Key, label: &'static str, rect: [f32; 4]) -> Button {
    Button { key, label, rect }
}
const ROCKET: [Button; 7] = [
    flight_button(Key::Forward, "forward", [0.03, 0.46, 0.2, 0.36]),
    flight_button(Key::Up, "more", [0.85, 0.51, 0.13, 0.16]),
    flight_button(Key::Down, "less", [0.85, 0.67, 0.13, 0.16]),
    flight_button(Key::Assist, "aid", [0.02, 0.302, 0.13, 0.115]),
    flight_button(Key::Brake, "abort", [0.17, 0.302, 0.13, 0.115]),
    flight_button(Key::Cutoff, "cut", [0.69, 0.706, 0.14, 0.117]),
    flight_button(Key::Launch, "ignition", [0.66, 0.526, 0.17, 0.142]),
];
const STAGE: [Button; 7] = [
    ROCKET[0],
    ROCKET[1],
    ROCKET[2],
    ROCKET[3],
    ROCKET[4],
    ROCKET[5],
    flight_button(Key::Stage, "drop", ROCKET[6].rect),
];
const ORBIT: [Button; 7] = [
    flight_button(Key::Forward, "pro", ROCKET[0].rect),
    flight_button(Key::Up, "out", ROCKET[1].rect),
    flight_button(Key::Down, "in", ROCKET[2].rect),
    ROCKET[3],
    ROCKET[4],
    flight_button(Key::Warp, "warp", ROCKET[5].rect),
    flight_button(Key::Stage, "jump", ROCKET[6].rect),
];
fn stick([x, y]: [f32; 2]) -> [f32; 2] {
    let (x, y) = ((0.13 - x) / 0.085, (0.64 - y) / 0.15);
    let length = x.hypot(y);
    if length <= 0.14 {
        return [0.; 2];
    }
    let scale = ((length - 0.14) / 0.86).min(1.) / length;
    [x * scale, y * scale]
}

struct Contact {
    button: Button,
    point: [f32; 2],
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
    trim: [f32; 2],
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
                Some(net::FlightMode::Pad) => &ROCKET,
                Some(net::FlightMode::Separate | net::FlightMode::Interstage) => &STAGE,
                Some(_) => &ROCKET[..6],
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
        self.trim = [0.; 2];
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
                point,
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
        contact.point = point;
        if self.deck.is_some() && matches!(contact.button.key, Key::Up | Key::Down) {
            contact.button = if point[1] < 0.67 {
                ROCKET[1]
            } else {
                ROCKET[2]
            };
        }
        contact.inside = contact.button.contains(point);
        if end {
            let Contact {
                button: b,
                point,
                inside,
                sampled,
            } = self.fingers.remove(&finger).unwrap();
            if self.deck.is_some() && b.key == Key::Forward {
                if inside && !sampled {
                    self.trim = stick(point);
                }
            } else if self.deck.is_some()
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
        let [yaw, throttle] = if self.deck.is_some() {
            self.fingers
                .values()
                .find(|c| c.button.key == Key::Forward && c.inside)
                .map_or(self.trim, |c| stick(c.point))
        } else {
            [
                axis(Key::Left, Key::Right),
                axis(Key::Forward, Key::Reverse),
            ]
        };
        let input = PilotInput {
            throttle,
            yaw,
            vertical: axis(Key::Up, Key::Down),
            pitch: axis(Key::PitchUp, Key::PitchDown),
            roll: axis(Key::RollLeft, Key::RollRight),
            brake: self.held(Key::Brake) || self.brake_tap,
        };
        self.brake_tap = false;
        self.pulses.clear();
        self.trim = [0.; 2];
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

pub fn orbit_size(width: f32, height: f32) -> f32 {
    (height * 0.45).min(width * 0.32).min(212.).floor()
}

pub(crate) struct RocketLayout {
    pub rect: [f32; 4],
    pub compact: bool,
    /// Width left of the map. Nothing in the director may cross it.
    pub room: f32,
    beside: bool,
    crew: bool,
}

pub(crate) fn rocket_layout(
    [width, height]: [f32; 2],
    mobile: bool,
    rocket: net::RocketReadout,
) -> Option<RocketLayout> {
    let orbit = rocket.flight.is_some_and(|f| f.orbit.is_some());
    let room = if orbit {
        width - orbit_size(width, height) - 12.
    } else if mobile {
        width - FlightHud.map_limit(height) - 10.
    } else {
        width
    };
    if rocket.flight.is_none() {
        if room < 64. || height < 40. || (mobile && height < 128.) {
            return None;
        }
        let compact = mobile || rocket.guided || height < 164.;
        let h = if compact { 31. } else { 58. };
        let y = if mobile { 2. } else { 4. };
        // Light rockets use the full pilot keypad, including the centre hold keys.
        // On short screens share the top row with the two coordinate lines.
        let limit = if mobile {
            height * CONTROLS[0].rect[1]
        } else {
            height
        };
        let beside = y + h + 4. + 22. > limit;
        let w = if beside { room * 0.58 } else { room - 8. }.min(184.);
        let right = room - w - 4.;
        let x = if beside {
            right
        } else {
            ((width - w) * 0.5).min(right)
        };
        return Some(RocketLayout {
            rect: [x, y, w, h],
            compact,
            room,
            beside,
            crew: false,
        });
    }
    let w = (room - 8.).min(244.);
    if w < 96. || height < 98. {
        return None;
    }
    let x = ((width - w) * 0.5).min(room - w - 4.);
    // The card, a gap of three and the hint line.
    let detailed = 58.;
    let compact = mobile && height * 0.282 <= detailed + 4.;
    let (y, h) = if compact { (1., 34.) } else { (4., detailed) };
    Some(RocketLayout {
        rect: [x, y, w, h],
        compact,
        room,
        beside: false,
        crew: true,
    })
}

impl RocketLayout {
    fn coordinates(&self, [width, height]: [f32; 2], mobile: bool, [w, h]: [f32; 2]) -> [f32; 3] {
        let [left, top, _, panel_h] = self.rect;
        // A crew panel is drawn at the top centre. Keep the coordinates below it
        // even on wide desktop views, so the panel can never cover the first row
        // when another HUD layer has already used the top-left corner.
        if self.beside || (!self.crew && w + 4. <= left) {
            return [0., 0., ((left - 4.) / w).min(1.)];
        }
        let bottom = top + panel_h;
        // On short screens use the gap between the two rocket control banks.
        if mobile && bottom + 4. + h > ROCKET[3].rect[1] * height {
            let x = width * (ROCKET[4].rect[0] + ROCKET[4].rect[2]);
            let end = self.room.min(width * ROCKET[6].rect[0]);
            return [bottom, x, ((end - x - 4.) / w).min(1.)];
        }
        [bottom, 0., ((self.room - 4.) / w).min(1.)]
    }
}

/// Space to reserve above the corner stack, horizontal inset and text scale.
pub fn mission_coordinates(size: [f32; 2], coords: [f32; 2]) -> [f32; 3] {
    let mobile = visible();
    solid::local_pilot_vessel_id()
        .and_then(solid::rocket_readout)
        .and_then(|r| rocket_layout(size, mobile, r))
        .map_or([0., 0., 1.], |layout| {
            layout.coordinates(size, mobile, coords)
        })
}

pub fn orbit_active() -> bool {
    orbit_state().is_some()
}
fn orbit_state() -> Option<aeronautics_physics::rocket::orbit::Orbit> {
    solid::local_pilot_vessel_id()
        .or_else(solid::local_passenger_vessel_id)
        .and_then(solid::flight)?
        .orbit
}

/// The orbit from above its pole: planet, target ring, flown path and ship.
pub fn orbit_map(left: f32, top: f32, w: f32, quad: impl FnMut([[f32; 2]; 4], u32)) {
    if let Some(o) = orbit_state() {
        plot(o, [left, top], w, quad);
    }
}

pub(crate) fn plot(
    o: aeronautics_physics::rocket::orbit::Orbit,
    [left, top]: [f32; 2],
    w: f32,
    mut quad: impl FnMut([[f32; 2]; 4], u32),
) {
    use crate::render::ring;
    use aeronautics_physics::rocket::orbit::RADIUS;
    use std::f32::consts::TAU;
    let draw = &mut quad;
    const GLASS: u32 = 0xd0_0f1419;
    const EDGE: u32 = 0xff_3a4650;
    const SEA: u32 = 0xff_24566b;
    const NIGHT: u32 = 0x70_0b1116;
    const SHORE: u32 = 0xff_5fa9bd;
    const PATH: u32 = 0xff_dfe5e8;
    const TARGET: u32 = 0xff_f4a55a;
    const SHIP: u32 = 0xff_74dfec;
    let track = o.track();
    let mid = [left + w * 0.5, top + w * 0.5];
    let rim = w * 0.49;
    let scale = (w * 0.43) as f64 / o.goal.max(track.apoapsis.min(3400.)).max(track.radius);
    let place = |p: [f64; 3]| {
        [
            mid[0] + (p[0] * scale) as f32,
            mid[1] - ((p[2] - p[1] * 0.38) * scale) as f32,
        ]
    };
    let inside = |p: [f32; 2]| (p[0] - mid[0]).hypot(p[1] - mid[1]) < rim - 2.;
    let wedge = |from: f32, to: f32, r: f32| {
        let at = |a: f32| [mid[0] + r * a.cos(), mid[1] + r * a.sin()];
        [mid, at(from), at((from + to) * 0.5), at(to)]
    };
    let slices = 48;
    for i in 0..slices {
        let step = TAU / slices as f32;
        draw(wedge(i as f32 * step, (i + 1) as f32 * step, rim), GLASS);
    }
    ring(draw, mid, rim - 1., rim, 72, EDGE);
    // A lit sea with a soft night side and one bright shoreline.
    let planet = (RADIUS * scale) as f32;
    for i in 0..slices {
        let step = TAU / slices as f32;
        let (from, to) = (i as f32 * step, (i + 1) as f32 * step);
        draw(wedge(from, to, planet), SEA);
        if i < slices / 2 {
            draw(wedge(from, to, planet), NIGHT);
        }
    }
    ring(draw, mid, planet - 0.8, planet, 64, SHORE);
    // Every other dash marks the ring to reach.
    let goal = (o.goal * scale) as f32;
    let mut dash = 0;
    ring(
        &mut |points, color| {
            if dash % 2 == 0 {
                draw(points, color);
            }
            dash += 1;
        },
        mid,
        goal - 0.5,
        goal + 0.5,
        72,
        TARGET,
    );
    let steps = 96;
    let mut last: Option<[f32; 2]> = None;
    for i in 0..=steps {
        let angle = f64::from(i) * std::f64::consts::TAU / f64::from(steps);
        let here = track.point(angle).map(place).filter(|p| inside(*p));
        if let (Some(a), Some(b)) = (last, here) {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let k = 0.55 / dx.hypot(dy).max(0.01);
            let (nx, ny) = (-dy * k, dx * k);
            draw(
                [
                    [a[0] + nx, a[1] + ny],
                    [b[0] + nx, b[1] + ny],
                    [b[0] - nx, b[1] - ny],
                    [a[0] - nx, a[1] - ny],
                ],
                PATH,
            );
        }
        last = here;
    }
    let mut diamond = |[x, y]: [f32; 2], r: f32, color: u32| {
        draw([[x, y - r], [x + r, y], [x, y + r], [x - r, y]], color);
    };
    for angle in [0., std::f64::consts::PI] {
        if let Some(p) = track.point(angle).map(place).filter(|p| inside(*p)) {
            diamond(p, 2.2, PATH);
        }
    }
    let now = place(o.position);
    if inside(now) {
        diamond(now, 4.2, GLASS | 0xff00_0000);
        diamond(now, 3., SHIP);
    }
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

pub(crate) fn flight_stick() -> Option<[f32; 2]> {
    let p = pad();
    (p.visible && p.pilot.is_some() && p.deck.is_some()).then(|| {
        p.fingers
            .values()
            .find(|c| c.button.key == Key::Forward && c.inside)
            .map_or([0.; 2], |c| stick(c.point))
    })
}
/// Every layout, and whether it belongs to a crewed rocket.
#[cfg(test)]
pub(crate) fn decks() -> [(&'static [Button], bool); 6] {
    [
        (&CONTROLS, false),
        (&ROCKET, true),
        (&STAGE, true),
        (&ORBIT, true),
        (&PASSENGER, false),
        (&ENTER, false),
    ]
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
    fn coordinates_clear_the_director_map_and_rocket_buttons() {
        use net::{FlightMode, FlightPanel, RocketReadout};
        let crew = |mode| FlightPanel {
            mode,
            assist: false,
            seconds: 0,
            boosters: 0,
            throttle: 0,
            hover: 0,
            rcs: 0,
            landing_legs: 0,
            manifolds: 0,
            radiators: 0,
            beacons: 0,
            height: 0.,
            offset: [0.; 2],
            orbit: (mode == FlightMode::Orbit)
                .then(|| aeronautics_physics::rocket::orbit::Orbit::new(false)),
        };
        for size @ [width, height] in [
            [280., 128.],
            [320., 180.],
            [400., 210.],
            [480., 270.],
            [800., 450.],
        ] {
            for mobile in [false, true] {
                for (flight, guided) in [
                    (None, false),
                    (None, true),
                    (Some(crew(FlightMode::Ascent)), true),
                    (Some(crew(FlightMode::Orbit)), true),
                ] {
                    let layout = rocket_layout(
                        size,
                        mobile,
                        RocketReadout {
                            flight,
                            guided,
                            remaining: 4000,
                            capacity: 8000,
                        },
                    )
                    .unwrap();
                    let [left, top, _, panel_h] = layout.rect;
                    for w in [114., 196.] {
                        let [below, dx, scale] = layout.coordinates(size, mobile, [w, 22.]);
                        let (x, y) = (2. + dx, 2. + below);
                        let (right, bottom) = (x + w * scale, y + 22. * scale);
                        assert!(scale > 0. && right < width && bottom < height);
                        assert!(right < left || y > top + panel_h);
                        if flight.is_some() {
                            assert!(y > top + panel_h);
                        }
                        if width == 800. && flight.is_none() {
                            assert_eq!([x, y, scale], [2., 2., 1.]);
                        }
                        if flight.is_some_and(|f| f.mode == FlightMode::Orbit) {
                            assert!(right < width - orbit_size(width, height) - 6.);
                        }
                        if mobile {
                            let buttons = if flight.is_some() {
                                &ROCKET[..]
                            } else {
                                &CONTROLS[..]
                            };
                            for button in buttons {
                                let [l, t, bw, _] = button.rect;
                                assert!(
                                    bottom < t * height
                                        || right < l * width
                                        || x > (l + bw) * width
                                );
                            }
                        }
                    }
                }
            }
        }
    }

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
        let up = [0.91, 0.59];
        let left = [0.04, 0.64];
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
    fn every_orbit_stays_inside_the_round_map() {
        use aeronautics_physics::rocket::orbit::Orbit;
        let burn = PilotInput {
            throttle: 1.,
            ..Default::default()
        };
        for outer in [false, true] {
            let mut o = Orbit::new(outer);
            for tick in 0..900 {
                if tick % 60 == 0 {
                    let mut drawn = 0;
                    plot(o, [300., 4.], 121., |quad, _| {
                        drawn += 1;
                        for [x, y] in quad {
                            let far = (x - 360.5).hypot(y - 64.5);
                            assert!(far <= 60.5 * 0.99, "{far} at tick {tick}");
                        }
                    });
                    assert!(drawn > 150);
                }
                // A full burn ends on an escape path, past the edge of the map.
                o.step(burn, false);
            }
        }
    }

    #[test]
    fn orbit_map_grows_beyond_terrain_and_leaves_room_for_right_thumb() {
        for [width, height] in [[280., 128.], [320., 180.], [400., 300.], [640., 360.]] {
            let size = orbit_size(width, height);
            assert!(size > FlightHud.map_limit(height));
            for button in ORBIT {
                let [x, y, w, _] = button.rect;
                assert!((x + w) * width < width - size - 8. || y * height > size + 8.);
            }
        }
    }
    #[test]
    fn flight_stick_tracks_two_axes_while_another_finger_reverses_the_burn() {
        let mut p = Pad {
            visible: true,
            pilot: Some(7),
            deck: Some(net::FlightMode::Orbit),
            ..Default::default()
        };
        assert!(p.start(1, [0.13, 0.64]));
        assert_eq!(p.read(Some(7)).0, PilotInput::default());
        assert!(p.update(1, [0.08, 0.53], false) && p.start(2, [0.91, 0.55]));
        let input = p.read(Some(7)).0;
        assert!(input.yaw > 0.4 && input.throttle > 0.5 && input.vertical == 1.);
        assert!(p.update(2, [0.91, 0.72], false));
        assert_eq!(p.read(Some(7)).0.vertical, -1.);
        p.clear();
        assert_eq!(p.read(Some(7)), Default::default());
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
