//! Shared pilot instruments. Fit complete readings so a sign or a unit never falls off-screen.
mod trajectory;
use super::{draw_horizon, horizon_margin};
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

const ICE: u32 = 0xff_58ecff;

fn sweep() -> f32 {
    static EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    (EPOCH
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f32()
        * 0.32)
        .fract()
}

/// A floating glass combiner with a moving reflection and two folded wings.
/// The telemetry stays on a stable baseline while the projection animates.
fn hologram(draw: &mut dyn DrawContext, [x, y, w, h]: [f32; 4], accent: u32) {
    let edge = x + w;
    let bottom = y + h;
    let phase = sweep();
    draw.fill([x, y, w, h], 0x65_001e31);
    draw.quad(
        [
            [x + 5., y],
            [edge - 5., y],
            [edge - 1., bottom],
            [x + 1., bottom],
        ],
        0xb3_031628,
    );
    for (left, sign) in [(x, 1.), (edge, -1.)] {
        let at = |dx: f32, dy: f32| [left + dx * sign, y + dy];
        draw.quad([at(0., 0.), at(5., 0.), at(1., h), at(0., h)], 0x72_008faf);
        draw.quad(
            [at(0., 0.), at(2., 0.), at(5., h * 0.56), at(4., h * 0.56)],
            accent,
        );
        for i in 0..4 {
            let dy = h - 4. - i as f32 * 3.;
            draw.quad(
                [at(0., dy), at(3., dy - 1.), at(3., dy), at(0., dy + 1.)],
                ICE,
            );
        }
    }
    let p = x + 5. + phase * (w - 17.);
    draw.quad(
        [[p, y], [p + 6., y], [p + 2., bottom], [p - 4., bottom]],
        0x0f_a4faff,
    );
    draw.fill([x + 5., y, w - 10., 1.], ICE);
    draw.fill([x + 5., bottom - 1., w - 10., 1.], ICE);
    draw.fill([x + w * 0.36, bottom - 2., w * 0.28, 1.], 0x88_39dbff);
}

/// A pair of projected flight scales frames the hull without covering it.
/// The chevrons show vertical speed and lateral drift. No extra text competes
/// with coordinates, tablet controls or the navigation display.
fn scales(draw: &mut dyn DrawContext, vertical: f32, lateral: f32, mobile: bool) {
    let [w, h] = draw.size();
    if w < 290. || h < 174. {
        return;
    }
    let y = h * 0.53;
    let dx = (w * 0.16).min(h * 0.29);
    let r = (h * 0.145).min(52.);
    for (sign, value) in [(-1., vertical / 12.), (1., lateral / 16.)] {
        let x = w * 0.5 + sign * dx;
        if mobile && (x < w * 0.27 || x > w * 0.65) {
            continue;
        }
        let at = |d: f32, t: f32| [x + sign * (d + t * t * 8.), y + t * r];
        for i in -10..10 {
            let t = i as f32 * 0.1;
            let end = t + 0.1;
            draw.quad(
                [at(-1., t), at(7., t), at(7., end), at(-1., end)],
                0x48_00253a,
            );
            let len = if i % 5 == 0 { 6. } else { 2. };
            draw.quad(
                [at(0., t), at(len, t), at(len, t + 0.027), at(0., t + 0.027)],
                ICE,
            );
        }
        let t = -value.clamp(-1., 1.);
        draw.quad(
            [at(-6., t - 0.11), at(0., t), at(-6., t + 0.11), at(-4., t)],
            0xff_ffbe62,
        );
        draw.quad(
            [at(0., -1.), at(9., -1.09), at(9., -1.02), at(0., -0.97)],
            ICE,
        );
        draw.quad([at(0., 1.), at(9., 1.09), at(9., 1.02), at(0., 0.97)], ICE);
    }
}

