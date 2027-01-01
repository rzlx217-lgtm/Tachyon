//! Single connector tank shared by ground capabilities and vessel cargo.
use super::hose::{self, Kind};
use mod_api::{
    BlockEntityRef, BlockSide, Compound, FluidKey, FluidResource, FluidStack, Identifier,
    ResourceHandler, ServerHost, Tag, Transaction,
};

const TANK: &str = "TachyonHoseTank";

fn capacity(kind: Kind) -> Option<u32> {
    match kind {
        Kind::Radiator => Some(500),
        Kind::Hook => Some(100),
        Kind::Engine => None,
    }
}

// Direct tick callers resolve registry ids before moving fluid. Keep other
// registered fluids distinct, including fluids supplied by data packs.
fn source(id: &str) -> Option<&str> {
    Some(match id {
        "minecraft:empty" => return None,
        "minecraft:water" | "minecraft:flowing_water" => "minecraft:water",
        "minecraft:lava" | "minecraft:flowing_lava" => "minecraft:lava",
        "create_aviate:octanated_lava" | "create_aviate:flowing_octanated_lava" => {
            "create_aviate:octanated_lava"
        }
        "create_aviate:castor_oil" | "create_aviate:flowing_castor_oil" => {
            "create_aviate:castor_oil"
        }
        "create_aviate:antifreeze" | "create_aviate:flowing_antifreeze" => {
            "create_aviate:antifreeze"
        }
        "create_aviate:profreeze" | "create_aviate:flowing_profreeze" => "create_aviate:profreeze",
        _ => {
            Identifier::parse_namespaced(id)?;
            id
        }
    })
}

struct Tank {
    capacity: u32,
    id: Option<String>,
    amount: u32,
}

impl Tank {
    fn read(data: &Compound, kind: Kind) -> Option<Self> {
        let capacity = capacity(kind)?;
        let mut tank = Self {
            capacity,
            id: None,
            amount: 0,
        };
        let Some(value) = data.get(&TANK.into()) else {
            return Some(tank);
        };
        let Tag::Compound(stack) = value else {
            return None;
        };
        if stack.is_empty() {
            return Some(tank);
        }
        let (Some(Tag::String(id)), Some(Tag::Int(amount))) =
            (stack.get(&"id".into()), stack.get(&"amount".into()))
        else {
            return None;
        };
        let amount = u32::try_from(*amount).ok()?;
        if stack.len() != 2 || amount > capacity {
            return None;
        }
        let id = id.to_string_lossy();
        let id = source(&id)?;
        if amount > 0 {
            tank.id = Some(id.to_owned());
            tank.amount = amount;
        }
        Some(tank)
    }

    fn change(&self, data: &mut Compound, id: &str, amount: u32, fill: bool) -> u32 {
        if self.id.as_deref().is_some_and(|stored| stored != id) {
            return 0;
        }
        let moved = amount.min(if fill {
            self.capacity - self.amount
        } else {
            self.amount
        });
        if moved == 0 {
            return 0;
        }
        let remaining = if fill {
            self.amount + moved
        } else {
            self.amount - moved
        };
        if remaining == 0 {
            data.remove(&TANK.into());
        } else {
            data.insert(
                TANK.into(),
                Tag::Compound(Compound::from([
                    ("id".into(), Tag::String(id.into())),
                    ("amount".into(), Tag::Int(remaining as i32)),
                ])),
            );
        }
        moved
    }
}

pub(in crate::server) fn contents(data: &Compound, kind: Kind) -> Option<(String, u32)> {
    let tank = Tank::read(data, kind)?;
    Some((tank.id?, tank.amount))
}

pub(in crate::server) fn insert(data: &mut Compound, kind: Kind, id: &str, amount: u32) -> u32 {
    let (Some(id), Some(tank)) = (source(id), Tank::read(data, kind)) else {
        return 0;
    };
    tank.change(data, id, amount, true)
}

pub(in crate::server) fn drain(data: &mut Compound, kind: Kind, id: &str, amount: u32) -> u32 {
    let (Some(id), Some(tank)) = (source(id), Tank::read(data, kind)) else {
        return 0;
    };
    tank.change(data, id, amount, false)
}

struct Port {
    at: BlockSide,
    holder: BlockEntityRef,
    kind: Kind,
}

fn connector(host: &dyn ServerHost, at: BlockSide) -> Option<Kind> {
    if !at.level.is_loaded(host, at.pos) {
        return None;
    }
    let state = host.block_state_string(at.level.block_state(host, at.pos)?)?;
    let kind = hose::kind(state.split('[').next()?)?;
    capacity(kind)?;
    Some(kind)
}

pub(in crate::server) fn provide(
    host: &mut dyn ServerHost,
    at: BlockSide,
) -> Option<Box<dyn ResourceHandler<FluidResource>>> {
    Some(Box::new(Port {
        kind: connector(host, at)?,
        holder: host.block_entity(at.level, at.pos)?,
        at,
    }))
}

fn plain_key(resource: &FluidResource) -> Option<FluidKey> {
    let key = resource.fluid().key()?;
    resource.matches(&FluidStack::new(key, 1)).then_some(key)
}

fn offered(host: &dyn ServerHost, resource: &FluidResource) -> Option<String> {
    let id = plain_key(resource)?.id(host);
    let id = source(&id)?;
    host.fluid_key(id)?;
    Some(id.to_owned())
}

