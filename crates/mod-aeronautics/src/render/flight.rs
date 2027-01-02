//! Shared pilot instruments. Fit complete readings so a sign or a unit never falls off-screen.
mod trajectory;
use super::{draw_horizon, horizon_margin};
use crate::net::Part;
use crate::solid::Instruments;
use mod_api::DrawContext;

fn row(draw: &dyn DrawContext, available: f32, groups: &[&str]) -> String {
    let mut line = String::new();
    for &group in groups.iter().filter(|s| !s.is_empty()) {
        let len = line.len();
        if len != 0 {
            line.push_str("  ");
        }
        line.push_str(group);
        if draw.text_width(&line) > available {
            line.truncate(len);
        }
    }
    line
}

/// The whole rocket HUD uses these. Colour marks state, never decoration.
pub(crate) const TEXT: u32 = 0xff_f1f4f5;
pub(crate) const MUTED: u32 = 0xff_98a4ad;
pub(crate) const CALM: u32 = 0xff_74dfec;
pub(crate) const WARN: u32 = 0xff_f4a55a;
const GLASS: u32 = 0xd0_0f1419;
pub(crate) const EDGE: u32 = 0xff_3a4650;
pub(crate) const TRACK: u32 = 0xff_2a333b;

/// The same part has the same colour on every drawing of a rocket.
pub(crate) fn part_color(part: Part) -> u32 {
    match part {
        Part::Skin => 0xff_e4e7e6,
        Part::Frame => 0xff_5b6872,
        Part::Cabin => CALM,
        Part::Engine => WARN,
        Part::Tank => 0xff_c98a5e,
        Part::Cargo => 0xff_8fa37c,
    }
}

/// One flat dark card. Hairlines mark its edges on a bright or a black sky.
fn card(draw: &mut dyn DrawContext, [x, y, w, h]: [f32; 4]) {
    draw.fill([x, y + 1., w, h - 2.], GLASS);
    draw.fill([x + 1., y, w - 2., 1.], EDGE);
    draw.fill([x + 1., y + h - 1., w - 2., 1.], EDGE);
}

/// A thin circle out of short straight quads.
pub(crate) fn ring(
    quad: &mut dyn FnMut([[f32; 2]; 4], u32),
    [cx, cy]: [f32; 2],
    inner: f32,
    outer: f32,
    steps: u32,
    color: u32,
) {
    let at = |i: u32, r: f32| {
        let (s, c) = (i as f32 * std::f32::consts::TAU / steps as f32).sin_cos();
        [cx + r * c, cy + r * s]
    };
    for i in 0..steps {
        quad(
            [
                at(i, inner),
                at(i, outer),
                at(i + 1, outer),
                at(i + 1, inner),
            ],
            color,
        );
    }
}

/// One slow turn every sixteen seconds shows every side without drawing the eye.
fn turntable() -> f32 {
    static EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let seconds = EPOCH
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f32();
    (seconds / 16.).fract() * std::f32::consts::TAU
}

