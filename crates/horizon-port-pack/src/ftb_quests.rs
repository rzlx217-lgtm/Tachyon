//! A modpack's FTB Quests book (`config/ftbquests/quests/`, SNBT) as a
//! Horizon Quests pack for local use: `config/horizon_quests/quests/` in the
//! game folder, and a content mod holding the item tags that stand for FTB
//! Filter System's "any of these" filters.
//!
//! Ids are FTB's own in lower case, so converting again keeps players'
//! progress. What the quest book has no counterpart for is replaced by the
//! nearest thing it has and listed in the [`Report`].
mod filter;
mod snbt;
mod text;

use crate::carry::renamed_id;
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use text::{is_mark, name_of, plain};

/// The content mod the filters' item tags go in.
pub const TAGS_MOD: &str = "ftb_quest_filters";
/// Where the game looks for a modpack's quests, in its folder.
pub const PACK_FOLDER: &str = "config/horizon_quests/quests";
pub const REPORT_FILE: &str = "ftb-quests-report.json";

/// The files to write, by path under the game folder, and what became of the
/// book.
#[derive(Debug, Default)]
pub struct Converted {
    pub files: BTreeMap<String, String>,
    pub report: Report,
}

#[derive(Debug, Default, Serialize)]
pub struct Report {
    pub chapters: usize,
    pub quests: usize,
    pub tasks: usize,
    pub rewards: usize,
    pub reward_tables: usize,
    pub filter_tags: usize,
    /// Chapter → mod id → how many of its item tasks name that mod's items:
    /// what must be installed for the chapter to be finished.
    pub needs: BTreeMap<String, BTreeMap<String, usize>>,
    pub notes: Vec<Note>,
}

/// Something that did not carry over as it was.
#[derive(Debug, Serialize)]
pub struct Note {
    pub what: &'static str,
    /// The file, and the quest in it.
    pub place: String,
    pub detail: String,
}

/// The quests folder in `path`: an instance, its `config/ftbquests`, or the
/// quests folder itself.
pub fn locate(path: &Path) -> Option<PathBuf> {
    ["", "quests", "config/ftbquests/quests"]
        .iter()
        .map(|folder| path.join(folder))
        .find(|folder| folder.join("chapters").is_dir())
}

