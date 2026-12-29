//! Exercise the complete launch/arrival/recall code with delayed level entry.
//! Use the mod platform's real attachment journal and a sparse world. A missing
//! floor or an occupied head block must prevent the destination being selected.
use super::*;
use api::__private::game::{BackendMutRefOf, BackendRefOf};
use api::prelude::*;
use api::{BlockState, BlockStateRecord, DimensionKey, EntityRef, WorldEpoch, testing::FakeHost};
use mod_api as api;
use std::collections::{BTreeMap, BTreeSet};

type Point = [f64; 3];

// FakeHost's default attachment store aliases all holders. Split it by UUID
// as the server does, so one pilot can never accidentally use another's ticket.
#[derive(Default, Clone)]
struct Roster(BTreeMap<u128, api::Attachments>);

impl api::AttachmentHost for Roster {
    fn attachments(
        &mut self,
        holder: Holder,
        _: api::AttachmentAccess,
    ) -> Result<&mut api::Attachments, api::AttachmentError> {
        let Holder::Player(id) = holder else {
            return Err(api::AttachmentError::MissingHolder);
        };
        Ok(self.0.entry(id).or_default())
    }
}

struct World {
    base: FakeHost,
    roster: Roster,
    journal: api::testing::FakeJournal<Roster>,
    dim: &'static str,
    feet: Point,
    floor: BTreeSet<Pos>,
    blocked: BTreeSet<Pos>,
    queued: Option<(String, Point)>,
    refuse: bool,
}

impl World {
    fn new() -> Self {
        Self {
            base: FakeHost::new(),
            roster: Roster::default(),
            journal: Default::default(),
            dim: HOME,
            feet: [0.; 3],
            floor: BTreeSet::new(),
            blocked: BTreeSet::new(),
            queued: None,
            refuse: false,
        }
    }

    fn pilot(&mut self, uuid: u128, home: Pos) -> PlayerRef {
        self.base.join(uuid, uuid as u32);
        self.feet = center(home);
        self.floor.insert(home);
        self.base.player(uuid).unwrap()
    }

    fn land(&mut self, player: PlayerRef, dest: &'static str) {
        let (dim, feet) = self.queued.take().expect("no teleport queued");
        assert_eq!(dim, dest);
        self.dim = dest;
        self.feet = feet;
        settle(self, player, dest).unwrap();
    }
}