/// Project the current hull beside the director, updating after separation. One depth sample per
/// display cell bounds the cost even at the 2,048 block assembly limit.
pub(super) fn projection(
    draw: &mut dyn DrawContext,
    blocks: &[crate::net::RenderBlock],
    rocket: crate::net::RocketReadout,
    mobile: bool,
) {
    const GRID: usize = 36;
    let Some(layout) = crate::touch::rocket_layout(draw.size(), mobile, rocket) else {
        return;
    };
    let [x, y, _, h] = layout.rect;
    let size = if layout.compact { h } else { trajectory::CARD };
    if x < size + 6. || rocket.flight.is_none() || blocks.is_empty() {
        return;
    }
    let left = x - 3. - size;
    card(draw, [left, y, size, size]);
    let (cx, cy) = (left + size * 0.5, y + size * 0.5);
    let low = blocks.iter().map(|b| b.local[1]).min().unwrap();
    let high = blocks.iter().map(|b| b.local[1]).max().unwrap();
    let height = (high as f32 - low as f32 + 1.).max(1.);
    let (sin, cos) = turntable().sin_cos();
    // In orbit the silhouette leans with the hull. The crew sees the bank at a glance.
    let bank = rocket
        .flight
        .and_then(|f| f.orbit)
        .map_or(0., |o| o.bank as f32);
    let (lean, upright) = bank.sin_cos();
    let middle = low as f32 + height * 0.5;
    let scale = (size - 6.) / height.max(23.);
    let pitch = (size - 6.) / GRID as f32;
    let half = GRID as f32 * 0.5;
    let mut screen = [[(f32::NEG_INFINITY, 0u32); GRID]; GRID];
    for block in blocks {
        let [u, v, w] = block.local.map(|n| n as f32);
        let depth = w * cos - u * sin;
        let (across, above) = (u * cos + w * sin, v + 0.5 - middle);
        let (across, above) = (
            across * upright - above * lean,
            above * upright + across * lean,
        );
        let col = half + (across - 0.5) * scale / pitch;
        let row = half - (above + 0.5) * scale / pitch;
        if col < 0. || row < 0. {
            continue;
        }
        let color = match Part::of(&block.block_id) {
            // Shade the far side, so a round hull reads as round.
            Part::Skin if depth <= 1. => 0xff_a9b3b9,
            part => part_color(part),
        };
        // A block covers every display cell it touches, so the hull has no gaps.
        let reach = (scale / pitch).ceil().max(1.) as usize;
        for r in row as usize..(row as usize + reach).min(GRID) {
            for c in col as usize..(col as usize + reach).min(GRID) {
                if depth >= screen[r][c].0 {
                    screen[r][c] = (depth, color);
                }
            }
        }
    }
    // Merge equal neighbours into one rectangle per run.
    for (r, line) in screen.iter().enumerate() {
        let mut c = 0;
        while c < GRID {
            let color = line[c].1;
            let start = c;
            while c < GRID && line[c].1 == color {
                c += 1;
            }
            if color != 0 {
                draw.fill(
                    [
                        cx + (start as f32 - half) * pitch,
                        cy + (r as f32 - half) * pitch,
                        (c - start) as f32 * pitch,
                        pitch,
                    ],
                    color,
                );
            }
        }
    }
}

/// The sealed rocket cabin has no propeller drive or burner. Both rocket types
/// share one card, so a pilot reads the same places on each.
fn rocket_panel(
    draw: &mut dyn DrawContext,
    t: &aeronautics_physics::StepTelemetry,
    r: crate::net::RocketReadout,
    mobile: bool,
    braking: bool,
    tr: impl Fn(&str) -> String,
) {
    match r.flight {
        Some(flight) => trajectory::panel(draw, t, r, flight, mobile, tr),
        None => trajectory::capsule(draw, t, r, mobile, braking, tr),
    }
}

