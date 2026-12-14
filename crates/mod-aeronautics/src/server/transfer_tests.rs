//! Exercise the server transfer entry points, including failures after world writes.
use super::*;
use mod_api::__private::game::{BackendMutRefOf, BackendRefOf, Fields};
use mod_api::prelude::*;
use mod_api::{self as api, Compound, ConfigFileError, ConfigFiles, ConfigPath, LevelRef, Tag};
use std::cell::RefCell;

const DIM: &str = "minecraft:overworld";
const STATES: [&str; 28] = [
    "minecraft:air",
    "minecraft:stone",
    "minecraft:oak_planks",
    "minecraft:chest[facing=north,type=single,waterlogged=false]",
    "minecraft:chest[facing=east,type=single,waterlogged=false]",
    "minecraft:iron_block",
    "create:linear_chassis[axis=x,sticky_bottom=false,sticky_top=true]",
    "simulated:light_blue_nameplate[facing=north,position=single]",
    "simulated:black_nameplate[facing=south,position=single]",
    "create:creative_motor[facing=east]",
    "create:creative_motor[facing=down]",
    "create:copper_backtank[facing=north]",
    "create:hand_crank[facing=west]",
    "aeronautics:wooden_propeller[facing=east,reversed=false]",
    "create:red_seat",
    "simulated:steering_wheel[facing=north,ceiling=false]",
    "minecraft:water",
    "minecraft:lava",
    "minecraft:obsidian",
    "minecraft:slime_block",
    "minecraft:honey_block",
    "minecraft:oak_slab[type=bottom,waterlogged=false]",
    "simulated:swivel_bearing[assembled=false,facing=up,powered=false]",
    "simulated:swivel_bearing[assembled=true,facing=up,powered=false]",
    "simulated:swivel_bearing[assembled=false,facing=up,powered=true]",
    "simulated:swivel_bearing[assembled=true,facing=up,powered=true]",
    "simulated:swivel_bearing[assembled=false,facing=south,powered=false]",
    "simulated:swivel_bearing[assembled=true,facing=south,powered=false]",
];

fn state(i: u32) -> BlockState {
    BlockStateRecord::new(api::__private::parts_installation::block_key(i), 0).into()
}

#[derive(Default)]
struct World {
    blocks: HashMap<Pos, BlockState>,
    contents: HashMap<Pos, Compound>,
    glue: api::Attachments,
    file: RefCell<Option<Vec<u8>>>,
    refuse_save: bool,
    signal: i32,
}

impl ConfigFiles for World {
    fn read(&self, _: &ConfigPath) -> Result<Vec<u8>, ConfigFileError> {
        self.file.borrow().clone().ok_or(ConfigFileError::NotFound)
    }
    fn write(&self, _: &ConfigPath, bytes: &[u8]) -> Result<(), ConfigFileError> {
        if self.refuse_save {
            return Err(ConfigFileError::Io("disk full".into()));
        }
        *self.file.borrow_mut() = Some(bytes.to_vec());
        Ok(())
    }
    fn list(
        &self,
        _: &ConfigPath,
        _: Option<&str>,
        _: u32,
    ) -> Result<Vec<api::ConfigEntry>, ConfigFileError> {
        unreachable!()
    }
    fn stat(&self, _: &ConfigPath) -> Result<Option<api::ConfigStat>, ConfigFileError> {
        unreachable!()
    }
}