impl api::Host for World {
    fn backend(&self) -> Option<api::BackendRef<'_>> {
        Some(api::BackendRef::of(self))
    }
}
api::impl_host_areas!(World, except(config, entities, block_states, mod_state));
impl ConfigHost for World {
    fn dimension(&self) -> &'static str {
        self.dim
    }
}
impl EntitiesHost for World {
    fn level(&self, id: &str) -> Option<LevelRef> {
        // The host only exposes the active dimension. A transfer opens its destination.
        (id == self.dim).then(|| LevelRef::new(WorldEpoch::new(1), DimensionKey::OVERWORLD))
    }
}
fn state(solid: bool) -> BlockState {
    BlockStateRecord::new(
        api::__private::parts_installation::block_key(u32::from(solid)),
        0,
    )
    .into()
}
impl BlockStatesHost for World {
    fn block_state_string(&self, s: BlockState) -> Option<String> {
        Some(
            if s == state(true) {
                "minecraft:stone"
            } else {
                "minecraft:air"
            }
            .into(),
        )
    }
}
impl ModStateHost for World {
    fn attachments(&mut self) -> &mut dyn api::AttachmentStore {
        &mut self.roster
    }
}
impl ServerHost for World {
    fn backend_mut(&mut self) -> Option<api::BackendMutRef<'_>> {
        Some(api::BackendMutRef::of(self))
    }
}
api::impl_server_host_areas!(World, except(mod_state, world_edit));
impl WorldEditServerHost for World {
    fn surface_heights(
        &self,
        _: &str,
        columns: &[(i32, i32)],
        _: api::Heightmap,
    ) -> Result<Vec<Option<i32>>, String> {
        Ok(columns
            .iter()
            .map(|&(x, z)| {
                self.floor
                    .iter()
                    .filter(|[a, _, b]| x == *a && z == *b)
                    .map(|p| p[1])
                    .max()
            })
            .collect())
    }
}
impl ModStateServerHost for World {
    fn transaction_current(&self) -> Option<api::Transaction> {
        self.journal.current()
    }
    fn transaction_open(&mut self) -> api::TransactionSeal {
        self.journal.open(self.roster.clone())
    }
    fn transaction_close(&mut self, seal: &api::TransactionSeal, commit: bool) {
        if let Some(previous) = self.journal.close(seal, commit) {
            self.roster = previous;
        }
    }
}
impl api::Backend for World {}
impl PlayersClientBackend for World {}
impl PlayersClientBackendMut for World {}
api::impl_backend_areas!(World, except(players, entities, levels));
impl PlayersBackend for World {
    fn player_level(&self, _: PlayerRef) -> Option<LevelRef> {
        self.level(self.dim)
    }
    fn player_is_fake(&self, _: PlayerRef) -> Option<bool> {
        Some(false)
    }
    fn player_is_spectator(&self, _: PlayerRef) -> Option<bool> {
        Some(false)
    }
    fn player_has_item_cooldown(&self, _: PlayerRef, _: &str) -> Option<bool> {
        Some(false)
    }
}
impl EntitiesBackend for World {
    fn entity_is_vehicle(&self, _: EntityRef) -> Option<bool> {
        Some(false)
    }
    fn entity_is_passenger(&self, _: EntityRef) -> Option<bool> {
        Some(false)
    }
    fn entity_position(&self, _: EntityRef) -> Option<Point> {
        Some(self.feet)
    }
}
impl LevelsBackend for World {
    fn level_world_border(&self, _: LevelRef) -> Option<[f64; 4]> {
        Some([-100., -100., 100., 100.])
    }
    fn level_is_loaded(&self, _: LevelRef, _: Pos) -> bool {
        true
    }
    fn level_block_floor_height(&self, _: LevelRef, pos: Pos) -> Option<f64> {
        self.floor.contains(&pos).then_some(0.)
    }
    fn level_block_face_sturdy(
        &self,
        _: LevelRef,
        [x, y, z]: Pos,
        face: api::BlockFace,
        support: api::SupportType,
    ) -> Option<bool> {
        Some(
            face == api::BlockFace::Up
                && support == api::SupportType::Full
                && self.floor.contains(&[x, y + 1, z]),
        )
    }
    fn level_block_state(&self, _: LevelRef, [x, y, z]: Pos) -> Option<BlockState> {
        Some(state(
            self.floor.contains(&[x, y + 1, z]) || self.blocked.contains(&[x, y, z]),
        ))
    }
}
impl api::BackendMut for World {}
api::impl_backend_mut_areas!(World, except(players, entities));
impl PlayersBackendMut for World {
    fn player_set_item_cooldown(&mut self, _: PlayerRef, _: &str, _: i32) -> bool {
        true
    }
}
impl EntitiesBackendMut for World {
    fn entity_reset_fall_distance(&mut self, _: EntityRef) -> bool {
        true
    }
    fn entity_teleport_to_level(
        &mut self,
        _: EntityRef,
        dim: &str,
        pos: Point,
        _: Option<[f32; 2]>,
    ) -> bool {
        if self.refuse {
            return false;
        }
        self.queued = Some((dim.to_string(), pos));
        true
    }
    fn entity_teleport_to(&mut self, _: EntityRef, pos: Point, _: Option<[f32; 2]>) -> bool {
        self.feet = pos;
        true
    }
}