/// Writes the files and the report (`ftb-quests-report.json`) under `out`, which must not hold a quest pack yet: a
/// chapter left from an earlier one would load beside these.
pub fn write(out: &Path, converted: &Converted) -> Result<(), String> {
    let pack = out.join(PACK_FOLDER);
    if pack.exists() {
        return Err(format!(
            "{} already exists: use a new folder",
            pack.display()
        ));
    }
    for (name, text) in &converted.files {
        let path = out.join(name);
        let parent = path.parent().unwrap_or(out);
        fs::create_dir_all(parent)
            .and_then(|()| fs::write(&path, text))
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let report = serde_json::to_string_pretty(&converted.report).map_err(|e| e.to_string())?;
    let path = out.join(REPORT_FILE);
    fs::write(&path, report).map_err(|e| format!("{}: {e}", path.display()))
}

/// Converts the book in `quests`, its texts in language `lang` (`en_us` where
/// that has none).
pub fn convert(quests: &Path, lang: &str) -> Result<Converted, String> {
    let settings = match quests.join("data.snbt") {
        file if file.is_file() => read(&file)?,
        _ => Value::Null,
    };
    let mut texts = language(quests, "en_us")?;
    if lang != "en_us" {
        let wanted = language(quests, lang)?;
        if wanted.is_empty() {
            return Err(format!("the quests have no language `{lang}`"));
        }
        texts.extend(wanted);
    }
    let mut converter = Converter {
        texts,
        consume: flag(&settings, "default_consume_items").unwrap_or(false),
        team: flag(&settings, "default_reward_team").unwrap_or(false),
        ..Converter::default()
    };
    converter.book(quests, &settings)?;
    Ok(converter.done)
}

/// A reward table as its entries converted, before any reward uses it.
struct Table {
    entries: Vec<Value>,
}

#[derive(Default)]
struct Converter {
    texts: Map<String, Value>,
    consume: bool,
    team: bool,
    tables: BTreeMap<String, Table>,
    /// A quest's or task's id → the chapter and quest it is.
    owners: BTreeMap<String, (String, String)>,
    tags: BTreeMap<String, Vec<String>>,
    done: Converted,
}

/// A chapter file: its id in the new pack, and what it holds.
struct Source {
    id: String,
    chapter: Value,
}

impl Converter {
    fn note(&mut self, what: &'static str, place: &str, detail: impl Into<String>) {
        self.done.report.notes.push(Note {
            what,
            place: place.to_owned(),
            detail: detail.into(),
        });
    }

    fn file(&mut self, name: String, value: &Value) {
        self.done.files.insert(name, format!("{value:#}\n"));
    }

    /// The text `<kind>.<ID>.<name>` of the language file, else the one older
    /// packs keep in the object itself as `inline`. One entry per line.
    fn lines(&self, kind: &str, object: &Value, name: &str, inline: &str) -> Vec<String> {
        let id = string(object, "id").unwrap_or_default();
        let found = self
            .texts
            .get(&format!("{kind}.{id}.{name}"))
            .or_else(|| object.get(inline));
        let parts = match found {
            Some(Value::String(text)) => vec![text.as_str()],
            Some(Value::Array(parts)) => parts.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        parts
            .iter()
            .flat_map(|part| part.split('\n'))
            .filter(|line| !is_mark(line))
            .map(plain)
            .collect()
    }

    fn line(&self, kind: &str, object: &Value, name: &str, inline: &str) -> Option<String> {
        let text = self.lines(kind, object, name, inline).join(" ");
        (!text.trim().is_empty()).then(|| text.trim().to_owned())
    }

    fn book(&mut self, quests: &Path, settings: &Value) -> Result<(), String> {
        for file in snbt_files(&quests.join("reward_tables"))? {
            self.read_table(&read(&file)?, &file_name(&file));
        }
        let groups = match quests.join("chapter_groups.snbt") {
            file if file.is_file() => read(&file)?,
            _ => Value::Null,
        };
        let groups = list(&groups, "chapter_groups");
        let mut sources = Vec::new();
        for file in snbt_files(&quests.join("chapters"))? {
            let chapter = read(&file)?;
            sources.push(Source {
                id: chapter_id(&file, &sources),
                chapter,
            });
        }
        // As the book lists them: the chapters of no group first, then group
        // by group.
        let group_rank = |chapter: &Value| {
            let group = string(chapter, "group").unwrap_or_default();
            groups
                .iter()
                .position(|g| string(g, "id") == Some(group))
                .map_or(0, |at| at + 1)
        };
        sources.sort_by_key(|s| (group_rank(&s.chapter), whole(&s.chapter, "order_index")));

        for Source { id, chapter } in &sources {
            for (q, quest) in list(chapter, "quests").iter().enumerate() {
                let owner = (id.clone(), child_id(quest, "q", q));
                for task in list(quest, "tasks") {
                    if let Some(task) = string(task, "id") {
                        self.owners.insert(task.to_lowercase(), owner.clone());
                    }
                }
                self.owners.insert(owner.1.clone(), owner);
            }
        }
        for (order, source) in sources.iter().enumerate() {
            let known = group_rank(&source.chapter) > 0;
            let value = self.chapter(source, order + 1, known);
            let name = format!("{PACK_FOLDER}/chapters/{:02}_{}.json", order + 1, source.id);
            self.file(name, &value);
        }

        for (id, table) in std::mem::take(&mut self.tables) {
            let value = json!({ "id": id, "entries": table.entries });
            self.file(format!("{PACK_FOLDER}/reward_tables/{id}.json"), &value);
            self.done.report.reward_tables += 1;
        }
        let groups: Vec<Value> = groups
            .iter()
            .filter_map(|group| {
                let id = string(group, "id")?.to_lowercase();
                let title = self.line("chapter_group", group, "title", "title");
                Some(json!({ "id": id, "title": title.unwrap_or_else(|| id.clone()) }))
            })
            .collect();
        let mut pack = json!({
            "version": 1,
            "progression": progression(settings).unwrap_or("linear"),
            "default_shape": shape(string(settings, "default_quest_shape").unwrap_or("circle")),
            "auto_claim_rewards": string(settings, "default_autoclaim_rewards")
                .is_some_and(|auto| !matches!(auto, "disabled" | "default")),
            "groups": groups,
        });
        if let Some(delay) = whole(settings, "detection_delay").filter(|delay| *delay > 0) {
            pack["detection_delay"] = json!(delay.min(200));
        }
        self.file(format!("{PACK_FOLDER}/quests.json"), &pack);
        self.write_tags();
        Ok(())
    }

    fn chapter(&mut self, source: &Source, order: usize, known_group: bool) -> Value {
        let Source { id, chapter } = source;
        let title = self
            .line("chapter", chapter, "title", "title")
            .unwrap_or_else(|| name_of(id));
        let mut out = json!({ "id": id, "title": title, "order": order });
        if let Some(subtitle) = self.line("chapter", chapter, "chapter_subtitle", "subtitle") {
            out["subtitle"] = json!(subtitle);
        }
        if let Some(icon) = icon(chapter) {
            out["icon"] = json!(icon);
        }
        if let Some(group) = string(chapter, "group").filter(|_| known_group) {
            out["group"] = json!(group.to_lowercase());
        }
        if let Some(progression) = progression(chapter) {
            out["progression"] = json!(progression);
        }
        if let Some(name) = string(chapter, "default_quest_shape").filter(|s| !s.is_empty()) {
            out["default_shape"] = json!(shape(name));
        }
        if let Some(size) = number(chapter, "default_quest_size").filter(|size| *size > 0.0) {
            out["default_size"] = json!(size);
        }
        if flag(chapter, "always_invisible") == Some(true) {
            out["hidden"] = json!(true);
        }
        for (key, what) in [
            ("images", "a picture on the chapter's canvas is left out"),
            (
                "quest_links",
                "a link to another chapter's quest is left out",
            ),
        ] {
            for part in list(chapter, key) {
                let detail = string(part, "image").or_else(|| string(part, "linked_quest"));
                self.note(what, id, detail.unwrap_or_default());
            }
        }
        let quests: Vec<Value> = list(chapter, "quests")
            .iter()
            .enumerate()
            .map(|(q, quest)| self.quest(id, chapter, q, quest))
            .collect();
        out["quests"] = json!(quests);
        self.done.report.chapters += 1;
        out
    }

    fn quest(&mut self, chapter_id: &str, chapter: &Value, q: usize, quest: &Value) -> Value {
        let id = child_id(quest, "q", q);
        let place = format!("{chapter_id} > {id}");
        let consume = flag(chapter, "consume_items").unwrap_or(self.consume);

        // What stands for the quest when it has no title or icon of its own:
        // its first task.
        let mut first = (None, None);
        let mut tasks = Vec::new();
        for (t, task) in list(quest, "tasks").iter().enumerate() {
            if let Some((value, face)) = self.task(chapter_id, &place, t, task, consume) {
                if tasks.is_empty() {
                    let title = value["title"].as_str().map(str::to_owned);
                    first = (title.or_else(|| face.as_deref().map(name_of)), face);
                }
                tasks.push(value);
            }
        }
        let mut rewards = Vec::new();
        for (r, reward) in list(quest, "rewards").iter().enumerate() {
            rewards.extend(self.quest_reward(&place, r, reward));
        }
        self.done.report.quests += 1;
        self.done.report.tasks += tasks.len();
        self.done.report.rewards += rewards.len();

        let (first_name, first_item) = first;
        let title = self
            .line("quest", quest, "title", "title")
            .or(first_name)
            .unwrap_or_else(|| id.clone());
        let mut out = json!({
            "id": id,
            "title": title,
            "x": number(quest, "x").unwrap_or(0.0),
            "y": number(quest, "y").unwrap_or(0.0),
        });
        if let Some(subtitle) = self.line("quest", quest, "quest_subtitle", "subtitle") {
            out["subtitle"] = json!(subtitle);
        }
        let description = self.lines("quest", quest, "quest_desc", "description");
        if description.iter().any(|line| !line.is_empty()) {
            out["description"] = json!(description);
        }
        if let Some(icon) = icon(quest).or(first_item.filter(|id| !id.starts_with('#'))) {
            out["icon"] = json!(icon);
        }
        if let Some(name) = string(quest, "shape").filter(|s| !s.is_empty()) {
            out["shape"] = json!(shape(name));
        }
        if let Some(size) = number(quest, "size").filter(|size| *size > 0.0) {
            out["size"] = json!(size);
        }
        self.dependencies(&place, chapter_id, &id, quest, &mut out);
        let hides = |key: &str, of_chapter: &str| {
            flag(quest, key)
                .or_else(|| flag(chapter, of_chapter))
                .unwrap_or(false)
        };
        if flag(quest, "invisible") == Some(true) {
            out["visibility"] = json!("secret");
        } else if hides("hide_until_deps_complete", "hide_quest_until_deps_complete") {
            out["visibility"] = json!("until_deps_complete");
        } else if hides("hide_until_deps_visible", "hide_quest_until_deps_visible") {
            out["visibility"] = json!("until_deps_visible");
        }
        for (key, name) in [
            ("optional", "optional"),
            ("require_sequential_tasks", "sequential_tasks"),
        ] {
            if flag(quest, key) == Some(true) {
                out[name] = json!(true);
            }
        }
        if flag(quest, "can_repeat") == Some(true) {
            // The book refuses a repeat that costs nothing.
            let costs = |task: &Value| {
                matches!(task["type"].as_str(), Some("checkmark" | "kill"))
                    || task["consume"] == json!(true)
            };
            if tasks.iter().any(costs) {
                out["repeatable"] = json!(true);
                if let Some(wait) = whole(quest, "repeat_cooldown").filter(|wait| *wait > 0) {
                    out["repeat_cooldown"] = json!(wait);
                }
            } else {
                self.note(
                    "a repeatable quest that uses nothing up is done once",
                    &place,
                    "",
                );
            }
        }
        out["tasks"] = json!(tasks);
        out["rewards"] = json!(rewards);
        out
    }

    fn dependencies(
        &mut self,
        place: &str,
        chapter: &str,
        own: &str,
        quest: &Value,
        out: &mut Value,
    ) {
        let mut needed = Vec::new();
        for dependency in list(quest, "dependencies").iter().filter_map(Value::as_str) {
            match self.owners.get(&dependency.to_lowercase()) {
                Some((of, quest)) if of != chapter || quest != own => {
                    let name = if of == chapter {
                        quest.clone()
                    } else {
                        format!("{of}/{quest}")
                    };
                    if !needed.contains(&name) {
                        needed.push(name);
                    }
                }
                _ => self.note(
                    "a dependency on no quest of the book is left out",
                    place,
                    dependency,
                ),
            }
        }
        let min = whole(quest, "min_required_dependencies").unwrap_or(0);
        if min > 0 && !needed.is_empty() {
            out["min_required"] = json!(min.min(needed.len() as i64));
        }
        if let Some(mode) = string(quest, "dependency_requirement")
            .filter(|mode| matches!(*mode, "one_completed" | "all_started" | "one_started"))
        {
            out["dependency_mode"] = json!(mode);
        }
        if !needed.is_empty() {
            out["dependencies"] = json!(needed);
        }
    }

    /// The task, and the id that stands for it (an item's, an entity's). None
    /// for an optional task: the book has none, and it must not hold the
    /// quest back.
    fn task(
        &mut self,
        chapter: &str,
        place: &str,
        t: usize,
        task: &Value,
        consume: bool,
    ) -> Option<(Value, Option<String>)> {
        let id = child_id(task, "t", t);
        let kind = string(task, "type").unwrap_or("item");
        if flag(task, "optional_task") == Some(true) {
            self.note("an optional task is left out", place, kind);
            return None;
        }
        let title = self.line("task", task, "title", "title");
        let named = |key: &str| string(task, key).and_then(resource_id);
        let count = |key: &str| whole(task, key).unwrap_or(1).clamp(1, i64::from(u32::MAX));
        let mut face = None;
        let found = match kind {
            "item" => {
                let item = self.item_match(chapter, place, &id, task.get("item"));
                item.map(|(item, shown)| {
                    face = Some(shown);
                    let consume = flag(task, "consume_items").unwrap_or(consume);
                    json!({ "type": "item", "item": item, "count": count("count"), "consume": consume })
                })
            }
            "checkmark" => Some(json!({ "type": "checkmark" })),
            "kill" => named("entity").map(|entity| {
                face = Some(entity.clone());
                json!({ "type": "kill", "entity": entity, "count": count("value") })
            }),
            "xp" if flag(task, "points") != Some(true) => {
                Some(json!({ "type": "xp_levels", "levels": count("value") }))
            }
            "dimension" | "advancement" => named(kind).map(|what| {
                face = Some(what.clone());
                let mut value = json!({ "type": kind });
                value[kind] = json!(what);
                value
            }),
            // A tag of structures is not something the book can ask for; packs
            // use one named like its structure.
            "structure" => string(task, kind)
                .and_then(|id| resource_id(id.trim_start_matches('#')))
                .map(|structure| {
                    if string(task, kind).is_some_and(|id| id.starts_with('#')) {
                        self.note(
                            "a structure tag is taken for the structure of its name",
                            place,
                            &structure,
                        );
                    }
                    face = Some(structure.clone());
                    json!({ "type": "structure", "structure": structure })
                }),
            "location" => corners(task).map(|(from, to)| {
                let mut value = json!({ "type": "location", "from": from, "to": to });
                let anywhere = flag(task, "ignore_dimension") == Some(true);
                if let Some(dimension) = named("dimension").filter(|_| !anywhere) {
                    value["dimension"] = json!(dimension);
                }
                value
            }),
            _ => None,
        };
        let mut value = found.unwrap_or_else(|| {
            let target = ["to_observe", "biome", "fluid", "stat", "stage", "entity"];
            face = target.iter().find_map(|key| named(key));
            let detail = format!("{kind} {}", face.as_deref().unwrap_or_default());
            self.note(
                "a task the book cannot check is a checkmark",
                place,
                detail.trim_end(),
            );
            json!({ "type": "checkmark" })
        });
        let bare = value["type"] == "checkmark";
        value["id"] = json!(id);
        if let Some(title) = title.or_else(|| face.as_deref().filter(|_| bare).map(name_of)) {
            value["title"] = json!(title);
        }
        Some((value, face))
    }

    /// What an item task asks for, as an id or a `#tag`, and an id to show.
    /// None when it asks for something a tag cannot say.
    fn item_match(
        &mut self,
        chapter: &str,
        place: &str,
        task: &str,
        item: Option<&Value>,
    ) -> Option<(String, String)> {
        let item = item?;
        let accepted = match component(item, "ftbfiltersystem:filter").and_then(Value::as_str) {
            Some(filter) => filter::any_of(filter)?,
            None => vec![item_id(item)?],
        };
        let accepted: Vec<String> = accepted
            .iter()
            .map(|id| match id.strip_prefix('#') {
                Some(tag) => resource_id(tag).map(|tag| format!("#{tag}")),
                None => resource_id(id).map(|id| renamed_id(&id).to_owned()),
            })
            .collect::<Option<_>>()?;
        let needs = self
            .done
            .report
            .needs
            .entry(chapter.to_owned())
            .or_default();
        let mods: BTreeSet<&str> = accepted
            .iter()
            .filter(|id| !id.starts_with('#'))
            .filter_map(|id| id.split_once(':'))
            .map(|(namespace, _)| namespace)
            .collect();
        for namespace in mods {
            *needs.entry(namespace.to_owned()).or_default() += 1;
        }
        if component(item, "ftbfiltersystem:filter").is_none() && has_components(item) {
            self.note(
                "an item is asked for without its components",
                place,
                &accepted[0],
            );
        }
        let shown = accepted
            .iter()
            .find(|id| !id.starts_with('#'))
            .unwrap_or(&accepted[0])
            .clone();
        if let [only] = accepted.as_slice() {
            return Some((only.clone(), shown));
        }
        self.tags.insert(task.to_owned(), accepted);
        Some((format!("#{TAGS_MOD}:{task}"), shown))
    }

    /// The rewards a quest's reward becomes: a table that gives everything
    /// gives each of its entries.
    fn quest_reward(&mut self, place: &str, r: usize, reward: &Value) -> Vec<Value> {
        let id = child_id(reward, "r", r);
        let auto = match string(reward, "auto") {
            Some("disabled") => Some("disabled"),
            Some("enabled" | "no_toast" | "invisible") => Some("enabled"),
            _ => None,
        };
        let team = flag(reward, "team_reward").unwrap_or(self.team);
        let title = self.line("reward", reward, "title", "title");
        let finish = |mut value: Value, id: String| {
            value["id"] = json!(id);
            if let Some(auto) = auto {
                value["auto_claim"] = json!(auto);
            }
            if team {
                value["team"] = json!(true);
            }
            if let Some(title) = &title {
                value["title"] = json!(title);
            }
            value
        };
        let kind = string(reward, "type").unwrap_or("item");
        if !matches!(kind, "random" | "loot" | "choice" | "all_table") {
            let given = self.reward(place, reward);
            return given.map(|value| finish(value, id)).into_iter().collect();
        }
        let table = match reward.get("table_id") {
            // The same 64 bits the table's own id writes in hex.
            Some(Value::Number(n)) => n.as_i64().map(|n| format!("{n:016x}")),
            Some(Value::String(id)) => Some(id.to_lowercase()),
            _ => None,
        };
        let Some((name, table)) = table.and_then(|id| self.tables.get_key_value(&id)) else {
            self.note(
                "a reward from an unknown or empty table is left out",
                place,
                kind,
            );
            return Vec::new();
        };
        if kind == "all_table" {
            let entries = table.entries.iter().enumerate();
            return entries
                .map(|(e, entry)| {
                    let mut value = entry.clone();
                    if let Some(fields) = value.as_object_mut() {
                        fields.remove("weight");
                    }
                    finish(value, format!("{id}_{e}"))
                })
                .collect();
        }
        let kind = if kind == "choice" { "choice" } else { "random" };
        vec![finish(json!({ "type": kind, "table": name }), id)]
    }

    /// What a reward gives, tables aside. None (and a note) for what the book
    /// cannot give.
    fn reward(&mut self, place: &str, reward: &Value) -> Option<Value> {
        let kind = string(reward, "type").unwrap_or("item");
        let above_zero =
            |key: &str| whole(reward, key).filter(|n| (1..=i64::from(u32::MAX)).contains(n));
        let found = match kind {
            "item" => reward.get("item").and_then(|item| {
                let id = item_id(item)?;
                if has_components(item) {
                    self.note("an item is given without its components", place, &id);
                }
                let stack = whole(item, "count").or_else(|| whole(item, "Count"));
                let count = above_zero("count").or(stack).unwrap_or(1).max(1);
                let mut value = json!({ "type": "item", "item": id, "count": count });
                if let Some(bonus) = above_zero("random_bonus") {
                    value["max_count"] = json!(count + bonus);
                }
                Some(value)
            }),
            "xp" => above_zero("xp").map(|points| json!({ "type": "xp", "points": points })),
            "xp_levels" => {
                above_zero("xp_levels").map(|levels| json!({ "type": "xp_levels", "levels": levels }))
            }
            "command" => string(reward, "command")
                .map(|command| command.trim().trim_start_matches('/').replace("{p}", "{player}"))
                .filter(|command| !command.is_empty() && !command.contains(['\n', '\r']))
                .map(|command| json!({ "type": "command", "command": command })),
            "advancement" => string(reward, "advancement").and_then(resource_id).map(|id| {
                json!({ "type": "command", "command": format!("advancement grant {{player}} only {id}") })
            }),
            "toast" => {
                let text = string(reward, "description").map(plain).unwrap_or_default();
                Some(json!({ "type": "toast", "text": text }))
            }
            _ => None,
        };
        if found.is_none() {
            self.note("a reward the book cannot give is left out", place, kind);
        }
        found
    }

    fn read_table(&mut self, table: &Value, file: &str) {
        let Some(id) = string(table, "id").map(str::to_lowercase) else {
            self.note("a reward table without an id is left out", file, "");
            return;
        };
        if whole(table, "loot_size").is_some_and(|size| size > 1) {
            self.note("a table that gives several entries gives one", file, "");
        }
        let mut entries = Vec::new();
        for entry in list(table, "rewards") {
            let Some(mut value) = self.reward(file, entry) else {
                continue;
            };
            // Ours are whole numbers; an entry FTB can draw stays drawable.
            let weight = number(entry, "weight").unwrap_or(1.0);
            if weight != 1.0 {
                value["weight"] = json!((weight.round() as i64).max(i64::from(weight > 0.0)));
            }
            entries.push(value);
        }
        if entries.iter().any(|entry| entry["weight"] != json!(0)) {
            self.tables.insert(id, Table { entries });
        }
    }

    fn write_tags(&mut self) {
        if self.tags.is_empty() {
            return;
        }
        let folder = format!("horizon-mods/{TAGS_MOD}");
        for (task, ids) in std::mem::take(&mut self.tags) {
            // Not required: the pack's mods may not all be installed.
            let values: Vec<Value> = ids
                .iter()
                .map(|id| json!({ "id": id, "required": false }))
                .collect();
            let name = format!("{folder}/data/{TAGS_MOD}/tags/item/{task}.json");
            self.file(name, &json!({ "values": values }));
            self.done.report.filter_tags += 1;
        }
        let manifest = format!(
            "# The item filters of this pack's FTB Quests as item tags, written by horizon-port-pack for local use only.\nid = \"{TAGS_MOD}\"\nname = \"FTB Quests filters\"\nversion = \"1.0.0\"\napi = \"0.2\"\nside = \"both\"\ncapabilities = [\"registries\"]\n"
        );
        self.done
            .files
            .insert(format!("{folder}/horizon-mod.toml"), manifest);
    }
}

fn read(file: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    snbt::parse(&text).map_err(|e| format!("{}: {e}", file.display()))
}

/// The `.snbt` files of `folder` by name; none when there is no such folder.
fn snbt_files(folder: &Path) -> Result<Vec<PathBuf>, String> {
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let entries = fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut files: Vec<PathBuf> = entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "snbt"))
        .collect();
    files.sort();
    Ok(files)
}

