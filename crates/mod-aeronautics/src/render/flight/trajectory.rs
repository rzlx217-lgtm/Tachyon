//! Live flight director. The projected conic and the markers all use the
//! same osculating elements as the server's transfer interlock.
use super::row;
use crate::net::{FlightMode, FlightPanel, RocketReadout};
use aeronautics_physics::{
    StepTelemetry,
    rocket::orbit::{Orbit, RADIUS},
};
use mod_api::DrawContext;

const TEXT: u32 = 0xff_e5e8e7;
const MUTED: u32 = 0xff_b4c0c7;
const AMBER: u32 = 0xff_e9b56c;
const DARK: u32 = 0xec_0d1317;
const LINE: u32 = 0xff_46525a;

fn map(draw: &mut dyn DrawContext, o: Orbit, left: f32, top: f32, w: f32) {
    let tr = o.track();
    crate::ui::draw_box(draw, [left, top, w, w], DARK, LINE);
    let mid = [left + w * 0.5, top + w * 0.5];
    let scale = (w * 0.43) as f64 / o.goal.max(tr.apoapsis.min(3400.)).max(tr.radius);
    let circle = |t: f64, r: f64| {
        [
            (t.cos() * r * scale) as f32 + mid[0],
            mid[1] - (t.sin() * r * scale) as f32,
        ]
    };
    let position = |p: [f64; 3]| {
        [
            mid[0] + (p[0] * scale) as f32,
            mid[1] - ((p[2] - p[1] * 0.38) * scale) as f32,
        ]
    };
    let dot = |draw: &mut dyn DrawContext, [x, y]: [f32; 2], r: f32, color: u32| {
        if x - r > left && x + r < left + w && y - r > top && y + r < top + w {
            draw.fill([x - r, y - r, r * 2., r * 2.], color);
        }
    };
    let segments = 128;
    let step = std::f64::consts::TAU / f64::from(segments);
    for i in 0..segments {
        let t = f64::from(i) * step;
        if i % 4 < 2 {
            dot(draw, circle(t, o.goal), 0.66, AMBER);
        }
        if i % 2 == 0 {
            draw.quad(
                [
                    mid,
                    circle(t, RADIUS),
                    circle(t + step, RADIUS),
                    circle(t + step * 2., RADIUS),
                ],
                0xff_304555,
            );
        }
        if let Some(p) = tr.point(t) {
            dot(draw, position(p), 0.58, MUTED);
        }
    }
    for t in [0., std::f64::consts::PI] {
        if let Some(p) = tr.point(t) {
            dot(draw, position(p), 1.45, TEXT);
        }
    }
    let now = position(o.position);
    dot(draw, now, 2.6, DARK);
    dot(draw, now, 1.8, AMBER);
    dot(draw, mid, 0.7, MUTED);
}

fn guidance(f: FlightPanel) -> &'static str {
    use FlightMode::*;
    if f.assist && f.mode != Abort {
        return "assist_toggle";
    }
    match f.mode {
        Pad => "launch_keys",
        Countdown => "abort_keys",
        Ascent => "throttle_keys",
        Separate => "release_keys",
        Interstage => "interstage_keys",
        Recovering => "settle_keys",
        Approach => "approach_keys",
        Landing => "landing_keys",
        Abort => "recovery",
        Orbit => {
            let Some(o) = f.orbit else {
                return "assist_toggle";
            };
            let t = o.track();
            if o.aligned() {
                "transfer_keys"
            } else if t.inclination >= 8. {
                "plane_keys"
            } else if t.apoapsis > o.goal + 150. {
                "retrograde_keys"
            } else if t.apoapsis < o.goal - 40. {
                "raise_keys"
            } else if t.radius < o.goal - 90. {
                "coast_keys"
            } else {
                "circular_keys"
            }
        }
    }
}

fn flight_text(f: FlightPanel, tr: &impl Fn(&str) -> String) -> String {
    use FlightMode::*;
    let mode = tr(f.mode.label());
    if f.mode == Countdown {
        format!("{mode} T−{:02}", f.seconds)
    } else if f.mode == Separate {
        format!("{mode} ×{}", f.boosters)
    } else {
        mode
    }
}