impl api::Host for World {
    fn backend(&self) -> Option<api::BackendRef<'_>> {
        Some(api::BackendRef::of(self))
    }
}
api::impl_host_areas!(
    World,
    except(
        config,
        entities,
        block_states,
        block_entities,
        mod_state,
        tags,
        players
    )
);
impl TagsHost for World {
    fn block_in_tag(&self, _: api::BlockKey, _: &str) -> Option<bool> {
        Some(false)
    }
}
impl ConfigHost for World {
    fn dimension(&self) -> &'static str {
        DIM
    }
}
impl EntitiesHost for World {
    fn level(&self, id: &str) -> Option<LevelRef> {
        (id == DIM).then(|| LevelRef::new(api::WorldEpoch::new(1), api::DimensionKey::OVERWORLD))
    }
}
impl BlockStatesHost for World {
    fn block_state_id(&self, name: &str) -> Option<BlockState> {
        STATES
            .iter()
            .position(|s| *s == name)
            .map(|i| state(i as u32))
    }
    fn block_state_string(&self, block: BlockState) -> Option<String> {
        (0..STATES.len())
            .find(|&i| state(i as u32) == block)
            .map(|i| STATES[i].into())
    }
}
impl BlockEntitiesHost for World {
    fn block_entity(&self, level: LevelRef, pos: Pos) -> Option<api::BlockEntityRef> {
        self.contents
            .contains_key(&pos)
            .then(|| api::__private::game::block_entity_ref(level, pos, 0))
    }
}
impl ModStateHost for World {
    fn attachments(&mut self) -> &mut dyn api::AttachmentStore {
        &mut self.glue
    }
}
impl PlayersHost for World {
    fn player(&self, _: u128) -> Option<PlayerRef> {
        None
    }
}
impl api::ServerHost for World {
    fn backend_mut(&mut self) -> Option<api::BackendMutRef<'_>> {
        Some(api::BackendMutRef::of(self))
    }
}
api::impl_server_host_areas!(World, except(config, services));
impl ConfigServerHost for World {
    fn world_data_files(&self) -> &dyn ConfigFiles {
        self
    }
}
impl ServicesServerHost for World {
    fn players(&self) -> &dyn api::Players {
        self
    }
}
impl api::Players for World {
    fn server_players(&self) -> Vec<PlayerRef> {
        vec![]
    }
}
impl api::Backend for World {}
api::impl_backend_areas!(World, except(levels, block_states, block_entities));
impl LevelsBackend for World {
    fn level_best_neighbor_signal(&self, _: LevelRef, _: Pos) -> Option<i32> {
        Some(self.signal)
    }
    fn level_game_time(&self, _: LevelRef) -> Option<i64> {
        Some(10)
    }
    fn level_height(&self, _: LevelRef) -> Option<(i32, i32)> {
        Some((-64, 384))
    }
    fn level_is_loaded(&self, _: LevelRef, pos: Pos) -> bool {
        pos[0] < 512
    }
    fn level_in_place(&self, _: LevelRef) -> bool {
        true
    }
    fn level_block_state(&self, _: LevelRef, pos: Pos) -> Option<BlockState> {
        Some(self.blocks.get(&pos).copied().unwrap_or_else(|| state(0)))
    }
    fn level_block_shape(
        &self,
        _: LevelRef,
        s: BlockState,
        _: Pos,
        _: api::BlockShapeKind,
    ) -> Option<Vec<[f64; 6]>> {
        let h = if s == state(21) { 0.5 } else { 1.0 };
        Some(vec![[0., 0., 0., 1., h, 1.]])
    }
}
impl BlockStatesBackend for World {
    fn block_state_has_block_entity(&self, s: BlockState) -> Option<bool> {
        Some(s == state(3) || s == state(4) || (9..=12).any(|i| s == state(i)))
    }
}
impl BlockEntitiesBackend for World {
    fn block_entity_data(&self, be: api::BlockEntityRef) -> Option<Compound> {
        self.contents.get(&be.fields().position).cloned()
    }
}
impl api::BackendMut for World {}
api::impl_backend_mut_areas!(World, except(levels, block_entities));
impl api::LevelHost for World {
    fn state_block(&self, block: BlockState) -> Option<&str> {
        STATES.iter().enumerate().find_map(|(i, name)| {
            (state(i as u32) == block).then(|| name.split('[').next().unwrap())
        })
    }
}
impl LevelsBackendMut for World {
    fn level_set_block(
        &mut self,
        _: LevelRef,
        pos: Pos,
        s: BlockState,
        _: BlockUpdateFlags,
    ) -> Result<bool, api::LevelWriteError> {
        self.contents.remove(&pos);
        if self.block_state_has_block_entity(s) == Some(true) {
            self.contents.insert(pos, Compound::new());
        }
        // The old plate hears the write before the transfer can commit or roll back.
        let old = self.blocks.insert(pos, s).unwrap_or_else(|| state(0));
        if old != s && [old, s].iter().any(|&b| api::LevelHost::state_block(self, b) == Some(swivel::BASE)) {
            api::BlockPart::on_block_state_change(
                &swivel::Bearing,
                api::LevelSide::Server(self),
                &mut api::OnBlockStateChangeEvent {
                    dimension: api::LevelDimension::Overworld,
                    pos: api::BlockPos::new(pos[0], pos[1], pos[2]),
                    state: s, old, new: s, predicted: false,
                },
            );
        }
        if old != s
            && api::LevelHost::state_block(self, old).is_some_and(crate::is_nameplate)
        {
            api::BlockPart::on_block_state_change(
                &nameplate::Plate,
                api::LevelSide::Server(self),
                &mut api::OnBlockStateChangeEvent {
                    dimension: api::LevelDimension::Overworld,
                    pos: api::BlockPos::new(pos[0], pos[1], pos[2]),
                    state: old,
                    old,
                    new: s,
                    predicted: false,
                },
            );
        }
        Ok(true)
    }
}
impl BlockEntitiesBackendMut for World {
    fn block_entity_replace_data(
        &mut self,
        be: api::BlockEntityRef,
        data: Compound,
    ) -> Result<bool, api::BlockEntityError> {
        self.contents.insert(be.fields().position, data);
        Ok(true)
    }
}

