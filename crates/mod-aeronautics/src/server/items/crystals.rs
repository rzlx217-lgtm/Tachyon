//! Levitite Blend crystallizes on a server level. Scheduled fluid updates only
//! enqueue candidates. Sampling later leaves the normal spread and any block
//! transfer or rollback complete before a ticker can touch the world.
use super::super::*;
use mod_api::{LegacyRandom, LevelRef, ParticleOptions, RandomSource};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

mod catalyst;
pub(crate) use catalyst::catalyze;

const BLEND: &str = "aeronautics:levitite_blend";

type Candidates = HashMap<&'static str, BTreeSet<Pos>>;
fn candidates() -> MutexGuard<'static, Candidates> {
    static QUEUE: LazyLock<Mutex<Candidates>> = LazyLock::new(Mutex::default);
    QUEUE.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn clear() {
    candidates().clear();
}

pub(crate) fn fluid_tick(
    _: &dyn mod_api::LevelHost,
    event: &mut mod_api::FluidTickEvent<'_>,
) -> Flow {
    if event.fluid == BLEND {
        candidates()
            .entry(event.dimension.key().id())
            .or_default()
            .insert([event.pos.x, event.pos.y, event.pos.z]);
    }
    Flow::Continue
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Kind {
    Standard,
    Soul,
}

impl Kind {
    fn block(self) -> &'static str {
        match self {
            Self::Standard => "aeronautics:levitite",
            Self::Soul => "aeronautics:pearlescent_levitite",
        }
    }

    // Weights belong to the destination's neighbours, not the parent crystal.
    fn spread(self, [ordinary, soul]: [i32; 2], rng: &mut LegacyRandom) -> Self {
        match (ordinary, soul) {
            (0, 0) => self,
            (0, _) => Self::Soul,
            (_, 0) => Self::Standard,
            _ if rng.next_int_bound(ordinary + soul).unwrap() < ordinary => Self::Standard,
            _ => Self::Soul,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Growth {
    kind: Kind,
    dormant: bool,
    age: u8,
    attempts: u8,
}

impl Growth {
    fn new(kind: Kind, dormant: bool, rng: &mut LegacyRandom) -> Self {
        Self {
            kind,
            dormant,
            age: delay(rng),
            attempts: 0,
        }
    }

    fn succeeds(self, roll: f32) -> bool {
        roll < f32::from(self.attempts) / if self.dormant { 10.0 } else { 5.0 }
    }
}

fn delay(rng: &mut LegacyRandom) -> u8 {
    rng.next_int_between_inclusive(10, 39).unwrap() as u8
}

/// `None` is a pending catalyst check at an unloaded edge. Persist these
/// alongside initialized tickers so a save need not schedule the fluid again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Crystal(Option<Growth>);

#[derive(Default, Clone, Copy, Debug)]
struct Sample {
    source: bool,
    catalyst: Option<Kind>,
    weight: [i32; 2],
    breakable: bool,
}

// Honour merged tags and retain the shipped membership in minimal imports.
fn classify(state: &CreateState, tagged: impl Fn(&str) -> bool) -> Sample {
    let name = state.name.as_str();
    let catalyst = match name {
        // Tachyon Create aliases blaze and flame_type to charges.
        "create:blaze_burner"
            if matches!(state.get("charges"), Some("1" | "2" | "3" | "4"))
                || matches!(
                    state.get("blaze"),
                    Some("smouldering" | "fading" | "kindled" | "seething")
                ) =>
        {
            Some(Kind::Standard)
        }
        "create:lit_blaze_burner" => Some(
            if state.get("flame_type") == Some("soul") || state.get("charges") == Some("1") {
                Kind::Soul
            } else {
                Kind::Standard
            },
        ),
        _ if state.get("lit") == Some("false") => None,
        "minecraft:campfire"
        | "minecraft:magma_block"
        | "minecraft:torch"
        | "minecraft:wall_torch"
        | "minecraft:fire" => Some(Kind::Standard),
        _ if tagged("aeronautics:levitite_catalyzer") => Some(Kind::Standard),
        "minecraft:soul_campfire"
        | "minecraft:soul_torch"
        | "minecraft:soul_wall_torch"
        | "minecraft:soul_fire" => Some(Kind::Soul),
        _ if tagged("aeronautics:levitite_soul_catalyzer") => Some(Kind::Soul),
        _ => None,
    };
    let ordinary = matches!(name, "minecraft:netherrack" | "minecraft:coal_block")
        || tagged("aeronautics:levitite_adjacent_catalyzer")
        || tagged("c:storage_blocks/coal");
    let soul = matches!(name, "minecraft:soul_sand" | "minecraft:soul_soil")
        || tagged("aeronautics:levitite_adjacent_soul_catalyzer")
        || tagged("minecraft:soul_fire_base_blocks");
    Sample {
        source: name == BLEND && state.get("level") == Some("0"),
        catalyst,
        weight: [i32::from(ordinary), i32::from(soul)],
        breakable: matches!(
            name,
            "minecraft:clay" | "minecraft:mud" | "minecraft:packed_mud" | "minecraft:coarse_dirt"
        ) || tagged("aeronautics:levitite_breakable"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Effect {
    Start(Kind, bool),
    Retry,
    Formed(Kind),
}

trait World {
    fn break_moulds(&self) -> bool;
    fn ticking(&self, pos: Pos) -> bool;
    fn sample(&mut self, pos: Pos) -> Option<Sample>;
    fn random<T>(&mut self, draw: impl FnOnce(&mut LegacyRandom) -> T) -> Option<T>;
    fn form(&mut self, pos: Pos, kind: Kind) -> bool;
    fn destroy(&mut self, pos: Pos);
    fn effect(&mut self, pos: Pos, effect: Effect);
}

fn around([x, y, z]: Pos) -> [Pos; 6] {
    [
        [x, y - 1, z],
        [x, y + 1, z],
        [x, y, z - 1],
        [x, y, z + 1],
        [x - 1, y, z],
        [x + 1, y, z],
    ]
}

/// `None` defers a read at an unloaded edge. Complete the two rings of
/// required reads before forming anything or rolling a new chance.
fn advance(
    world: &mut impl World,
    pos: Pos,
    crystal: &mut Crystal,
    spread: &mut Vec<(Pos, Growth)>,
) -> Option<bool> {
    if !world.ticking(pos) {
        return None;
    }
    if !world.sample(pos)?.source {
        return Some(false);
    }
    let Some(growth) = crystal.0.as_mut() else {
        for p in around(pos) {
            if let Some(kind) = world.sample(p)?.catalyst {
                crystal.0 = Some(world.random(|rng| Growth::new(kind, true, rng))?);
                world.effect(pos, Effect::Start(kind, true));
                return Some(true);
            }
        }
        return Some(false);
    };
    if growth.age > 0 {
        if growth.dormant {
            let mut heated = false;
            for p in around(pos) {
                if world.sample(p)?.catalyst == Some(growth.kind) {
                    heated = true;
                    break;
                }
            }
            if !heated {
                return Some(false);
            }
        }
        growth.age -= 1;
        return Some(true);
    }
    let mut fragile = Vec::new();
    let mut sources = Vec::new();
    for p in around(pos) {
        let block = world.sample(p)?;
        if block.source || (block.breakable && world.break_moulds()) {
            let mut weights = [0; 2];
            let mut protected = false;
            for q in around(p) {
                if q == pos {
                    continue;
                }
                let neighbour = world.sample(q)?;
                protected |= neighbour.source;
                weights[0] += neighbour.weight[0];
                weights[1] += neighbour.weight[1];
            }
            if block.source {
                sources.push((p, weights));
            } else if !protected {
                fragile.push(p);
            }
        }
    }
    if !world.random(|rng| {
        if growth.succeeds(rng.next_float()) {
            return true;
        }
        growth.age = delay(rng);
        growth.attempts = growth.attempts.saturating_add(1);
        false
    })? {
        world.effect(pos, Effect::Retry);
        return Some(true);
    }
    if !world.form(pos, growth.kind) {
        return None;
    }
    for p in fragile {
        if world.sample(p).is_some_and(|block| block.breakable) {
            world.destroy(p);
        }
    }
    world.effect(pos, Effect::Formed(growth.kind));
    for (p, weights) in sources {
        if world.sample(p).is_some_and(|block| block.source)
            && let Some(next) =
                world.random(|rng| Growth::new(growth.kind.spread(weights, rng), false, rng))
        {
            spread.push((p, next));
        }
    }
    Some(false)
}

fn run(world: &mut impl World, active: &mut BTreeMap<Pos, Crystal>) {
    let mut spread = Vec::new();
    active.retain(|&pos, crystal| advance(world, pos, crystal, &mut spread).unwrap_or(true));
    // New neighbours begin their first countdown on the next level tick.
    for (pos, next) in spread {
        if let std::collections::btree_map::Entry::Vacant(entry) = active.entry(pos) {
            entry.insert(Crystal(Some(next)));
            world.effect(pos, Effect::Start(next.kind, false));
        }
    }
}

struct Scene<'a> {
    host: &'a mut dyn ServerHost,
    level: LevelRef,
    height: Range<i32>,
    cache: HashMap<BlockState, Sample>,
}

impl World for Scene<'_> {
    fn break_moulds(&self) -> bool {
        crate::config::break_moulds()
    }

    fn ticking(&self, pos: Pos) -> bool {
        self.level.should_tick_blocks_at(self.host, pos) == Some(true)
    }

    fn sample(&mut self, pos: Pos) -> Option<Sample> {
        if !self.height.contains(&pos[1]) {
            return Some(Sample::default());
        }
        if !self.level.is_loaded(self.host, pos) {
            return None;
        }
        let raw = self.level.block_state(self.host, pos)?;
        if let Some(&known) = self.cache.get(&raw) {
            return Some(known);
        }
        let state = CreateState::parse(&self.host.block_state_string(raw)?);
        let sample = classify(&state, |tag| {
            self.host.block_in_tag(raw.block(), tag) == Some(true)
        });
        self.cache.insert(raw, sample);
        Some(sample)
    }

    fn random<T>(&mut self, draw: impl FnOnce(&mut LegacyRandom) -> T) -> Option<T> {
        self.level.with_random(self.host, draw)
    }

    fn form(&mut self, pos: Pos, kind: Kind) -> bool {
        let Some(next) = self.host.block_state_id(kind.block()) else {
            return false;
        };
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        self.sample(pos).is_some_and(|s| s.source)
            && self.level.set_block(self.host, pos, next, flags) == Ok(true)
            && self.level.block_state(self.host, pos) == Some(next)
    }

    fn destroy(&mut self, pos: Pos) {
        let _ = self.level.destroy_block(self.host, pos, true, None, false);
    }

    fn effect(&mut self, pos: Pos, effect: Effect) {
        use crate::fx::{FLAME, SMOKE, SOUL_FLAME};
        let at = pos.map(|v| f64::from(v) + 0.5);
        let fire = match effect {
            Effect::Start(kind, dormant) => {
                let _ = self.level.play_sound(
                    self.host,
                    "minecraft:block.fire.extinguish",
                    at,
                    SoundSource::Blocks,
                    0.2,
                    1.5,
                );
                (!dormant).then_some((kind, 20))
            }
            Effect::Retry => None,
            Effect::Formed(kind) => {
                let _ = self.level.play_sound(
                    self.host,
                    "aeronautics:fluid.levitite_blend.crystallize",
                    at,
                    SoundSource::Blocks,
                    1.0,
                    1.0,
                );
                Some((kind, 30))
            }
        };
        let mut emit = |key, count| {
            let opts = ParticleOptions::simple(key);
            self.level
                .send_particles(self.host, &opts, None, at, [0.3; 3], 0.0, count);
        };
        if let Some((kind, count)) = fire
            && let Some(&key) = match kind {
                Kind::Standard => FLAME.get(),
                Kind::Soul => SOUL_FLAME.get(),
            }
        {
            emit(key, count);
        }
        if !matches!(effect, Effect::Formed(_))
            && let Some(&key) = SMOKE.get()
        {
            emit(key, 15);
        }
    }
}

pub(crate) fn tick(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dimension: &str,
    bottom: i32,
    height: i32,
) {
    let fresh = candidates().remove(dimension);
    // Do not hold the assembly lock across a level write. Leave the committed
    // snapshot intact for callbacks. Tick in stable order across save/reload.
    let mut active: BTreeMap<_, _> = lock()
        .blend_crystals
        .iter()
        .filter(|((dim, _), _)| dim == dimension)
        .map(|((_, pos), crystal)| (*pos, *crystal))
        .collect();
    if let Some(fresh) = fresh {
        for pos in fresh {
            active.entry(pos).or_default();
        }
    }
    if active.is_empty() {
        return;
    }
    let mut scene = Scene {
        host,
        level,
        height: bottom..bottom.saturating_add(height),
        cache: HashMap::new(),
    };
    active.retain(|p, _| {
        scene.height.contains(&p[1])
            && [p[0], p[2]]
                .into_iter()
                .all(|v| (-30_000_000..30_000_000).contains(&v))
    });
    run(&mut scene, &mut active);
    let mut s = lock();
    s.blend_crystals.retain(|(dim, pos), old| {
        if dim != dimension {
            return true;
        }
        if let Some(updated) = active.remove(pos) {
            *old = updated;
            true
        } else {
            false
        }
    });
    s.blend_crystals.extend(
        active
            .into_iter()
            .map(|(p, crystal)| ((dimension.to_owned(), p), crystal)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use Kind::{Soul, Standard};

    const ORIGIN: Pos = [0; 3];
    const EAST: Pos = [1, 0, 0];
    const BELOW: Pos = [0, -1, 0];
    const SOURCE: &str = "aeronautics:levitite_blend[level=0]";
    const FLOWING: &str = "aeronautics:levitite_blend[level=2]";

    fn read(text: &str) -> Sample {
        classify(&CreateState::parse(text), |_| false)
    }

    struct Pool {
        cells: HashMap<Pos, &'static str>,
        unloaded: Option<Pos>,
        refuse: bool,
        effects: Vec<(Pos, Effect)>,
        rng: LegacyRandom,
    }

    impl Pool {
        fn new() -> Self {
            Self {
                cells: HashMap::from([(ORIGIN, SOURCE), (BELOW, "minecraft:torch")]),
                unloaded: None,
                refuse: false,
                effects: Vec::new(),
                rng: LegacyRandom::new(38),
            }
        }
    }

    impl World for Pool {
        fn break_moulds(&self) -> bool {
            true
        }
        fn ticking(&self, pos: Pos) -> bool {
            self.unloaded != Some(pos)
        }
        fn sample(&mut self, pos: Pos) -> Option<Sample> {
            self.ticking(pos)
                .then(|| read(self.cells.get(&pos).copied().unwrap_or("minecraft:air")))
        }
        fn random<T>(&mut self, draw: impl FnOnce(&mut LegacyRandom) -> T) -> Option<T> {
            Some(draw(&mut self.rng))
        }
        fn form(&mut self, pos: Pos, kind: Kind) -> bool {
            if self.refuse {
                return false;
            }
            self.cells.insert(pos, kind.block());
            true
        }
        fn destroy(&mut self, pos: Pos) {
            self.cells.remove(&pos);
        }
        fn effect(&mut self, pos: Pos, effect: Effect) {
            self.effects.push((pos, effect));
        }
    }

    fn ready() -> BTreeMap<Pos, Crystal> {
        BTreeMap::from([(
            ORIGIN,
            Crystal(Some(Growth {
                kind: Standard,
                dormant: true,
                age: 0,
                attempts: 10,
            })),
        )])
    }

    #[test]
    fn blend_catalysts_respect_lit_heat_flame_and_tags() {
        for (block, expected) in [
            ("minecraft:campfire[lit=false]", None),
            ("minecraft:soul_campfire[lit=true]", Some(Soul)),
            ("minecraft:wall_torch", Some(Standard)),
            ("minecraft:magma_block", Some(Standard)),
            ("create:blaze_burner[blaze=none]", None),
            ("create:blaze_burner[charges=0]", None),
            ("create:blaze_burner[blaze=smouldering]", Some(Standard)),
            ("create:blaze_burner[charges=4]", Some(Standard)),
            ("create:lit_blaze_burner[flame_type=soul]", Some(Soul)),
            ("create:lit_blaze_burner[charges=1]", Some(Soul)),
            ("create:lit_blaze_burner[charges=0]", Some(Standard)),
            ("minecraft:netherrack", None),
        ] {
            assert_eq!(read(block).catalyst, expected, "{block}");
        }
        let tagged = |block| {
            classify(&CreateState::parse(block), |tag| {
                tag == "aeronautics:levitite_soul_catalyzer"
            })
        };
        assert_eq!(tagged("test:heater").catalyst, Some(Soul));
        assert_eq!(tagged("test:heater[lit=false]").catalyst, None);
        assert!(!read(FLOWING).source);
        assert!(!read("aeronautics:levitite_blend[level=8]").source);
    }

    #[test]
    fn blend_countdown_retries_then_requires_the_same_catalyst() {
        let mut pool = Pool::new();
        pool.cells.insert([0, 1, 0], "minecraft:soul_torch");
        let mut active = BTreeMap::from([(ORIGIN, Crystal::default())]);
        run(&mut pool, &mut active);
        let growth = active[&ORIGIN].0.unwrap();
        assert_eq!(growth.kind, Standard);
        assert!((10..40).contains(&growth.age));
        for _ in 0..growth.age {
            run(&mut pool, &mut active);
        }
        assert_eq!(active[&ORIGIN].0.unwrap().age, 0);
        assert!(!growth.succeeds(0.0));
        run(&mut pool, &mut active);
        let retry = active[&ORIGIN].0.unwrap();
        assert_eq!(retry.attempts, 1);
        assert!((10..40).contains(&retry.age));
        assert!(retry.succeeds(0.099));
        assert!(!retry.succeeds(0.1));
        assert!(
            Growth {
                dormant: false,
                ..retry
            }
            .succeeds(0.1)
        );
        pool.cells.remove(&BELOW);
        run(&mut pool, &mut active);
        assert!(active.is_empty());
        assert_eq!(
            pool.effects,
            [
                (ORIGIN, Effect::Start(Standard, true)),
                (ORIGIN, Effect::Retry)
            ]
        );
    }

    #[test]
    fn blend_spreads_to_sources_and_preserves_a_shared_mould() {
        let mut pool = Pool::new();
        pool.cells.extend([
            (BELOW, "minecraft:clay"),
            ([0, -2, 0], FLOWING),
            ([0, 1, 0], "minecraft:mud"),
            ([0, 2, 0], SOURCE),
            ([-1, 0, 0], FLOWING),
            (EAST, SOURCE),
            ([2, 0, 0], "minecraft:soul_soil"),
        ]);
        let mut active = ready();
        run(&mut pool, &mut active);
        assert_eq!(pool.cells[&ORIGIN], Standard.block());
        assert!(!pool.cells.contains_key(&BELOW));
        assert_eq!(pool.cells[&[0, 1, 0]], "minecraft:mud");
        assert_eq!(active.len(), 1);
        let growth = active[&EAST].0.unwrap();
        assert!(!growth.dormant);
        assert_eq!(growth.kind, Soul);
        assert_eq!(
            pool.effects,
            [
                (ORIGIN, Effect::Formed(Standard)),
                (EAST, Effect::Start(Soul, false))
            ]
        );
        for _ in 0..240 {
            run(&mut pool, &mut active);
        }
        assert!(active.is_empty());
        assert_eq!(pool.cells[&EAST], Soul.block());
        assert_eq!(pool.cells[&[-1, 0, 0]], FLOWING);
    }

    #[test]
    fn blend_weighted_context_uses_the_level_stream_only_for_mixed_neighbours() {
        let mut rng = LegacyRandom::new(40);
        let mut expected = LegacyRandom::new(40);
        assert_eq!(Soul.spread([0, 0], &mut rng), Soul);
        assert_eq!(Soul.spread([2, 0], &mut rng), Standard);
        assert_eq!(Standard.spread([0, 1], &mut rng), Soul);
        for _ in 0..50 {
            let pick = expected.next_int_bound(3).unwrap();
            assert_eq!(
                Standard.spread([2, 1], &mut rng),
                if pick < 2 { Standard } else { Soul }
            );
        }
    }

    #[test]
    fn blend_unloaded_edges_and_refused_writes_cannot_break_or_spread() {
        let mut pool = Pool::new();
        pool.cells
            .extend([(EAST, SOURCE), (BELOW, "minecraft:packed_mud")]);
        let mut active = ready();
        for missing in [Some(ORIGIN), Some(EAST), Some([2, 0, 0]), None] {
            pool.unloaded = missing;
            pool.refuse = missing.is_none();
            run(&mut pool, &mut active);
            assert_eq!(active, ready());
            assert!(pool.effects.is_empty());
            assert_eq!(pool.cells[&BELOW], "minecraft:packed_mud");
            assert_eq!(pool.cells[&ORIGIN], SOURCE);
        }
        pool.cells.insert(ORIGIN, "minecraft:stone");
        run(&mut pool, &mut active);
        assert!(active.is_empty());
        assert!(pool.effects.is_empty());
    }

    #[test]
    fn blend_saves_pending_and_active_tickers_per_dimension() {
        let mut s = State::default();
        let legacy = serde_json::to_vec(&s).unwrap();
        assert!(
            serde_json::from_slice::<State>(&legacy)
                .unwrap()
                .blend_crystals
                .is_empty()
        );
        s.blend_crystals
            .insert(("minecraft:overworld".into(), ORIGIN), ready()[&ORIGIN]);
        s.blend_crystals
            .insert(("minecraft:the_nether".into(), ORIGIN), Crystal::default());
        let saved: State = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(s.blend_crystals, saved.blend_crystals);
    }
}