pub(super) fn panel(
    draw: &mut dyn DrawContext,
    t: &StepTelemetry,
    r: RocketReadout,
    f: FlightPanel,
    mobile: bool,
    tr: impl Fn(&str) -> String,
) {
    let [width, height] = draw.size();
    let room = if mobile {
        width - crate::touch::FlightHud.map_limit(height) - 10.
    } else {
        width
    };
    let w = (room - 8.).min(272.);
    if w < 96. || height < 98. {
        return;
    }
    let x = ((width - w) * 0.5).min(room - w - 4.);
    // The two touch banks start at 28.2% of the viewport height. Keep
    // guidance above the fingers even at the largest Android GUI scale.
    let detailed = if f.orbit.is_some() { 65. } else { 54. };
    let compact = mobile && height * 0.282 <= detailed + 4.;
    let (y, h, pitch, inset) = if compact {
        (1., 34., 9., 2.)
    } else {
        (4., detailed, 11., 4.)
    };
    let span = w - 12.;
    let ink = if f.mode == FlightMode::Abort {
        0xff_f49469
    } else {
        AMBER
    };
    let mode = flight_text(f, &tr);
    let cue = |key: &str| {
        if mobile && key != "recovery" {
            tr(&format!("mt_{key}"))
        } else {
            tr(key)
        }
    };
    let assist = tr(if f.assist { "assisted" } else { "manual" });
    let write = |draw: &mut dyn DrawContext, i: usize, values: &[&str], color| {
        let line = row(draw, span, values);
        draw.text(&line, [x + 6., y + inset + i as f32 * pitch], color, false);
    };
    crate::ui::draw_box(draw, [x, y, w, h], DARK, LINE);
    let control = if mobile {
        assist
    } else {
        format!("{} {}", tr("assist_key"), assist)
    };
    let energy = if let Some(o) = f.orbit.filter(|_| compact) {
        format!("×{}  Δv {:.0}", if o.warp { 8 } else { 1 }, o.remaining)
    } else {
        format!("{} QE", r.remaining)
    };
    write(draw, 0, &[&mode, &control, &energy], TEXT);
    if let Some(o) = f.orbit {
        let state = o.track();
        let apsis = |alt: f64| {
            if alt.is_finite() {
                format!("{:.0}", alt - RADIUS)
            } else {
                tr("escape")
            }
        };
        write(
            draw,
            1,
            &[
                &format!("Ap {} m", apsis(state.apoapsis)),
                &format!("Pe {} m", apsis(state.periapsis)),
                &format!("{} {:.0} m", tr("target"), o.goal - RADIUS),
            ],
            MUTED,
        );
        if compact {
            write(
                draw,
                2,
                &[&cue(guidance(f)), &format!("{:.1}°", state.inclination)],
                ink,
            );
        } else {
            write(
                draw,
                2,
                &[
                    &format!("{} {:.0} m", tr("alt"), state.radius - RADIUS),
                    &format!("{:.1} m/s", state.speed),
                    &format!("{:.1}°", state.inclination),
                    &format!("Δv {:.0}", o.remaining),
                ],
                TEXT,
            );
            let steer = cue("orbit_keys");
            write(draw, 3, &[if o.warp { "×8" } else { "×1" }, &steer], MUTED);
            write(draw, 4, &[&cue(guidance(f))], ink);
        }
        let size = (height - h - 44.).min((width * 0.26).min(128.));
        let left = if mobile { (width - size) * 0.5 } else { 4. };
        if size >= 54. {
            map(draw, o, left, y + h + 4., size);
        }
    } else {
        let fast = t.vertical_speed < -3. && f.height < 8.;
        write(
            draw,
            1,
            &[
                &format!("{} {:.1} m", tr("radar"), f.height.max(0.)),
                &format!("{:+.1} m/s", t.vertical_speed),
                &format!("{} {}%", tr("engine"), f.throttle),
            ],
            if fast { ink } else { MUTED },
        );
        if !compact {
            write(
                draw,
                2,
                &[
                    &format!("{} {}%", tr("hover"), f.hover),
                    &format!("X {:+.1}  Z {:+.1}", f.offset[0], f.offset[1]),
                    &format!("{} {:.0}%", tr("lift"), t.lift_ratio * 100.),
                ],
                MUTED,
            );
        }
        write(
            draw,
            if compact { 2 } else { 3 },
            &[&cue(if fast && !f.assist {
                "brake_now"
            } else {
                guidance(f)
            })],
            ink,
        );
    }
    let strip = [x + 6., y + h - 5., span, 2.];
    draw.fill(strip, LINE);
    let value = f.orbit.map_or(f.throttle as f32 / 100., |o| {
        (o.remaining / aeronautics_physics::rocket::orbit::BUDGET) as f32
    });
    draw.fill([strip[0], strip[1], span * value, 2.], ink);
    if f.orbit.is_none() {
        draw.fill(
            [
                strip[0] + (span - 1.) * f.hover as f32 / 100.,
                strip[1] - 1.,
                1.,
                4.,
            ],
            TEXT,
        );
    }
}