#[test]
fn two_viewers_cannot_overwrite_a_newer_slot_and_disk_full_rolls_back() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    let pos = [10, 65, 10];
    world.blocks.insert(pos, state(3));
    world.contents.insert(pos, Compound::new());
    load(&world);
    let (id, _) = assemble_at(&mut world, DIM, pos, None).unwrap();
    let target = (id, 0);
    {
        let mut s = lock();
        s.viewers.extend([(1, target), (2, target)]);
        let mut first = s.vessels[&id].cargo[0].clone();
        let stale = first.clone();
        let mut item = Compound::new();
        item.insert("id".into(), Tag::String("minecraft:iron_ingot".into()));
        item.insert("count".into(), Tag::Int(3));
        item.insert("Slot".into(), Tag::Byte(0));
        first.store_slots(Compound::new(), [(0, item)].into()).unwrap();
        commit_cargo(&world, &mut s, 1, target, first).unwrap();
        assert!(commit_cargo(&world, &mut s, 2, target, stale).is_err());
        let mut fresh = s.vessels[&id].cargo[0].clone();
        fresh.replace_data(&Compound::new()).unwrap();
        world.refuse_save = true;
        assert!(commit_cargo(&world, &mut s, 2, target, fresh.clone()).is_err());
        assert_eq!(s.vessels[&id].cargo[0].read_items(), vec![(0, "minecraft:iron_ingot".into(), 3)]);
        world.refuse_save = false;
        commit_cargo(&world, &mut s, 2, target, fresh).unwrap();
    }
    clear();
    load(&world);
    assert!(lock().vessels[&id].cargo[0].read_items().is_empty());
    clear();
}

#[test]
fn moving_tank_fills_from_motor_and_lands_with_its_new_air() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    let tank = [10,65,10];
    let motor = [10,66,10];
    for (pos, i) in [(tank,11),(motor,10)] {
        world.blocks.insert(pos,state(i));
        world.contents.insert(pos,Compound::new());
    }
    load(&world);
    lock().glued_boxes.insert(DIM.into(),vec![[tank,motor]]);
    let (id, _) = assemble_at(&mut world,DIM,tank,None).unwrap();
    {
        let mut state = lock();
        let v = state.vessels.get_mut(&id).unwrap();
        sublevel::configure(&mut v.body.blocks[1], &mut v.cargo[1], 128).unwrap();
        v.body.velocity = [1.,0.,0.];
        let batch = sublevel::Batch::capture(v);
        v.body.step(0.05, Default::default(), |_| false);
        batch.tick(&mut world,&mut v.body).unwrap().apply(v);
        let packet = sublevel::instruments(&v.body);
        let Some(ServerMsg::Drives{readings,..}) = ServerMsg::decode(&packet.encode()) else { panic!("drive packet") };
        assert_eq!((readings[0].rpm,readings[0].stress),(-128.,512.));
    }
    save(&world);
    clear();
    load(&world);
    disassemble_vessel(&mut world,id,None).unwrap();
    assert_eq!(world.contents[&tank].get(&"Air".into()),Some(&Tag::Int(1)));
    assert_eq!(world.contents[&motor].get(&"ScrollValue".into()),Some(&Tag::Int(128)));
    clear();
}

#[test]
fn crank_reverses_and_expires_without_pilot_fallback() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    let crank = [10,65,10];
    let prop = [11,65,10];
    world.blocks.insert(crank,state(12));
    world.contents.insert(crank,Compound::new());
    world.blocks.insert(prop,state(13));
    load(&world);
    lock().glued_boxes.insert(DIM.into(),vec![[crank,prop]]);
    let (id, _) = assemble_at(&mut world,DIM,crank,None).unwrap();
    let mut state = lock();
    let v = state.vessels.get_mut(&id).unwrap();
    sublevel::configure(&mut v.body.blocks[0],&mut v.cargo[0], -1).unwrap();
    for t in 0..11 {
        let batch = sublevel::Batch::capture(v);
        v.body.step(0.05, PilotInput { throttle: 1., ..Default::default() }, |_| false);
        batch.tick(&mut world,&mut v.body).unwrap().apply(v);
        assert_eq!(v.body.engine_rpm, if t < 10 { 32. } else { 0. });
    }
    drop(state);
    clear();
}