/// `lang/<lang>.snbt`, or the files of `lang/<lang>/` in newer versions.
fn language(quests: &Path, lang: &str) -> Result<Map<String, Value>, String> {
    let file = quests.join(format!("lang/{lang}.snbt"));
    let mut files = snbt_files(&quests.join("lang").join(lang))?;
    files.extend(file.is_file().then_some(file));
    let mut texts = Map::new();
    for file in files {
        if let Value::Object(more) = read(&file)? {
            texts.extend(more);
        }
    }
    Ok(texts)
}

fn file_name(file: &Path) -> String {
    let name = file.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// A chapter's id: its file's name, which FTB Quests keeps.
fn chapter_id(file: &Path, earlier: &[Source]) -> String {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let mut id: String = stem
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'a'..='z' | '0'..='9' | '_' | '-' | '.' => c,
            _ => '_',
        })
        .collect();
    while id.is_empty() || earlier.iter().any(|source| source.id == id) {
        id.push('_');
    }
    id
}

/// FTB's own id in lower case, or `<prefix><number>` for an object without.
fn child_id(object: &Value, prefix: &str, at: usize) -> String {
    string(object, "id")
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric()))
        .map_or_else(|| format!("{prefix}{}", at + 1), str::to_lowercase)
}

fn string<'a>(object: &'a Value, key: &str) -> Option<&'a str> {
    object.get(key)?.as_str()
}

