//! World adapter for Farmer's Delight. Per-dimension saves and remote views
//! share Tachyon's existing held-stack protocol.
use super::{Game, ItemStack, OWNERS, Owner, Shown, Vertex};
use glam::{DVec3, Mat4, Vec3};
use horizon_assets::item_model::DisplayContext;
use horizon_core::random::RandomSource;
use mod_farmers_delight::{
    BUD, HANGING, ROPE, Stack, Station, VINE, feast, tomato_can_climb, tomato_stage, tool,
};

use horizon_client::crafting::delight::skillet::{restore, snapshot};
use horizon_client::particles::{ParticleOptions, ParticleType};
use horizon_client::text::Text;
use mod_farmers_delight::stove::{self, Action};

mod automation;
mod board;
mod screen;
mod skillet;

type Pos = [i32; 3];

const BROWN_COLONY: &str = "farmersdelight:brown_mushroom_colony";
const RED_COLONY: &str = "farmersdelight:red_mushroom_colony";

fn colony_mushroom(block: &str) -> Option<&'static str> {
    match block {
        BROWN_COLONY => Some("minecraft:brown_mushroom"),
        RED_COLONY => Some("minecraft:red_mushroom"),
        _ => None,
    }
}

#[derive(Clone, Copy)]
enum ColonyTool {
    Shears,
    Knife,
}

pub(super) enum KitchenDrop {
    Loose(ItemStack),
    Skillet(ItemStack),
    Stove(ItemStack),
    PotChanged,
    PotRemoved(Box<mod_farmers_delight::Pot>),
    Remainder(ItemStack),
    Spill(Vec<ItemStack>, bool),
}

// BushBlock.mayPlaceOn in 1.21.1 accepts farmland and #minecraft:dirt.
// That tag is narrower in 26.3. Keep the older members and pack additions.
fn rice_soil(items: &horizon_client::items::Items, name: &str) -> bool {
    matches!(
        name,
        "minecraft:farmland"
            | "minecraft:grass_block"
            | "minecraft:podzol"
            | "minecraft:mycelium"
            | "minecraft:moss_block"
            | "minecraft:mud"
            | "minecraft:muddy_mangrove_roots"
    ) || items.block_in_tag("minecraft:dirt", name)
}

