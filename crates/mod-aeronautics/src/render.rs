//! Aeronautics flight/rover HUD (`render_gui_post`) and animated 6-DOF sub-models
//! (propeller blades, bearing plates, burner fire) submitted via `StandaloneModelsEvent`.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

use aeronautics_physics::math::{Quat, v_add, v_cross, v_scale};
use mod_api::{
    ClientHost, Identifier, LightCoords, ModelInstance, ModelRef, Overlay, RenderGuiPostEvent,
    StandaloneModelsEvent, SubmitCustomGeometryEvent,
};

use crate::solid;

const PROPELLER_WOOD: &str = "aeronautics:block/wooden_propeller/propeller";
const PROPELLER_ANDESITE: &str = "aeronautics:block/andesite_propeller/propeller";
pub const SMART_HINGE: &str = "aeronautics:block/smart_propeller/hinge";
const PROPELLER_SMART: &str = "aeronautics:block/smart_propeller/propeller";
const PROPELLER_PLATE: &str = "aeronautics:block/propeller_bearing/bearing_plate";
const PROPELLER_GYRO_PLATE: &str =
    "aeronautics:block/gyroscopic_propeller_bearing/metal_bearing_plate";
const BURNER_FIRE: &str = "aeronautics:block/adjustable_burner/fire";
pub const ACTIVE_ASSEMBLER: &str = "simulated:block/physics_assembler/tachyon_active";

const ROTORS: [(&str, &str, &str, &str); 5] = [
    (
        "aeronautics:wooden_propeller",
        "aeronautics:block/wooden_propeller/tachyon_base",
        PROPELLER_WOOD,
        "aeronautics:block/wooden_propeller/propeller_reversed",
    ),
    (
        "aeronautics:andesite_propeller",
        "aeronautics:block/andesite_propeller/tachyon_base",
        PROPELLER_ANDESITE,
        "aeronautics:block/andesite_propeller/propeller_reversed",
    ),
    (
        "aeronautics:smart_propeller",
        "aeronautics:block/smart_propeller/tachyon_base",
        PROPELLER_SMART,
        "aeronautics:block/smart_propeller/propeller_reversed",
    ),
    (
        "aeronautics:propeller_bearing",
        "aeronautics:block/propeller_bearing/tachyon_base",
        PROPELLER_PLATE,
        PROPELLER_PLATE,
    ),
    (
        "aeronautics:gyroscopic_propeller_bearing",
        "aeronautics:block/gyroscopic_propeller_bearing/tachyon_base",
        PROPELLER_GYRO_PLATE,
        PROPELLER_GYRO_PLATE,
    ),
];

pub(crate) fn rotor_id(id: &str) -> bool {
    ROTORS.iter().any(|r| r.0 == id)
}

pub fn rotor_models(block: &crate::net::RenderBlock) -> Option<(&'static str, &'static str)> {
    let &(_, base, normal, reversed) = ROTORS.iter().find(|r| r.0 == block.block_id)?;
    let flipped = block
        .state
        .as_deref()
        .is_some_and(|s| s.contains("reversed=true"));
    Some((base, if flipped { reversed } else { normal }))
}

/// Hull-local hinge pose before the blade spin. Use the interpolated pose so
/// rendering does not need a second stream of network hinge angles.
pub fn smart_hinge(block: &crate::net::RenderBlock, orientation: Quat) -> Option<Quat> {
    if block.block_id != "aeronautics:smart_propeller" {
        return None;
    }
    let axis_x = block.state.as_deref().is_some_and(|s| s.contains("axis=x"));
    let up = aeronautics_physics::quat_rotate_inv(orientation, [0., 1., 0.]);
    Some(aeronautics_physics::aero::smart_tilt(
        up,
        axis_x,
        block.facing == aeronautics_physics::Facing::Down,
    ))
}

const STANDALONE_MODELS: [&str; 5] = [
    SMART_HINGE,
    BURNER_FIRE,
    ACTIVE_ASSEMBLER,
    crate::rope::MODEL,
    crate::rope::KNOT,
];