#[test]
fn motor_setting_rebuilds_from_saved_cargo_and_survives_refused_landing() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    let pos = [10, 65, 10];
    let mut data = Compound::new();
    data.insert("ScrollValue".into(), Tag::Int(-80));
    data.insert("Custom".into(), Tag::String("kept".into()));
    world.blocks.insert(pos, state(9));
    world.contents.insert(pos, data.clone());
    load(&world);
    let (id, _) = assemble_at(&mut world, DIM, pos, None).unwrap();
    clear();
    load(&world);
    {
        let saved = lock();
        let vessel = &saved.vessels[&id];
        let machine = vessel.body.blocks[0].machine.as_ref().unwrap();
        assert_eq!(machine.target, Some(-80));
        let packet = ServerMsg::Snapshot(vessel.snapshot(None)).encode();
        let Some(ServerMsg::Snapshot(snap)) = ServerMsg::decode(&packet) else {
            panic!("missing motor snapshot");
        };
        assert_eq!(snap.blocks[0].state.as_deref(), Some(STATES[9]));
        assert!(!packet.windows(4).any(|w| w == b"kept"));
    }
    world.refuse_save = true;
    assert!(disassemble_vessel(&mut world, id, None).is_err());
    assert!(!world.contents.contains_key(&pos));
    world.refuse_save = false;
    disassemble_vessel(&mut world, id, None).unwrap();
    assert_eq!(world.contents[&pos], data);
    clear();
}

#[test]
fn shared_name_survives_failed_save_landing_and_reassembly() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    let [root, first, second] = [[10, 65, 10], [11, 65, 10], [12, 65, 10]];
    for (pos, s) in [(root, 2), (first, 7), (second, 8)] {
        world.blocks.insert(pos, state(s));
    }
    load(&world);
    lock().glued_boxes.insert(DIM.into(), vec![[root, second]]);
    let (id, count) = assemble_at(&mut world, DIM, root, None).unwrap();
    assert_eq!(count, 3);
    // The initial save omits the new fields, just like an older world.
    clear();
    load(&world);
    let eye = [11.0, 66.5, 8.0];
    for (dimension, at, index) in [
        ("minecraft:the_nether", eye, 1),
        (DIM, [0.0; 3], 1),
        (DIM, eye, 0),
        (DIM, eye, 3),
    ] {
        assert!(!nameplate::rename(&world, dimension, at, id, index, "No").unwrap());
    }
    assert!(lock().vessels[&id].name.is_empty());
    assert!(nameplate::rename(&world, DIM, eye, id, 1, "Garuda ✈").unwrap());
    world.refuse_save = true;
    assert!(nameplate::rename(&world, DIM, eye, id, 2, "Lost").is_err());
    assert_eq!(lock().vessels[&id].name, "Garuda ✈");
    world.refuse_save = false;
    clear();
    load(&world);
    assert_eq!(lock().vessels[&id].name, "Garuda ✈");
    assert!(nameplate::rename(&world, DIM, eye, id, 2, "Rajawali").unwrap());
    disassemble_vessel(&mut world, id, None).unwrap();
    clear();
    load(&world);
    for pos in [first, second] {
        assert_eq!(lock().landed_names[&(DIM.into(), pos)], "Rajawali");
    }
    world.refuse_save = true;
    assert!(assemble_at(&mut world, DIM, second, None).is_err());
    world.refuse_save = false;
    assert_eq!(lock().landed_names[&(DIM.into(), second)], "Rajawali");
    let (new_id, _) = assemble_at(&mut world, DIM, second, None).unwrap();
    assert_eq!(lock().vessels[&new_id].name, "Rajawali");
    assert!(nameplate::rename(&world, DIM, eye, new_id, 0, "").unwrap());
    disassemble_vessel(&mut world, new_id, None).unwrap();
    assert!(lock().landed_names.is_empty());
    clear();
}

#[test]
fn breaking_a_landed_plate_does_not_rename_its_replacement() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    let pos = [10, 65, 10];
    world.blocks.insert(pos, state(7));
    load(&world);
    let level = world.level(DIM).unwrap();
    let (id, _) = assemble_at(&mut world, DIM, pos, None).unwrap();
    assert!(nameplate::rename(&world, DIM, [10.5, 66.5, 8.0], id, 0, "Biru").unwrap());
    disassemble_vessel(&mut world, id, None).unwrap();

    // Changing the colour in place keeps the name. Breaking and replacing it loses it.
    world
        .level_set_block(level, pos, state(8), BlockUpdateFlags::CLIENTS)
        .unwrap();
    assert_eq!(lock().landed_names[&(DIM.into(), pos)], "Biru");
    for block in [state(0), state(8)] {
        world
            .level_set_block(level, pos, block, BlockUpdateFlags::CLIENTS)
            .unwrap();
    }
    save(&world);
    clear();
    load(&world);
    let (new_id, _) = assemble_at(&mut world, DIM, pos, None).unwrap();
    assert!(lock().vessels[&new_id].name.is_empty());
    clear();
}

