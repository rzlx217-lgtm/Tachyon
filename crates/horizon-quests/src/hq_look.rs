// What makes the quest book pleasant to look at and nothing more. The book is
// an engineer's drawing board: a quest that cannot be started yet is a drawing
// on blueprint paper, and once it opens it is built, in andesite, then copper
// while it is worked on, then brass, its cogwheel turning. Windows are metal
// plates, woven panels and paper. Every function returns draws for `hq_book`
// to place. Pure: no game types.
//
// The pictures are cells of sprite sheets (`tachyon/art/quest_book.py`).
// Without them plain colours take their place.
use super::hq_book::{Draw, mix, rounded, tone};
use super::hq_canvas::{self as canvas, View};
use super::hq_logic::QuestState;

/// The book's one warm colour, brass: what is current, what is chosen.
pub const ACCENT: u32 = 0xFFE4_B254;
/// The dark line round everything built.
pub const OUTLINE: u32 = 0xFF12_0E10;
/// What blueprints are drawn with.
const INK: u32 = 0x00B2_D6FF;

pub const GLOW_SPRITE: &str = "horizon_quests:gui/glow";
pub const GLOW_CELL: f32 = 64.0;
/// The small cogwheels' sheet and the large ones'.
pub const COG_SPRITES: [&str; 2] = ["horizon_quests:gui/cogs", "horizon_quests:gui/cogs_large"];
pub const COG_CELL: f32 = 96.0;
/// The pictures that carry a cogwheel on by one tooth.
pub const COG_TURNS: usize = 16;
/// The cogwheels in a row of their sheet.
pub const COG_COLUMNS: usize = 10;
pub const PART_SPRITE: &str = "horizon_quests:gui/parts";
/// A part's cell, in GUI pixels, and the sheet's pixels in each of them.
pub const PART_CELL: f32 = 32.0;
pub const PART_SCALE: f32 = 4.0;
/// The parts in a row of their sheet.
pub const PART_COLUMNS: usize = 8;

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

/// What a quest's frame is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metal {
    Blueprint,
    Andesite,
    Copper,
    Brass,
}

impl Metal {
    pub fn of(state: QuestState) -> Metal {
        match state {
            QuestState::Locked => Metal::Blueprint,
            QuestState::Available => Metal::Andesite,
            QuestState::InProgress => Metal::Copper,
            QuestState::RewardsWaiting | QuestState::Done => Metal::Brass,
        }
    }

    /// The plate of a window about it.
    pub fn plate(self) -> Part {
        match self {
            Metal::Blueprint => Part::Steel,
            Metal::Andesite => Part::Andesite,
            Metal::Copper => Part::Copper,
            Metal::Brass => Part::Brass,
        }
    }

    /// The teeth its cogwheel turns by each tick: only what works moves.
    fn speed(self) -> f32 {
        match self {
            Metal::Blueprint | Metal::Andesite => 0.0,
            Metal::Copper => 0.03,
            Metal::Brass => 0.08,
        }
    }
}

/// The cells of `gui/parts`, in their order on the sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Steel,
    Andesite,
    Copper,
    Brass,
    Iron,
    Wood,
    Paper,
    Tag,
    Girder,
    Slot,
    SlotPointed,
    SlotDone,
    SlotClaim,
    Dial,
    GlassTop,
    Glass,
    GlassBottom,
    Rivet,
}