static MODELS: LazyLock<Mutex<HashMap<&'static str, ModelRef>>> = LazyLock::new(Mutex::default);

pub(crate) fn register_models(event: &mut StandaloneModelsEvent<'_>) {
    for id in STANDALONE_MODELS.into_iter().chain(
        ROTORS
            .into_iter()
            .flat_map(|(_, base, rotor, reversed)| [base, rotor, reversed]),
    ) {
        let s = id.to_owned();
        if !event.models.contains(&s) {
            event.models.push(s);
        }
    }
}

pub(crate) fn on_models_baked(host: &mut dyn ClientHost) {
    let mut resolved = HashMap::new();
    for &name in &STANDALONE_MODELS {
        if let Ok(id) = Identifier::parse(name)
            && let Ok(model) = host.render_assets().model(&id)
        {
            resolved.insert(name, model);
        }
    }
    *MODELS.lock().unwrap_or_else(PoisonError::into_inner) = resolved;
}

fn q_rotate(q: Quat, v: [f64; 3]) -> [f64; 3] {
    let u = [q[1], q[2], q[3]];
    let uv = v_cross(u, v);
    let uuv = v_cross(u, uv);
    v_add(v, v_add(v_scale(uv, 2.0 * q[0]), v_scale(uuv, 2.0)))
}

/// Row-major 3x4 affine matrix rotating a `[0..1]^3` model around its `[0.5, 0.5, 0.5]` center.
fn centered_transform(q: Quat, scale: f32) -> [f32; 12] {
    let c0 = q_rotate(q, [1.0, 0.0, 0.0]);
    let c1 = q_rotate(q, [0.0, 1.0, 0.0]);
    let c2 = q_rotate(q, [0.0, 0.0, 1.0]);
    let m = [
        [
            c0[0] as f32 * scale,
            c1[0] as f32 * scale,
            c2[0] as f32 * scale,
        ],
        [
            c0[1] as f32 * scale,
            c1[1] as f32 * scale,
            c2[1] as f32 * scale,
        ],
        [
            c0[2] as f32 * scale,
            c1[2] as f32 * scale,
            c2[2] as f32 * scale,
        ],
    ];
    let t = [0, 1, 2].map(|r| -0.5 * (m[r][0] + m[r][1] + m[r][2]));
    [
        m[0][0], m[0][1], m[0][2], t[0], m[1][0], m[1][1], m[1][2], t[1], m[2][0], m[2][1],
        m[2][2], t[2],
    ]
}

pub(crate) fn draw_animated_parts(
    host: &dyn ClientHost,
    event: &mut SubmitCustomGeometryEvent<'_>,
) {
    let vessels = solid::render_vessels(host.dimension(), f64::from(event.view.partial_tick));
    crate::spring::draw(host, event, &vessels);
    let [rope_model, knot] = {
        let models = MODELS.lock().unwrap_or_else(PoisonError::into_inner);
        [crate::rope::MODEL, crate::rope::KNOT].map(|id| models.get(id).copied())
    };
    crate::rope::draw(host, event, &vessels, rope_model, knot);
    crate::plunger::draw(host, event, &vessels);
    if vessels.is_empty() {
        return;
    }
    let models = MODELS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    if models.is_empty() {
        return;
    }

    let mut by_model: HashMap<&'static str, Vec<ModelInstance>> = HashMap::new();
    let time = event.view.game_time as f32 + event.view.partial_tick;

    for vessel in &vessels {
        for b in vessel.blocks.iter() {
            if b.block_id == "aeronautics:adjustable_burner"
                && vessel.burner_heat > 0
                && models.contains_key(BURNER_FIRE)
            {
                let pulse = 0.88 + 0.12 * (time * 0.45).sin();
                let heat_scale = (0.45 + 0.45 * (f32::from(vessel.burner_heat) / 15.0)) * pulse;
                let origin = solid::to_world(
                    vessel.position,
                    vessel.orientation,
                    vessel.center_of_mass,
                    [
                        f64::from(b.local[0]) + 0.5,
                        f64::from(b.local[1]) + 0.65,
                        f64::from(b.local[2]) + 0.5,
                    ],
                );
                let tint = if vessel.burner_heat >= 11 {
                    0xFF70_D8FF
                } else {
                    0xFFFF_FFFF
                };
                by_model
                    .entry(BURNER_FIRE)
                    .or_default()
                    .push(ModelInstance::new(
                        origin,
                        centered_transform(vessel.orientation, heat_scale),
                        tint,
                        LightCoords::FULL_BRIGHT,
                        Overlay::NONE,
                    ));
            }
        }
    }

    for (name, instances) in by_model {
        if let Some(&model_ref) = models.get(name) {
            let _ = event.draw.draw_model_instances(model_ref, &instances);
        }
    }
}

