//! The converted packs are read by the quest book's own loader, so what it
//! would refuse or warn about fails here.
use super::*;
use horizon_quests::{
    hq_model::{
        AutoClaim, DependencyMode, ItemMatch, Quest, QuestFile, RewardKind, Shape, TaskKind,
        Visibility,
    },
    hq_validate::load_dir,
};

const DATA: &str = r#"{
	default_quest_shape: "circle"
	default_reward_team: true
	detection_delay: 40
	progression_mode: "flexible"
	version: 13
}"#;
const GROUPS: &str =
    r#"{ chapter_groups: [ { id: "00000000000000B0" } { id: "00000000000000A0" } ] }"#;
const TABLE: &str = r#"{
	id: "48DA81CB82402CDB"
	rewards: [
		{ count: 8, id: "01", item: { count: 1, id: "minecraft:chain" } }
		{ id: "02", type: "xp", xp: 100, weight: 0.2f }
		{ id: "03", type: "gamestage", stage: "x" }
	]
}"#;
const BASICS: &str = r#"{
	default_quest_shape: ""
	filename: "basics"
	group: "00000000000000A0"
	icon: { id: "create:goggles" }
	id: "0000000000000C01"
	images: [ { image: "create:block/shaft" } ]
	order_index: 1
	quests: [
		{
			id: "00000000000000AA"
			shape: "gear"
			size: 1.5d
			tasks: [{ count: 10L, id: "00000000000000AB", item: { count: 1, id: "create:andesite_alloy" }, type: "item" }]
			rewards: [
				{ exclude_from_claim_all: true, id: "00000000000000AC", table_id: 5249651026717322459L, type: "loot" }
				{ id: "00000000000000AD", table_id: 5249651026717322459L, type: "all_table", auto: "no_toast", team_reward: false }
				{ id: "00000000000000AE", type: "command", command: "/say hi {p}" }
				{ id: "00000000000000AF", type: "random", table_id: 7L }
			]
			x: 1.0d
			y: 0.0d
		}
		{
			dependencies: ["00000000000000AB", "00000000000000DD"]
			hide_until_deps_visible: true
			id: "00000000000000BA"
			tasks: [
				{ id: "00000000000000BB", type: "item", consume_items: true, item: { id: "ftbfiltersystem:smart_filter", components: { "ftbfiltersystem:filter": "or(item(create:cogwheel)item_tag(c:gears))" } } }
				{ id: "00000000000000BC", type: "item", item: { id: "ftbfiltersystem:smart_filter", components: { "ftbfiltersystem:filter": "or(item_tag(c:potions))" } } }
				{ id: "00000000000000BD", type: "item", item: { id: "ftbfiltersystem:smart_filter", components: { "ftbfiltersystem:filter": "not(item(a:b))" } } }
				{ id: "00000000000000BE", type: "observation", observe_type: 0, to_observe: "aeronautics:levitite" }
				{ id: "00000000000000BF", type: "checkmark", optional_task: true }
			]
			x: 3.0d
			y: -0.5d
		}
	]
}"#;
const TRAVEL: &str = r##"{
	group: ""
	id: "0000000000000C02"
	order_index: 9
	quests: [{
		can_repeat: true
		dependencies: ["00000000000000AA", "00000000000000BA"]
		dependency_requirement: "one_completed"
		id: "00000000000000CA"
		min_required_dependencies: 5
		tasks: [
			{ id: "00000000000000CB", type: "structure", structure: "#minecraft:ancient_city" }
			{ id: "00000000000000CC", type: "location", dimension: "minecraft:the_nether", position: [I; 1, 2, 3], size: [I; 4, 1, 4] }
			{ id: "00000000000000CD", type: "xp", value: 5L }
			{ id: "00000000000000CE", type: "advancement", advancement: "create:train", criterion: "" }
		]
		x: 0.0d
		y: 0.0d
	}]
}"##;
const LANG: &str = r#"{
	chapter.0000000000000C01.title: " &8The \\& Basics"
	chapter_group.00000000000000A0.title: "&e&l&nCreate"
	quest.00000000000000AA.quest_desc: ["Make &6alloy&r.\nLots.", "{@pagebreak}", "", "Done"]
	quest.00000000000000BA.title: "Cogs"
	task.00000000000000BE.title: "&bFind it"
}"#;

