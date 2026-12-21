//! The world owns the pot. Windows are views, never a second source of drops.
use super::*;
use crate::game::Screen;
use horizon_client::{
    containers::{BlockEntity, ModBlockEntity, ModBlockEntityFields},
    lan::{data::component_nbt, menu::Slots},
    text::Text,
};
use horizon_protocol::packets::play::{self, Clientbound as C};
use mod_farmers_delight::{Pot, pot::MENU};

fn items(pot: &Pot) -> Vec<Option<ItemStack>> {
    pot.slots()
        .into_iter()
        .map(|slot| slot.map(|Stack(id, n)| ItemStack::new(&id, n)))
        .collect()
}

impl Game<'_> {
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
    ) -> Option<f32> {
        if after.len() != 9
            || after
                .iter()
                .flatten()
                .any(|s| s.extra.is_some() || s.damage != 0)
        {
            return None;
        }
        let slots = std::array::from_fn(|i| {
            after[i]
                .as_ref()
                .map(|s| Stack(s.item.to_string(), s.count))
        });
        pot.apply(&pot.slots(), slots)
    }

    pub(in crate::game) fn fd_store_pot(&mut self, pos: Pos, pot: Pot, xp: f32) {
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
        if xp > 0.0 {
            let amount = xp.floor() as u32 + u32::from(self.world.random.next_float() < xp.fract());
            if amount > 0 {
                self.spawn_orbs(pos.map(|v| f64::from(v) + 0.5), amount);
            }
        }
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
        let Some(xp) = Self::fd_apply_click(&mut pot, after) else {
            return false;
        };
        if before != after {
            self.fd_store_pot(pos, pot, xp);
        }
        true
    }

    fn fd_pot_data(&self, [x, y, z]: Pos, pot: &Pot) -> [i16; 2] {
        let below = [x, y - 1, z];
        let source = if matches!(self.fd_block(below), "minecraft:hopper" | "create:chute") {
            [x, y - 2, z]
        } else {
            below
        };
        [i16::from(self.fd_heat(source)), pot.arrow() as i16]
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
            component_nbt(&Text::literal("Cooking Pot").component()),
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
            for (k, v) in self.fd_pot_data(pos, &pot).into_iter().enumerate() {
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
                Some((g.conn, m.window, pos, g.within_block_range(pos, 4.0)))
            })
            .collect();
        for (conn, window, pos, near) in windows {
            let Some(pot) = self.fd_read_pot(pos).filter(|_| near) else {
                self.guest_close_menus_and_tell(conn);
                continue;
            };
            let data = self.fd_pot_data(pos, &pot);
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
                        m.sent_data.resize(2, None);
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
