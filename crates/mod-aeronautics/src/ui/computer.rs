//! The flight computer's screen: the hull on the left, what it can do on the
//! right, and the one thing to fix next along the bottom.
use mod_api::DrawContext;

use super::in_rect;
use crate::net::{Part, Rating, Survey};
use crate::render::{CALM, EDGE, MUTED, TEXT, TRACK, WARN, part_color};

const PAPER: u32 = 0xf2_0f1419;
const WELL: u32 = 0xff_151c22;
const PARTS: [&str; 7] = [
    "cockpit", "engine", "chamber", "tank", "hatch", "seat", "booster",
];
/// The first four have no replacement. A rocket cannot pass without them.
const REQUIRED: usize = 4;
type Rect = [f32; 4];
type Tr<'a> = &'a dyn Fn(&str) -> String;

#[derive(Clone, Debug)]
pub(super) struct Computer {
    survey: Survey,
}

struct Layout {
    panel: Rect,
    chart: Rect,
    close: Rect,
    /// Left edge, top and width of the readings.
    body: [f32; 3],
    foot: f32,
}

impl Layout {
    fn new([width, height]: [f32; 2]) -> Self {
        let w = (width - 12.).clamp(200., 330.);
        let h = (height - 8.).clamp(150., 208.);
        let (x, y) = (((width - w) * 0.5).floor(), ((height - h) * 0.5).floor());
        let chart_w = (w * 0.29).clamp(56., 96.).floor();
        let foot = y + h - 31.;
        Self {
            panel: [x, y, w, h],
            chart: [x + 8., y + 24., chart_w, foot - y - 30.],
            close: [x + w - 20., y + 5., 14., 13.],
            body: [x + chart_w + 18., y + 25., w - chart_w - 26.],
            foot,
        }
    }
}

/// "12000" reads faster as "12.000".
fn grouped(n: i32) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::from(if n < 0 { "-" } else { "" });
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// Put the arguments into a translated template.
fn filled(template: &str, args: &[String]) -> String {
    let mut args = args.iter();
    let mut out = String::new();
    let mut parts = template.split("%s").peekable();
    while let Some(part) = parts.next() {
        out.push_str(part);
        if parts.peek().is_some() {
            out.push_str(args.next().map_or("", String::as_str));
        }
    }
    out.replace("%%", "%")
}

fn wrapped(draw: &dyn DrawContext, text: &str, width: f32, rows: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let last = lines.len() - 1;
        let next = if lines[last].is_empty() {
            word.to_owned()
        } else {
            format!("{} {word}", lines[last])
        };
        if draw.text_width(&next) <= width {
            lines[last] = next;
        } else if lines.len() < rows {
            lines.push(word.to_owned());
        } else {
            lines[last] = super::fit_label(draw, &next, width);
            break;
        }
    }
    lines
}

fn right(draw: &mut dyn DrawContext, text: &str, edge: f32, y: f32, ink: u32) {
    let x = edge - draw.text_width(text);
    draw.text(text, [x, y], ink, false);
}

/// A labelled bar. `marks` are fractions of the full width.
fn gauge(
    draw: &mut dyn DrawContext,
    [x, y, w]: [f32; 3],
    [label, value]: [&str; 2],
    fill: f32,
    marks: &[f32],
    good: bool,
) {
    let ink = if good { CALM } else { WARN };
    draw.text(label, [x, y], MUTED, false);
    right(draw, value, x + w, y, if good { TEXT } else { WARN });
    draw.fill([x, y + 10., w, 3.], TRACK);
    draw.fill([x, y + 10., w * fill.clamp(0., 1.), 3.], ink);
    for mark in marks.iter().filter(|m| (0. ..=1.).contains(*m)) {
        draw.fill([x + (w - 1.) * mark, y + 9., 1., 5.], TEXT);
    }
}

impl Computer {
    pub(super) fn new(survey: Survey) -> Self {
        Self { survey }
    }

    pub(super) fn in_dimension(&self, dimension: &str) -> bool {
        self.survey.dimension == dimension
    }

    /// True when the click requests closing the screen.
    pub(super) fn click(&self, size: [f32; 2], mouse: [f32; 2]) -> bool {
        let layout = Layout::new(size);
        in_rect(mouse, layout.close) || !in_rect(mouse, layout.panel)
    }

