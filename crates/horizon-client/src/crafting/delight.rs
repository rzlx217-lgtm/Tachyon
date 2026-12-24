//! Dynamic recipes loaded only when a data pack supplies the corresponding
//! serializer. Farmer's Delight stores carried pot contents in its own item
//! components, which remain opaque but survive saves and LAN sync.
pub mod skillet;

use super::ItemStack;
use horizon_core::nbt::Tag;
use horizon_items::item_nbt::{item_from_nbt, item_to_nbt};
use mod_farmers_delight::{
    Pot, Stack,
    pot::{CONTAINER_COMPONENT, MEAL_COMPONENT, MENU},
};

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Dough,
    Serve,
}

pub fn read_pot(stack: &ItemStack) -> Option<Pot> {
    if &*stack.item != MENU || stack.count != 1 {
        return None;
    }
    let data = stack.data()?;
    // 1.3.4's CookingPotItem uses ItemStackWrapper components. Keep the
    // vanilla container form as a compatibility fallback for older Tachyon
    // saves produced before the mod component was imported.
    let meal = match data.other(MEAL_COMPONENT) {
        Some(tag) => plain_stack(tag)?,
        None => {
            let [(6, meal)] = data.container.as_slice() else {
                return None;
            };
            if meal.damage != 0 || meal.extra.is_some() {
                return None;
            }
            meal.clone()
        }
    };
    let container = match data.other(CONTAINER_COMPONENT) {
        Some(tag) => Some(plain_stack(tag)?),
        None => None,
    };
    Pot::from_meal_with_container(
        Stack(meal.item.to_string(), meal.count),
        container.map(|s| Stack(s.item.to_string(), s.count)),
    )
}

/// Inventory item bar for a filled Cooking Pot, as in CookingPotItem.
pub fn pot_item_bar(stack: &ItemStack) -> Option<(i32, u32)> {
    let pot = read_pot(stack)?;
    let portions = pot.carried_meal()?.1 as i32;
    Some((1 + 12 * portions / 64, 0xff6666ff))
}

fn plain_stack(tag: &Tag) -> Option<ItemStack> {
    // Generic item loading defaults out-of-range counts to one. A malformed
    // wrapper must never turn an empty meal into a craftable portion.
    if let Some(count) = tag.get("count").or_else(|| tag.get("Count"))
        && !(1..=64).contains(&crate::save::number(Some(count))?)
    {
        return None;
    }
    let stack = item_from_nbt(tag)?;
    (stack.damage == 0 && stack.extra.is_none()).then_some(stack)
}

fn component_stack(stack: &Stack) -> Tag {
    item_to_nbt(&ItemStack::new(&stack.0, stack.1))
}

pub fn write_pot(stack: &mut ItemStack, meal: Option<&Stack>, container: Option<&Stack>) {
    let data = stack.data_mut();
    // The vanilla container component is a compatibility form only. The JAR
    // writes MEAL and CONTAINER as Farmer's Delight data components.
    data.container.clear();
    data.set_other(MEAL_COMPONENT, meal.map(component_stack));
    data.set_other(
        CONTAINER_COMPONENT,
        meal.and(container).map(component_stack),
    );
    data.set_other("minecraft:container", None);
    stack.tidy();
}

/// Copies the pot block entity's collected name, meal and serving container
/// when it is harvested or picked, including Pick Block without Ctrl.
pub fn write_picked_pot(stack: &mut ItemStack, pot: &Pot) {
    let container = pot.carried_container();
    write_pot(stack, pot.carried_meal(), container.as_ref());
    stack.data_mut().custom_name = pot_custom_name(pot);
    stack.tidy();
}

/// The station save keeps the name component as SNBT alongside the pot slots.
pub fn pot_custom_name(pot: &Pot) -> Option<Tag> {
    crate::command::snbt::parse_fully(pot.custom_name.as_deref()?).ok()
}

pub fn placed_pot(stack: &ItemStack) -> Pot {
    let mut pot = read_pot(stack).unwrap_or_default();
    pot.custom_name = stack
        .data()
        .and_then(|data| data.custom_name.as_ref())
        .map(crate::snbt::to_snbt);
    pot
}

