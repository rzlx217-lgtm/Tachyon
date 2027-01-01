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

pub(crate) mod borehead;
pub(crate) mod dock;
mod engine;
mod flight;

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
    Some(aeronautics_physics::aero::smart_mount_tilt(
        up,
        block.facing,
        axis_x,
    ))
}

use crate::{
    CANNON,
    net::{CannonState, CannonVisual},
};
use std::sync::Arc;
pub const CANNON_BARREL: &str = "aeronautics:block/mounted_potato_cannon/partials/barrel";
pub const CANNON_BELLOW: &str = "aeronautics:block/mounted_potato_cannon/partials/bellow";
pub const CANNON_COG: &str = "aeronautics:block/mounted_potato_cannon/partials/cog";
const CANNON_BASES: [&str; 4] = [
    "aeronautics:block/mounted_potato_cannon/tachyon_base_block_horizontal",
    "aeronautics:block/mounted_potato_cannon/tachyon_base_block_horizontal_powered",
    "aeronautics:block/mounted_potato_cannon/tachyon_base_block_vertical",
    "aeronautics:block/mounted_potato_cannon/tachyon_base_block_vertical_powered",
];
const CANNON_PARTS: [&str; 3] = [CANNON_BARREL, CANNON_BELLOW, CANNON_COG];

fn block_property<'a>(block: &'a crate::net::RenderBlock, name: &str) -> Option<&'a str> {
    block
        .state
        .as_deref()?
        .split_once('[')?
        .1
        .trim_end_matches(']')
        .split(',')
        .find_map(|property| {
            let (key, value) = property.split_once('=')?;
            (key == name).then_some(value)
        })
}

fn cannon_vertical(block: &crate::net::RenderBlock) -> Option<bool> {
    let facing = block_property(block, "facing").unwrap_or_else(|| block.facing.as_str());
    let along_first = block_property(block, "axis_along_first") == Some("true");
    let vertical = match facing {
        "east" | "west" => along_first,
        "north" | "south" => !along_first,
        "up" | "down" => false,
        _ => return None,
    };
    Some(vertical)
}

/// The stripped static model that matches the cannon's state variant.
pub fn cannon_base_model(block: &crate::net::RenderBlock) -> Option<&'static str> {
    if block.block_id != CANNON {
        return None;
    }
    let vertical = cannon_vertical(block)?;
    let powered = block_property(block, "powered") == Some("true");
    Some(match (vertical, powered) {
        (false, false) => CANNON_BASES[0],
        (false, true) => CANNON_BASES[1],
        (true, false) => CANNON_BASES[2],
        (true, true) => CANNON_BASES[3],
    })
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CannonCog {
    angle: f32,
    speed: f32,
    step: f32,
    last_timer: Option<u8>,
}

impl CannonCog {
    pub(crate) fn tick(&mut self, visual: &CannonVisual, rpm: f32) {
        // MountedPotatoCannonBlockEntity.tick advances the cog before applying
        // the firing kick. An unchanged packet must not kick it twice.
        let target = 32. * (1. - (-rpm.abs() / 32.).exp()) * 0.3;
        self.speed += (target - self.speed) * 0.3;
        self.step = self.speed;
        self.angle = (self.angle + self.step).rem_euclid(360.);
        let timer = visual.barrel_timer;
        if self.last_timer != Some(timer)
            && ((visual.state == CannonState::Firing && timer > 0)
                || (timer == 3 && self.last_timer == Some(2)))
        {
            self.speed = f32::from(timer) * 75.;
        }
        self.last_timer = Some(timer);
    }
}

pub(crate) fn same_mounts(a: &[CannonVisual], b: &[CannonVisual]) -> bool {
    a.iter()
        .map(|c| c.block_index)
        .eq(b.iter().map(|c| c.block_index))
}

#[derive(Clone, Debug, Default)]
pub(crate) struct CannonFrame {
    visuals: Arc<Vec<CannonVisual>>,
    cogs: Arc<Vec<CannonCog>>,
}