fn label(host: &dyn ClientHost, name: &str) -> String {
    let key = format!("tachyon_aeronautics.pilot.{name}");
    host.translate(&key).unwrap_or(key)
}

fn centered(draw: &mut dyn mod_api::DrawContext, text: &str, y: f32, color: u32) {
    let x = ((draw.size()[0] - draw.text_width(text)) * 0.5).max(2.);
    draw.text(text, [x, y], color, true);
}

// Reserve space only in the two instrument rows, leaving the key hints
// and the touch targets in their usual positions on narrow viewports.
fn horizon_margin(width: f32, status: f32, power: f32) -> f32 {
    if status.max(power) + 26. + 16. <= width - 4. {
        26.
    } else {
        0.
    }
}

// Screen y increases downwards. Pitching up drops the horizon, banking
// right raises its right edge. Rotate the earth, keeping the wings fixed.
fn horizon_bands([x, y]: [f32; 2], pitch: f64, bank: f64) -> [[[f32; 2]; 4]; 2] {
    let (sin, cos) = (bank as f32).to_radians().sin_cos();
    let point = |u, v| [x + u * cos + v * sin, y - u * sin + v * cos];
    let offset = (pitch as f32 / 4.).clamp(-14., 14.);
    // Both bands extend beyond the half-diagonal of the clipped window.
    let band = |a, b| [point(-16., a), point(16., a), point(16., b), point(-16., b)];
    [band(offset, offset + 1.), band(offset + 1., 16.)]
}

fn draw_horizon(draw: &mut dyn mod_api::DrawContext, [x, y]: [f32; 2], pitch: f64, bank: f64) {
    let aperture = [x - 10., y - 9., 20., 18.];
    if draw.push_clip(aperture).is_err() {
        return;
    }
    draw.fill(aperture, 0xFF_397EAA);
    let [line, ground] = horizon_bands([x, y], pitch, bank);
    draw.quad(ground, 0xFF_895631);
    draw.quad(line, 0xFF_F4FAFF);
    for dx in [-9., 3.] {
        draw.fill([x + dx, y - 1., 6., 3.], 0xFF_151C23);
        draw.fill([x + dx, y, 6., 1.], 0xFF_FFCE64);
    }
    draw.fill([x - 1., y - 1., 2., 2.], 0xFF_FFCE64);
    let _ = draw.pop_clip();
}

