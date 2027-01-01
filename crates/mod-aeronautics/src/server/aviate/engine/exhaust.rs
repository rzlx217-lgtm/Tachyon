//! Aviate beta's post-start cough and throttle-lift pops. Keep this separate
//! from Portable Engine effects. These particles are cosmetic, so use a local
//! stream instead of advancing the world's gameplay random source.
use super::mouths;
use super::*;
use mod_api::{LegacyRandom, ParticleOptions, RandomSource};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::server) struct Burst {
    /// Tick of the start-up cough, which walks around the mouths.
    cough: Option<u8>,
    pop: Option<u32>,
    flare: Option<u32>,
    engine: &'static str,
    cylinders: u8,
}

fn counter(data: &mut Compound, key: &str, value: i32) -> bool {
    if value <= 0 {
        return data.remove(&key.into()).is_some();
    }
    if number(data, key) == Some(value) {
        return false;
    }
    data.insert(key.into(), Tag::Int(value));
    true
}

/// Called only after starter and cooling checks. A stopped or muffled engine
/// must not retain a pending burst for the next time it can run.
pub(super) fn step(data: &mut Compound, running: bool, caught: bool, seed: i64) -> (bool, Burst) {
    let mut burst = Burst::default();
    if !running || number(data, "EngineMuffler") == Some(1) {
        let mut changed = false;
        for key in ["TachyonSpitPeak", "TachyonSpitCough", "TachyonSpitPops"] {
            changed |= data.remove(&key.into()).is_some();
        }
        return (changed, burst);
    }
    let mut rng = LegacyRandom::new(seed);
    let throttle = number(data, "AnalogSignal").unwrap_or(0).clamp(0, 15) as f32 / 15.;
    let pipe = cooling::float(data, "EnginePipes", 0.);
    let mut peak = throttle.max(cooling::float(data, "TachyonSpitPeak", 0.).min(1.) - 0.02);
    let cough = if caught {
        14
    } else {
        number(data, "TachyonSpitCough").unwrap_or(0).clamp(0, 13)
    };
    let mut pops = number(data, "TachyonSpitPops").unwrap_or(0).clamp(0, 48);
    if peak - throttle >= 0.35 && pipe > 0.3 {
        pops = 30 + rng.next_int_bound(20).unwrap_or(0);
        peak = throttle;
    }
    burst.cough = (cough > 0).then(|| (14 - cough) as u8);
    let pop = pops > 0 && rng.next_float() < 0.45;
    let flare = throttle > 0.8 && pipe > 0.9 && rng.next_float() < ((pipe - 0.9) * 0.24).min(0.12);
    let mut mouth = |fire: bool| fire.then(|| rng.next_int_bound(1 << 16).unwrap_or(0) as u32);
    burst.pop = mouth(pop);
    burst.flare = mouth(flare);
    let mut changed = counter(data, "TachyonSpitCough", cough - 1);
    changed |= counter(data, "TachyonSpitPops", pops - 1);
    let saved = Tag::Float(peak.to_bits());
    if data.get(&"TachyonSpitPeak".into()) != Some(&saved) {
        data.insert("TachyonSpitPeak".into(), saved);
        changed = true;
    }
    (changed, burst)
}

pub(super) fn seed(host: &dyn ServerHost, level: Option<LevelRef>, pos: Pos) -> i64 {
    let time = level.and_then(|l| l.game_time(host)).unwrap_or(0);
    pos.into_iter().fold(time, |seed, x| {
        seed.wrapping_mul(1000003).wrapping_add(i64::from(x))
    })
}

impl Burst {
    pub(in crate::server) fn active(self) -> bool {
        self.cough.is_some() || self.pop.is_some() || self.flare.is_some()
    }
    pub(super) fn fit(&mut self, engine: &'static str, cylinders: u8) {
        self.engine = engine;
        self.cylinders = cylinders;
    }
    /// `turn` carries grid directions into the world; the ground's is a no-op.
    pub(in crate::server) fn emit(
        self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        center: Vec3,
        facing: Vec3,
        turn: impl Fn(Vec3) -> Vec3,
    ) {
        if !self.active() {
            return;
        }
        let Some(&key) = crate::fx::FLAME.get() else {
            return;
        };
        let ports = u32::from(mouths::count(self.engine, self.cylinders));
        if ports == 0 {
            return;
        }
        // A cough lights about a seventh of the mouths each tick, in turn.
        let cough = self.cough.into_iter().flat_map(|tick| {
            let n = ports.div_ceil(7);
            (0..n).map(move |i| (u32::from(tick) * n + i, 0.075))
        });
        let shots = cough
            .chain(self.pop.map(|mouth| (mouth, 0.13)))
            .chain(self.flare.map(|mouth| (mouth, 0.1)));
        for (mouth, speed) in shots {
            let mouth = (mouth % ports) as u8;
            let (at, toward) = mouths::in_grid(self.engine, self.cylinders, mouth, facing);
            level.send_particles(
                host,
                &ParticleOptions::simple(key),
                None,
                v_add(center, turn(at)),
                v_scale(turn(toward), speed),
                1.,
                0,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at_speed() -> Compound {
        Compound::from([
            ("AnalogSignal".into(), Tag::Int(15)),
            ("EnginePipes".into(), Tag::Float(0.75_f32.to_bits())),
        ])
    }

    #[test]
    fn full_throttle_flares_scale_with_heat_and_stop_at_twelve_percent() {
        // Java Random(4096) starts near 0.098, Random(0) near 0.731.
        for (pipe, seed, expected) in [(1.0, 4096, false), (1.4, 4096, true), (5.0, 0, false)] {
            let mut data = at_speed();
            data.insert("EnginePipes".into(), Tag::Float(f32::to_bits(pipe)));
            assert_eq!(
                step(&mut data, true, false, seed).1.flare.is_some(),
                expected
            );
        }
    }
    #[test]
    fn startup_cough_lasts_fourteen_ticks_and_cannot_resume_after_muffling() {
        let mut data = at_speed();
        for t in 0..16 {
            let (_, burst) = step(&mut data, true, t == 0, t);
            assert_eq!(burst.cough.is_some(), t < 14);
        }
        assert!(step(&mut data, true, true, 16).1.cough.is_some());
        data.insert("EngineMuffler".into(), Tag::Byte(1));
        assert!(!step(&mut data, true, false, 17).1.active());
        data.remove(&"EngineMuffler".into());
        assert!(!step(&mut data, true, false, 18).1.active());
    }
    #[test]
    fn rapid_throttle_lift_requires_a_hot_pipe_and_stopping_clears_pops() {
        for (pipe, signal, expected) in [(0.3, 5, false), (0.75, 11, false), (0.75, 5, true)] {
            let mut data = at_speed();
            step(&mut data, true, false, 0);
            data.insert("AnalogSignal".into(), Tag::Int(signal));
            data.insert("EnginePipes".into(), Tag::Float(f32::to_bits(pipe)));
            step(&mut data, true, false, 1);
            assert_eq!(
                number(&data, "TachyonSpitPops").is_some_and(|n| (29..=48).contains(&n)),
                expected
            );
            assert!(!step(&mut data, false, false, 2).1.active());
            assert!(!step(&mut data, true, false, 3).1.active());
        }
    }
}