    pub(super) fn render(&self, tr: Tr<'_>, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
        let layout = Layout::new(draw.size());
        let [x, y, w, h] = layout.panel;
        let s = &self.survey;
        draw.fill([x, y + 1., w, h - 2.], PAPER);
        draw.fill([x + 1., y, w - 2., 1.], EDGE);
        draw.fill([x + 1., y + h - 1., w - 2., 1.], EDGE);
        // A sound hull with empty tanks is not ready. It needs fuel, not repairs.
        let fuelled = s.rating.is_some_and(|r| {
            r.fuel[0] >= r.fare && r.lower.is_none_or(|[have, _, due]| have >= due)
        });
        let (state, accent) = match (&s.notice, fuelled) {
            (Some(_), _) => ("adjust", WARN),
            (None, false) => ("refuel", WARN),
            (None, true) => ("ready", CALM),
        };
        draw.text(&tr("title"), [x + 9., y + 8.], TEXT, false);
        let [cx, cy, cw, _] = layout.close;
        let ink = if in_rect(mouse, layout.close) {
            TEXT
        } else {
            MUTED
        };
        draw.text("x", [cx + cw * 0.5 - 2.5, cy + 2.], ink, false);
        let verdict = tr(state);
        let edge = cx - 5.;
        let tag = draw.text_width(&verdict) + 8.;
        if edge - tag > x + 15. + draw.text_width(&tr("title")) {
            draw.fill([edge - tag, y + 5., tag, 13.], accent);
            draw.text(&verdict, [edge - tag + 4., y + 8.], 0xff_12171c, false);
        }
        self.hull(draw, layout.chart);
        match &s.rating {
            Some(rating) => self.flight(tr, draw, layout.body, layout.foot, rating),
            None => self.checklist(tr, draw, layout.body),
        }
        // The footer always says what to do next.
        draw.fill([x + 8., layout.foot - 3., w - 16., 1.], EDGE);
        let text = match &s.notice {
            Some(n) => filled(&tr(&n.key), &n.args),
            None => tr("next"),
        };
        draw.fill([x + 8., layout.foot + 3., 2., 18.], accent);
        for (i, line) in wrapped(draw, &text, w - 32., 2).iter().enumerate() {
            let at = [x + 15., layout.foot + 3. + 10. * i as f32];
            draw.text(line, at, TEXT, false);
        }
    }

    /// The hull from the front, as the builder stands before the computer.
    fn hull(&self, draw: &mut dyn DrawContext, [x, y, w, h]: Rect) {
        draw.fill([x, y, w, h], WELL);
        let mut front = std::collections::BTreeMap::<(i16, i16), (i16, Part)>::new();
        let (mut low, mut high) = ([i16::MAX; 2], [i16::MIN; 2]);
        for ([bx, by, bz], part) in self.survey.blocks() {
            let cell = front.entry((bx, by)).or_insert((bz, part));
            // Engines and tanks show through the skin. They are what matters here.
            let rank = |p| !matches!(p, Part::Skin | Part::Frame);
            if (rank(part), bz) > (rank(cell.1), cell.0) {
                *cell = (bz, part);
            }
            for (axis, n) in [bx, by].into_iter().enumerate() {
                low[axis] = low[axis].min(n);
                high[axis] = high[axis].max(n);
            }
        }
        if front.is_empty() {
            return;
        }
        let span = [0, 1].map(|i| f32::from(high[i] - low[i]) + 1.);
        let caption = 11.;
        let scale = ((w - 10.) / span[0])
            .min((h - caption - 10.) / span[1])
            .min(12.);
        let left = x + (w - span[0] * scale) * 0.5;
        let top = y + (h - caption - span[1] * scale) * 0.5;
        // Leave a seam between blocks only where it stays visible.
        let seam = if scale >= 5. { 1. } else { 0. };
        for (&(bx, by), &(_, part)) in &front {
            draw.fill(
                [
                    left + f32::from(bx - low[0]) * scale,
                    top + f32::from(high[1] - by) * scale,
                    scale - seam,
                    scale - seam,
                ],
                part_color(part),
            );
        }
        let [sx, sy, sz] = self.survey.size;
        let size = format!("{sx}×{sy}×{sz}");
        let at = x + (w - draw.text_width(&size)) * 0.5;
        draw.text(&size, [at, y + h - 10.], MUTED, false);
    }