#[test]
fn staff_releases_regrabs_and_places_before_shutdown() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    let pos = [3, 65, 7];
    world.blocks.insert(pos, state(5));
    load(&world);
    let (id, _) = assemble_at(&mut world, DIM, pos, None).unwrap();
    let grab = || StaffGrab {
        vessel_id: id,
        grab_local: [0.5; 3],
        hold_dist: 3.0,
    };
    for _ in 0..2 {
        lock().grabs.insert(7, grab());
        assert!(finish_staff_grab(&mut world, 7, false));
        assert!(!finish_staff_grab(&mut world, 7, false));
        assert!(lock().vessels.contains_key(&id));
    }
    lock().grabs.insert(7, grab());
    world.refuse_save = true;
    assert!(finish_staff_grab(&mut world, 7, true));
    assert_eq!(lock().grabs[&7].vessel_id, id);
    world.refuse_save = false;
    assert!(finish_staff_grab(&mut world, 7, true));
    assert_eq!(world.blocks[&pos], state(5));
    assert!(lock().grabs.is_empty());
    save(&world);
    clear();
    load(&world);
    assert!(lock().vessels.is_empty());
    clear();
}

#[test]
fn glued_cargo_survives_rollback_obstruction_and_world_reopen() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    let [root, chest, end] = [[10, 65, 10], [11, 65, 10], [12, 65, 10]];
    for (pos, s) in [(root, 14), (chest, 3), (end, 5)] {
        world.blocks.insert(pos, state(s));
        world.blocks.insert([pos[0], 64, 10], state(1));
    }
    let mut stack = Compound::new();
    stack.insert("id".into(), Tag::String("minecraft:diamond".into()));
    stack.insert("count".into(), Tag::Int(17));
    stack.insert("Slot".into(), Tag::Byte(5));
    let mut inventory = Compound::new();
    inventory.insert("Items".into(), Tag::List(vec![Tag::from(&stack)]));
    world.contents.insert(chest, inventory.clone());
    load(&world);
    lock().glued_boxes.insert(DIM.into(), vec![[root, chest]]);
    let glue = GlueSet::new(vec![GlueBox::span(chest, end)]);
    mod_create::write_super_glue(&mut world, &glue).unwrap();

    world.refuse_save = true;
    assert!(assemble_at(&mut world, DIM, root, None).is_err());
    assert_eq!(mod_create::read_super_glue(&mut world).unwrap(), glue);
    assert_eq!(world.contents.get(&chest), Some(&inventory));
    assert!(lock().vessels.is_empty());
    world.refuse_save = false;
    let (id, count) = assemble_at(&mut world, DIM, root, Some(7)).unwrap();
    assert_eq!(count, 3);
    let snapshot = lock().vessels[&id].snapshot(None);
    let chest_model = snapshot
        .blocks
        .iter()
        .find(|b| b.block_id == "minecraft:chest")
        .unwrap();
    assert_eq!(chest_model.state.as_deref(), Some(STATES[3]));
    for x in 10..=12 {
        assert_eq!(world.blocks[&[x, 64, 10]], state(1));
        assert_eq!(world.blocks[&[x, 65, 10]], state(0));
    }
    assert!(
        mod_create::read_super_glue(&mut world)
            .unwrap()
            .boxes
            .is_empty()
    );
    {
        let mut s = lock();
        let body = &mut s.vessels.get_mut(&id).unwrap().body;
        body.orientation =
            aeronautics_physics::quat_from_euler(-std::f64::consts::FRAC_PI_2, 0., 0.);
        // Place the centre of the root block at (20.5,75.5,20.5).
        let old = body.local_to_world([0.5; 3]);
        for (i, target) in [20.5, 75.5, 20.5].into_iter().enumerate() {
            body.position[i] += target - old[i];
        }
    }
    let target = [20, 75, 21];
    world.blocks.insert(target, state(1));
    assert!(disassemble_vessel(&mut world, id, None).is_err());
    assert_eq!(world.blocks[&target], state(1));
    assert_eq!(lock().pilots.get(&7), Some(&id));
    world.blocks.remove(&target);
    save(&world);
    let saved = world.file.borrow().clone();
    world.refuse_save = true;
    assert!(disassemble_vessel(&mut world, id, None).is_err());
    assert_eq!(*world.file.borrow(), saved);
    assert_eq!(lock().pilots.get(&7), Some(&id));
    assert!(world.contents.get(&target).is_none());
    assert_eq!(world.blocks[&target], state(0));
    assert!(
        mod_create::read_super_glue(&mut world)
            .unwrap()
            .boxes
            .is_empty()
    );
    world.refuse_save = false;
    clear();
    load(&world);
    assert!(lock().pilots.is_empty());
    let mut incomplete: serde_json::Value =
        serde_json::from_slice(saved.as_deref().unwrap()).unwrap();
    let cargo = incomplete["vessels"][id.to_string()]["cargo"]
        .as_array_mut()
        .unwrap();
    let chest = cargo.iter_mut().find(|c| c["state"] == STATES[3]).unwrap();
    chest.as_object_mut().unwrap().remove("nbt");
    world
        .file
        .replace(Some(serde_json::to_vec(&incomplete).unwrap()));
    load(&world);
    assert!(disassemble_vessel(&mut world, id, None).is_err());
    assert!(world.contents.get(&target).is_none());
    world.file.replace(saved.clone());
    load(&world);
    assert_eq!(disassemble_vessel(&mut world, id, None).unwrap(), 3);
    assert_eq!(world.blocks[&target], state(4));
    assert_eq!(world.contents.get(&target), Some(&inventory));
    assert_eq!(lock().glued_boxes[DIM], vec![[[20, 75, 20], target]]);
    assert_eq!(
        mod_create::read_super_glue(&mut world).unwrap().boxes,
        vec![GlueBox::span(target, [20, 75, 22])]
    );
    // An otherwise valid save must not land two cargo records into one cell.
    let mut corrupt: State = serde_json::from_slice(&saved.unwrap()).unwrap();
    let blocks = &mut corrupt.vessels.get_mut(&id).unwrap().body.blocks;
    blocks[1].local = blocks[0].local;
    let bytes = serde_json::to_vec(&corrupt).unwrap();
    world.file.replace(Some(bytes.clone()));
    load(&world);
    assert!(!lock().loaded);
    save(&world);
    assert_eq!(world.file.borrow().as_ref(), Some(&bytes));
}

