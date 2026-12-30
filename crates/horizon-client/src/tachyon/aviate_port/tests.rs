use super::*;
use horizon_assets::blockstate::{
    BlockStateDefinition,
    bind::{Properties, PropertySchema, PropertyValues, SelectedModels},
};

#[test]
fn failed_publish_restores_existing_content() {
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join(ID);
    let work = tmp.path().join("staging");
    fs::create_dir(&target).unwrap();
    let manifest = target.join("horizon-mod.toml");
    fs::write(&manifest, b"old").unwrap();
    assert!(publish(&work, &target).is_err());
    assert_eq!(fs::read(&manifest).unwrap(), b"old");
    fs::create_dir_all(work.join("carry")).unwrap();
    fs::write(work.join("carry/horizon-mod.toml"), b"new").unwrap();
    publish(&work, &target).unwrap();
    assert_eq!(fs::read(&manifest).unwrap(), b"new");
    assert!(!tmp.path().join(".tachyon-aviate-backup").exists());
}

#[test]
fn no_replace_of_unmanaged_directory_or_pending_backup() {
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join(ID);
    let work = tmp.path().join("staging");
    fs::create_dir(&target).unwrap();
    fs::create_dir_all(work.join("carry")).unwrap();
    fs::write(target.join("notes"), b"keep").unwrap();
    assert!(publish(&work, &target).is_err());
    fs::write(target.join("horizon-mod.toml"), b"old").unwrap();
    fs::create_dir(tmp.path().join(".tachyon-aviate-backup")).unwrap();
    assert!(publish(&work, &target).is_err());
    assert_eq!(fs::read(target.join("notes")).unwrap(), b"keep");
}

#[test]
fn seat_lift_and_wing_thickness_change_the_shape() {
    let mut seat = json!({});
    shapes::apply("pilot_seat", &mut seat);
    let values = &seat["shapes"]["values"];
    assert_eq!(values.as_object().unwrap().len(), 28);
    assert_eq!(values["north,2"][0][1], 0.0);
    assert_eq!(values["south,6"][0][1], 0.5);
    assert_eq!(values["east,0"][0][1], -0.25);
    let mut wing = json!({});
    shapes::apply("symmetric_wing", &mut wing);
    assert_eq!(
        wing["shapes"]["values"]["z,7"][0],
        json!([0., 0., 0.0625, 1., 1., 0.9375])
    );
}

fn bind_states(dir: &Path, block: &horizon_mod_package::content::Block) -> usize {
    let id = block.id.strip_prefix("create_aviate:").unwrap();
    let mut schema = PropertySchema::new();
    let mut states = vec![Properties::new()];
    for (key, prop) in &block.state_properties {
        let choices = prop.values();
        let mut next = Vec::new();
        for state in &states {
            for choice in &choices {
                let mut current = state.clone();
                current.insert(key.clone(), (*choice).to_owned());
                next.push(current);
            }
        }
        states = next;
        schema.insert(
            key.clone(),
            PropertyValues::Named(choices.into_iter().map(str::to_owned).collect()),
        );
    }
    let text = fs::read_to_string(dir.join(ASSETS).join(format!("blockstates/{id}.json"))).unwrap();
    let model = BlockStateDefinition::from_json(&text).unwrap_or_else(|e| panic!("{id}: {e:?}"));
    let selected = model
        .bind(&schema, &states)
        .unwrap_or_else(|e| panic!("{id}: {e:?}"));
    for (state, selection) in states.iter().zip(&selected) {
        assert!(
            match selection {
                Some(SelectedModels::Variant(_)) => true,
                Some(SelectedModels::Multipart(parts)) => !parts.is_empty(),
                None => false,
            },
            "{id}: {state:?}"
        );
    }
    states.len()
}

fn verify(dir: &Path) {
    let manifest = Package::read(dir).unwrap().manifest;
    let content = Content::read(dir, &manifest).unwrap();
    assert_eq!(content.blocks.len(), 416);
    assert_eq!(content.fluids.len(), 4);
    assert_eq!(content.creative_tabs.len(), 1);
    let declared = content
        .blocks
        .iter()
        .filter(|block| block.item)
        .map(|block| block.id.as_str())
        .chain(content.items.iter().map(|item| item.id.as_str()))
        .collect::<BTreeSet<_>>();
    assert_eq!(declared.len(), 495);
    assert!(declared.contains("create_aviate:redstone_starter"));
    assert!(!declared.contains("create_aviate:redstone_motor"));
    assert!(!declared.contains("create_aviate:rangefinder_sprite"));
    let models = ids(&dir.join(ASSETS).join("items")).unwrap();
    assert_eq!(models.len(), declared.len());
    for id in declared {
        assert!(
            models.contains(id.strip_prefix("create_aviate:").unwrap()),
            "{id}"
        );
    }
    for ns in ["copycats", "sable"] {
        for folder in ["data", "assets"] {
            assert!(!dir.join(folder).join(ns).exists());
        }
    }
    let recipes = dir.join(DATA).join("recipe");
    assert_eq!(
        read(&recipes.join("landing_gear.json")).unwrap()["key"]["K"],
        "#c:plates/iron"
    );
    assert!(!recipes.join("skywriter.json").exists());
    let gun = read(&recipes.join("aircraft_machine_gun.json")).unwrap();
    assert_eq!(
        gun["neoforge:conditions"],
        json!([{"type":"neoforge:mod_loaded","modid":"ritchiesfirearmengine"}])
    );
    let copy = read(&recipes.join("stonecutting/copycat_floater.json")).unwrap();
    assert_eq!(copy["result"]["id"], "create_aviate:copycat_floater");
    assert_eq!(copy["neoforge:conditions"][0]["modid"], "copycats");
    let mut count = 0;
    for block in &content.blocks {
        if !FLUIDS.contains(&block.id.split_once(':').unwrap().1) {
            count += bind_states(dir, block);
        }
    }
    eprintln!("Aviate: {count} bound non-fluid block states");
}

/// Opt in with the player's unmodified archive. No assets in version control.
#[test]
fn import_local_beta_and_bind_every_state() {
    let Some(jar) = std::env::var_os("TACHYON_AVIATE_JAR") else {
        return;
    };
    let jar = Path::new(&jar);
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join(ID);
    let work = tmp.path().join("staging");
    let mut check = horizon_port_pack::check::check(jar, &work).unwrap();
    let wrong = tmp.path().join("wrong.jar");
    fs::write(&wrong, b"unverified").unwrap();
    assert!(install(&work, &wrong, &dir, &mut check).is_err());
    assert!(!dir.exists());
    install(&work, jar, &dir, &mut check).unwrap();
    verify(&dir);
}
