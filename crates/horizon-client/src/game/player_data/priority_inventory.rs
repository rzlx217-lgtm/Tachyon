//! Server-owned inventory windows for local and LAN players. A native window
//! is a view only. Re-read the player's record for each click and publish the
//! inventory, cursor and validated storage together, never the client's slots.
use super::{
    Game,
    backpack_player::{self, PlayerBackpack},
    curios_equipment::{self, PlayerCurios},
    lan_crafting, native_menus,
};
use horizon_client::{
    items::{ItemStack, Items},
    lan::{guest::Guest, menu::Slots},
    menu::{Kind, Menu},
};
use horizon_core::nbt::Tag;
use tachyon_mod_support::{backpacked::Rules, curios::Slot};

#[derive(Clone)]
enum Layout {
    Backpack { rules: Rules, held: Option<usize> },
    Curios,
}

pub(super) struct Window {
    pub(super) id: i32,
    layout: Layout,
}

fn backpack_rules(path: &std::path::Path) -> Option<Rules> {
    use std::io::Read;
    match std::fs::File::open(path) {
        Ok(file) => {
            let mut text = String::new();
            if file.take(65537).read_to_string(&mut text).ok()? > 65536 {
                return None;
            }
            Rules::from_toml(&text).ok()
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Rules::new(9, 5, 9, Default::default()).ok()
        }
        Err(_) => None,
    }
}

// A Curios window has one cell per active definition. Never truncate a
// multi-cell definition or replace another player's unrecognised data.
fn five_slots(slots: &[Slot]) -> bool {
    slots.len() == 5 && slots.iter().all(|slot| slot.size == 1)
}

impl Layout {
    fn key(&self) -> &'static str {
        match self {
            Self::Backpack { .. } => backpack_player::PLAYER_DATA_KEY,
            Self::Curios => curios_equipment::PLAYER_DATA_KEY,
        }
    }
    fn read(
        &self,
        g: &Guest,
        slots: &[Slot],
        items: &Items,
    ) -> Option<(Kind, Vec<Option<ItemStack>>)> {
        if g.saved
            .as_ref()
            .is_some_and(|tag| !matches!(tag, Tag::Compound(_)))
        {
            return None;
        }
        let saved = g.saved.as_ref().and_then(|tag| tag.get(self.key()));
        match self {
            Self::Backpack { rules, held } => {
                let stack = match held {
                    Some(index) if *index == g.selected => g.inventory.get(*index)?.as_ref()?,
                    None => g.offhand.as_ref()?,
                    _ => return None,
                };
                if stack.item.as_ref() != "backpacked:backpack" {
                    return None;
                }
                let bag = PlayerBackpack::from_nbt(saved, rules.clone(), items).ok()?;
                let size = bag.capacity();
                if !(1..=45).contains(&size) {
                    return None;
                }
                Some((
                    Kind::Chest(size.div_ceil(9)),
                    (0..size).map(|i| bag.get(i).cloned()).collect(),
                ))
            }
            Self::Curios if five_slots(slots) => {
                let equipped = PlayerCurios::from_nbt(saved, slots).ok()?;
                Some((
                    Kind::Hopper,
                    slots
                        .iter()
                        .map(|s| equipped.get(&s.id, 0).cloned())
                        .collect(),
                ))
            }
            _ => None,
        }
    }

    fn encode(
        &self,
        cells: &[Option<ItemStack>],
        slots: &[Slot],
        items: &Items,
    ) -> Option<Option<Tag>> {
        match self {
            Self::Backpack { rules, .. } => {
                let mut bag = PlayerBackpack::new(rules.clone());
                let initial = bag.capacity();
                if !(initial..=45).contains(&cells.len()) {
                    return None;
                }
                while bag.capacity() < cells.len() {
                    if !bag.unlock_slot() {
                        return None;
                    }
                }
                for (i, stack) in cells.iter().enumerate() {
                    bag.set_slot(i, stack.clone(), items).ok()?;
                }
                Some(
                    (cells.len() != initial || cells.iter().any(Option::is_some))
                        .then(|| bag.to_nbt()),
                )
            }
            Self::Curios if five_slots(slots) && cells.len() == slots.len() => {
                let mut equipment = PlayerCurios::default();
                for (slot, stack) in slots.iter().zip(cells) {
                    if let Some(stack) = stack {
                        if stack.count != 1 {
                            return None;
                        }
                        equipment.equip(slots, &slot.id, 0, stack.clone()).ok()?;
                    }
                }
                Some(
                    cells
                        .iter()
                        .any(Option::is_some)
                        .then(|| equipment.to_nbt()),
                )
            }
            _ => None,
        }
    }
}