#[test]
fn only_the_sticky_end_of_a_chassis_connects_from_either_seed() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let chassis = [10, 65, 10];
    let attached = [11, 65, 10];
    let dry_end = [9, 65, 10];
    let side = [10, 65, 11];
    for seed in [chassis, attached] {
        let mut world = World::default();
        world.blocks.extend([
            (chassis, state(6)),
            (attached, state(2)),
            (dry_end, state(2)),
            (side, state(2)),
        ]);
        load(&world);
        let (_, count) = assemble_at(&mut world, DIM, seed, None).unwrap();
        assert_eq!(count, 2);
        assert_eq!(
            [world.blocks[&chassis], world.blocks[&attached]],
            [state(0); 2]
        );
        assert_eq!([world.blocks[&dry_end], world.blocks[&side]], [state(2); 2]);
    }
}

#[test]
fn unreadable_save_is_never_overwritten() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let world = World::default();
    world.file.replace(Some(b"{truncated".to_vec()));
    load(&world);
    assert!(!lock().loaded);
    save(&world);
    assert_eq!(world.file.borrow().as_deref(), Some(&b"{truncated"[..]));
}

#[test]
fn walking_into_a_hull_only_stops_the_player_and_explicit_drives_still_work() {
    use create_kinetics::rules::collider::EntityBody;
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    for width in [1, 9] {
        let mut world = World::default();
        for x in 0..width {
            for z in 0..width {
                world.blocks.insert([x, 65, z], state(5));
            }
        }
        load(&world);
        lock().glued_boxes.insert(DIM.into(), vec![[[0, 65, 0], [width-1, 65, width-1]]]);
        let (id, count) = assemble_at(&mut world, DIM, [0, 65, 0], None).unwrap();
        assert_eq!(count, (width * width) as usize);
        let mut vessel = lock().vessels[&id].clone();
        let snap = vessel.snapshot(None);
        let hull = vessel.ensure_hull(None);
        let mut player = EntityBody::new([-0.26, 65.0, 0.5], 0.6, 1.8);
        player.motion = [0.2, 0.0, 0.0];
        player.max_up_step = 0.6;
        assert!(crate::entity_collision::collide(&hull, &snap, (snap.position, snap.orientation),
            &mut player, &mut |motion, _| motion).is_some());
        assert!(player.motion[0].abs() < 1e-6);
        vessel.last_input.throttle = 1.0;
        let drive = vessel.take_drive(None);
        assert_eq!(drive, VesselDrive::default());
        let air = |_: Pos| -> &[[f64; 6]] { &[] };
        aeronautics_physics::step_vessels_with_drives(&mut [&mut vessel.body], &[drive], 0.05, &air);
        assert!(vessel.body.velocity[1] < 0.0);
        assert!(vessel.body.velocity[0].abs() < 1e-6 && vessel.body.velocity[2].abs() < 1e-6);
        vessel.pilot = Some(7);
        assert_eq!(vessel.take_drive(None).input.throttle, 0.0);
        vessel.pilot_seat = Some([0; 3]); // An iron block cannot be a station.
        assert_eq!(vessel.take_drive(None).input.throttle, 0.0);
        vessel.pilot = None;
        vessel.pilot_seat = None;
        let grab = GrabTarget { target_world: [2., 67., 0.], grab_local: [0.5; 3] };
        assert_eq!(vessel.take_drive(Some(grab)).grab, Some(grab));
        vessel.pending_impulse[0] = 8.0 * vessel.body.mass.total_mass;
        let drive = vessel.take_drive(None);
        aeronautics_physics::step_vessels_with_drives(&mut [&mut vessel.body], &[drive], 0.05, &air);
        assert!(vessel.body.velocity[0] > 5.0);
        assert_eq!(vessel.take_drive(None), VesselDrive::default());
        clear();
    }
}

