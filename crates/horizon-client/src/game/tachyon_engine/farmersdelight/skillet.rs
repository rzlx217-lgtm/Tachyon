//! Placed cookware and its one-slot inventory have independent lifetimes.
use super::{Game, ItemStack, OWNERS, Pos, Stack, Station};
use horizon_client::{
    crafting::delight::skillet::{ITEM, restore, snapshot},
    text::Text,
};
use mod_farmers_delight::Skillet;

pub(super) fn extract(pan: &mut Skillet) -> Option<ItemStack> {
    let (Stack(id, count), data) = pan.take()?;
    Some(restore(&id, count, data.as_deref()))
}

fn tool(pan: &Skillet) -> ItemStack {
    restore(ITEM, 1, pan.tool.as_deref())
}

impl Game<'_> {
    fn fd_read_skillet(&self, pos: Pos) -> Option<Skillet> {
        let dim = self.dim.id();
        OWNERS.with_borrow_mut(|owners| {
            let owner = owners.entry(dim).or_default();
            owner.load(&self.save.root, dim);
            match owner.kitchens.get(&pos) {
                None => Some(Skillet::default()),
                Some(Station::Skillet(pan)) => Some(pan.clone()),
                _ => None,
            }
        })
    }

    fn fd_store_skillet(&self, pos: Pos, pan: Skillet) {
        let dim = self.dim.id();
        OWNERS.with_borrow_mut(|owners| {
            let owner = owners.entry(dim).or_default();
            owner.load(&self.save.root, dim);
            let station = Station::Skillet(pan);
            if station.empty() {
                owner.kitchens.remove(&pos);
            } else {
                owner.kitchens.insert(pos, station);
            }
            owner.save(&self.save.root, dim);
        });
    }

    pub(in crate::game) fn fd_place_skillet(&self, pos: Pos, stack: &ItemStack) {
        let mut pan = Skillet::default();
        pan.tool = snapshot(stack);
        self.fd_store_skillet(pos, pan);
    }

    pub(in crate::game) fn fd_pick_skillet(&self, pos: Pos) -> Option<ItemStack> {
        self.fd_read_skillet(pos).as_ref().map(tool)
    }

    /// Only called after the world's removal succeeds. The ingredient is a
    /// separate drop even when the tool itself cannot be harvested.
    pub(in crate::game) fn fd_remove_skillet(&mut self, pos: Pos) -> Option<ItemStack> {
        let mut pan = self.fd_read_skillet(pos)?;
        self.fd_store_skillet(pos, Skillet::default());
        if let Some(input) = extract(&mut pan) {
            self.drop_item_stack_containers(pos, input);
        }
        Some(tool(&pan))
    }

    pub(super) fn fd_use_skillet(&mut self, pos: Pos, held: Option<ItemStack>) -> bool {
        let Some(mut pan) = self.fd_read_skillet(pos) else {
            return false;
        };
        let Some(raw) = held else {
            if let Some(input) = extract(&mut pan) {
                self.fd_store_skillet(pos, pan);
                if !self.creative {
                    *self.held_mut() = Some(input);
                }
            }
            return true;
        };
        let Some(recipe) = self
            .recipes()
            .cook(&self.loop_context, "minecraft:campfire_cooking", &raw)
            .filter(|_| !pan.occupied())
        else {
            self.send_overlay_message(Text::translate(
                "block.farmersdelight.skillet.invalid_item",
                &[],
            ));
            return false;
        };
        if self.fd_property(pos, "waterlogged") == Some("true") {
            self.send_overlay_message(Text::translate(
                "block.farmersdelight.skillet.underwater",
                &[],
            ));
            return false;
        }
        let count = raw.count.min(self.stack_max_size(&raw)).min(64);
        let level = tool(&pan).enchantment_level("minecraft:fire_aspect");
        if !pan.insert(
            Stack(raw.item.to_string(), count),
            snapshot(&raw),
            Stack(recipe.result.item.to_string(), recipe.result.count),
            recipe.time,
            level,
        ) {
            return false;
        }
        self.fd_store_skillet(pos, pan);
        self.tachyon_spend_held(count);
        if self.fd_heated(pos) {
            self.fd_sound(pos, "farmersdelight:block.skillet.add_food");
        }
        self.fd_sound(pos, "minecraft:block.lantern.place");
        true
    }
}
