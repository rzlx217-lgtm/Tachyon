//! Exercise the server transfer entry points, including failures after world writes.
use super::*;
use mod_api::__private::game::{BackendMutRefOf, BackendRefOf, Fields};
use mod_api::prelude::*;
use mod_api::{self as api, Compound, ConfigFileError, ConfigFiles, ConfigPath, LevelRef, Tag};
use std::cell::RefCell;

const DIM: &str = "minecraft:overworld";
const STATES: [&str; 195] = [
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
    "simulated:swivel_bearing[assembled=true,facing=up,locking=always_locked,powered=false]",
    "simulated:swivel_bearing[assembled=true,facing=up,locking=always_locked,powered=true]",
    "simulated:swivel_bearing[assembled=true,facing=up,locking=locked_default,powered=false]",
    "simulated:swivel_bearing[assembled=true,facing=up,locking=locked_default,powered=true]",
    "simulated:swivel_bearing[assembled=true,facing=up,locking=unlocked_default,powered=false]",
    "simulated:swivel_bearing[assembled=true,facing=up,locking=unlocked_default,powered=true]",
    "simulated:swivel_bearing[assembled=true,facing=up,locking=always_unlocked,powered=false]",
    "simulated:swivel_bearing[assembled=true,facing=up,locking=always_unlocked,powered=true]",
    "simulated:swivel_bearing[assembled=false,facing=up,locking=always_unlocked,powered=false]",
    "simulated:swivel_bearing[assembled=false,facing=up,locking=always_unlocked,powered=true]",
    "simulated:swivel_bearing[assembled=false,facing=up,locking=locked_default,powered=false]",
    "simulated:swivel_bearing[assembled=false,facing=up,locking=locked_default,powered=true]",
    "aeronautics:wooden_propeller[facing=up,reversed=false]",
    "simulated:spring[facing=east,size=medium]",
    "simulated:spring[facing=east,size=large]",
    "simulated:spring[facing=east,size=small]",
    "simulated:spring[facing=west,size=medium]",
    "simulated:spring[facing=west,size=large]",
    "simulated:spring[facing=west,size=small]",
    "simulated:spring[facing=up,size=medium]",
    "simulated:spring[facing=up,size=large]",
    "simulated:spring[facing=up,size=small]",
    "simulated:spring[facing=down,size=medium]",
    "simulated:spring[facing=down,size=large]",
    "simulated:spring[facing=down,size=small]",
    "simulated:spring[facing=south,size=medium]",
    "simulated:spring[facing=south,size=large]",
    "simulated:spring[facing=south,size=small]",
    "simulated:spring[facing=north,size=medium]",
    "simulated:spring[facing=north,size=large]",
    "simulated:spring[facing=north,size=small]",
    "simulated:rope_winch[axis_along_first=true,facing=up]",
    "simulated:rope_connector[axis_along_first=false,facing=west]",
    "simulated:rope_connector[axis_along_first=false,facing=east]",
    "simulated:rope_winch[axis_along_first=false,facing=up]",
    "simulated:rope_connector[axis_along_first=false,facing=south]",
    "simulated:docking_connector[extended=false,facing=east,powered=false]",
    "simulated:docking_connector[extended=false,facing=east,powered=true]",
    "simulated:docking_connector[extended=true,facing=east,powered=true]",
    "simulated:docking_connector[extended=false,facing=west,powered=false]",
    "simulated:docking_connector[extended=false,facing=west,powered=true]",
    "simulated:docking_connector[extended=true,facing=west,powered=true]",
    "simulated:paired_docking_connector[facing=west]",
    "simulated:paired_docking_connector[facing=east]",
    "minecraft:redstone_block",
    "offroad:borehead_bearing[axis_along_first=true,facing=south]",
    "offroad:rockcutting_wheel[axis_along_first=false,facing=south]",
    "minecraft:bedrock",
    "minecraft:ancient_debris",
    "aeronautics:mounted_potato_cannon[axis_along_first=true,blocked=false,facing=south,powered=false]",
    "aeronautics:mounted_potato_cannon[axis_along_first=true,blocked=false,facing=south,powered=true]",
    "aeronautics:mounted_potato_cannon[axis_along_first=true,blocked=true,facing=south,powered=false]",
    "aeronautics:mounted_potato_cannon[axis_along_first=true,blocked=true,facing=south,powered=true]",
    "minecraft:mangrove_trapdoor[open=false]",
    "simulated:physics_assembler[face=floor,facing=north]",
    "simulated:torsion_spring[facing=east,powered=false]",
    "simulated:torsion_spring[facing=east,powered=true]",
    "create:sequenced_gearshift[axis=x,state=0,vertical=false]",
    "create:sequenced_gearshift[axis=x,state=1,vertical=false]",
    "minecraft:comparator[facing=north,mode=compare,powered=false]",
    "minecraft:comparator[facing=north,mode=subtract,powered=false]",
    "minecraft:glass",
    "simulated:redstone_inductor[facing=north,inverted=false,powered=false]",
    "simulated:redstone_inductor[facing=north,inverted=false,powered=true]",
    "simulated:redstone_inductor[facing=north,inverted=true,powered=false]",
    "simulated:redstone_inductor[facing=north,inverted=true,powered=true]",
    "aeronautics:propeller_bearing[facing=up]",
    "simulated:white_symmetric_sail[axis=x]",
    "simulated:white_symmetric_sail[axis=y]",
    "simulated:white_symmetric_sail[axis=z]",
    "simulated:red_symmetric_sail[axis=y]",
    "simulated:redstone_accumulator[facing=north,inverted=false,powered=false,powering=false,side_powered=false]",
    "simulated:redstone_accumulator[facing=north,inverted=false,powered=true,powering=false,side_powered=false]",
    "simulated:redstone_accumulator[facing=north,inverted=false,powered=true,powering=true,side_powered=false]",
    "simulated:redstone_accumulator[facing=north,inverted=false,powered=true,powering=true,side_powered=true]",
    "simulated:redstone_accumulator[facing=north,inverted=false,powered=false,powering=true,side_powered=true]",
    "simulated:redstone_accumulator[facing=north,inverted=false,powered=false,powering=false,side_powered=true]",
    "simulated:redstone_accumulator[facing=north,inverted=true,powered=false,powering=true,side_powered=true]",
    "offroad:wheel_mount[facing=east]",
    "simulated:directional_gearshift[axis_along_first=true,facing=north,left_powered=false,right_powered=false]",
    "simulated:directional_gearshift[axis_along_first=true,facing=north,left_powered=true,right_powered=false]",
    "simulated:directional_gearshift[axis_along_first=true,facing=north,left_powered=false,right_powered=true]",
    "simulated:directional_gearshift[axis_along_first=true,facing=north,left_powered=true,right_powered=true]",
    "simulated:directional_linked_receiver[facing=north,powered=false]",
    "simulated:directional_linked_receiver[facing=north,powered=true]",
    "simulated:modulating_linked_receiver[facing=north,powered=false]",
    "simulated:modulating_linked_receiver[facing=north,powered=true]",
    "aeronautics:adjustable_burner[powered=false,variant=fire]",
    "aeronautics:adjustable_burner[powered=true,variant=fire]",
    "aeronautics:adjustable_burner[powered=false,variant=soulful]",
    "aeronautics:adjustable_burner[powered=true,variant=soulful]",
    "simulated:auger_shaft[axis=x,encased=false,section=single]",
    "simulated:auger_shaft[axis=x,encased=false,section=end]",
    "simulated:auger_shaft[axis=x,encased=false,section=front]",
    "simulated:auger_shaft[axis=x,encased=false,section=middle]",
    "simulated:auger_cog[axis=x,encased=false,section=single]",
    "simulated:auger_cog[axis=x,encased=false,section=end]",
    "simulated:auger_cog[axis=x,encased=false,section=front]",
    "simulated:auger_cog[axis=x,encased=false,section=middle]",
    "simulated:auger_shaft[axis=x,encased=false,section=single,up=true]",
    "simulated:auger_shaft[axis=x,encased=false,section=single,up=false]",
    "simulated:black_portable_engine[facing=east,lit=false]",
    "simulated:black_portable_engine[facing=east,lit=true]",
    "simulated:gimbal_sensor[axis=x]",
    "simulated:gimbal_sensor[axis=z]",
    "simulated:auger_shaft[axis=y,encased=false,section=single]",
    "simulated:auger_shaft[axis=z,encased=false,section=single]",
    "simulated:auger_cog[axis=y,encased=false,section=single]",
    "simulated:auger_cog[axis=z,encased=false,section=single]",
    "simulated:redstone_magnet[facing=east,powered=false]",
    "simulated:redstone_magnet[facing=east,powered=true]",
    "simulated:analog_transmission[axis=x,powered=false]",
    "simulated:analog_transmission[axis=x,powered=true]",
    "minecraft:cake[bites=0]",
    "minecraft:cake[bites=1]",
    "minecraft:cake[bites=2]",
    "minecraft:cake[bites=3]",
    "minecraft:cake[bites=4]",
    "minecraft:cake[bites=5]",
    "minecraft:cake[bites=6]",
    "create_submarine:ballast_tank",
    "minecraft:chest[facing=west,type=single,waterlogged=false]",
    "aeronautics:levitite_blend[level=0]",
    "aeronautics:levitite_blend[level=2]",
    "aeronautics:levitite",
    "aeronautics:pearlescent_levitite",
    "minecraft:netherrack",
    "minecraft:soul_sand",
    "minecraft:clay",
    "minecraft:mud",
    "minecraft:packed_mud",
    "minecraft:coarse_dirt",
    "aeronautics:steam_vent[facing=north,powered=false,variant=iron,waterlogged=true]",
    "aeronautics:steam_vent[facing=north,powered=true,variant=iron,waterlogged=true]",
    "aeronautics:steam_vent[facing=north,powered=true,variant=gold,waterlogged=true]",
    "aeronautics:steam_vent[facing=north,powered=false,variant=gold,waterlogged=true]",
    "create:fluid_tank",
    "simulated:linked_typewriter[facing=north,powered=false]",
    "simulated:linked_typewriter[facing=north,powered=true]",
    "create:analog_lever[facing=east]",
    "create_quantum:launch_pad",
    "create_quantum:rocket_engine",
    "create_quantum:rocket_cockpit",
    "create_quantum:rocket_tank[fuel=empty]",
    "create_quantum:rocket_tank[fuel=partial]",
    "create_quantum:rocket_tank[fuel=full]",
    "create_quantum:cargo_module",
    "create_quantum:rocket_fin[facing=north]",
    "create_quantum:landing_tile",
    "create_quantum:pressure_chamber",
    "create_quantum:hull_panel",
    "create_quantum:thrust_frame",
    "create_quantum:heat_shield",
    "create_quantum:cabin_glass",
    "create_quantum:booster_clamp",
    "create_quantum:boarding_hatch",
    "create_quantum:flight_computer",
    "create_quantum:quantum_drive[axis=x,charge=full]",
    "create_quantum:rocket_fairing[facing=north]",
    "create_quantum:interstage",
    "create_quantum:payload_rack",
    "minecraft:shulker_box[facing=up]",
    "minecraft:black_shulker_box[facing=up]",
    "create_quantum:crew_seat",
    "create_quantum:heavy_thruster",
    "create_quantum:engine_bell",
    "create_quantum:fuel_manifold",
];

