//! BalloonBurnerSoundInstance mixes nearby adjustable burners into a single ambient loop.
//! Ground burners in older Tachyon saves have no block entity. Discover loaded blocks close
//! to the camera incrementally, then maintain the index from client block and chunk changes.

use super::{Voice, engine};
use crate::server;
use aeronautics_physics::Pos;
use aeronautics_physics::math::{v_add, v_len, v_len_sq, v_scale, v_sub};
use mod_api::{
    BlockKey, BlockPart, ClientHost, LevelSide, NeighborChangedEvent, OnBlockStateChangeEvent,
    Registrar, ServerHost, UseItemOnEvent,
};
use std::collections::HashSet;
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};

pub(super) use server::burner::BLOCK;
const RADIUS: i32 = 10;
const TILE: i32 = 4;
const TILES_PER_TICK: usize = 8;
static KEY: OnceLock<BlockKey> = OnceLock::new();
static DOCK: OnceLock<BlockKey> = OnceLock::new();
static INDEX: LazyLock<Mutex<Nearby>> = LazyLock::new(Mutex::default);

#[derive(Default)]
pub(super) struct Mix {
    sum: [f64; 3],
    count: u32,
    intensity: f32,
}

impl Mix {
    pub(super) fn add(&mut self, camera: [f64; 3], at: [f64; 3], heat: u8) {
        if heat > 0 && v_len_sq(v_sub(at, camera)) < f64::from(RADIUS * RADIUS) {
            self.sum = v_add(self.sum, at);
            self.count += 1;
            self.intensity += (4. * f32::from(heat) / 15.).min(2.);
        }
    }

    pub(super) fn voice(self, camera: [f64; 3]) -> Option<Voice> {
        if self.count == 0 {
            return None;
        }
        let at = v_scale(self.sum, 1. / f64::from(self.count));
        let falloff = (1. - v_len(v_sub(at, camera)) / f64::from(RADIUS)) as f32;
        Some(Voice {
            at,
            // The event really is named `head` in the local 1.3.3 manifest.
            event: "aeronautics:block.hot_air_burner.head",
            volume: 0.325 * falloff * self.intensity / self.count as f32,
            pitch: 1.,
        })
    }
}

#[derive(Default)]
struct Nearby {
    dimension: &'static str,
    center: Option<Pos>,
    scanned: HashSet<Pos>,
    pending: Vec<Pos>,
    lit: HashSet<Pos>,
    engines: HashSet<Pos>,
    docks: HashSet<Pos>,
}

fn tile(pos: Pos) -> Pos {
    pos.map(|n| n.div_euclid(TILE) * TILE)
}

fn column([x, _, z]: Pos) -> [i32; 2] {
    [x >> 4, z >> 4]
}

impl Nearby {
    fn invalidate(&mut self, dimension: &str, chunk: [i32; 2]) {
        if self.dimension != dimension {
            return;
        }
        if let Some([x, _, z]) = self.center {
            let nearby = |n: i32, c: i32| ((n - RADIUS) >> 4..=(n + RADIUS) >> 4).contains(&c);
            if !nearby(x, chunk[0]) || !nearby(z, chunk[1]) {
                return;
            }
        }
        let old = self.scanned.len();
        self.scanned.retain(|&p| column(p) != chunk);
        if self.scanned.len() != old {
            self.lit.retain(|&p| column(p) != chunk);
            self.engines.retain(|&p| column(p) != chunk);
            self.docks.retain(|&p| column(p) != chunk);
            self.center = None;
        }
    }

    fn observe(&mut self, dimension: &str, pos: Pos, lit: bool) {
        if self.dimension == dimension && self.scanned.contains(&tile(pos)) {
            if lit {
                self.lit.insert(pos);
            } else {
                self.lit.remove(&pos);
            }
        }
    }

    fn observe_dock(&mut self, dimension: &str, pos: Pos, present: bool) {
        if self.dimension == dimension && self.scanned.contains(&tile(pos)) {
            if present {
                self.docks.insert(pos);
            } else {
                self.docks.remove(&pos);
            }
        }
    }

    fn recenter(&mut self, center: Pos) {
        self.center = Some(center);
        let lo = tile(center.map(|n| n - RADIUS));
        let hi = tile(center.map(|n| n + RADIUS));
        let inside = |p: Pos| (0..3).all(|i| (lo[i]..=hi[i]).contains(&p[i]));
        self.scanned.retain(|&p| inside(p));
        self.lit.retain(|&p| inside(tile(p)));
        self.engines.retain(|&p| inside(tile(p)));
        self.docks.retain(|&p| inside(tile(p)));
        self.pending.clear();
        let axis = |i: usize| (lo[i]..=hi[i]).step_by(TILE as usize);
        for x in axis(0) {
            for y in axis(1) {
                for z in axis(2) {
                    if !self.scanned.contains(&[x, y, z]) {
                        self.pending.push([x, y, z]);
                    }
                }
            }
        }
        self.pending.sort_unstable_by_key(|p| {
            let d = |i: usize| p[i] + TILE / 2 - center[i];
            -(d(0) * d(0) + d(1) * d(1) + d(2) * d(2))
        });
    }