impl Port {
    fn read(&self, host: &dyn ServerHost, index: usize) -> Option<(Compound, Tank)> {
        if index != 0
            || connector(host, self.at)? != self.kind
            || host.block_entity(self.at.level, self.at.pos)? != self.holder
        {
            return None;
        }
        let data = self.holder.data(host)?;
        let tank = Tank::read(&data, self.kind)?;
        if let Some(id) = &tank.id {
            host.fluid_key(id)?;
        }
        Some((data, tank))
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
        if amount == 0 || host.transaction_current().as_ref() != Some(tx) {
            return 0;
        }
        let Some((mut data, tank)) = self.read(host, index) else {
            return 0;
        };
        let Some(id) = offered(host, resource) else {
            return 0;
        };
        let moved = tank.change(&mut data, &id, amount, fill);
        if moved > 0 && self.holder.replace_data(host, data) == Ok(true) {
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
        let (_, tank) = self.read(host, index)?;
        let key = host.fluid_key(&tank.id?)?;
        Some(FluidResource::of(&FluidStack::new(key, tank.amount)))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.read(host, index).map_or(0, |(_, tank)| tank.amount)
    }

    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &FluidResource) -> u32 {
        let Some((_, tank)) = self.read(host, index) else {
            return 0;
        };
        let Some(id) = offered(host, resource) else {
            return 0;
        };
        if tank.id.as_deref().is_some_and(|stored| stored != id) {
            0
        } else {
            tank.capacity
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

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::__private::parts_installation::fluid_key;

    #[test]
    fn transfers_preserve_hose_links_and_never_mix_or_overdraw() {
        let original = Compound::from([("TachyonHose1".into(), Tag::IntArray(vec![1, 0, 0, 7]))]);
        let mut data = original.clone();
        for (kind, limit) in [(Kind::Hook, 100), (Kind::Radiator, 500)] {
            assert_eq!(insert(&mut data, kind, "minecraft:flowing_water", 37), 37);
            assert_eq!(
                insert(&mut data, kind, "minecraft:water", u32::MAX),
                limit - 37
            );
            assert_eq!(
                contents(&data, kind),
                Some(("minecraft:water".into(), limit))
            );
            assert_eq!(drain(&mut data, kind, "create_aviate:antifreeze", 20), 0);
            assert_eq!(drain(&mut data, kind, "minecraft:flowing_water", 20), 20);
            assert_eq!(insert(&mut data, kind, "create_aviate:antifreeze", 20), 0);
            assert_eq!(
                drain(&mut data, kind, "minecraft:water", u32::MAX),
                limit - 20
            );
            assert_eq!(contents(&data, kind), None);
            assert_eq!(data, original);
        }
    }

    #[test]
    fn flowing_variants_write_flat_source_stacks() {
        for name in ["octanated_lava", "castor_oil", "antifreeze", "profreeze"] {
            let mut data = Compound::new();
            let flowing = format!("create_aviate:flowing_{name}");
            let still = format!("create_aviate:{name}");
            assert_eq!(insert(&mut data, Kind::Hook, &flowing, 12), 12);
            assert_eq!(
                data[&"TachyonHoseTank".into()],
                Tag::Compound(Compound::from([
                    ("id".into(), Tag::String(still.as_str().into())),
                    ("amount".into(), Tag::Int(12)),
                ]))
            );
            assert_eq!(drain(&mut data, Kind::Hook, &still, 4), 4);
            assert_eq!(contents(&data, Kind::Hook), Some((still, 8)));
        }
    }

    #[test]
    fn invalid_storage_and_non_connectors_are_never_repaired_by_a_transfer() {
        let water = "minecraft:water";
        let stack = |id: &str, amount| {
            Compound::from([
                ("id".into(), Tag::String(id.into())),
                ("amount".into(), Tag::Int(amount)),
            ])
        };
        let mut patched = stack(water, 1);
        patched.insert("components".into(), Tag::Compound(Compound::new()));
        for bad in [
            Tag::Int(1),
            Tag::Compound(stack(water, -1)),
            Tag::Compound(stack(water, 101)),
            Tag::Compound(stack("minecraft:empty", 1)),
            Tag::Compound(stack("bad id", 1)),
            Tag::Compound(patched),
            Tag::Compound(Compound::from([("amount".into(), Tag::Int(1))])),
        ] {
            let mut data = Compound::from([(TANK.into(), bad)]);
            let before = data.clone();
            assert_eq!(contents(&data, Kind::Hook), None);
            assert_eq!(insert(&mut data, Kind::Hook, water, 1), 0);
            assert_eq!(drain(&mut data, Kind::Hook, water, 1), 0);
            assert_eq!(data, before);
        }
        let mut data = Compound::new();
        assert_eq!(insert(&mut data, Kind::Engine, water, 1), 0);
        assert_eq!(insert(&mut data, Kind::Hook, "minecraft:empty", 1), 0);
        assert!(data.is_empty());
    }

    #[test]
    fn component_bearing_resources_cannot_be_flattened() {
        let mut stack = FluidStack::new(fluid_key(1), 50);
        assert_eq!(plain_key(&FluidResource::of(&stack)), Some(fluid_key(1)));
        let patch = Compound::from([(
            "minecraft:custom_data".into(),
            Tag::Compound(Compound::new()),
        )]);
        stack.components = Some(Box::new(patch.into()));
        assert_eq!(plain_key(&FluidResource::of(&stack)), None);
    }
}
