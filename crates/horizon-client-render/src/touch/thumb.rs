//! Original touch glyphs and translucent thumb controls. All distances scale
//! with the hit box, including in the layout editor and on high-DPI screens.
use super::{HudAtlas, HudBatch, rgba};

type Glyph = [u16; 11];
const UP: Glyph = [32, 112, 248, 508, 1022, 2047, 112, 112, 112, 112, 112];
const RISE: Glyph = [32, 112, 248, 508, 910, 1543, 0, 0, 1022, 1022, 0];
const SWIM: Glyph = [32, 112, 248, 476, 910, 0, 0, 774, 1755, 504, 0];
const CORNER: Glyph = [0, 1022, 1022, 1008, 992, 1008, 952, 796, 14, 7, 2];

fn glyph(name: &str) -> Glyph {
    let flip = |mut rows: Glyph| {
        rows.reverse();
        rows
    };
    let mirror = |rows: Glyph| rows.map(|r| r.reverse_bits() >> 5);
    match name {
        "up" => UP,
        "jump" | "jump_dpad" => [32, 112, 248, 508, 1022, 2047, 112, 112, 0, 1022, 1022],
        "down" => flip(UP),
        "left" => [32, 96, 224, 480, 2047, 2047, 2047, 480, 224, 96, 32],
        "right" => mirror(glyph("left")),
        "up_left" => CORNER,
        "up_right" => mirror(CORNER),
        "down_left" => flip(CORNER),
        "down_right" => flip(mirror(CORNER)),
        "waterascend" => SWIM,
        "waterdescend" => flip(SWIM),
        "flyingascend" => RISE,
        "flyingdescend" => flip(RISE),
        "sneak" | "sneak_dpad" => [0, 1539, 774, 396, 216, 112, 32, 0, 1022, 1022, 0],
        "dismount" => [
            1984, 1984, 1536, 1544, 1548, 1791, 1791, 1548, 1544, 1984, 1984,
        ],
        "sprint" => [0, 1632, 816, 408, 204, 102, 204, 408, 816, 1632, 0],
        "attack" => [7, 15, 31, 62, 636, 376, 240, 224, 432, 792, 1536],
        "interact" => [112, 396, 514, 626, 1273, 1273, 1273, 626, 514, 396, 112],
        "chat_icon" => [0, 2047, 1025, 1025, 1317, 1025, 1025, 2047, 384, 256, 0],
        "pause_icon" => [0, 462, 462, 462, 462, 462, 462, 462, 462, 462, 0],
        "more-dots" => [0, 0, 0, 0, 1911, 1911, 1911, 0, 0, 0, 0],
        "gear" => [112, 626, 1022, 396, 1799, 1799, 1799, 396, 1022, 626, 112],
        "debug_icon" => [0, 6, 6, 6, 54, 54, 54, 438, 438, 438, 0],
        "perspective_icon" => [0, 248, 508, 2047, 1935, 1831, 1911, 1831, 1935, 2047, 0],
        "offhand_icon" => [8, 12, 2046, 2046, 12, 136, 384, 1023, 1023, 384, 128],
        "shield_icon" => [32, 248, 2047, 2017, 2017, 2017, 993, 1010, 500, 248, 112],
        _ => [0, 0, 0, 112, 248, 248, 248, 112, 0, 0, 0],
    }
}

// A single strip per side, with no double-blended seams at the corners.
fn rim(b: &mut HudBatch, a: &HudAtlas, center: [f32; 2], r: f32, inner: f32, color: u32) {
    let point = |p: [f32; 2], radius: f32| [center[0] + p[0] * radius, center[1] + p[1] * radius];
    for pair in super::circle_points().windows(3).step_by(2) {
        let p = pair[0];
        let q = pair[2];
        b.fill_quad(
            a,
            [point(p, r), point(q, r), point(q, inner), point(p, inner)],
            color,
        );
    }
}

pub(crate) fn movement(
    b: &mut HudBatch,
    a: &HudAtlas,
    bounds: [f32; 4],
    color: u32,
    left: [f32; 2],
    pressed: bool,
    mode: super::Mode,
) {
    let [x, y, w, h] = bounds;
    let size = w.min(h);
    let (x, y) = (x + (w - size) * 0.5, y + (h - size) * 0.5);
    if mode != super::Mode::Dpad {
        joystick(b, a, [x, y, size, size], color, left, pressed);
        return;
    }
    let cell = size / 3.0;
    for (dx, dy, name) in [
        (0, -1, "up"),
        (-1, 0, "left"),
        (1, 0, "right"),
        (0, 1, "down"),
    ] {
        let pressed = match (dx, dy) {
            (0, -1) => left[1] > 0.2,
            (0, 1) => left[1] < -0.2,
            (-1, 0) => left[0] < -0.2,
            _ => left[0] > 0.2,
        };
        paint(
            b,
            a,
            name,
            [
                x + cell * (dx + 1) as f32,
                y + cell * (dy + 1) as f32,
                cell,
                cell,
            ],
            color,
            pressed,
        );
    }
    if left[1].abs() > 0.2 {
        let (dy, names) = if left[1] > 0.0 {
            (0, ["up_left", "up_right"])
        } else {
            (2, ["down_left", "down_right"])
        };
        for (dx, name) in [0, 2].into_iter().zip(names) {
            let pressed = if dx == 0 {
                left[0] < -0.2
            } else {
                left[0] > 0.2
            };
            paint(
                b,
                a,
                name,
                [x + cell * dx as f32, y + cell * dy as f32, cell, cell],
                color,
                pressed,
            );
        }
    }
}

