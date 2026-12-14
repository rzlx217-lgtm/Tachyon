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
const PROPELLER_SMART: &str = "aeronautics:block/smart_propeller/propeller";
const PROPELLER_PLATE: &str = "aeronautics:block/propeller_bearing/bearing_plate";
const PROPELLER_GYRO_PLATE: &str =
    "aeronautics:block/gyroscopic_propeller_bearing/metal_bearing_plate";
const BURNER_FIRE: &str = "aeronautics:block/adjustable_burner/fire";
pub const ACTIVE_ASSEMBLER: &str = "simulated:block/physics_assembler/tachyon_active";

const ROTORS: [(&str, &str, &str, &str); 5] = [
    ("aeronautics:wooden_propeller", "aeronautics:block/wooden_propeller/tachyon_base",
        PROPELLER_WOOD, "aeronautics:block/wooden_propeller/propeller_reversed"),
    ("aeronautics:andesite_propeller", "aeronautics:block/andesite_propeller/tachyon_base",
        PROPELLER_ANDESITE, "aeronautics:block/andesite_propeller/propeller_reversed"),
    ("aeronautics:smart_propeller", "aeronautics:block/smart_propeller/tachyon_base",
        PROPELLER_SMART, "aeronautics:block/smart_propeller/propeller_reversed"),
    ("aeronautics:propeller_bearing", "aeronautics:block/propeller_bearing/tachyon_base",
        PROPELLER_PLATE, PROPELLER_PLATE),
    ("aeronautics:gyroscopic_propeller_bearing", "aeronautics:block/gyroscopic_propeller_bearing/tachyon_base",
        PROPELLER_GYRO_PLATE, PROPELLER_GYRO_PLATE),
];

pub(crate) fn rotor_id(id: &str) -> bool {
    ROTORS.iter().any(|r| r.0 == id)
}

pub fn rotor_models(block: &crate::net::RenderBlock) -> Option<(&'static str, &'static str)> {
    let &(_, base, normal, reversed) = ROTORS.iter().find(|r| r.0 == block.block_id)?;
    let flipped = block.state.as_deref().is_some_and(|s| s.contains("reversed=true"));
    Some((base, if flipped { reversed } else { normal }))
}

const STANDALONE_MODELS: [&str; 2] = [
    BURNER_FIRE,
    ACTIVE_ASSEMBLER,
];

static MODELS: LazyLock<Mutex<HashMap<&'static str, ModelRef>>> = LazyLock::new(Mutex::default);

pub(crate) fn register_models(event: &mut StandaloneModelsEvent<'_>) {
    for id in STANDALONE_MODELS.into_iter().chain(ROTORS.into_iter().flat_map(|(_, base, rotor, reversed)| [base, rotor, reversed])) {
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
        [c0[0] as f32 * scale, c1[0] as f32 * scale, c2[0] as f32 * scale],
        [c0[1] as f32 * scale, c1[1] as f32 * scale, c2[1] as f32 * scale],
        [c0[2] as f32 * scale, c1[2] as f32 * scale, c2[2] as f32 * scale],
    ];
    let t = [0, 1, 2].map(|r| -0.5 * (m[r][0] + m[r][1] + m[r][2]));
    [
        m[0][0], m[0][1], m[0][2], t[0],
        m[1][0], m[1][1], m[1][2], t[1],
        m[2][0], m[2][1], m[2][2], t[2],
    ]
}