fn state(i: u32) -> BlockState {
    BlockStateRecord::new(api::__private::parts_installation::block_key(i), 0).into()
}

#[derive(Default)]
struct TestTags;

impl api::Tags for TestTags {
    fn key(&self, id: &api::Identifier) -> Option<api::TagKey> {
        api::__private::tag_key(id)
    }

    fn is_in_tag(&self, item: api::ItemKey, tag: api::TagKey) -> Option<bool> {
        api::__private::with_tag_name(tag, |name| {
            Some(match name? {
                "simulated:merging_glue" => {
                    item == api::__private::parts_installation::item_key(20)
                }
                "c:plates/gold" => item == api::__private::parts_installation::item_key(33),
                "c:plates/iron" => item == api::__private::parts_installation::item_key(34),
                "aeronautics:burner_fire" => {
                    item == api::__private::parts_installation::item_key(13)
                }
                "minecraft:soul_fire_base_blocks" => {
                    item == api::__private::parts_installation::item_key(14)
                }
                _ => false,
            })
        })
    }
}

struct JournalSnapshot {
    held: Option<ItemStack>,
    offhand: Option<ItemStack>,
    drops: usize,
    shots: usize,
    returned: usize,
    contents: HashMap<Pos, Compound>,
}

#[derive(Default)]
struct World {
    active: Option<&'static str>,
    transit: Option<(String, Vec3)>,
    crew: HashMap<u32, (String, Vec3)>,
    fuel_maps: HashMap<(&'static str, &'static str), Tag>,
    fuel_remainder: Option<(api::ItemKey, api::ItemKey)>,
    blocks: HashMap<Pos, BlockState>,
    contents: HashMap<Pos, Compound>,
    holder_generations: HashMap<Pos, u64>,
    chest_item_faces: HashMap<Pos, api::Direction>,
    refuse_item_slot: Option<Pos>,
    glue: api::Attachments,
    file: RefCell<Option<Vec<u8>>>,
    refuse_save: bool,
    signal: i32,
    signal_unavailable: bool,
    local_signals: HashMap<Pos, i32>,
    signals: HashMap<(Pos, api::Direction), i32>,
    neighbor_updates: Vec<Pos>,
    synced: Vec<Pos>,
    clock: Option<i64>,
    feet: Option<Vec3>,
    reach: Option<f64>,
    comparator_updates: Vec<Pos>,
    held: Option<ItemStack>,
    offhand: Option<ItemStack>,
    chest: Option<ItemStack>,
    refuse_chest: bool,
    tags: TestTags,
    returned: Vec<ItemStack>,
    journal: api::testing::FakeJournal<JournalSnapshot>,
    shots: Vec<(Vec3, Compound)>,
    refuse_shot: Option<usize>,
    refuse_ammo: bool,
    refuse_tire: bool,
    refuse_keys: bool,
    refuse_payload: bool,
    refuse_receiver: bool,
    refuse_gimbal: bool,
    refuse_block: Option<Pos>,
    clip: Option<Pos>,
    damage: Vec<(u32, String, f32)>,
    discarded: Vec<u32>,
    random: Option<api::LegacyRandom>,
    sounds: Vec<String>,
    sound_params: Vec<(Vec3, api::SoundSource, f32, f32)>,
    particles: Vec<(Vec3, Vec3, f64, i32)>,
    pushes: Vec<(u32, Vec3)>,
    creative: bool,
    deny_build: bool,
    sneaking: bool,
    actor: Option<PlayerRef>,
    online: Vec<PlayerRef>,
    bodies: Vec<(LevelRef, api::EntityRef, [Vec3; 2])>,
    stat_awards: Vec<(u128, api::StatType, String, i32)>,
    sent: Vec<(u128, PayloadBytes)>,
    drops: Vec<(Pos, ItemStack)>,
}

impl World {
    fn holder_data(&self, holder: api::BlockEntityRef) -> Option<&Compound> {
        let fields = holder.fields();
        (self.block_entity(fields.level, fields.position) == Some(holder))
            .then(|| self.contents.get(&fields.position))
            .flatten()
    }

    fn chest_port(&self, at: api::BlockSide) -> bool {
        self.level(DIM) == Some(at.level)
            && self
                .chest_item_faces
                .get(&at.pos)
                .copied()
                .is_some_and(|side| at.side == Some(side))
            && self.blocks.get(&at.pos) == Some(&state(3))
            && self.contents.contains_key(&at.pos)
    }

    fn saved_slot_zero(&self, pos: Pos) -> Option<ItemStack> {
        sublevel::read_single(self, self.contents.get(&pos)?)
            .ok()
            .flatten()
    }

    fn write_slot_zero(&mut self, pos: Pos, stack: Option<&ItemStack>) -> bool {
        let Some(mut data) = self.contents.get(&pos).cloned() else {
            return false;
        };
        if sublevel::write_single(self, &mut data, stack).is_err() {
            return false;
        }
        self.contents.insert(pos, data);
        true
    }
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
        keys,
        entities,
        living,
        items,
        block_states,
        block_entities,
        mod_state,
        tags,
        players
    )
);
impl KeysHost for World {
    fn block_key(&self, id: &str) -> Option<api::BlockKey> {
        if id == dock::HEAD {
            // This host numbers block states independently of their properties.
            Some(state(70).block())
        } else {
            None
        }
    }
}
const EXTRA_WHEEL_ITEMS: [(u32, &str); 8] = [
    (25, "offroad:small_tire"),
    (26, "offroad:large_tire"),
    (27, "offroad:monstrous_tire"),
    (28, "create:crushing_wheel"),
    (29, "create:water_wheel"),
    (30, "create:large_water_wheel"),
    (31, "offroad:rockcutting_wheel"),
    (32, "create:mechanical_roller"),
];

const FLUID_KEYS: [&str; 6] = [
    "minecraft:water",
    "minecraft:lava",
    "aeronautics:levitite_blend",
    "minecraft:flowing_water",
    "minecraft:flowing_lava",
    "aeronautics:flowing_levitite_blend",
];

