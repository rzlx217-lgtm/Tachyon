//! Mission director. One card holds the numbers and one line below it says what
//! to press. The markers use the same osculating elements as the server's
//! transfer interlock.
use super::{CALM, EDGE, GLASS, MUTED, TEXT, TRACK, WARN, card, row};
use crate::net::{FlightMode, FlightPanel, RocketReadout};
use aeronautics_physics::{
    StepTelemetry,
    rocket::orbit::{BUDGET, RADIUS},
};
use mod_api::DrawContext;
use mod_quantum_voyages::rocket::blueprint::touchdown_limit;

/// Height of the card. The hint line fills the rest of the layout rectangle.
pub(super) const CARD: f32 = 42.;
const INSET: f32 = 7.;
const SCOPE: f32 = 30.;
/// Ticks after insertion during which the hint also lists the steering keys.
const BRIEFING: u16 = 600;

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
            if o.ready(f.beacons.into()) {
                "transfer_keys"
            } else if o.aligned() {
                "lock_keys"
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

fn title(f: FlightPanel, tr: &impl Fn(&str) -> String) -> String {
    use FlightMode::*;
    let mode = tr(f.mode.label());
    match f.mode {
        Countdown => format!("{mode} T−{:02}", f.seconds),
        Separate => format!("{mode} ×{}", f.boosters),
        Orbit => match f.orbit {
            Some(o) if o.warp => format!("{mode} ×{}", o.rate()),
            _ => mode,
        },
        _ => mode,
    }
}

struct Reading {
    label: String,
    value: String,
    ink: u32,
}

impl Reading {
    fn plain(label: impl Into<String>, value: String) -> Self {
        Self {
            label: label.into(),
            value,
            ink: TEXT,
        }
    }

    fn tinted(mut self, on: bool, ink: u32) -> Self {
        if on {
            self.ink = ink;
        }
        self
    }

    fn width(&self, draw: &dyn DrawContext) -> f32 {
        draw.text_width(&self.label)
            .max(draw.text_width(&self.value))
    }
}

/// The few numbers that matter in this phase, most important first. A narrow
/// screen drops them from the end.
fn readings(
    t: &StepTelemetry,
    f: FlightPanel,
    sinking: bool,
    tr: &impl Fn(&str) -> String,
) -> Vec<Reading> {
    if let Some(o) = f.orbit {
        let s = o.track();
        let height = |r: f64| {
            if r.is_finite() {
                format!("{:.0}", r - RADIUS)
            } else {
                tr("escape")
            }
        };
        let apoapsis = format!("{}/{} m", height(s.apoapsis), height(o.goal));
        let mut out = vec![
            Reading::plain("Ap", apoapsis).tinted((s.apoapsis - o.goal).abs() <= 150., CALM),
            Reading::plain("Pe", format!("{} m", height(s.periapsis)))
                .tinted(s.periapsis >= o.goal - 170., CALM),
            Reading::plain(tr("alt"), format!("{} m", height(s.radius))),
            Reading::plain(tr("plane"), format!("{:.1}°", s.inclination))
                .tinted(s.inclination >= 8., WARN),
            Reading::plain("Δv", format!("{:.0}", o.remaining)),
        ];
        let bank = o.bank.to_degrees();
        if bank.abs() >= 1. {
            out.push(Reading::plain(tr("bank"), format!("{bank:+.0}°")));
        }
        return out;
    }
    let hover = Reading::plain(tr("hover"), format!("{}%", f.hover));
    if matches!(f.mode, FlightMode::Pad | FlightMode::Countdown) {
        // A preflight checklist. Nothing moves yet, so speeds would only add noise.
        let mut out = vec![
            hover,
            Reading::plain(tr("boosters"), f.boosters.to_string()),
        ];
        out.extend(
            [
                ("rcs", f.rcs),
                ("legs", f.landing_legs),
                ("manifold", f.manifolds),
                ("radiator", f.radiators),
                ("beacon", f.beacons),
            ]
            .into_iter()
            .filter(|(_, count)| *count > 0)
            .map(|(key, count)| Reading::plain(tr(key), count.to_string())),
        );
        return out;
    }
    vec![
        Reading::plain(tr("radar"), format!("{:.1} m", f.height.max(0.))),
        Reading::plain(tr("rate"), format!("{:+.1} m/s", t.vertical_speed)).tinted(sinking, WARN),
        Reading::plain(tr("engine"), format!("{}%", f.throttle)),
        hover,
    ]
}

/// "Y  Release    G  Assist" becomes key and action pairs. A sentence has no key.
fn actions(text: &str) -> Vec<(&str, &str)> {
    let parts: Vec<_> = text
        .split("  ")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() % 2 == 1 {
        return vec![("", text.trim())];
    }
    parts.chunks(2).map(|p| (p[0], p[1])).collect()
}

/// A light key cap. Returns the space it takes, including the gap after it.
fn keycap(draw: &mut dyn DrawContext, key: &str, [x, y]: [f32; 2]) -> f32 {
    let w = draw.text_width(key) + 5.;
    draw.fill([x, y - 2., w, 11.], 0xff_c9d1d6);
    draw.fill([x, y + 8., w, 1.], 0xff_87929a);
    draw.text(key, [x + 3., y], 0xff_12171c, false);
    w + 4.
}

/// The instruction under the card, centred on it. Trailing actions yield to a narrow screen.
fn hint(draw: &mut dyn DrawContext, mut items: Vec<(&str, &str)>, centre: f32, y: f32, room: f32) {
    let measure = |draw: &dyn DrawContext, items: &[(&str, &str)]| {
        let gaps = 9. * items.len().saturating_sub(1) as f32;
        items.iter().fold(gaps, |sum, (key, label)| {
            let cap = if key.is_empty() {
                0.
            } else {
                draw.text_width(key) + 9.
            };
            sum + cap + draw.text_width(label)
        })
    };
    let limit = room - 20.;
    while items.len() > 1 && measure(draw, &items) > limit {
        items.pop();
    }
    let w = measure(draw, &items);
    if w > limit {
        return;
    }
    let mut x = (centre - w * 0.5).clamp(10., room - 10. - w);
    draw.fill([x - 6., y, w + 12., 13.], GLASS);
    for (key, label) in items {
        if !key.is_empty() {
            x += keycap(draw, key, [x, y + 3.]);
        }
        draw.text(label, [x, y + 3.], TEXT, false);
        x += draw.text_width(label) + 9.;
    }
}

/// Where the hull stands over the pad. The dot turns calm when it is centred.
fn scope(draw: &mut dyn DrawContext, [cx, cy]: [f32; 2], f: FlightPanel) {
    let r = 11.;
    super::ring(&mut |p, c| draw.quad(p, c), [cx, cy], r - 1., r, 28, EDGE);
    for [dx, dy, w, h] in [
        [-r + 2., -0.5, 3., 1.],
        [r - 5., -0.5, 3., 1.],
        [-0.5, -r + 2., 1., 3.],
        [-0.5, r - 5., 1., 3.],
    ] {
        draw.fill([cx + dx, cy + dy, w, h], MUTED);
    }
    use FlightMode::*;
    let climbing = matches!(f.mode, Ascent | Separate | Interstage | Recovering);
    let reach = if climbing { 32. } else { 8. };
    let [dx, dz] = f.offset.map(|v| (v / reach).clamp(-1., 1.) * (r - 3.));
    let centred = f.offset[0].hypot(f.offset[1]) < 0.5;
    draw.fill(
        [cx + dx - 1.5, cy + dz - 1.5, 3., 3.],
        if centred { CALM } else { WARN },
    );
}

/// Even columns with the label above its value.
fn columns(draw: &mut dyn DrawContext, list: &[Reading], [x, y]: [f32; 2], room: f32) {
    let mut count = list.len();
    let mut used: f32 = list.iter().map(|n| n.width(draw)).sum();
    while count > 1 && used + 7. * (count - 1) as f32 > room {
        count -= 1;
        used -= list[count].width(draw);
    }
    let gap = if count > 1 {
        ((room - used) / (count - 1) as f32).min(22.)
    } else {
        0.
    };
    let mut at = x;
    for n in &list[..count] {
        draw.text(&n.label, [at, y], MUTED, false);
        draw.text(&n.value, [at, y + 9.], n.ink, false);
        at += n.width(draw) + gap;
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
    use FlightMode::*;
    let Some(layout) = crate::touch::rocket_layout(draw.size(), mobile, r) else {
        return;
    };
    let [x, y, w, whole] = layout.rect;
    let h = if layout.compact { whole } else { CARD };
    let (left, span) = (x + INSET, w - 2. * INSET);
    let limit = touchdown_limit(f.landing_legs.into());
    let sinking = f.orbit.is_none() && t.vertical_speed < -limit && f.height < 8.;
    let accent = if sinking || matches!(f.mode, Abort | Countdown) {
        WARN
    } else {
        CALM
    };
    let key = if sinking && !f.assist {
        "brake_now"
    } else {
        guidance(f)
    };
    let cue = if mobile && key != "recovery" {
        tr(&format!("mt_{key}"))
    } else {
        tr(key)
    };
    let mode = title(f, &tr);
    let control = tr(if f.assist { "assisted" } else { "manual" });
    let energy = format!("{} QE", r.remaining);
    let list = readings(t, f, sinking, &tr);

    card(draw, [x, y, w, h]);
    if layout.compact {
        let top = row(draw, span, &[&mode, &control, &energy]);
        draw.text(&top, [left, y + 3.], accent, false);
        let numbers: Vec<_> = list
            .iter()
            .map(|n| format!("{} {}", n.label, n.value))
            .collect();
        let numbers: Vec<_> = numbers.iter().map(String::as_str).collect();
        let line = row(draw, span, &numbers);
        let ink = if sinking { WARN } else { TEXT };
        draw.text(&line, [left, y + 12.], ink, false);
        let line = row(draw, span, &[&cue]);
        draw.text(&line, [left, y + 21.], MUTED, false);
    } else {
        draw.text(&mode, [left, y + 6.], accent, false);
        // Control and energy read from the right edge. Energy yields first.
        let assist = tr("assist_key");
        let cap = if mobile {
            0.
        } else {
            draw.text_width(&assist) + 9.
        };
        let edge = left + span - draw.text_width(&control) - cap;
        if !mobile {
            keycap(draw, &assist, [edge, y + 6.]);
        }
        draw.text(&control, [edge + cap, y + 6.], TEXT, false);
        let at = edge - draw.text_width(&energy) - 9.;
        if at > left + draw.text_width(&mode) + 9. {
            draw.text(&energy, [at, y + 6.], MUTED, false);
        }
        let moving = f.orbit.is_none() && !matches!(f.mode, Pad | Countdown);
        let room = if moving { span - SCOPE } else { span };
        columns(draw, &list, [left, y + 18.], room);
        if moving {
            scope(draw, [x + w - 18., y + 26.], f);
        }
        let steer = tr("orbit_keys");
        let mut items = if mobile {
            vec![("", cue.as_str())]
        } else {
            actions(&cue)
        };
        if !mobile && !f.assist && f.orbit.is_some_and(|o| o.age < BRIEFING) {
            items.extend(actions(&steer));
        }
        hint(draw, items, x + w * 0.5, y + h + 3., layout.room);
    }

    let strip = [left, y + h - 4., span, 2.];
    draw.fill(strip, TRACK);
    let value = f.orbit.map_or(f32::from(f.throttle) / 100., |o| {
        (o.remaining / BUDGET) as f32
    });
    draw.fill([left, strip[1], span * value.clamp(0., 1.), 2.], accent);
    if f.orbit.is_none() {
        // The power that holds this hull in the air.
        let at = left + (span - 1.) * f32::from(f.hover.min(100)) / 100.;
        draw.fill([at, strip[1] - 1., 1., 4.], TEXT);
    }
}

/// The light capsule flies by hand or on rails, with no stages and no orbit.
pub(super) fn capsule(
    draw: &mut dyn DrawContext,
    t: &StepTelemetry,
    r: RocketReadout,
    mobile: bool,
    braking: bool,
    tr: impl Fn(&str) -> String,
) {
    let Some(layout) = crate::touch::rocket_layout(draw.size(), mobile, r) else {
        return;
    };
    let [x, y, w, whole] = layout.rect;
    let h = if layout.compact { whole } else { CARD };
    let (left, span) = (x + INSET, w - 2. * INSET);
    let low = r.remaining <= r.capacity / 10 && !r.guided;
    let sinking = !t.grounded && t.vertical_speed <= -6.;
    let accent = if low || sinking { WARN } else { CALM };
    let mode = tr(if braking {
        "brake"
    } else if r.guided {
        "guided"
    } else {
        "manual"
    });
    let energy = format!("{} QE", r.remaining);
    // Hide the sign of a rate that rounds to zero.
    let vy = if t.vertical_speed.abs() < 0.05 {
        0.
    } else {
        t.vertical_speed
    };
    let list = [
        Reading::plain(
            tr(if sinking { "sink" } else { "rate" }),
            format!("{vy:+.1} m/s"),
        )
        .tinted(sinking, WARN),
        Reading::plain(tr("alt"), format!("{:.0} m", t.altitude)),
        Reading::plain(tr("lift"), format!("{:.0}%", t.lift_ratio * 100.)),
    ];
    card(draw, [x, y, w, h]);
    if layout.compact {
        let top = row(draw, span, &[&mode, &energy]);
        draw.text(&top, [left, y + 4.], accent, false);
        let numbers = list.each_ref().map(|n| format!("{} {}", n.label, n.value));
        let line = row(draw, span, &numbers.each_ref().map(String::as_str));
        let ink = if sinking { WARN } else { TEXT };
        draw.text(&line, [left, y + 14.], ink, false);
    } else {
        draw.text(&mode, [left, y + 6.], accent, false);
        let at = left + span - draw.text_width(&energy);
        draw.text(&energy, [at, y + 6.], if low { WARN } else { MUTED }, false);
        columns(draw, &list, [left, y + 18.], span);
        let keys = tr("rocket_keys");
        hint(draw, actions(&keys), x + w * 0.5, y + h + 3., layout.room);
    }
    let fraction = (r.remaining as f32 / r.capacity.max(1) as f32).clamp(0., 1.);
    draw.fill([left, y + h - 4., span, 2.], TRACK);
    draw.fill([left, y + h - 4., span * fraction, 2.], accent);
}

#[cfg(test)]
#[test]
fn a_hint_splits_into_key_caps_only_when_every_key_has_an_action() {
    assert_eq!(
        actions("WASD  Steer  Space/C  Power    B  Abort"),
        [("WASD", "Steer"), ("Space/C", "Power"), ("B", "Abort")]
    );
    assert_eq!(
        actions("Wait for the lower stage to land"),
        [("", "Wait for the lower stage to land")]
    );
}
