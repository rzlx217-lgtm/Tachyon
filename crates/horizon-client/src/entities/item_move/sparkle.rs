//! Client-only ambience emitted at the start of a dropped crystal's move.
//! Read the same component patch as the motion code. No particle rolls run on
//! the integrated or dedicated server, or while the item is idle on the ground.
use super::{ItemEntity, ItemStep, Tag, levitation_component};
use crate::items::Items;
use crate::particles::{
    Particle, ParticleController, ParticleEngine, ParticleLevel, ParticleUpdate,
};
use horizon_core::random::RandomSource;

const NAME: &str = "aeronautics:levitite_sparkle";
const LIFETIME: i32 = 16;

fn color(tag: &Tag) -> Option<[f32; 4]> {
    let particle = tag.get("particle")?;
    let Tag::String(id) = particle.get("type")? else {
        return None;
    };
    if !id.0.iter().copied().eq(NAME.encode_utf16()) {
        return None;
    }
    let Tag::Int(rgb) = particle.get("color")? else {
        return None;
    };
    let channel = |shift: u32| ((*rgb >> shift) & 255) as f32 / 255.0;
    Some([channel(16), channel(8), channel(0), 1.0])
}

fn chance(count: u32) -> f32 {
    count.saturating_sub(10).clamp(5, 100) as f32 / 64.0
}

fn phase(age: i32) -> i32 {
    age * 4 / (LIFETIME + 1)
}

fn frame(stage: i32, variant: i32) -> usize {
    // SpriteSet.get(7 - selector, 8) scales to the last index, not the length.
    ((7 - 2 * stage - variant) * 7 / 8) as usize
}

#[derive(Debug, Clone)]
struct Sparkle;
impl ParticleController for Sparkle {
    fn tick(&mut self, particle: &mut Particle, _: &ParticleLevel<'_>) -> ParticleUpdate {
        if !particle.advance_age() {
            return ParticleUpdate::default();
        }
        let stage = phase(particle.age);
        let next = (stage != phase(particle.age - 1))
            .then(|| frame(stage, particle.random().next_int_bound(2).unwrap()));
        ParticleUpdate {
            frame: next,
            ..ParticleUpdate::default()
        }
    }
}

impl ItemStep {
    /// Emit only from the client's real move, before contact hooks replace the stack.
    pub fn levitite_sparkle(
        self,
        item: &mut ItemEntity,
        items: &Items,
        particles: &mut ParticleEngine,
    ) {
        if self.movement.is_none() || item.stack.count == 0 {
            return;
        }
        let Some(rgba) = levitation_component(&item.stack, || {
            items
                .get(&item.stack.item)?
                .custom_components
                .get("aeronautics:levitating")
        })
        .and_then(color) else {
            return;
        };
        if particles.level_random().next_float() >= chance(item.stack.count) {
            return;
        }
        let p = item.previous;
        let mut at =
            [p.x, p.y, p.z].map(|c| c + f64::from((item.random.next_float() - 0.5) * 2.0 * 0.4));
        at[1] += 0.3;
        let Some(mut sparkle) = particles.controlled(NAME, at, true, Sparkle) else {
            return;
        };
        // The constructor draws gravity. This particle's own tick never applies it.
        sparkle.gravity = particles.level_random().next_float() * 0.5;
        sparkle.lifetime = LIFETIME;
        sparkle.age = 1;
        sparkle.size *= 0.75;
        sparkle.rgba = rgba;
        sparkle.set_full_bright(true);
        let first = frame(0, particles.level_random().next_int_bound(2).unwrap());
        particles.set_sprite_frame(&mut sparkle, first);
        particles.push(sparkle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levitite_sparkle_requires_a_particle_and_uses_stack_size() {
        assert_eq!(color(&Tag::Compound(Default::default())), None);
        for rgb in [9_424_022, 15_521_489] {
            let tag = Tag::compound([(
                "particle",
                Tag::compound([("type", Tag::String(NAME.into())), ("color", Tag::Int(rgb))]),
            )]);
            let [r, g, b, a] = color(&tag).unwrap();
            let roundtrip = [r, g, b]
                .into_iter()
                .fold(0i32, |n, c| (n << 8) | (c * 255.).round() as i32);
            assert_eq!(roundtrip, rgb);
            assert_eq!(a, 1.0);
        }
        assert_eq!(chance(1), 5. / 64.);
        assert_eq!(chance(15), 5. / 64.);
        assert_eq!(chance(16), 6. / 64.);
        assert_eq!(chance(64), 54. / 64.);
        assert_eq!(chance(200), 100. / 64.);
    }

    #[test]
    fn levitite_sparkle_changes_pairs_three_times_over_sixteen_ticks() {
        let changes: Vec<_> = (2..=LIFETIME)
            .filter(|&age| phase(age - 1) != phase(age))
            .collect();
        assert_eq!(changes, [5, 9, 13]);
        assert_eq!(
            [0, 1, 2, 3].map(|s| [frame(s, 0), frame(s, 1)]),
            [[6, 5], [4, 3], [2, 1], [0, 0]]
        );
    }
}