impl KeysBackend for World {
    fn fluid_key_id(&self, key: api::FluidKey) -> String {
        FLUID_KEYS
            .iter()
            .enumerate()
            .find_map(|(i, id)| {
                (api::__private::parts_installation::fluid_key(i as u32 + 1) == key)
                    .then(|| (*id).into())
            })
            .expect("unknown test fluid")
    }
    fn item_key_id(&self, key: api::ItemKey) -> String {
        for (n, id) in [
            (100, "create_quantum:lunar_chart"),
            (101, "create_quantum:belt_chart"),
            (21, "minecraft:fire_charge"),
            (22, "minecraft:soul_torch"),
            (23, "minecraft:flint_and_steel"),
            (24, "minecraft:campfire"),
            (33, "example:gold_plate"),
            (34, "example:iron_plate"),
            (35, "create:golden_sheet"),
            (36, "create:iron_sheet"),
        ]
        .into_iter()
        .chain(EXTRA_WHEEL_ITEMS)
        {
            if key == api::__private::parts_installation::item_key(n) {
                return id.into();
            }
        }
        if key == api::__private::parts_installation::item_key(20) {
            return "minecraft:slime_ball".into();
        }
        if key == api::__private::parts_installation::item_key(19) {
            return dock::BASE.into();
        }
        if key == api::__private::parts_installation::item_key(18) {
            return "simulated:black_portable_engine".into();
        }
        if key == api::__private::parts_installation::item_key(17) {
            return portable_engine::CREATIVE_CAKE.into();
        }
        if key == api::__private::parts_installation::item_key(15) {
            return "create:copper_backtank".into();
        }
        if key == api::__private::parts_installation::item_key(16) {
            return "create:netherite_backtank".into();
        }
        if key == api::__private::parts_installation::item_key(11) {
            return "simulated:auger_shaft".into();
        }
        if key == api::__private::parts_installation::item_key(12) {
            return "simulated:auger_cog".into();
        }
        if key == api::__private::parts_installation::item_key(13) {
            return "minecraft:coal_block".into();
        }
        if key == api::__private::parts_installation::item_key(14) {
            return "minecraft:soul_sand".into();
        }
        if key == api::__private::parts_installation::item_key(10) {
            return "simulated:linked_typewriter".into();
        }
        if key == api::__private::parts_installation::item_key(9) {
            return "create:flywheel".into();
        }
        if key == api::__private::parts_installation::item_key(8) {
            return "offroad:tire".into();
        }
        if key == api::__private::parts_installation::item_key(7) {
            return "simulated:white_symmetric_sail".into();
        }
        if key == api::__private::parts_installation::item_key(1) {
            return spring::BLOCK.into();
        }
        if key == api::__private::parts_installation::item_key(6) {
            return "create:wrench".into();
        }
        if key == api::__private::parts_installation::item_key(5) {
            return "minecraft:potato".into();
        }
        if key == api::__private::parts_installation::item_key(4) {
            return "minecraft:cobblestone".into();
        }
        String::new()
    }
}
impl ItemsHost for World {
    fn max_damage(&self, item: api::ItemKey) -> Option<u32> {
        Some(
            if item == api::__private::parts_installation::item_key(23) {
                64
            } else {
                0
            },
        )
    }
    fn item_burn_time(&self, item: api::ItemKey) -> Option<i32> {
        (item == api::__private::parts_installation::item_key(13)).then_some(16_000)
    }
    fn max_stack_size(&self, _: api::ItemKey) -> Option<u32> {
        Some(64)
    }
    fn item_key(&self, id: &api::Identifier) -> Option<api::ItemKey> {
        match id.to_string().as_str() {
            dock::BASE => Some(api::__private::parts_installation::item_key(19)),
            "simulated:auger_shaft" => Some(api::__private::parts_installation::item_key(11)),
            "simulated:auger_cog" => Some(api::__private::parts_installation::item_key(12)),
            "minecraft:coal_block" => Some(api::__private::parts_installation::item_key(13)),
            "minecraft:soul_sand" => Some(api::__private::parts_installation::item_key(14)),
            "offroad:tire" => Some(api::__private::parts_installation::item_key(8)),
            "create:flywheel" => Some(api::__private::parts_installation::item_key(9)),
            "simulated:white_symmetric_sail" => {
                Some(api::__private::parts_installation::item_key(7))
            }
            spring::BLOCK => Some(api::__private::parts_installation::item_key(1)),
            crate::rope::COUPLING => Some(api::__private::parts_installation::item_key(2)),
            crate::plunger::ITEM => Some(api::__private::parts_installation::item_key(3)),
            "minecraft:cobblestone" => Some(api::__private::parts_installation::item_key(4)),
            "minecraft:potato" => Some(api::__private::parts_installation::item_key(5)),
            name => EXTRA_WHEEL_ITEMS.iter().find_map(|&(n, wheel)| {
                (name == wheel).then(|| api::__private::parts_installation::item_key(n))
            }),
        }
    }
}
impl TagsHost for World {
    fn fluid_is_same(&self, a: &str, b: &str) -> bool {
        [
            ["minecraft:water", "minecraft:flowing_water"],
            ["minecraft:lava", "minecraft:flowing_lava"],
            [
                "aeronautics:levitite_blend",
                "aeronautics:flowing_levitite_blend",
            ],
        ]
        .iter()
        .any(|pair| pair.contains(&a) && pair.contains(&b))
    }

    fn tags(&self) -> &dyn api::Tags {
        &self.tags
    }
    fn block_in_tag(&self, _: api::BlockKey, _: &str) -> Option<bool> {
        Some(false)
    }
}
impl ConfigHost for World {
    fn dimension(&self) -> &'static str {
        self.active.unwrap_or(DIM)
    }
}
impl EntitiesHost for World {
    fn entity(&self, id: u32) -> Option<api::EntityRef> {
        (id >= 1000).then(|| api::EntityRef::new(api::WorldEpoch::new(1), id))
    }
    fn level(&self, id: &str) -> Option<LevelRef> {
        (id == self.active.unwrap_or(DIM))
            .then(|| LevelRef::new(api::WorldEpoch::new(1), api::DimensionKey::OVERWORLD))
    }
}
impl BlockStatesHost for World {
    fn item_crafting_remainder(&self, stack: &ItemStack) -> Option<ItemStack> {
        let (fuel, container) = self.fuel_remainder?;
        (fuel == stack.item()).then(|| ItemStack::of(container))
    }
    fn fluid_key(&self, id: &str) -> Option<api::FluidKey> {
        let i = FLUID_KEYS.iter().position(|name| *name == id)?;
        Some(api::__private::parts_installation::fluid_key(i as u32 + 1))
    }
    fn block_state_id(&self, name: &str) -> Option<BlockState> {
        match name {
            "simulated:auger_shaft[axis=x]" => return Some(state(119)),
            "simulated:auger_cog[axis=x]" => return Some(state(123)),
            _ => {}
        }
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
    fn block_entity_identity(&self, level: LevelRef, pos: Pos) -> Option<api::BlockEntityRef> {
        self.block_entity(level, pos)
    }
    fn block_entity(&self, level: LevelRef, pos: Pos) -> Option<api::BlockEntityRef> {
        if self.level(self.active.unwrap_or(DIM)) != Some(level)
            || !self.contents.contains_key(&pos)
        {
            return None;
        }
        let generation = self
            .holder_generations
            .get(&pos)
            .copied()
            .unwrap_or_default();
        Some(api::__private::game::block_entity_ref(
            level, pos, generation,
        ))
    }
}
impl ModStateHost for World {
    fn attachments(&mut self) -> &mut dyn api::AttachmentStore {
        &mut self.glue
    }
}
impl LivingHost for World {
    fn living(&self, entity: api::EntityRef) -> Option<api::LivingRef> {
        self.online
            .iter()
            .any(|p| p.entity() == entity)
            .then(|| api::LivingRef::new(entity))
    }
}
impl PlayersHost for World {
    fn player(&self, uuid: u128) -> Option<PlayerRef> {
        self.online.iter().copied().find(|p| p.uuid() == uuid)
    }
}
impl api::ServerHost for World {
    fn backend_mut(&mut self) -> Option<api::BackendMutRef<'_>> {
        Some(api::BackendMutRef::of(self))
    }
}
api::impl_server_host_areas!(
    World,
    except(
        config,
        services,
        mod_state,
        entities,
        block_entities,
        block_states
    )
);
impl BlockStatesServerHost for World {
    fn set_block_property(&mut self, pos: Pos, key: &str, value: &str) -> bool {
        let Some(&old) = self.blocks.get(&pos) else {
            return false;
        };
        let Some(name) = BlockStatesHost::block_state_string(self, old) else {
            return false;
        };
        let Some((block, _)) = name.split_once('[') else {
            return false;
        };
        let Some(s) = BlockStatesHost::block_state_id(self, &format!("{block}[{key}={value}]"))
        else {
            return false;
        };
        self.blocks.insert(pos, s);
        s != old
    }
}
impl BlockEntitiesServerHost for World {
    fn block_entity_sync(&mut self, pos: Pos) {
        self.synced.push(pos);
    }
}
impl EntitiesServerHost for World {
    fn summon(&mut self, dim: &str, kind: &str, pos: Vec3, nbt: Compound) -> Option<u32> {
        assert_eq!((dim, kind), (DIM, "minecraft:snowball"));
        if self.refuse_shot == Some(self.shots.len()) {
            return None;
        }
        self.shots.push((pos, nbt));
        Some(1000 + self.shots.len() as u32)
    }
}
impl ModStateServerHost for World {
    fn transaction_current(&self) -> Option<api::Transaction> {
        self.journal.current()
    }
    fn transaction_open(&mut self) -> api::TransactionSeal {
        self.journal.open(JournalSnapshot {
            held: self.held.clone(),
            offhand: self.offhand.clone(),
            drops: self.drops.len(),
            shots: self.shots.len(),
            returned: self.returned.len(),
            contents: self.contents.clone(),
        })
    }
    fn transaction_close(&mut self, seal: &api::TransactionSeal, commit: bool) {
        if let Some(before) = self.journal.close(seal, commit) {
            self.held = before.held;
            self.offhand = before.offhand;
            self.drops.truncate(before.drops);
            self.shots.truncate(before.shots);
            self.returned.truncate(before.returned);
            self.contents = before.contents;
        }
    }
}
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
    fn acting_player(&self) -> Option<PlayerRef> {
        self.actor
    }
    fn server_players(&self) -> Vec<PlayerRef> {
        self.online.clone()
    }
}
impl api::Backend for World {}
impl DataMapsBackend for World {
    fn data_map_value(
        &self,
        registry: &str,
        entry: &str,
        map: &str,
    ) -> Result<Option<Tag>, api::DataMapError> {
        if registry != "minecraft:item" {
            return Err(api::DataMapError::UnknownType);
        }
        Ok(self.fuel_maps.get(&(map, entry)).cloned())
    }
}
api::impl_backend_areas!(
    World,
    except(
        data_maps,
        levels,
        block_states,
        block_entities,
        players,
        entities,
        living,
        keys,
        items
    )
);
impl ItemsBackend for World {
    fn container_size(&self, at: api::BlockSide) -> Option<usize> {
        self.chest_port(at).then_some(1)
    }

