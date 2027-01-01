//! Live flight director. The projected conic and the markers all use the
//! same osculating elements as the server's transfer interlock.
use super::row;
use crate::net::{FlightMode, FlightPanel, RocketReadout};
use aeronautics_physics::{StepTelemetry, rocket::orbit::RADIUS};
use mod_api::DrawContext;

const TEXT: u32 = 0xff_e5e8e7;
const MUTED: u32 = 0xff_a4d9ea;
const AMBER: u32 = 0xff_e9b56c;
const LINE: u32 = 0xff_46525a;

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
    let Some(layout) = crate::touch::rocket_layout(draw.size(), mobile, r) else {
        return;
    };
    let [x, y, w, h] = layout.rect;
    let compact = layout.compact;
    let (pitch, inset) = if compact { (9., 2.) } else { (11., 4.) };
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
    super::hologram(
        draw,
        layout.rect,
        if f.mode == FlightMode::Abort {
            ink
        } else {
            super::ICE
        },
    );
    super::scales(draw, t.vertical_speed as f32, f.offset[0], mobile);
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
    let hardware = format!(
        "{} {}  {} {}  {} {}  {} {}  {} {}",
        tr("rcs"),
        f.rcs,
        tr("legs"),
        f.landing_legs,
        tr("manifold"),
        f.manifolds,
        tr("radiator"),
        f.radiators,
        tr("beacon"),
        f.beacons,
    );
    write(draw, 0, &[&mode, &control, &energy], super::ICE);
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
                &[
                    &cue(guidance(f)),
                    &format!("{:.1}°", state.inclination),
                    &format!("{} {:+.0}°", tr("bank"), o.bank.to_degrees()),
                ],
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
            write(
                draw,
                3,
                &[
                    if o.warp { "×8" } else { "×1" },
                    &steer,
                    &format!("{} {:+.0}°", tr("bank"), o.bank.to_degrees()),
                ],
                MUTED,
            );
            write(draw, 4, &[&cue(guidance(f)), &hardware], ink);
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
    for n in 1..24 {
        draw.fill(
            [strip[0] + span * n as f32 / 24., strip[1], 0.85, 2.],
            0xb0_041b28,
        );
    }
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
