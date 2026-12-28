//! Portable Engine startup is tied to the successful unlit-to-lit transition.
use super::FLAME;
use aeronautics_physics::math::{Vec3, v_add, v_dot, v_scale, v_sub};
use mod_api::{LevelRef, ParticleOptions, RandomSource, ServerHost, SoundSource};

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