    fn flight(
        &self,
        tr: Tr<'_>,
        draw: &mut dyn DrawContext,
        [x, y, w]: [f32; 3],
        foot: f32,
        r: &Rating,
    ) {
        let mut at = y;
        let [lift, need] = r.lift;
        gauge(
            draw,
            [x, at, w],
            [&tr("lift"), &format!("{lift}%")],
            lift as f32 / 400.,
            &[need as f32 / 400.],
            lift >= need,
        );
        at += 19.;
        gauge(
            draw,
            [x, at, w],
            [&tr("balance"), &format!("{:.1} cm", r.margin as f32 / 10.)],
            r.margin as f32 / 1400.,
            &[],
            r.margin > 0,
        );
        at += 19.;
        if let Some([stored, room, due]) = r.lower {
            let room_f = room.max(1) as f32;
            gauge(
                draw,
                [x, at, w],
                [
                    &tr("lower"),
                    &format!("{} / {} QE", grouped(stored), grouped(room)),
                ],
                stored as f32 / room_f,
                &[due as f32 / room_f],
                stored >= due,
            );
            at += 19.;
        }
        let [stored, room] = r.fuel;
        let room_f = room.max(1) as f32;
        gauge(
            draw,
            [x, at, w],
            [
                &tr(if r.lower.is_some() { "upper" } else { "energy" }),
                &format!("{} / {} QE", grouped(stored), grouped(room)),
            ],
            stored as f32 / room_f,
            &[r.fare as f32 / room_f, 2. * r.fare as f32 / room_f],
            stored >= r.fare,
        );
        at += 20.;
        // A shortage in either stage grounds the trip, so name the missing charge.
        let lower_gap = r.lower.map_or(0, |[have, _, due]| (due - have).max(0));
        for (key, fare) in [("moon", r.fare), ("belt", 2 * r.fare)] {
            if at + 9. > foot - 5. {
                return;
            }
            let gap = (fare - stored).max(0) + lower_gap;
            let (text, ink) = if gap == 0 {
                (tr("enough"), CALM)
            } else {
                (filled(&tr("short"), &[grouped(gap)]), WARN)
            };
            draw.fill([x, at + 2., 3., 3.], ink);
            draw.text(&tr(key), [x + 7., at], TEXT, false);
            right(draw, &text, x + w, at, ink);
            at += 11.;
        }
        if at + 9. <= foot - 5. {
            let mass = format!("{} kg", grouped(self.survey.mass));
            draw.text(&tr("mass"), [x, at], MUTED, false);
            right(draw, &mass, x + w, at, TEXT);
        }
    }