impl Game<'_> {
    pub(in crate::game) fn fd_rice_placement_hint(&mut self, pos: Pos) {
        // RiceItem.useOn also checks instanceof FarmBlock for the message.
        let target = self.fd_block(pos);
        if target == "farmersdelight:rich_soil_farmland" || rice_soil(self.res.items(), target) {
            self.send_overlay_message(Text::translate(
                "block.farmersdelight.rice.invalid_placement",
                &[],
            ));
        }
    }

    pub(in crate::game) fn fd_block(&self, [x, y, z]: Pos) -> &str {
        self.pack
            .assets
            .registry
            .state(self.world.block(x, y, z))
            .map_or("", |s| s.name.as_str())
    }

    fn fd_property(&self, [x, y, z]: Pos, key: &str) -> Option<&str> {
        self.pack
            .assets
            .registry
            .state(self.world.block(x, y, z))?
            .properties
            .get(key)
            .map(String::as_str)
    }

    pub(in crate::game) fn fd_can_waterlog(&self, pos: Pos) -> bool {
        matches!(
            self.fd_block(pos),
            "farmersdelight:cutting_board"
                | "farmersdelight:cooking_pot"
                | "farmersdelight:skillet"
                | ROPE
                | mod_farmers_delight::SAFETY_NET
                | "farmersdelight:bamboo_basket"
                | "farmersdelight:wooden_basket"
        ) && self.fd_property(pos, "waterlogged") == Some("false")
    }

    fn fd_set(&mut self, p: Pos, key: &str, value: &str) -> bool {
        let registry = self.pack.assets.registry;
        let old = self.world.block(p[0], p[1], p[2]);
        let Some(mut state) = registry.state(old).cloned() else {
            return false;
        };
        state.properties.insert(key.into(), value.into());
        let Ok(id) = registry.resolve(&state) else {
            return false;
        };
        let flags = if colony_mushroom(&state.name).is_some() && key == "age" {
            horizon_world::level::flags::UPDATE_CLIENTS
        } else if state.name == "farmersdelight:stove" && key == "lit" {
            horizon_world::level::flags::UPDATE_ALL_IMMEDIATE
        } else {
            horizon_world::level::flags::UPDATE_ALL
        };
        id != old
            && self.level_set_with_flags(p, id, flags).is_ok()
            && self.world.block(p[0], p[1], p[2]) == id
    }

    pub(in crate::game) fn fd_replace(&mut self, p: Pos, name: &str) -> bool {
        let Some(id) = self.pack.assets.registry.default_state(name) else {
            return false;
        };
        self.level_set(p, id).is_ok() && self.world.block(p[0], p[1], p[2]) == id
    }

    fn fd_sound(&mut self, pos: Pos, event: &str) {
        self.fd_sound_at(pos, event, 1., 1.);
    }

    fn fd_sound_at(&mut self, pos: Pos, event: &str, volume: f32, pitch: f32) {
        if let Some(level) = self.native_level(self.native_dimension()) {
            self.native_level_play_sound(
                level,
                event,
                pos.map(|v| f64::from(v) + 0.5),
                4,
                volume,
                pitch,
            );
        }
    }

    // SkilletItem checks the tag alone, even for an extinguished campfire.
    pub(in crate::game) fn fd_heat_source(&self, p: Pos) -> bool {
        self.named_block_in_tag("farmersdelight:heat_sources", self.fd_block(p))
    }

    // HeatableBlockEntity checks lit on the source and allows one conductor.
    // A source directly below takes precedence even if it is currently off.
    fn fd_heated(&self, [x, y, z]: Pos) -> bool {
        let below = [x, y - 1, z];
        let source = if self.fd_heat_source(below) {
            below
        } else if self.named_block_in_tag("farmersdelight:heat_conductors", self.fd_block(below))
            && self.fd_heat_source([x, y - 2, z])
        {
            [x, y - 2, z]
        } else {
            return false;
        };
        self.fd_property(source, "lit") != Some("false")
    }

    fn fd_counterclockwise(&self, pos: Pos) -> [f64; 2] {
        match self.fd_property(pos, "facing") {
            Some("east") => [0., -1.],
            Some("south") => [1., 0.],
            Some("west") => [0., 1.],
            _ => [-1., 0.],
        }
    }

    fn fd_eject_from_skillet(&mut self, [x, y, z]: Pos, stack: ItemStack) {
        let speed = f64::from(0.08_f32);
        let [dx, dz] = match self.fd_property([x, y, z], "facing") {
            Some("east") => [0., speed],
            Some("south") => [-speed, 0.],
            Some("west") => [0., -speed],
            _ => [speed, 0.],
        };
        self.spawn_item_thrown(
            stack,
            [f64::from(x) + 0.5, f64::from(y) + 0.3, f64::from(z) + 0.5],
            [dx, 0.25, dz],
        );
    }

    fn fd_stove_covered(&self, pos: Pos) -> bool {
        let [x, y, z] = pos;
        let above = [x, y + 1, z];
        self.outline_boxes_iter(self.world.block(x, y + 1, z), &self.be_anims, above, false)
            .any(|b| stove::covers_grill(std::array::from_fn(|i| b[i] - f64::from(above[i % 3]))))
    }

    fn fd_stove_action(&self, pos: Pos, item: &str) -> Option<Action> {
        let items = self.res.items();
        stove::action(
            self.fd_property(pos, "lit") == Some("true"),
            item,
            items.item_in_tag("minecraft:shovels", item) || tool(item) == Some("shovel"),
            items.item_in_tag("c:buckets/water", item),
        )
    }

    fn fd_use_stove(&mut self, pos: Pos, held: &ItemStack) -> bool {
        if let Some(action) = self.fd_stove_action(pos, &held.item) {
            let ignite = matches!(action, Action::Flint | Action::FireCharge);
            if !self.fd_set(pos, "lit", if ignite { "true" } else { "false" }) {
                return false;
            }
            match action {
                Action::Flint => {
                    let pitch = self.world.random.next_float() * 0.4 + 0.8;
                    self.fd_sound_at(pos, "minecraft:item.flintandsteel.use", 1., pitch);
                    self.damage_held_in_slot(1, self.acting_hand_slot());
                }
                Action::FireCharge => {
                    let pitch = (self.world.random.next_float() - self.world.random.next_float())
                        * 0.2
                        + 1.;
                    self.fd_sound_at(pos, "minecraft:item.firecharge.use", 1., pitch);
                    self.tachyon_spend_held(1);
                }
                Action::Shovel => {
                    self.level_event_at(1009, pos, 0);
                    self.damage_held_in_slot(1, self.acting_hand_slot());
                }
                Action::Water => {
                    self.fd_sound(pos, "minecraft:entity.generic.extinguish_fire");
                    if !self.creative {
                        *self.held_mut() = self.crafting_remainder(held);
                    }
                }
            }
            self.post_block_game_event("minecraft:block_change", pos, self.sculk_actor(), None);
            return true;
        }
        // fd_takes_use checked the outline and recipe. A full stove still consumes the click.
        let Some(recipe) =
            self.recipes()
                .cook(&self.loop_context, "minecraft:campfire_cooking", held)
        else {
            return false;
        };
        let dim = self.dim.id();
        let inserted = OWNERS.with_borrow_mut(|owners| {
            let owner = owners.entry(dim).or_default();
            owner.load(&self.save.root, dim);
            let Station::Stove(stove) = owner
                .kitchens
                .entry(pos)
                .or_insert_with(|| Station::Stove(stove::Stove::default()))
            else {
                return false;
            };
            if !stove.insert(
                &held.item,
                snapshot(held),
                Stack(recipe.result.item.to_string(), recipe.result.count),
                recipe.time,
            ) {
                return false;
            }
            owner.save(&self.save.root, dim);
            true
        });
        if inserted {
            self.tachyon_spend_held(1);
            self.fd_sound_at(pos, "minecraft:block.lantern.place", 0.5, 1.);
            self.post_block_game_event(
                "minecraft:block_change",
                pos,
                self.sculk_actor(),
                Some(self.world.block(pos[0], pos[1], pos[2])),
            );
        }
        true
    }

    pub(super) fn fd_drop(&mut self, p: Pos, kind: KitchenDrop) {
        match kind {
            KitchenDrop::Loose(stack) => self.pop_resource(p, stack),
            KitchenDrop::PotRemoved(pot) => self.fd_spill_pot(p, *pot),
            KitchenDrop::PotChanged => self.container_changed(p.into()),
            KitchenDrop::Remainder(stack) => {
                let [dx, dz] = self.fd_counterclockwise(p);
                let [x, y, z] = p.map(f64::from);
                let speed = f64::from(0.08_f32);
                self.spawn_item_thrown(
                    stack,
                    [x + 0.5 + dx * 0.25, y + 0.7, z + 0.5 + dz * 0.25],
                    [dx * speed, 0.25, dz * speed],
                );
            }
            KitchenDrop::Skillet(stack) => self.fd_eject_from_skillet(p, stack),
            KitchenDrop::Spill(stacks, covered) => {
                for stack in stacks {
                    self.drop_item_stack_containers(p, stack);
                }
                if covered {
                    self.fd_stove_changed(p);
                }
            }
            KitchenDrop::Stove(stack) => {
                let [x, y, z] = p.map(f64::from);
                let dx = self.world.random.next_gaussian() * f64::from(0.01_f32);
                let dz = self.world.random.next_gaussian() * f64::from(0.01_f32);
                self.spawn_item_thrown(
                    stack,
                    [x + 0.5, y + 1., z + 0.5],
                    [dx, f64::from(0.1_f32), dz],
                );
                self.fd_stove_changed(p);
            }
        }
    }

    fn fd_stove_changed(&mut self, p: Pos) {
        self.post_block_game_event(
            "minecraft:block_change",
            p,
            None,
            Some(self.world.block(p[0], p[1], p[2])),
        );
    }

    pub(super) fn fd_tick(&self, owner: &mut Owner, drops: &mut Vec<(Pos, KitchenDrop)>) -> bool {
        if owner.kitchens.is_empty()
            || self
                .pack
                .assets
                .registry
                .default_state("farmersdelight:stove")
                .is_none()
        {
            return false;
        }
        let mut changed = false;
        owner.kitchens.retain(|&p, station| {
            let [x, _, z] = p;
            if !self.world.loaded(x, z) {
                return true;
            }
            let removed = self.fd_block(p) != station.block();
            let was_progressing = station.progressing();
            if let Station::Stove(stove) = station {
                if removed || self.fd_stove_covered(p) {
                    let inputs = stove
                        .drain()
                        .map(|(id, data)| restore(&id, 1, data.as_deref()))
                        .collect();
                    drops.push((p, KitchenDrop::Spill(inputs, !removed)));
                    changed = true;
                    return false;
                }
                let heat = self.fd_property(p, "lit") == Some("true");
                owner.mills_changed |= heat || was_progressing;
                for (food, data) in stove.tick(heat) {
                    let raw = restore(&food.raw, 1, data.as_deref());
                    let cooked = self
                        .recipes()
                        .cook(&self.loop_context, "minecraft:campfire_cooking", &raw)
                        .map_or(raw, |recipe| recipe.result.clone());
                    drops.push((p, KitchenDrop::Stove(cooked)));
                    changed = true;
                }
                return !station.empty();
            }
            if let Station::Skillet(pan) = station {
                if removed || self.fd_property(p, "waterlogged") == Some("true") {
                    if let Some(input) = skillet::extract(pan) {
                        drops.push((p, KitchenDrop::Loose(input)));
                        changed = true;
                    }
                    changed |= removed;
                    return !removed && !station.empty();
                }
                if !pan.occupied() {
                    return true;
                }
            }
            if let Station::Board(board) = station {
                if removed && let Some(stack) = board::stored(board) {
                    drops.push((p, KitchenDrop::Spill(vec![stack], false)));
                    changed = true;
                }
                return !removed;
            }
            if removed {
                if let Station::Pot(pot) = station {
                    // Commands and other removals bypass player_destroy_block_removal.
                    drops.push((p, KitchenDrop::PotRemoved(Box::new(std::mem::take(pot)))));
                }
                changed = true;
                return false;
            }
            let heated = self.fd_heated(p);
            if let Some(change) =
                station.tick_with_limit(heated, |id| self.stack_max_size(&ItemStack::new(id, 1)))
            {
                if matches!(station, Station::Pot(_)) {
                    // Notify comparators only after releasing the kitchen map.
                    drops.push((p, KitchenDrop::PotChanged));
                }
                for Stack(id, n) in change.output {
                    let stack = ItemStack::new(&id, n);
                    if matches!(station, Station::Skillet(_)) {
                        drops.push((p, KitchenDrop::Skillet(stack)));
                    } else {
                        drops.push((p, KitchenDrop::Remainder(stack)));
                    }
                }
                changed = true;
            } else if was_progressing || station.progressing() {
                owner.mills_changed = true;
            }
            !station.empty()
        });
        changed
    }

    fn fd_colony_tool(&self, hand: &str) -> Option<ColonyTool> {
        let items = self.res.items();
        if hand == "minecraft:shears" || items.item_in_tag("c:tools/shear", hand) {
            Some(ColonyTool::Shears)
        } else if tool(hand) == Some("knife")
            || items.item_in_tag("farmersdelight:tools/knives", hand)
        {
            Some(ColonyTool::Knife)
        } else {
            None
        }
    }

    pub(super) fn fd_takes_use(&self, p: Pos, held: Option<&ItemStack>) -> bool {
        if let Some(name) = self.fd_block(p).strip_prefix("minecraft:")
            && (name == "cake" || name.ends_with("candle_cake"))
        {
            return held.is_some_and(|s| tool(&s.item) == Some("knife"))
                && self.res.items().get("farmersdelight:cake_slice").is_some();
        }
        let Some(name) = self.fd_block(p).strip_prefix("farmersdelight:") else {
            return false;
        };
        // A secondary-use click with an item skips block interactions. Empty-hand
        // clicks still call useItemOn, including pie bites and feast servings.
        if self.tachyon_sneaking() && held.is_some() {
            return false;
        }
        let hand = held.map_or("", |s| &*s.item);
        match name {
            "skillet" => true,
            "stove" => held.is_some_and(|s| {
                self.fd_stove_action(p, &s.item).is_some()
                    || (!self.fd_stove_covered(p)
                        && self
                            .recipes()
                            .cook(&self.loop_context, "minecraft:campfire_cooking", s)
                            .is_some())
            }),
            "cutting_board" | "cooking_pot" | "bamboo_basket" | "wooden_basket" => true,
            "budding_tomatoes" | "tomatoes" | "tomatoes_on_rope"
                if hand == "minecraft:bone_meal" =>
            {
                true
            }
            "budding_tomatoes" => self.fd_property(p, "age") == Some("7"),
            "tomatoes" | "tomatoes_on_rope" => self.fd_property(p, "age") == Some("3"),
            "brown_mushroom_colony" | "red_mushroom_colony" => {
                self.fd_property(p, "age").is_some_and(|v| v != "0")
                    && self.fd_colony_tool(hand).is_some()
            }
            "rice" | "rice_panicles" => hand == "minecraft:bone_meal",
            "rich_soil" => tool(hand) == Some("hoe"),
            "apple_pie" | "chocolate_pie" | "sweet_berry_cheesecake" | "pumpkin_pie" => {
                tool(hand) == Some("knife") || self.can_eat(None, false)
            }
            _ => self.fd_property(p, "servings").is_some(),
        }
    }

    fn fd_climb(&mut self, p: Pos) -> bool {
        let Some(source) = mod_farmers_delight::rope_source(self.fd_block(p)) else {
            return false;
        };
        let registry = self.pack.assets.registry;
        let Some(mut state) = registry
            .default_state(HANGING)
            .and_then(|id| registry.state(id))
            .cloned()
        else {
            return false;
        };
        if state.properties.contains_key("rope_source") {
            state.properties.insert("rope_source".into(), source.into());
        } else if source != "farmersdelight" {
            return false;
        }
        let Ok(id) = registry.resolve(&state) else {
            return false;
        };
        self.level_set(p, id).is_ok() && self.world.block(p[0], p[1], p[2]) == id
    }

    fn fd_tomato_bonemeal_target(&self, [x, y, z]: Pos) -> bool {
        let at = |dy| {
            let pos = [x, y + dy, z];
            let block = self.fd_block(pos);
            let age = self
                .fd_property(pos, "age")
                .and_then(|value| value.parse::<u8>().ok())
                .unwrap_or(0);
            (block, age)
        };
        mod_farmers_delight::tomato_can_bonemeal(
            self.fd_block([x, y, z]),
            self.fd_property([x, y, z], "age")
                .and_then(|value| value.parse::<u8>().ok())
                .unwrap_or(0),
            [at(1), at(2)],
        )
    }

    fn fd_fertilize_tomato(&mut self, [x, mut y, z]: Pos) -> bool {
        loop {
            let pos = [x, y, z];
            let above = [x, y + 1, z];
            let name = self.fd_block(pos).to_owned();
            let Some(age) = self
                .fd_property(pos, "age")
                .and_then(|v| v.parse::<u8>().ok())
            else {
                return false;
            };
            let migrating = name == VINE && self.fd_property(pos, "ropelogged") == Some("true");
            let next = if migrating {
                // Old rope-logged states migrate before either random draw.
                Some((HANGING, age))
            } else {
                let roll = self.world.random.next_int_bound(4).unwrap() as u8;
                let growth = if name == BUD { 1 + roll } else { 1 + roll / 2 };
                tomato_stage(&name, age, growth)
            };
            let can_climb = tomato_can_climb(
                self.fd_block(above),
                &name,
                self.fd_block([x, y - 1, z]),
                self.fd_block([x, y - 2, z]),
            );
            if let Some((new_block, new_age)) = next {
                let registry = self.pack.assets.registry;
                let base = if new_block == name {
                    Some(self.world.block(x, y, z))
                } else {
                    registry.default_state(new_block)
                };
                let Some(mut state) = base.and_then(|id| registry.state(id)).cloned() else {
                    return false;
                };
                state.properties.insert("age".into(), new_age.to_string());
                let Ok(next) = registry.resolve(&state) else {
                    return false;
                };
                if self.level_set(pos, next).is_err() || self.world.block(x, y, z) != next {
                    return false;
                }
                if name != BUD && !migrating && self.world.random.next_float() < 0.3 && can_climb {
                    self.fd_climb(above);
                }
                break;
            }
            // Overflow never changes this segment. It tries a rope immediately,
            // or repeats with a fresh roll for a valid hanging tomato above.
            if can_climb {
                self.fd_climb(above);
                break;
            }
            if self.fd_block(above) != HANGING {
                break;
            }
            // isValidBonemealTarget receives the current position and the state
            // above it. Its two-block scan therefore includes `above` itself.
            if !self.fd_tomato_bonemeal_target(above) {
                break;
            }
            y += 1;
        }
        // A valid unripe target consumes one meal even if overflow has nowhere to go.
        self.tachyon_spend_held(1);
        true
    }

    fn fd_food_particles(
        &mut self,
        state: horizon_world::registry::BlockStateId,
        pos: Pos,
        height: f64,
    ) {
        if let Some(level) = self.native_level(self.native_dimension()) {
            let [x, y, z] = pos.map(f64::from);
            self.native_level_send_particles(
                level,
                &ParticleOptions::simple(ParticleType::Block),
                Some(state),
                [x + 0.5, y + height, z + 0.5],
                [0.1; 3],
                0.001,
                3,
            );
        }
    }

    fn fd_food_sound(&mut self, pos: Pos, event: &str, source: u8, volume: f32, pitch: f32) {
        if let Some(level) = self.native_level(self.native_dimension()) {
            self.native_level_play_sound(
                level,
                event,
                pos.map(|v| f64::from(v) + 0.5),
                source,
                volume,
                pitch,
            );
        }
    }

    pub(super) fn fd_use(&mut self, pos: Pos) -> bool {
        if !self.fd_takes_use(pos, self.held()) {
            return false;
        }
        let held = self.held().cloned();
        let hand = held.as_ref().map(|s| &*s.item);
        if mod_farmers_delight::is_basket(self.fd_block(pos)) {
            self.open_block_effect_menu(pos);
            return true;
        }
        let block = self.fd_block(pos).to_owned();
        if let Some(mushroom) = colony_mushroom(&block)
            && let Some(item) = hand
            && let Some(tool) = self.fd_colony_tool(item)
        {
            let age = self
                .fd_property(pos, "age")
                .and_then(|v| v.parse::<u8>().ok())
                .unwrap_or(0);
            let state = self.world.block(pos[0], pos[1], pos[2]);
            let count = match tool {
                ColonyTool::Shears => 1,
                ColonyTool::Knife => age,
            };
            if age == 0 || !self.fd_set(pos, "age", &(age - count).to_string()) {
                return false;
            }
            match tool {
                ColonyTool::Shears => self.fd_sound(pos, "minecraft:entity.sheep.shear"),
                ColonyTool::Knife => {
                    let sound =
                        self.block_sound_type(pos, state, None, mod_api::BlockSoundCause::Break);
                    self.fd_sound(pos, &sound.break_sound);
                }
            }
            self.pop_resource(pos, ItemStack::new(mushroom, u32::from(count)));
            if !self.creative {
                self.damage_held_in_slot(1, self.acting_hand_slot());
            }
            match tool {
                ColonyTool::Shears => self.fd_food_particles(state, pos, 0.5),
                ColonyTool::Knife => {
                    if let Some(level) = self.native_level(self.native_dimension()) {
                        self.native_level_send_particles(
                            level,
                            &ParticleOptions::simple(ParticleType::Block),
                            Some(state),
                            pos.map(|v| f64::from(v) + 0.5),
                            [0.2; 3],
                            0.1,
                            10,
                        );
                    }
                }
            }
            return true;
        }
        if matches!(block.as_str(), BUD | VINE | HANGING) {
            let budding = block == BUD;
            let ripe = self.fd_property(pos, "age") == Some(if budding { "7" } else { "3" });
            if hand == Some("minecraft:bone_meal") && !ripe {
                return self.fd_fertilize_tomato(pos);
            }
            if ripe {
                if self.fd_set(pos, "age", if budding { "4" } else { "0" }) {
                    let count = 1 + self.world.random.next_int_bound(2).unwrap() as u32;
                    self.pop_resource(pos, ItemStack::new("farmersdelight:tomato", count));
                    if self.world.random.next_float() < 0.05 {
                        self.pop_resource(pos, ItemStack::new("farmersdelight:rotten_tomato", 1));
                    }
                    let pitch = 0.8 + 0.4 * self.world.random.next_float();
                    self.fd_sound_at(
                        pos,
                        "farmersdelight:block.tomatoes.pick_tomatoes",
                        1.,
                        pitch,
                    );
                    if block == HANGING {
                        self.trigger_default_block_use(pos);
                    }
                }
                return true;
            }
        }
        let above = [pos[0], pos[1] + 1, pos[2]];
        if block.starts_with("minecraft:")
            && let Some(knife) = hand
        {
            let candle = block.strip_suffix("_cake");
            let bites = self
                .fd_property(pos, "bites")
                .and_then(|n| n.parse::<u8>().ok())
                .unwrap_or(0);
            let changed = if candle.is_some() {
                self.fd_replace(pos, "minecraft:cake") && self.fd_set(pos, "bites", "1")
            } else if bites == 6 {
                self.fd_replace(pos, "minecraft:air")
            } else {
                self.fd_set(pos, "bites", &(bites + 1).to_string())
            };
            if changed {
                let at = [
                    f64::from(pos[0]) + 0.1 * f64::from(bites),
                    f64::from(pos[1]) + 0.2,
                    f64::from(pos[2]) + 0.5,
                ];
                if let Some(id) = candle {
                    self.spawn_item_own(ItemStack::new(id, 1), at, 10);
                }
                self.spawn_item_own(ItemStack::new("farmersdelight:cake_slice", 1), at, 10);
                self.fd_sound(pos, "farmersdelight:block.food.slice");
                self.award_stat("used", knife, 1);
            }
            return true;
        }
        if block == mod_farmers_delight::pot::MENU
            && horizon_client::containers::mod_menu_type(&block).is_some()
        {
            if hand.is_none() && self.tachyon_sneaking() {
                let below = [pos[0], pos[1] - 1, pos[2]];
                let support = if self.fd_property(pos, "support") != Some("handle") {
                    "handle"
                } else if self
                    .named_block_in_tag("farmersdelight:tray_heat_sources", self.fd_block(below))
                {
                    "tray"
                } else {
                    "none"
                };
                if self.fd_set(pos, "support", support) {
                    self.fd_sound(pos, "minecraft:block.lantern.place");
                }
            } else if let Some(hand) = hand
                && let Some(mut pot) = self.fd_read_pot(pos)
                && let Some(Stack(id, n)) = pot.serve_held(hand)
            {
                // CookingPotBlockEntity shrinks the actual container in both game modes.
                self.edit_block_use_stack(|cell| {
                    if let Some(s) = cell {
                        s.count = s.count.saturating_sub(1);
                        if s.count == 0 {
                            *cell = None;
                        }
                    }
                });
                self.fd_store_pot(pos, pot);
                self.give_or_drop(ItemStack::new(&id, n));
                self.fd_sound(pos, "farmersdelight:block.food.take_portion");
                self.fd_sync_pots();
            } else if self.lan_acting.is_some() {
                self.fd_open_pot = Some(pos);
            } else if self.remote.is_none() {
                self.fd_open_local_pot(pos);
            }
            return true;
        }
        match block.as_str() {
            "farmersdelight:cutting_board" => return self.fd_use_board(pos, false),
            "farmersdelight:stove" => {
                return held.as_ref().is_some_and(|s| self.fd_use_stove(pos, s));
            }
            "farmersdelight:rice" | "farmersdelight:rice_panicles" => {
                let mut base = pos;
                if block.ends_with("panicles") {
                    base[1] -= 1;
                }
                let upper = [base[0], base[1] + 1, base[2]];
                if self.fd_block(base) != "farmersdelight:rice" {
                    return false;
                }
                let age = self
                    .fd_property(base, "age")
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(0);
                let top = if self.fd_block(upper) == "farmersdelight:rice_panicles" {
                    self.fd_property(upper, "age").and_then(|n| n.parse().ok())
                } else {
                    None
                };
                let light = self.world.light(upper[0], upper[1], upper[2]);
                let can_sprout =
                    self.fd_block(upper) == "minecraft:air" && (light >> 4).max(light & 15) >= 8;
                let Some((next, panicle)) =
                    mod_farmers_delight::grow_rice(age, top, pos == upper, can_sprout, || {
                        self.world.random.next_int_bound(4).unwrap() as u8
                    })
                else {
                    return false;
                };
                if next != age && !self.fd_set(base, "age", &next.to_string()) {
                    return false;
                }
                if let Some(value) = panicle.filter(|_| panicle != top) {
                    if top.is_none() {
                        if !self.fd_replace(upper, "farmersdelight:rice_panicles") {
                            return false;
                        }
                        self.fd_set(base, "supporting", "true");
                    }
                    self.fd_set(upper, "age", &value.to_string());
                }
                self.tachyon_spend_held(1);
                return true;
            }
            "farmersdelight:rich_soil" => {
                if self.fd_block(above) == "minecraft:air"
                    && self.fd_replace(pos, "farmersdelight:rich_soil_farmland")
                {
                    self.damage_held(1);
                    self.fd_sound(pos, "minecraft:item.hoe.till");
                    return true;
                }
                return false;
            }
            _ => {}
        }
        if let Some(bites) = self
            .fd_property(pos, "bites")
            .and_then(|s| s.parse::<u8>().ok())
        {
            let state = self.world.block(pos[0], pos[1], pos[2]);
            if (bites == 3 && self.fd_replace(pos, "minecraft:air"))
                || (bites < 3 && self.fd_set(pos, "bites", &(bites + 1).to_string()))
            {
                let slice = ItemStack::new(&format!("{block}_slice"), 1);
                if let Some(knife) = hand.filter(|id| tool(id) == Some("knife")) {
                    let [x, y, z] = pos.map(f64::from);
                    let [dx, _, dz] = super::hose::horizontal(self.yaw).opposite().offset();
                    self.spawn_item_thrown(
                        slice,
                        [x + 0.5, y + 0.3, z + 0.5],
                        [f64::from(dx) * 0.15, 0.05, f64::from(dz) * 0.15],
                    );
                    self.award_stat("used", knife, 1);
                    self.fd_food_sound(pos, "farmersdelight:block.food.slice", 7, 0.8, 0.8);
                } else {
                    // PieBlock consumes the slice's food and effects without editing the hand.
                    if let Some(info) = self.res.items().get(&slice.item) {
                        let consumable = info.consumable.clone();
                        if let Some((nutrition, saturation)) = info.food
                            && let Some(player) = self.player.as_mut()
                        {
                            let food = &mut player.health.food;
                            food.food = (food.food + nutrition as i32).clamp(0, 20);
                            food.saturation =
                                (food.saturation + saturation).clamp(0., food.food as f32);
                        }
                        if let Some(c) = consumable {
                            for effect in &c.effects {
                                self.apply_consume_effect(&slice, effect, None);
                            }
                        }
                    }
                    self.fd_food_sound(pos, "minecraft:entity.generic.eat", 7, 0.8, 0.8);
                }
                self.fd_food_particles(state, pos, 0.3);
            }
            return true;
        }
        if let Some(left) = self
            .fd_property(pos, "servings")
            .and_then(|s| s.parse::<u8>().ok())
        {
            if left == 0 {
                self.fd_food_sound(pos, "minecraft:block.wood.break", 7, 0.8, 0.8);
                return self.destroy_block_dropping(pos).is_ok();
            }
            let Some((id, bowl)) = feast(&block, left) else {
                return false;
            };
            if bowl && hand != Some("minecraft:bowl") {
                self.send_overlay_message(Text::translate(
                    "block.farmersdelight.feast.use_container",
                    &[Text::translate("item.minecraft.bowl", &[])],
                ));
                return false;
            }
            let state = self.world.block(pos[0], pos[1], pos[2]);
            if self.fd_set(pos, "servings", &(left - 1).to_string()) {
                if let Some(item) = hand {
                    self.award_stat("used", item, 1);
                }
                if bowl {
                    self.tachyon_spend_held(1);
                }
                self.give_or_drop(ItemStack::new(id, 1));
                if left == 1 && block == "farmersdelight:stuffed_pumpkin_block" {
                    // Roll the empty state's loot, never a whole pumpkin.
                    let _ = self.destroy_block_dropping(pos);
                }
                self.fd_food_sound(pos, "farmersdelight:block.food.take_portion", 4, 1., 1.);
                if block != "farmersdelight:rice_roll_medley_block" {
                    self.fd_food_particles(state, pos, 0.5);
                }
            }
            return true;
        }
        if block == horizon_client::crafting::delight::skillet::ITEM {
            return self.fd_use_skillet(pos, held);
        }
        let Some(empty) = Station::new(&block) else {
            return false;
        };
        let cook = held
            .as_ref()
            .and_then(|s| {
                self.recipes()
                    .cook(&self.loop_context, "minecraft:campfire_cooking", s)
            })
            .map(|r| {
                (
                    Stack(r.result.item.to_string(), r.result.count),
                    r.time as u32,
                )
            });
        let root = self.save.root.clone();
        let dim = self.dim.id();
        let change = OWNERS.with_borrow_mut(|owners| {
            let owner = owners.entry(dim).or_default();
            owner.load(&root, dim);
            let mut station = owner.kitchens.get(&pos).cloned().unwrap_or(empty);
            if station.block() != block {
                return None;
            }
            let change = station.interact(hand, cook, || self.world.random.next_float())?;
            // Names/counts alone cannot round-trip renamed or enchanted inputs.
            if change.consume
                && held
                    .as_ref()
                    .is_some_and(|s| s.extra.is_some() || s.damage > 0)
            {
                return None;
            }
            if station.empty() {
                owner.kitchens.remove(&pos);
            } else {
                owner.kitchens.insert(pos, station);
            }
            owner.save(&root, dim);
            Some(change)
        });
        let Some(change) = change else { return false };
        if change.consume {
            self.tachyon_spend_held(1);
        }
        if change.wear {
            self.damage_held(1);
        }
        for Stack(id, n) in change.output {
            self.give_or_drop(ItemStack::new(&id, n));
        }
        if change.experience > 0.0 {
            let xp = change.experience.floor() as u32
                + u32::from(self.world.random.next_float() < change.experience.fract());
            if xp > 0 {
                self.spawn_orbs(pos.map(|v| f64::from(v) + 0.5), xp);
            }
        }
        if let Some(event) = change.sound {
            self.fd_sound(pos, event);
        }
        true
    }

    /// Show the pot's slots, progress and serving container without goggles.
    pub(super) fn fd_hud(&self, pos: Pos) -> Option<Vec<String>> {
        let block = self.fd_block(pos);
        Station::new(block)?;
        let (items, status) = self.tachyon_view(|_, shown| {
            Some((shown.held.get(&pos)?.clone(), shown.work.get(&pos).cloned()))
        })?;
        let mut lines = Vec::new();
        if let Some((id, progress, container)) = status
            .as_deref()
            .and_then(mod_farmers_delight::kitchen_status)
        {
            let name = self.tachyon_item_name(id);
            lines.push(if let Some(container) = container {
                format!("{} â†’ {name}", self.tachyon_item_name(container))
            } else {
                format!("{name}  {progress}%")
            });
        }
        if matches!(
            block,
            "farmersdelight:cooking_pot"
                | "farmersdelight:skillet"
                | "farmersdelight:cutting_board"
        ) {
            let mut counts = std::collections::BTreeMap::new();
            for (id, count) in items {
                *counts.entry(id).or_insert(0u32) += count;
            }
            for (id, count) in counts {
                lines.push(format!("{count} Ã— {}", self.tachyon_item_name(&id)));
            }
        }
        Some(lines)
    }

    /// Read the same server snapshot as the renderer without cloning item stacks.
    pub(in crate::game) fn fd_stove_particles(&mut self) {
        if self.remote.is_none()
            || self
                .pack
                .assets
                .registry
                .default_state("farmersdelight:stove")
                .is_none()
        {
            return;
        }
        super::CLIENT.with_borrow(|client| {
            if client.dimension != self.dim.id() {
                return;
            }
            for (&pos, items) in &client.shown.held {
                let [x, y, z] = pos;
                if !items.is_empty() && self.world.loaded(x, z) {
                    horizon_client::animate_tick::stove_particles(
                        self.res.animate(),
                        &mut self.particles,
                        self.world.block(x, y, z),
                        pos,
                        items,
                    );
                }
            }
        });
    }

    pub(super) fn fd_render(&self, shown: &Shown, camera: DVec3, out: &mut Vec<Vertex>) {
        for (&pos, items) in &shown.held {
            let origin = DVec3::from_array(pos.map(f64::from)) - camera;
            if origin.length_squared() > 64.0 * 64.0 {
                continue;
            }
            let block = self.fd_block(pos);
            let (height, scale, grid) = match block {
                "farmersdelight:cutting_board" => (0.11, 0.6, false),
                "farmersdelight:skillet" => (0.13, 0.5, false),
                "farmersdelight:stove" => (1.02, 0.375, true),
                _ => continue,
            };
            let yaw = match self.fd_property(pos, "facing") {
                Some("west") => -90.0_f32,
                Some("south") => 0.0,
                Some("east") => 90.0,
                _ => 180.0,
            };
            let [x, y, z] = pos;
            let light =
                horizon_client::block_entity_render::vertex_light(self.world.light(x, y + 1, z));
            let board = block == "farmersdelight:cutting_board";
            let carved = board
                && shown
                    .work
                    .get(&pos)
                    .is_some_and(|s| s == "farmersdelight:carved");
            let yaw = if grid || (board && !carved) {
                yaw + 180.
            } else {
                yaw
            };
            let seed = if grid || board {
                BlockPos::new(x, y, z).pack() as i32
            } else {
                0
            };
            for (i, (id, count)) in items.iter().take(if grid { 6 } else { 1 }).enumerate() {
                if *count == 0 {
                    continue;
                }
                let stack = ItemStack::new(id, 1);
                let item = self.resolve_item(
                    &stack,
                    DisplayContext::Fixed,
                    None,
                    seed.wrapping_add(i as i32),
                );
                if item.is_empty() {
                    continue;
                }
                let offset = if grid {
                    let [x, z] = stove::SLOT_OFFSETS[i];
                    Vec3::new(x, 0., z)
                } else {
                    Vec3::ZERO
                };
                let (height, scale, tilt) = if carved {
                    let angle: f32 = match tool(id) {
                        Some("pickaxe" | "hoe") => 225.,
                        _ if id == "minecraft:trident" => 135.,
                        _ => 180.,
                    };
                    (0.23, 0.6, Mat4::from_rotation_z(angle.to_radians()))
                } else if board
                    && item.uses_block_light()
                    && !self
                        .res
                        .items()
                        .item_in_tag("farmersdelight:flat_on_cutting_board", id)
                {
                    (0.30, 0.8, Mat4::IDENTITY)
                } else {
                    (
                        height,
                        scale,
                        Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2),
                    )
                };
                let copies = if board && *count > 1 && !carved {
                    let max = self.stack_max_size(&stack).clamp(1, 64);
                    1 + ((*count).min(max) * 4).div_ceil(max)
                } else {
                    1
                };
                let mut random = (copies > 1).then(|| {
                    horizon_core::random::LegacyRandom::new(i64::from(
                        self.pack.item_renderer.item_id(id),
                    ))
                });
                for layer in 0..copies {
                    let mut jitter = || {
                        random
                            .as_mut()
                            .map_or(0., |r| (r.next_float() * 2. - 1.) * 0.075)
                    };
                    let center =
                        Vec3::new(0.5 + jitter(), height + 0.03 * layer as f32, 0.5 + jitter());
                    let pose = Mat4::from_translation(origin.as_vec3() + center)
                        * Mat4::from_rotation_y(yaw.to_radians())
                        * Mat4::from_translation(offset)
                        * tilt
                        * Mat4::from_scale(Vec3::splat(scale));
                    self.submit_item_world(&item, pose, light, out);
                }
            }
        }
    }
}

