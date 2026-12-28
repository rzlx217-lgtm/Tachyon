use super::*;

#[test]
fn a_folder_without_prepared_files_is_named_before_loading() {
    let root = std::env::temp_dir().join(format!("horizon-unprepared-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let unprepared = root.join(".local/horizon-client/26.3");
    let missing = missing_resources(&unprepared, None).expect("no manifest is reported");
    assert!(missing.contains("horizon-resources.json"), "{missing}");
    assert!(missing.contains("horizon-unprepared-"), "{missing}");
    assert!(missing.contains("horizon-prepare --prepare"), "{missing}");
    // No hook: no site, no launcher.
    assert!(!missing.contains("playhorizon"), "{missing}");
    assert!(!missing.contains("launcher"), "{missing}");
    let get = horizon_hooks::GetTheGame {
        address: "https://example.org/get",
        title: "",
        paragraphs: &[],
        button: "",
    };
    let missing = missing_resources(&unprepared, Some(get)).expect("no manifest is reported");
    assert!(
        missing.contains("launcher: download it at https://example.org/get"),
        "{missing}"
    );
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("horizon-resources.json"), "{}").unwrap();
    assert_eq!(missing_resources(&root, None), None);

    // A killed export leaves an empty file behind; the error names it
    // instead of serde's "expected value at line 1 column 1".
    std::fs::write(root.join("gameplay-facts.json"), "").unwrap();
    let damaged = missing_resources(&root, None).expect("an empty prepared file is reported");
    assert!(damaged.contains("gameplay-facts.json"), "{damaged}");
    assert!(damaged.contains("damaged"), "{damaged}");
    std::fs::write(root.join("gameplay-facts.json"), "{}").unwrap();
    assert_eq!(missing_resources(&root, None), None);

    std::fs::write(root.join("horizon-resources.json"), " \n").unwrap();
    let damaged = missing_resources(&root, None).expect("an empty manifest is reported");
    assert!(damaged.contains("horizon-resources.json"), "{damaged}");
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn gecko_startup_uses_the_winner_and_skips_invalid_documents() {
    let root = std::env::temp_dir().join(format!("horizon-gecko-startup-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let prepared = root.join("prepared");
    let source = root.join("source");
    let resource = "assets/create/animations/entity/kart.animation.json";
    let prepared_file = prepared.join(resource);
    let source_file = source.join(resource);
    std::fs::create_dir_all(prepared_file.parent().unwrap()).unwrap();
    std::fs::create_dir_all(source_file.parent().unwrap()).unwrap();
    std::fs::write(
        &prepared_file,
        r#"{"format_version":"1.8.0","animations":{"prepared":{"bones":{}}}}"#,
    )
    .unwrap();
    std::fs::write(
        &source_file,
        r#"{"format_version":"1.8.0","animations":{"active":{"bones":{}}}}"#,
    )
    .unwrap();
    let resources = horizon_assets::resource_source::ResourceRoot::new(
        prepared.clone(),
        root.join("cache"),
        horizon_assets::resource_source::ResourceSource::directory(source.clone()),
    );
    let loaded = resource_loader::load_gecko_animations(&resources).unwrap();
    assert!(loaded[resource].contains_key("active"));
    assert!(!loaded[resource].contains_key("prepared"));

    let invalid_resource = "assets/create/animations/entity/broken.animation.json";
    let lower_priority = prepared.join(invalid_resource);
    let invalid = source.join(invalid_resource);
    std::fs::create_dir_all(lower_priority.parent().unwrap()).unwrap();
    std::fs::write(
        &lower_priority,
        r#"{"format_version":"1.8.0","animations":{"fallback":{"bones":{}}}}"#,
    )
    .unwrap();
    std::fs::create_dir_all(invalid.parent().unwrap()).unwrap();
    std::fs::write(
        &invalid,
        r#"{"format_version":"1.8.0","animations":{"bad":{"bones":{"arm":{"rotation":{"0":{"easing":"easeOutQuad","vector":[0,0,0]}}}}}}}"#,
    )
    .unwrap();
    let loaded = resource_loader::load_gecko_animations(&resources).unwrap();
    assert!(loaded.contains_key(resource));
    assert!(!loaded.contains_key(invalid_resource));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn worker_prepares_owned_models_and_inventory_before_handoff() {
    let root = std::env::temp_dir().join(format!("horizon-startup-cpu-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("entity-models.json"),
        r#"{
        "minecraft:end_crystal#main": {}, "minecraft:ender_dragon#main": {},
        "minecraft:arrow#main": {}, "minecraft:trident#main": {},
        "minecraft:armor_stand#main": {}, "minecraft:cushion#main": {},
        "minecraft:leash_knot#main": {}, "minecraft:wind_charge#main": {},
        "minecraft:shulker_bullet#main": {}, "minecraft:wither_skull#main": {},
        "minecraft:evoker_fangs#main": {}, "minecraft:standing_banner#main": {},
        "minecraft:standing_banner#flag": {}
    }"#,
    )
    .unwrap();
    std::fs::write(
        root.join("creative-tabs.json"),
        r#"[{
        "id":"minecraft:building_blocks", "items":["minecraft:stone"]
    }]"#,
    )
    .unwrap();
    let animation = root.join("assets/create/animations/entity/kart.animation.json");
    std::fs::create_dir_all(animation.parent().unwrap()).unwrap();
    std::fs::write(
        animation,
        r#"{
        "format_version":"1.8.0",
        "geckolib_format_version":2,
        "animations":{"idle":{"animation_length":1,"bones":{
            "arm":{"rotation":{"0":[0,0,0],"1":[0,90,0]}}
        }}}
    }"#,
    )
    .unwrap();
    let worker_root = root.clone();
    let prepared = std::thread::spawn(move || {
        GameCpuResources::load(
            &horizon_assets::resource_source::ResourceRoot::directory(worker_root),
            None,
        )
        .map_err(|error| error.to_string())
    })
    .join()
    .unwrap()
    .unwrap();
    std::fs::remove_dir_all(&root).unwrap();
    assert!(prepared.crystal_model.is_some());
    assert!(prepared.cushion_model.is_some());
    let models = &prepared.entity_models;
    assert!(models.leash_knot.is_some() && models.wind_charge.is_some());
    assert!(models.shulker_bullet.is_some() && models.wither_skull.is_some());
    assert!(models.evoker_fangs.is_some() && models.banner.is_some());
    assert!(prepared.dragon_model.is_some());
    assert!(prepared.arrow_model.is_some());
    assert!(prepared.trident_model.is_some());
    assert!(prepared.armor_stand_assets.main.is_some());
    assert_eq!(
        prepared.creative_screen.tabs[0].items[0].item.as_ref(),
        "minecraft:stone"
    );
    let resource = "assets/create/animations/entity/kart.animation.json";
    let clips = prepared
        .gecko_animations
        .get(resource)
        .expect("GeckoLib clips are part of CPU startup resources");
    let mut player = tachyon_mod_support::gecko::AnimationPlayer::new(clips.clone());
    player.play("idle").unwrap();
    assert_eq!(player.sample("arm").unwrap().rotation, [0.0, 0.0, 0.0]);
    player.tick(0.5).unwrap();
    assert_eq!(player.sample("arm").unwrap().rotation, [0.0, 45.0, 0.0]);
    // No documents from the old generation remain available to reload.
    assert!(
        GameCpuResources::load(
            &horizon_assets::resource_source::ResourceRoot::directory(root.clone()),
            None
        )
        .is_err()
    );
}

#[test]
fn curios_world_data_resolves_optional_items_and_applies_the_highest_tag_replacement() {
    use horizon_assets::resource_source::ResourceSource;

    let base_dir = tempfile::tempdir().unwrap();
    let content_dir = tempfile::tempdir().unwrap();
    let pack_dir = tempfile::tempdir().unwrap();
    let definition = "data/example/curios/slots/belt.json";
    let tag = "data/curios/tags/item/belt.json";
    for (dir, path, json) in [
        (base_dir.path(), definition, r#"{"size":1}"#),
        (base_dir.path(), tag, r#"{"values":["minecraft:stone"]}"#),
        (
            content_dir.path(),
            definition,
            r#"{"replace":true,"size":2}"#,
        ),
        (
            content_dir.path(),
            tag,
            r#"{"replace":true,"values":["minecraft:dirt"]}"#,
        ),
        (pack_dir.path(), definition, r#"{"replace":true,"size":1}"#),
        (
            pack_dir.path(),
            tag,
            r#"{"replace":true,"values":[{"id":"example:flag","required":false},{"id":"example:missing","required":false}]}"#,
        ),
    ] {
        let file = dir.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, json).unwrap();
    }
    let base = ResourceSource::directory(base_dir.path().to_path_buf());
    let content = ResourceSource::directory(content_dir.path().to_path_buf());
    let pack = ResourceSource::directory(pack_dir.path().to_path_buf());
    let exists = |id: &str| matches!(id, "minecraft:stone" | "minecraft:dirt" | "example:flag");
    let initial = resource_loader::load_curios_slots([&base], exists).unwrap();
    assert_eq!(initial[0].items, ["minecraft:stone".to_owned()].into());
    let layered = resource_loader::load_curios_slots([&base, &content], exists).unwrap();
    assert_eq!(layered[0].size, 2);
    assert_eq!(layered[0].items, ["minecraft:dirt".to_owned()].into());
    let reloaded = resource_loader::load_curios_slots([&base, &content, &pack], exists).unwrap();
    assert_eq!(reloaded[0].id, "belt");
    assert_eq!(reloaded[0].size, 1);
    assert_eq!(reloaded[0].items, ["example:flag".to_owned()].into());
}

#[test]
fn world_machine_recipes_follow_the_active_pack_stack_and_reload() {
    use horizon_assets::resource_source::ResourceSource;
    use horizon_client::datapack::{DataPack, DataStore};
    use tachyon_mod_support::machines::Recipes;

    let root = tempfile::tempdir().unwrap();
    let pack = |name: &str, input: &str| {
        let dir = root.path().join(name);
        let path = dir.join("data/farmersdelight/recipe/cutting/fruit.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let json = r#"{"type":"farmersdelight:cutting","ingredients":[{"item":"fruit:input"}],
            "tool":[{"type":"farmersdelight:item_ability","action":"knife_dig"},{"tag":"c:tools/knife"}],
            "result":[{"item":{"id":"fruit:slice","count":2}}]}"#;
        std::fs::write(path, json.replace("fruit:input", input)).unwrap();
        DataPack::from_source(name.to_owned(), ResourceSource::directory(dir))
    };
    let content = pack("horizon-content", "fruit:pear");
    let world = pack("world", "fruit:apple");
    let resolve = |packs: &[&DataPack], enabled: bool| {
        let files = DataStore::load(packs).files.into_iter().collect::<Vec<_>>();
        let (recipes, diagnostics) = Recipes::from_resolved_files(&files, |id| {
            id == "farmersdelight" || (enabled && id == "sliceanddice")
        });
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        recipes
    };
    let initial = resolve(&[&content], true);
    assert_eq!(initial.cut("fruit").unwrap().input(), "fruit:pear");
    let reloaded = resolve(&[&content, &world], true);
    assert_eq!(reloaded.cut_count(), 1);
    assert_eq!(reloaded.cut("fruit").unwrap().input(), "fruit:apple");
    assert_eq!(resolve(&[&content, &world], false).cut_count(), 0);
    assert_eq!(
        resolve(&[&content], true).cut("fruit").unwrap().input(),
        "fruit:pear"
    );
}