    /// Before the structure is complete, show which parts are still missing.
    fn checklist(&self, tr: Tr<'_>, draw: &mut dyn DrawContext, [x, y, w]: [f32; 3]) {
        for (i, (key, &count)) in PARTS.iter().zip(&self.survey.parts).enumerate() {
            let at = y + 12. * i as f32;
            let ink = match count {
                0 if i < REQUIRED => WARN,
                0 => MUTED,
                _ => CALM,
            };
            draw.fill([x, at + 2., 3., 3.], ink);
            let name = if i < REQUIRED || count > 0 {
                TEXT
            } else {
                MUTED
            };
            draw.text(&tr(key), [x + 7., at], name, false);
            right(draw, &count.to_string(), x + w, at, ink);
        }
        let at = y + 12. * PARTS.len() as f32 + 3.;
        let mass = format!("{} kg", grouped(self.survey.mass));
        draw.text(&tr("mass"), [x, at], MUTED, false);
        right(draw, &mass, x + w, at, TEXT);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::net::Notice;

    pub(crate) struct Page {
        pub size: [f32; 2],
        pub text: Vec<(String, [f32; 2], u32)>,
    }
    impl DrawContext for Page {
        fn size(&self) -> [f32; 2] {
            self.size
        }
        fn text_width(&self, s: &str) -> f32 {
            s.chars().count() as f32 * 6.
        }
        fn text(&mut self, text: &str, at: [f32; 2], color: u32, _: bool) {
            let end = at[0] + self.text_width(text);
            assert!(at[0] >= 0. && end <= self.size[0], "{text} {at:?}");
            assert!(at[1] >= 0. && at[1] + 8. <= self.size[1], "{text} {at:?}");
            self.text.push((text.into(), at, color));
        }
        fn fill(&mut self, [x, y, w, h]: [f32; 4], _: u32) {
            assert!(x >= 0. && y >= 0. && w >= 0. && h >= 0.);
            assert!(x + w <= self.size[0] + 0.01 && y + h <= self.size[1] + 0.01);
        }
    }

    pub(crate) fn survey(rating: bool, notice: Option<(&str, &[&str])>) -> Survey {
        let mut s = Survey::new("minecraft:overworld");
        for y in 0..42i16 {
            for x in -2..=2i16 {
                let part = match y {
                    0 => 3,
                    3..=9 if x == 0 => 4,
                    30..=33 => 2,
                    _ => 0,
                };
                s.hull.push([x, y - 2, 0, part]);
            }
        }
        s.parts = [1, 7, 7, 7, 2, 0, 2];
        s.mass = 23773;
        s.size = [15, 42, 7];
        s.rating = rating.then_some(Rating {
            lift: [288, 210],
            margin: 1061,
            fuel: [8000, 16000],
            lower: Some([12000, 12000, 12000]),
            fare: 8000,
        });
        s.notice = notice.map(|(key, args)| Notice {
            key: key.into(),
            args: args.iter().map(|a| (*a).into()).collect(),
        });
        s
    }

    pub(crate) fn translator(own: &str, quantum: &str) -> impl Fn(&str) -> String {
        let own: serde_json::Value = serde_json::from_str(own).unwrap();
        let quantum: serde_json::Value = serde_json::from_str(quantum).unwrap();
        move |key: &str| {
            let line = if key.contains('.') {
                &quantum[key]
            } else {
                &own[format!("tachyon_aeronautics.computer.{key}")]
            };
            line.as_str()
                .unwrap_or_else(|| panic!("untranslated {key}"))
                .to_owned()
        }
    }

    macro_rules! lang {
        ($name:literal) => {
            (
                include_str!(concat!(
                    "../../../../tachyon/content/tachyon_aeronautics/assets/tachyon_aeronautics/lang/",
                    $name
                )),
                include_str!(concat!(
                    "../../../../tachyon/content/_create_addons/create_quantum/assets/create_quantum/lang/",
                    $name
                )),
            )
        };
    }
    pub(crate) const LANG: [(&str, &str); 2] = [lang!("en_us.json"), lang!("id_id.json")];

    #[test]
    fn every_state_fits_a_small_phone_and_a_wide_screen_in_both_languages() {
        for (own, quantum) in LANG {
            let tr = translator(own, quantum);
            for size in [[280., 158.], [320., 180.], [480., 270.], [854., 480.]] {
                for (rating, notice) in [
                    (true, None),
                    (
                        true,
                        Some(("create_quantum.rocket.pad_at", &["12", "64", "-204"][..])),
                    ),
                    (false, Some(("create_quantum.rocket.clamps", &[][..]))),
                ] {
                    let ui = Computer::new(survey(rating, notice));
                    let mut page = Page {
                        size,
                        text: Vec::new(),
                    };
                    ui.render(&tr, &mut page, [0.; 2]);
                    let shows = |what: &str| page.text.iter().any(|(s, ..)| s.contains(what));
                    assert!(shows(&tr("title")));
                    assert!(shows("15×42×7"));
                    if rating {
                        assert!(shows("288%") && shows("12.000 / 12.000 QE"));
                    } else {
                        assert!(shows(&tr("chamber")) && !shows("%"));
                    }
                    if let Some((_, args)) = notice {
                        assert!(args.iter().all(|a| shows(a)), "{:?}", page.text);
                        assert!(!shows("%s"));
                    }
                }
            }
        }
    }

    #[test]
    fn a_shortage_in_the_lower_stage_grounds_both_routes() {
        let (own, quantum) = LANG[1];
        let tr = translator(own, quantum);
        let mut s = survey(true, None);
        let gaps = |s: &Survey| {
            let mut page = Page {
                size: [480., 270.],
                text: Vec::new(),
            };
            Computer::new(s.clone()).render(&tr, &mut page, [0.; 2]);
            [
                tr("enough"),
                filled(&tr("short"), &["8.000".into()]),
                tr("refuel"),
            ]
            .map(|line| page.text.iter().filter(|(s, ..)| *s == line).count())
        };
        // Enough for the Moon and 8.000 QE short of the belt.
        assert_eq!(gaps(&s), [1, 1, 0]);
        s.rating.as_mut().unwrap().lower = Some([4000, 12000, 12000]);
        // Now the lunar trip lacks the same 8.000 QE, and the title says so.
        assert_eq!(gaps(&s), [0, 1, 1]);
    }

    #[test]
    fn numbers_and_templates_read_naturally() {
        assert_eq!(
            [0, 999, 1000, 23773, -4000].map(grouped),
            ["0", "999", "1.000", "23.773", "-4.000"]
        );
        let args = ["3".into(), "-64".into()];
        assert_eq!(filled("X %s Y %s, 100%%", &args), "X 3 Y -64, 100%");
        assert_eq!(filled("X %s Y %s Z %s", &args), "X 3 Y -64 Z ");
    }
}