impl super::super::GameLevel<'_> {
    /// Pie bites count upward. Feast servings count down, including empty trays.
    pub(in crate::game) fn fd_portions(
        &self,
        state: horizon_world::registry::BlockStateId,
    ) -> Option<i32> {
        let s = self.registry.state(state)?;
        mod_farmers_delight::portion_signal(
            &s.name,
            s.properties.get("bites").map(String::as_str),
            s.properties.get("servings").map(String::as_str),
        )
    }

    pub(in crate::game) fn fd_colony_age(&self, state: BlockStateId) -> Option<u8> {
        let s = self.registry.state(state)?;
        colony_mushroom(&s.name)?;
        s.properties.get("age")?.parse().ok()
    }

    // MushroomColonyBlock accepts the mushroom tag even in bright light.
    // A soil hook can override the normal solid floor and light check.
    pub(in crate::game) fn fd_colony_supported(
        &self,
        pos: BlockPos,
        state: BlockStateId,
        floor: BlockStateId,
    ) -> bool {
        let name = self.native_state_block(floor).unwrap_or("");
        if self
            .items
            .block_in_tag("minecraft:mushroom_grow_block", name)
        {
            return true;
        }
        let mut decision = None;
        self.before_can_sustain_plant(
            state,
            floor,
            BlockPos::new(pos.x, pos.y - 1, pos.z),
            &mut decision,
        );
        decision.unwrap_or_else(|| {
            let light = self.world.light(pos.x, pos.y, pos.z);
            self.behaviours.facts(floor).flags & state_flags::SOLID_RENDER != 0
                && (light >> 4).max(light & 15) < 13
        })
    }

    pub(in crate::game) fn fd_grow_colony(
        &mut self,
        ticks: &mut Ticks,
        pos: BlockPos,
        state: BlockStateId,
        age: u8,
        increment: u8,
    ) {
        let new_age = (age + increment).min(3);
        if new_age != age
            && let Some(next) = self.native_state_with_property(state, "age", &new_age.to_string())
        {
            self.native_set_block(ticks, [pos.x, pos.y, pos.z], next, 2);
        }
    }

    fn fd_rice_soil(&self, state: BlockStateId) -> bool {
        self.native_state_block(state)
            .is_some_and(|name| rice_soil(self.items, name))
    }

    pub(in crate::game) fn fd_place(
        &self,
        state: horizon_world::registry::BlockStateId,
        context: &horizon_world::level::PlacementContext,
        answer: &mut Option<Option<horizon_world::registry::BlockStateId>>,
    ) {
        if answer.is_some() {
            return;
        }
        let Some(name) = self
            .native_state_block(state)
            .and_then(|s| s.strip_prefix("farmersdelight:"))
        else {
            return;
        };
        let p = context.pos;
        if matches!(name, "brown_mushroom_colony" | "red_mushroom_colony") {
            // MushroomColonyItem places a mature colony. The block default is age 0.
            let floor = self.world.block(p.x, p.y - 1, p.z);
            *answer = Some(
                self.native_state_with_property(state, "age", "3")
                    .filter(|&mature| self.fd_colony_supported(p, mature, floor)),
            );
            return;
        }
        if name == "rice" {
            let fluid = self.behaviours.fluid(self.world.block(p.x, p.y, p.z));
            let full_water = fluid
                .kind()
                .same_family(horizon_world::fluid::FluidKind::Water)
                && fluid.is_full();
            let soil = self.world.block(p.x, p.y - 1, p.z);
            *answer = Some((full_water && self.fd_rice_soil(soil)).then_some(state));
            return;
        }
        // These blocks check Fluids.WATER, not the broader irrigation rule
        // that also accepts flowing water. Keep a flow from becoming a source.
        let mut state = state;
        if matches!(
            name,
            "cutting_board"
                | "cooking_pot"
                | "skillet"
                | "rope"
                | "safety_net"
                | "bamboo_basket"
                | "wooden_basket"
        ) && self
            .behaviours
            .fluid(self.world.block(p.x, p.y, p.z))
            .kind()
            == horizon_world::fluid::FluidKind::Water
        {
            state = self
                .native_state_with_property(state, "waterlogged", "true")
                .unwrap_or(state);
        }
        if name == "safety_net" {
            *answer = Some(Some(state));
            return;
        }
        if name == "rope" {
            for d in Direction::ALL {
                let [x, y, z] = d.normal();
                let neighbour = self.world.block(p.x + x, p.y + y, p.z + z);
                state = self.fd_rope(state, d, neighbour).unwrap_or(state);
            }
            *answer = Some(Some(state));
            return;
        }
        if name == "rice_bale" {
            *answer = Some(self.native_state_with_property(state, "facing", face(context.face)));
            return;
        }
        if matches!(name, "bamboo_basket" | "wooden_basket") {
            // BasketBlock.getStateForPlacement uses the nearest looking
            // direction's opposite, including vertical faces.
            let facing = context.nearest_looking_direction().opposite();
            let placed = self.native_state_with_property(state, "facing", face(facing));
            *answer = Some(placed);
            return;
        }
        if name == "tatami" {
            // BlockPlaceContext.getClickedPos() is the resolved placement cell,
            // even when the hit block is solid and the two positions differ.
            let side = context.face.opposite();
            let [dx, dy, dz] = side.normal();
            let partner = self.world.block(p.x + dx, p.y + dy, p.z + dz);
            let pair = !context.sneaking
                && self.registry.state(partner).is_some_and(|s| {
                    s.name == TATAMI && s.properties.get("paired").is_some_and(|v| v == "false")
                });
            *answer = Some(
                self.native_state_with_property(state, "facing", face(side))
                    .and_then(|id| {
                        self.native_state_with_property(
                            id,
                            "paired",
                            if pair { "true" } else { "false" },
                        )
                    }),
            );
            return;
        }
        let forward = super::hose::horizontal(context.yaw);
        if name == "full_tatami_mat" {
            let [x, _, z] = forward.offset();
            let other = self.world.block(p.x + x, p.y, p.z + z);
            let below = self.world.block(p.x + x, p.y - 1, p.z + z);
            if !mat_head_replaceable(self.registry, self.facts, other)
                || self.behaviours.is_air(below)
            {
                *answer = Some(None);
                return;
            }
        }
        let facing = match name {
            "skillet"
            | "apple_pie"
            | "chocolate_pie"
            | "sweet_berry_cheesecake"
            | "pumpkin_pie"
            | "full_tatami_mat" => forward,
            "cutting_board" | "cooking_pot" | "stove" | "half_tatami_mat" => forward.opposite(),
            n if n.ends_with("_cabinet") || n.ends_with("_block") => forward.opposite(),
            _ => return,
        };
        let Some(mut placed) = self.native_state_with_property(state, "facing", facing.name())
        else {
            return;
        };
        if name == "stove" {
            placed = self
                .native_state_with_property(placed, "lit", "true")
                .unwrap_or(placed);
        }
        if matches!(name, "cooking_pot" | "skillet") {
            let below = self.world.block(p.x, p.y - 1, p.z);
            placed = self
                .fd_support(placed, below, context.face == Direction::Down)
                .unwrap_or(placed);
        }
        *answer = Some(Some(placed));
    }
}