fn joystick(
    b: &mut HudBatch,
    a: &HudAtlas,
    bounds: [f32; 4],
    color: u32,
    movement: [f32; 2],
    pressed: bool,
) {
    let [x, y, size, _] = bounds;
    paint(b, a, "joystick_frame", bounds, color, false);
    let travel = 0.25 / movement[0].hypot(movement[1]).max(1.);
    let knob = [
        x + size * (0.31 + movement[0] * travel),
        y + size * (0.31 - movement[1] * travel),
        size * 0.38,
        size * 0.38,
    ];
    paint(b, a, "joystick_knob", knob, color, pressed);
}

pub(super) fn paint(
    b: &mut HudBatch,
    a: &HudAtlas,
    name: &str,
    rect: [f32; 4],
    color: u32,
    pressed: bool,
) {
    let [x, y, w, h] = rect;
    let size = w.min(h);
    let center = [x + w * 0.5, y + h * 0.5];
    let opacity = (color >> 24) as u8;
    if size <= 0.0 || opacity == 0 {
        return;
    }
    let ink = |r, g, bl, k: u16| rgba(r, g, bl, (u16::from(opacity) * k / 255) as u8);
    let shadow = ink(7, 14, 22, 225);
    let white = ink(250, 253, 255, 255);
    let active = ink(208, 255, 171, 255);
    let id = name.rsplit('/').next().unwrap_or(name);
    let accent = if pressed { active } else { white };
    if id == "joystick_frame" {
        rim(
            b,
            a,
            center,
            size * 0.49,
            size * 0.472,
            ink(14, 20, 28, 195),
        );
        rim(
            b,
            a,
            center,
            size * 0.472,
            size * 0.447,
            ink(242, 248, 255, 205),
        );
        rim(b, a, center, size * 0.447, 0., ink(16, 18, 20, 126));
        for [dx, dy] in [[1., 0.], [-1., 0.], [0., 1.], [0., -1.]] {
            let p = |u: f32, v: f32| {
                [
                    center[0] + size * (dx * u - dy * v),
                    center[1] + size * (dy * u + dx * v),
                ]
            };
            b.fill_quad(
                a,
                [p(0.42, 0.), p(0.35, 0.055), p(0.35, 0.), p(0.35, -0.055)],
                white,
            );
        }
        return;
    }
    if id == "joystick_knob" {
        rim(b, a, center, size * 0.5, size * 0.445, shadow);
        rim(b, a, center, size * 0.445, size * 0.37, accent);
        rim(
            b,
            a,
            center,
            size * 0.37,
            0.,
            if pressed {
                ink(81, 161, 49, 245)
            } else {
                ink(206, 210, 208, 232)
            },
        );
        return;
    }
    let step = face(b, a, rect, color, pressed);
    let scale = b.scale.max(1.);
    let snap = |v: f32| (v * scale).round() / scale;
    let unit = snap(size / 20.).max(1. / scale).min(size / 15.);
    let x = snap(center[0] - 5.5 * unit);
    let y = snap(center[1] - 5.5 * unit + if pressed { step } else { -step * 0.5 });
    let rows = glyph(id);
    for (offset, tint) in [(snap(unit * 0.75), shadow), (0., accent)] {
        for (i, row) in rows.iter().enumerate() {
            let mut bits = *row;
            while bits != 0 {
                let start = bits.trailing_zeros();
                let len = (bits >> start).trailing_ones();
                b.fill(
                    a,
                    x + (11 - start - len) as f32 * unit,
                    y + i as f32 * unit + offset,
                    len as f32 * unit,
                    unit,
                    tint,
                );
                bits &= !(((1 << len) - 1) << start);
            }
        }
    }
}

/// Draw the rim, bevel and translucent face as adjacent strips. Painting a
/// stack of filled rectangles would make the middle almost opaque at 65%.
pub(super) fn face(
    b: &mut HudBatch,
    a: &HudAtlas,
    [x, y, w, h]: [f32; 4],
    color: u32,
    pressed: bool,
) -> f32 {
    let scale = b.scale.max(1.);
    let snap = |v: f32| (v * scale).round() / scale;
    let size = w.min(h);
    let u = snap(size / 32.).max(1. / scale).min(size / 16.);
    let alpha = color >> 24;
    let tint = |r, g, blue, k: u32| rgba(r, g, blue, (alpha * k / 255u32) as u8);
    let outline = tint(9, 10, 11, 255u32);
    let edge = if pressed {
        tint(188, 244, 145, 255)
    } else {
        tint(232, 235, 232, 230)
    };
    let base = if pressed {
        tint(48, 118, 35, 250)
    } else {
        tint(23, 26, 28, 200)
    };
    let shade = tint(6, 8, 9, 245);
    let (l, t, r, d) = (snap(x + u), snap(y + u), snap(x + w - u), snap(y + h - u));
    let mut strip = |left, top, right, bottom, c| {
        b.fill(a, left, top, right - left, bottom - top, c);
    };
    // One-pixel steps on all four corners. The inner lip swaps sides on press.
    strip(l + u, t, r - u, t + u, outline);
    strip(l + u, d - u, r - u, d, outline);
    strip(l, t + u, l + u, d - u, outline);
    strip(r - u, t + u, r, d - u, outline);
    strip(l + u, t + u, r - u, t + 2. * u, edge);
    strip(l + u, t + 2. * u, l + 2. * u, d - 2. * u, edge);
    strip(r - 2. * u, t + 2. * u, r - u, d - 2. * u, edge);
    strip(l + u, d - 2. * u, r - u, d - u, edge);
    let (top, bottom) = if pressed {
        (t + 4. * u, d - 2. * u)
    } else {
        (t + 2. * u, d - 4. * u)
    };
    strip(l + 2. * u, top, r - 2. * u, bottom, base);
    let lip = if pressed { t + 2. * u } else { bottom };
    strip(l + 2. * u, lip, r - 2. * u, lip + 2. * u, shade);
    u
}