impl Part {
    /// What stands in for it without its picture.
    fn plain(self) -> u32 {
        match self {
            Part::Steel => 0xFF6C_7F96,
            Part::Andesite => 0xFF96_9B92,
            Part::Copper => 0xFFC9_704C,
            Part::Brass | Part::Dial => 0xFFE4_B254,
            Part::Iron => 0xFF3A_3030,
            Part::Wood => 0xFF60_3C30,
            Part::Paper | Part::Tag => 0xFFF2_E6C8,
            Part::Girder | Part::GlassTop | Part::Glass | Part::GlassBottom => 0xFF4A_403E,
            Part::Slot | Part::Rivet => 0xFF4A_372E,
            Part::SlotPointed => 0xFF6A_5244,
            Part::SlotDone => 0xFF4E_7038,
            Part::SlotClaim => 0xFF8A_6A2C,
        }
    }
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

/// The cell of a cog sheet for a cogwheel turned by `teeth` teeth.
pub fn cog_cell(metal: Metal, teeth: f32) -> [f32; 4] {
    let step = (teeth.rem_euclid(1.0) * COG_TURNS as f32) as usize % COG_TURNS;
    let k = match metal {
        Metal::Andesite => step,
        Metal::Copper => COG_TURNS + step,
        Metal::Brass => 2 * COG_TURNS + step,
        // A drawing does not turn.
        Metal::Blueprint => 3 * COG_TURNS,
    };
    [
        (k % COG_COLUMNS) as f32 * COG_CELL,
        (k / COG_COLUMNS) as f32 * COG_CELL,
        COG_CELL,
        COG_CELL,
    ]
}

/// The cogwheel behind a round or six-sided node whose box is `node`.
/// `ticks`: how long the book has been open.
pub fn cog(large: bool, metal: Metal, node: [f32; 4], ticks: f32) -> Draw {
    let [cx, cy] = canvas::centre(node);
    let side = node[2] * if large { 1.2 } else { 1.27 };
    Draw::Sprite {
        name: COG_SPRITES[usize::from(large)].to_owned(),
        src: cog_cell(metal, ticks * metal.speed()),
        dst: [cx - side / 2.0, cy - side / 2.0, side, side],
        fallback: Vec::new(),
    }
}

/// The piece `src` (GUI pixels) of a part's cell, stretched into `dst`.
pub fn part(part: Part, src: [f32; 4], dst: [f32; 4]) -> Draw {
    let k = part as usize;
    let cell = [
        (k % PART_COLUMNS) as f32 * PART_CELL,
        (k / PART_COLUMNS) as f32 * PART_CELL,
    ];
    Draw::Sprite {
        name: PART_SPRITE.to_owned(),
        src: [cell[0] + src[0], cell[1] + src[1], src[2], src[3]].map(|v| v * PART_SCALE),
        dst,
        fallback: vec![Draw::Fill {
            rect: dst,
            colour: part.plain(),
        }],
    }
}

/// A part whose `margin` GUI pixels along each side keep their size while
/// its middle is stretched to fill `rect`.
pub fn nine(one: Part, margin: f32, [x, y, w, h]: [f32; 4]) -> Vec<Draw> {
    let side = |at: f32, size: f32| {
        let edge = margin.min(size / 2.0);
        [
            (0.0, margin, at, edge),
            (
                margin,
                PART_CELL - 2.0 * margin,
                at + edge,
                size - 2.0 * edge,
            ),
            (PART_CELL - margin, margin, at + size - edge, edge),
        ]
    };
    let mut draws = Vec::with_capacity(9);
    for (sy, sh, dy, dh) in side(y, h) {
        for (sx, sw, dx, dw) in side(x, w) {
            if dw > 0.0 && dh > 0.0 {
                draws.push(part(one, [sx, sy, sw, sh], [dx, dy, dw, dh]));
            }
        }
    }
    draws
}

/// A metal plate filling `rect`.
pub fn plate(metal: Part, rect: [f32; 4]) -> Vec<Draw> {
    nine(metal, 3.0, rect)
}

/// `rect` covered by a part's cells of `tile` GUI pixels, those at the right
/// and the bottom cut short.
pub fn tiles(one: Part, tile: [f32; 2], [x, y, w, h]: [f32; 4]) -> Vec<Draw> {
    let mut draws = Vec::new();
    let mut top = 0.0;
    while top + 0.01 < h {
        let height = tile[1].min(h - top);
        let mut left = 0.0;
        while left + 0.01 < w {
            let width = tile[0].min(w - left);
            let dst = [x + left, y + top, width, height];
            draws.push(part(one, [0.0, 0.0, width, height], dst));
            left += tile[0];
        }
        top += tile[1];
    }
    draws
}

/// A woven panel of wood or iron filling `rect`.
pub fn woven(one: Part, rect: [f32; 4]) -> Vec<Draw> {
    tiles(one, [PART_CELL; 2], rect)
}

/// The girder along one of the book's sides.
pub fn girder(rect: [f32; 4]) -> Vec<Draw> {
    tiles(Part::Girder, [canvas::RAIL, PART_CELL], rect)
}

/// A parcel tag filling `rect`, its point with the eyelet on the left.
pub fn tag([x, y, w, h]: [f32; 4]) -> Vec<Draw> {
    let (point, end) = (10.0, 3.0);
    vec![
        part(Part::Tag, [0.0, 0.0, point, 16.0], [x, y, point, h]),
        part(
            Part::Tag,
            [point, 0.0, 12.0, 16.0],
            [x + point, y, (w - point - end).max(0.0), h],
        ),
        part(
            Part::Tag,
            [PART_CELL - end, 0.0, end, 16.0],
            [x + w - end, y, end, h],
        ),
    ]
}

/// A rivet, 4 wide, its top-left corner at `at`.
pub fn rivet(at: [f32; 2]) -> Draw {
    part(Part::Rivet, [0.0, 0.0, 4.0, 4.0], [at[0], at[1], 4.0, 4.0])
}

/// A gauge `size` wide, its needle at `share` (0 to 1) of its scale.
pub fn gauge([x, y]: [f32; 2], size: f32, share: f32) -> Vec<Draw> {
    let dst = [x, y, size, size];
    let centre = canvas::centre(dst);
    let turn = (150.0 + 240.0 * share.clamp(0.0, 1.0)).to_radians();
    let to = |r: f32| {
        [
            centre[0] + turn.cos() * size * r,
            centre[1] + turn.sin() * size * r,
        ]
    };
    let mut draws = vec![part(Part::Dial, [0.0, 0.0, 24.0, 24.0], dst)];
    draws.extend(line(to(-0.08), to(0.31), size * 0.06, 0xFFB4_2E22));
    let hub = size * 0.13;
    draws.push(Draw::Fill {
        rect: [centre[0] - hub / 2.0, centre[1] - hub / 2.0, hub, hub],
        colour: 0xFF34_2622,
    });
    draws
}

/// A glass tank 10 wide, `h` high, filled from the bottom to `share` (0 to
/// 1) with something of `colour`.
pub fn tank([x, y]: [f32; 2], h: f32, share: f32, colour: u32) -> Vec<Draw> {
    const CAP: f32 = 7.0;
    let mut draws = Vec::new();
    let room = (h - 2.0 * CAP).max(0.0);
    draws.extend(tiles(
        Part::Glass,
        [10.0, PART_CELL],
        [x, y + CAP, 10.0, room],
    ));
    let full = room * share.clamp(0.0, 1.0);
    if full > 0.0 {
        let top = y + CAP + room - full;
        let mut fill = |rect, colour| draws.push(Draw::Fill { rect, colour });
        fill([x + 2.0, top, 6.0, full], colour);
        fill([x + 2.0, top, 1.0, full], tone(colour, 34));
        fill([x + 7.0, top, 1.0, full], tone(colour, -40));
        fill([x + 2.0, top, 6.0, 1.0_f32.min(full)], tone(colour, 60));
    }
    draws.push(part(
        Part::GlassTop,
        [0.0, 0.0, 10.0, CAP],
        [x, y, 10.0, CAP],
    ));
    draws.push(part(
        Part::GlassBottom,
        [0.0, PART_CELL - CAP, 10.0, CAP],
        [x, y + h - CAP, 10.0, CAP],
    ));
    draws
}

/// The ink that says on paper what `ink` (a text colour) says on the dark:
/// the same hue, dark enough to read.
pub fn on_paper(ink: u32) -> u32 {
    let parts = [16, 8, 0].map(|shift| (ink >> shift & 0xFF) as f32);
    let (high, low) = (
        parts.into_iter().fold(0.0, f32::max),
        parts.into_iter().fold(255.0, f32::min),
    );
    // Near grey: brown-black for what is bright, a lighter brown for the rest.
    if high - low < 42.0 {
        return if high > 200.0 { 0x38_281E } else { 0x66_503C };
    }
    let light = (parts[0] * 0.30 + parts[1] * 0.59 + parts[2] * 0.11).max(1.0);
    let k = (92.0 / light).min(1.0);
    parts
        .into_iter()
        // A little more of its own hue: pale colours would turn to mud.
        .map(|part| (((part - low * 0.55) * k).clamp(0.0, 255.0)) as u32)
        .fold(0, |ink, part| ink << 8 | part)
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
        colour: 0xB00C_0808,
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
            rect: [x + w - 3.0, y, 3.0, h],
            colour: 0x7010_0A08,
        },
        Draw::Fill {
            rect: [x + w - 3.0, at, 3.0, size],
            colour: 0xFFB0_8444,
        },
    ]
}