use horizon_core::{geometry::Direction, position::BlockPos};
use horizon_world::{
    level::{LevelAccess, Ticks, data::state_flags},
    registry::BlockStateId,
};

fn face(d: Direction) -> &'static str {
    match d {
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    }
}

const TATAMI: &str = "farmersdelight:tatami";
const MAT: &str = "farmersdelight:full_tatami_mat";

/// SnowLayerBlock marks every height replaceable, but allows a different
/// item only at one layer. Check the same rule before and after placing the foot.
fn mat_head_replaceable(
    registry: &horizon_world::registry::BlockRegistry,
    facts: &horizon_client::blocks::BlockFacts,
    id: BlockStateId,
) -> bool {
    registry.state(id).is_some_and(|s| match s.name.as_str() {
        MAT => false,
        "minecraft:snow" => s.properties.get("layers").is_some_and(|n| n == "1"),
        _ => facts.get(id).replaceable,
    })
}

impl Game<'_> {
    fn fd_facing(&self, pos: Pos) -> Option<Direction> {
        let facing = self.fd_property(pos, "facing")?;
        Direction::ALL.into_iter().find(|d| face(*d) == facing)
    }

    /// TatamiBlock.setPlacedBy turns the existing block toward the new one.
    pub(in crate::game) fn fd_pair_tatami(&mut self, pos: BlockPos) {
        let p = [pos.x, pos.y, pos.z];
        if !self.is_logical_server() || self.fd_block(p) != TATAMI {
            return;
        }
        let Some(direction) = self.fd_facing(p) else {
            return;
        };
        let [x, y, z] = direction.normal();
        let next = [pos.x + x, pos.y + y, pos.z + z];
        let registry = self.pack.assets.registry;
        let old = self.world.block(next[0], next[1], next[2]);
        if self.fd_block(next) == TATAMI
            && self.fd_property(next, "paired") == Some("false")
            && let Some(mut partner) = registry.state(old).cloned()
        {
            partner.properties.insert("paired".into(), "true".into());
            partner
                .properties
                .insert("facing".into(), face(direction.opposite()).into());
            if let Ok(id) = registry.resolve(&partner) {
                let _ = self.level_set(next, id);
            }
        }
    }

    pub(in crate::game) fn fd_place_mat_head(&mut self, pos: BlockPos) {
        let p = [pos.x, pos.y, pos.z];
        if self.remote.is_some()
            || self.fd_block(p) != MAT
            || self.fd_property(p, "part") != Some("foot")
        {
            return;
        }
        let Some(d) = self.fd_facing(p) else {
            return;
        };
        let [x, _, z] = d.normal();
        let next = [pos.x + x, pos.y, pos.z + z];
        let next_state = self.world.block(next[0], next[1], next[2]);
        let registry = self.pack.assets.registry;
        if !mat_head_replaceable(registry, self.res.facts(), next_state) {
            return;
        }
        let Some(mut state) = registry
            .state(self.world.block(pos.x, pos.y, pos.z))
            .cloned()
        else {
            return;
        };
        state.properties.insert("part".into(), "head".into());
        if let Ok(id) = registry.resolve(&state) {
            let _ = self.level_set(next, id);
        }
    }
}