pub(crate) fn render_gui_post(host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
    let draw = &mut *event.draw;
    let [width, height] = draw.size();
    let tr = |key| label(host, key);
    let mobile = crate::touch::visible();
    for (button, pressed) in crate::touch::buttons() {
        let [x, y, w, h] = button.rect;
        // Inset the face inside the finger target. The opaque contrast behind
        // the label keeps it legible over map annotations and chat.
        let (x, y, w, h) = (
            width * x + 1.,
            height * y + 1.,
            width * w - 2.,
            height * h - 2.,
        );
        let accent = match button.label {
            _ if pressed => 0xFF_60F1DA,
            "exit" | "brake" => 0xFF_F08B71,
            "enter" | "land" => 0xFF_66D8C2,
            _ => 0xCC_D2DFEF,
        };
        let bg = if pressed { 0xF0_155651 } else { 0xDE_101923 };
        let lift = if pressed { 1. } else { 0. };
        draw.fill([x + 1., y + lift, w - 2., h - lift], bg);
        draw.fill([x, y + 1. + lift, 1., h - 2. - lift], accent);
        draw.fill([x + w - 1., y + 1. + lift, 1., h - 2. - lift], accent);
        draw.fill([x + 1., y + lift, w - 2., 1.], accent);
        draw.fill(
            [x + 1., y + h - 2., w - 2., 2.],
            if pressed { accent } else { 0xBB_536473 },
        );
        let text = tr(button.label);
        let tx = x + (w - draw.text_width(&text)) * 0.5;
        draw.text(&text, [tx, y + (h - 8.) * 0.5 + lift], 0xFF_F6FAFF, true);
    }
    let Some(id) = solid::local_pilot_vessel_id() else {
        if let Some((count, mass, limited)) = crate::glue::status(host.dimension()) {
            let label = |name: &str| {
                let key = format!("tachyon_aeronautics.smart.{name}");
                host.translate(&key).unwrap_or(key)
            };
            let title = label("summary")
                .replacen("%s", &count.to_string(), 1)
                .replacen("%s", &mass.to_string(), 1);
            let keys = label(if limited {
                "limit"
            } else if count < 2 {
                "single"
            } else {
                "keys"
            });
            let w = (draw.text_width(&title).max(draw.text_width(&keys)) + 16.).min(width - 4.);
            let y = (height - 90.).max(2.);
            let color = if limited || count < 2 {
                0xFFFF7783
            } else {
                0xFF57F3CE
            };
            crate::ui::draw_box(draw, [(width - w) * 0.5, y, w, 28.], 0xE0162027, color);
            centered(draw, &title, y + 5., color);
            centered(draw, &keys, y + 16., 0xFFFFDD8D);
        } else if let Some((grab_id, count)) = solid::local_grab_info() {
            let title = tr("staff")
                .replacen("%s", &grab_id.to_string(), 1)
                .replacen("%s", &count.to_string(), 1);
            let keys = tr("staff_keys");
            let w = (draw.text_width(&title).max(draw.text_width(&keys)) + 16.).min(width - 4.);
            let y = (height - 86.).max(2.);
            crate::ui::draw_box(
                draw,
                [(width - w) * 0.5, y, w, 28.],
                0xD8_131B24,
                0xFF_64D4FF,
            );
            centered(draw, &title, y + 5., 0xFF_83DDFF);
            centered(draw, &keys, y + 16., 0xFF_E6F7FF);
        }
        return;
    };
    let Some(s) = solid::instruments(id, host.dimension()) else {
        return;
    };
    let t = &s.telemetry;
    let mode = tr(if t.grounded { "ground" } else { "air" });
    let braking = crate::BRAKING.load(std::sync::atomic::Ordering::Relaxed);
    let thrust = if braking {
        tr("brake")
    } else {
        format!("{} {:+.0}%", tr("throttle"), t.throttle * 100.)
    };
    let status = format!(
        "{mode}  {:.1} m/s  {} {:.0} m  {thrust}",
        t.speed_mps,
        tr("alt"),
        t.altitude
    );
    let drive = match s.drive {
        Some(r) => format!(
            "{:+.0} RPM   {:.0}/{:.0} SU{}",
            r.rpm,
            r.stress,
            r.capacity,
            if r.stalled {
                format!("   {}", tr("stalled"))
            } else {
                String::new()
            }
        ),
        None => format!("{}   {:+.0} RPM", tr("manual"), s.engine_rpm),
    };
    let power = format!("{drive}   {} {}/15", tr("burner"), s.heat);
    let status_width = draw.text_width(&status);
    let margin = horizon_margin(width, status_width, draw.text_width(&power));
    let lift = format!("  {} {:.0}%", tr("lift"), t.lift_ratio * 100.);
    let status = if status_width + draw.text_width(&lift) + margin + 16. <= width - 4. {
        status + &lift
    } else {
        status
    };
    let mut lines = vec![status, power];
    if !mobile && height >= 165. {
        for key in ["keys", "axes"] {
            let mut line = String::new();
            for group in tr(key).split("  ").map(str::trim).filter(|s| !s.is_empty()) {
                if !line.is_empty() && draw.text_width(&format!("{line}  {group}")) + 16. > width {
                    lines.push(std::mem::take(&mut line));
                }
                if !line.is_empty() {
                    line.push_str("  ");
                }
                line.push_str(group);
            }
            lines.push(line);
        }
    }
    let inset = |row| if row < 2 { margin } else { 0. };
    let widest = lines
        .iter()
        .enumerate()
        .map(|(i, line)| draw.text_width(line) + inset(i))
        .fold(0., f32::max);
    let w = (widest + 16.).min(width - 4.);
    let h = 11. * lines.len() as f32 + 11.;
    let x = (width - w) * 0.5;
    let y = if mobile {
        (height * 0.27 - h).clamp(1., 24.)
    } else {
        5.
    };
    let warn = s.drive.is_some_and(|r| r.stalled);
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
            0 if braking => 0xFF_FFA57F,
            0 => 0xFF_FFF0CB,
            1 if warn => 0xFF_FF876F,
            1 => 0xFF_8BE3F9,
            _ => 0xFF_DFD7C4,
        };
        let tx = ((width + inset(i) - draw.text_width(line)) * 0.5).max(2.);
        draw.text(line, [tx, y + 5. + i as f32 * 11.], color, true);
    }
    let half = (w - 22.) / 2.;
    let bar_y = y + h - 5.;
    for (left, fraction, color) in [
        (
            x + 8.,
            t.lift_ratio as f32 / 1.5,
            if t.lift_ratio >= 1. {
                0xFF_6BD17D
            } else {
                0xFF_D6A64A
            },
        ),
        (x + half + 14., f32::from(s.heat) / 15., 0xFF_F78832),
    ] {
        draw.fill([left, bar_y, half, 2.], 0xFF_514B3E);
        draw.fill([left, bar_y, half * fraction.clamp(0., 1.), 2.], color);
    }
}