/// A book in a folder of its own, gone when dropped.
struct Book(PathBuf);

impl Book {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ftb-quests-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let quests = dir.join("config/ftbquests/quests");
        for (file, text) in [
            ("data.snbt", DATA),
            ("chapter_groups.snbt", GROUPS),
            ("reward_tables/loot.snbt", TABLE),
            ("chapters/basics.snbt", BASICS),
            ("chapters/Long Travel.snbt", TRAVEL),
            ("lang/en_us.snbt", LANG),
            (
                "lang/id_id.snbt",
                r#"{ quest.00000000000000BA.title: "Roda gigi" }"#,
            ),
        ] {
            let path = quests.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        Self(dir)
    }

    fn convert(&self, lang: &str) -> Result<Converted, String> {
        convert(&locate(&self.0).unwrap(), lang)
    }
}

impl Drop for Book {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn quest<'a>(file: &'a QuestFile, chapter: &str, id: &str) -> &'a Quest {
    let chapter = file.chapters.iter().find(|c| c.id == chapter).unwrap();
    chapter.quests.iter().find(|q| q.id == id).unwrap()
}

#[test]
fn a_book_loads_in_the_quest_book_as_it_was() {
    let book = Book::new("whole");
    let converted = book.convert("en_us").unwrap();
    let out = book.0.join("out");
    write(&out, &converted).unwrap();
    assert!(write(&out, &converted).is_err(), "never over another pack");
    let loaded = load_dir(&out.join(PACK_FOLDER));
    assert_eq!(loaded.problems, []);
    let file = loaded.file;

    assert_eq!(file.settings.detection_delay, 40);
    assert_eq!(file.settings.default_shape, Shape::Circle);
    assert_eq!(file.settings.groups[1].title, "Create");
    // The chapter of no group comes first, whatever its index.
    let order: Vec<&str> = file.chapters.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(order, ["long_travel", "basics"]);
    assert_eq!(file.chapters[0].title, "Long Travel");
    assert_eq!(file.chapters[1].title, "The & Basics");
    assert_eq!(file.chapters[1].group.as_deref(), Some("00000000000000a0"));

    let alloy = quest(&file, "basics", "00000000000000aa");
    assert_eq!(alloy.title, "Andesite Alloy");
    assert_eq!(alloy.description, ["Make alloy.", "Lots.", "", "Done"]);
    assert_eq!(alloy.shape, Some(Shape::Hexagon));
    assert_eq!(alloy.size, Some(1.5));
    let item = |id: &str, count, consume| TaskKind::Item {
        item: ItemMatch::try_from(id.to_owned()).unwrap(),
        count,
        consume,
    };
    assert_eq!(
        alloy.tasks[0].kind,
        item("create:andesite_alloy", 10, false)
    );
    let given: Vec<(&str, AutoClaim, bool, &RewardKind)> = alloy
        .rewards
        .iter()
        .map(|r| (r.id.as_str(), r.auto_claim, r.team, &r.kind))
        .collect();
    let chains = RewardKind::Item {
        item: "minecraft:iron_chain".into(),
        count: 8,
        max_count: None,
    };
    let table = RewardKind::Random {
        table: "48da81cb82402cdb".into(),
    };
    let say = RewardKind::Command {
        command: "say hi {player}".into(),
    };
    assert_eq!(
        given,
        [
            ("00000000000000ac", AutoClaim::Default, true, &table),
            ("00000000000000ad_0", AutoClaim::Enabled, false, &chains),
            (
                "00000000000000ad_1",
                AutoClaim::Enabled,
                false,
                &RewardKind::Xp { points: 100 }
            ),
            ("00000000000000ae", AutoClaim::Default, true, &say),
        ]
    );
    let weights: Vec<u32> = file.reward_tables[0]
        .entries
        .iter()
        .map(|e| e.weight)
        .collect();
    assert_eq!(weights, [1, 1]);

    let cogs = quest(&file, "basics", "00000000000000ba");
    assert_eq!(cogs.title, "Cogs");
    assert_eq!(cogs.icon.as_deref(), Some("create:cogwheel"));
    assert_eq!(cogs.visibility, Visibility::UntilDepsVisible);
    // A dependency on a task is one on its quest; one on nothing is dropped.
    assert_eq!(cogs.dependencies, ["00000000000000aa"]);
    let kinds: Vec<&TaskKind> = cogs.tasks.iter().map(|t| &t.kind).collect();
    assert_eq!(
        kinds,
        [
            &item("#ftb_quest_filters:00000000000000bb", 1, true),
            &item("#c:potions", 1, false),
            &TaskKind::Checkmark,
            &TaskKind::Checkmark,
        ]
    );
    assert_eq!(cogs.tasks[3].title.as_deref(), Some("Find it"));
    let tag = fs::read_to_string(out.join(
        "horizon-mods/ftb_quest_filters/data/ftb_quest_filters/tags/item/00000000000000bb.json",
    ))
    .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&tag).unwrap(),
        json!({ "values": [
            { "id": "create:cogwheel", "required": false },
            { "id": "#c:gears", "required": false },
        ] })
    );

    let trip = quest(&file, "long_travel", "00000000000000ca");
    assert_eq!(trip.title, "Ancient City");
    assert_eq!(
        trip.dependencies,
        ["basics/00000000000000aa", "basics/00000000000000ba"]
    );
    assert_eq!(trip.dependency_mode, DependencyMode::OneCompleted);
    assert_eq!(trip.min_required, Some(2));
    assert!(
        !trip.repeatable,
        "it would complete again at once, for ever"
    );
    assert_eq!(
        trip.tasks[1].kind,
        TaskKind::Location {
            dimension: Some("minecraft:the_nether".into()),
            from: [1, 2, 3],
            to: [4, 2, 6],
        }
    );
    assert_eq!(trip.tasks[2].kind, TaskKind::XpLevels { levels: 5 });

    // Everything that changed is said.
    let mut notes: Vec<(&str, &str)> = converted
        .report
        .notes
        .iter()
        .map(|note| (note.what, note.detail.as_str()))
        .collect();
    notes.sort();
    assert_eq!(
        notes,
        [
            (
                "a dependency on no quest of the book is left out",
                "00000000000000DD"
            ),
            (
                "a picture on the chapter's canvas is left out",
                "create:block/shaft"
            ),
            ("a repeatable quest that uses nothing up is done once", ""),
            (
                "a reward from an unknown or empty table is left out",
                "random"
            ),
            ("a reward the book cannot give is left out", "gamestage"),
            (
                "a structure tag is taken for the structure of its name",
                "minecraft:ancient_city"
            ),
            ("a task the book cannot check is a checkmark", "item"),
            (
                "a task the book cannot check is a checkmark",
                "observation aeronautics:levitite"
            ),
            ("an optional task is left out", "checkmark"),
        ]
    );
    assert_eq!(
        converted.report.needs["basics"],
        BTreeMap::from([("create".to_owned(), 2)])
    );
}

