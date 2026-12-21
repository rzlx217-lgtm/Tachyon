//! The recipe index: every recipe from every mod, looked up by output ("R" in JEI) or by
//! input ("U"), with item tags resolved.
//!
//! In the mod, recipes come from the game (`recipes_of_type` for every recipe type), which
//! already holds vanilla's, every other mod's and, after `datapack_sync`, the server's data packs'.

use crate::jei::model::*;
use crate::jei::parse::{self, ParseError};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Default)]
pub struct RecipeIndex {
    recipes: BTreeMap<Id, Recipe>,
    by_output: HashMap<Id, Vec<Id>>,
    by_output_var: HashMap<(Id, String), Vec<Id>>,
    by_input_item: HashMap<Id, Vec<Id>>,
    by_input_var: HashMap<(Id, String), Vec<Id>>,
    by_input_tag: HashMap<Id, Vec<Id>>,
    by_catalyst: HashMap<Id, Vec<Category>>,
    tags: Tags,
    dirty: bool,
    pub errors: Vec<(Id, String)>,
}

#[derive(Default, Clone)]
pub struct Tags {
    direct_items: HashMap<Id, Vec<Id>>,
    nested: HashMap<Id, Vec<Id>>,
    resolved: HashMap<Id, Vec<Id>>,
    item_to_tags: HashMap<Id, Vec<Id>>,
}

impl Tags {
    pub fn add(&mut self, tag: Id, items: Vec<Id>, nested: Vec<Id>, replace: bool) {
        let d = self.direct_items.entry(tag.clone()).or_default();
        let n = self.nested.entry(tag).or_default();
        if replace {
            d.clear();
            n.clear();
        }
        d.extend(items);
        n.extend(nested);
    }

    /// Replaces all tag data with what the server sent.
    pub fn set_all(&mut self, tags: HashMap<Id, Vec<Id>>) {
        self.direct_items = tags;
        self.nested.clear();
        self.resolve();
    }

    pub fn resolve(&mut self) {
        let mut out = HashMap::new();
        for tag in self.direct_items.keys().chain(self.nested.keys()) {
            let mut seen = HashSet::new();
            let mut items = Vec::new();
            self.collect(tag, &mut seen, &mut items);
            let mut dedup = HashSet::new();
            items.retain(|i| dedup.insert(i.clone()));
            out.insert(tag.clone(), items);
        }
        self.item_to_tags.clear();
        for (tag, items) in &out {
            for i in items {
                self.item_to_tags
                    .entry(i.clone())
                    .or_default()
                    .push(tag.clone());
            }
        }
        for v in self.item_to_tags.values_mut() {
            v.sort();
        }
        self.resolved = out;
    }

    fn collect(&self, tag: &Id, seen: &mut HashSet<Id>, out: &mut Vec<Id>) {
        if !seen.insert(tag.clone()) {
            return; // cycle guard
        }
        if let Some(d) = self.direct_items.get(tag) {
            out.extend(d.iter().cloned());
        }
        if let Some(n) = self.nested.get(tag) {
            for t in n {
                self.collect(t, seen, out);
            }
        }
    }

    pub fn items(&self, tag: &Id) -> &[Id] {
        self.resolved.get(tag).map(Vec::as_slice).unwrap_or(&[])
    }
    pub fn tags_of(&self, item: &Id) -> &[Id] {
        self.item_to_tags
            .get(item)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
}

impl RecipeIndex {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.recipes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.recipes.is_empty()
    }
    pub fn tags(&self) -> &Tags {
        &self.tags
    }
    pub fn tags_mut(&mut self) -> &mut Tags {
        self.dirty = true;
        &mut self.tags
    }
    pub fn get(&self, id: &Id) -> Option<&Recipe> {
        self.recipes.get(id)
    }
    pub fn all(&self) -> impl Iterator<Item = &Recipe> {
        self.recipes.values()
    }

    /// Adds or replaces one recipe. A later source for the same id wins, like data packs.
    pub fn insert(&mut self, r: Recipe) {
        self.recipes.insert(r.id.clone(), r);
        self.dirty = true;
    }

    pub fn remove(&mut self, id: &Id) -> bool {
        self.dirty = true;
        self.recipes.remove(id).is_some()
    }

    pub fn insert_json(&mut self, id: &str, json: &str, source: Source) -> Result<(), ParseError> {
        let id = Id::parse(id);
        match parse::parse_recipe(&id, json, source) {
            Ok(r) => {
                self.insert(r);
                Ok(())
            }
            Err(e) => {
                if !matches!(e, ParseError::Skipped(_)) {
                    self.errors.push((id, format!("{e:?}")));
                }
                Err(e)
            }
        }
    }

    /// Runtime sync from the server: `(id, recipe json)` for every recipe the server knows.
    /// Recipes not in the list are dropped (they were removed or disabled server-side),
    /// except ones that the list can't carry (special recipes stay).
    pub fn apply_sync<'a>(
        &mut self,
        recipes: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> usize {
        let mut keep = HashSet::new();
        let mut n = 0;
        for (id, json) in recipes {
            keep.insert(Id::parse(id));
            if self.insert_json(id, json, Source::Synced).is_ok() {
                n += 1;
            }
        }
        self.recipes.retain(|id, r| keep.contains(id) || r.special);
        self.dirty = true;
        n
    }