/// Project the current hull beside the director, updating after separation. One depth sample per display cell
/// bounds the cost even at the 2,048 block assembly limit.
pub(super) fn projection(
    draw: &mut dyn DrawContext,
    blocks: &[crate::net::RenderBlock],
    rocket: crate::net::RocketReadout,
    mobile: bool,
) {
    let Some(layout) = crate::touch::rocket_layout(draw.size(), mobile, rocket) else {
        return;
    };
    let [x, y, _, h] = layout.rect;
    if x < 44. || rocket.flight.is_none() || blocks.is_empty() {
        return;
    }
    let size = (x - 6.).min(h).min(62.);
    let cx = x - 3. - size * 0.5;
    let cy = y + h * 0.5;
    let low = blocks.iter().map(|b| b.local[1]).min().unwrap();
    let high = blocks.iter().map(|b| b.local[1]).max().unwrap();
    let height = (high as f32 - low as f32 + 1.).max(1.);
    let (sin, cos) = (sweep() * std::f32::consts::TAU).sin_cos();
    let scale = size * 0.74 / height.max(23.);
    let pitch = size / 44.;
    let mut screen = [[(f32::NEG_INFINITY, 0u32); 44]; 44];
    for block in blocks {
        let [u, v, w] = block.local.map(|n| n as f32);
        let depth = w * cos - u * sin;
        let col = (22. + (u * cos + w * sin) * scale / pitch) as usize;
        let row =
            (22. + (low as f32 + height * 0.5 - v - 0.5 + depth * 0.16) * scale / pitch) as usize;
        let Some(cell) = screen.get_mut(row).and_then(|r| r.get_mut(col)) else {
            continue;
        };
        if depth >= cell.0 {
            use mod_quantum_voyages::rocket::{self as q, blueprint as b};
            let color = match block.block_id.as_str() {
                q::ENGINE | b::HEAVY | b::BELL => 0xff_ffaf50,
                q::COCKPIT | b::GLASS | b::SEAT => 0xff_e0ffff,
                _ if depth > 1. => 0xff_80f8ff,
                _ => 0xff_21bddf,
            };
            *cell = (depth, color);
        }
    }
    let ring = |i: f32, r: f32| {
        let (s, c) = (i * std::f32::consts::TAU / 48.).sin_cos();
        [cx + size * c * r, cy + size * (0.392 + s * r * 0.20)]
    };
    for i in 0..48 {
        let i = i as f32;
        draw.quad(
            [
                ring(i, 0.38),
                ring(i, 0.42),
                ring(i + 1., 0.42),
                ring(i + 1., 0.38),
            ],
            ICE,
        );
    }
    let scan = (44. * sweep()) as usize;
    for (row, line) in screen.iter().enumerate() {
        for (col, &(_, color)) in line.iter().enumerate() {
            if color == 0 {
                continue;
            }
            let px = cx + (col as f32 - 22.) * pitch;
            let py = cy + (row as f32 - 22.) * pitch;
            let side = scale.max(pitch);
            draw.fill(
                [px - side * 0.75, py - side * 0.75, side * 2., side * 2.],
                0x64_004557,
            );
            draw.fill(
                [px, py, side, side],
                if row == scan { 0xff_ffffff } else { color },
            );
        }
    }
}

/// The sealed rocket cabin has no propeller drive or burner. Keep the pilot's
/// sightline clear, with a fixed-width energy strip that does not jump as the
/// fuel and speed cross a power of ten.
fn rocket_panel(
    draw: &mut dyn DrawContext,
    t: &aeronautics_physics::StepTelemetry,
    r: crate::net::RocketReadout,
    mobile: bool,
    braking: bool,
    tr: impl Fn(&str) -> String,
) {
    if let Some(panel) = r.flight {
        trajectory::panel(draw, t, r, panel, mobile, tr);
        return;
    }
    let Some(layout) = crate::touch::rocket_layout(draw.size(), mobile, r) else {
        return;
    };
    let [x, y, w, h] = layout.rect;
    let hints = !layout.compact;
    let mode = tr(if braking {
        "brake"
    } else if r.guided {
        "guided"
    } else {
        "manual"
    });
    let low = r.remaining <= r.capacity / 10 && !r.guided;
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
    let alt = format!("{} {:.0} m", tr("alt"), t.altitude);
    let fuel = format!("{} QE", r.remaining);
    let lift = format!("{} {:.0}%", tr("lift"), t.lift_ratio * 100.);
    let accent = if low || sinking {
        0xFF_F4A55A
    } else {
        0xFF_C4985C
    };
    hologram(draw, layout.rect, if low { accent } else { ICE });
    scales(draw, t.vertical_speed as f32, 0., mobile);
    let left = x + 7.;
    let span = w - 14.;
    let text = row(draw, span, &[&fuel, &mode, &lift]);
    draw.text(
        &text,
        [left, y + 4.],
        if low { accent } else { 0xFF_E8E9E6 },
        false,
    );
    let status = row(draw, span, &[&rate, &alt]);
    draw.text(
        &status,
        [left, y + 15.],
        if sinking { accent } else { 0xFF_C4CDD1 },
        false,
    );
    if hints {
        let keys = tr("rocket_keys");
        let help = row(draw, span, &keys.split("  ").collect::<Vec<_>>());
        draw.text(&help, [left, y + 26.], 0xFF_BFC3C2, false);
    }
    let fraction = (r.remaining as f32 / r.capacity.max(1) as f32).clamp(0., 1.);
    draw.fill([left, y + h - 5., span, 2.], 0xFF_41484E);
    draw.fill([left, y + h - 5., span * fraction, 2.], accent);
    for i in 1..4 {
        draw.fill(
            [left + span * i as f32 / 4., y + h - 5., 1., 2.],
            0xFF_171C20,
        );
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
                            orbit: (mode == Orbit).then(|| Path::new(false)),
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
                            && top + height <= y + h));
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
                        assert!(hud.text[1].0.contains("Ap") && hud.text[1].0.contains("Pe"));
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
                    let title = &hud.text[0].0;
                    assert!(
                        title.contains("4000 QE")
                            && title.contains(&tr(if guided { "guided" } else { "manual" }))
                    );
                    assert!(hud.text[1].0.contains("-6.0 m/s"));
                    assert!(
                        hud.text
                            .iter()
                            .all(|(s, _)| !s.contains("RPM") && !s.contains("SU"))
                    );
                    assert_eq!(hud.text.len(), if !mobile && !guided { 3 } else { 2 });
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
