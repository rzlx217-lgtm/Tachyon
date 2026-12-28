//! Native fluid storage for Create Submarines ballast tanks.
use mod_api::{
    BlockEntityPart, BlockEntityRef, BlockPart, BlockSide, Compound, FluidResource, FluidStack,
    ModFluidTanks, ResourceHandler, ServerHost, Tag, Transaction,
};

const WATER: &str = "minecraft:water";

pub(crate) const TANK: &str = "create_submarine:ballast_tank";
pub(crate) const CAPACITY: i32 = 8_000;

pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    let kind = r.block_entity_type("ballast_tank").blocks(&[TANK]).build();
    let key = r.block_key(TANK);
    let mut fluids = ModFluidTanks::default();
    fluids.tanks = vec![CAPACITY];
    // Keep generic automation closed. Only the water port may change the tank.
    r.block_fluids(&key, fluids);
    r.block_entity_capability_before_game(&mod_api::FLUIDS, &kind, provide);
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

fn water(tank: &Compound, id: &str, amount: &str) -> Option<i32> {
    if tank.is_empty() {
        return Some(0);
    }
    let Tag::String(name) = tank.get(&id.into())? else {
        return None;
    };
    let Tag::Int(n) = tank.get(&amount.into())? else {
        return None;
    };
    // Never strip components from a fluid we cannot faithfully return.
    if tank.len() != 2 {
        return None;
    }
    match name.to_string_lossy().as_str() {
        WATER if *n >= 0 => Some(*n),
        "minecraft:empty" if *n == 0 => Some(0),
        _ => None,
    }
}

// Imported saves use Tank.Fluid. Native saves use fluids[0]. When both
// contain water they represent the same tank, never two independent amounts.
pub(super) fn water_amount(data: &Compound) -> Option<i32> {
    let legacy = match data.get(&"Tank".into()) {
        None => 0,
        Some(Tag::Compound(tank)) => match tank.get(&"Fluid".into()) {
            None => 0,
            Some(Tag::Compound(fluid)) => water(fluid, "id", "amount")?,
            _ => return None,
        },
        _ => return None,
    };
    let native = match data.get(&"fluids".into()) {
        None => 0,
        Some(Tag::List(tanks)) => match tanks.as_slice() {
            [] => 0,
            [Tag::Compound(tank)] => water(tank, "Fluid", "Amount")?,
            _ => return None,
        },
        _ => return None,
    };
    if native != 0 && legacy != 0 && native != legacy {
        return None;
    }
    Some(native.max(legacy))
}

fn store(data: &mut Compound, n: i32) {
    let fluid = if n == 0 { "minecraft:empty" } else { WATER };
    let native = Compound::from([
        ("Fluid".into(), Tag::String(fluid.into())),
        ("Amount".into(), Tag::Int(n)),
    ]);
    data.insert("fluids".into(), Tag::List(vec![Tag::Compound(native)]));
    if let Some(Tag::Compound(tank)) = data.get_mut(&"Tank".into()) {
        if n == 0 {
            tank.remove(&"Fluid".into());
        } else {
            let legacy = Compound::from([
                ("id".into(), Tag::String(WATER.into())),
                ("amount".into(), Tag::Int(n)),
            ]);
            tank.insert("Fluid".into(), Tag::Compound(legacy));
        }
    }
}

struct Port {
    at: BlockSide,
    holder: BlockEntityRef,
}

pub(super) fn provide(
    host: &mut dyn ServerHost,
    at: BlockSide,
) -> Option<Box<dyn ResourceHandler<FluidResource>>> {
    Some(Box::new(Port {
        at,
        holder: host.block_entity(at.level, at.pos)?,
    }))
}

impl Port {
    fn read(&self, host: &dyn ServerHost, index: usize) -> Option<(Compound, u32)> {
        let BlockSide { level, pos, .. } = self.at;
        if index != 0
            || host.block_entity(level, pos) != Some(self.holder)
            || !level.is_loaded(host, pos)
            || host
                .block_state_string(level.block_state(host, pos)?)?
                .split('[')
                .next()
                != Some(TANK)
        {
            return None;
        }
        let data = self.holder.data(host)?;
        let n = water_amount(&data)?;
        (0..=CAPACITY).contains(&n).then_some((data, n as u32))
    }

    fn accepts(host: &dyn ServerHost, resource: &FluidResource) -> bool {
        host.fluid_key(WATER)
            .is_some_and(|key| resource.matches(&FluidStack::new(key, 1)))
    }

    fn change(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
        fill: bool,
    ) -> u32 {
        if amount == 0
            || host.transaction_current().as_ref() != Some(tx)
            || !Self::accepts(host, resource)
        {
            return 0;
        }
        let Some((mut data, n)) = self.read(host, index) else {
            return 0;
        };
        let moved = amount.min(if fill { CAPACITY as u32 - n } else { n });
        if moved == 0 {
            return 0;
        }
        let updated = if fill { n + moved } else { n - moved };
        store(&mut data, updated as i32);
        if self.holder.replace_data(host, data) == Ok(true) {
            moved
        } else {
            0
        }
    }
}

impl ResourceHandler<FluidResource> for Port {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        usize::from(self.read(host, 0).is_some())
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        let (_, n) = self.read(host, index)?;
        if n == 0 {
            return None;
        }
        Some(FluidResource::of(&FluidStack::new(
            host.fluid_key(WATER)?,
            n,
        )))
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.read(host, index).map_or(0, |(_, n)| n)
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &FluidResource) -> u32 {
        if Self::accepts(host, resource) && self.read(host, index).is_some() {
            CAPACITY as u32
        } else {
            0
        }
    }
    fn insert(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        self.change(host, tx, index, resource, amount, true)
    }
    fn extract(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        self.change(host, tx, index, resource, amount, false)
    }
}
