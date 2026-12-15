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
        "jump" | "jump_dpad" | "up" => UP,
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
        "sneak" | "sneak_dpad" => [0, 774, 910, 476, 248, 112, 32, 0, 1022, 1022, 0],
        "dismount" => [
            1984, 1984, 1536, 1544, 1548, 1791, 1791, 1548, 1544, 1984, 1984,
        ],
        "sprint" => [0, 816, 408, 204, 102, 51, 102, 204, 408, 816, 0],
        "attack" => [7, 15, 31, 62, 636, 376, 240, 224, 432, 792, 1536],
        "interact" => [32, 112, 248, 508, 870, 1241, 1241, 1241, 730, 372, 32],
        "chat_icon" => [0, 2047, 2047, 1539, 1539, 1539, 2047, 2047, 448, 384, 256],
        "pause_icon" => [0, 462, 462, 462, 462, 462, 462, 462, 462, 462, 0],
        "more-dots" => [0, 0, 0, 0, 1911, 1911, 1911, 0, 0, 0, 0],
        "gear" => [112, 882, 1022, 476, 1935, 1935, 1935, 476, 1022, 882, 112],
        "debug_icon" => [0, 6, 6, 6, 54, 54, 54, 438, 438, 438, 0],
        "perspective_icon" => [0, 248, 508, 2047, 1935, 1879, 1879, 1935, 2047, 1022, 0],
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

pub(super) fn joystick(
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
        x + size * (0.33 + movement[0] * travel),
        y + size * (0.33 - movement[1] * travel),
        size * 0.34,
        size * 0.34,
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
    let cyan = ink(94, 240, 221, 255);
    let id = name.rsplit('/').next().unwrap_or(name);
    let accent = if pressed { cyan } else { white };
    if id == "joystick_frame" {
        rim(
            b,
            a,
            center,
            size * 0.49,
            size * 0.475,
            ink(14, 20, 28, 195),
        );
        rim(
            b,
            a,
            center,
            size * 0.475,
            size * 0.455,
            ink(242, 248, 255, 205),
        );
        rim(b, a, center, size * 0.455, 0., ink(13, 22, 32, 110));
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
        rim(b, a, center, size * 0.445, size * 0.39, accent);
        rim(
            b,
            a,
            center,
            size * 0.39,
            0.,
            if pressed {
                ink(75, 201, 192, 220)
            } else {
                ink(216, 230, 242, 210)
            },
        );
        return;
    }
    // An inset face leaves a forgiving invisible margin at the edge of the target.
    let scale = b.scale.max(1.);
    let step = (size * scale / 32.).round().max(1.).min(size * scale / 24.) / scale;
    let mut plate = |inset: f32, cut: f32, color| {
        let l = x + inset * step;
        let t = y + inset * step;
        let width = w - 2. * inset * step;
        let height = h - 2. * inset * step;
        let bevel = cut * step;
        b.fill(a, l + bevel, t, width - 2. * bevel, bevel, color);
        b.fill(a, l, t + bevel, width, height - 2. * bevel, color);
        b.fill(
            a,
            l + bevel,
            t + height - bevel,
            width - 2. * bevel,
            bevel,
            color,
        );
    };
    plate(1., 2., ink(5, 11, 18, 195));
    plate(
        2.,
        1.,
        if pressed {
            cyan
        } else {
            ink(228, 240, 248, 210)
        },
    );
    plate(
        3.,
        1.,
        if pressed {
            ink(22, 103, 104, 245)
        } else {
            ink(24, 33, 48, 238)
        },
    );
    // A narrow ledge lifts the face. Pressing sinks both the face and its glyph.
    let ledge = if pressed { 3. } else { h / step - 5. };
    b.fill(
        a,
        x + 4. * step,
        y + ledge * step,
        w - 8. * step,
        2. * step,
        shadow,
    );
    let unit = (size * 0.052 * scale).round().max(1.) / scale;
    let unit = unit.min(size / 14.);
    let snap = |v: f32| (v * scale).round() / scale;
    let x = snap(center[0] - 5.5 * unit);
    let y = snap(center[1] - 5.5 * unit + if pressed { step } else { -step * 0.5 });
    let rows = glyph(id);
    for (offset, tint) in [(unit * 0.65, shadow), (0., accent)] {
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
