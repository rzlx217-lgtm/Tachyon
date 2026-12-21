use crate::jei::index::RecipeIndex;
use crate::jei::model::{Id, title_case};
use crate::jei::search::Entry;
use mod_api::{ClientHost, Compound, ItemKey, ItemStack, Tag};
use std::collections::HashMap;

const POTIONS: &[&str] = &[
    "minecraft:water",
    "minecraft:mundane",
    "minecraft:thick",
    "minecraft:awkward",
    "minecraft:night_vision",
    "minecraft:long_night_vision",
    "minecraft:invisibility",
    "minecraft:long_invisibility",
    "minecraft:leaping",
    "minecraft:long_leaping",
    "minecraft:strong_leaping",
    "minecraft:fire_resistance",
    "minecraft:long_fire_resistance",
    "minecraft:swiftness",
    "minecraft:long_swiftness",
    "minecraft:strong_swiftness",
    "minecraft:slowness",
    "minecraft:long_slowness",
    "minecraft:strong_slowness",
    "minecraft:turtle_master",
    "minecraft:long_turtle_master",
    "minecraft:strong_turtle_master",
    "minecraft:water_breathing",
    "minecraft:long_water_breathing",
    "minecraft:healing",
    "minecraft:strong_healing",
    "minecraft:harming",
    "minecraft:strong_harming",
    "minecraft:poison",
    "minecraft:long_poison",
    "minecraft:strong_poison",
    "minecraft:regeneration",
    "minecraft:long_regeneration",
    "minecraft:strong_regeneration",
    "minecraft:strength",
    "minecraft:long_strength",
    "minecraft:strong_strength",
    "minecraft:weakness",
    "minecraft:long_weakness",
    "minecraft:luck",
    "minecraft:slow_falling",
    "minecraft:long_slow_falling",
    "minecraft:wind_charged",
    "minecraft:weaving",
    "minecraft:oozing",
    "minecraft:infested",
];

fn make_nbt_stack(
    host: &dyn ClientHost,
    fallback: ItemKey,
    item_id: &str,
    patch: Compound,
) -> ItemStack {
    let mut root = Compound::new();
    root.insert("id".into(), Tag::String(item_id.into()));
    root.insert("count".into(), Tag::Int(1));
    root.insert("components".into(), Tag::Compound(patch));
    ItemStack::from_nbt(host, &root).unwrap_or_else(|| ItemStack::of(fallback))
}

pub fn expand_entries(
    host: &dyn ClientHost,
    keys: &HashMap<String, ItemKey>,
    _index: &RecipeIndex,
    entries: &mut Vec<Entry>,
) {
    let potion_items = [
        "minecraft:potion",
        "minecraft:splash_potion",
        "minecraft:lingering_potion",
        "minecraft:tipped_arrow",
    ];
    entries.retain(|e| {
        !potion_items.contains(&e.id.0.as_str()) && e.id.0 != "minecraft:enchanted_book"
    });

    for item_id in potion_items {
        let Some(&key) = keys.get(item_id) else {
            continue;
        };
        for &pot in POTIONS {
            let mut pot_comp = Compound::new();
            pot_comp.insert("potion".into(), Tag::String(pot.into()));
            let mut patch = Compound::new();
            patch.insert("minecraft:potion_contents".into(), Tag::Compound(pot_comp));
            let st = make_nbt_stack(host, key, item_id, patch);
            let name = host.hover_name(&st);
            let label = title_case(pot.split(':').nth(1).unwrap_or(pot));
            let mut e = Entry::new(
                Id::parse(item_id),
                &name,
                "Minecraft",
                vec![label],
                Vec::new(),
            );
            e.stack = Some(st);
            e.components = format!(r#"[minecraft:potion_contents={{potion:"{pot}"}}]"#);
            entries.push(e);
        }
    }

    if let Some(&key) = keys.get("minecraft:enchanted_book") {
        for ench in host.enchantments() {
            for lvl in 1..=ench.max_level.max(1) {
                let mut levels = Compound::new();
                levels.insert(ench.id.as_str().into(), Tag::Int(lvl as i32));
                let mut ench_comp = Compound::new();
                ench_comp.insert("levels".into(), Tag::Compound(levels));
                let mut patch = Compound::new();
                patch.insert(
                    "minecraft:stored_enchantments".into(),
                    Tag::Compound(ench_comp),
                );
                let st = make_nbt_stack(host, key, "minecraft:enchanted_book", patch);
                let name = host.hover_name(&st);
                let ench_label = format!(
                    "{} {}",
                    title_case(ench.id.split(':').nth(1).unwrap_or(&ench.id)),
                    roman(lvl)
                );
                let mut e = Entry::new(
                    Id::parse("minecraft:enchanted_book"),
                    &name,
                    "Minecraft",
                    vec![ench_label],
                    Vec::new(),
                );
                e.stack = Some(st);
                e.components = format!(
                    r#"[minecraft:stored_enchantments={{"{}":{}}}]"#,
                    ench.id, lvl
                );
                entries.push(e);
            }
        }
    }
}

fn roman(n: u32) -> &'static str {
    match n {
        1 => "I",
        2 => "II",
        3 => "III",
        4 => "IV",
        5 => "V",
        _ => "",
    }
}