pub(crate) fn draw_animated_parts(
    host: &dyn ClientHost,
    event: &mut SubmitCustomGeometryEvent<'_>,
) {
    let vessels = solid::render_vessels(host.dimension(), f64::from(event.view.partial_tick));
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
                by_model.entry(BURNER_FIRE).or_default().push(ModelInstance::new(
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

pub(crate) fn render_gui_post(host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
    let Some(pilot_id) = solid::local_pilot_vessel_id() else {
        if let Some((grab_id, count)) = solid::local_grab_info() {
            let line = format!(
                "PHYSICS STAFF | #{grab_id} ({count} blok) | Tap: Lepas | Pukul: Lempar | Jongkok+Tap: Pasang"
            );
            let [screen_w, screen_h] = event.draw.size();
            let box_w = 372.0_f32.min((screen_w - 24.0).max(210.0));
            let box_h = 20.0;
            let x0 = (screen_w - box_w) * 0.5;
            let y0 = (screen_h - 68.0).max(48.0);
            event.draw.fill([x0, y0, box_w, box_h], 0xD8_131B24);
            event.draw.fill([x0, y0, box_w, 1.0], 0xFF_64D4FF);
            event.draw.fill([x0, y0 + box_h - 1.0, box_w, 1.0], 0xFF_64D4FF);
            event.draw.fill([x0, y0, 1.0, box_h], 0xFF_64D4FF);
            event.draw.fill([x0 + box_w - 1.0, y0, 1.0, box_h], 0xFF_64D4FF);
            let tw = event.draw.text_width(&line);
            let tx = (x0 + (box_w - tw) * 0.5).max(x0 + 6.0);
            event.draw.text(&line, [tx, y0 + 5.0], 0xFF_E6F7FF, true);
        }
        return;
    };
    let vessels = solid::snapshot_for_render(host.dimension());
    let Some(v) = vessels.iter().find(|v| v.snapshot.id == pilot_id) else {
        return;
    };

    let s = &v.snapshot;
    let t = &s.telemetry;
    let mode = if t.grounded { "ROVER" } else { "AIRSHIP" };
    let line = format!(
        "{mode} | ALT {:.1}m | SPD {:.1} m/s | THR {:+.0}% | BRN {}/15 | Shift/V: Keluar",
        t.altitude,
        t.speed_mps,
        t.throttle * 100.0,
        s.burner_heat,
    );

    let [screen_w, screen_h] = event.draw.size();
    let box_w = 340.0_f32.min((screen_w - 32.0).max(200.0));
    let box_h = 22.0;
    let x0 = (screen_w - box_w) * 0.5;
    let y0 = (screen_h - 68.0).max(48.0);

    // `DrawContext::fill` takes `[x, y, width, height]` in GUI pixels.
    event.draw.fill([x0, y0, box_w, box_h], 0xD8_1E1813);
    event.draw.fill([x0, y0, box_w, 1.0], 0xFF_B8924A);
    event.draw.fill([x0, y0 + box_h - 1.0, box_w, 1.0], 0xFF_B8924A);
    event.draw.fill([x0, y0, 1.0, box_h], 0xFF_B8924A);
    event.draw.fill([x0 + box_w - 1.0, y0, 1.0, box_h], 0xFF_B8924A);

    let tw = event.draw.text_width(&line);
    let tx = (x0 + (box_w - tw) * 0.5).max(x0 + 6.0);
    event.draw.text(&line, [tx, y0 + 5.0], 0xFF_F3E7C9, true);

    let bar_pad = 8.0;
    let half_w = ((box_w - bar_pad * 3.0) * 0.5).max(20.0);
    let bar_y = y0 + box_h - 4.0;
    let lift_fill = ((t.lift_ratio / 1.5).clamp(0.0, 1.0) as f32) * half_w;
    let heat_fill = (f32::from(s.burner_heat) / 15.0).clamp(0.0, 1.0) * half_w;

    event.draw.fill([x0 + bar_pad, bar_y, half_w, 2.0], 0x60_3A3024);
    event.draw.fill(
        [x0 + bar_pad, bar_y, lift_fill, 2.0],
        if t.lift_ratio >= 1.0 { 0xFF_6BD17D } else { 0xFF_D6A64A },
    );
    let hx = x0 + bar_pad * 2.0 + half_w;
    event.draw.fill([hx, bar_y, half_w, 2.0], 0x60_3A3024);
    event.draw.fill(
        [hx, bar_y, heat_fill, 2.0],
        if s.burner_heat > 10 { 0xFF_64D4FF } else { 0xFF_E67E22 },
    );
}