    fn update(&mut self, dimension: &'static str, center: Pos, mut lit: impl FnMut(Pos) -> bool) {
        if self.dimension != dimension {
            *self = Self {
                dimension,
                ..Self::default()
            };
        }
        // The 21-block search box only enters new tiles every four blocks.
        let boundary = |p: Pos| tile(p.map(|n| n - RADIUS));
        if self
            .center
            .is_none_or(|old| boundary(old) != boundary(center))
        {
            self.recenter(center);
        }
        for _ in 0..TILES_PER_TICK {
            let Some([x, y, z]) = self.pending.pop() else {
                break;
            };
            self.scanned.insert([x, y, z]);
            for i in x..x + TILE {
                for j in y..y + TILE {
                    for k in z..z + TILE {
                        if lit([i, j, k]) {
                            self.lit.insert([i, j, k]);
                        }
                    }
                }
            }
        }
    }

    fn mix(&self, camera: [f64; 3]) -> Mix {
        let mut mix = Mix::default();
        for p in &self.lit {
            // The client only receives powered and variant. Both powered fallback levels
            // (fire 8, soulful 14) used by assembly already reach the sound's intensity cap.
            mix.add(camera, p.map(|n| f64::from(n) + 0.5), 8);
        }
        mix
    }
}

fn index() -> MutexGuard<'static, Nearby> {
    INDEX.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn register(r: &mut dyn Registrar) {
    let key = r.block_key(BLOCK);
    let _ = KEY.set(key);
    let kind = r
        .block_entity_type("adjustable_burner")
        .blocks(&[BLOCK])
        .build();
    r.block_entity_part(&kind, Burner)
        .expect("adjustable burner block entity");
}

pub(crate) struct Burner;

#[mod_api::horizon_part]
impl mod_api::BlockEntityPart for Burner {
    fn block_entity(
        &self,
        _: mod_api::LevelSide<'_>,
        _: &mut mod_api::BlockEntityEvent<'_>,
    ) -> Option<mod_api::Compound> {
        Some(server::burner::initial())
    }

    fn block_entity_update_tag(
        &self,
        event: &mut mod_api::BlockEntityUpdateTagEvent<'_>,
    ) -> Option<mod_api::Compound> {
        let amount = server::burner::volume(crate::interact::VALUE_HOT_AIR, &event.entity.nbt);
        Some(mod_api::Compound::from([(
            "ScrollValue".into(),
            mod_api::Tag::Int(amount),
        )]))
    }
}

#[mod_api::horizon_part]
impl BlockPart for Burner {
    fn on_block_state_change(&self, level: LevelSide<'_>, event: &mut OnBlockStateChangeEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if let LevelSide::Client(level) = level {
            let lit = event.new.block() == event.state.block()
                && level.state_with_property(event.new, "powered", "true") == Some(event.new);
            index().observe(event.dimension.key().id(), pos, lit);
        } else if let LevelSide::Server(level) = level {
            let old = level.state_block(event.old) == Some(BLOCK);
            let new = level.state_block(event.new) == Some(BLOCK);
            if old != new {
                server::burner::queue(event.dimension.key().id(), pos);
            }
        }
    }

    fn neighbor_changed(
        &self,
        _: &mut dyn mod_api::LevelTicksHost,
        event: &mut NeighborChangedEvent,
    ) {
        server::burner::queue(
            event.dimension.key().id(),
            [event.pos.x, event.pos.y, event.pos.z],
        );
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<mod_api::InteractionResult> {
        server::burner::use_item_on(host, event)
    }
}

pub(crate) fn register_dock(key: BlockKey) {
    let _ = DOCK.set(key);
}

pub(crate) fn observe_dock(dimension: &str, pos: Pos, block: BlockKey) {
    index().observe_dock(dimension, pos, DOCK.get() == Some(&block));
}

/// The same bounded scan as the burner and engine. Preserve any interpolating
/// clamp angle already supplied by the server, including beyond this region.
pub(crate) fn add_ground_docks(
    dimension: &str,
    frames: &mut std::collections::HashMap<
        aeronautics_physics::docking::Address,
        crate::render::dock::Frame,
    >,
) {
    let nearby = index();
    if nearby.dimension == dimension {
        for &pos in &nearby.docks {
            frames.entry((0, pos)).or_default();
        }
    }
}

pub(crate) fn invalidate(dimension: &str, chunk: [i32; 2]) {
    if KEY.get().is_some() || engine::registered() || DOCK.get().is_some() {
        index().invalidate(dimension, chunk);
    }
}

pub(super) fn clear() {
    *index() = Nearby::default();
}