#[test]
fn only_a_seated_owner_drives_and_switching_is_transactional() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    let [deck, chair, wheel] = [[1, 65, 0], [0, 65, 0], [10, 65, 0]];
    for (pos, block) in [(deck, 5), (chair, 14), (wheel, 15)] {
        world.blocks.insert(pos, state(block));
    }
    load(&world);
    lock().glued_boxes.insert(DIM.into(), vec![[chair, deck]]);
    assert!(assemble_at(&mut world, DIM, deck, Some(1)).is_err());
    assert_eq!(world.blocks[&deck], state(5));
    let (first, _) = assemble_at(&mut world, DIM, chair, None).unwrap();
    let input = PilotInput { throttle: -1.0, yaw: 0.4, pitch: 0.5, roll: -0.7, vertical: 0.8, brake: true };
    {
        let mut s = lock();
        assert_eq!(s.nearest_station(DIM, [0.5, 66., 0.5], 4.5), Some((first, [0; 3])));
        assert!(s.nearest_station(DIM, [5.5, 66., 0.5], 4.5).is_none());
        assert!(s.nearest_station("elsewhere", [0.5, 66., 0.5], 4.5).is_none());
        assert!(s.sit(1, DIM, first, [1, 0, 0]).is_err());
        assert!(s.sit(1, "elsewhere", first, [0; 3]).is_err());
        assert_eq!(s.sit(1, DIM, first, [0; 3]).unwrap().len(), 1);
        assert!(s.sit(1, DIM, first, [0; 3]).unwrap().is_empty());
        assert!(s.sit(2, DIM, first, [0; 3]).is_err());
        assert!(s.nearest_station(DIM, [0.5, 66., 0.5], 4.5).is_none());
        s.controls(2, DIM, first, input);
        s.controls(1, "elsewhere", first, input);
        assert_eq!(s.vessels[&first].last_input, PilotInput::default());
        s.controls(1, DIM, first, input);
        assert_eq!(s.vessels.get_mut(&first).unwrap().take_drive(None).input, input);
        for _ in 0..9 { assert!(s.expire_controls(DIM, |_| true).is_empty()); }
        assert_eq!(s.vessels[&first].last_input, input);
        assert!(s.expire_controls(DIM, |_| true).is_empty());
        assert_eq!(s.vessels[&first].last_input, PilotInput::default());
        s.controls(1, DIM, first, input);
    }
    world.refuse_save = true;
    assert!(assemble_at(&mut world, DIM, wheel, Some(1)).is_err());
    assert_eq!(lock().pilots.get(&1), Some(&first));
    assert_eq!(lock().vessels[&first].last_input, input);
    world.refuse_save = false;
    let (second, _) = assemble_at(&mut world, DIM, wheel, Some(1)).unwrap();
    {
        let mut s = lock();
        assert_eq!(s.vessels[&first].pilot, None);
        assert_eq!(s.vessels[&first].last_input, PilotInput::default());
        assert!(s.vessels[&second].seated());
        s.controls(1, DIM, first, input);
        assert_eq!(s.vessels[&first].last_input, PilotInput::default());
        assert_eq!(s.sit(1, DIM, first, [0; 3]).unwrap().len(), 2);
        assert!(s.sit(2, DIM, second, [0; 3]).is_ok());
        assert_eq!(s.expire_controls(DIM, |id| id != 1).len(), 1);
        assert!(s.leave(1).is_none());
        assert!(s.leave(2).is_some());
        assert!(s.pilots.is_empty());
    }
    clear();
}

#[path = "smart_tests.rs"]
mod smart_tests;