impl CannonFrame {
    pub(crate) fn new(visuals: &Arc<Vec<CannonVisual>>, cogs: &Arc<Vec<CannonCog>>) -> Self {
        Self {
            visuals: Arc::clone(visuals),
            cogs: Arc::clone(cogs),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CannonAnimation<'a> {
    pub barrel_offset: f32,
    pub bellow_offset: f32,
    pub cog_angle: f32,
    pub roll: f32,
    pub ammo: Option<&'a str>,
    pub item_offset: f32,
    pub item_rotation: i32,
}

impl solid::RenderVessel {
    pub fn cannon_animation(
        &self,
        index: usize,
        drive: Option<crate::net::DriveReading>,
        partial: f32,
    ) -> Option<CannonAnimation<'_>> {
        let block = self.blocks.get(index)?;
        if block.block_id != CANNON {
            return None;
        }
        let visual = self
            .cannons
            .visuals
            .binary_search_by_key(&(index as u16), |c| c.block_index)
            .ok()
            .map(|i| (&self.cannons.visuals[i], self.cannons.cogs[i]));
        Some(cannon_animation(block, drive, partial, visual))
    }
}

fn cannon_animation<'a>(
    block: &crate::net::RenderBlock,
    drive: Option<crate::net::DriveReading>,
    partial: f32,
    visual: Option<(&'a CannonVisual, CannonCog)>,
) -> CannonAnimation<'a> {
    let blocked = block_property(block, "blocked") == Some("true");
    let vertical = cannon_vertical(block).unwrap_or(false);
    let mut result = CannonAnimation {
        barrel_offset: if blocked { -0.5 } else { 0. },
        bellow_offset: -0.15,
        cog_angle: drive.map_or(0., |r| r.rotation(partial)),
        roll: if vertical {
            std::f32::consts::FRAC_PI_2
        } else {
            0.
        },
        ammo: None,
        item_offset: 0.,
        item_rotation: 0,
    };
    let Some((v, cog)) = visual else {
        return result;
    };
    let t = partial.clamp(0., 1.);
    let barrel_time = f32::from(v.barrel_timer) - 1. + t;
    if !blocked {
        let x = f64::from((barrel_time - 0.5).max(0.));
        result.barrel_offset = (-0.375 * x * (1. - x).exp()) as f32;
        result.item_offset = 0.8 * (1. - (-0.25 * (f32::from(v.item_timer) + t)).exp());
    } else if v.blocked_length > 0. {
        result.barrel_offset = -0.5 * v.blocked_length;
    }
    let distance = match v.state {
        CannonState::Firing => 0.25 + 0.75 * barrel_time,
        CannonState::Charged => 0.,
        CannonState::Charging => {
            let step = v
                .ammo
                .as_deref()
                .and_then(create_kinetics::rules::potato_cannon::type_for)
                .map_or(0., |kind| {
                    drive.map_or(0., |d| d.rpm.abs()) / (64. * kind.reload_ticks.max(1) as f32)
                });
            1. - (v.charge + step * t)
        }
    };
    result.bellow_offset = -0.15 * distance.clamp(0., 1.);
    result.cog_angle = (cog.angle - (1. - t) * cog.step).to_radians();
    result.ammo = v.ammo.as_deref();
    result.item_rotation = v.item_rotation;
    result
}

const INDUCTOR_INDICATOR: &str = "simulated:block/redstone_inductor/redstone_indicator";

const STANDALONE_MODELS: [&str; 10] = [
    borehead::TOP,
    borehead::WHEEL_MODEL,
    crate::assembler::BASE,
    crate::assembler::LEVER,
    SMART_HINGE,
    BURNER_FIRE,
    ACTIVE_ASSEMBLER,
    crate::rope::MODEL,
    crate::rope::KNOT,
    INDUCTOR_INDICATOR,
];

static MODELS: LazyLock<Mutex<HashMap<&'static str, ModelRef>>> = LazyLock::new(Mutex::default);

