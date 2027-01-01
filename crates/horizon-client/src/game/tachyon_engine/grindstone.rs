//! Mechanical Grindstone. The drain owns the feed, tank and paid stroke.
//! Rotation is read from the same solved network as the other Create machines.
use super::{Axis, Game, ItemStack, OWNERS, Owner, Part};
use horizon_client::containers::BlockEntity;
use horizon_core::nbt::{Compound, Tag};
use std::collections::HashMap;
pub(super) use tachyon_mod_support::machines::grindstone::Drain;
use tachyon_mod_support::{
    industry::{Mode, Product},
    machines::grindstone::{GrindTick, GrindstoneDrive},
};

pub(super) const DRAIN: &str = "create_enchantment_industry:grindstone_drain";
pub(super) const WHEEL: &str = "create_enchantment_industry:mechanical_grindstone";
type Pos = [i32; 3];

fn empty_native_drain(data: &Compound) -> bool {
    if data.contains_key(&"HeldItem".into())
        || data.contains_key(&"HeldFluid".into())
        || !matches!(
            data.get(&"ProcessingTicks".into()),
            None | Some(Tag::Int(0))
        )
    {
        return false;
    }
    let Some(Tag::List(tanks)) = data.get(&"fluids".into()) else {
        return false;
    };
    matches!(tanks.as_slice(), [Tag::Compound(tank)]
        if matches!(tank.get(&"Amount".into()), Some(Tag::Int(0))))
}

fn outlet(dimension: &str, pos: Pos, accept: &mut dyn FnMut(&str, u32) -> u32) {
    OWNERS.with(|owners| {
        let Ok(mut owners) = owners.try_borrow_mut() else {
            return;
        };
        let Some(owner) = owners.get_mut(dimension) else {
            return;
        };
        if !matches!(owner.index.parts.get(&pos), Some(Part::GrindstoneDrain(_))) {
            return;
        }
        let Some(drain) = owner.grindstones.get_mut(&pos) else {
            return;
        };
        let Some(fluid) = drain.fluid() else { return };
        let moved = accept(&fluid.id, fluid.amount).min(fluid.amount);
        if moved > 0 {
            let id = fluid.id.clone();
            drain.drain(&id, moved);
            owner.mills_changed = true;
        }
    });
}

pub(super) fn read(value: &serde_json::Value) -> HashMap<Pos, Drain> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| serde_json::from_value::<(Pos, Drain)>(row.clone()).ok())
        .collect()
}

fn feed(stack: &ItemStack) -> Option<Product> {
    if stack.extra.is_some() || stack.damage != 0 || !(1..=64).contains(&stack.count) {
        return None;
    }
    Some(Product {
        id: stack.item.to_string(),
        amount: stack.count,
    })
}

fn drive(owner: &Owner, p: Pos) -> Option<GrindstoneDrive> {
    let Part::GrindstoneDrain(facing) = owner.index.parts.get(&p)? else {
        return None;
    };
    let wheel = [p[0], p[1].checked_add(1)?, p[2]];
    let speed = |pos| {
        if owner.shown.jammed.contains(pos) {
            0.
        } else {
            owner.shown.speeds.get(pos).map_or(0., |s| s[0])
        }
    };
    Some(GrindstoneDrive {
        drain_rpm: speed(&p),
        wheel_rpm: speed(&wheel),
        aligned: owner.index.parts.get(&wheel) == Some(&Part::GrindstoneWheel(facing.axis())),
    })
}

impl Owner {
    pub(super) fn remove_grindstones(
        &mut self,
        removed: &[Pos],
        drops: &mut Vec<(Pos, ItemStack)>,
    ) -> bool {
        let before = self.grindstones.len();
        self.grindstones.retain(|p, drain| {
            if !removed.contains(p)
                && (!self.index.known.contains(&(p[0] >> 4, p[2] >> 4))
                    || matches!(self.index.parts.get(p), Some(Part::GrindstoneDrain(_))))
            {
                return true;
            }
            if let Some(feed) = drain.take() {
                drops.push((*p, ItemStack::new(&feed.id, feed.amount)));
            }
            false
        });
        self.grindstones.len() != before
    }
}