#[test]
fn horizon_tracks_pitch_bank_and_inversion_without_widening_a_full_panel() {
    let centre = [18., 14.];
    let [a, b, _, d] = horizon_bands(centre, 0., 0.)[0];
    assert_eq!((a[1], b[1]), (14., 14.));
    assert!(d[1] > a[1]);
    let [a, b, ..] = horizon_bands(centre, 12., 0.)[0];
    assert_eq!((a[1], b[1]), (17., 17.));
    let [a, b, ..] = horizon_bands(centre, 0., 30.)[0];
    assert!(a[1] > 14. && b[1] < 14.);
    let [a, _, _, d] = horizon_bands(centre, 0., 180.)[0];
    assert!(d[1] < a[1]);
    assert_eq!(horizon_margin(320., 256., 250.), 26.);
    assert_eq!(horizon_margin(320., 280., 250.), 0.);
    assert_eq!(horizon_margin(320., 250., 280.), 0.);
}

#[test]
fn smart_rotor_tilt_matches_the_mounted_axis_for_both_blade_models() {
    use aeronautics_physics::{BlockCell, Facing, quat_from_euler};
    let q = quat_from_euler(0.6, 0., 0.3);
    let mut block = crate::net::render_blocks_from(&[BlockCell::new(
        [0; 3],
        "aeronautics:smart_propeller",
        Facing::Up,
    )])
    .remove(0);
    for reversed in [false, true] {
        block.state = Some(format!(
            "aeronautics:smart_propeller[axis=x,ceiling=false,reversed={reversed}]"
        ));
        let tilt = smart_hinge(&block, q).unwrap();
        let up = q_rotate(q, q_rotate(tilt, [0., 1., 0.]));
        assert!((up[1] - 1.).abs() < 1e-9);
        assert_eq!(
            rotor_models(&block).unwrap().1.ends_with("_reversed"),
            reversed
        );
    }
    block.state = Some("aeronautics:smart_propeller[axis=z,ceiling=false]".into());
    assert_eq!(
        smart_hinge(&block, q),
        Some(aeronautics_physics::IDENTITY_QUAT)
    );
    block.block_id = "aeronautics:wooden_propeller".into();
    assert_eq!(smart_hinge(&block, q), None);
}