pub(super) fn panel(
    draw: &mut dyn DrawContext,
    s: &Instruments,
    mobile: bool,
    braking: bool,
    hold: i8,
    tr: impl Fn(&str) -> String,
) {
    let [width, height] = draw.size();
    if width < 64. || height < 40. {
        return;
    }
    if let Some(readout) = s.rocket {
        rocket_panel(draw, &s.telemetry, readout, mobile, braking, tr);
        return;
    }
    // The minimap uses the same size limit and is pinned to the top right while piloting.
    let map = crate::touch::FlightHud.map_limit(height);
    let gutter = if mobile && map >= 24. { map + 10. } else { 0. };
    let space = width - gutter;
    if space < 64. {
        return;
    }
    let available = space - 20.;
    let t = &s.telemetry;
    let mode = tr(if t.grounded { "ground" } else { "air" });
    let thrust = if braking {
        tr("brake")
    } else if hold != 0 {
        format!("{} {:+}%", tr("held"), i16::from(hold) * 25)
    } else {
        format!("{} {:+.0}%", tr("throttle"), t.throttle * 100.)
    };
    let speed = format!("{:.1} m/s", t.speed_mps);
    let alt = format!("{} {:.0} m", tr("alt"), t.altitude);
    // Advisory only. Vertical speed is the server's world Y velocity, not altitude above terrain.
    let sinking = !t.grounded && t.vertical_speed <= -6.;
    let vy = if t.vertical_speed.abs() < 0.05 {
        0.
    } else {
        t.vertical_speed
    };
    let rate = format!(
        "{} {vy:+.1} m/s",
        tr(if sinking { "sink" } else { "vertical" })
    );
    let lift = format!("{} {:.0}%", tr("lift"), t.lift_ratio * 100.);
    let heat = format!("{} {}/15", tr("burner"), s.heat);
    let stalled = s.drive.is_some_and(|r| r.stalled);
    let (motor, load) = match s.drive {
        Some(r) => (
            format!("{:+.0} RPM", r.rpm),
            format!("{:.0}/{:.0} SU", r.stress, r.capacity),
        ),
        None => (
            format!("{} {:+.0} RPM", tr("manual"), s.engine_rpm),
            String::new(),
        ),
    };
    let alert = if stalled {
        tr("stalled")
    } else {
        String::new()
    };
    // A stable row count keeps the horizon still as digits change. Leave the
    // Android control bank (starting at 28.2% of screen height) untouched.
    let three = space < 460. && (!mobile || height * 0.27 >= 45.);
    let mut lines = if three {
        vec![
            row(draw, available, &[&rate, &alt, &speed, &mode]),
            row(draw, available, &[&alert, &load, &motor]),
            row(draw, available, &[&thrust, &lift, &heat]),
        ]
    } else {
        vec![
            row(draw, available, &[&thrust, &rate, &alt, &speed, &mode]),
            row(draw, available, &[&alert, &load, &motor, &lift, &heat]),
        ]
    };
    let margin = horizon_margin(
        space,
        draw.text_width(&lines[0]),
        draw.text_width(&lines[1]),
    );
    if !mobile && height >= 165. {
        // Five pixels above, eleven inside the box and eight clear of the crosshair.
        let max_lines = ((height * 0.5 - 24.) / 11.) as usize;
        let mut line = String::new();
        for key in ["keys", "axes"] {
            for group in tr(key).split("  ").map(str::trim).filter(|s| !s.is_empty()) {
                if draw.text_width(group) > available {
                    continue;
                }
                if !line.is_empty() && draw.text_width(&format!("{line}  {group}")) > available {
                    lines.push(std::mem::take(&mut line));
                }
                if !line.is_empty() {
                    line.push_str("  ");
                }
                line.push_str(group);
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
        lines.truncate(max_lines.max(3));
    }
    let inset = |row| if row < 2 { margin } else { 0. };
    let widest = lines
        .iter()
        .enumerate()
        .map(|(i, line)| draw.text_width(line) + inset(i))
        .fold(0., f32::max);
    let w = (widest + 16.).clamp(24., space - 4.);
    let h = 11. * lines.len() as f32 + 11.;
    let x = ((width - w) * 0.5).min(space - w - 2.);
    let y = if mobile {
        (height * 0.27 - h).clamp(1., 24.)
    } else {
        5.
    };
    let warn = stalled || sinking;
    crate::ui::draw_box(
        draw,
        [x, y, w, h],
        0xD8_151C23,
        if warn { 0xFF_E55E48 } else { 0xFF_C9A257 },
    );
    if margin > 0. {
        draw_horizon(draw, [x + 18., y + 14.], t.pitch_deg, t.roll_deg);
    }
    for (i, line) in lines.iter().enumerate() {
        let color = match i {
            0 if sinking => 0xFF_FF876F,
            0 if braking && !three => 0xFF_FFA57F,
            0 => 0xFF_FFF0CB,
            1 if stalled => 0xFF_FF876F,
            1 => 0xFF_8BE3F9,
            2 if three && braking => 0xFF_FFA57F,
            2 if three => 0xFF_FFF0CB,
            _ => 0xFF_DFD7C4,
        };
        let tx = x + (w + inset(i) - draw.text_width(line)) * 0.5;
        draw.text(line, [tx, y + 5. + i as f32 * 11.], color, true);
    }
    let half = (w - 22.) / 2.;
    let bar_y = y + h - 5.;
    for (left, fraction, color, reverse) in [
        (
            x + 8.,
            t.lift_ratio.abs() as f32 / 1.5,
            if t.lift_ratio < 0. {
                0xFF_FF7567
            } else if t.lift_ratio >= 1. {
                0xFF_6BD17D
            } else {
                0xFF_D6A64A
            },
            t.lift_ratio < 0.,
        ),
        (x + half + 14., f32::from(s.heat) / 15., 0xFF_F78832, false),
    ] {
        draw.fill([left, bar_y, half, 2.], 0xFF_514B3E);
        let filled = half * fraction.clamp(0., 1.);
        let start = if reverse { left + half - filled } else { left };
        draw.fill([start, bar_y, filled, 2.], color);
    }
    // Neutral lift sits at 100% on the 0..150% scale.
    draw.fill([x + 8. + half / 1.5, bar_y - 1., 1., 4.], 0xFF_FFF0CB);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::DriveReading;
    use aeronautics_physics::StepTelemetry;

    #[derive(Default)]
    struct Hud {
        size: [f32; 2],
        text: Vec<(String, u32)>,
        boxes: Vec<([f32; 4], u32)>,
    }
    impl DrawContext for Hud {
        fn size(&self) -> [f32; 2] {
            self.size
        }
        fn text_width(&self, s: &str) -> f32 {
            s.chars().count() as f32 * 6.
        }
        fn text(&mut self, text: &str, [x, y]: [f32; 2], color: u32, _: bool) {
            assert!(x >= 0. && x + self.text_width(text) <= self.size[0]);
            assert!(y >= 0. && y + 8. <= self.size[1]);
            self.text.push((text.into(), color));
        }
        fn quad(&mut self, points: [[f32; 2]; 4], _: u32) {
            for [x, y] in points {
                assert!((0.0..=self.size[0]).contains(&x) && (0.0..=self.size[1]).contains(&y));
            }
        }
        fn fill(&mut self, rect: [f32; 4], color: u32) {
            self.boxes.push((rect, color));
        }
        fn push_clip(&mut self, _: [f32; 4]) -> Result<(), mod_api::GuiClipRefusal> {
            Err(mod_api::GuiClipRefusal::TooDeep)
        }
    }
    fn instruments() -> Instruments {
        Instruments {
            rocket: None,
            telemetry: StepTelemetry {
                vertical_speed: -6.,
                speed_mps: 19.,
                altitude: -61.,
                lift_ratio: -0.5,
                ..Default::default()
            },
            heat: 12,
            drive: Some(DriveReading {
                stalled: true,
                stress: 1024.,
                capacity: 512.,
                ..Default::default()
            }),
            engine_rpm: 0.,
        }
    }
    const LANG: [&str; 2] = [
        include_str!(
            "../../../../tachyon/content/tachyon_aeronautics/assets/tachyon_aeronautics/lang/en_us.json"
        ),
        include_str!(
            "../../../../tachyon/content/tachyon_aeronautics/assets/tachyon_aeronautics/lang/id_id.json"
        ),
    ];
    #[test]
    fn touch_missions_keep_localised_staging_and_navigation_cues_above_both_control_banks() {
        use crate::net::{FlightMode::*, FlightPanel, RocketReadout};
        use aeronautics_physics::rocket::orbit::Orbit as Path;
        // On target before the navigation has locked.
        let mut early = Path::new(false);
        while !early.aligned() {
            early.step(Default::default(), true);
            assert!(!early.unsafe_path());
        }
        early.age = 0;
        for data in LANG {
            let lang: serde_json::Value = serde_json::from_str(data).unwrap();
            let tr = |key: &str| {
                lang[format!("tachyon_aeronautics.pilot.{key}")]
                    .as_str()
                    .unwrap_or_else(|| panic!("untranslated {key}"))
                    .to_owned()
            };
            for size in [[280., 128.], [320., 180.], [400., 220.], [560., 280.]] {
                for (mode, cue) in [
                    (Separate, "mt_release_keys"),
                    (Interstage, "mt_interstage_keys"),
                    (Recovering, "mt_settle_keys"),
                    (Orbit, "mt_raise_keys"),
                    (Orbit, "mt_lock_keys"),
                    (Approach, "mt_approach_keys"),
                    (Landing, "mt_landing_keys"),
                ] {
                    let mut hud = Hud {
                        size,
                        ..Default::default()
                    };
                    let mut s = instruments();
                    s.rocket = Some(RocketReadout {
                        remaining: 20000,
                        capacity: 28000,
                        guided: true,
                        flight: Some(FlightPanel {
                            mode,
                            assist: false,
                            seconds: 0,
                            boosters: 2,
                            throttle: 62,
                            hover: 41,
                            rcs: 2,
                            landing_legs: 4,
                            manifolds: 1,
                            radiators: 2,
                            beacons: 1,
                            height: 28.,
                            offset: [0., 0.],
                            orbit: (mode == Orbit).then_some(if cue == "mt_lock_keys" {
                                early
                            } else {
                                Path::new(false)
                            }),
                        }),
                    });
                    panel(&mut hud, &s, true, false, 0, tr);
                    let [x, y, w, h] = hud.boxes[0].0;
                    if x >= 44. {
                        use aeronautics_physics::{BlockCell, Facing};
                        let hull = crate::net::render_blocks_from(&[
                            BlockCell::new(
                                [0, 0, 0],
                                mod_quantum_voyages::rocket::COCKPIT,
                                Facing::North,
                            ),
                            BlockCell::new(
                                [0, -41, 0],
                                mod_quantum_voyages::rocket::ENGINE,
                                Facing::Down,
                            ),
                        ]);
                        let start = hud.boxes.len();
                        projection(&mut hud, &hull, s.rocket.unwrap(), true);
                        let projected = &hud.boxes[start..];
                        assert!(!projected.is_empty());
                        assert!(projected.iter().all(|([left, top, width, height], _)| *left
                            >= 0.
                            && left + width < x
                            && *top >= 0.
                            // The first box is the card's face, inside its hairlines.
                            && top + height <= y + h + 1.));
                    }
                    assert!(x + w < size[0] - crate::touch::FlightHud.map_limit(size[1]) - 8.);
                    assert!(y + h < size[1] * 0.282, "{mode:?} {size:?}");
                    assert!(
                        hud.text.iter().any(|(line, _)| line.contains(&tr(cue))),
                        "{mode:?} {size:?} {:?}",
                        hud.text
                    );
                    assert!(hud.text[0].0.contains(&tr(mode.label())));
                    if mode == Orbit {
                        for apsis in ["Ap", "Pe"] {
                            // A label of its own, or a word in the one-line layout.
                            let mut words = hud.text.iter().flat_map(|(s, _)| s.split("  "));
                            assert!(words.any(|s| s.split(' ').next() == Some(apsis)));
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn rocket_cabin_has_a_bounded_fuel_strip_and_only_rocket_instruments() {
        for data in LANG {
            let lang: serde_json::Value = serde_json::from_str(data).unwrap();
            let tr = |key: &str| {
                lang[format!("tachyon_aeronautics.pilot.{key}")]
                    .as_str()
                    .unwrap()
                    .to_owned()
            };
            for (size, mobile) in [
                ([480., 270.], false),
                ([320., 180.], true),
                ([280., 150.], true),
            ] {
                for guided in [true, false] {
                    let mut hud = Hud {
                        size,
                        ..Default::default()
                    };
                    let mut s = instruments();
                    s.rocket = Some(crate::net::RocketReadout {
                        flight: None,
                        remaining: 4000,
                        capacity: 8000,
                        guided,
                    });
                    panel(&mut hud, &s, mobile, false, 0, tr);
                    let [x, y, w, h] = hud.boxes[0].0;
                    if mobile {
                        assert!(x + w <= size[0] - crate::touch::FlightHud.map_limit(size[1]) - 8.);
                        assert!(y + h < size[1] * 0.282);
                    }
                    let shows = |what: &str| hud.text.iter().any(|(s, _)| s.contains(what));
                    assert!(shows("4000 QE") && shows("-6.0 m/s"));
                    assert!(shows(&tr(if guided { "guided" } else { "manual" })));
                    assert!(
                        hud.text
                            .iter()
                            .all(|(s, _)| !s.contains("RPM") && !s.contains("SU"))
                    );
                    // Only the roomy desktop card adds the landing key.
                    assert_eq!(hud.text.iter().any(|(s, _)| s == "X"), !mobile && !guided);
                    assert!(
                        hud.boxes
                            .iter()
                            .any(|(r, c)| *c == 0xFF_F4A55A && r[2] == (w - 14.) * 0.5)
                    );
                }
            }
        }
    }
    #[test]
    fn flight_instruments_keep_both_warnings_and_held_thrust_clear_of_the_map_and_pad() {
        for data in LANG {
            let lang: serde_json::Value = serde_json::from_str(data).unwrap();
            let tr = |key: &str| {
                lang[format!("tachyon_aeronautics.pilot.{key}")]
                    .as_str()
                    .unwrap()
                    .to_owned()
            };
            for size in [[320., 180.], [400., 300.], [600., 270.], [280., 150.]] {
                let mut hud = Hud {
                    size,
                    ..Default::default()
                };
                panel(&mut hud, &instruments(), true, false, -2, tr);
                let [x, y, w, h] = hud.boxes[0].0;
                assert!(y + h < size[1] * 0.282);
                assert!(x + w < size[0] - crate::touch::FlightHud.map_limit(size[1]) - 8.);
                for key in ["sink", "stalled", "held"] {
                    assert!(
                        hud.text.iter().any(|(s, _)| s.contains(&tr(key))),
                        "{key} {:?}",
                        hud.text
                    );
                }
                assert!(hud.text[0].0.contains("-6.0 m/s"));
                assert_eq!(hud.text[0].1, 0xFF_FF876F);
                assert_eq!(hud.text[1].1, 0xFF_FF876F);
                assert!(
                    hud.boxes
                        .iter()
                        .any(|(r, c)| *c == 0xFF_FF7567 && r[2] > 0.)
                );
                assert!(hud.text.iter().any(|(s, _)| s.contains("-50%")));
            }
        }
    }
    #[test]
    fn desktop_keeps_braking_landing_and_exit_hints_above_the_crosshair() {
        for data in LANG {
            let lang: serde_json::Value = serde_json::from_str(data).unwrap();
            let tr = |key: &str| {
                lang[format!("tachyon_aeronautics.pilot.{key}")]
                    .as_str()
                    .unwrap()
                    .to_owned()
            };
            for height in [165., 180., 240.] {
                let mut hud = Hud {
                    size: [320., height],
                    ..Default::default()
                };
                panel(&mut hud, &instruments(), false, false, 2, tr);
                let [_, y, _, h] = hud.boxes[0].0;
                assert!(y + h <= height * 0.5 - 8.);
                for key in ["keys", "axes"] {
                    if key == "axes" && height < 180. {
                        continue;
                    }
                    for hint in tr(key).split("  ") {
                        assert!(
                            hud.text.iter().any(|(s, _)| s.contains(hint)),
                            "{hint} {:?}",
                            hud.text
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn grounded_or_nearly_level_flight_never_warns_of_descent_or_shows_negative_zero() {
        for (grounded, vy) in [(true, -8.), (false, -0.01), (false, -5.9)] {
            let mut hud = Hud {
                size: [640., 360.],
                ..Default::default()
            };
            let mut s = instruments();
            s.telemetry.grounded = grounded;
            s.telemetry.vertical_speed = vy;
            s.drive = None;
            panel(&mut hud, &s, false, true, 0, str::to_owned);
            let status = &hud.text[0].0;
            assert!(status.contains("brake") && status.contains("vertical"));
            assert!(!status.contains("sink") && !status.contains("-0.0"));
            assert!(hud.text[1].0.contains("manual"));
        }
    }
    #[test]
    fn help_wraps_localized_instructions_and_unspaced_words_inside_small_screens() {
        let mut hud = Hud {
            size: [180., 180.],
            ..Default::default()
        };
        let detail = "Jongkok + gunakan untuk membatalkan";
        super::super::help_panel(&mut hud, "測".repeat(29).as_str(), detail, 0xFF_FFFFFF, 5.);
        assert_eq!(hud.text.len(), 4);
        assert!(hud.boxes[0].0[2] <= 176.);
        assert_eq!(hud.text.last().unwrap().0, "membatalkan");
    }
}
