// What makes the quest book pleasant to look at and nothing more: soft
// shadows and glows, the canvas's backdrop, thin progress bars, scroll bars.
// Every function returns draws for `hq_book` to place. Pure: no game types.
//
// The glows are cells of one sprite sheet (`tachyon/art/quest_book.py`).
// Without it the book loses them and nothing else.
use super::hq_book::{Draw, mix, rounded};
use super::hq_canvas::{self as canvas, View};

/// The book's one warm colour: what is current, what is chosen.
pub const ACCENT: u32 = 0xFFE0_A848;

pub const GLOW_SPRITE: &str = "horizon_quests:gui/glow";
pub const GLOW_CELL: f32 = 64.0;

/// A column of the glow sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glow {
    Shadow,
    Available,
    Progress,
    Reward,
    Pointed,
    Done,
}

/// The cell of the sheet for a glow round a square node or any other.
pub fn glow_cell(glow: Glow, square: bool) -> [f32; 4] {
    let row = if square { 1.0 } else { 0.0 };
    [
        glow as u8 as f32 * GLOW_CELL,
        row * GLOW_CELL,
        GLOW_CELL,
        GLOW_CELL,
    ]
}

/// A glow behind the node whose box is `node`, `spread` times as wide.
pub fn glow(glow: Glow, square: bool, node: [f32; 4], spread: f32) -> Draw {
    let [cx, cy] = canvas::centre(node);
    let side = node[2] * spread;
    Draw::Sprite {
        name: GLOW_SPRITE.to_owned(),
        src: glow_cell(glow, square),
        dst: [cx - side / 2.0, cy - side / 2.0, side, side],
        fallback: Vec::new(),
    }
}

/// `rect` in strips from colour `top` to colour `bottom`.
pub fn gradient([x, y, w, h]: [f32; 4], top: u32, bottom: u32, strips: usize) -> Vec<Draw> {
    let step = h / strips.max(1) as f32;
    (0..strips)
        .map(|i| Draw::Fill {
            rect: [x, y + i as f32 * step, w, step],
            colour: mix(top, bottom, (i as f32 + 0.5) / strips as f32),
        })
        .collect()
}

/// A soft shadow under a window filling `rect`, to draw before it.
pub fn shadow([x, y, w, h]: [f32; 4]) -> Vec<Draw> {
    (1..=5)
        .rev()
        .flat_map(|k| {
            let k = k as f32;
            rounded([x - k, y - k + 2.0, w + 2.0 * k, h + 2.0 * k], 0x2400_0000)
        })
        .collect()
}

/// A thin bar filled to `share` (0 to 1) in `colour`. Anything begun shows.
pub fn bar([x, y, w, h]: [f32; 4], share: f32, colour: u32) -> Vec<Draw> {
    let mut draws = vec![Draw::Fill {
        rect: [x, y, w, h],
        colour: 0x9000_0000,
    }];
    let share = share.clamp(0.0, 1.0);
    if share > 0.0 {
        draws.push(Draw::Fill {
            rect: [x, y, (w * share).max(1.0).min(w), h],
            colour,
        });
    }
    draws
}

/// Where a text or list in `area` is, scrolled by `scroll` of at most `max`:
/// nothing when it all fits.
pub fn scrollbar([x, y, w, h]: [f32; 4], scroll: f32, max: f32) -> Vec<Draw> {
    if max <= 0.0 || h < 16.0 {
        return Vec::new();
    }
    let size = (h * h / (h + max)).clamp(8.0, h);
    let at = y + (h - size) * (scroll / max).clamp(0.0, 1.0);
    vec![
        Draw::Fill {
            rect: [x + w - 2.0, y, 2.0, h],
            colour: 0x4000_0000,
        },
        Draw::Fill {
            rect: [x + w - 2.0, at, 2.0, size],
            colour: 0xFF5A_678A,
        },
    ]
}

/// The line from one node's centre to another's, `width` wide.
pub fn line(from: [f32; 2], to: [f32; 2], width: f32, colour: u32) -> Option<Draw> {
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let len = (dx * dx + dy * dy).sqrt();
    if !len.is_finite() || len < 0.001 {
        return None;
    }
    let (nx, ny) = (-dy / len * width / 2.0, dx / len * width / 2.0);
    Some(Draw::Quad {
        corners: [
            [from[0] + nx, from[1] + ny],
            [to[0] + nx, to[1] + ny],
            [to[0] - nx, to[1] - ny],
            [from[0] - nx, from[1] - ny],
        ],
        colour,
    })
}