    fn container_stack(&self, at: api::BlockSide, slot: usize) -> Option<ItemStack> {
        (slot == 0 && self.chest_port(at))
            .then(|| self.saved_slot_zero(at.pos))
            .flatten()
    }
}
impl ItemsBackendMut for World {
    fn container_extract(
        &mut self,
        at: api::BlockSide,
        slot: usize,
        max: u32,
        tx: &api::Transaction,
    ) -> Option<ItemStack> {
        if !self.journal.holds(tx) {
            return None;
        }
        let split = self.container_stack(at, slot)?.split(max);
        if split.taken.is_none() || !self.write_slot_zero(at.pos, split.remainder.as_ref()) {
            return None;
        }
        split.taken
    }
}
impl EntitiesBackend for World {
    fn entity_is_passenger(&self, _: api::EntityRef) -> Option<bool> {
        Some(false)
    }
    fn entity_is_vehicle(&self, _: api::EntityRef) -> Option<bool> {
        Some(false)
    }
    fn entity_vehicle(&self, _: api::EntityRef) -> Option<api::EntityRef> {
        None
    }
    fn entity_eye_height(&self, _: api::EntityRef) -> Option<f64> {
        Some(1.62)
    }
    fn entity_rotation(&self, _: api::EntityRef) -> Option<[f32; 2]> {
        Some([0.; 2])
    }
    fn entity_velocity(&self, entity: api::EntityRef) -> Option<Vec3> {
        (entity.id() == 1001).then_some([0., 0., 2.5])
    }
    fn entity_position(&self, entity: api::EntityRef) -> Option<Vec3> {
        self.crew.get(&entity.id()).map(|p| p.1).or(self.feet)
    }
}
impl PlayersClientBackend for World {}
impl PlayersClientBackendMut for World {}
impl LivingClientBackend for World {}
impl LivingBackend for World {
    fn living_attribute_value(&self, _: api::LivingRef, id: &str) -> Option<f64> {
        (id == "minecraft:block_interaction_range")
            .then_some(self.reach)
            .flatten()
    }
    fn living_health(&self, _: api::LivingRef) -> Option<f32> {
        Some(20.)
    }
    fn living_equipment(&self, _: api::LivingRef, slot: EquipmentSlot) -> Option<ItemStack> {
        match slot {
            EquipmentSlot::MainHand => self.held.clone(),
            EquipmentSlot::OffHand => self.offhand.clone(),
            _ => None,
        }
    }
}
impl PlayersBackend for World {
    fn player_is_fake(&self, _: PlayerRef) -> Option<bool> {
        Some(false)
    }
    fn player_is_spectator(&self, _: PlayerRef) -> Option<bool> {
        Some(false)
    }
    fn player_is_secondary_use_active(&self, _: PlayerRef) -> Option<bool> {
        Some(self.sneaking)
    }
    fn player_game_mode(&self, _: PlayerRef) -> Option<api::GameMode> {
        None
    }
    fn player_dimension(&self, p: PlayerRef) -> Option<api::Identifier> {
        if let Some((dim, _)) = self.crew.get(&p.entity().id()) {
            return api::Identifier::parse(dim).ok();
        }
        api::Identifier::parse(self.active.unwrap_or(DIM)).ok()
    }
    fn player_selected_slot(&self, _: PlayerRef) -> Option<usize> {
        Some(3)
    }
    fn player_inventory_slots(&self, _: PlayerRef) -> Option<Vec<(u32, ItemStack)>> {
        Some(
            self.held
                .clone()
                .map(|stack| (3, stack))
                .into_iter()
                .chain(self.chest.clone().map(|stack| (38, stack)))
                .chain(self.offhand.clone().map(|stack| (40, stack)))
                .collect(),
        )
    }
    fn player_may_build(&self, _: PlayerRef) -> Option<bool> {
        Some(!self.deny_build)
    }
    fn player_has_infinite_materials(&self, _: PlayerRef) -> Option<bool> {
        Some(self.creative)
    }
}
impl LevelsBackend for World {
    fn level_world_border(&self, _: LevelRef) -> Option<[f64; 4]> {
        Some([-512., -512., 512., 512.])
    }
    fn level_block_floor_height(&self, _: LevelRef, [x, y, z]: Pos) -> Option<f64> {
        self.blocks
            .get(&[x, y - 1, z])
            .filter(|s| **s != state(0))
            .map(|_| 0.)
    }
    fn level_should_tick_blocks_at(&self, _: LevelRef, pos: Pos) -> Option<bool> {
        Some(pos[0] < 512)
    }
    fn level_fluid_state(&self, _: LevelRef, pos: Pos) -> Option<api::FluidState> {
        let s = *self.blocks.get(&pos)?;
        let id = if s == state(150) || s == state(151) {
            3
        } else if s == state(16) {
            1
        } else if s == state(17) {
            2
        } else {
            return None;
        };
        Some(api::__private::fluid_state(
            api::__private::parts_installation::fluid_key(id),
            if s == state(151) { 6 } else { 8 },
            false,
            s != state(151),
        ))
    }
    fn level_fluid_height(&self, level: LevelRef, pos: Pos) -> Option<f32> {
        Some(f32::from(self.level_fluid_state(level, pos)?.amount) / 9.)
    }
    fn level_is_redstone_conductor(&self, _: LevelRef, pos: Pos) -> Option<bool> {
        Some(self.blocks.get(&pos) == Some(&state(1)))
    }
    fn level_random(&self, _: LevelRef) -> Option<api::LegacyRandom> {
        Some(
            self.random
                .clone()
                .unwrap_or_else(|| api::LegacyRandom::new(42)),
        )
    }
    fn level_clip(
        &self,
        _: LevelRef,
        from: Vec3,
        to: Vec3,
        blocks: api::ClipBlock,
        fluids: api::ClipFluid,
    ) -> Option<api::ClipHit> {
        assert_eq!(blocks, api::ClipBlock::Collider);
        assert_eq!(fluids, api::ClipFluid::None);
        Some(api::ClipHit {
            miss: self.clip.is_none(),
            block: self.clip.unwrap_or_default(),
            face: api::BlockFace::North,
            location: [0, 1, 2].map(|i| (from[i] + to[i]) / 2.),
            inside: false,
            world_border: false,
        })
    }
    fn level_entities_in(
        &self,
        level: LevelRef,
        min: Vec3,
        max: Vec3,
    ) -> Option<Vec<api::EntityRef>> {
        Some(
            self.bodies
                .iter()
                .filter_map(|(dim, entity, [lo, hi])| {
                    (*dim == level && (0..3).all(|i| lo[i] < max[i] && hi[i] > min[i]))
                        .then_some(*entity)
                })
                .collect(),
        )
    }
    fn level_block_face_sturdy(
        &self,
        _: LevelRef,
        pos: Pos,
        _: api::BlockFace,
        _: api::SupportType,
    ) -> Option<bool> {
        Some(self.blocks.get(&pos).is_some_and(|&b| b == state(1)))
    }
    fn level_signal(&self, _: LevelRef, pos: Pos, side: api::Direction) -> Option<i32> {
        Some(self.signals.get(&(pos, side)).copied().unwrap_or_default())
    }
    fn level_best_neighbor_signal(&self, _: LevelRef, pos: Pos) -> Option<i32> {
        (!self.signal_unavailable)
            .then(|| self.local_signals.get(&pos).copied().unwrap_or(self.signal))
    }
    fn level_game_time(&self, _: LevelRef) -> Option<i64> {
        Some(self.clock.unwrap_or(10))
    }
    fn level_height(&self, _: LevelRef) -> Option<(i32, i32)> {
        if self.dimension().starts_with("create_quantum:") {
            return Some((0, mod_quantum_voyages::rocket::blueprint::SPACE_HEIGHT));
        }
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
    fn block_state_destroy_speed(&self, s: BlockState) -> Option<f32> {
        Some(if s == state(75) { -1. } else { 1.5 })
    }
    fn block_state_replaceable(&self, s: BlockState) -> Option<bool> {
        Some(s == state(0))
    }
    fn block_state_has_block_entity(&self, s: BlockState) -> Option<bool> {
        Some(
            (3..=4)
                .chain(9..=12)
                .chain(64..=69)
                .chain(77..=80)
                .chain(83..=84)
                .chain(90..=93)
                .chain(99..=114)
                .chain(119..=140)
                .chain([148, 149])
                .chain(160..=167)
                .chain(170..=174)
                .chain([185, 189, 190])
                .any(|i| s == state(i)),
        )
    }
}
impl BlockEntitiesBackend for World {
    fn block_entity_level(&self, be: api::BlockEntityRef) -> Option<LevelRef> {
        self.holder_data(be).map(|_| be.fields().level)
    }

    fn block_entity_position(&self, be: api::BlockEntityRef) -> Option<Pos> {
        self.holder_data(be).map(|_| be.fields().position)
    }

    fn block_entity_data(&self, be: api::BlockEntityRef) -> Option<Compound> {
        self.holder_data(be).cloned()
    }

