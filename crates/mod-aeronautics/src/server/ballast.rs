//! Native fluid storage for Create Submarines ballast tanks.
use mod_api::{BlockEntityPart, BlockPart, Compound, ModFluidTanks};

pub(crate) const TANK: &str = "create_submarine:ballast_tank";
pub(crate) const CAPACITY: i32 = 8_000;

pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    let kind = r.block_entity_type("ballast_tank").blocks(&[TANK]).build();
    let key = r.block_key(TANK);
    let mut fluids = ModFluidTanks::default();
    fluids.tanks = vec![CAPACITY];
    fluids.faces = std::array::from_fn(|_| vec![0]);
    fluids.inputs = vec![0];
    fluids.outputs = vec![0];
    r.block_fluids(&key, fluids);
    r.block_entity_part(&kind, Tank)
        .expect("ballast tank storage");
}

struct Tank;
#[mod_api::horizon_part]
impl BlockPart for Tank {}
#[mod_api::horizon_part]
impl BlockEntityPart for Tank {
    fn block_entity(
        &self,
        _: mod_api::LevelSide<'_>,
        _: &mut mod_api::BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }
}
