//! Server-side particles and positional one-shots. Rotor and burner loops follow each client's vessel poses.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};

use aeronautics_physics::math::{quat_rotate_inv, v_add, v_len, v_len_sq, v_scale, v_sub};
use aeronautics_physics::{BlockRole, RigidContraption, catalog};
use mod_api::{
    ClientHost, LevelRef, ParticleKey, ParticleOptions, Registrar, ServerHost, SoundPlay, SoundRef,
    SoundSource,
};

pub(crate) static FLAME: OnceLock<ParticleKey> = OnceLock::new();
pub(crate) static SOUL_FLAME: OnceLock<ParticleKey> = OnceLock::new();
pub(crate) static SMOKE: OnceLock<ParticleKey> = OnceLock::new();
static CLOUD: OnceLock<ParticleKey> = OnceLock::new();
static END_ROD: OnceLock<ParticleKey> = OnceLock::new();

pub(crate) fn register(r: &mut dyn Registrar) {
    let _ = FLAME.set(r.particle_key("minecraft:flame"));
    let _ = SOUL_FLAME.set(r.particle_key("minecraft:soul_fire_flame"));
    let _ = SMOKE.set(r.particle_key("minecraft:smoke"));
    let _ = CLOUD.set(r.particle_key("minecraft:cloud"));
    let _ = END_ROD.set(r.particle_key("minecraft:end_rod"));
}

fn assembler_event(assemble: bool, success: bool) -> &'static str {
    match (assemble, success) {
        (_, false) => "simulated:block.physics_assembler.fail",
        (true, true) => "simulated:block.physics_assembler.assemble",
        (false, true) => "simulated:block.physics_assembler.disassemble",
    }
}

pub(crate) fn assembler_result(
    host: &mut dyn ServerHost,
    level: LevelRef,
    at: [f64; 3],
    assemble: bool,
    success: bool,
) {
    let _ = level.play_sound(
        host,
        assembler_event(assemble, success),
        at,
        SoundSource::Blocks,
        1.,
        1.,
    );
}

// One audible step per tick, even if several drag samples arrive between frames.
static SLIDER_PITCH: AtomicU32 = AtomicU32::new(0);

pub(crate) fn slider_step(_host: &dyn ClientHost, value: i32, min: i32, max: i32) {
    if max > min {
        let pitch =
            create_kinetics::rules::ui_sounds::hover_pitch(value.clamp(min, max) - min, max - min);
        SLIDER_PITCH.store(pitch.to_bits(), Ordering::Relaxed);
    }
}

const SMALL: &str = "aeronautics:block.propeller_bearing.small_loop";
const LARGE: &str = "aeronautics:block.propeller_bearing.large_loop";
const PERIOD: u8 = 4;
const MAX_LOOPS: usize = 8;
static NEXT: AtomicU8 = AtomicU8::new(0);
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum LoopKey {
    Burner,
    Rotor(u64, u16, bool),
}
static LOOPS: LazyLock<Mutex<HashMap<LoopKey, (Voice, SoundRef)>>> = LazyLock::new(Mutex::default);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Voice {
    at: [f64; 3],
    event: &'static str,
    volume: f32,
    pitch: f32,
}

impl Voice {
    fn rotor(id: &str, rpm: f32, at: [f64; 3], radius: f32, large: bool) -> Option<Self> {
        if !crate::rotor_id(id) || !rpm.is_finite() || rpm.abs() < 1. {
            return None;
        }
        // PropellerBearingSoundInstance mixes the two loops around radius 14
        // with a three-block falloff. Keep the pitch within the mixer range
        // and cap individual voices so a large rotor cannot swamp nearby cues.
        let speed = (rpm.abs() / 64.).min(1.);
        let mix = ((radius - 11.) / 6.).clamp(0., 1.);
        let layer = if large { mix } else { 1. - mix };
        if layer <= 0. {
            return None;
        }
        Some(Self {
            at,
            event: if large { LARGE } else { SMALL },
            volume: layer * speed * speed * (radius * 0.45).min(0.85),
            pitch: (1.6 * speed / (radius / 5.).clamp(1., 5.)).max(0.5),
        })
    }

    fn can_reuse(self, next: Self) -> bool {
        self.event == next.event
            && (self.pitch - next.pitch).abs() < 0.1
            && v_len(v_sub(self.at, next.at)) < 3.
    }
}