    fn block_entity_item_slot(
        &self,
        be: api::BlockEntityRef,
        slot: u32,
    ) -> Result<Option<ItemStack>, api::BlockEntityItemError> {
        let data = self
            .holder_data(be)
            .ok_or(api::BlockEntityItemError::Stale)?;
        if slot != 0 {
            return Err(api::BlockEntityItemError::SlotOutOfBounds { slot, slots: 1 });
        }
        sublevel::read_single(self, data).map_err(|_| api::BlockEntityItemError::InvalidStack)
    }
}
impl api::BackendMut for World {}
api::impl_backend_mut_areas!(
    World,
    except(
        levels,
        block_entities,
        players,
        payloads,
        entities,
        items,
        living
    )
);
impl LivingBackendMut for World {
    fn living_hurt_and_break(
        &mut self,
        _: api::LivingRef,
        slot: EquipmentSlot,
        amount: i32,
    ) -> Option<ItemStack> {
        assert_eq!(slot, EquipmentSlot::MainHand);
        let item = self.held.as_ref()?;
        let damage = item.damage() + amount as u32;
        if damage >= self.max_damage(item.item())? {
            self.held.take()
        } else {
            self.held.as_mut()?.set_damage(damage);
            None
        }
    }
}
impl EntitiesBackendMut for World {
    fn entity_reset_fall_distance(&mut self, _: api::EntityRef) -> bool {
        true
    }
    fn entity_teleport_to_level(
        &mut self,
        entity: api::EntityRef,
        dim: &str,
        pos: Vec3,
        _: Option<[f32; 2]>,
    ) -> bool {
        if let Some(p) = self.crew.get_mut(&entity.id()) {
            *p = (dim.into(), pos);
            return true;
        }
        self.transit = Some((dim.into(), pos));
        true
    }
    fn entity_teleport_to(
        &mut self,
        entity: api::EntityRef,
        pos: Vec3,
        _: Option<[f32; 2]>,
    ) -> bool {
        if let Some(p) = self.crew.get_mut(&entity.id()) {
            p.1 = pos;
            return true;
        }
        self.feet = Some(pos);
        true
    }
    fn entity_uuid(&mut self, _: api::EntityRef) -> Option<u128> {
        None
    }
    fn entity_push(&mut self, entity: api::EntityRef, delta: Vec3) -> bool {
        self.pushes.push((entity.id(), delta));
        true
    }
    fn entity_hurt(
        &mut self,
        entity: api::EntityRef,
        kind: &str,
        amount: f32,
        direct: Option<api::EntityRef>,
        causing: Option<api::EntityRef>,
    ) -> Option<bool> {
        assert!(direct.is_none() && causing.is_none());
        self.damage.push((entity.id(), kind.into(), amount));
        Some(true)
    }
    fn entity_discard(&mut self, entity: api::EntityRef) -> bool {
        self.discarded.push(entity.id());
        true
    }
}
impl PayloadsBackendMut for World {
    fn player_send_payload(
        &mut self,
        player: PlayerRef,
        channel: &PayloadId,
        bytes: PayloadBytes,
    ) -> Result<api::PayloadAccepted, api::PayloadSendError> {
        assert_eq!(channel.0, PAYLOAD_ID);
        if self.refuse_payload {
            return Err(api::PayloadSendError::Backpressure);
        }
        self.sent.push((player.uuid(), bytes));
        Ok(api::PayloadAccepted::Queued)
    }
}
impl PlayersBackendMut for World {
    fn player_award_stat(
        &mut self,
        player: PlayerRef,
        kind: api::StatType,
        key: &str,
        amount: i32,
    ) -> bool {
        self.stat_awards
            .push((player.uuid(), kind, key.into(), amount));
        true
    }
    fn player_action_bar(
        &mut self,
        _: PlayerRef,
        _: api::Text,
    ) -> Result<bool, api::TextFormError> {
        Ok(true)
    }
    fn player_tell(&mut self, _: PlayerRef, _: api::Text) -> Result<bool, api::TextFormError> {
        Ok(true)
    }
    fn player_give_stack(
        &mut self,
        _: PlayerRef,
        stack: ItemStack,
    ) -> Result<(), api::PlayerDataRefusal> {
        if self
            .held
            .as_ref()
            .is_some_and(|s| s.item().id(self) == "create:wrench")
        {
            self.returned.push(stack);
            return Ok(());
        }
        let count = self.held.as_ref().map_or(0, |s| {
            assert!(s.is_stackable_with(&stack));
            s.count()
        });
        let mut merged = stack;
        merged.grow(count).unwrap();
        self.held = Some(merged);
        Ok(())
    }

    fn player_set_inventory_slot(
        &mut self,
        _: PlayerRef,
        slot: u32,
        stack: Option<ItemStack>,
    ) -> Result<(), api::PlayerDataRefusal> {
        match slot {
            3 => self.held = stack,
            38 if self.refuse_chest => return Err(api::PlayerDataRefusal::Stale),
            38 => self.chest = stack,
            40 => self.offhand = stack,
            _ => panic!("unexpected inventory slot {slot}"),
        }
        Ok(())
    }
}
impl api::LevelTicksHost for World {}
impl api::LevelHost for World {
    fn block_state(&self, pos: Pos) -> Option<BlockState> {
        self.blocks.get(&pos).copied()
    }
    fn block_state_id(&self, name: &str) -> Option<BlockState> {
        BlockStatesHost::block_state_id(self, name)
    }
    fn state_string(&self, block: BlockState) -> Option<String> {
        BlockStatesHost::block_state_string(self, block)
    }
    fn state_block(&self, block: BlockState) -> Option<&str> {
        STATES.iter().enumerate().find_map(|(i, name)| {
            (state(i as u32) == block).then(|| name.split('[').next().unwrap())
        })
    }
}
impl LevelsBackendMut for World {
    fn level_set_random(&mut self, _: LevelRef, random: api::LegacyRandom) -> bool {
        self.random = Some(random);
        true
    }
    fn level_send_particles(
        &mut self,
        _: LevelRef,
        _: &api::ParticleOptions,
        _: Option<BlockState>,
        at: Vec3,
        spread: Vec3,
        speed: f64,
        count: i32,
    ) -> bool {
        self.particles.push((at, spread, speed, count));
        true
    }
    fn level_play_sound(
        &mut self,
        _: LevelRef,
        sound: &str,
        at: Vec3,
        source: api::SoundSource,
        volume: f32,
        pitch: f32,
    ) -> bool {
        self.sound_params.push((at, source, volume, pitch));
        self.sounds.push(sound.into());
        true
    }
    fn level_destroy_block(
        &mut self,
        level: LevelRef,
        pos: Pos,
        drop: bool,
        tool: Option<&ItemStack>,
        collect: bool,
    ) -> Result<Option<Vec<ItemStack>>, api::StackWriteError> {
        assert!(drop);
        assert!(tool.is_none());
        if !collect {
            // Unsupported receivers drop into the world. Model the normal state
            // change callback, which also clears their cached analogue signal.
            let block = self.blocks[&pos];
            assert!(api::LevelHost::state_block(self, block).is_some_and(|id| {
                receiver::is_receiver(id)
                    || matches!(
                        id,
                        "minecraft:clay"
                            | "minecraft:mud"
                            | "minecraft:packed_mud"
                            | "minecraft:coarse_dirt"
                    )
            }));
            self.level_set_block(level, pos, state(0), BlockUpdateFlags::CLIENTS)
                .unwrap();
            return Ok(Some(Vec::new()));
        }
        if self.blocks.remove(&pos).is_none() {
            return Ok(None);
        }
        Ok(Some(vec![
            ItemStack::new(api::__private::parts_installation::item_key(4), 2).unwrap(),
        ]))
    }

    fn level_update_neighbors(
        &mut self,
        _: LevelRef,
        pos: Pos,
        _: BlockState,
        update: api::NeighbourUpdate,
    ) -> Result<bool, api::LevelWriteError> {
        if matches!(update, api::NeighbourUpdate::OutputSignal) {
            self.comparator_updates.push(pos);
        } else if matches!(update, api::NeighbourUpdate::Neighbours) {
            self.neighbor_updates.push(pos);
        }
        Ok(true)
    }

    fn level_pop_resource(
        &mut self,
        _: LevelRef,
        pos: Pos,
        stack: ItemStack,
    ) -> Result<Option<api::EntityRef>, api::StackWriteError> {
        self.drops.push((pos, stack));
        Ok(None)
    }