impl Game<'_> {
    /// MechanicalGrindStoneItem.PlaceContext replaces the clicked item drain
    /// instead of placing the wheel next to it. The server owns the conversion.
    pub(in crate::game) fn tachyon_upgrade_drain(
        &mut self,
        stack: &ItemStack,
        pos: Pos,
    ) -> Option<bool> {
        if &*stack.item != WHEEL || self.native_block(pos) != "create:item_drain" {
            return None;
        }
        if self.remote.is_some()
            || !self.may_build()
            || self.block_action_restricted(pos)
            || stack.count == 0
            || stack.damage != 0
            || stack.extra.is_some()
        {
            return Some(false);
        }
        let dimension = self.dim.id();
        let [x, y, z] = pos;
        if crate::tachyon_native_mods::create_active() {
            let Some(BlockEntity::Mod(entity)) = self.world.block_entities.get(&(x, y, z)) else {
                return Some(false);
            };
            if entity.id() != "create:item_drain"
                || entity.items.iter().any(Option::is_some)
                || !empty_native_drain(&entity.nbt)
            {
                return Some(false);
            }
        }
        let occupied = OWNERS.with_borrow_mut(|owners| {
            let owner = owners.entry(dimension).or_default();
            owner.load(&self.save.root, dimension);
            owner.mills.get(&pos).is_some_and(|m| !m.is_empty())
                || owner.tanks.get(&pos).is_some_and(|t| t.amount != 0)
                || owner.grindstones.get(&pos).is_some_and(|d| !d.is_empty())
        });
        if occupied {
            return Some(false);
        }
        let registry = self.pack.assets.registry;
        let Some(mut state) = registry
            .default_state(DRAIN)
            .and_then(|id| registry.state(id))
            .cloned()
        else {
            return Some(false);
        };
        let facing = super::hose::horizontal(self.yaw).opposite();
        state
            .properties
            .insert("facing".into(), facing.name().into());
        let Some(id) = registry.id(&state) else {
            return Some(false);
        };
        if !self.native_set_block(dimension, pos, id, 3) {
            return Some(false);
        }
        self.consume_held();
        Some(true)
    }

    pub(super) fn grindstone_accepts(&self, stack: &ItemStack) -> bool {
        let Some(input) = feed(stack) else {
            return false;
        };
        let items = self.items();
        items.get(&input.id).is_some()
            && self
                .machine_recipes()
                .find_machine(Mode::Grinding, &input.id, |tag, id| {
                    items.item_in_tag(tag, id)
                })
                .is_some()
    }

    pub(super) fn tachyon_use_grindstone(&mut self, pos: Pos) -> bool {
        let dimension = self.dim.id();
        let root = self.save.root.clone();
        let input = match self.held() {
            Some(stack) if self.grindstone_accepts(stack) => feed(stack),
            Some(_) => return false,
            None => None,
        };
        OWNERS.with_borrow_mut(|owners| {
            let owner = owners.entry(dimension).or_default();
            owner.load(&root, dimension);
            if let Some(input) = input {
                if !owner.grindstones.entry(pos).or_default().insert(input) {
                    return false;
                }
                *self.held_mut() = None;
            } else {
                let Some(input) = owner.grindstones.get_mut(&pos).and_then(Drain::take) else {
                    return false;
                };
                *self.held_mut() = Some(ItemStack::new(&input.id, input.amount));
            }
            owner.save(&root, dimension);
            true
        })
    }

    pub(super) fn tachyon_grindstones(&mut self) -> bool {
        let dimension = self.dim.id();
        let native = crate::tachyon_native_mods::create_active();
        OWNERS.with_borrow_mut(|owners| {
            let Some(owner) = owners.get_mut(dimension) else {
                return false;
            };
            let mut changed = false;
            if native {
                mod_create::register_grindstone_outlet(outlet);
                for (&p, part) in &owner.index.parts {
                    let direction = match part {
                        Part::GrindstoneDrain(facing) => facing.name(),
                        Part::GrindstoneWheel(Axis::X) => "x",
                        Part::GrindstoneWheel(Axis::Y) => "y",
                        Part::GrindstoneWheel(Axis::Z) => "z",
                        _ => continue,
                    };
                    let (rpm, broken) = mod_create::report_grindstone(dimension, p, direction);
                    let rpm = if broken { 0. } else { rpm };
                    changed |= owner.shown.speeds.insert(p, [rpm; 2]) != Some([rpm; 2]);
                }
            }
            if owner.grindstones.is_empty() {
                return changed;
            }
            let recipes = self.machine_recipes();
            let items = self.items();
            let tasks: Vec<_> = owner
                .grindstones
                .keys()
                .filter_map(|&p| Some((p, drive(owner, p)?)))
                .collect();
            for (p, drive) in tasks {
                let Some(drain) = owner.grindstones.get_mut(&p) else {
                    continue;
                };
                let outcome = drain.tick(recipes, drive, |tag, id| items.item_in_tag(tag, id));
                if matches!(
                    outcome,
                    GrindTick::Grinding | GrindTick::Returning | GrindTick::Converted
                ) {
                    owner.mills_changed = true;
                }
                changed |= outcome == GrindTick::Converted;
            }
            changed
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::part_of;
    use super::*;
    use tachyon_mod_support::machines::Recipes;

    #[test]
    fn grindstone_upgrade_refuses_stored_or_in_flight_drain_contents() {
        let mut data = Compound::new();
        assert!(!empty_native_drain(&data));
        let tank = |amount| {
            Tag::List(vec![Tag::Compound(Compound::from([(
                "Amount".into(),
                Tag::Int(amount),
            )]))])
        };
        data.insert("fluids".into(), tank(1));
        assert!(!empty_native_drain(&data));
        data.insert("fluids".into(), tank(0));
        assert!(empty_native_drain(&data));
        for field in ["HeldItem", "HeldFluid", "ProcessingTicks"] {
            data.insert(field.into(), Tag::Int(1));
            assert!(!empty_native_drain(&data));
            data.remove(&field.into());
        }
    }

    #[test]
    fn grindstone_world_save_keeps_paid_xp_and_drops_only_unprocessed_gems() {
        let root = tempfile::tempdir().unwrap();
        let dim = "minecraft:overworld";
        let p = [17, 64, 3];
        let wheel = [17, 65, 3];
        let gem = "ars_nouveau:greater_experience_gem";
        let mut recipes = Recipes::default();
        assert!(recipes.load("data/create_enchantment_industry/recipe/grinding/ars_nouveau/greater_experience_gem.json",
            br#"{"type":"create_enchantment_industry:grinding",
                "neoforge:conditions":[{"type":"neoforge:mod_loaded","modid":"ars_nouveau"}],
                "ingredients":[{"item":"ars_nouveau:greater_experience_gem"}],
                "results":[{"id":"create_enchantment_industry:experience","amount":12}]}"#, |_|true).unwrap());
        let mut owner = Owner::default();
        owner.index.parts.insert(
            p,
            part_of(DRAIN, |k| (k == "facing").then_some("east")).unwrap(),
        );
        owner.index.parts.insert(
            wheel,
            part_of(WHEEL, |k| (k == "axis").then_some("y")).unwrap(),
        );
        owner
            .shown
            .speeds
            .extend([(p, [24.; 2]), (wheel, [-48.; 2])]);
        let mut drain = Drain::default();
        assert!(drain.insert(feed(&ItemStack::new(gem, 2)).unwrap()));
        assert_eq!(
            drain.tick(&recipes, drive(&owner, p).unwrap(), |_, _| false),
            GrindTick::Paused
        );
        owner.index.parts.insert(
            wheel,
            part_of(WHEEL, |k| (k == "axis").then_some("x")).unwrap(),
        );
        let aligned = drive(&owner, p).unwrap();
        assert_eq!(
            drain.tick(&recipes, aligned, |_, _| false),
            GrindTick::Converted
        );
        owner.grindstones.insert(p, drain);
        owner.save(root.path(), dim);
        let mut loaded = Owner::default();
        loaded.load(root.path(), dim);
        let drain = loaded.grindstones.get_mut(&p).unwrap();
        assert_eq!(
            drain.tick(&recipes, aligned, |_, _| false),
            GrindTick::Returning
        );
        assert_eq!(drain.fluid().unwrap().amount, 12);
        let mut drops = Vec::new();
        assert!(loaded.remove_grindstones(&[p], &mut drops));
        assert!(!loaded.remove_grindstones(&[p], &mut drops));
        assert_eq!(drops.len(), 1);
        assert_eq!(&*drops[0].1.item, gem);
        assert_eq!(drops[0].1.count, 1);
    }
}
