//! The saved file, player stack and server-side cannon share the same placement.
use super::*;
use crate::compat::{ModBlockEntity, NativeComponentError, NativeServerPlayer};
use crate::machines::{
    schematic_cannon as cannon, schematic_table as table, schematic_view as view,
};
use std::path::PathBuf;
const UUID: u128 = 9037;
const DIM: &str = "minecraft:overworld";
const TABLE_POS: Pos = [0, 64, 0];
const ROTOR: &str = "aeronautics:smart_propeller[axis=z,ceiling=true,reversed=false,side=true]";

mod level {
    use super::ROTOR;
    use mod_api::{
        self as api, __private::game::BackendRefOf, BlockState, BlockStateRecord, LevelRef,
        prelude::*,
    };
    pub struct Blocks;
    impl api::Host for Blocks {
        fn backend(&self) -> Option<api::BackendRef<'_>> {
            Some(api::BackendRef::of(self))
        }
    }
    api::impl_host_areas!(Blocks, except(block_states));
    impl api::Backend for Blocks {}
    api::impl_backend_areas!(Blocks, except(levels, block_states));
    fn state(i: u32) -> BlockState {
        BlockStateRecord::new(api::__private::parts_installation::block_key(i), 0).into()
    }
    const STATES: [&str; 4] = [
        "minecraft:air",
        "minecraft:oak_planks",
        ROTOR,
        "minecraft:structure_void",
    ];
    impl BlockStatesHost for Blocks {
        fn block_state_id(&self, name: &str) -> Option<BlockState> {
            STATES
                .iter()
                .position(|&s| s == name)
                .map(|i| state(i as u32))
        }
        fn block_state_string(&self, s: BlockState) -> Option<String> {
            (0..4)
                .find(|&i| s == state(i))
                .map(|i| STATES[i as usize].into())
        }
    }
    impl BlockStatesBackend for Blocks {
        fn block_state_map_color(&self, _: BlockState) -> Option<u8> {
            Some(0)
        }
    }
    impl LevelsBackend for Blocks {
        fn level_block_state(&self, _: LevelRef, p: [i32; 3]) -> Option<BlockState> {
            Some(state(match p {
                [1, 64, 0] => 1,
                [2, 64, 0] => 2,
                [3, 64, 0] => 3,
                _ => 0,
            }))
        }
        fn level_block_shape(
            &self,
            _: LevelRef,
            _: BlockState,
            _: [i32; 3],
            _: api::BlockShapeKind,
        ) -> Option<Vec<[f64; 6]>> {
            Some(vec![[0., 0., 0., 1., 1., 1.]])
        }
    }
}

struct World {
    root: PathBuf,
    table: ModBlockEntity,
    hand: Option<ItemStack>,
}
impl Host for World {
    fn new_host(&self) -> &dyn mod_api::Host {
        &level::Blocks
    }
    fn instance_dir(&self) -> PathBuf {
        self.root.clone()
    }
    fn dimension(&self) -> &'static str {
        DIM
    }
    fn level(&self, _: &str) -> Option<mod_api::LevelRef> {
        Some(mod_api::LevelRef::new(
            mod_api::WorldEpoch::new(1),
            mod_api::DimensionKey::OVERWORLD,
        ))
    }
    fn block(&self, p: Pos) -> String {
        if p == TABLE_POS {
            TABLE.into()
        } else {
            "minecraft:stone".into()
        }
    }
    fn mod_block_entity(&self, p: Pos) -> Option<ModBlockEntity> {
        (p == TABLE_POS).then(|| self.table.clone())
    }
    fn block_entity_nbt(&mut self, _: &str, _: Pos) -> Option<String> {
        None
    }
    fn change_mod_block_entity(&mut self, p: Pos, f: &mut dyn FnMut(&mut ModBlockEntity)) -> bool {
        assert_eq!(p, TABLE_POS);
        f(&mut self.table);
        true
    }
    fn block_entity_sync(&mut self, _: Pos) {}
    fn play_sound(&mut self, _: &str, _: [f64; 3], _: usize, _: f32, _: f32) -> bool {
        true
    }
    fn held_stack(&self, _: u128) -> Option<ItemStack> {
        self.hand.clone()
    }
    fn carried_stack(&mut self, _: i32) -> Option<&mut ItemStack> {
        self.hand.as_mut()
    }
    fn max_stack_size(&self, _: &str) -> Option<u32> {
        Some(64)
    }
    fn chunk_is_loaded(&self, _: &str, _: [i32; 2]) -> bool {
        true
    }
    fn world_border(&self, _: &str) -> Option<[f64; 4]> {
        None
    }
    fn level_is_loaded(&self, _: mod_api::LevelRef, _: Pos) -> bool {
        true
    }
    fn set_component(
        &self,
        s: &mut ItemStack,
        k: &str,
        v: Tag,
    ) -> Result<(), NativeComponentError> {
        s.data_mut().set_other(k, Some(v));
        Ok(())
    }
    fn action_bar(&mut self, _: u128, _: Text) -> bool {
        true
    }
    fn tell(&mut self, _: u128, msg: Text) -> bool {
        panic!("{msg:?}")
    }
    fn acting_player(&self) -> Option<NativeServerPlayer> {
        Some(NativeServerPlayer {
            uuid: UUID,
            name: "Pilot".into(),
            permission: 0,
            dimension: DIM.into(),
            position: [0., 64., 0.],
            game_mode: 0,
            health: 20.,
            yaw: 0.,
            pitch: 0.,
            entity_id: 7,
            address: String::new(),
            latency: 0,
            protocol: 0,
            xp_level: 0,
            xp_progress: 0.,
            on_ground: true,
            flying: false,
            may_fly: false,
            invulnerable: false,
            walk_speed: 0.1,
            fly_speed: 0.05,
            sneaking: false,
            eye_height: 1.62,
            selected_slot: 0,
            nickname: None,
            hidden: None,
            fake: false,
            using_item: false,
            blocking: false,
            sprinting: false,
            gliding: false,
        })
    }
}