    fn level_set_block(
        &mut self,
        _: LevelRef,
        pos: Pos,
        s: BlockState,
        _: BlockUpdateFlags,
    ) -> Result<bool, api::LevelWriteError> {
        if self.refuse_block == Some(pos) {
            return Ok(false);
        }
        // The old block hears the write before the transfer can commit or roll back.
        let old = self.blocks.insert(pos, s).unwrap_or_else(|| state(0));
        if api::LevelHost::state_block(self, old) != api::LevelHost::state_block(self, s) {
            self.contents.remove(&pos);
            *self.holder_generations.entry(pos).or_default() += 1;
            if self.block_state_has_block_entity(s) == Some(true) {
                self.contents.insert(pos, Compound::new());
            }
        }
        let part: Option<&dyn api::BlockPart> = match api::LevelHost::state_block(self, old) {
            Some(id) if inductor::timed(id) => Some(&inductor::Inductor),
            Some(receiver::DIRECTIONAL) => Some(&receiver::Receiver(receiver::DIRECTIONAL)),
            Some(receiver::MODULATING) => Some(&receiver::Receiver(receiver::MODULATING)),
            _ => None,
        };
        if old != s
            && let Some(part) = part
        {
            api::BlockPart::on_block_state_change(
                part,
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
        if old != s
            && [old, s].iter().any(|&b| {
                matches!(
                    api::LevelHost::state_block(self, b),
                    Some(dock::BASE | dock::HEAD)
                )
            })
        {
            api::BlockPart::on_block_state_change(
                &dock::Connector,
                api::LevelSide::Server(self),
                &mut api::OnBlockStateChangeEvent {
                    dimension: api::LevelDimension::Overworld,
                    pos: api::BlockPos::new(pos[0], pos[1], pos[2]),
                    state: s,
                    old,
                    new: s,
                    predicted: false,
                },
            );
        }
        if old != s
            && [old, s]
                .iter()
                .any(|&b| api::LevelHost::state_block(self, b) == Some(swivel::BASE))
        {
            api::BlockPart::on_block_state_change(
                &swivel::Bearing,
                api::LevelSide::Server(self),
                &mut api::OnBlockStateChangeEvent {
                    dimension: api::LevelDimension::Overworld,
                    pos: api::BlockPos::new(pos[0], pos[1], pos[2]),
                    state: s,
                    old,
                    new: s,
                    predicted: false,
                },
            );
        }
        if old != s && api::LevelHost::state_block(self, old).is_some_and(crate::is_nameplate) {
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
    fn block_entity_merge_data(
        &mut self,
        be: api::BlockEntityRef,
        patch: Compound,
    ) -> Result<bool, api::BlockEntityError> {
        let old = self.holder_data(be).ok_or(api::BlockEntityError::Stale)?;
        let mut merged = old.clone();
        for (key, value) in patch {
            merged.insert(key, value);
        }
        if merged == *old {
            return Ok(false);
        }
        self.block_entity_replace_data(be, merged)
    }

    fn block_entity_set_item_slot(
        &mut self,
        be: api::BlockEntityRef,
        tx: &api::Transaction,
        slot: u32,
        stack: Option<ItemStack>,
    ) -> Result<bool, api::BlockEntityItemError> {
        let current = self.block_entity_item_slot(be, slot)?;
        let pos = be.fields().position;
        if !self.journal.holds(tx) || self.refuse_item_slot == Some(pos) || current == stack {
            return Ok(false);
        }
        Ok(self.write_slot_zero(pos, stack.as_ref()))
    }

    fn block_entity_replace_data(
        &mut self,
        be: api::BlockEntityRef,
        data: Compound,
    ) -> Result<bool, api::BlockEntityError> {
        if self.refuse_receiver && data.contains_key(&"MinRange".into()) {
            return Ok(false);
        }
        if self.refuse_gimbal && data.contains_key(&"ScrollValue1".into()) {
            return Ok(false);
        }
        if self.refuse_keys && data.contains_key(&"Keys".into()) {
            return Ok(false);
        }
        if self.refuse_tire && data.contains_key(&"MountedTire".into()) {
            return Ok(false);
        }
        if self.refuse_ammo && data.contains_key(&"inventory".into()) {
            return Ok(false);
        }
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
        first
            .store_slots(Compound::new(), [(0, item)].into())
            .unwrap();
        commit_cargo(&world, &mut s, 1, target, first).unwrap();
        assert!(commit_cargo(&world, &mut s, 2, target, stale).is_err());
        let mut fresh = s.vessels[&id].cargo[0].clone();
        fresh.replace_data(&Compound::new()).unwrap();
        world.refuse_save = true;
        assert!(commit_cargo(&world, &mut s, 2, target, fresh.clone()).is_err());
        assert_eq!(
            s.vessels[&id].cargo[0].read_items(),
            vec![(0, "minecraft:iron_ingot".into(), 3)]
        );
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
    let tank = [10, 65, 10];
    let motor = [10, 66, 10];
    for (pos, i) in [(tank, 11), (motor, 10)] {
        world.blocks.insert(pos, state(i));
        world.contents.insert(pos, Compound::new());
    }
    load(&world);
    lock().glued_boxes.insert(DIM.into(), vec![[tank, motor]]);
    let (id, _) = assemble_at(&mut world, DIM, tank, None).unwrap();
    {
        let mut state = lock();
        let v = state.vessels.get_mut(&id).unwrap();
        sublevel::configure(&mut v.body.blocks[1], &mut v.cargo[1], 128).unwrap();
        v.body.velocity = [1., 0., 0.];
        let batch = sublevel::Batch::capture(v);
        v.body.step(0.05, Default::default(), |_| false);
        batch.tick(&mut world, &mut v.body).unwrap().apply(v);
        let packet = sublevel::instruments(&v.body);
        let Some(ServerMsg::Drives { readings, .. }) = ServerMsg::decode(&packet.encode()) else {
            panic!("drive packet")
        };
        assert_eq!((readings[0].rpm, readings[0].stress), (-128., 512.));
    }
    save(&world);
    clear();
    load(&world);
    disassemble_vessel(&mut world, id, None).unwrap();
    assert_eq!(world.contents[&tank].get(&"Air".into()), Some(&Tag::Int(1)));
    assert_eq!(
        world.contents[&motor].get(&"ScrollValue".into()),
        Some(&Tag::Int(128))
    );
    clear();
}

#[test]
fn crank_reverses_and_expires_without_pilot_fallback() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    let crank = [10, 65, 10];
    let prop = [11, 65, 10];
    world.blocks.insert(crank, state(12));
    world.contents.insert(crank, Compound::new());
    world.blocks.insert(prop, state(13));
    load(&world);
    lock().glued_boxes.insert(DIM.into(), vec![[crank, prop]]);
    let (id, _) = assemble_at(&mut world, DIM, crank, None).unwrap();
    let mut state = lock();
    let v = state.vessels.get_mut(&id).unwrap();
    sublevel::configure(&mut v.body.blocks[0], &mut v.cargo[0], -1).unwrap();
    for t in 0..11 {
        let batch = sublevel::Batch::capture(v);
        v.body.step(
            0.05,
            PilotInput {
                throttle: 1.,
                ..Default::default()
            },
            |_| false,
        );
        batch.tick(&mut world, &mut v.body).unwrap().apply(v);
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
    assert!(nameplate::rename(&world, DIM, eye, id, 1, "Garuda âœˆ").unwrap());
    world.refuse_save = true;
    assert!(nameplate::rename(&world, DIM, eye, id, 2, "Lost").is_err());
    assert_eq!(lock().vessels[&id].name, "Garuda âœˆ");
    world.refuse_save = false;
    clear();
    load(&world);
    assert_eq!(lock().vessels[&id].name, "Garuda âœˆ");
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
    let grab = || VesselGrab {
        vessel_id: id,
        handle_index: None,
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
        lock()
            .glued_boxes
            .insert(DIM.into(), vec![[[0, 65, 0], [width - 1, 65, width - 1]]]);
        let (id, count) = assemble_at(&mut world, DIM, [0, 65, 0], None).unwrap();
        assert_eq!(count, (width * width) as usize);
        let mut vessel = lock().vessels[&id].clone();
        let snap = vessel.snapshot(None);
        let hull = vessel.ensure_hull(None);
        let mut player = EntityBody::new([-0.26, 65.0, 0.5], 0.6, 1.8);
        player.motion = [0.2, 0.0, 0.0];
        player.max_up_step = 0.6;
        assert!(
            crate::entity_collision::collide(
                &hull,
                &snap,
                (snap.position, snap.orientation),
                &mut player,
                &mut |motion, _| motion
            )
            .is_some()
        );
        assert!(player.motion[0].abs() < 1e-6);
        vessel.last_input.throttle = 1.0;
        let drive = vessel.take_drive(None);
        assert_eq!(drive, VesselDrive::default());
        let air = |_: Pos| -> &[[f64; 6]] { &[] };
        aeronautics_physics::step_vessels_with_drives(
            &mut [&mut vessel.body],
            &[drive],
            0.05,
            &air,
        );
        assert!(vessel.body.velocity[1] < 0.0);
        assert!(vessel.body.velocity[0].abs() < 1e-6 && vessel.body.velocity[2].abs() < 1e-6);
        vessel.pilot = Some(7);
        assert_eq!(vessel.take_drive(None).input.throttle, 0.0);
        vessel.pilot_seat = Some([0; 3]); // An iron block cannot be a station.
        assert_eq!(vessel.take_drive(None).input.throttle, 0.0);
        vessel.pilot = None;
        vessel.pilot_seat = None;
        let grab = GrabTarget {
            target_world: [2., 67., 0.],
            grab_local: [0.5; 3],
        };
        assert_eq!(vessel.take_drive(Some(grab)).grab, Some(grab));
        vessel.pending_impulse[0] = 8.0 * vessel.body.mass.total_mass;
        let drive = vessel.take_drive(None);
        aeronautics_physics::step_vessels_with_drives(
            &mut [&mut vessel.body],
            &[drive],
            0.05,
            &air,
        );
        assert!(vessel.body.velocity[0] > 5.0);
        assert_eq!(vessel.take_drive(None), VesselDrive::default());
        clear();
    }
}

#[test]
fn joined_honey_survives_rollback_seams_landing_and_reload() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let [a, b, c, d] = [[3, 65, 3], [4, 65, 3], [4, 66, 3], [3, 66, 3]];
    let mut w = World::default();
    for p in [a, b, c, d] {
        w.blocks.insert(p, state(1));
    }
    load(&w);
    honey::edit(&w, &mut lock(), DIM, |parts| honey::add(parts, [a, b])).unwrap();
    w.refuse_save = true;
    assert!(honey::edit(&w, &mut lock(), DIM, |parts| honey::add(parts, [c, c])).is_err());
    assert_eq!(lock().glued_boxes[DIM], vec![[a, b]]);
    w.refuse_save = false;
    honey::edit(&w, &mut lock(), DIM, |parts| honey::add(parts, [c, c])).unwrap();
    load(&w);
    let (id, n) = assemble_at(&mut w, DIM, a, None).unwrap();
    assert_eq!(n, 3);
    assert_eq!(w.blocks[&d], state(1));
    assert_eq!(honey::count(&lock().vessels[&id].glue), 1);
    disassemble_vessel(&mut w, id, None).unwrap();
    load(&w);
    honey::edit(&w, &mut lock(), DIM, |parts| honey::remove(parts, 1)).unwrap();
    load(&w);
    assert!(lock().glued_boxes[DIM].is_empty());
    clear();
}

#[test]
fn sail_placement_checks_the_rotated_edge_before_consuming_or_persisting() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let p = api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    let root = [7, 65, 8];
    let mut w = World {
        held: ItemStack::new(api::__private::parts_installation::item_key(7), 1),
        online: vec![p],
        ..Default::default()
    };
    w.blocks.insert(root, state(94));
    load(&w);
    let (id, _) = assemble_at(&mut w, DIM, root, None).unwrap();
    let look = [0., -1., 0.];
    let hit = {
        let mut s = lock();
        let body = &mut s.vessels.get_mut(&id).unwrap().body;
        body.rotor_angles
            .push(([0; 3], std::f32::consts::FRAC_PI_4));
        let eye = body.local_to_world([0.5, 3., 0.5]);
        crate::interact::raycast_vessel_blocks(&[(id, body)], eye, look, 4.).unwrap()
    };
    let place = |w: &mut World| {
        sails::place(
            w,
            p,
            DIM,
            &hit,
            "simulated:white_symmetric_sail",
            look,
            false,
        )
    };
    let saved = w.file.borrow().clone();
    w.sent.clear();
    w.blocks.insert([8, 66, 8], state(1));
    assert!(place(&mut w).is_err());
    assert_eq!(w.held.as_ref().unwrap().count(), 1);
    assert!(w.sent.is_empty());
    assert_eq!(*w.file.borrow(), saved);
    assert_eq!(lock().vessels[&id].body.blocks.len(), 1);
    // The diagonal block only intersects the bounding box, not the canvas.
    w.blocks.remove(&[8, 66, 8]);
    w.blocks.insert([8, 66, 9], state(1));
    place(&mut w).unwrap();
    assert!(w.held.is_none());
    assert_eq!(lock().vessels[&id].body.blocks.len(), 2);
    clear();
}

#[test]
fn mounting_canvas_on_a_spinning_plate_is_atomic_and_restores_its_axis() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let p = api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    let root = [7, 65, 8];
    let mut w = World {
        held: ItemStack::new(api::__private::parts_installation::item_key(7), 1),
        online: vec![p],
        ..Default::default()
    };
    w.blocks.insert(root, state(94));
    load(&w);
    let (id, n) = assemble_at(&mut w, DIM, root, None).unwrap();
    assert_eq!(n, 1);
    let (hit, origin, look) = {
        let mut s = lock();
        let body = &mut s.vessels.get_mut(&id).unwrap().body;
        body.orientation = aeronautics_physics::quat_from_euler(0.2, 0.4, -0.22);
        body.rotor_angles.push(([0; 3], 1.2));
        body.blade_rpms.push(([0; 3], 42.));
        let eye = body.local_to_world([0.5, 3., 0.5]);
        let look = aeronautics_physics::math::quat_rotate(body.orientation, [0., -1., 0.]);
        (
            crate::interact::raycast_vessel_blocks(&[(id, body)], eye, look, 4.).unwrap(),
            body.local_to_world([0.; 3]),
            look,
        )
    };
    let place = |w: &mut World| {
        sails::place(
            w,
            p,
            DIM,
            &hit,
            "simulated:white_symmetric_sail",
            look,
            false,
        )
    };
    w.deny_build = true;
    assert!(place(&mut w).is_err());
    w.deny_build = false;
    w.refuse_save = true;
    assert!(place(&mut w).is_err());
    assert_eq!(w.held.as_ref().unwrap().count(), 1);
    assert_eq!(lock().vessels[&id].body.blocks.len(), 1);
    w.refuse_save = false;
    place(&mut w).unwrap();
    assert!(w.held.is_none());
    assert!(place(&mut w).is_err());
    {
        let s = lock();
        let v = &s.vessels[&id];
        assert_eq!(v.cargo[1].state, STATES[96]);
        assert_eq!(v.body.blocks[1].local, [0, 1, 0]);
        assert_eq!(v.body.blade_rpm([0; 3]), Some(42.));
        assert!(v_len(v_sub(origin, v.body.local_to_world([0.; 3]))) < 1e-8);
    }
    load(&w);
    {
        let mut s = lock();
        let v = s.vessels.get_mut(&id).unwrap();
        assert_eq!(crate::interact::body_rotors(&v.body).len(), 1);
        v.body.orientation = aeronautics_physics::IDENTITY_QUAT;
        v.body.position = root.map(f64::from);
    }
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.blocks[&[7, 66, 8]], state(96));
    w.blocks.extend([
        ([8, 66, 8], state(96)),
        ([9, 66, 8], state(95)),
        ([7, 67, 8], state(96)),
    ]);
    let (_, n) = assemble_at(&mut w, DIM, root, None).unwrap();
    assert_eq!(n, 3);
    assert_eq!(w.blocks[&[9, 66, 8]], state(95));
    assert_eq!(w.blocks[&[7, 67, 8]], state(96));
    clear();
}

#[test]
fn ground_seat_reservations_survive_failed_lift_and_immediate_reassembly() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let cell = [37, 65, 4];
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 73), 73);
    let mut world = World {
        online: vec![player],
        feet: Some([37.5, 65.5, 4.5]),
        refuse_save: true,
        ..Default::default()
    };
    world.blocks.insert(cell, state(14));
    load(&world);
    assert!(mod_create::queue_ground_seat(DIM, cell, 73));
    assert!(assemble_at(&mut world, DIM, cell, None).is_err());
    assert!(!mod_create::queue_ground_seat(DIM, cell, 74));
    world.refuse_save = false;
    let (first, _) = assemble_at(&mut world, DIM, cell, None).unwrap();
    assert_eq!(lock().passengers[&73], (first, [0; 3]));
    disassemble_vessel(&mut world, first, None).unwrap();
    assert!(!mod_create::queue_ground_seat(DIM, cell, 74));
    // No Create marker tick ran between the landing and the next assembly.
    let (second, _) = assemble_at(&mut world, DIM, cell, None).unwrap();
    assert_eq!(lock().passengers[&73], (second, [0; 3]));
    assert!(lock().pilots.is_empty());
    disassemble_vessel(&mut world, second, None).unwrap();
    world.sneaking = true;
    assemble_at(&mut world, DIM, cell, None).unwrap();
    assert!(lock().passengers.is_empty());
    clear();
}

