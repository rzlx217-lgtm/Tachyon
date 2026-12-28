//! Server ignition and client-side sound and exhaust for Portable Engines.
use super::{FLAME, SMOKE};
use aeronautics_physics::{
    Facing, Pos,
    math::{Vec3, v_add, v_cross, v_dot, v_len, v_scale, v_sub},
};
use mod_api::{
    BlockKey, ClientHost, LevelRef, ParticleOptions, RandomSource, ServerHost, SoundPlay,
    SoundSource,
};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};

pub(crate) fn activate(
    host: &mut dyn ServerHost,
    level: LevelRef,
    at: Vec3,
    facing: Vec3,
    up: Vec3,
) {
    let (volume, pitch) = level
        .with_random(host, |rng| {
            (
                0.125 + rng.next_float() * 0.125,
                0.75 - rng.next_float() * 0.25,
            )
        })
        .unwrap_or((0.125, 0.75));
    let _ = level.play_sound(
        host,
        "simulated:block.portable_engine.activate",
        at,
        SoundSource::Blocks,
        volume,
        pitch,
    );
    let Some(&key) = FLAME.get() else {
        return;
    };
    let options = ParticleOptions::simple(key);
    // The reference uses separate particle randomness. Don't consume any more
    // level RNG after the two sound draws. Both flames share one launch vector.
    let seed = i64::from(volume.to_bits()) << 32 | i64::from(pitch.to_bits());
    let mut random = mod_api::LegacyRandom::new(seed);
    let mut scatter =
        |radius| std::array::from_fn(|_| (f64::from(random.next_float()) * 2. - 1.) * radius);
    let velocity = v_add(v_scale(facing, -0.03), scatter(0.01));
    let mut point = v_sub(v_sub(at, v_scale(facing, 0.53)), v_scale(up, 0.1));
    for _ in 0..2 {
        let offset = scatter(0.1);
        point = v_add(point, v_sub(offset, v_scale(facing, v_dot(offset, facing))));
        // Count zero is the directed single-particle form of the level API.
        level.send_particles(host, &options, None, point, velocity, 1., 0);
    }
}

static KEYS: OnceLock<[BlockKey; 16]> = OnceLock::new();
static MOTORS: LazyLock<Mutex<Motors>> = LazyLock::new(Mutex::default);

pub(crate) fn register(keys: [BlockKey; 16]) {
    let _ = KEYS.set(keys);
}
pub(crate) fn registered() -> bool {
    KEYS.get().is_some()
}
pub(crate) fn is_engine(block: BlockKey) -> bool {
    KEYS.get().is_some_and(|keys| keys.contains(&block))
}

#[derive(Clone, Copy)]
pub(crate) struct EngineSource {
    pub grid: u64,
    pub local: Pos,
    pub at: Vec3,
    pub rpm: f32,
    pub forward: Vec3,
    pub up: Vec3,
}

impl EngineSource {
    // Each outlet has an independent chance per burning tick, even between puffs.
    fn smoke(&self, mut random: impl FnMut() -> f32, particles: &mut Vec<(Vec3, Vec3)>) {
        let center = v_add(
            self.at,
            v_add(v_scale(self.up, 3. / 16.), v_scale(self.forward, 0.5)),
        );
        let lateral = v_cross(self.up, self.forward);
        for side in [-0.5, 0.5] {
            if random() >= 0.25 {
                continue;
            }
            let mut jitter =
                |radius| std::array::from_fn(|_| (f64::from(random()) * 2. - 1.) * radius);
            let point = v_add(center, v_scale(lateral, side));
            particles.push((v_add(point, jitter(1. / 16.)), jitter(0.01)));
        }
    }
}

