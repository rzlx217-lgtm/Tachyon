//! Tachyon's processing recipes live outside the vanilla recipe registry.
use super::{
    Category, Id, Ingredient, JeiRecipe, JeiStack, RecipeIndex, Shape, Source, with_state,
};

pub struct MachineRecipe {
    pub kind: &'static str,
    pub inputs: Vec<(Vec<String>, u32)>,
    pub outputs: Vec<(String, u32, f32)>,
    pub ticks: f32,
    pub note: String,
}

/// Read the engine's tables once per login or recipe reload, before the JEI tick.
pub fn supply_machines(read: impl FnOnce() -> Vec<MachineRecipe>) {
    if with_state(|s| s.machines.is_none() && s.rebuild) == Some(true) {
        let recipes = read();
        with_state(|s| s.machines = Some(recipes));
    }
}

pub(super) fn add(index: &mut RecipeIndex, all: &[MachineRecipe], known: impl Fn(&str) -> bool) {
    for (n, recipe) in all.iter().enumerate() {
        let slots: Vec<_> = recipe
            .inputs
            .iter()
            .map(|(ids, count)| Ingredient {
                variants: ids
                    .iter()
                    .filter(|id| known(id))
                    .map(|id| JeiStack::of(id, *count))
                    .collect(),
                ..Ingredient::default()
            })
            .collect();
        if slots.is_empty() || slots.iter().any(Ingredient::is_empty) {
            continue;
        }
        let mut details = recipe.note.clone();
        let mut outputs = Vec::new();
        for (id, count, chance) in &recipe.outputs {
            if known(id) {
                if *chance < 1.0 {
                    details.push_str(&format!(" #{} {:.0}%", outputs.len() + 1, chance * 100.0));
                }
                outputs.push(JeiStack::of(id, *count));
            }
        }
        if outputs.is_empty() {
            continue;
        }
        let kind = Id::parse(recipe.kind);
        index.insert(JeiRecipe {
            id: Id::parse(&format!("{}:tachyon/{n}", kind.namespace())),
            category: Category::Modded(kind.clone()),
            kind,
            shape: Shape::Inputs(slots),
            outputs,
            cook_ticks: Some(recipe.ticks.round() as u32),
            experience: None,
            special: false,
            source: Source::Machine(details),
        });
    }
}

#[test]
fn machine_sides_are_searchable_with_counts_alternatives_and_chances() {
    let mut index = RecipeIndex::new();
    add(
        &mut index,
        &[MachineRecipe {
            kind: "kinetica:mixing",
            inputs: vec![(
                vec![
                    "minecraft:iron_ingot".into(),
                    "minecraft:copper_ingot".into(),
                ],
                2,
            )],
            outputs: vec![("kinetica:bronze_ingot".into(), 3, 0.5)],
            ticks: 40.0,
            note: String::new(),
        }],
        |_| true,
    );
    index.rebuild();
    let result = index.recipes_for(&Id::parse("kinetica:bronze_ingot"));
    let recipe = result[0].1[0];
    assert_eq!(recipe.inputs()[0].variants[1].count, 2);
    assert_eq!(recipe.outputs[0].count, 3);
    assert!(super::note(recipe).contains("50%"));
    assert_eq!(
        index.uses_of(&Id::parse("minecraft:copper_ingot"))[0].1[0].id,
        recipe.id
    );
}