#[test]
fn passengers_cannot_drive_or_take_an_occupied_chair_and_survive_failed_landing() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    let a = [0, 65, 0];
    let b = [1, 65, 0];
    world.blocks.extend([(a, state(14)), (b, state(14))]);
    load(&world);
    lock().glued_boxes.insert(DIM.into(), vec![[a, b]]);
    let (id, _) = assemble_at(&mut world, DIM, a, Some(1)).unwrap();
    {
        let mut s = lock();
        assert!(s.board(2, DIM, id, [0; 3]).is_err());
        assert_eq!(
            s.board(2, DIM, id, [1, 0, 0]).unwrap(),
            vec![ServerMsg::Riders {
                vessel_id: id,
                passengers: vec![(2, [1, 0, 0])]
            }]
        );
        assert!(s.board(3, DIM, id, [1, 0, 0]).is_err());
        assert!(s.board(1, DIM, id, [1, 0, 0]).is_err());
        s.controls(
            2,
            DIM,
            id,
            PilotInput {
                throttle: 1.,
                ..Default::default()
            },
        );
        assert_eq!(s.vessels[&id].last_input, PilotInput::default());
        assert!(s.expire_passengers(DIM, |_| true).is_empty());
        let rotation = aeronautics_physics::quat_from_euler(0.3, -0.7, 0.5);
        s.vessels.get_mut(&id).unwrap().body.orientation = rotation;
        for (uuid, x) in [(1, 0.5), (2, 1.5)] {
            let local = [
                x,
                create_kinetics::rules::seat::MARKER_HEIGHT - 0.6 + 1.62,
                0.5,
            ];
            let expected = s.vessels[&id].body.local_to_world(local);
            assert_eq!(s.rider_eye(DIM, uuid, 1.62), Some(expected));
            assert_eq!(s.rider_eye("other", uuid, 1.62), None);
        }
        assert_eq!(s.rider_eye(DIM, 3, 1.62), None);
        s.vessels.get_mut(&id).unwrap().body.orientation = aeronautics_physics::IDENTITY_QUAT;
    }
    world.refuse_save = true;
    assert!(disassemble_vessel(&mut world, id, None).is_err());
    assert!(lock().passengers.contains_key(&2));
    world.refuse_save = false;
    disassemble_vessel(&mut world, id, None).unwrap();
    assert!(lock().passengers.is_empty());
    assert!(lock().pilots.is_empty());
    clear();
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
    let input = PilotInput {
        throttle: -1.0,
        yaw: 0.4,
        pitch: 0.5,
        roll: -0.7,
        vertical: 0.8,
        brake: true,
    };
    {
        let mut s = lock();
        assert_eq!(
            s.nearest_station(DIM, [0.5, 66., 0.5], 4.5),
            Some((first, [0; 3]))
        );
        assert!(s.nearest_station(DIM, [5.5, 66., 0.5], 4.5).is_none());
        assert!(
            s.nearest_station("elsewhere", [0.5, 66., 0.5], 4.5)
                .is_none()
        );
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
        assert_eq!(
            s.vessels.get_mut(&first).unwrap().take_drive(None).input,
            input
        );
        for _ in 0..9 {
            assert!(s.expire_controls(DIM, |_| true).is_empty());
        }
        assert_eq!(s.vessels[&first].last_input, input);
        assert!(s.expire_controls(DIM, |_| true).is_empty());
        assert_eq!(s.vessels[&first].last_input, PilotInput::default());
        s.controls(1, DIM, first, input);
    }
    // A wheel cannot steal the pilot or even trigger an implicit assembly.
    assert!(assemble_at(&mut world, DIM, wheel, Some(1)).is_err());
    assert_eq!(world.blocks[&wheel], state(15));
    let other_chair = [12, 65, 0];
    world.blocks.insert(other_chair, state(14));
    world.refuse_save = true;
    assert!(assemble_at(&mut world, DIM, other_chair, Some(1)).is_err());
    assert_eq!(lock().pilots.get(&1), Some(&first));
    assert_eq!(lock().vessels[&first].last_input, input);
    world.refuse_save = false;
    let (second, _) = assemble_at(&mut world, DIM, other_chair, Some(1)).unwrap();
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

#[path = "rocket_tests.rs"]
mod rocket_tests;
#[path = "smart_tests.rs"]
mod smart_tests;

#[path = "portable_engine_tests.rs"]
mod portable_engine_tests;

#[path = "analog_tests.rs"]
mod analog_tests;

#[path = "auger_tests.rs"]
mod auger_tests;

#[path = "burner_tests.rs"]
mod burner_tests;

#[path = "steam_vent_tests.rs"]
mod steam_vent_tests;

#[path = "typewriter_tests.rs"]
mod typewriter_tests;

#[path = "tires_tests.rs"]
mod tires_tests;

#[path = "borehead_tests.rs"]
mod borehead_tests;
#[path = "cannon_tests.rs"]
mod cannon_tests;

#[path = "ballast_tests.rs"]
mod ballast_tests;

#[path = "dock_tests.rs"]
mod dock_tests;

