//! The world owns the pot. Windows are views, never a second source of drops.
use super::*;
use crate::game::Screen;
use horizon_client::{
    containers::{BlockEntity, ModBlockEntity, ModBlockEntityFields},
    crafting::delight::pot_custom_name,
    lan::{data::component_nbt, menu::Slots},
    text::Text,
};
use horizon_protocol::packets::play::{self, Clientbound as C};
use mod_farmers_delight::{
    Pot, known_meals,
    pot::{MENU, PotRewards},
};

fn items(pot: &Pot) -> Vec<Option<ItemStack>> {
    pot.slots()
        .into_iter()
        .enumerate()
        .map(|(i, slot)| slot.map(|Stack(id, n)| restore(&id, n, pot.components(i))))
        .collect()
}

// Recipe book transfers use simple stacks, like fillCraftSlotsStackedContents.
// Manual transfers and automation retain the full component patch.
fn fill(pot: &mut Pot, index: usize, inventory: &mut [Option<ItemStack>]) -> bool {
    let available: Vec<_> = inventory
        .iter()
        .take(36)
        .map(|s| {
            let s = s.as_ref().filter(|s| s.extra.is_none() && s.damage == 0)?;
            Some(Stack(s.item.to_string(), s.count))
        })
        .collect();
    let Some(used) = pot.fill_recipe(index, &available) else {
        return false;
    };
    for i in used {
        let cell = &mut inventory[i];
        let stack = cell
            .as_mut()
            .expect("recipe selected a present inventory unit");
        stack.count -= 1;
        if stack.count == 0 {
            *cell = None;
        }
    }
    true
}