#[test]
fn swivel_wrench_rotates_inventory_and_glue_atomically_and_reassembles() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    load(&world);
    let level = world.level(DIM).unwrap();
    let [base, root, chest, landed] = [[10, 64, 10], [10, 65, 10], [11, 65, 10], [10, 65, 11]];
    let flags = BlockUpdateFlags::CLIENTS;
    world.level_set_block(level, base, state(22), flags).unwrap();
    assert_eq!(lock().bearings.get(&(DIM.into(), base)), Some(&false));
    world.blocks.insert(root, state(5));
    world.blocks.insert(chest, state(3));
    let mut cargo = Compound::new();
    cargo.insert("CustomName".into(), Tag::String("Rotor".into()));
    let mut item = Compound::new();
    item.insert("id".into(), Tag::String("minecraft:iron_ingot".into()));
    item.insert("count".into(), Tag::Int(8));
    item.insert("Slot".into(), Tag::Byte(0));
    cargo.insert("Items".into(), Tag::List(vec![Tag::Compound(item)]));
    world.contents.insert(chest, cargo.clone());
    lock().glued_boxes.insert(DIM.into(), vec![[root, chest]]);
    world.refuse_save = true;
    assert!(swivel::wrench(&mut world, DIM, base, STATES[22], 7).is_err());
    assert_eq!(world.blocks[&base], state(22));
    assert_eq!(world.contents[&chest], cargo);
    assert!(lock().vessels.is_empty());
    world.refuse_save = false;
    swivel::wrench(&mut world, DIM, base, STATES[22], 7).unwrap();
    assert_eq!(world.blocks[&base], state(23));
    clear();
    load(&world);
    {
        let mut s = lock();
        let v = s.vessels.get_mut(&1).unwrap();
        assert_eq!(v.cargo.len(), 2);
        assert_eq!(v.bearing_drive.unwrap().pivot, [10.5, 65.5, 10.5]);
        let bytes = ServerMsg::Snapshot(v.snapshot(None)).encode();
        let Some(ServerMsg::Snapshot(packet)) = ServerMsg::decode(&bytes) else {panic!("rotor snapshot")};
        assert_eq!(packet.blocks.len(), 3);
        let link = &packet.blocks[2];
        assert_eq!(link.block_id, swivel::LINK);
        assert_eq!(link.local, [0, -1, 0]);
        assert_eq!(link.shape, Some(vec![]));
        let h = std::f64::consts::FRAC_1_SQRT_2;
        v.body.orientation = [h, 0., -h, 0.];
    }
    world.blocks.insert(landed, state(1));
    assert!(swivel::wrench(&mut world, DIM, base, STATES[23], 7).is_err());
    assert_eq!(world.blocks[&landed], state(1));
    world.blocks.remove(&landed);
    world.refuse_save = true;
    assert!(swivel::wrench(&mut world, DIM, base, STATES[23], 7).is_err());
    assert_eq!(world.blocks[&base], state(23));
    assert_eq!(world.blocks[&root], state(0));
    assert!(!world.contents.contains_key(&landed));
    assert_eq!(lock().vessels[&1].cargo.len(), 2);
    world.refuse_save = false;
    swivel::wrench(&mut world, DIM, base, STATES[23], 7).unwrap();
    assert_eq!(world.blocks[&base], state(22));
    assert_eq!(world.blocks[&landed], state(4));
    assert_eq!(world.contents[&landed], cargo);
    assert_eq!(lock().glued_boxes[DIM], vec![[root, landed]]);
    assert!(lock().bearings[&(DIM.into(), base)]);
    swivel::wrench(&mut world, DIM, base, STATES[22], 7).unwrap();
    assert_eq!(lock().vessels[&2].cargo.len(), 2);
    clear();
}

#[test]
fn swivel_redstone_unlocks_and_a_broken_base_releases_the_rotor_intact() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    load(&world);
    let level = world.level(DIM).unwrap();
    let [base, motor] = [[10, 64, 10], [10, 65, 10]];
    world.blocks.insert(base, state(22));
    world.blocks.insert(motor, state(9));
    let mut data = Compound::new();
    data.insert("ScrollValue".into(), Tag::Int(-55));
    world.contents.insert(motor, data.clone());
    swivel::wrench(&mut world, DIM, base, STATES[22], 7).unwrap();
    world.signal = 15;
    swivel::tick(&mut world, level, DIM);
    assert!(lock().vessels[&1].bearing_drive.unwrap().unlocked);
    assert_eq!(world.blocks[&base], state(25));
    world.level_set_block(level, base, state(0), BlockUpdateFlags::CLIENTS).unwrap();
    swivel::tick(&mut world, level, DIM);
    assert!(lock().vessels[&1].bearing_drive.is_none());
    assert_eq!(lock().vessels[&1].snapshot(None).blocks.len(), 1);
    disassemble_vessel(&mut world, 1, None).unwrap();
    assert_eq!(world.contents[&motor], data);
    clear();
}

#[test]
fn horizontal_swivel_turns_a_motor_from_east_to_down() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    load(&world);
    let [base, motor] = [[10, 64, 10], [10, 64, 11]];
    world.blocks.insert(base, state(26));
    world.blocks.insert(motor, state(9));
    let mut data = Compound::new();
    data.insert("ScrollValue".into(), Tag::Int(72));
    world.contents.insert(motor, data.clone());
    swivel::wrench(&mut world, DIM, base, STATES[26], 7).unwrap();
    let h = std::f64::consts::FRAC_1_SQRT_2;
    lock().vessels.get_mut(&1).unwrap().body.orientation = [h, 0., 0., -h];
    swivel::wrench(&mut world, DIM, base, STATES[27], 7).unwrap();
    assert_eq!(world.blocks[&motor], state(10));
    assert_eq!(world.contents[&motor], data);
    clear();
}