/// Match the physics solver's membership rules. Measure the outer blade in the
/// plane perpendicular to the bearing, excluding the one-block axial offset.
fn bearing_radii(blocks: &[crate::net::RenderBlock]) -> HashMap<usize, f32> {
    let grid = blocks
        .iter()
        .enumerate()
        .map(|(i, b)| (i, b.local, b.block_id.as_str(), b.facing));
    aeronautics_physics::aero::sail_rotors(grid)
        .into_iter()
        .map(|(i, members)| {
            let hub = &blocks[i];
            let axis = hub.facing.unit();
            let mut radius = 1_f32;
            for j in members {
                let offset = v_sub(blocks[j].local.map(f64::from), hub.local.map(f64::from));
                radius = radius.max(v_len(v_sub(offset, axis)) as f32 + 0.5);
            }
            (i, radius)
        })
        .collect()
}

fn audible(camera: [f64; 3], vessels: &[crate::solid::RenderVessel]) -> Vec<(LoopKey, Voice)> {
    let mut voices = Vec::new();
    // BalloonBurnerSoundInstance mixes nearby heaters into one ambient loop.
    let mut burner_sum = [0.; 3];
    let mut burner_count = 0_u32;
    let mut intensity = 0_f32;
    for vessel in vessels {
        if vessel.burner_heat > 0 {
            for block in vessel
                .blocks
                .iter()
                .filter(|b| b.block_id == "aeronautics:adjustable_burner")
            {
                let at = crate::solid::to_world(
                    vessel.position,
                    vessel.orientation,
                    vessel.center_of_mass,
                    block.local.map(|n| f64::from(n) + 0.5),
                );
                if v_len_sq(v_sub(at, camera)) < 100. {
                    burner_sum = v_add(burner_sum, at);
                    burner_count += 1;
                    intensity += (4. * f32::from(vessel.burner_heat) / 15.).min(2.);
                }
            }
        }
        let mut radii = None;
        for reading in vessel.drives.iter() {
            let Some(block) = vessel.blocks.get(usize::from(reading.index)) else {
                continue;
            };
            if !crate::rotor_id(&block.block_id) {
                continue;
            }
            let at = crate::solid::to_world(
                vessel.position,
                vessel.orientation,
                vessel.center_of_mass,
                block.local.map(|n| f64::from(n) + 0.5),
            );
            // The 1.3.3 event definitions use an attenuation distance of 48 blocks.
            if v_len(v_sub(at, camera)) > 48. || reading.rpm.abs() < 1. {
                continue;
            }
            let radius = if aeronautics_physics::aero::propeller_bearing(&block.block_id) {
                let sizes = radii.get_or_insert_with(|| bearing_radii(&vessel.blocks));
                sizes
                    .get(&usize::from(reading.index))
                    .copied()
                    .unwrap_or(1.)
            } else {
                1.
            };
            for large in [false, true] {
                if let Some(voice) = Voice::rotor(&block.block_id, reading.rpm, at, radius, large) {
                    voices.push((LoopKey::Rotor(vessel.id, reading.index, large), voice));
                }
            }
        }
    }
    if burner_count > 0 {
        let at = v_scale(burner_sum, 1. / f64::from(burner_count));
        let falloff = (1. - v_len(v_sub(at, camera)) / 10.) as f32;
        voices.push((
            LoopKey::Burner,
            Voice {
                at,
                // The event really is named `head` in the local 1.3.3 manifest.
                event: "aeronautics:block.hot_air_burner.head",
                volume: 0.325 * falloff * intensity / burner_count as f32,
                pitch: 1.,
            },
        ));
    }
    voices.sort_unstable_by(|(ka, a), (kb, b)| {
        v_len(v_sub(a.at, camera))
            .total_cmp(&v_len(v_sub(b.at, camera)))
            .then(ka.cmp(kb))
    });
    voices.truncate(MAX_LOOPS);
    voices
}

fn take_loops() -> HashMap<LoopKey, (Voice, SoundRef)> {
    std::mem::take(&mut *LOOPS.lock().unwrap_or_else(PoisonError::into_inner))
}

pub(crate) fn disconnect(host: &dyn ClientHost) {
    NEXT.store(0, Ordering::Relaxed);
    SLIDER_PITCH.store(0, Ordering::Relaxed);
    for (_, handle) in take_loops().into_values() {
        handle.stop(host);
    }
}