impl Game<'_> {
    pub(in crate::game) fn fd_select_recipe(&mut self, index: usize) {
        if self.remote_button_click(index as i32) {
            return;
        }
        if index < mod_farmers_delight::cooking_recipes().len()
            && known_meals(&self.level.recipe_book.recipes, self.creative) & (1 << index) != 0
            && let Some(pos) = self.fd_local_pot
            && let Some(mut pot) = self.fd_read_pot(pos)
            && fill(&mut pot, index, &mut self.inventory)
        {
            self.fd_store_pot(pos, pot);
            self.fd_sync_pots();
        }
    }

    pub(in crate::game) fn fd_guest_recipe(&mut self, conn: u32, window: i32, id: i32) -> bool {
        let Some(g) = self.lan.as_ref().and_then(|host| host.hub.guest(conn)) else {
            return false;
        };
        let Some(m) = g
            .menu
            .as_ref()
            .filter(|m| m.window == window && m.slots == Slots::Native && &*m.registry_id == MENU)
        else {
            return false;
        };
        let Some((x, y, z)) = m.pos else {
            return true;
        };
        let pos = [x, y, z];
        if g.spectator()
            || !g.within_block_range(pos, 4.)
            || id as usize >= mod_farmers_delight::cooking_recipes().len()
            || known_meals(&g.recipe_book.recipes, g.creative()) & (1 << id) == 0
        {
            return true;
        }
        let Some(mut pot) = self.fd_read_pot(pos) else {
            return true;
        };
        if g.native_menu != items(&pot) {
            self.fd_sync_pots();
            return true;
        }
        let mut inventory = g.inventory.clone();
        if fill(&mut pot, id as usize, &mut inventory) {
            self.fd_store_pot(pos, pot);
            if let Some(host) = self.lan.as_mut() {
                let _ = host.hub.update_guest(conn, |g| g.inventory = inventory);
            }
            self.fd_sync_pots();
        }
        true
    }

    pub(in crate::game) fn fd_read_pot(&self, pos: Pos) -> Option<Pot> {
        if self.fd_block(pos) != MENU {
            return None;
        }
        let dim = self.dim.id();
        OWNERS.with_borrow_mut(|owners| {
            let owner = owners.entry(dim).or_default();
            owner.load(&self.save.root, dim);
            match owner.kitchens.get(&pos) {
                None => Some(Pot::default()),
                Some(Station::Pot(pot)) => Some(pot.clone()),
                _ => None,
            }
        })
    }

    pub(in crate::game) fn fd_pot_items(pot: &Pot) -> Vec<Option<ItemStack>> {
        items(pot)
    }

    pub(in crate::game) fn fd_apply_click(
        pot: &mut Pot,
        after: &[Option<ItemStack>],
    ) -> Option<PotRewards> {
        if after.len() != 9 {
            return None;
        }
        let slots = std::array::from_fn(|i| {
            after[i]
                .as_ref()
                .map(|s| Stack(s.item.to_string(), s.count))
        });
        let data = after
            .iter()
            .enumerate()
            .filter_map(|(i, slot)| Some((i, snapshot(slot.as_ref()?)?)))
            .collect();
        pot.apply_inventory(&pot.slots(), slots, data)
    }

    pub(in crate::game) fn fd_store_pot(&mut self, pos: Pos, pot: Pot) {
        let dim = self.dim.id();
        OWNERS.with_borrow_mut(|owners| {
            let owner = owners.entry(dim).or_default();
            let station = Station::Pot(pot);
            if station.empty() {
                owner.kitchens.remove(&pos);
            } else {
                owner.kitchens.insert(pos, station);
            }
            owner.save(&self.save.root, dim);
        });
        self.container_changed(pos.into());
    }

    fn fd_pot_orbs(&mut self, at: [f64; 3], rewards: &PotRewards) {
        for amount in rewards.orbs(|| horizon_client::random_source::entity().next_double()) {
            self.spawn_orbs(at, amount);
        }
    }

    pub(in crate::game) fn fd_claim_pot(&mut self, rewards: PotRewards) {
        if self.lan_acting_fake {
            return;
        }
        if let Some(player) = self.player.as_ref() {
            let pos = player.position;
            self.fd_pot_orbs([pos.x, pos.y, pos.z], &rewards);
        }
        // Native cooking recipes use the same per-player set as ingredient
        // discovery. They are absent from the vanilla recipe index.
        self.level.recipe_book.recipes.extend(rewards.recipes);
    }

    pub(super) fn fd_spill_pot(&mut self, pos: Pos, mut pot: Pot) {
        if !self
            .ui
            .rules
            .bool_at(horizon_client::gamerules::vanilla::BLOCK_DROPS)
        {
            return;
        }
        let mut loose = items(&pot);
        // Slot 6 travels on the harvested pot, never as an extra loose item.
        loose[6] = None;
        for stack in loose.into_iter().flatten() {
            self.drop_item_stack_containers(pos, stack);
        }
        self.fd_pot_orbs(pos.map(|v| f64::from(v) + 0.5), &pot.take_rewards());
    }

    pub(in crate::game) fn fd_remove_pot(&mut self, pos: Pos, pot: Pot) {
        self.fd_store_pot(pos, Pot::default());
        self.fd_spill_pot(pos, pot);
    }

    pub(in crate::game) fn fd_commit_pot(
        &mut self,
        pos: Pos,
        before: &[Option<ItemStack>],
        after: &[Option<ItemStack>],
    ) -> bool {
        let Some(mut pot) = self.fd_read_pot(pos) else {
            return false;
        };
        if items(&pot) != before {
            return false;
        }
        let Some(rewards) = Self::fd_apply_click(&mut pot, after) else {
            return false;
        };
        if before != after {
            self.fd_store_pot(pos, pot);
            if before[8] != after[8] {
                self.fd_claim_pot(rewards);
            }
        }
        true
    }

    fn fd_pot_data(&self, pos: Pos, pot: &Pot, known: u32) -> [i16; 4] {
        [
            i16::from(self.fd_heated(pos)),
            pot.arrow() as i16,
            known as i16,
            (known >> 16) as i16,
        ]
    }

    pub(super) fn fd_open_local_pot(&mut self, pos: Pos) {
        let Some(pot) = self.fd_read_pot(pos) else {
            return;
        };
        let key = (i32::MIN, 0, 0);
        let entity = ModBlockEntity::new(
            String::new(),
            ModBlockEntityFields {
                items: items(&pot),
                ..Default::default()
            },
        );
        self.world
            .block_entities
            .insert(key, BlockEntity::Mod(Box::new(entity)));
        match pot_custom_name(&pot) {
            Some(name) => self.world.block_names.insert(key, name),
            None => self.world.block_names.remove(&key),
        };
        self.fd_local_pot = Some(pos);
        self.container = Some(key);
        self.open_native_screen(key, Some(pos.into()), 0, MENU, None);
        self.set_screen(Screen::Inventory);
        self.capture(false);
        self.right = false;
        self.fd_sync_pots();
    }

    pub(in crate::game) fn fd_open_guest_pot(&mut self, conn: u32, pos: Pos) {
        let Some(pot) = self.fd_read_pot(pos) else {
            return;
        };
        if !self.guest_may_open(conn, MENU, Some(pos)) {
            return;
        }
        self.guest_close_all(conn);
        let Some(host) = self.lan.as_mut() else {
            return;
        };
        let window = host.hub.open_menu_window(
            conn,
            MENU,
            pot_custom_name(&pot).unwrap_or_else(|| {
                component_nbt(
                    &Text::translate("container.farmersdelight.cooking_pot", &[]).component(),
                )
            }),
            Some(pos.into()),
            Slots::Native,
            items(&pot),
            Some(Vec::new()),
        );
        if window.is_some() {
            self.player_menu_opening(conn);
            self.fd_sync_pots();
        }
    }

    pub(in crate::game) fn fd_sync_pots(&mut self) {
        if let Some(pos) = self.fd_local_pot
            && let Some(pot) = self.fd_read_pot(pos)
        {
            if let Some(BlockEntity::Mod(view)) =
                self.world.block_entities.get_mut(&(i32::MIN, 0, 0))
            {
                view.items = items(&pot);
            }
            let known = known_meals(&self.level.recipe_book.recipes, self.creative);
            for (k, v) in self.fd_pot_data(pos, &pot, known).into_iter().enumerate() {
                self.native_screen_data(0, k as i16, v);
            }
        }
        let Some(host) = self.lan.as_ref() else {
            return;
        };
        let windows: Vec<_> = host
            .hub
            .guests
            .iter()
            .filter_map(|g| {
                let m = g.menu.as_ref()?;
                if m.slots != Slots::Native || &*m.registry_id != MENU {
                    return None;
                }
                let (x, y, z) = m.pos?;
                let pos = [x, y, z];
                let known = known_meals(&g.recipe_book.recipes, g.creative());
                Some((g.conn, m.window, pos, g.within_block_range(pos, 4.0), known))
            })
            .collect();
        for (conn, window, pos, near, known) in windows {
            let Some(pot) = self.fd_read_pot(pos).filter(|_| near) else {
                self.guest_close_menus_and_tell(conn);
                continue;
            };
            let data = self.fd_pot_data(pos, &pot, known);
            let slots = items(&pot);
            let Some(host) = self.lan.as_mut() else {
                break;
            };
            let Some(i) = host.hub.guests.iter().position(|g| g.conn == conn) else {
                continue;
            };
            if host.hub.guests[i].native_menu != slots {
                host.hub.set_native_menu_items(conn, window, slots);
            }
            for (k, value) in data.into_iter().enumerate() {
                let Some(m) = host.hub.guests[i].menu.as_ref() else {
                    break;
                };
                if m.sent_data.get(k) == Some(&Some(value)) {
                    continue;
                }
                host.hub.guests.update(i, |g| {
                    if let Some(m) = &mut g.menu {
                        m.sent_data.resize(data.len(), None);
                        m.sent_data[k] = Some(value);
                    }
                });
                host.hub.send_to(
                    conn,
                    &C::ContainerSetData(play::ContainerSetData {
                        container: window,
                        id: k as i16,
                        value,
                    }),
                );
            }
        }
    }
}