    /// Rebuilds the lookup tables. Cheap enough to run after each sync; called lazily.
    pub fn rebuild(&mut self) {
        if !self.dirty {
            return;
        }
        self.tags.resolve();
        self.by_output.clear();
        self.by_output_var.clear();
        self.by_input_item.clear();
        self.by_input_var.clear();
        self.by_input_tag.clear();
        self.by_catalyst.clear();
        for r in self.recipes.values() {
            for o in &r.outputs {
                push_unique(self.by_output.entry(o.item.clone()).or_default(), &r.id);
                if let Some(c) = &o.components {
                    push_unique(
                        self.by_output_var
                            .entry((o.item.clone(), c.clone()))
                            .or_default(),
                        &r.id,
                    );
                }
            }
            for ing in r.inputs() {
                for i in &ing.items {
                    push_unique(self.by_input_item.entry(i.clone()).or_default(), &r.id);
                }
                for v in &ing.variants {
                    push_unique(self.by_input_item.entry(v.item.clone()).or_default(), &r.id);
                    if let Some(c) = &v.components {
                        push_unique(
                            self.by_input_var
                                .entry((v.item.clone(), c.clone()))
                                .or_default(),
                            &r.id,
                        );
                    }
                }
                for t in &ing.tags {
                    push_unique(self.by_input_tag.entry(t.clone()).or_default(), &r.id);
                }
            }
            if let Some(c) = r.category.catalyst() {
                let v = self.by_catalyst.entry(c).or_default();
                if !v.contains(&r.category) {
                    v.push(r.category.clone());
                }
            }
        }
        self.dirty = false;
    }

    /// JEI "R": recipes that make `item`, grouped by category in tab order.
    /// Call `rebuild()` after changing the index; lookups read the last built tables.
    pub fn recipes_for(&self, item: &Id) -> Vec<(Category, Vec<&Recipe>)> {
        self.recipes_for_variant(item, None)
    }

    pub fn recipes_for_variant(
        &self,
        item: &Id,
        comp: Option<&str>,
    ) -> Vec<(Category, Vec<&Recipe>)> {
        debug_assert!(!self.dirty, "rebuild() the index before lookups");
        if let Some(c) = comp
            && let Some(exact) = self.by_output_var.get(&(item.clone(), c.to_string()))
            && !exact.is_empty()
        {
            return self.group(exact.iter());
        }
        self.group(self.by_output.get(item).into_iter().flatten())
    }

    /// JEI "U": recipes that use `item` as an input (directly or through a tag), plus the
    /// categories the item is the workstation for.
    pub fn uses_of(&self, item: &Id) -> Vec<(Category, Vec<&Recipe>)> {
        self.uses_of_variant(item, None)
    }

    pub fn uses_of_variant(&self, item: &Id, comp: Option<&str>) -> Vec<(Category, Vec<&Recipe>)> {
        debug_assert!(!self.dirty, "rebuild() the index before lookups");
        let mut ids: Vec<&Id> = Vec::new();
        if let Some(c) = comp
            && let Some(exact) = self.by_input_var.get(&(item.clone(), c.to_string()))
            && !exact.is_empty()
        {
            ids.extend(exact.iter());
        } else {
            ids.extend(self.by_input_item.get(item).into_iter().flatten());
        }
        for t in self.tags.tags_of(item) {
            ids.extend(self.by_input_tag.get(t).into_iter().flatten());
        }
        if let Some(cats) = self.by_catalyst.get(item) {
            ids.extend(
                self.recipes
                    .values()
                    .filter(|r| cats.contains(&r.category))
                    .map(|r| &r.id),
            );
        }
        self.group(ids)
    }

    fn group<'a>(
        &'a self,
        ids: impl IntoIterator<Item = &'a Id>,
    ) -> Vec<(Category, Vec<&'a Recipe>)> {
        let mut seen: HashSet<&Id> = HashSet::new();
        let mut map: BTreeMap<&Category, Vec<&Recipe>> = BTreeMap::new();
        for id in ids {
            if !seen.insert(id) {
                continue;
            }
            if let Some(r) = self.recipes.get(id) {
                map.entry(&r.category).or_default().push(r);
            }
        }
        map.into_iter().map(|(c, v)| (c.clone(), v)).collect()
    }

    /// Every concrete item a slot can show (tags expanded), for cycling display.
    pub fn expand(&self, ing: &Ingredient) -> Vec<Id> {
        let mut out = ing.items.clone();
        for t in &ing.tags {
            out.extend(self.tags.items(t).iter().cloned());
        }
        let mut seen = HashSet::new();
        out.retain(|i| seen.insert(i.clone()));
        out
    }
}

fn push_unique(v: &mut Vec<Id>, id: &Id) {
    if !v.contains(id) {
        v.push(id.clone());
    }
}