pub(crate) fn client_tick(host: &dyn ClientHost) {
    use create_kinetics::rules::ui_sounds::{HOVER_VOLUME, SCROLL_VALUE};
    let pitch = f32::from_bits(SLIDER_PITCH.swap(0, Ordering::Relaxed));
    if pitch > 0. {
        let tick = SoundPlay::ui(SCROLL_VALUE)
            .with_volume(HOVER_VOLUME)
            .with_pitch(pitch);
        let _ = host.play_local_sound(&tick, 0);
    }
    if NEXT.fetch_add(1, Ordering::Relaxed) % PERIOD != 0 {
        return;
    }
    let Some(camera) = host
        .camera_entity()
        .and_then(|entity| entity.position(host))
    else {
        disconnect(host);
        return;
    };
    let mut playing = take_loops();
    let mut active = HashMap::new();
    let vessels = crate::solid::render_vessels(host.dimension(), 1.);
    for (key, voice) in audible(camera, &vessels) {
        if let Some((old, handle)) = playing.remove(&key) {
            if old.can_reuse(voice) && handle.fade(host, voice.volume, u32::from(PERIOD)) {
                active.insert(key, (old, handle));
                continue;
            }
            // SoundRef can fade a loop but cannot retune or move it in place.
            handle.stop(host);
        }
        let play = SoundPlay::at(voice.event, SoundSource::Ambient, voice.at)
            .with_volume(voice.volume)
            .with_pitch(voice.pitch)
            .looping(0);
        if let Some(handle) = host.play_local_sound(&play, 0) {
            active.insert(key, (voice, handle));
        }
    }
    for (_, handle) in playing.into_values() {
        handle.stop(host);
    }
    *LOOPS.lock().unwrap_or_else(PoisonError::into_inner) = active;
}

/// Emits subtle physics-beam motes around a vessel held by `creative_physics_staff`.
pub(crate) fn tick_grab_fx(
    host: &mut dyn ServerHost,
    level: LevelRef,
    body: &RigidContraption,
    tick: u64,
) {
    if (tick + body.id) % 3 != 0 {
        return;
    }
    if let Some(&key) = END_ROD.get().or_else(|| CLOUD.get()) {
        let cm = body.local_to_world(body.mass.center_of_mass);
        let opts = ParticleOptions::simple(key);
        level.send_particles(host, &opts, None, cm, [0.35, 0.35, 0.35], 0.01, 1);
    }
}

fn wash_origin(body: &RigidContraption, cell: &aeronautics_physics::BlockCell) -> Option<[f64; 3]> {
    let rpm = body
        .blade_rpm(cell.local)
        .or_else(|| body.onboard.drives.get(&cell.local).copied())
        .unwrap_or(body.engine_rpm);
    if rpm.abs() <= 12. {
        return None;
    }
    let up = quat_rotate_inv(body.orientation, [0., 1., 0.]);
    let axis = body
        .gyro_axis(cell.local)
        .unwrap_or_else(|| aeronautics_physics::aero::propeller_axis(cell, up));
    let wash = v_scale(axis, -0.85 * f64::from(rpm.signum()));
    Some(body.local_to_world([0, 1, 2].map(|i| f64::from(cell.local[i]) + 0.5 + wash[i])))
}

/// Use the imported sound alias and vanilla cloud particles for the
/// initial air burst. Vanilla level events carry it to nearby clients.
pub(crate) fn gust(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3], direction: [f64; 3]) {
    let _ = level.play_sound(
        host,
        "aeronautics:entity.gust",
        at,
        SoundSource::Blocks,
        0.65,
        0.35,
    );
    if let Some(&key) = CLOUD.get() {
        let opts = ParticleOptions::simple(key);
        let center = aeronautics_physics::math::v_add(at, v_scale(direction, 0.35));
        level.send_particles(host, &opts, None, center, [0.20; 3], 0.01, 30);
    }
}