pub(crate) fn register_models(event: &mut StandaloneModelsEvent<'_>) {
    for id in STANDALONE_MODELS
        .into_iter()
        .chain(engine::models())
        .chain(dock::MODELS)
        .chain(dock::MAIN)
        .chain(CANNON_BASES)
        .chain(CANNON_PARTS)
        .chain(
            ROTORS
                .into_iter()
                .flat_map(|(_, base, rotor, reversed)| [base, rotor, reversed]),
        )
    {
        let s = id.to_owned();
        if !event.models.contains(&s) {
            event.models.push(s);
        }
    }
}

pub(crate) fn on_models_baked(host: &mut dyn ClientHost) {
    let mut resolved = HashMap::new();
    for name in STANDALONE_MODELS
        .into_iter()
        .chain(engine::models())
        .chain(dock::MODELS)
    {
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

fn inductor_signal_color(signal: u8) -> u32 {
    let power = f32::from(signal.min(15)) / 15.0;
    let red = power * 0.6 + if power > 0.0 { 0.4 } else { 0.3 };
    let green = (power * power * 0.7 - 0.5).max(0.0);
    let blue = (power * power * 0.6 - 0.7).max(0.0);
    0xFF00_0000
        | ((red * 255.0) as u32) << 16
        | ((green * 255.0) as u32) << 8
        | (blue * 255.0) as u32
}

fn horizontal_rotation(facing: aeronautics_physics::Facing) -> Quat {
    let yaw = match facing {
        aeronautics_physics::Facing::North => 0.0,
        aeronautics_physics::Facing::East => -std::f64::consts::FRAC_PI_2,
        aeronautics_physics::Facing::South => std::f64::consts::PI,
        aeronautics_physics::Facing::West => std::f64::consts::FRAC_PI_2,
        aeronautics_physics::Facing::Up | aeronautics_physics::Facing::Down => 0.0,
    };
    aeronautics_physics::math::quat_from_euler(yaw, 0.0, 0.0)
}
pub(crate) fn draw_animated_parts(
    host: &dyn ClientHost,
    event: &mut SubmitCustomGeometryEvent<'_>,
) {
    let vessels = solid::render_vessels(host.dimension(), f64::from(event.view.partial_tick));
    crate::inductor_panel::draw(host, event, &vessels);
    let aim = crate::guide::aim(host, &vessels);
    let spring = crate::spring::draw(host, event, &vessels, aim);
    let [rope_model, knot] = {
        let models = MODELS.lock().unwrap_or_else(PoisonError::into_inner);
        [crate::rope::MODEL, crate::rope::KNOT].map(|id| models.get(id).copied())
    };
    let rope = crate::rope::draw(host, event, &vessels, rope_model, knot, aim);
    crate::guide::publish(spring.or(rope));
    crate::plunger::draw(host, event, &vessels);
    let heat = crate::fx::engine::heat_frames(host.dimension(), event.view.partial_tick);
    let mut clamps = dock::frames(host.dimension(), event.view.partial_tick);
    crate::fx::burner::add_ground_docks(host.dimension(), &mut clamps);
    if vessels.is_empty() && heat.is_empty() && clamps.is_empty() {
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

    engine::ground(host, &heat, &mut by_model);
    if dock::MODELS.iter().all(|name| models.contains_key(name)) {
        dock::draw(host, &vessels, &clamps, event.view.camera, &mut by_model);
    }
    for vessel in &vessels {
        if (models.contains_key(borehead::TOP) || models.contains_key(borehead::WHEEL_MODEL))
            && let Some(cutters) = solid::render_cutters(vessel)
        {
            let level = host.level(host.dimension());
            cutters.draw(vessel, event.view.partial_tick, &mut by_model, |pos| {
                let read = |layer| {
                    level
                        .and_then(|level| level.brightness(host, layer, pos))
                        .unwrap_or(0)
                        .clamp(0, 15) as u8
                };
                (
                    read(mod_api::LightLayer::Block),
                    read(mod_api::LightLayer::Sky),
                )
            });
        }
        for b in vessel.blocks.iter() {
            if !heat.is_empty()
                && let Some(&frame) = heat.get(&(vessel.id, b.local))
                && crate::server::portable_engine::handles(&b.block_id)
            {
                let origin = solid::to_world(
                    vessel.position,
                    vessel.orientation,
                    vessel.center_of_mass,
                    b.local.map(|n| f64::from(n) + 0.5),
                );
                engine::draw(&mut by_model, frame, origin, vessel.orientation, b.facing);
            }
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
            if b.block_id == crate::server::inductor::BLOCK
                && let Some(signal) = b.inductor_signal
                && models.contains_key(INDUCTOR_INDICATOR)
            {
                let local = [
                    f64::from(b.local[0]) + 0.5,
                    f64::from(b.local[1]) + 0.5,
                    f64::from(b.local[2]) + 0.5,
                ];
                let origin = solid::to_world(
                    vessel.position,
                    vessel.orientation,
                    vessel.center_of_mass,
                    local,
                );
                let rotation = aeronautics_physics::math::quat_mul(
                    vessel.orientation,
                    horizontal_rotation(b.facing),
                );
                by_model
                    .entry(INDUCTOR_INDICATOR)
                    .or_default()
                    .push(ModelInstance::new(
                        origin,
                        centered_transform(rotation, 1.0),
                        inductor_signal_color(signal),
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

pub(crate) fn help_panel(
    draw: &mut dyn mod_api::DrawContext,
    title: &str,
    detail: &str,
    color: u32,
    top: f32,
) {
    let [width, height] = draw.size();
    let available = width - 20.;
    if available < 16. || height < 28. {
        return;
    }
    let mut lines = Vec::new();
    for (text, ink) in [(title, color), (detail, 0xFFFFDD8D)] {
        let mut line = String::new();
        for word in text.split_whitespace() {
            if !line.is_empty() && draw.text_width(&format!("{line} {word}")) > available {
                lines.push((std::mem::take(&mut line), ink));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            if draw.text_width(word) <= available {
                line.push_str(word);
            } else {
                for ch in word.chars() {
                    if draw.text_width(&format!("{line}{ch}")) > available {
                        lines.push((std::mem::take(&mut line), ink));
                    }
                    line.push(ch);
                }
            }
        }
        if !line.is_empty() {
            lines.push((line, ink));
        }
    }
    lines.truncate(((height * 0.5 - 16.) / 11.).max(1.) as usize);
    let w = lines
        .iter()
        .map(|(line, _)| draw.text_width(line))
        .fold(0., f32::max)
        + 16.;
    let h = lines.len() as f32 * 11. + 6.;
    let y = (top - (h - 28.).max(0.)).max(2.);
    crate::ui::draw_box(draw, [(width - w) * 0.5, y, w, h], 0xE0162027, color);
    for (i, (line, ink)) in lines.iter().enumerate() {
        centered(draw, line, y + 5. + 11. * i as f32, *ink);
    }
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
    let tr = |key: &str| label(host, key);
    let mobile = crate::touch::visible();
    let stick = crate::touch::flight_stick();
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
        if let Some([dx, dy]) = stick {
            let cx = x + w * 0.5;
            let cy = y + h * 0.5;
            let capsule = |draw: &mut dyn mod_api::DrawContext,
                           x: f32,
                           y: f32,
                           w: f32,
                           h: f32,
                           color: u32| {
                let r = h.min(w) * 0.5;
                let point = |angle: f32| {
                    [
                        x + w * 0.5
                            + angle.cos() * r
                            + if angle.cos() >= 0. {
                                w * 0.5 - r
                            } else {
                                r - w * 0.5
                            },
                        y + h * 0.5 + angle.sin() * r,
                    ]
                };
                for i in 0..12 {
                    let t = i as f32 * std::f32::consts::PI / 6.;
                    draw.quad(
                        [
                            [x + w * 0.5, y + h * 0.5],
                            point(t),
                            point(t + std::f32::consts::PI / 12.),
                            point(t + std::f32::consts::PI / 6.),
                        ],
                        color,
                    );
                }
            };
            if matches!(button.label, "forward" | "pro") {
                let d = w.min(h);
                capsule(draw, cx - d / 2., cy - d / 2., d, d, 0xaa101923);
                draw.fill([cx - d * 0.38, cy, d * 0.76, 1.], 0x996d8495);
                draw.fill([cx, cy - d * 0.38, 1., d * 0.76], 0x996d8495);
                let radius = d * 0.14;
                capsule(
                    draw,
                    cx - radius - dx * d * 0.32,
                    cy - radius - dy * d * 0.32,
                    radius * 2.,
                    radius * 2.,
                    accent,
                );
                if button.label == "pro" {
                    for (key, tx, ty) in [
                        ("pro", cx, y),
                        ("retro", cx, y + h - 8.),
                        ("normal", x + 5., cy - 4.),
                        ("anti", x + w - 5., cy - 4.),
                    ] {
                        let text = tr(key);
                        draw.text(
                            &text,
                            [tx - draw.text_width(&text) * 0.5, ty],
                            0xffd5e4ea,
                            true,
                        );
                    }
                }
                continue;
            }
            if matches!(button.label, "more" | "less" | "out" | "in") {
                draw.fill([cx - 1., y - 1., 2., h + 2.], accent);
                for i in 0..4 {
                    draw.fill([x + 1., y + h * i as f32 / 4., 4., 1.], accent);
                }
            }
            capsule(
                draw,
                x,
                y,
                w,
                h,
                if button.label == "abort" {
                    0xffd58c6a
                } else {
                    accent
                },
            );
            capsule(draw, x + 1., y + 1., w - 2., h - 2., bg);
            let text = tr(button.label);
            draw.text(
                &text,
                [cx - draw.text_width(&text) * 0.5, cy - 4.],
                0xfff6faff,
                true,
            );
            continue;
        }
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
        crate::guide::draw(host, draw);
        crate::inductor_panel::hud(host, draw);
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
            let color = if limited || count < 2 {
                0xFFFF7783
            } else {
                0xFF57F3CE
            };
            help_panel(draw, &title, &keys, color, height - 90.);
        } else if let Some((grab_id, count)) = solid::local_grab_info() {
            let title = tr("staff")
                .replacen("%s", &grab_id.to_string(), 1)
                .replacen("%s", &count.to_string(), 1);
            let keys = tr("staff_keys");
            help_panel(draw, &title, &keys, 0xFF_83DDFF, height - 86.);
        }
        return;
    };
    let Some(s) = solid::instruments(id, host.dimension()) else {
        return;
    };
    let braking = crate::BRAKING.load(std::sync::atomic::Ordering::Relaxed);
    let hold = crate::throttle_hold().steps;
    flight::panel(draw, &s, mobile, braking, hold, tr);
    if let Some(rocket) = s.rocket
        && let Some(blocks) = solid::flight_blocks(id)
    {
        flight::projection(draw, &blocks, rocket, mobile);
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
fn cannon_model_and_animation_follow_all_mount_axes_and_live_drive_state() {
    use crate::net::DriveReading;
    use aeronautics_physics::{BlockCell, Facing};

    let states = [
        (Facing::North, false, true),
        (Facing::North, true, false),
        (Facing::South, false, true),
        (Facing::South, true, false),
        (Facing::East, false, false),
        (Facing::East, true, true),
        (Facing::West, false, false),
        (Facing::West, true, true),
        (Facing::Up, false, false),
        (Facing::Up, true, false),
        (Facing::Down, false, false),
        (Facing::Down, true, false),
    ];
    for (facing, along_first, vertical) in states {
        for powered in [false, true] {
            let block = crate::net::render_blocks_from(&[BlockCell::new([0; 3], CANNON, facing)])
                .into_iter()
                .next()
                .unwrap();
            let block = crate::net::RenderBlock {
                state: Some(format!(
                    "{CANNON}[axis_along_first={along_first},blocked=false,facing={},powered={powered}]",
                    facing.as_str(),
                )),
                ..block
            };
            let model = cannon_base_model(&block).unwrap();
            assert_eq!(
                model.contains("_vertical"),
                vertical,
                "{facing:?} {along_first}"
            );
            assert_eq!(model.ends_with("_powered"), powered);
            assert_eq!(
                cannon_animation(&block, None, 0., None).roll.to_degrees(),
                if vertical { 90. } else { 0. }
            );
        }
    }

    let make = |blocked| {
        let block =
            crate::net::render_blocks_from(&[BlockCell::new([0; 3], CANNON, Facing::South)])
                .into_iter()
                .next()
                .unwrap();
        crate::net::RenderBlock {
            state: Some(format!(
                "{CANNON}[axis_along_first=false,blocked={blocked},facing=south,powered=false]"
            )),
            ..block
        }
    };
    let reading = DriveReading {
        rpm: 120.0,
        angle: 0.25,
        ..DriveReading::default()
    };
    let open = cannon_animation(&make(false), Some(reading), 0.5, None);
    let blocked = cannon_animation(&make(true), Some(reading), 0.5, None);
    assert_eq!(open.barrel_offset, 0.0);
    assert_eq!(blocked.barrel_offset, -0.5);
    assert_eq!(open.bellow_offset, -0.15);
    let expected_cog = 0.25 + 120.0 * 0.5 * std::f32::consts::TAU / 1200.0;
    assert!((open.cog_angle - expected_cog).abs() < 1e-6);
    assert_eq!(blocked.cog_angle, open.cog_angle);
    let v = CannonVisual {
        block_index: 0,
        charge: 0.5,
        barrel_timer: 100,
        state: CannonState::Charging,
        blocked_length: 0.6875,
        item_timer: 4,
        item_rotation: 37,
        ammo: Some("minecraft:potato".into()),
    };
    let mut cog = CannonCog::default();
    cog.tick(&v, -64.);
    let drive = Some(DriveReading {
        rpm: -64.,
        ..Default::default()
    });
    let frame = cannon_animation(&make(false), drive, 0.5, Some((&v, cog)));
    assert!((frame.bellow_offset + 0.07).abs() < 1e-6);
    assert!((frame.item_offset - 0.540278).abs() < 1e-6);
    assert!((frame.cog_angle.to_degrees() - 1.245117).abs() < 1e-5);
    let stopped = cannon_animation(&make(true), drive, 0.5, Some((&v, cog)));
    assert_eq!(stopped.item_offset, 0.);
    assert_eq!(stopped.barrel_offset, -0.34375);
}

#[test]
fn inductor_indicator_tint_and_facing_match_vanilla_redstone_power() {
    use aeronautics_physics::Facing;

    assert_eq!(inductor_signal_color(0), 0xFF4C_0000);
    assert_eq!(inductor_signal_color(15), 0xFFFF_3200);
    let colors: Vec<_> = (0..=15).map(inductor_signal_color).collect();
    assert!(colors.windows(2).all(|pair| {
        let [a, b] = pair else { unreachable!() };
        let channel = |color: u32, shift: u32| (color >> shift) & 0xFFu32;
        channel(*b, 16) > channel(*a, 16)
            && channel(*b, 8) >= channel(*a, 8)
            && channel(*b, 0) >= channel(*a, 0)
    }));
    assert_eq!(inductor_signal_color(16), inductor_signal_color(15));
    for (facing, expected) in [
        (Facing::North, [0.0, 0.0, -1.0]),
        (Facing::East, [1.0, 0.0, 0.0]),
        (Facing::South, [0.0, 0.0, 1.0]),
        (Facing::West, [-1.0, 0.0, 0.0]),
    ] {
        let actual = q_rotate(horizontal_rotation(facing), [0.0, 0.0, -1.0]);
        assert!(
            actual
                .iter()
                .zip(expected)
                .all(|(a, e)| (a - e).abs() < 1e-9),
            "{facing:?}: {actual:?}"
        );
    }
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