#[test]
fn a_cell_requires_a_visible_sturdy_surface_in_range_with_headroom() {
    use api::BlockFace::{Up, West};
    let mut w = World::new();
    w.dim = BELT;
    w.feet = center(LANDING);
    let level = w.level(BELT).unwrap();
    let hit = api::ClipHit {
        miss: false,
        inside: false,
        world_border: false,
        block: [8, 64, 40],
        face: Up,
        location: [8.5, 65., 40.5],
    };
    let site = |world: &World, h| leap::landing_site(world, level, world.feet, h);
    assert_eq!(site(&w, hit), None);
    w.floor.insert([8, 65, 40]);
    assert_eq!(site(&w, hit), Some([8, 65, 40]));
    w.blocked.insert([8, 66, 40]);
    assert_eq!(site(&w, hit), None);
    w.blocked.clear();
    for invalid in [
        api::ClipHit { miss: true, ..hit },
        api::ClipHit {
            inside: true,
            ..hit
        },
        api::ClipHit {
            world_border: true,
            ..hit
        },
        api::ClipHit { face: West, ..hit },
    ] {
        assert_eq!(site(&w, invalid), None);
    }
    for (distance, allowed) in [(3, false), (4, true), (48, true), (49, false)] {
        w.feet = center([8, 65, 40 - distance]);
        assert_eq!(site(&w, hit).is_some(), allowed);
    }
}

#[test]
fn a_lost_sky_base_uses_solid_ground_below_instead_of_a_free_fall() {
    let mut w = World::new();
    let pilot = w.pilot(42, [-8, 190, 31]);
    launch(&mut w, pilot, Route::Moon, |_, _| Ok(())).unwrap();
    w.floor.insert(LANDING);
    w.land(pilot, MOON);
    recall(&mut w, pilot).unwrap();
    w.floor.remove(&[-8, 190, 31]);
    w.floor.insert([-8, 61, 31]);
    w.land(pilot, HOME);
    assert_eq!(w.feet, [-7.5, 61., 31.5]);
}

#[test]
fn two_pilots_return_to_their_own_sites_after_one_pad_was_obstructed() {
    let mut w = World::new();
    let first = w.pilot(11, [-50, 80, 15]);
    let mut fares = Vec::new();
    launch(&mut w, first, Route::Moon, |_, qe| {
        fares.push(qe);
        Ok(())
    })
    .unwrap();
    w.floor.extend([LANDING, [9, 65, 8]]);
    w.blocked.insert([8, 66, 8]);
    w.land(first, MOON);
    assert_eq!(w.feet, [9.5, 65., 8.5]);

    w.dim = HOME;
    let second = w.pilot(12, [55, 81, 31]);
    launch(&mut w, second, Route::Moon, |_, qe| {
        fares.push(qe);
        Ok(())
    })
    .unwrap();
    w.land(second, MOON);
    assert_eq!(fares, [2000, 2000]);
    for values in w.roster.0.values_mut() {
        let saved = std::mem::take(values).to_nbt();
        values.read_saved_over(saved);
    }

    recall(&mut w, second).unwrap();
    w.land(second, HOME);
    assert_eq!(w.feet, [55.5, 81., 31.5]);
    w.dim = MOON;
    recall(&mut w, first).unwrap();
    w.land(first, HOME);
    assert_eq!(w.feet, [-49.5, 80., 15.5]);
    for pilot in [first, second] {
        assert!(
            ANCHOR
                .get_existing(&mut w as &mut dyn ServerHost, Holder::Player(pilot.uuid()))
                .unwrap()
                .is_none()
        );
    }
}

#[test]
fn a_rejected_launch_rolls_back_and_a_fully_destroyed_pad_returns_the_pilot() {
    let mut w = World::new();
    let pilot = w.pilot(22, [-8, 70, -3]);
    w.refuse = true;
    assert!(launch(&mut w, pilot, Route::Belt, |_, _| Ok(())).is_err());
    assert!(
        ANCHOR
            .get_existing(&mut w as &mut dyn ServerHost, Holder::Player(22))
            .unwrap()
            .is_none()
    );
    w.refuse = false;
    launch(&mut w, pilot, Route::Belt, |_, _| Ok(())).unwrap();
    w.dim = BELT;
    w.feet = w.queued.take().unwrap().1;
    assert_eq!(
        settle(&mut w, pilot, BELT),
        Err(Failure::Message("create_quantum.obstructed"))
    );
    w.land(pilot, HOME);
    assert_eq!(w.feet, [-7.5, 70., -2.5]);
    w.floor.insert(LANDING);
    launch(&mut w, pilot, Route::Belt, |_, _| panic!("charged twice")).unwrap();
    w.land(pilot, BELT);
    assert_eq!(w.feet, [8.5, 65., 8.5]);
}