/// Emits throttled flames, propeller wash, wheel dust, and ambient burner crackles.
pub(crate) fn tick_vessel_fx(
    host: &mut dyn ServerHost,
    level: LevelRef,
    body: &RigidContraption,
    tick: u64,
) {
    for jet in body.gusts.iter().filter(|jet| jet.first_tick()) {
        gust(
            host,
            level,
            body.local_to_world(jet.center()),
            aeronautics_physics::quat_rotate(body.orientation, jet.outward.unit()),
        );
    }
    if (tick + body.id) % 4 != 0 {
        return;
    }

    let mut burner_count = 0_usize;
    let mut blaze_crackle = (tick + body.id) % 24 == 0;
    let mut prop_count = 0_usize;
    for cell in &body.blocks {
        let role = catalog::classify(&cell.id).role;
        match role {
            BlockRole::Burner if body.burner_heat > 0 && burner_count < 6 => {
                burner_count += 1;
                let world = body.local_to_world([
                    f64::from(cell.local[0]) + 0.5,
                    f64::from(cell.local[1]) + 0.9,
                    f64::from(cell.local[2]) + 0.5,
                ]);
                let flame_key = if body.burner_heat >= 11 {
                    SOUL_FLAME.get().or_else(|| FLAME.get())
                } else {
                    FLAME.get()
                };
                if let Some(&key) = flame_key {
                    let opts = ParticleOptions::simple(key);
                    level.send_particles(host, &opts, None, world, [0.18, 0.12, 0.18], 0.02, 2);
                }
                if let Some(&smoke_key) = SMOKE.get() {
                    let opts = ParticleOptions::simple(smoke_key);
                    level.send_particles(
                        host,
                        &opts,
                        None,
                        [world[0], world[1] + 0.15, world[2]],
                        [0.15, 0.1, 0.15],
                        0.03,
                        1,
                    );
                }
                if blaze_crackle && cell.id == "create:blaze_burner" {
                    blaze_crackle = false;
                    let _ = level.play_sound(
                        host,
                        "minecraft:block.campfire.crackle",
                        world,
                        SoundSource::Blocks,
                        0.45,
                        if body.burner_heat >= 11 { 1.25 } else { 0.95 },
                    );
                }
            }
            BlockRole::Propeller | BlockRole::GyroPropeller if prop_count < 4 => {
                if let Some(&cloud_key) = CLOUD.get()
                    && let Some(world) = wash_origin(body, cell)
                {
                    prop_count += 1;
                    let opts = ParticleOptions::simple(cloud_key);
                    level.send_particles(host, &opts, None, world, [0.15, 0.15, 0.15], 0.01, 1);
                }
            }
            _ => {}
        }
    }

    let speed = v_len(body.velocity);
    if speed > 1.5 {
        let mut wheel_count = 0_usize;
        let mut first_wheel_world: Option<[f64; 3]> = None;
        for wv in &body.wheel_visuals {
            if !wv.grounded || wheel_count >= 4 {
                continue;
            }
            wheel_count += 1;
            let drop = f64::from(wv.rest_length - wv.compression);
            let world = body.local_to_world([
                f64::from(wv.local[0]) + 0.5,
                f64::from(wv.local[1]) + 0.5 - drop,
                f64::from(wv.local[2]) + 0.5,
            ]);
            if first_wheel_world.is_none() {
                first_wheel_world = Some(world);
            }
            if speed > 2.0
                && let Some(&smoke_key) = SMOKE.get()
            {
                let opts = ParticleOptions::simple(smoke_key);
                level.send_particles(host, &opts, None, world, [0.18, 0.05, 0.18], 0.01, 1);
            }
        }
        if let Some(world) = first_wheel_world
            && (tick + body.id) % 12 == 0
        {
            let vol = (speed as f32 / 14.0).clamp(0.15, 0.5);
            let pitch = (0.75 + speed as f32 * 0.04).clamp(0.75, 1.35);
            let _ = level.play_sound(
                host,
                "minecraft:block.gravel.step",
                world,
                SoundSource::Blocks,
                vol,
                pitch,
            );
        }
    }
}

#[test]
fn adjacent_burners_share_a_single_loop_on_unpowered_hulls() {
    use crate::solid::RenderVessel;
    use aeronautics_physics::{BlockCell, Facing};
    use std::sync::Arc;
    let burner = "aeronautics:adjustable_burner";
    let blocks = crate::net::render_blocks_from(&[
        BlockCell::new([0; 3], burner, Facing::Up),
        BlockCell::new([2, 0, 0], burner, Facing::Up),
        BlockCell::new([15, 0, 0], burner, Facing::Up),
        BlockCell::new([4, 0, 0], "create:blaze_burner", Facing::Up),
    ]);
    let mut vessel = RenderVessel {
        id: 1,
        position: [4., 65., 8.],
        orientation: [1., 0., 0., 0.],
        center_of_mass: [0.5; 3],
        drives: Default::default(),
        name: Arc::from(""),
        engine_rpm: 0.,
        burner_heat: 15,
        propeller_angle: 0.,
        wheel_visuals: vec![],
        cannons: Default::default(),
        blocks: Arc::new(blocks),
    };
    let ears = [5.5, 65.5, 8.5];
    let voices = audible(ears, std::slice::from_ref(&vessel));
    assert_eq!(voices.len(), 1);
    let voice = voices[0].1;
    assert_eq!(voice.event, "aeronautics:block.hot_air_burner.head");
    assert_eq!(voice.at, ears);
    assert_eq!(voice.volume, 0.65);
    vessel.burner_heat = 3;
    let faded = audible(ears, std::slice::from_ref(&vessel))[0].1;
    assert!(voice.can_reuse(faded) && faded.volume < voice.volume);
    assert!(audible([5.5, 75.5, 8.5], std::slice::from_ref(&vessel)).is_empty());
    vessel.burner_heat = 0;
    assert!(audible(ears, &[vessel]).is_empty());
}