#[test]
fn another_language_fills_its_gaps_from_english() {
    let book = Book::new("lang");
    let converted = book.convert("id_id").unwrap();
    let basics = &converted.files[&format!("{PACK_FOLDER}/chapters/02_basics.json")];
    assert!(basics.contains("\"Roda gigi\"") && basics.contains("\"The & Basics\""));
    assert!(book.convert("xx_xx").is_err());
}

/// The real pack, from the player's own instance:
/// `FTB_QUESTS=<instance> cargo test -p horizon-port-pack -- --ignored the_players_pack`.
#[test]
#[ignore = "needs a modpack instance in FTB_QUESTS"]
fn the_players_pack_loads_whole() {
    let instance = PathBuf::from(std::env::var_os("FTB_QUESTS").expect("FTB_QUESTS"));
    let converted = convert(&locate(&instance).unwrap(), "en_us").unwrap();
    let out = std::env::temp_dir().join(format!("ftb-quests-real-{}", std::process::id()));
    let _ = fs::remove_dir_all(&out);
    write(&out, &converted).unwrap();
    let loaded = load_dir(&out.join(PACK_FOLDER));
    let _ = fs::remove_dir_all(&out);
    for problem in &loaded.problems {
        println!("{problem}");
    }
    assert_eq!(loaded.errors(), 0);
    assert_eq!(loaded.file.chapters.len(), converted.report.chapters);
}