impl Game<'_> {
    pub(super) fn try_priority_inventory(&mut self, conn: u32, offhand: bool) -> bool {
        let Some(g) = self.lan.as_ref().and_then(|h| h.hub.guest(conn)) else {
            return false;
        };
        let stack = if offhand {
            g.offhand.as_ref()
        } else {
            g.inventory.get(g.selected).and_then(Option::as_ref)
        };
        let Some(stack) = stack else { return false };
        let layout = if g.sneaking
            && five_slots(self.curios_slots())
            && (stack.item.as_ref() == "minecraft:book"
                || self
                    .curios_slots()
                    .iter()
                    .any(|slot| slot.items.contains(stack.item.as_ref())))
            && self
                .mods
                .selected
                .iter()
                .any(|p| p.package.manifest.id == "curios")
        {
            Layout::Curios
        } else if stack.item.as_ref() == "backpacked:backpack"
            && self.mods.selected.iter().any(|p| {
                p.package.manifest.id == "backpacked" && p.package.manifest.version == "3.0.5"
            })
        {
            let Some(rules) =
                backpack_rules(&Self::game_dir().join("config/backpacked.backpack.toml"))
            else {
                return false;
            };
            Layout::Backpack {
                rules,
                held: (!offhand).then_some(g.selected),
            }
        } else {
            return false;
        };
        self.open_priority_inventory(conn, layout)
    }

    fn open_priority_inventory(&mut self, conn: u32, layout: Layout) -> bool {
        let Some(g) = self.lan.as_ref().and_then(|h| h.hub.guest(conn)) else {
            return false;
        };
        if g.spectator() || g.dead {
            return false;
        }
        let Some((kind, _)) = layout.read(g, self.curios_slots(), self.items()) else {
            return false;
        };
        let (menu, title) = match kind {
            Kind::Chest(rows) => (
                format!("minecraft:generic_9x{rows}"),
                "item.backpacked.backpack",
            ),
            Kind::Hopper => ("minecraft:hopper".into(), "curios.gui.title"),
            _ => return false,
        };
        if !self.guest_may_open(conn, &menu, None) {
            return true;
        }
        self.guest_close_all(conn);
        let Some(g) = self.lan.as_ref().and_then(|h| h.hub.guest(conn)) else {
            return false;
        };
        let Some((actual, mut cells)) = layout.read(g, self.curios_slots(), self.items()) else {
            return false;
        };
        if actual != kind {
            return false;
        }
        if let Kind::Chest(rows) = kind {
            cells.resize(rows * 9, None);
        }
        let Some(host) = self.lan.as_mut() else {
            return false;
        };
        let Some(id) = host.hub.open_menu_window(
            conn,
            &menu,
            horizon_protocol::text::translatable(title, &[]),
            None,
            Slots::Native,
            cells,
            None,
        ) else {
            return false;
        };
        host.menus.entry(conn).or_default().priority = Some(Window { id, layout });
        self.player_menu_opening(conn);
        true
    }

    pub(super) fn close_priority_inventory(&mut self, uuid: u128, window: i32) {
        if let Some(conn) = self.native_conn(uuid)
            && let Some(menus) = self.lan.as_mut().and_then(|host| host.menus.get_mut(&conn))
        {
            menus.priority.take_if(|w| w.id == window);
        }
    }

    pub(super) fn priority_inventory_click(
        &mut self,
        uuid: u128,
        window: i32,
        slot: i32,
        button: i32,
        mode: i32,
    ) -> bool {
        let Some(conn) = self.native_conn(uuid) else {
            return false;
        };
        let Some(host) = self.lan.as_ref() else {
            return false;
        };
        let Some(view) = host
            .menus
            .get(&conn)
            .and_then(|m| m.priority.as_ref())
            .filter(|w| w.id == window)
        else {
            return false;
        };
        let Some(g) = host.hub.guest(conn) else {
            return true;
        };
        let Some(open) = g
            .menu
            .as_ref()
            .filter(|m| m.slots == Slots::Native && m.window == window)
        else {
            return true;
        };
        if g.spectator() || g.dead || !matches!(mode, 0 | 1) || !matches!(button, 0 | 1) {
            return true;
        }
        let layout = view.layout.clone();
        let Some((kind, cells)) = layout.read(g, self.curios_slots(), self.items()) else {
            self.guest_close_menus_and_tell(conn);
            return true;
        };
        let mut menu = Menu::new(kind);
        let size = menu.slot_count() - 36;
        let Ok(at) = usize::try_from(slot) else {
            return true;
        };
        if size != open.size || at >= size + 36 || (cells.len()..size).contains(&at) {
            return true;
        }
        let inventory = native_menus::native_menu_inventory_slot(size, slot);
        if let Layout::Backpack {
            held: Some(index), ..
        } = &layout
            && inventory == Some(*index)
        {
            return true;
        }
        lan_crafting::load_player(&mut menu, g);
        for (i, cell) in cells.iter().enumerate() {
            menu.load_slot(i, cell.clone());
        }
        if matches!(layout, Layout::Curios)
            && mode == 1
            && let Some(index) = inventory
        {
            let Some(mut item) = menu.player_item(index).cloned() else {
                return true;
            };
            let Some(dest) = self
                .curios_slots()
                .iter()
                .enumerate()
                .position(|(i, s)| cells[i].is_none() && s.items.contains(item.item.as_ref()))
            else {
                return true;
            };
            if item.count == 0 {
                return true;
            }
            menu.load_slot(
                dest,
                Some(ItemStack {
                    count: 1,
                    ..item.clone()
                }),
            );
            item.count -= 1;
            menu.set_player_item(index, (item.count > 0).then_some(item));
        } else {
            if matches!(layout, Layout::Curios) {
                menu.set_container_limits(vec![Some(1); size]);
            }
            let env = horizon_client::menu::Env {
                player: Some(g.uuid),
                player_entity_id: Some(g.entity_id),
                ..self.menu_env()
            };
            if menu
                .click(&env, slot, button, lan_crafting::input(mode))
                .is_err()
                || !menu.dropped.is_empty()
            {
                return true;
            }
        }
        if (cells.len()..size).any(|s| menu.slot(s).is_some()) {
            return true;
        }
        let next: Vec<_> = (0..cells.len()).map(|i| menu.slot(i).cloned()).collect();
        let Some(encoded) = layout.encode(&next, self.curios_slots(), self.items()) else {
            return true;
        };
        if let Some(host) = self.lan.as_mut() {
            host.hub.update_guest(conn, |g| {
                let Tag::Compound(saved) = g
                    .saved
                    .get_or_insert_with(|| Tag::Compound(Default::default()))
                else {
                    return;
                };
                let key = horizon_core::nbt::JavaString::from(layout.key());
                if let Some(tag) = encoded {
                    saved.insert(key, tag);
                } else {
                    saved.remove(&key);
                }
                lan_crafting::store_player(&mut menu, g);
            });
            host.hub.set_native_menu_items(conn, window, next);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_config_uses_nine_to_forty_five_but_invalid_config_fails_closed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("backpacked.backpack.toml");
        let bag = PlayerBackpack::new(backpack_rules(&file).unwrap());
        assert_eq!((bag.capacity(), bag.max_capacity()), (9, 45));
        std::fs::write(&file, "invalid").unwrap();
        assert!(backpack_rules(&file).is_none());
        std::fs::write(&file, " ".repeat(65537)).unwrap();
        assert!(backpack_rules(&file).is_none());
    }

    #[test]
    #[ignore = "daily"]
    fn server_menus_publish_only_valid_transfers_and_ignore_stale_clicks() {
        crate::game::native_guest_turn_tests::with_guests(|game| {
            game.lan.as_mut().unwrap().hub.update_guest(12, |g| {
                g.inventory[0] = Some(ItemStack::new("backpacked:backpack", 1));
                g.inventory[9] = Some(ItemStack::new("minecraft:stone", 3));
                g.inventory[10] = Some(ItemStack::new("minecraft:dirt", 2));
            });
            let rules = Rules::new(9, 5, 9, ["minecraft:dirt".to_owned()].into()).unwrap();
            assert!(game.open_priority_inventory(
                12,
                Layout::Backpack {
                    rules,
                    held: Some(0)
                }
            ));
            let id = game
                .lan
                .as_ref()
                .unwrap()
                .hub
                .guest(12)
                .unwrap()
                .menu
                .as_ref()
                .unwrap()
                .window;
            assert!(game.priority_inventory_click(12, id, 10, 0, 1));
            assert!(game.priority_inventory_click(12, id, 9, 0, 1));
            let g = game.lan.as_ref().unwrap().hub.guest(12).unwrap();
            assert_eq!(g.inventory[10], Some(ItemStack::new("minecraft:dirt", 2)));
            assert!(g.inventory[9].is_none());
            assert_eq!(g.native_menu[0], Some(ItemStack::new("minecraft:stone", 3)));
            game.curios_slots_override = Some(
                tachyon_mod_support::curios::PLAYER_SLOT_IDS
                    .into_iter()
                    .map(|id| Slot {
                        id: id.into(),
                        size: 1,
                        order: 0,
                        icon: None,
                        render_toggle: true,
                        items: if id == "belt" {
                            ["minecraft:dirt".to_owned()].into()
                        } else {
                            Default::default()
                        },
                    })
                    .collect(),
            );
            assert!(game.open_priority_inventory(12, Layout::Curios));
            assert!(!game.priority_inventory_click(12, id, 0, 0, 1));
            let second = game
                .lan
                .as_ref()
                .unwrap()
                .hub
                .guest(12)
                .unwrap()
                .menu
                .as_ref()
                .unwrap()
                .window;
            assert!(game.priority_inventory_click(12, second, 6, 0, 1));
            let g = game.lan.as_ref().unwrap().hub.guest(12).unwrap();
            assert_eq!(g.native_menu[3], Some(ItemStack::new("minecraft:dirt", 1)));
            assert_eq!(g.inventory[10], Some(ItemStack::new("minecraft:dirt", 1)));
            assert!(
                game.lan
                    .as_ref()
                    .unwrap()
                    .hub
                    .guest(13)
                    .unwrap()
                    .saved
                    .is_none()
            );
        });
    }
}