fn number(object: &Value, key: &str) -> Option<f64> {
    object.get(key)?.as_f64()
}

fn whole(object: &Value, key: &str) -> Option<i64> {
    let value = object.get(key)?;
    value.as_i64().or_else(|| value.as_f64().map(|n| n as i64))
}

/// A yes or no, which SNBT also writes as `1b`. None for `"default"`.
fn flag(object: &Value, key: &str) -> Option<bool> {
    let value = object.get(key)?;
    value.as_bool().or_else(|| value.as_i64().map(|n| n != 0))
}

fn list<'a>(object: &'a Value, key: &str) -> &'a [Value] {
    object
        .get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn component<'a>(item: &'a Value, id: &str) -> Option<&'a Value> {
    item.get("components")?.get(id)
}

fn has_components(item: &Value) -> bool {
    ["components", "tag"].iter().any(|key| {
        item.get(key)
            .and_then(Value::as_object)
            .is_some_and(|c| !c.is_empty())
    })
}

/// An item stack's id as 26.3 names it. None for the items that only stand
/// for a filter or a picture.
fn item_id(item: &Value) -> Option<String> {
    let id = resource_id(item.as_str().or_else(|| string(item, "id"))?)?;
    let stand_in = [
        "ftbfiltersystem:",
        "itemfilters:",
        "ftbquests:custom_icon",
        "minecraft:air",
    ]
    .iter()
    .any(|prefix| id.starts_with(prefix));
    (!stand_in).then(|| renamed_id(&id).to_owned())
}

