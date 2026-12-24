//! The original 256px pot sheet supplies the inventory, heat and progress regions.
//! Recipe previews are read-only. A ghost never occupies a menu or player slot.
use super::*;
use horizon_client::items::ItemStack;
use mod_farmers_delight::{Meal, cooking_recipes};

fn toggle([x, y]: [f32; 2]) -> bool {
    (5.0..25.0).contains(&x) && (34.0..52.0).contains(&y)
}

fn recipe_at([x, y]: [f32; 2]) -> Option<usize> {
    if !(-134.0..-9.0).contains(&x) || !(8.0..158.0).contains(&y) {
        return None;
    }
    let i = (y as usize - 8) / 25 * 5 + (x + 134.0) as usize / 25;
    (i < cooking_recipes().len()).then_some(i)
}

fn ghost(m: &Meal, slot: usize, phase: usize) -> Option<ItemStack> {
    match slot {
        6 => Some(ItemStack::new(&m.1, m.2)),
        7 => Some(ItemStack::new(m.4.as_deref()?, 1)),
        _ => {
            let choices = m.0.get(slot)?;
            Some(ItemStack::new(
                choices.get(phase % choices.len().max(1))?,
                1,
            ))
        }
    }
}

impl Game<'_> {
    fn visible_meals(&self, data: &[i32]) -> Vec<usize> {
        let word = |i: usize| u32::from(data.get(i).copied().unwrap_or_default() as u16);
        let known = word(2) | (word(3) << 16);
        let mut visible = (0..cooking_recipes().len())
            .filter(|i| known & (1 << i) != 0)
            .collect::<Vec<_>>();
        if self.fd_filter {
            let plain = |i| {
                let s = self.slot_view(i)?;
                (s.damage == 0 && s.extra.is_none())
                    .then(|| mod_farmers_delight::Stack(s.item.to_string(), s.count))
            };
            let mut pot = mod_farmers_delight::Pot::default();
            let mut slots = pot.slots();
            for (i, cell) in slots.iter_mut().take(6).enumerate() {
                *cell = plain(300 + i);
            }
            if pot.apply(&pot.slots(), slots).is_none() {
                return Vec::new();
            }
            let inventory: Vec<_> = (0..36).map(plain).collect();
            visible.retain(|&i| pot.can_prepare(i, &inventory));
        }
        visible
    }

    pub(super) fn draw_cooking_pot(
        &self,
        batch: &mut HudBatch,
        ox: f32,
        oy: f32,
        s: &OpenNativeScreen,
    ) {
        let atlas = &self.gui.atlas;
        let key = "farmersdelight:gui/cooking_pot";
        batch.sprite_region(atlas, key, [ox, oy, 176., 166.], 256., 256.);
        let mut blit = |x: f32, y: f32, v: f32, w: f32, h: f32| {
            if let Some(mut r) = atlas.sprites.get(key).copied() {
                let (du, dv) = ((r.u1 - r.u0) / 256., (r.v1 - r.v0) / 256.);
                r.u0 += 176. * du;
                r.v0 += v * dv;
                r.u1 = r.u0 + w * du;
                r.v1 = r.v0 + h * dv;
                batch.rect_uv(ox + x, oy + y, w, h, r, u32::MAX);
            }
        };
        if s.data.first() == Some(&1) {
            blit(47., 55., 0., 17., 15.);
        }
        let arrow = s.data.get(1).copied().unwrap_or_default().clamp(0, 24);
        blit(89., 25., 15., (arrow + 1) as f32, 17.);
        let grey = rgba(64, 64, 64, 255);
        let title = self
            .remote_menu_title()
            .or_else(|| {
                self.fd_local_pot?;
                self.world
                    .block_names
                    .get(&s.key)
                    .map(horizon_client::component::name_text)
            })
            .unwrap_or_else(|| {
                horizon_client::text::Text::translate("container.farmersdelight.cooking_pot", &[])
            });
        crate::game::screen_info::name_container(|| title.plain());
        batch.text_styled(atlas, &title, ox + 28., oy + 6., grey, false);
        let inventory = self.translate_with_fallback("container.inventory", "Inventory");
        batch.text(atlas, &inventory, ox + 8., oy + 72., grey, false);
        batch.sprite_scaled(
            atlas,
            "gui/sprites/recipe_book/button",
            ox + 5.,
            oy + 34.,
            20.,
            18.,
            u32::MAX,
        );
        if self.fd_book {
            let hovered = recipe_at([self.cursor.0 - ox, self.cursor.1 - oy]);
            for (d, color) in [
                (0, rgba(0, 0, 0, 255)),
                (1, rgba(255, 255, 255, 255)),
                (3, rgba(198, 198, 198, 255)),
            ] {
                let d = d as f32;
                batch.fill(
                    atlas,
                    ox - 141. + d,
                    oy + d,
                    139. - 2. * d,
                    166. - 2. * d,
                    color,
                );
            }
            for (i, recipe) in self.visible_meals(&s.data).into_iter().enumerate() {
                let m = &cooking_recipes()[recipe];
                let x = ox - 134. + (i % 5) as f32 * 25.;
                let y = oy + 8. + (i / 5) as f32 * 25.;
                let fill = if self.fd_preview == Some(recipe) {
                    rgba(107, 154, 72, 255)
                } else if hovered == Some(i) {
                    rgba(235, 235, 235, 255)
                } else {
                    rgba(139, 139, 139, 255)
                };
                batch.fill(atlas, x, y, 24., 24., grey);
                batch.fill(atlas, x + 1., y + 1., 22., 22., fill);
                self.draw_item(batch, &ItemStack::new(&m.1, m.2), x + 4., y + 4.);
            }
        }
        if let Some(m) = self.fd_preview.and_then(|i| cooking_recipes().get(i)) {
            for i in 0..8 {
                if let Some([x, y]) = s.screen.slots[i]
                    && self.slot_view(300 + i).is_none()
                    && let Some(stack) = ghost(m, i, (self.ticks / 30) as usize)
                {
                    self.draw_item(batch, &stack, ox + x, oy + y);
                    batch.fill(atlas, ox + x, oy + y, 16., 16., rgba(255, 255, 255, 142));
                }
            }
        }
    }

    pub(super) fn cooking_pot_press(&mut self, at: [f32; 2], right: bool, data: &[i32]) -> bool {
        if (89.0..114.0).contains(&at[0])
            && (25.0..42.0).contains(&at[1])
            && let Some(i) = self.fd_preview
        {
            if right {
                self.fd_preview = None;
            } else {
                self.fd_select_recipe(i);
            }
        } else if toggle(at) {
            // When the side panel would clip, cycle the same previews in the pot.
            if self.cursor.0 - at[0] < 141. {
                let visible = self.visible_meals(data);
                let n = visible.len();
                let index = visible
                    .iter()
                    .position(|&r| Some(r) == self.fd_preview)
                    .unwrap_or(n);
                let next = (index + if right { n } else { 1 }) % (n + 1);
                self.fd_preview = visible.get(next).copied();
                self.fd_book = false;
            } else if right {
                self.fd_filter = !self.fd_filter;
                self.fd_preview = None;
                self.fd_book = true;
            } else {
                self.fd_book = !self.fd_book;
                if !self.fd_book {
                    self.fd_preview = None;
                }
            }
        } else if self.fd_book && (-141.0..-2.0).contains(&at[0]) && (0.0..166.0).contains(&at[1]) {
            if let Some(i) =
                recipe_at(at).and_then(|cell| self.visible_meals(data).get(cell).copied())
            {
                self.fd_preview = Some(i);
                if !right {
                    self.fd_select_recipe(i);
                }
            }
        } else {
            return false;
        }
        self.audio.play_button_click();
        true
    }

    pub(super) fn cooking_pot_tooltip(
        &self,
        at: [f32; 2],
        data: &[i32],
        slot: Option<usize>,
    ) -> Vec<String> {
        if (47.0..64.0).contains(&at[0]) && (55.0..70.0).contains(&at[1]) {
            return vec![if data.first() == Some(&1) {
                self.translate_with_fallback(
                    "container.farmersdelight.cooking_pot.heated",
                    "Heated",
                )
            } else {
                self.translate_with_fallback(
                    "container.farmersdelight.cooking_pot.not_heated",
                    "Needs heat from below",
                )
            }];
        }
        if toggle(at) {
            return vec![
                self.translate_with_fallback("gui.recipebook.toggleRecipes", "Show Recipes"),
                horizon_client::lang::get(if self.fd_filter {
                    "gui.recipebook.toggleRecipes.craftable"
                } else {
                    "gui.recipebook.toggleRecipes.all"
                }),
            ];
        }
        if self.fd_book
            && let Some(i) =
                recipe_at(at).and_then(|cell| self.visible_meals(data).get(cell).copied())
        {
            let m = &cooking_recipes()[i];
            return vec![
                self.hover_name(&ItemStack::new(&m.1, 1)),
                format!("{} s", m.3 / 20),
            ];
        }
        if let Some(m) = self.fd_preview.and_then(|i| cooking_recipes().get(i))
            && let Some(i) = slot.and_then(|g| g.checked_sub(300))
            && let Some(stack) = ghost(m, i, (self.ticks / 30) as usize)
        {
            return vec![self.hover_name(&stack)];
        }
        Vec::new()
    }
}
