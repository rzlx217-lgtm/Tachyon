//! Slice & Dice 4.3.4. Keep the mounted tool as a full ItemStack, and only
//! project plain stacks on depots into the cutting recipe adapter.
use super::{
    Game, ItemStack, OWNERS, Owner, Part,
    millstone::{Held, Mill},
};
use horizon_client::containers::BlockEntity;
use horizon_core::{nbt::Tag, random::RandomSource};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    io::Read,
};
use tachyon_mod_support::slicer::{Product, SlicerData, SlicerDrive, SlicerRegistry, SlicerTick};

pub(super) const ID: &str = "sliceanddice:slicer";
type Pos = [i32; 3];
type Slots = [Option<Product>; 9];

#[derive(Default, Debug, Serialize, Deserialize)]
pub(super) struct Head {
    #[serde(with = "super::chute::stack_nbt")]
    pub(super) tool: Option<ItemStack>,
    ticks: Option<u16>,
    #[serde(skip)]
    accepts: HashSet<String>,
}

fn filter(dimension: &'static str, pos: Pos, item: &str) -> bool {
    OWNERS.with(|owners| {
        let Ok(owners) = owners.try_borrow() else {
            return false;
        };
        owners
            .get(dimension)
            .and_then(|owner| owner.slicers.get(&pos))
            .is_some_and(|head| head.accepts.contains(item))
    })
}

impl Head {
    pub(super) fn stroke(&self) -> Option<[i32; 2]> {
        Some([3, i32::from(self.ticks?)])
    }

    pub(super) fn has_state(&self) -> bool {
        self.tool.is_some() || self.ticks.is_some()
    }
    pub(super) fn holding(&self) -> bool {
        self.ticks.is_some_and(|progress| progress <= 120)
    }
}

/// Belt/depot travel and head angle from the server's stroke. Progress
/// stays at contact while the output slots are full, even if RPM changes.
pub(super) fn pose(stroke: Option<[i32; 2]>, rpm: f32, time: f64) -> (f32, f32) {
    let (offset, multiplier) = match stroke {
        Some([3, ticks @ 0..=300]) => (
            0.4 + 0.4 * super::press::head(ticks as f32),
            if ticks <= 20 { 2.0 } else { 1.0 },
        ),
        _ => (0.4, 0.5),
    };
    let degrees = (time * f64::from(rpm) * multiplier * 0.6) % 360.0;
    (offset, (degrees as f32).to_radians())
}

#[derive(Clone, Copy, Deserialize)]
#[serde(default)]
pub(super) struct Settings {
    ignore_rotation: bool,
    consume_tool_durability: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ignore_rotation: false,
            consume_tool_durability: true,
        }
    }
}

impl Settings {
    fn load() -> Self {
        #[derive(Deserialize)]
        struct Config {
            slicer: Settings,
        }
        let path = Game::game_dir().join("config/sliceanddice-common.toml");
        let mut text = String::new();
        if let Ok(file) = std::fs::File::open(path)
            && let Ok(0..=65536) = file.take(65537).read_to_string(&mut text)
            && let Ok(config) = toml::from_str::<Config>(&text)
        {
            return config.slicer;
        }
        Self::default()
    }
}

pub(super) fn read(value: &serde_json::Value) -> HashMap<Pos, Head> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let (pos, mut head): (Pos, Head) = serde_json::from_value(row.clone()).ok()?;
            if SlicerData::for_native_depot(head.ticks, None).is_err() {
                head.ticks = None;
            }
            Some((pos, head))
        })
        .collect()
}

impl Owner {
    pub(super) fn remove_slicers(
        &mut self,
        removed: &[Pos],
        drops: &mut Vec<(Pos, ItemStack)>,
    ) -> bool {
        let before = self.slicers.len();
        self.slicers.retain(|p, head| {
            if !removed.contains(p)
                && (!self.index.known.contains(&(p[0] >> 4, p[2] >> 4))
                    || self.index.parts.get(p) == Some(&Part::Slicer))
            {
                return true;
            }
            if let Some(stack) = head.tool.take() {
                drops.push((*p, stack));
            }
            false
        });
        before != self.slicers.len()
    }
}

fn mill_slots(mill: &Mill) -> Option<Slots> {
    // A legacy mill can hold nine outputs. Never truncate to fit a depot.
    if mill.outputs.len() > 8 {
        return None;
    }
    let mut slots = std::array::from_fn(|_| None);
    for (slot, held) in slots
        .iter_mut()
        .zip(std::iter::once(mill.input.as_ref()).chain(mill.outputs.iter().map(Some)))
    {
        *slot = held.map(|h| Product {
            id: h.item.clone(),
            count: h.count,
        });
    }
    Some(slots)
}

