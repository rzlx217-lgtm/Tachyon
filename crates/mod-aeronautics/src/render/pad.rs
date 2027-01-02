//! Touch flight controls. The finger targets live in `touch`. This only paints
//! them: dark glass for ordinary keys, a solid face for the next big step and
//! warm ink for the two that end a flight.
use std::f32::consts::{FRAC_PI_2, PI};

use super::{CALM, EDGE, MUTED, TEXT, WARN};
use crate::touch::Button;
use mod_api::DrawContext;

const GLASS: u32 = 0xc8_0f1419;
const INK: u32 = 0xff_12171c;
type Rect = [f32; 4];

/// A filled rounded rectangle. At half its height it becomes a capsule.
fn plate(draw: &mut dyn DrawContext, [x, y, w, h]: Rect, r: f32, color: u32) {
    let r = r.min(w * 0.5).min(h * 0.5);
    draw.fill([x + r, y, w - 2. * r, h], color);
    if h > 2. * r {
        draw.fill([x, y + r, r, h - 2. * r], color);
        draw.fill([x + w - r, y + r, r, h - 2. * r], color);
    }
    for (cx, cy, from) in corners([x, y, w, h], r) {
        let at = |a: f32| [cx + r * a.cos(), cy + r * a.sin()];
        let step = FRAC_PI_2 / 3.;
        for i in 0..3 {
            let a = from + step * i as f32;
            draw.quad([[cx, cy], at(a), at(a + step * 0.5), at(a + step)], color);
        }
    }
}

/// One pixel around the same shape, so the glass inside stays see-through.
fn outline(draw: &mut dyn DrawContext, [x, y, w, h]: Rect, r: f32, color: u32) {
    let r = r.min(w * 0.5).min(h * 0.5);
    for side in [
        [x + r, y, w - 2. * r, 1.],
        [x + r, y + h - 1., w - 2. * r, 1.],
        [x, y + r, 1., h - 2. * r],
        [x + w - 1., y + r, 1., h - 2. * r],
    ] {
        if side[2] > 0. && side[3] > 0. {
            draw.fill(side, color);
        }
    }
    for (cx, cy, from) in corners([x, y, w, h], r) {
        let at = |a: f32, r: f32| [cx + r * a.cos(), cy + r * a.sin()];
        let step = FRAC_PI_2 / 5.;
        for i in 0..5 {
            let (a, b) = (from + step * i as f32, from + step * (i + 1) as f32);
            draw.quad([at(a, r - 1.), at(a, r), at(b, r), at(b, r - 1.)], color);
        }
    }
}

/// Corner centres with the angle where each quarter turn begins.
fn corners([x, y, w, h]: Rect, r: f32) -> [(f32, f32, f32); 4] {
    [
        (x + w - r, y + h - r, 0.),
        (x + r, y + h - r, FRAC_PI_2),
        (x + r, y + r, PI),
        (x + w - r, y + r, PI + FRAC_PI_2),
    ]
}

fn centred(draw: &mut dyn DrawContext, text: &str, [x, y]: [f32; 2], ink: u32) {
    let left = x - draw.text_width(text) * 0.5;
    draw.text(text, [left, y - 4.], ink, false);
}

/// What a key means decides how it looks. Nothing else does.
fn key(draw: &mut dyn DrawContext, label: &str, text: &str, rect: Rect, r: f32, pressed: bool) {
    let [x, y, w, h] = rect;
    let next = matches!(label, "ignition" | "drop" | "jump" | "enter");
    let ends = matches!(label, "abort" | "brake" | "exit");
    let ink = if pressed || next {
        plate(draw, rect, r, if pressed { TEXT } else { CALM });
        INK
    } else {
        plate(draw, rect, r, GLASS);
        outline(draw, rect, r, EDGE);
        if ends { WARN } else { TEXT }
    };
    centred(draw, text, [x + w * 0.5, y + h * 0.5], ink);
}

fn joystick(
    draw: &mut dyn DrawContext,
    [x, y, w, h]: Rect,
    [dx, dy]: [f32; 2],
    names: Option<[String; 4]>,
    pressed: bool,
) {
    let (cx, cy) = (x + w * 0.5, y + h * 0.5);
    let r = w.min(h) * 0.5;
    let base = [cx - r, cy - r, 2. * r, 2. * r];
    plate(draw, base, r, GLASS);
    outline(draw, base, r, EDGE);
    match names {
        Some([up, down, left, right]) => {
            centred(draw, &up, [cx, cy - r + 9.], MUTED);
            centred(draw, &down, [cx, cy + r - 9.], MUTED);
            let reach = |draw: &dyn DrawContext, s: &str| r - 5. - draw.text_width(s) * 0.5;
            let (l, t) = (reach(draw, &left), reach(draw, &right));
            centred(draw, &left, [cx - l, cy], MUTED);
            centred(draw, &right, [cx + t, cy], MUTED);
        }
        None => {
            // Four arrowheads point where the hull will lean.
            for (ux, uy) in [(0., -1.), (0., 1.), (-1., 0.), (1., 0.)] {
                let tip = [cx + ux * (r - 4.), cy + uy * (r - 4.)];
                let back = [cx + ux * (r - 7.), cy + uy * (r - 7.)];
                let (sx, sy) = (uy * 3., ux * 3.);
                draw.quad(
                    [
                        tip,
                        [back[0] + sx, back[1] + sy],
                        back,
                        [back[0] - sx, back[1] - sy],
                    ],
                    MUTED,
                );
            }
        }
    }
    let knob = r * 0.34;
    let travel = r - knob - 2.;
    let at = [cx - dx * travel - knob, cy - dy * travel - knob];
    plate(
        draw,
        [at[0], at[1], 2. * knob, 2. * knob],
        knob,
        if pressed { CALM } else { TEXT },
    );
}