fn icon(object: &Value) -> Option<String> {
    object.get("icon").and_then(item_id)
}

/// `apple` as `minecraft:apple`. None when it is no registry id.
fn resource_id(text: &str) -> Option<String> {
    let (namespace, path) = text.split_once(':').unwrap_or(("minecraft", text));
    let fits = |part: &str, more: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| matches!(c, 'a'..='z' | '0'..='9') || more.contains(c))
    };
    (fits(namespace, "_-.") && fits(path, "_-./")).then(|| format!("{namespace}:{path}"))
}

/// The box of a location task, first and last block.
fn corners(task: &Value) -> Option<([i64; 3], [i64; 3])> {
    let three = |key: &str| -> Option<[i64; 3]> {
        let numbers: Vec<i64> = list(task, key).iter().filter_map(Value::as_i64).collect();
        numbers.try_into().ok()
    };
    let (from, size) = (three("position")?, three("size")?);
    Some((
        from,
        std::array::from_fn(|axis| from[axis] + (size[axis] - 1).max(0)),
    ))
}

fn progression(object: &Value) -> Option<&str> {
    string(object, "progression_mode").filter(|mode| matches!(*mode, "linear" | "flexible"))
}

/// The nearest outline the book draws.
fn shape(name: &str) -> &'static str {
    match name {
        "square" | "rsquare" => "square",
        "diamond" => "diamond",
        "hexagon" | "octagon" | "pentagon" | "gear" => "hexagon",
        _ => "circle",
    }
}

#[cfg(test)]
mod tests;
