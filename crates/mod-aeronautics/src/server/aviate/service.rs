//! Aviate's routed ground fill port. The engine's own NBT is the only storage.
use super::aircraft;
use mod_api::{
    BlockEntityRef, BlockSide, Compound, FluidKey, FluidResource, FluidStack, ResourceHandler,
    ServerHost, Tag, Transaction,
};

const FUEL: usize = 0;
const OIL: usize = 1;
const COOLANT: usize = 2;
const FIELDS: [&str; 3] = ["EngineFuel", "EngineOil", "EngineCoolant"];

// The JAR tags include both source and flowing forms. Store source ids so
// bucket fills, engine ticks and pipe fills all see the same fuel.
fn accepted(host: &dyn ServerHost, index: usize, id: &str) -> Option<FluidKey> {
    let source = match (index, id) {
        (_, "minecraft:empty") => return None,
        (FUEL, "create_aviate:octanated_lava" | "create_aviate:flowing_octanated_lava") => {
            "create_aviate:octanated_lava"
        }
        (OIL, "create_aviate:castor_oil" | "create_aviate:flowing_castor_oil") => {
            "create_aviate:castor_oil"
        }
        (COOLANT, "minecraft:water" | "minecraft:flowing_water") => "minecraft:water",
        (COOLANT, "create_aviate:antifreeze" | "create_aviate:flowing_antifreeze") => {
            "create_aviate:antifreeze"
        }
        (COOLANT, "create_aviate:profreeze" | "create_aviate:flowing_profreeze") => {
            "create_aviate:profreeze"
        }
        (OIL, _) if host.fluid_in_tag(id, "create_aviate:engine_oil") == Some(true) => id,
        (COOLANT, _)
            if host.fluid_in_tag(id, "create_aviate:coolant") == Some(true)
                || host.fluid_in_tag(id, "minecraft:water") == Some(true) =>
        {
            id
        }
        _ => return None,
    };
    host.fluid_key(source)
}

fn incoming(host: &dyn ServerHost, index: usize, resource: &FluidResource) -> Option<FluidKey> {
    let key = resource.fluid().key()?;
    if !resource.matches(&FluidStack::new(key, 1)) {
        return None;
    }
    accepted(host, index, &key.id(host))
}

struct Port {
    at: BlockSide,
    holder: BlockEntityRef,
}

// Hubs and the motor share the equipment block entity type with piston engines.
fn engine(host: &dyn ServerHost, at: BlockSide) -> Option<&'static str> {
    if !at.level.is_loaded(host, at.pos) {
        return None;
    }
    let state = host.block_state_string(at.level.block_state(host, at.pos)?)?;
    let id = state.split('[').next()?;
    aircraft::ENGINES.into_iter().find(|&name| name == id)
}

pub(in crate::server) fn provide(
    host: &mut dyn ServerHost,
    at: BlockSide,
) -> Option<Box<dyn ResourceHandler<FluidResource>>> {
    engine(host, at)?;
    Some(Box::new(Port {
        at,
        holder: host.block_entity(at.level, at.pos)?,
    }))
}

fn manifold(data: &Compound) -> bool {
    matches!(
        data.get(&"EngineManifold".into()),
        Some(Tag::Byte(1) | Tag::Int(1))
    )
}

struct Tank {
    data: Compound,
    capacity: u32,
    amount: u32,
    fluid: Option<FluidKey>,
}

impl Port {
    fn read(&self, host: &dyn ServerHost) -> Option<(&'static str, Compound)> {
        let id = engine(host, self.at)?;
        if host.block_entity(self.at.level, self.at.pos)? != self.holder {
            return None;
        }
        Some((id, self.holder.data(host)?))
    }

    fn tank(&self, host: &dyn ServerHost, index: usize) -> Option<Tank> {
        let (engine, data) = self.read(host)?;
        Tank::read(host, engine, data, index)
    }
}