#[path = "plunger_tests.rs"]
mod plunger_tests;

#[path = "rope_tests.rs"]
mod rope_tests;

#[path = "gearshift_tests.rs"]
mod gearshift_tests;
#[path = "gimbal_tests.rs"]
mod gimbal_tests;
#[path = "inductor_tests.rs"]
mod inductor_tests;
#[path = "magnet_tests.rs"]
mod magnet_tests;
#[path = "receiver_tests.rs"]
mod receiver_tests;

#[path = "torsion_tests.rs"]
mod torsion_tests;

#[path = "catalyst_tests.rs"]
mod catalyst_tests;

#[path = "merging_tests.rs"]
mod merging_tests;

#[path = "spring_tests.rs"]
mod spring_tests;

#[path = "swivel_drive_tests.rs"]
mod swivel_drive_tests;

#[test]
fn swivel_wrench_rotates_inventory_and_glue_atomically_and_reassembles() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    load(&world);
    let level = world.level(DIM).unwrap();
    let [base, root, chest, landed] = [[10, 64, 10], [10, 65, 10], [11, 65, 10], [10, 65, 11]];
    let flags = BlockUpdateFlags::CLIENTS;
    world
        .level_set_block(level, base, state(22), flags)
        .unwrap();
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
        let Some(ServerMsg::Snapshot(packet)) = ServerMsg::decode(&bytes) else {
            panic!("rotor snapshot")
        };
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
    assert_eq!(world.blocks[&base], state(23));
    world
        .level_set_block(level, base, state(0), BlockUpdateFlags::CLIENTS)
        .unwrap();
    swivel::tick(&mut world, level, DIM);
    assert!(lock().vessels[&1].bearing_drive.is_none());
    assert_eq!(lock().vessels[&1].snapshot(None).blocks.len(), 1);
    disassemble_vessel(&mut world, 1, None).unwrap();
    assert_eq!(world.contents[&motor], data);
    clear();
}

#[test]
fn swivel_switches_lock_modes_on_a_live_rotor_and_keeps_the_mode_after_landing() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    load(&world);
    let level = world.level(DIM).unwrap();
    let base = [10, 64, 10];
    world.blocks.insert(base, state(36));
    world.blocks.insert([10, 65, 10], state(1));
    swivel::wrench(&mut world, DIM, base, STATES[36], 7).unwrap();
    // In Simulated 1.3.3 the powered flag follows the lock, not the input signal.
    for (mode, off, on) in [
        (28, true, true),
        (30, true, false),
        (32, false, true),
        (34, false, false),
    ] {
        world
            .level_set_block(level, base, state(mode), BlockUpdateFlags::CLIENTS)
            .unwrap();
        for (signal, locked) in [(0, off), (1, on), (15, on), (0, off)] {
            world.signal = signal;
            swivel::tick(&mut world, level, DIM);
            assert_eq!(world.blocks[&base], state(mode + u32::from(locked)));
            // A stopped cog brakes an already spinning rotor only while locked.
            let mut state = lock();
            let rotor = state.vessels.get_mut(&1).unwrap();
            let drive = rotor.take_drive(None);
            rotor.body.angular_velocity = [0.0, 1.0, 0.0];
            aeronautics_physics::step_vessels_with_drives(
                &mut [&mut rotor.body],
                &[drive],
                0.05,
                &|_| Vec::<[f64; 6]>::new(),
            );
            let speed = rotor.body.angular_velocity[1];
            assert!(if locked { speed == 0.0 } else { speed > 0.5 });
        }
    }
    swivel::wrench(&mut world, DIM, base, STATES[34], 7).unwrap();
    assert_eq!(world.blocks[&base], state(36));
    swivel::wrench(&mut world, DIM, base, STATES[36], 7).unwrap();
    clear();
    load(&world);
    swivel::tick(&mut world, level, DIM);
    assert_eq!(world.blocks[&base], state(34));
    assert!(lock().vessels[&2].bearing_drive.unwrap().unlocked);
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

#[test]
fn assembler_checks_reach_obstructions_and_target_again_before_both_transfers() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let pos = [0, 65, 3];
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    let mut w = World {
        online: vec![player],
        feet: Some([0.5, 64., -9.]),
        blocks: [(pos, state(82))].into(),
        clip: Some(pos),
        ..Default::default()
    };
    load(&w);
    let pull = ClientMsg::PullAssembler { vessel_id: 0, pos }.encode();
    on_client_packet(&mut w, 7, &pull);
    assert_eq!(w.blocks[&pos], state(82));
    w.feet = Some([0.5, 64., 0.5]);
    w.clip = Some([0, 65, 1]);
    on_client_packet(&mut w, 7, &pull);
    assert_eq!(w.blocks[&pos], state(82));
    w.clip = Some(pos);
    w.deny_build = true;
    on_client_packet(&mut w, 7, &pull);
    assert_eq!(w.blocks[&pos], state(82));
    w.deny_build = false;
    // Switching to a spring after starting the drag leaves the build intact.
    w.held = ItemStack::new(api::__private::parts_installation::item_key(1), 1);
    on_client_packet(&mut w, 7, &pull);
    assert_eq!(w.blocks[&pos], state(82));
    w.held = None;
    on_client_packet(&mut w, 7, &pull);
    assert_eq!(w.blocks[&pos], state(0));
    let id = *lock().vessels.keys().next().unwrap();
    w.clip = None;
    on_client_packet(&mut w, 7, &pull);
    assert!(lock().vessels.contains_key(&id));
    on_client_packet(
        &mut w,
        7,
        &ClientMsg::PullAssembler {
            vessel_id: id,
            pos: [0; 3],
        }
        .encode(),
    );
    assert_eq!(w.blocks[&pos], state(82));
    assert!(!lock().vessels.contains_key(&id));
}

#[test]
fn ground_diagram_scans_only_glued_blocks_without_changing_the_world_or_save() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    let live_vessel = [100, 65, 100];
    world.blocks.insert(live_vessel, state(1));
    load(&world);
    let (vessel_id, _) = assemble_at(&mut world, DIM, live_vessel, None).unwrap();

    let [origin, east, north] = [[10, 65, 10], [11, 65, 10], [10, 65, 11]];
    for pos in [origin, east, north] {
        world.blocks.insert(pos, state(1));
    }
    lock().glued_boxes.insert(DIM.into(), vec![[origin, east]]);
    let create_glue = GlueSet::new(vec![GlueBox::span(origin, east)]);
    mod_create::write_super_glue(&mut world, &create_glue).unwrap();
    let persisted = lock().clone();
    persist(&world, &persisted).unwrap();

    let blocks_before = world.blocks.clone();
    let save_before = world.file.borrow().clone();
    let state_before = serde_json::to_vec(&*lock()).unwrap();
    let glue_before = mod_create::read_super_glue(&mut world).unwrap();

    let ServerMsg::OpenGroundDiagram(diagram) = ground_diagram(&mut world, DIM, origin).unwrap()
    else {
        panic!("ground inspection should return a diagram");
    };
    assert_eq!(diagram.dimension, DIM);
    assert_eq!(diagram.origin, origin);
    assert_eq!(diagram.target_id, "minecraft:stone");
    assert_eq!(diagram.glue_zones, 2);
    let mut geometry: Vec<_> = diagram.blocks.iter().map(|cell| cell.local).collect();
    geometry.sort_unstable();
    assert_eq!(geometry, [[0, 0, 0], [1, 0, 0]]);

    assert_eq!(world.blocks, blocks_before);
    assert_eq!(world.file.borrow().clone(), save_before);
    assert_eq!(serde_json::to_vec(&*lock()).unwrap(), state_before);
    assert_eq!(
        mod_create::read_super_glue(&mut world).unwrap(),
        glue_before
    );
    assert_eq!(lock().next_id, vessel_id);
    assert_eq!(
        lock().vessels.keys().copied().collect::<Vec<_>>(),
        vec![vessel_id]
    );
    clear();
}

#[test]
fn symmetric_sail_dye_lands_persists_and_keeps_its_plane_after_a_failed_save() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let p = api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    let a = [7, 65, 8];
    let b = [8, 65, 8];
    let mut w = World {
        online: vec![p],
        blocks: [(a, state(96)), (b, state(96))].into(),
        ..Default::default()
    };
    load(&w);
    let level = w.level(DIM).unwrap();
    assert_eq!(
        dye::colour("simulated:white_symmetric_sail", "minecraft:red_dye"),
        Some("red")
    );
    assert!(dye::colour("create:white_sail", "minecraft:red_dye").is_none());
    w.deny_build = true;
    assert!(dye::ground(&mut w, level, p, a, [7.5, 65.5, 8.5], "red").is_err());
    assert_eq!(w.blocks[&a], state(96));
    w.deny_build = false;
    dye::ground(&mut w, level, p, a, [7.5, 65.5, 8.5], "red").unwrap();
    assert_eq!(w.blocks[&a], state(98));
    let (id, count) = assemble_at(&mut w, DIM, a, None).unwrap();
    assert_eq!(count, 2);
    let hit = crate::interact::VesselHit {
        vessel_id: id,
        block_index: 0,
        local: [0; 3],
        local_point: [0.9, 0.5, 0.5],
        hit_face: Some(Dir::Up),
        block_id: "simulated:red_symmetric_sail".into(),
        distance: 2.,
    };
    w.refuse_save = true;
    assert!(dye::onboard(&mut w, p, DIM, &hit, "red").is_err());
    assert_eq!(lock().vessels[&id].cargo[1].state, STATES[96]);
    w.refuse_save = false;
    dye::onboard(&mut w, p, DIM, &hit, "red").unwrap();
    load(&w);
    assert_eq!(lock().vessels[&id].cargo[1].state, STATES[98]);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.blocks[&a], state(98));
    assert_eq!(w.blocks[&b], state(98));
    clear();
}