const SKY: u32 = 0x5A2A_3E6E;
const GROUND: u32 = 0x3006_0810;
const DOT: u32 = 0x1CFF_FFFF;
const CROSS: u32 = 0x24FF_FFFF;
/// The least room between two dots, in GUI pixels.
const DOT_STEP: f32 = 18.0;

/// The canvas behind everything: dusk from top to bottom, two wide hazes
/// that follow the view slower than the quests do, and a fine grid that
/// moves with them.
pub fn backdrop(area: [f32; 4], view: &View) -> Vec<Draw> {
    let mut draws = gradient(area, SKY, GROUND, 24);
    let [cx, cy] = canvas::centre(area);
    let [x, y, w, h] = area;
    let side = w.max(h) * 1.1;
    for (k, across, down) in [(0.0, -0.28, -0.25), (1.0, 0.30, 0.28)] {
        let drift = |pan: f32| (pan * view.zoom * 0.12).clamp(-side / 4.0, side / 4.0);
        let at = [
            cx + w * across - drift(view.pan[0]),
            cy + h * down - drift(view.pan[1]),
        ];
        draws.push(Draw::Sprite {
            name: GLOW_SPRITE.to_owned(),
            src: [k * GLOW_CELL, 2.0 * GLOW_CELL, GLOW_CELL, GLOW_CELL],
            dst: [at[0] - side / 2.0, at[1] - side / 2.0, side, side],
            fallback: Vec::new(),
        });
    }
    let mut every = 1;
    while canvas::GRID * view.zoom * (every as f32) < DOT_STEP {
        every *= 2;
    }
    let step = canvas::GRID * every as f32;
    let first = view.to_world([cx, cy], [x, y]);
    let last = view.to_world([cx, cy], [x + w, y + h]);
    let cells = |axis: usize| {
        let (from, to) = (first[axis] / step, last[axis] / step);
        from.ceil() as i32..=to.floor() as i32
    };
    for j in cells(1) {
        for i in cells(0) {
            let world = [i as f32 * step, j as f32 * step];
            let [sx, sy] = view.to_screen([cx, cy], world).map(f32::floor);
            let mut dot = |rect, colour| draws.push(Draw::Fill { rect, colour });
            if i % 4 == 0 && j % 4 == 0 {
                dot([sx - 1.0, sy, 3.0, 1.0], CROSS);
                dot([sx, sy - 1.0, 1.0, 3.0], CROSS);
            } else {
                dot([sx, sy, 1.0, 1.0], DOT);
            }
        }
    }
    draws
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_and_scroll_bars_keep_inside_their_room() {
        let full = |draws: &[Draw]| match draws.last() {
            Some(Draw::Fill { rect, .. }) => *rect,
            other => panic!("{other:?}"),
        };
        let room = [10.0, 20.0, 50.0, 2.0];
        assert_eq!(full(&bar(room, 7.0, ACCENT)), room);
        // A task just begun shows, one not begun does not.
        assert_eq!(full(&bar(room, 0.001, ACCENT))[2], 1.0);
        assert_eq!(bar(room, 0.0, ACCENT).len(), 1);

        let list = [0.0, 0.0, 100.0, 80.0];
        assert!(scrollbar(list, 0.0, 0.0).is_empty(), "it all fits");
        let [_, top, _, size] = full(&scrollbar(list, 500.0, 120.0));
        assert_eq!((top + size, size), (80.0, 32.0));
    }

    #[test]
    fn the_grid_thins_out_as_the_canvas_zooms_out() {
        let dots = |zoom: f32| {
            let view = View {
                zoom,
                ..View::default()
            };
            backdrop([0.0, 0.0, 640.0, 360.0], &view).len()
        };
        for zoom in [canvas::MIN_ZOOM, 0.5, 1.0, canvas::MAX_ZOOM] {
            assert!(dots(zoom) < 1000, "{} at {zoom}", dots(zoom));
        }
    }
}