impl Tank {
    fn read(host: &dyn ServerHost, engine: &str, data: Compound, index: usize) -> Option<Self> {
        let capacity = match index {
            FUEL => 1000,
            OIL if engine == "create_aviate:rotary_engine" => 1000,
            OIL => 250,
            COOLANT if manifold(&data) => 500,
            _ => return None,
        };
        // Refuse to overwrite malformed or component-bearing saved stacks.
        let (amount, fluid) = match data.get(&FIELDS[index].into()) {
            None => (0, None),
            Some(Tag::Compound(tank)) if tank.is_empty() => (0, None),
            Some(Tag::Compound(tank)) if tank.len() == 2 => {
                let Tag::String(id) = tank.get(&"id".into())? else {
                    return None;
                };
                let Tag::Int(n) = tank.get(&"amount".into())? else {
                    return None;
                };
                let n = u32::try_from(*n).ok().filter(|&n| n <= capacity)?;
                let key = accepted(host, index, &id.to_string_lossy())?;
                (n, (n > 0).then_some(key))
            }
            _ => return None,
        };
        Some(Tank {
            data,
            capacity,
            amount,
            fluid,
        })
    }
}

impl ResourceHandler<FluidResource> for Port {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.read(host)
            .map_or(0, |(_, data)| 2 + usize::from(manifold(&data)))
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        let key = self.tank(host, index)?.fluid?;
        Some(FluidResource::of(&FluidStack::new(key, 1)))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.tank(host, index).map_or(0, |tank| tank.amount)
    }

    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &FluidResource) -> u32 {
        if incoming(host, index, resource).is_none() {
            return 0;
        }
        self.tank(host, index).map_or(0, |tank| tank.capacity)
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        if amount == 0 || host.transaction_current().as_ref() != Some(tx) {
            return 0;
        }
        let Some(key) = incoming(host, index, resource) else {
            return 0;
        };
        let Some(mut tank) = self.tank(host, index) else {
            return 0;
        };
        let moved = tank.fill(host, index, key, amount);
        if moved > 0 && self.holder.replace_data(host, tank.data) == Ok(true) {
            moved
        } else {
            0
        }
    }

    fn extract(
        &self,
        _: &mut dyn ServerHost,
        _: &Transaction,
        _: usize,
        _: &FluidResource,
        _: u32,
    ) -> u32 {
        0
    }
}

impl Tank {
    fn fill(&mut self, host: &dyn ServerHost, index: usize, key: FluidKey, amount: u32) -> u32 {
        let moved = amount.min(self.capacity - self.amount);
        if moved == 0 || self.fluid.is_some_and(|stored| stored != key) {
            return 0;
        }
        let id = key.id(host);
        let marker = match index {
            OIL => Some("TachyonTaggedOil"),
            COOLANT => Some("TachyonTaggedCoolant"),
            _ => None,
        };
        if let Some(marker) = marker {
            if matches!(
                id.as_str(),
                "minecraft:water"
                    | "create_aviate:castor_oil"
                    | "create_aviate:antifreeze"
                    | "create_aviate:profreeze"
            ) {
                self.data.remove(&marker.into());
            } else {
                self.data
                    .insert(marker.into(), Tag::String(id.as_str().into()));
            }
        }
        self.data.insert(
            FIELDS[index].into(),
            Tag::Compound(Compound::from([
                ("id".into(), Tag::String(id.as_str().into())),
                ("amount".into(), Tag::Int((self.amount + moved) as i32)),
            ])),
        );
        self.amount += moved;
        self.fluid = Some(key);
        moved
    }
}

/// The manifold's service inlet routes oil and coolant, never engine fuel.
pub(super) fn fill_manifold(
    host: &dyn ServerHost,
    engine: &str,
    data: &mut Compound,
    id: &str,
    amount: u32,
) -> u32 {
    if !manifold(data) {
        return 0;
    }
    for index in [OIL, COOLANT] {
        let Some(key) = accepted(host, index, id) else {
            continue;
        };
        let Some(mut tank) = Tank::read(host, engine, data.clone(), index) else {
            return 0;
        };
        let moved = tank.fill(host, index, key, amount);
        if moved > 0 {
            *data = tank.data;
        }
        return moved;
    }
    0
}