pub(super) fn tick(host: &dyn ClientHost, camera: [f64; 3]) {
    let key = KEY.get().copied();
    let dock = DOCK.get().copied();
    if key.is_none() && !engine::registered() && dock.is_none() {
        return;
    }
    let dimension = host.dimension();
    let Some(level) = host.level(dimension) else {
        clear();
        return;
    };
    let center = camera.map(|n| n.floor().clamp(-30_000_000., 30_000_000.) as i32);
    let mut engines = Vec::new();
    let mut docks = Vec::new();
    let mut nearby = index();
    nearby.update(dimension, center, |p| {
        let Some(block) = level.block(host, p) else {
            return false;
        };
        if engine::is_engine(block) {
            engines.push(p);
        } else if Some(block) == dock {
            docks.push(p);
        }
        Some(block) == key && level.block_property(host, p, "powered").as_deref() == Some("true")
    });
    nearby.engines.extend(engines);
    nearby.docks.extend(docks);
}

pub(crate) fn observe_engine(dimension: &str, pos: Pos, present: bool) {
    let mut nearby = index();
    if nearby.dimension == dimension && nearby.scanned.contains(&tile(pos)) {
        if present {
            nearby.engines.insert(pos);
        } else {
            nearby.engines.remove(&pos);
        }
    }
}

pub(super) fn engines() -> Vec<Pos> {
    index().engines.iter().copied().collect()
}

pub(super) fn ground(camera: [f64; 3]) -> Mix {
    index().mix(camera)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORLD: &str = "minecraft:overworld";
    const OTHER: &str = "minecraft:the_end";
    const EARS: [f64; 3] = [-0.5, 70.5, 0.5];
    const CENTER: Pos = [-1, 70, 0];

    #[test]
    fn cold_replaced_or_unloaded_burners_leave_the_mix() {
        let mut nearby = Nearby::default();
        let at = |nearby: &Nearby| nearby.mix(EARS).voice(EARS).map(|voice| voice.at);
        nearby.update(WORLD, CENTER, |p| p == CENTER);
        assert_eq!(at(&nearby), Some(EARS));
        nearby.observe(WORLD, CENTER, false);
        assert_eq!(at(&nearby), None);
        nearby.observe(WORLD, CENTER, true);
        nearby.observe(WORLD, CENTER, true);
        nearby.observe(WORLD, [0, 70, 0], true);
        assert_eq!(at(&nearby), Some([0., 70.5, 0.5]));
        nearby.observe(OTHER, CENTER, false);
        nearby.invalidate(OTHER, [0, 0]);
        assert_eq!(at(&nearby), Some([0., 70.5, 0.5]));
        nearby.invalidate(WORLD, [-1, 0]);
        assert_eq!(at(&nearby), Some([0.5, 70.5, 0.5]));
        nearby.invalidate(WORLD, [0, 0]);
        assert_eq!(at(&nearby), None);
        nearby.update(WORLD, CENTER, |p| p == CENTER);
        assert_eq!(at(&nearby), Some(EARS));
        nearby.update(OTHER, CENTER, |_| false);
        assert_eq!(at(&nearby), None);
    }

    #[test]
    fn unlocked_docks_survive_idle_scans_but_leave_on_removal_unload_or_travel() {
        let mut near = Nearby::default();
        let scan = |near: &mut Nearby| near.update(WORLD, CENTER, |_| false);
        scan(&mut near);
        near.observe_dock(WORLD, CENTER, true);
        near.observe_dock(OTHER, CENTER, false);
        scan(&mut near);
        assert!(near.docks.contains(&CENTER));
        near.observe_dock(WORLD, CENTER, false);
        assert!(near.docks.is_empty());
        near.observe_dock(WORLD, CENTER, true);
        near.invalidate(WORLD, [-1, 0]);
        assert!(near.docks.is_empty());
        scan(&mut near);
        near.observe_dock(WORLD, CENTER, true);
        assert!(near.docks.contains(&CENTER));
        near.update(WORLD, [128, 70, 0], |_| false);
        assert!(near.docks.is_empty());
        scan(&mut near);
        near.observe_dock(WORLD, CENTER, true);
        near.update(OTHER, CENTER, |_| false);
        assert!(near.docks.is_empty());
    }

    #[test]
    fn exploration_is_bounded_and_stops_when_the_listener_stands_still() {
        let mut nearby = Nearby::default();
        let mut seen = HashSet::new();
        for _ in 0..40 {
            let before = seen.len();
            nearby.update(WORLD, CENTER, |p| {
                assert!(seen.insert(p), "duplicate read at {p:?}");
                p == [-10, 70, 0] || p == [9, 70, 0]
            });
            assert!(seen.len() - before <= 512);
        }
        let sound = nearby.mix(EARS).voice(EARS).unwrap();
        assert_eq!(sound.at, [-9.5, 70.5, 0.5]);
        assert!((sound.volume - 0.065).abs() < 1e-6);
        nearby.update(WORLD, CENTER, |_| panic!("scanned while stationary"));
        let moved = [0.5, 70.5, 0.5];
        assert_eq!(nearby.mix(moved).voice(moved).unwrap().at, [9.5, 70.5, 0.5]);
        nearby.update(WORLD, [32, 70, 0], |_| false);
        assert!(nearby.mix(EARS).voice(EARS).is_none());
    }
}