impl super::super::GameLevel<'_> {
    fn fd_water(&self, x: i32, y: i32, z: i32) -> bool {
        self.registry
            .state(self.world.block(x, y, z))
            .is_some_and(|s| {
                s.name == "minecraft:water"
                    || s.properties.get("waterlogged").is_some_and(|v| v == "true")
            })
    }

    /// Runs from the world's normal random tick schedule, including its game rule.
    pub(in crate::game) fn fd_random_tick(
        &mut self,
        ticks: &mut Ticks,
        p: BlockPos,
        state: BlockStateId,
    ) -> bool {
        let Some(s) = self.registry.state(state) else {
            return false;
        };
        let (x, y, z) = (p.x, p.y, p.z);
        match s.name.as_str() {
            BUD | VINE | HANGING => {
                let age = s
                    .properties
                    .get("age")
                    .and_then(|v| v.parse::<u8>().ok())
                    .unwrap_or(0);
                let old = s.name.as_str();
                // Use the engine's crop growth speed for the early, soil-dependent stages.
                if old == BUD && age < 4 {
                    return false;
                }
                let on_rope = s.properties.get("ropelogged").is_some_and(|v| v == "true");
                let light = self.world.light(x, y, z);
                if !on_rope && (light >> 4).max(light & 15) < 9 {
                    return true;
                }
                let growth = u8::from(
                    !on_rope
                        && old != BUD
                        && age < 3
                        && self.world.random.next_int_bound(6).unwrap() == 0,
                );
                let Some((name, next)) =
                    tomato_stage(if on_rope { HANGING } else { old }, age, growth)
                else {
                    return false;
                };
                if (old != name || age != next)
                    && let Some(base) = if name == old {
                        Some(state)
                    } else {
                        self.registry.default_state(name)
                    }
                    && let Some(id) =
                        self.native_state_with_property(base, "age", &next.to_string())
                {
                    self.native_set_block(ticks, [x, y, z], id, 3);
                }
                if old == BUD || (old == VINE && on_rope) {
                    return true;
                }
                let at = |y| {
                    self.native_state_block(self.world.block(x, y, z))
                        .unwrap_or("")
                };
                if tomato_can_climb(at(y + 1), old, at(y - 1), at(y - 2))
                    && let Some(source) = mod_farmers_delight::rope_source(at(y + 1))
                    && let Some(base) = self.registry.default_state(HANGING)
                    && let Some(top) = self
                        .native_state_with_property(base, "rope_source", source)
                        .or_else(|| (source == "farmersdelight").then_some(base))
                {
                    self.native_set_block(ticks, [x, y + 1, z], top, 3);
                }
            }
            "farmersdelight:rich_soil" => {
                // RichSoilBlock converts either small mushroom before the boost roll.
                let colony = match self.native_state_block(self.world.block(x, y + 1, z)) {
                    Some("minecraft:brown_mushroom") => BROWN_COLONY,
                    Some("minecraft:red_mushroom") => RED_COLONY,
                    _ => return true,
                };
                if let Some(next) = self.registry.default_state(colony) {
                    self.native_set_block(ticks, [x, y + 1, z], next, 3);
                }
            }
            BROWN_COLONY | RED_COLONY => {
                let age = self.fd_colony_age(state).unwrap_or(3);
                let ground = self
                    .native_state_block(self.world.block(x, y - 1, z))
                    .unwrap_or("");
                if age < 3
                    && self
                        .items
                        .block_in_tag("farmersdelight:mushroom_colony_growable_on", ground)
                    && self.world.random.next_int_bound(4).unwrap() == 0
                {
                    self.fd_grow_colony(ticks, p, state, age, 1);
                }
            }
            "farmersdelight:rice" | "farmersdelight:rice_panicles" => {
                let base = s.name == "farmersdelight:rice";
                let age = s
                    .properties
                    .get("age")
                    .and_then(|v| v.parse::<u8>().ok())
                    .unwrap_or(0);
                // RiceBlock checks above the stalk. CropBlock checks the panicle itself.
                let light = self.world.light(x, if base { y + 1 } else { y }, z);
                let brightness = (light >> 4).max(light & 15);
                if brightness < (if base { 6 } else { 9 }) {
                    return true;
                }
                let growth_bound = if base {
                    3
                } else {
                    let mut farmland = [None; 9];
                    for dz in -1..=1 {
                        for dx in -1..=1 {
                            let index = ((dz + 1) * 3 + dx + 1) as usize;
                            let Some(soil) = self
                                .registry
                                .state(self.world.block(x + dx, y - 1, z + dz))
                                .filter(|soil| soil.name == "minecraft:farmland")
                            else {
                                continue;
                            };
                            farmland[index] = Some(
                                soil.properties
                                    .get("moisture")
                                    .and_then(|value| value.parse().ok())
                                    .unwrap_or(0),
                            );
                        }
                    }
                    let panicle = |dx, dz| {
                        self.native_state_block(self.world.block(x + dx, y, z + dz))
                            == Some("farmersdelight:rice_panicles")
                    };
                    let Some(bound) = mod_farmers_delight::rice_panicle_tick_bound(
                        age,
                        farmland,
                        panicle(-1, 0) || panicle(1, 0),
                        panicle(0, -1) || panicle(0, 1),
                        panicle(-1, -1) || panicle(1, -1) || panicle(-1, 1) || panicle(1, 1),
                    ) else {
                        return true;
                    };
                    bound
                };
                if self
                    .world
                    .random
                    .next_int_bound(i32::from(growth_bound))
                    .unwrap()
                    != 0
                {
                    return true;
                }
                if age < 3 {
                    if let Some(id) =
                        self.native_state_with_property(state, "age", &(age + 1).to_string())
                    {
                        self.native_set_block(ticks, [x, y, z], id, 2);
                    }
                } else if base
                    && brightness >= 8
                    && self.native_state_block(self.world.block(x, y + 1, z))
                        == Some("minecraft:air")
                    && let Some(top) = self.registry.default_state("farmersdelight:rice_panicles")
                    && self.native_set_block(ticks, [x, y + 1, z], top, 3)
                    && let Some(id) = self.native_state_with_property(state, "supporting", "true")
                {
                    self.native_set_block(ticks, [x, y, z], id, 2);
                }
            }
            "farmersdelight:organic_compost" => {
                let Some(stage) = s
                    .properties
                    .get("composting")
                    .and_then(|v| v.parse::<u8>().ok())
                else {
                    return false;
                };
                let mut count = 0;
                let mut water = false;
                let mut sky = 0;
                for dz in z - 1..=z + 1 {
                    for dy in y - 1..=y + 1 {
                        for dx in x - 1..=x + 1 {
                            if matches!(
                                self.native_state_block(self.world.block(dx, dy, dz)),
                                Some(
                                    "minecraft:brown_mushroom"
                                        | "minecraft:red_mushroom"
                                        | "minecraft:podzol"
                                        | "minecraft:mycelium"
                                        | "farmersdelight:organic_compost"
                                        | "farmersdelight:rich_soil"
                                        | "farmersdelight:rich_soil_farmland"
                                        | "farmersdelight:red_mushroom_colony"
                                        | "farmersdelight:brown_mushroom_colony"
                                )
                            ) {
                                count += 1;
                            }
                            water |= self.fd_water(dx, dy, dz);
                            sky = sky.max(self.world.light(dx, dy + 1, dz) >> 4);
                        }
                    }
                }
                if mod_farmers_delight::compost_advances(
                    count,
                    water,
                    sky,
                    self.world.random.next_float(),
                ) {
                    let next = if stage >= 7 {
                        self.registry.default_state("farmersdelight:rich_soil")
                    } else {
                        self.native_state_with_property(
                            state,
                            "composting",
                            &(stage + 1).to_string(),
                        )
                    };
                    if let Some(next) = next {
                        self.native_set_block(ticks, [x, y, z], next, 3);
                    }
                }
            }
            "farmersdelight:rich_soil_farmland" => {
                let moisture = s
                    .properties
                    .get("moisture")
                    .and_then(|v| v.parse::<u8>().ok())
                    .unwrap_or_default();
                let wet = self.is_raining_at(BlockPos::new(x, y + 1, z))
                    || (x - 4..=x + 4).any(|dx| {
                        (z - 4..=z + 4)
                            .any(|dz| self.fd_water(dx, y, dz) || self.fd_water(dx, y + 1, dz))
                    });
                let next = if wet { 7 } else { moisture.saturating_sub(1) };
                if next != moisture
                    && let Some(id) =
                        self.native_state_with_property(state, "moisture", &next.to_string())
                {
                    self.native_set_block(ticks, [x, y, z], id, 2);
                } else if wet && self.world.random.next_float() <= 0.2 {
                    let plant = self.world.block(x, y + 1, z);
                    if let Some(crop) = self.registry.state(plant) {
                        let max = match crop.name.as_str() {
                            "minecraft:wheat"
                            | "minecraft:carrots"
                            | "minecraft:potatoes"
                            | "farmersdelight:budding_tomatoes"
                            | "farmersdelight:onions"
                            | "farmersdelight:cabbages" => 7,
                            "minecraft:beetroots"
                            | "farmersdelight:rice"
                            | "farmersdelight:tomatoes"
                            | "farmersdelight:tomatoes_on_rope" => 3,
                            _ => return true,
                        };
                        if let Some(age) = crop
                            .properties
                            .get("age")
                            .and_then(|v| v.parse::<u8>().ok())
                            && age < max
                            && let Some(id) = self.native_state_with_property(
                                plant,
                                "age",
                                &(age + 1).to_string(),
                            )
                        {
                            self.native_set_block(ticks, [x, y + 1, z], id, 2);
                        }
                    }
                }
            }
            _ => return false,
        }
        true
    }

    fn fd_support(
        &self,
        state: BlockStateId,
        below: BlockStateId,
        hanging: bool,
    ) -> Option<BlockStateId> {
        let tray = self.native_state_block(below).is_some_and(|name| {
            self.items
                .block_in_tag("farmersdelight:tray_heat_sources", name)
        });
        let support = match self.native_state_block(state)? {
            "farmersdelight:skillet" => {
                if tray {
                    "true"
                } else {
                    "false"
                }
            }
            "farmersdelight:cooking_pot" => {
                if hanging {
                    "handle"
                } else if tray {
                    "tray"
                } else {
                    "none"
                }
            }
            _ => return None,
        };
        self.native_state_with_property(state, "support", support)
    }

    fn fd_rope(
        &self,
        state: BlockStateId,
        d: Direction,
        neighbour: BlockStateId,
    ) -> Option<BlockStateId> {
        let name = self.native_state_block(neighbour)?;
        let (property, connects) = match d {
            Direction::Down => return None,
            Direction::Up => ("tied_to_bell", name == "minecraft:bell"),
            _ => (
                face(d),
                matches!(
                    name,
                    "farmersdelight:rope" | "minecraft:iron_bars" | "minecraft:glass_pane"
                ) || name.ends_with("_wall")
                    || name.ends_with("_glass_pane"),
            ),
        };
        self.native_state_with_property(state, property, if connects { "true" } else { "false" })
    }

    pub(in crate::game) fn fd_update_shape(
        &self,
        ticks: &mut Ticks,
        pos: BlockPos,
        state: BlockStateId,
        d: Direction,
        neighbour: BlockStateId,
        new: &mut Option<BlockStateId>,
    ) {
        if new.is_some() {
            return;
        }
        let Some(s) = self.registry.state(state) else {
            return;
        };
        match s.name.as_str() {
            _ if d == Direction::Down && self.fd_portions(state).is_some() => {
                let floor = BlockPos::new(pos.x, pos.y - 1, pos.z);
                if !self
                    .behaviours
                    .signals(self, ticks)
                    .can_support_rigid_block(floor)
                {
                    *new = self.registry.default_state("minecraft:air");
                }
            }
            "farmersdelight:cutting_board" if d == Direction::Down => {
                let floor = BlockPos::new(pos.x, pos.y - 1, pos.z);
                let signals = self.behaviours.signals(self, ticks);
                if !signals.can_support_rigid_block(floor)
                    && !signals.can_support_center(floor, Direction::Up)
                {
                    *new = self.registry.default_state("minecraft:air");
                }
            }
            "farmersdelight:skillet" | "farmersdelight:cooking_pot"
                if matches!(d, Direction::Down | Direction::Up) =>
            {
                let below = if d == Direction::Down {
                    neighbour
                } else {
                    self.world.block(pos.x, pos.y - 1, pos.z)
                };
                let hanging = s.properties.get("support").is_some_and(|v| v == "handle");
                *new = self.fd_support(state, below, hanging);
            }
            BROWN_COLONY | RED_COLONY => {
                let floor = if d == Direction::Down {
                    neighbour
                } else {
                    self.world.block(pos.x, pos.y - 1, pos.z)
                };
                *new = if self.fd_colony_supported(pos, state, floor) {
                    Some(state)
                } else {
                    self.registry.default_state("minecraft:air")
                };
            }
            "farmersdelight:rice" => {
                // Seagrass would allow any sturdy floor, including stone.
                let soil = if d == Direction::Down {
                    neighbour
                } else {
                    self.world.block(pos.x, pos.y - 1, pos.z)
                };
                if !self.fd_rice_soil(soil) {
                    *new = self.registry.default_state("minecraft:air");
                    return;
                }
                *new = if d == Direction::Up {
                    let flag =
                        self.native_state_block(neighbour) == Some("farmersdelight:rice_panicles");
                    self.native_state_with_property(
                        state,
                        "supporting",
                        if flag { "true" } else { "false" },
                    )
                } else {
                    Some(state)
                };
            }
            "farmersdelight:rice_panicles" => {
                // BushBlock.updateShape checks survival on every side. canSeeSky
                // implies sky light 15, already included in raw brightness at 0.
                let below = if d == Direction::Down {
                    neighbour
                } else {
                    self.world.block(pos.x, pos.y - 1, pos.z)
                };
                let light = self.world.light(pos.x, pos.y, pos.z);
                if self.native_state_block(below) != Some("farmersdelight:rice")
                    || (light >> 4).max(light & 15) < 8
                {
                    *new = self.registry.default_state("minecraft:air");
                }
            }
            HANGING => {
                // The inherited beetroot survival rule would break a supported vine.
                *new = if d == Direction::Down
                    && !matches!(
                        self.native_state_block(neighbour),
                        Some(
                            BUD | VINE
                                | HANGING
                                | "minecraft:farmland"
                                | "farmersdelight:rich_soil_farmland"
                        )
                    ) {
                    let source = s
                        .properties
                        .get("rope_source")
                        .map(String::as_str)
                        .unwrap_or("farmersdelight");
                    self.registry
                        .default_state(&format!("{source}:rope"))
                        .or_else(|| self.registry.default_state(ROPE))
                } else {
                    Some(state)
                };
            }
            "farmersdelight:rope" => *new = self.fd_rope(state, d, neighbour),
            TATAMI
                if s.properties.get("paired").is_some_and(|v| v == "true")
                    && s.properties.get("facing").is_some_and(|v| v == face(d))
                    && self.native_state_block(neighbour) != Some(TATAMI) =>
            {
                *new = self.native_state_with_property(state, "paired", "false");
            }
            MAT => {
                let foot = s.properties.get("part").is_some_and(|v| v == "foot");
                let other = if foot { d } else { d.opposite() };
                // TatamiMatBlock.updateShape uses our facing to find the other
                // cell, then checks only the block and part at that position.
                if s.properties.get("facing").is_some_and(|v| v == face(other))
                    && !self.registry.state(neighbour).is_some_and(|n| {
                        n.name == MAT && n.properties.get("part") != s.properties.get("part")
                    })
                {
                    *new = self.registry.default_state("minecraft:air");
                }
            }
            _ => {}
        }
        // A shape returned by this hook skips the template's water tick.
        if new.is_some()
            && (s.name == "farmersdelight:rice"
                || s.properties.get("waterlogged").is_some_and(|v| v == "true"))
        {
            self.native_schedule_fluid_tick(ticks, [pos.x, pos.y, pos.z], "minecraft:water", 5);
        }
    }
}