#[test]
fn quill_nbt_table_preview_and_schematicannon_share_the_rotated_airframe() {
    let root = std::env::temp_dir().join(format!(
        "tachyon-schematic-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut world = World {
        root,
        hand: Some(ItemStack::new(QUILL, 1)),
        table: ModBlockEntity {
            items: vec![Some(ItemStack::new(EMPTY, 2))],
            ..Default::default()
        },
    };
    for x in [3, 1] {
        on_quill(&mut world, UUID, false, [x, 64, 0], [1, 0, 0]);
    }
    assert_eq!(view_message(&world, UUID)["sel"]["b"], json!([1, 64, 0]));
    on_quill(&mut world, UUID, false, [1, 64, 0], [1, 0, 0]);
    assert!(selection_of(UUID).is_none());
    let folder = files::folder(&world);
    let file = files::list(&world).pop().unwrap();
    assert_eq!(
        &std::fs::read(folder.join(&file)).unwrap()[..2],
        &[0x1f, 0x8b]
    );
    assert_eq!(files::load(&world, &file).unwrap().size, [3, 1, 1]);
    assert!(files::load(&world, "../invalid.nbt").is_err());
    // The launcher receives an opaque cache path on Android. Its display name
    // is supplied separately. Re-importing must preserve both copies.
    let source = world.root.join("picked");
    std::fs::copy(folder.join(&file), &source).unwrap();
    let imported = files::import_schematic(&source, "Sayap kiri", &world.root).unwrap();
    assert_eq!(imported, "Sayap kiri.nbt");
    assert_eq!(
        files::import_schematic(&source, "Sayap kiri", &world.root).unwrap(),
        "Sayap kiri (2).nbt"
    );
    assert!(files::import_schematic(&source, "../escape", &world.root).is_err());
    let original = std::fs::read(&source).unwrap();
    std::fs::write(&source, b"bad nbt").unwrap();
    assert!(files::import_schematic(&source, "Invalid", &world.root).is_err());
    let mut raw = Vec::new();
    std::io::Read::read_to_end(
        &mut flate2::read::GzDecoder::new(original.as_slice()),
        &mut raw,
    )
    .unwrap();
    std::fs::write(&source, raw).unwrap();
    let raw_name = files::import_schematic(&source, "Raw", &world.root).unwrap();
    assert_eq!(files::load(&world, &raw_name).unwrap().size, [3, 1, 1]);
    std::fs::remove_file(source).unwrap();
    let names = table::screen_view(&world, TABLE_POS).unwrap().files;
    assert_eq!(names.len(), 4);
    assert!(names.contains(&imported));
    assert_eq!(std::fs::read(folder.join(&imported)).unwrap(), original);
    assert!(table::screen_view(&world, TABLE_POS).unwrap().can_write);
    table::screen_upload(&mut world, UUID, TABLE_POS, "Sayap");
    assert_eq!(world.table.items[0].as_ref().unwrap().count, 2);
    table::screen_upload(&mut world, UUID, TABLE_POS, &imported);
    table::screen_upload(&mut world, UUID, TABLE_POS, &imported);
    assert_eq!(world.table.items[0].as_ref().unwrap().count, 1);
    world.hand = world.table.items[1].take();
    assert!(!data_of(world.hand.as_ref().unwrap()).unwrap().deployed);
    for sneak in [false, true] {
        on_schematic(&mut world, UUID, sneak, [8, 63, 0], [0, 1, 0]);
        Schematics.inventory_tick(
            &mut world,
            &mut InventoryTickEvent {
                selected: true,
                slot: 0,
            },
        );
    }
    let mut message = view_message(&world, UUID);
    view::attach_preview(&world, &mut message);
    assert_eq!(message["preview"]["cells"].as_array().unwrap().len(), 2);
    let data = data_of(world.hand.as_ref().unwrap()).unwrap();
    assert_eq!(data.rotation, Rotation::Clockwise90);
    let stack = world.hand.take().unwrap();
    cannon::check_print(&mut world, stack, data.anchor);
    for name in names {
        std::fs::remove_file(folder.join(name)).unwrap();
    }
    std::fs::remove_dir(folder).unwrap();
    std::fs::remove_dir(world.root).unwrap();
}