#[test]
fn smart_wash_follows_the_hinge_and_coasting_blade_sign() {
    use aeronautics_physics::{BlockCell, Facing, quat_from_euler};
    let rotor = BlockCell::new([0; 3], "aeronautics:smart_propeller", Facing::Up);
    let mut body = RigidContraption::from_blocks(1, [0.; 3], vec![rotor]);
    body.orientation = quat_from_euler(0., 0.4, 0.);
    body.onboard.drives.insert([0; 3], -64.);
    for rpm in [32., -32.] {
        body.blade_rpms = vec![([0; 3], rpm)];
        let [x, y, z] = wash_origin(&body, &body.blocks[0]).unwrap();
        assert!((x - 0.5).abs() < 1e-8 && (z - 0.5).abs() < 1e-8);
        assert!((y - 0.5 + 0.85 * f64::from(rpm.signum())).abs() < 1e-8);
    }
    body.blade_rpms[0].1 = 0.;
    assert!(wash_origin(&body, &body.blocks[0]).is_none());
}

#[test]
fn rotor_audio_is_sign_independent_follows_speed_and_does_not_stack_on_a_slow_move() {
    for id in [
        "aeronautics:wooden_propeller",
        "aeronautics:andesite_propeller",
        "aeronautics:smart_propeller",
        "aeronautics:propeller_bearing",
        "aeronautics:gyroscopic_propeller_bearing",
    ] {
        let voice = |rpm| Voice::rotor(id, rpm, [0.; 3], 1., false);
        assert_eq!(voice(0.), None);
        assert_eq!(voice(f32::NAN), None);
        let low = voice(32.).unwrap();
        assert_eq!(Some(low), voice(-32.));
        assert_eq!(low.event, SMALL);
        let high = voice(64.).unwrap();
        assert_eq!(low.volume * 4., high.volume);
        assert!(low.pitch < high.pitch && !low.can_reuse(high));
        assert!(low.can_reuse(Voice {
            at: [1., 0., 0.],
            ..low
        }));
        assert!(!low.can_reuse(Voice {
            at: [3., 0., 0.],
            ..low
        }));
    }
    assert!(Voice::rotor("create:shaft", 128., [0.; 3], 1., false).is_none());
}

#[test]
fn bearing_sound_counts_only_blades_in_its_own_front_plane() {
    use crate::net::RenderBlock;
    use aeronautics_physics::Facing;
    let block = |local, id: &str, facing| RenderBlock {
        local,
        block_id: id.to_owned(),
        state: None,
        inductor_interval: None,
        inductor_signal: None,
        role_code: 0,
        facing,
        rgb: 0,
        tire: None,
        shape: None,
    };
    let sail = "simulated:white_symmetric_sail";
    let mut blocks = vec![block([0; 3], "aeronautics:propeller_bearing", Facing::Up)];
    for x in 0..=12 {
        blocks.push(block([x, 1, 0], sail, Facing::Up));
    }
    blocks.push(block([13, 1, 0], sail, Facing::East));
    blocks.push(block([14, 1, 0], sail, Facing::Up));
    blocks.push(block([19, -1, 0], sail, Facing::Up));
    assert_eq!(bearing_radii(&blocks), HashMap::from([(0, 12.5)]));
}

#[test]
fn propeller_bearing_crossfades_only_in_the_six_block_transition() {
    let voice =
        |radius, large| Voice::rotor("aeronautics:propeller_bearing", 64., [0.; 3], radius, large);
    assert_eq!(voice(11., true), None);
    assert_eq!(voice(17., false), None);
    let small = voice(14., false).unwrap();
    let large = voice(14., true).unwrap();
    assert_eq!((small.event, large.event), (SMALL, LARGE));
    assert_eq!(small.volume, large.volume);
    assert_eq!(
        small.volume + large.volume,
        voice(17., true).unwrap().volume
    );
}

#[test]
fn a_failed_assembler_never_plays_a_success_cue() {
    assert_eq!(
        assembler_event(true, true),
        "simulated:block.physics_assembler.assemble"
    );
    assert_eq!(
        assembler_event(false, true),
        "simulated:block.physics_assembler.disassemble"
    );
    for assemble in [true, false] {
        assert_eq!(
            assembler_event(assemble, false),
            "simulated:block.physics_assembler.fail"
        );
    }
}
