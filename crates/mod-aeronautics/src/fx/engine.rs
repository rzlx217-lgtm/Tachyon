//! Server ignition and per-listener running sounds for Portable Engines.
use super::FLAME;
use aeronautics_physics::{
    Pos,
    math::{Vec3, v_add, v_dot, v_len, v_scale, v_sub},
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
pub(super) fn registered() -> bool {
    KEYS.get().is_some()
}
pub(crate) fn is_engine(block: BlockKey) -> bool {
    KEYS.get().is_some_and(|keys| keys.contains(&block))
}

#[derive(Default)]
struct Motor {
    speed: f32,
    angle: f32,
}

impl Motor {
    // The client checks the previous angle before applying this tick's rotation.
    fn step(&mut self, target: f32) -> bool {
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

pub(super) fn tick(host: &dyn ClientHost, camera: Vec3) {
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
            sources.push((0, p, p.map(|n| f64::from(n) + 0.5), speed as f32));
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
    for (grid, local, at, rpm) in sources {
        let distance = v_len(v_sub(at, ears));
        if distance >= 16. {
            continue;
        }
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
    state.motors = next;
    drop(state);
    for play in sounds {
        let _ = host.play_local_sound(&play, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn puff_tracks_quarter_turns_in_both_directions_and_respects_the_eight_block_cutoff() {
        for rpm in [32., -32., 64., -64.] {
            let mut motor = Motor {
                speed: rpm,
                angle: 0.,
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