fn write_mill(mill: &mut Mill, slots: Slots) {
    let held = |p: Product| Held {
        item: p.id,
        count: p.count,
    };
    let mut products = slots.into_iter();
    mill.input = products.next().flatten().map(held);
    mill.outputs = products.flatten().map(held).collect();
    mill.progress = 0.0;
}

fn native_slots(items: &[Option<ItemStack>]) -> Option<Slots> {
    let items: &[Option<ItemStack>; 9] = items.try_into().ok()?;
    let mut slots = std::array::from_fn(|_| None);
    for (slot, stack) in slots.iter_mut().zip(items) {
        if let Some(stack) = stack {
            if stack.extra.is_some() || stack.damage != 0 {
                return None;
            }
            *slot = Some(Product {
                id: stack.item.to_string(),
                count: stack.count,
            });
        }
    }
    Some(slots)
}

impl Game<'_> {
    pub(super) fn slicer_accepts(&self, stack: &ItemStack) -> bool {
        let items = self.items();
        let info = items.get(&stack.item);
        let max = stack.max_damage(info);
        stack.count == 1
            && &*stack.item != "create:wrench"
            && info.is_some()
            && (0..max).contains(&stack.effective_damage(info))
            && items.item_in_tag("sliceanddice:allowed_tools", &stack.item)
    }

    pub(super) fn tachyon_use_slicer(&mut self, pos: Pos) -> bool {
        if self.held().is_some_and(|stack| !self.slicer_accepts(stack)) {
            return false;
        }
        let dimension = self.dim.id();
        let root = self.save.root.clone();
        OWNERS.with_borrow_mut(|owners| {
            let owner = owners.entry(dimension).or_default();
            owner.load(&root, dimension);
            if self.held().is_none() && !owner.slicers.get(&pos).is_some_and(|h| h.tool.is_some()) {
                return false;
            }
            let head = owner.slicers.entry(pos).or_default();
            std::mem::swap(self.held_mut(), &mut head.tool);
            head.accepts.clear();
            if !head.has_state() {
                owner.slicers.remove(&pos);
            }
            owner.save(&root, dimension);
            true
        })
    }

    /// Create locks the item only after it reaches the centre and passes its gap check.
    fn slicer_native_input(&self, [x, y, z]: Pos) -> Option<Slots> {
        let BlockEntity::Mod(depot) = self.world.block_entities.get(&(x, y, z))? else {
            return None;
        };
        if depot.id() != "create:depot" {
            return None;
        }
        if depot.items.first()?.is_some() {
            let held = depot.nbt.get(&"HeldItem".into())?;
            if !matches!(held.get("Locked"), Some(Tag::Byte(1))) {
                return None;
            }
            let Tag::Float(bits) = held.get("Pos")? else {
                return None;
            };
            let pos = f32::from_bits(*bits);
            if !pos.is_finite() || 0.5 - pos >= 1.0 / 16.0 {
                return None;
            }
        }
        native_slots(&depot.items)
    }

    fn slicer_filter(&self, head: &mut Head, rpm: f32, settings: Settings) {
        use horizon_client::items::TagRegistry;
        head.accepts.clear();
        if !rpm.is_finite() || rpm == 0.0 || (rpm > 0.0 && !settings.ignore_rotation) {
            return;
        }
        let Some(tool) = head.tool.as_ref().filter(|t| self.slicer_accepts(t)) else {
            return;
        };
        let items = self.items();
        for cut in self.machine_recipes().cuts() {
            if !items.item_in_tag(cut.tool_tag(), &tool.item) {
                continue;
            }
            if cut.matches_input(cut.input(), |_, _| false) {
                head.accepts.insert(cut.input().to_owned());
            } else if let Some(members) = items.tag_members(TagRegistry::Item, cut.input()) {
                head.accepts.extend(members.iter().cloned());
            }
        }
    }

    fn slicer_cut(
        &mut self,
        head: &mut Head,
        slots: &mut Slots,
        rpm: f32,
        settings: Settings,
        belt: Option<(Pos, &str)>,
    ) -> SlicerTick {
        let tools = self.items();
        let mounted = head.tool.as_ref().filter(|t| self.slicer_accepts(t));
        let Ok(mut press) = SlicerData::for_native_depot(head.ticks, mounted.map(|t| &*t.item))
        else {
            return SlicerTick::Idle;
        };
        let registry = SlicerRegistry {
            item_tag: &|tag, item| tools.item_in_tag(tag, item),
            stack_limit: &|id| tools.get(id).map_or(0, |i| i.max_stack),
            max_damage: &|_| mounted.map(|t| t.max_damage(tools.get(&t.item)) as u32),
        };
        if slots
            .iter()
            .flatten()
            .any(|p| !(1..=(registry.stack_limit)(&p.id).min(64)).contains(&p.count))
        {
            return SlicerTick::Idle;
        }
        // Advance the world's random stream only on a committed cut.
        let mut random = self.world.random.clone();
        let drive = SlicerDrive {
            rpm,
            speed_requirement_met: true,
            ignore_rotation: settings.ignore_rotation,
            consume_tool_durability: false,
        };
        let Ok(result) = press.tick_depot(self.machine_recipes(), drive, slots, &registry, || {
            random.next_float()
        }) else {
            return SlicerTick::Idle;
        };
        if result == SlicerTick::Cut
            && let Some((target, id)) = belt
        {
            let products = slots
                .iter()
                .flatten()
                .map(|p| (p.id.clone(), p.count))
                .collect::<Vec<_>>();
            if !mod_create::apply_slicer_cut(self, target, id, &products) {
                return SlicerTick::Idle;
            }
        }
        head.ticks = press.progress();
        if result == SlicerTick::Cut {
            self.world.random = random;
            if settings.consume_tool_durability
                && let Some(tool) = &head.tool
            {
                head.tool = self.damage_stack(tool, 1, false).0;
            }
        }
        result
    }

    /// Return the head even when the last output was removed on contact.
    pub(super) fn tachyon_slicers(&mut self) -> bool {
        let dimension = self.dim.id();
        let native = crate::tachyon_native_mods::create_active();
        if native {
            mod_create::register_slicer_filter(filter);
        }
        OWNERS.with_borrow_mut(|owners| {
            let Some(owner) = owners.get_mut(dimension) else {
                return false;
            };
            let mut changed = false;
            for (&pos, part) in &owner.index.parts {
                if *part != Part::Slicer {
                    continue;
                }
                let [x, y, z] = pos;
                let rpm = if native {
                    let (rpm, broken) = mod_create::report_slicer(dimension, pos);
                    let rpm = if broken { 0.0 } else { rpm };
                    changed |= owner.shown.speeds.insert(pos, [rpm; 2]) != Some([rpm; 2]);
                    rpm
                } else {
                    owner.shown.speeds.get(&pos).map_or(0.0, |speed| speed[0])
                };
                let Some(head) = owner.slicers.get_mut(&pos) else {
                    continue;
                };
                let settings = *owner.slicer_rules.get_or_insert_with(Settings::load);
                if native {
                    self.slicer_filter(head, rpm, settings);
                }
                if rpm == 0.0 {
                    continue;
                }
                let target = [x, y - 2, z];
                let gap = [x, y - 1, z];
                let returning = head.ticks.is_some() && !head.holding();
                let mut belt = None;
                let mut slots = if returning {
                    std::array::from_fn(|_| None)
                } else {
                    if !head.holding()
                        && !self.collision_empty(gap)
                        && !matches!(
                            self.native_block(gap).as_str(),
                            "create:andesite_funnel" | "create:brass_funnel"
                        )
                    {
                        continue;
                    }
                    let depot = if native && self.native_block(target) == "create:belt" {
                        belt = mod_create::slicer_held_input(self, target);
                        belt.as_ref().map(|id| {
                            let mut slots = std::array::from_fn(|_| None);
                            slots[0] = Some(Product {
                                id: id.clone(),
                                count: 1,
                            });
                            slots
                        })
                    } else if native && self.native_block(target) == "create:depot" {
                        self.slicer_native_input(target)
                    } else if !native && owner.index.parts.get(&target) == Some(&Part::Depot) {
                        owner.mills.get(&target).and_then(mill_slots)
                    } else {
                        owner.mills_changed |= head.ticks.take().is_some();
                        continue;
                    };
                    let Some(slots) = depot else {
                        continue;
                    };
                    slots
                };
                let before = head.ticks;
                let result = self.slicer_cut(
                    head,
                    &mut slots,
                    rpm,
                    settings,
                    belt.as_deref().map(|id| (target, id)),
                );
                owner.mills_changed |= before != head.ticks;
                if result != SlicerTick::Cut || belt.is_some() {
                    continue;
                }
                if native {
                    let key = (x, y - 2, z);
                    if let Some(BlockEntity::Mod(entity)) = self.world.block_entities.get_mut(&key)
                    {
                        entity.items = slots
                            .into_iter()
                            .map(|s| s.map(|p| ItemStack::new(&p.id, p.count)))
                            .collect();
                        if entity.items[0].is_none() {
                            entity.nbt.remove(&"HeldItem".into());
                        }
                        self.mark_block_entity_updated(key);
                    }
                } else if let Some(mill) = owner.mills.get_mut(&target) {
                    write_mill(mill, slots);
                    owner.sequenced_progress.remove(&target);
                }
            }
            changed
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slicer_stroke_distinguishes_idle_spin_contact_and_return() {
        let pose = |stroke| pose(stroke, 10.0, 10.0);
        assert_eq!(pose(None), (0.4, 30.0f32.to_radians()));
        assert_eq!(pose(Some([1, 120])), pose(None));
        assert_eq!(pose(Some([3, 0])), (0.4, 120.0f32.to_radians()));
        assert_eq!(pose(Some([3, 120])), (0.8, 60.0f32.to_radians()));
        assert_eq!(pose(Some([3, 240])).0, 0.4);
    }

    #[test]
    fn slicer_mill_rejects_a_ninth_output_and_preserves_the_centre() {
        let held = |item: &str| Held {
            item: item.to_owned(),
            count: 2,
        };
        let mut mill = Mill {
            input: Some(held("test:crop")),
            outputs: vec![held("test:stem"); 9],
            ..Default::default()
        };
        assert!(mill_slots(&mill).is_none());
        assert_eq!(mill.outputs.len(), 9);
        mill.outputs.pop();
        let slots = mill_slots(&mill).unwrap();
        let mut copy = Mill::default();
        write_mill(&mut copy, slots);
        assert_eq!(mill, copy);
    }

    #[test]
    fn slicer_native_depot_refuses_component_loss_and_wrong_sizes() {
        let mut items = vec![None; 9];
        items[0] = Some(ItemStack::new("minecraft:carrot", 3));
        items[8] = Some(ItemStack::new("minecraft:stick", 1));
        let projected = native_slots(&items).unwrap();
        assert_eq!(projected[0].as_ref().unwrap().count, 3);
        assert_eq!(projected[8].as_ref().unwrap().id, "minecraft:stick");
        assert!(native_slots(&items[..8]).is_none());
        let mut tool = ItemStack::new("minecraft:stone_axe", 1);
        tool.damage = 1;
        items[8] = Some(tool);
        assert!(native_slots(&items).is_none());
        items[8] = None;
        let _ = items[0].as_mut().unwrap().data_mut();
        assert!(native_slots(&items).is_none());
    }

    #[test]
    fn slicer_saves_worn_tool_and_stroke_with_depot_then_drops_only_once() {
        let temp = tempfile::tempdir().unwrap();
        let dim = "minecraft:overworld";
        let mut tool = ItemStack::new("minecraft:iron_axe", 1);
        tool.damage = 23;
        let mut owner = Owner::default();
        let pos = [17, 64, 3];
        let depot = [17, 62, 3];
        owner.slicers.insert(
            pos,
            Head {
                tool: Some(tool.clone()),
                ticks: Some(151),
                ..Default::default()
            },
        );
        owner.mills.entry(depot).or_default().input = Some(Held {
            item: "minecraft:carrot".into(),
            count: 3,
        });
        owner.save(temp.path(), dim);
        let mut loaded = Owner::default();
        loaded.load(temp.path(), dim);
        assert_eq!(loaded.mills, owner.mills);
        assert_eq!(loaded.slicers[&pos].ticks, Some(151));
        assert!(!loaded.slicers[&pos].holding());
        let mut drops = Vec::new();
        assert!(!loaded.remove_slicers(&[], &mut drops));
        loaded.index.known.insert((1, 0));
        loaded.index.parts.insert(pos, Part::Slicer);
        assert!(!loaded.remove_slicers(&[], &mut drops));
        loaded.index.parts.insert(pos, Part::Mixer);
        assert!(loaded.remove_slicers(&[], &mut drops));
        assert!(!loaded.remove_slicers(&[pos], &mut drops));
        assert_eq!(drops.len(), 1);
        assert_eq!(drops[0].0, pos);
        assert_eq!(drops[0].1.item, tool.item);
        assert_eq!(drops[0].1.damage, 23);
    }
}