pub(super) fn draw(
    draw: &mut dyn DrawContext,
    buttons: &[(Button, bool)],
    stick: Option<[f32; 2]>,
    tr: &dyn Fn(&str) -> String,
) {
    let [width, height] = draw.size();
    let face = |b: &Button| {
        let [x, y, w, h] = b.rect;
        [
            width * x + 1.,
            height * y + 1.,
            width * w - 2.,
            height * h - 2.,
        ]
    };
    for &(button, pressed) in buttons {
        let rect @ [x, y, w, h] = face(&button);
        let Some(lean) = stick else {
            // The airship's keypad is dense. Small corners keep the faces large.
            key(draw, button.label, &tr(button.label), rect, 3., pressed);
            continue;
        };
        match button.label {
            "forward" => joystick(draw, rect, lean, None, pressed),
            "pro" => {
                let names = ["pro", "retro", "normal", "anti"].map(tr);
                joystick(draw, rect, lean, Some(names), pressed);
            }
            "more" | "less" | "out" | "in" => {
                let upper = matches!(button.label, "more" | "out");
                if upper {
                    // Both halves share one body, like a lever that springs back.
                    let body = [x, y, w, 2. * h + 2.];
                    plate(draw, body, h * 0.5, GLASS);
                    outline(draw, body, h * 0.5, EDGE);
                    draw.fill([x + w * 0.25, y + h + 0.5, w * 0.5, 1.], EDGE);
                }
                if pressed {
                    // Inset by three on every side, so its corners follow the body's.
                    plate(draw, [x + 3., y + 3., w - 6., h - 6.], h * 0.5 - 3., TEXT);
                }
                let ink = if pressed { INK } else { TEXT };
                centred(
                    draw,
                    &tr(button.label),
                    [x + w * 0.5, y + h * 0.5 + if upper { 2. } else { -2. }],
                    ink,
                );
            }
            label => key(draw, label, &tr(label), rect, h * 0.5, pressed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Glass {
        size: [f32; 2],
        text: Vec<(String, [f32; 2], f32, u32)>,
    }
    impl DrawContext for Glass {
        fn size(&self) -> [f32; 2] {
            self.size
        }
        fn text_width(&self, s: &str) -> f32 {
            s.chars().count() as f32 * 6.
        }
        fn text(&mut self, text: &str, at: [f32; 2], color: u32, _: bool) {
            let w = self.text_width(text);
            self.text.push((text.into(), at, w, color));
        }
        fn fill(&mut self, [x, y, w, h]: Rect, _: u32) {
            assert!(x >= 0. && y >= 0. && w >= 0. && h >= 0.);
            assert!(x + w <= self.size[0] + 0.01 && y + h <= self.size[1] + 0.01);
        }
        fn quad(&mut self, points: [[f32; 2]; 4], _: u32) {
            for [x, y] in points {
                assert!((-0.01..=self.size[0] + 0.01).contains(&x));
                assert!((-0.01..=self.size[1] + 0.01).contains(&y));
            }
        }
    }

    #[test]
    fn every_deck_keeps_its_labels_inside_the_finger_targets_in_both_languages() {
        for data in [
            include_str!(
                "../../../../tachyon/content/tachyon_aeronautics/assets/tachyon_aeronautics/lang/en_us.json"
            ),
            include_str!(
                "../../../../tachyon/content/tachyon_aeronautics/assets/tachyon_aeronautics/lang/id_id.json"
            ),
        ] {
            let lang: serde_json::Value = serde_json::from_str(data).unwrap();
            let tr = |key: &str| {
                lang[format!("tachyon_aeronautics.pilot.{key}")]
                    .as_str()
                    .unwrap_or_else(|| panic!("untranslated {key}"))
                    .to_owned()
            };
            for size in [[360., 160.], [400., 200.], [640., 360.]] {
                for (deck, crew) in crate::touch::decks() {
                    for down in [false, true] {
                        let buttons: Vec<_> = deck.iter().map(|b| (*b, down)).collect();
                        let mut glass = Glass {
                            size,
                            text: Vec::new(),
                        };
                        let lean = crew.then_some([0.7, -0.7]);
                        draw(&mut glass, &buttons, lean, &tr);
                        for button in deck.iter().filter(|b| b.label != "forward") {
                            let [x, y, w, h] = button.rect;
                            let want = tr(button.label);
                            let (_, at, wide, _) = glass
                                .text
                                .iter()
                                .find(|(text, ..)| *text == want)
                                .unwrap_or_else(|| panic!("{want} missing"));
                            assert!(at[0] >= x * size[0], "{want} {size:?}");
                            assert!(at[0] + wide <= (x + w) * size[0], "{want} {size:?}");
                            assert!(at[1] >= y * size[1]);
                            assert!(at[1] + 8. <= (y + h) * size[1]);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_key_shows_its_role_and_its_press_by_ink() {
        let (deck, _) = crate::touch::decks()[1];
        let ink = |label: &str, down: bool| {
            let button = *deck.iter().find(|b| b.label == label).unwrap();
            let mut glass = Glass {
                size: [400., 200.],
                text: Vec::new(),
            };
            draw(&mut glass, &[(button, down)], Some([0.; 2]), &str::to_owned);
            glass.text[0].3
        };
        assert_eq!(ink("aid", false), TEXT);
        assert_eq!(ink("abort", false), WARN);
        assert_eq!(ink("ignition", false), INK);
        assert!(["aid", "abort", "more"].iter().all(|k| ink(k, true) == INK));
    }
}