impl Kind {
    pub(super) fn read(serializer: &str) -> Option<Self> {
        match serializer {
            "farmersdelight:dough" => Some(Self::Dough),
            "farmersdelight:food_serving" => Some(Self::Serve),
            _ => None,
        }
    }

    fn portion(stacks: &[&ItemStack]) -> Option<(ItemStack, Pot)> {
        let [a, b] = stacks else { return None };
        let (pot, container) = if &*a.item == MENU { (a, b) } else { (b, a) };
        let mut state = read_pot(pot)?;
        let meal = state.serve_held(&container.item)?;
        Some((ItemStack::new(&meal.0, 1), state))
    }

    pub(super) fn assemble(self, stacks: &[&ItemStack]) -> Option<ItemStack> {
        match self {
            Self::Dough => {
                let mut wheat = false;
                let mut water = false;
                for s in stacks {
                    match &*s.item {
                        "minecraft:wheat" if !wheat => wheat = true,
                        "minecraft:water_bucket" => water = true,
                        _ => return None,
                    }
                }
                (wheat && water).then(|| ItemStack::new("farmersdelight:wheat_dough", 1))
            }
            Self::Serve => Self::portion(stacks).map(|(s, _)| s),
        }
    }

    pub(super) fn remainders(
        self,
        grid: &[Option<ItemStack>],
        size: usize,
    ) -> Vec<Option<ItemStack>> {
        let mut out = vec![None; size * size];
        let stacks: Vec<_> = grid.iter().flatten().collect();
        if self.assemble(&stacks).is_none() {
            return out;
        }
        for (slot, cell) in out.iter_mut().zip(grid) {
            let Some(stack) = cell else { continue };
            match (self, &*stack.item) {
                (Self::Dough, "minecraft:water_bucket") => {
                    *slot = Some(ItemStack {
                        count: 1,
                        ..stack.clone()
                    });
                }
                (Self::Serve, MENU) => {
                    if let Some((_, remainder)) = Self::portion(&stacks) {
                        let mut item = stack.clone();
                        write_pot(
                            &mut item,
                            remainder.carried_meal(),
                            remainder.carried_container().as_ref(),
                        );
                        *slot = Some(item);
                    }
                }
                _ => {}
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Recipe, Recipes};
    use super::*;

    #[test]
    fn cooking_pot_serves_in_both_orders_and_returns_the_empty_pot() {
        let mut recipes = Recipes::empty();
        let ctx = crate::test_resources::server_loop_context();
        let mut pot = ItemStack::new(MENU, 1);
        let rice = "farmersdelight:cooked_rice";
        write_pot(
            &mut pot,
            Some(&Stack(rice.into(), 2)),
            Some(&Stack("minecraft:bowl".into(), 1)),
        );
        let bowl = ItemStack::new("minecraft:bowl", 1);
        let mut grid = [Some(bowl.clone()), None, None, Some(pot)];
        assert!(recipes.find(ctx, &grid, 2).is_none());
        recipes
            .crafting
            .push(("serve".into(), Recipe::Delight(Kind::Serve)));
        for i in [3, 0] {
            assert_eq!(
                recipes.find(ctx, &grid, 2),
                Some(("serve", ItemStack::new(rice, 1)))
            );
            let rest = recipes.remainders("serve", &grid, 2, &|_| None);
            assert_eq!(rest.iter().flatten().count(), 1);
            grid[i] = rest[i].clone();
            grid.swap(0, 3);
        }
        assert_eq!(grid[3], Some(ItemStack::new(MENU, 1)));
        assert!(recipes.find(ctx, &grid, 2).is_none());
        let mut invalid = ItemStack::new(MENU, 1);
        write_pot(
            &mut invalid,
            Some(&Stack("minecraft:diamond".into(), 64)),
            None,
        );
        assert!(read_pot(&invalid).is_none());
        write_pot(&mut invalid, Some(&Stack(rice.into(), 3)), None);
        assert!(
            Kind::Serve
                .assemble(&[&invalid, &ItemStack::new("minecraft:glass_bottle", 1)])
                .is_none()
        );
        assert!(Kind::Serve.assemble(&[&invalid, &bowl, &bowl]).is_none());
    }

    #[test]
    fn cooking_pot_uses_farmer_delight_meal_and_container_components() {
        let mut pot = ItemStack::new(MENU, 1);
        let meal = Stack("farmersdelight:cooked_rice".into(), 4);
        let bowl = Stack("minecraft:bowl".into(), 1);
        write_pot(&mut pot, Some(&meal), Some(&bowl));
        let data = pot.data().unwrap();
        assert!(data.other(MEAL_COMPONENT).is_some());
        assert!(data.other(CONTAINER_COMPONENT).is_some());
        assert!(data.other("minecraft:container").is_none());
        let saved = item_to_nbt(&pot);
        let restored = item_from_nbt(&saved).unwrap();
        let read = read_pot(&restored).unwrap();
        assert_eq!(read.carried_meal(), Some(&meal));
        assert_eq!(read.carried_container().as_ref(), Some(&bowl));

        let mut legacy = ItemStack::new(MENU, 1);
        legacy
            .data_mut()
            .container
            .push((6, ItemStack::new(&meal.0, meal.1)));
        let legacy = item_from_nbt(&item_to_nbt(&legacy)).unwrap();
        let grid = [
            Some(legacy),
            Some(ItemStack::new("minecraft:bowl", 1)),
            None,
            None,
        ];
        let rest = Kind::Serve.remainders(&grid, 2);
        let migrated = rest[0].as_ref().unwrap();
        let saved = item_to_nbt(migrated);
        let data = saved.get("components").unwrap();
        assert!(data.get("minecraft:container").is_none());
        assert_eq!(
            data.get("farmersdelight:meal").unwrap().get("count"),
            Some(&Tag::Int(3))
        );
        assert_eq!(
            data.get("farmersdelight:container"),
            Some(&item_to_nbt(&ItemStack::new("minecraft:bowl", 1)))
        );
        write_pot(&mut pot, None, Some(&bowl));
        assert_eq!(pot, ItemStack::new(MENU, 1));
    }

    #[test]
    fn cooking_pot_pick_copies_meal_and_container_without_changing_the_source() {
        let pot = Pot::from_meal_with_container(
            Stack("farmersdelight:cooked_rice".into(), 2),
            Some(Stack("minecraft:bowl".into(), 1)),
        )
        .unwrap();
        let mut item = ItemStack::new(MENU, 1);

        write_picked_pot(&mut item, &pot);

        assert_eq!(
            pot.carried_meal(),
            Some(&Stack("farmersdelight:cooked_rice".into(), 2))
        );
        let data = item.data().unwrap();
        assert_eq!(
            data.other(MEAL_COMPONENT),
            Some(&item_to_nbt(&ItemStack::new(
                "farmersdelight:cooked_rice",
                2
            )))
        );
        assert_eq!(
            data.other(CONTAINER_COMPONENT),
            Some(&item_to_nbt(&ItemStack::new("minecraft:bowl", 1)))
        );
    }

    #[test]
    fn cooking_pot_name_survives_placement_save_and_collection_even_when_empty() {
        let name = Tag::compound([
            ("text", Tag::String("Field kitchen".into())),
            ("color", Tag::String("gold".into())),
        ]);
        let mut item = ItemStack::new(MENU, 1);
        item.data_mut().custom_name = Some(name.clone());
        let pot = placed_pot(&item);
        let station = mod_farmers_delight::Station::Pot(pot);
        assert!(!station.empty());
        let saved = serde_json::to_string(&station).unwrap();
        let mod_farmers_delight::Station::Pot(reloaded) = serde_json::from_str(&saved).unwrap()
        else {
            panic!("expected saved cooking pot");
        };
        let mut collected = ItemStack::new(MENU, 1);
        write_picked_pot(&mut collected, &reloaded);
        assert_eq!(pot_custom_name(&reloaded), Some(name));
        assert_eq!(collected, item);
    }

    #[test]
    fn cooking_pot_item_bar_shows_fill_only_while_carrying_servings() {
        let mut pot = ItemStack::new(MENU, 1);
        assert_eq!(pot_item_bar(&pot), None);
        for (count, width) in [(1, 1), (32, 7), (64, 13)] {
            let meal = Stack("farmersdelight:cooked_rice".into(), count);
            write_pot(&mut pot, Some(&meal), None);
            assert_eq!(pot_item_bar(&pot), Some((width, 0xff6666ff)));
        }
        write_pot(&mut pot, None, None);
        assert_eq!(pot_item_bar(&pot), None);
    }

    #[test]
    fn cooking_pot_refuses_invalid_portion_counts() {
        for n in [-1, 0, 65, 100] {
            let mut pot = ItemStack::new(MENU, 1);
            let meal = Tag::compound([
                ("id", Tag::String("farmersdelight:cooked_rice".into())),
                ("count", Tag::Int(n)),
            ]);
            pot.data_mut().set_other(MEAL_COMPONENT, Some(meal));
            assert!(read_pot(&pot).is_none());
        }
    }

    #[test]
    fn cooking_pot_guest_receives_servings_and_returns_the_empty_pot() {
        use horizon_protocol::buf::{Codec, Reader, Writer};
        use horizon_protocol::item::{Slot, custom};
        use horizon_protocol::registry::{Builtin, Dynamic, Ids};
        // The registry is installed once per process. Keep this test's mod
        // list out of client tests that expect a vanilla connection.
        const CHILD: &str = "FD_POT_WIRE_TEST";
        if std::env::var_os(CHILD).is_none() {
            let name = std::thread::current().name().unwrap().to_owned();
            let ok = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &name, "--nocapture"])
                .env(CHILD, "1")
                .status()
                .unwrap();
            assert!(ok.success());
            return;
        }
        custom::install(
            1000,
            vec![MEAL_COMPONENT.into(), CONTAINER_COMPONENT.into()],
        )
        .unwrap();
        let builtin = Builtin {
            registries: [(
                "minecraft:item".into(),
                Ids::from_names(vec!["minecraft:air".into(), MENU.into()]),
            )]
            .into(),
        };
        let synced = Dynamic {
            custom_components: true,
            ..Default::default()
        };
        let mut pot = ItemStack::new(MENU, 1);
        let drink = "farmersdelight:apple_cider";
        let bottle = "minecraft:glass_bottle";
        write_pot(
            &mut pot,
            Some(&Stack(drink.into(), 1)),
            Some(&Stack(bottle.into(), 1)),
        );
        let sent = crate::lan::guest::stack_to_network(
            |_| 1,
            |reg, name| {
                if reg == "minecraft:data_component_type" {
                    custom::id(name)
                } else {
                    None
                }
            },
            &Some(pot),
        );
        let mut writer = Writer::new();
        Slot::write(&sent, &mut writer);
        let mut reader = Reader::new(&writer.data);
        let received = Slot::read(&mut reader).unwrap().unwrap();
        assert_eq!(reader.remaining(), 0);
        assert!(!custom::permitted(&received, false).unwrap());
        let back = crate::item_sync::from_network(&received, &builtin, &synced);
        assert_eq!(
            back.data().unwrap().other(CONTAINER_COMPONENT),
            Some(&item_to_nbt(&ItemStack::new(bottle, 1)))
        );
        let glass = ItemStack::new(bottle, 1);
        assert_eq!(
            Kind::Serve.assemble(&[&back, &glass]),
            Some(ItemStack::new(drink, 1))
        );
        let rest = Kind::Serve.remainders(&[Some(back), Some(glass), None, None], 2);
        assert_eq!(
            item_to_nbt(rest[0].as_ref().unwrap()),
            item_to_nbt(&ItemStack::new(MENU, 1))
        );
    }

    #[test]
    fn cooking_pot_dough_keeps_water_in_original_slots() {
        let water = ItemStack::new("minecraft:water_bucket", 1);
        let wheat = ItemStack::new("minecraft:wheat", 3);
        assert!(Kind::Dough.assemble(&[&wheat, &water, &wheat]).is_none());
        assert!(Kind::Dough.assemble(&[&wheat]).is_none());
        let grid = [None, Some(water.clone()), Some(wheat), Some(water.clone())];
        assert_eq!(
            Kind::Dough.remainders(&grid, 2),
            [None, Some(water.clone()), None, Some(water)]
        );
    }
}