#[derive(Default)]
struct Motor {
    speed: f32,
    angle: f32,
    previous_heat: f32,
    heat: f32,
    lit: bool,
    superheated: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct Heat {
    pub lit: bool,
    pub superheated: bool,
    pub strength: f32,
}

pub(crate) fn heat_frames(dimension: &str, partial: f32) -> HashMap<(u64, Pos), Heat> {
    let state = MOTORS.lock().unwrap_or_else(PoisonError::into_inner);
    if state.dimension != dimension {
        return HashMap::new();
    }
    state
        .motors
        .iter()
        .map(|(&key, motor)| (key, motor.frame(partial)))
        .collect()
}

impl Motor {
    fn frame(&self, partial: f32) -> Heat {
        Heat {
            lit: self.lit,
            superheated: self.superheated,
            strength: self.previous_heat + (self.heat - self.previous_heat) * partial.clamp(0., 1.),
        }
    }

    // The client checks the previous angle before applying this tick's rotation.
    fn step(&mut self, target: f32) -> bool {
        self.lit = target != 0.;
        self.superheated = target.abs() == 64.;
        self.previous_heat = self.heat;
        self.heat += if self.lit {
            (1. - self.heat) * 0.02
        } else {
            -self.heat * 0.1
        };
        self.speed += (target - self.speed) * 0.125;
        let step = self.speed * 3. / 10.;
        let past = (self.angle % 90.).abs() - 45.;
        self.angle = (self.angle + step) % 360.;
        past > 0. && past < step.abs()
    }
}

#[derive(Default)]
struct Motors {
    dimension: &'static str,
    motors: HashMap<(u64, Pos), Motor>,
    random: Option<mod_api::LegacyRandom>,
    exhaust: Option<mod_api::LegacyRandom>,
}

fn cues(distance: f64, roll: f64) -> impl Iterator<Item = (&'static str, f32)> {
    let volume = (1. - distance / 8.) as f32;
    [
        (volume > 0.).then_some(("simulated:block.portable_engine.puff", volume)),
        (roll < 0.05).then_some(("simulated:block.portable_engine.ambient", 0.8)),
    ]
    .into_iter()
    .flatten()
}

pub(super) fn clear() {
    *MOTORS.lock().unwrap_or_else(PoisonError::into_inner) = Motors::default();
}

pub(super) fn tick(host: &mut dyn ClientHost, camera: Vec3) {
    if !registered() {
        return;
    }
    let dim = host.dimension();
    let Some(level) = host.level(dim) else {
        clear();
        return;
    };
    let mut sources = crate::solid::running_engines(dim);
    for p in super::burner::engines() {
        if !level.block(host, p).is_some_and(is_engine)
            || level.block_property(host, p, "lit").as_deref() != Some("true")
        {
            continue;
        }
        let speed = host
            .block_entity(level, p)
            .and_then(|be| be.data(host))
            .map_or(32, |data| crate::server::portable_engine::rpm(&data));
        if speed != 0 {
            let facing = level
                .block_property(host, p, "facing")
                .as_deref()
                .and_then(Facing::from_name)
                .unwrap_or_default();
            sources.push(EngineSource {
                grid: 0,
                local: p,
                at: p.map(|n| f64::from(n) + 0.5),
                rpm: f32::from(crate::server::portable_engine::directed_rpm(speed, facing)),
                forward: facing.unit(),
                up: Facing::Up.unit(),
            });
        }
    }
    let seed = if sources.is_empty() {
        0
    } else {
        level.game_time(host).unwrap_or_default()
    };
    let mut state = MOTORS.lock().unwrap_or_else(PoisonError::into_inner);
    if state.dimension != dim {
        *state = Motors {
            dimension: dim,
            ..Default::default()
        };
    }
    let mut next = HashMap::new();
    let mut sounds = Vec::new();
    let ears = camera.map(|x| x.floor() + 0.5);
    let mut particles = Vec::new();
    for source in sources {
        let EngineSource {
            grid,
            local,
            at,
            rpm,
            ..
        } = source;
        let distance = v_len(v_sub(at, ears));
        if distance >= 16. {
            continue;
        }
        let exhaust = state
            .exhaust
            .get_or_insert_with(|| mod_api::LegacyRandom::new(!seed));
        source.smoke(|| exhaust.next_float(), &mut particles);
        let key = (grid, local);
        let mut motor = state.motors.remove(&key).unwrap_or_default();
        if motor.step(rpm) {
            let roll = state
                .random
                .get_or_insert_with(|| mod_api::LegacyRandom::new(seed))
                .next_double();
            for (event, volume) in cues(distance, roll) {
                sounds.push(
                    SoundPlay::at(event, SoundSource::Blocks, at)
                        .with_volume(volume)
                        .with_pitch(1.),
                );
            }
        }
        next.insert(key, motor);
    }
    // Only the exhaust stays hot after shutdown. The renderer checks that the
    // original cell still contains an engine before submitting a cooling frame.
    for (key, mut motor) in state.motors.drain() {
        motor.step(0.);
        if motor.previous_heat >= 1. / 255. {
            next.insert(key, motor);
        }
    }
    state.motors = next;
    drop(state);
    if let Some(&key) = SMOKE.get() {
        let options = ParticleOptions::simple(key);
        for (at, velocity) in particles {
            let _ = host.add_particle(&options, at, velocity);
        }
    }
    for play in sounds {
        let _ = host.play_local_sound(&play, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exhaust_rolls_independently_at_the_two_outlets_on_land_and_on_a_banked_hull() {
        let mut engine = EngineSource {
            grid: 0,
            local: [0; 3],
            at: [0.5; 3],
            rpm: 32.,
            forward: Facing::North.unit(),
            up: Facing::Up.unit(),
        };
        let mut particles = Vec::new();
        let mut draws = [0.25, 0.249].into_iter();
        engine.smoke(|| draws.next().unwrap_or(0.5), &mut particles);
        assert_eq!(particles, [([0., 0.6875, 0.], [0.; 3])]);
        particles.clear();
        engine.forward = Facing::East.unit();
        engine.up = Facing::South.unit();
        let mut draws = [0., 0., 0.5, 0.5, 0.5, 0.5, 0., 0.].into_iter();
        engine.smoke(|| draws.next().unwrap_or(0.5), &mut particles);
        assert_eq!(
            particles,
            [
                ([0.9375, 0., 0.6875], [0., 0., -0.01]),
                ([1., 1., 0.6875], [0.; 3])
            ]
        );
    }

    #[test]
    fn pipe_heat_interpolates_across_superheat_and_cools_after_the_hatch_goes_dark() {
        let mut motor = Motor::default();
        motor.step(-32.);
        assert_eq!(motor.frame(0.5).strength, 0.01);
        assert!(!motor.frame(1.).superheated);
        motor.step(-64.);
        assert!(motor.frame(1.).superheated);
        assert!((motor.frame(1.).strength - 0.0396).abs() < 1e-6);
        motor.step(0.);
        assert!(!motor.frame(0.).lit);
        assert!((motor.frame(0.5).strength - 0.03762).abs() < 1e-6);
    }

    #[test]
    fn puff_tracks_quarter_turns_in_both_directions_and_respects_the_eight_block_cutoff() {
        for rpm in [32., -32., 64., -64.] {
            let mut motor = Motor {
                speed: rpm,
                ..Default::default()
            };
            let pulses: Vec<_> = (1..=20).filter(|_| motor.step(rpm)).collect();
            if rpm.abs() == 32. {
                assert_eq!(pulses, [6, 16]);
            } else {
                assert_eq!(pulses, [4, 9, 13, 18]);
            }
        }
        let events = |d, r| cues(d, r).collect::<Vec<_>>();
        assert_eq!(
            events(4., 0.05),
            [("simulated:block.portable_engine.puff", 0.5)]
        );
        assert!(events(8., 0.05).is_empty());
        assert_eq!(
            events(9., 0.049),
            [("simulated:block.portable_engine.ambient", 0.8)]
        );
    }
}