/// The line from one point to another, `width` wide.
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

/// The belt from one node's centre to another's, of `colour`, at `zoom`. A
/// belt not `built` yet is a thin line of ink.
pub fn belt(from: [f32; 2], to: [f32; 2], zoom: f32, built: bool, colour: u32) -> Vec<Draw> {
    if !built {
        let thread = 0x7800_0000 | (colour & 0xFF_FFFF);
        return Vec::from_iter(line(from, to, (1.1 * zoom).max(0.75), thread));
    }
    let (edge, band) = ((6.2 * zoom).max(2.0), (4.4 * zoom).max(1.0));
    let body = mix(0xFF2C_2422, colour | 0xFF00_0000, 0.34);
    [
        line(from, to, edge, OUTLINE),
        line(from, to, band, body),
        line(from, to, band * 0.45, tone(body, -16)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The blueprint, top and bottom.
const PAPER_TOP: u32 = 0xF624_4A7E;
const PAPER_BOTTOM: u32 = 0xF616_2F57;
/// The least room between two lines of its grid, in GUI pixels.
const GRID_STEP: f32 = 12.0;

/// The canvas behind everything: blueprint paper, its grid moving with the
/// quests, and the great machine of the chapter drawn across it, which
/// follows the view slower than they do. The machine turns the faster the
/// more of the chapter is done (`share`, 0 to 1); `None` leaves it out.
/// `ticks`: how long the book has been open.
pub fn backdrop(area: [f32; 4], view: &View, share: Option<f32>, ticks: f32) -> Vec<Draw> {
    let mut draws = gradient(area, PAPER_TOP, PAPER_BOTTOM, 16);
    let origin = canvas::centre(area);
    let [x, y, w, h] = area;
    let mut every = 1;
    while canvas::GRID * view.zoom * (every as f32) < GRID_STEP {
        every *= 2;
    }
    let step = canvas::GRID * every as f32;
    let first = view.to_world(origin, [x, y]);
    let last = view.to_world(origin, [x + w, y + h]);
    for axis in 0..2 {
        let (from, to) = (first[axis] / step, last[axis] / step);
        for k in from.ceil() as i32..=to.floor() as i32 {
            let mut world = [0.0; 2];
            world[axis] = k as f32 * step;
            let at = view.to_screen(origin, world)[axis].floor();
            let strong = k.rem_euclid(4) == 0;
            draws.push(Draw::Fill {
                rect: if axis == 0 {
                    [at, y, 1.0, h]
                } else {
                    [x, at, w, 1.0]
                },
                colour: if strong { 0x2400_0000 } else { 0x1000_0000 } | INK,
            });
        }
    }
    if let Some(share) = share {
        // Two wheels that mesh, the larger low on the right.
        let unit = w.min(h * 1.6);
        let drift = |pan: f32| (pan * view.zoom * 0.10).clamp(-unit * 0.2, unit * 0.2);
        let at = [
            x + w * 0.76 - drift(view.pan[0]),
            y + h * 0.66 - drift(view.pan[1]),
        ];
        let (big, small) = (unit * 0.30, unit * 0.15);
        let lean = 3.7_f32;
        let apart = big + small * 0.985;
        let other = [at[0] + lean.cos() * apart, at[1] + lean.sin() * apart];
        // Teeth a tick. The smaller wheel has half the teeth, turns the other
        // way, and stands so that a tooth of one meets a gap of the other.
        let turned = ticks * 0.035 * share.clamp(0.0, 1.0);
        let tooth = std::f32::consts::TAU / 24.0;
        draws.extend(ink_cog(at, big, 24, turned * tooth));
        let meet = std::f32::consts::PI + lean + (lean - turned * tooth) * 2.0 + tooth;
        draws.extend(ink_cog(other, small, 12, meet));
    }
    // The drawing's frame.
    for rect in [
        [x + 3.0, y + 3.0, w - 6.0, 1.0],
        [x + 3.0, y + h - 4.0, w - 6.0, 1.0],
        [x + 3.0, y + 4.0, 1.0, h - 8.0],
        [x + w - 4.0, y + 4.0, 1.0, h - 8.0],
    ] {
        draws.push(Draw::Fill {
            rect,
            colour: 0x3000_0000 | INK,
        });
    }
    draws
}

/// A cogwheel of `teeth` teeth drawn in ink, its pitch circle `radius` wide,
/// turned by `angle`: a tooth points that way at rest.
fn ink_cog(centre: [f32; 2], radius: f32, teeth: usize, angle: f32) -> Vec<Draw> {
    let at = |r: f32, turn: f32| {
        [
            centre[0] + radius * r * (angle + turn).cos(),
            centre[1] + radius * r * (angle + turn).sin(),
        ]
    };
    let depth = 2.6 / teeth as f32;
    let (root, top) = (1.0 - depth, 1.0 + depth);
    let step = std::f32::consts::TAU / teeth as f32;
    let colour = 0x2600_0000 | INK;
    let mut draws = Vec::new();
    for k in 0..teeth {
        let middle = k as f32 * step;
        let outline = [
            at(root, middle - step * 0.30),
            at(top, middle - step * 0.17),
            at(top, middle + step * 0.17),
            at(root, middle + step * 0.30),
            at(root, middle + step * 0.70),
        ];
        draws.extend(
            outline
                .windows(2)
                .filter_map(|p| line(p[0], p[1], 1.0, colour)),
        );
    }
    // A hub, a rim and spokes: what shows it turning.
    for (r, sides, colour) in [(0.72, 36, 0x1800_0000 | INK), (0.22, 16, colour)] {
        let points: Vec<_> = (0..=sides)
            .map(|k| at(r, k as f32 * std::f32::consts::TAU / sides as f32))
            .collect();
        draws.extend(
            points
                .windows(2)
                .filter_map(|p| line(p[0], p[1], 1.0, colour)),
        );
    }
    for k in 0..6 {
        let turn = k as f32 * std::f32::consts::TAU / 6.0;
        draws.extend(line(at(0.22, turn), at(0.72, turn), 1.0, 0x1800_0000 | INK));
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
    fn the_blueprint_stays_cheap_however_far_it_is_zoomed() {
        let draws = |zoom: f32| {
            let view = View {
                zoom,
                ..View::default()
            };
            backdrop([0.0, 0.0, 640.0, 360.0], &view, Some(0.5), 100.0).len()
        };
        for zoom in [canvas::MIN_ZOOM, 0.5, 1.0, canvas::MAX_ZOOM] {
            assert!(draws(zoom) < 450, "{} at {zoom}", draws(zoom));
        }
    }

    #[test]
    fn plates_and_panels_cover_their_box_and_nothing_else() {
        let covered = |draws: &[Draw]| {
            let mut area = 0.0;
            let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for draw in draws {
                let Draw::Sprite {
                    dst: [x, y, w, h], ..
                } = draw
                else {
                    panic!("{draw:?}");
                };
                area += w * h;
                bounds = [
                    bounds[0].min(*x),
                    bounds[1].min(*y),
                    bounds[2].max(x + w),
                    bounds[3].max(y + h),
                ];
            }
            (area, bounds)
        };
        // Also one too small for its margins, and one that ends inside a tile.
        for rect in [
            [10.0, 20.0, 50.0, 16.0],
            [0.0, 0.0, 4.0, 5.0],
            [5.0, 5.0, 70.0, 33.0],
        ] {
            let whole = (
                rect[2] * rect[3],
                [rect[0], rect[1], rect[0] + rect[2], rect[1] + rect[3]],
            );
            assert_eq!(covered(&plate(Part::Brass, rect)), whole);
            assert_eq!(covered(&woven(Part::Wood, rect)), whole);
        }
    }

    #[test]
    fn only_quests_worked_on_turn_their_cogwheel() {
        let cell = |metal, ticks| match cog(false, metal, [0.0, 0.0, 10.0, 10.0], ticks) {
            Draw::Sprite { src, .. } => src,
            other => panic!("{other:?}"),
        };
        for (metal, turns) in [
            (Metal::Blueprint, false),
            (Metal::Andesite, false),
            (Metal::Copper, true),
            (Metal::Brass, true),
        ] {
            assert_eq!(cell(metal, 0.0) != cell(metal, 7.0), turns, "{metal:?}");
        }
    }

    #[test]
    fn words_read_on_paper() {
        let light = |ink: u32| {
            [(16, 0.30), (8, 0.59), (0, 0.11)]
                .map(|(shift, part)| (ink >> shift & 0xFF) as f32 * part)
                .iter()
                .sum::<f32>()
        };
        // White, greys, and the colours of the states.
        for ink in [
            0xFF_FFFF, 0xA2_ACC4, 0x78_7888, 0xFF_C040, 0x8C_C4FF, 0x6C_E08A, 0xF0_904C,
        ] {
            assert!(
                light(on_paper(ink)) < 115.0,
                "{ink:06X} -> {:06X}",
                on_paper(ink)
            );
        }
    }
}
