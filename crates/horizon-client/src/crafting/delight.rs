//! Dynamic recipes loaded only when a data pack supplies the corresponding
//! serializer. The standard container component survives saves and LAN sync.
use super::ItemStack;
use mod_farmers_delight::{Pot, Stack, pot::MENU};

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Dough,
    Serve,
}

pub fn read_pot(stack: &ItemStack) -> Option<Pot> {
    if &*stack.item != MENU || stack.count != 1 {
        return None;
    }
    let [(6, meal)] = stack.data()?.container.as_slice() else {
        return None;
    };
    if meal.damage != 0 || meal.extra.is_some() {
        return None;
    }
    Pot::from_meal(Stack(meal.item.to_string(), meal.count))
}

pub fn write_pot(stack: &mut ItemStack, meal: Option<&Stack>) {
    stack.data_mut().container = meal
        .into_iter()
        .map(|s| (6, ItemStack::new(&s.0, s.1)))
        .collect();
    stack.tidy();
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
                        write_pot(&mut item, remainder.carried_meal());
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
        write_pot(&mut pot, Some(&Stack(rice.into(), 2)));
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
        write_pot(&mut invalid, Some(&Stack("minecraft:diamond".into(), 64)));
        assert!(read_pot(&invalid).is_none());
        write_pot(&mut invalid, Some(&Stack(rice.into(), 3)));
        assert!(
            Kind::Serve
                .assemble(&[&invalid, &ItemStack::new("minecraft:glass_bottle", 1)])
                .is_none()
        );
        assert!(Kind::Serve.assemble(&[&invalid, &bowl, &bowl]).is_none());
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
