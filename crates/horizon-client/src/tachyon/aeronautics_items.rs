//! Non-block registrations from AeroItems and AeroFluidsNeoForge. The content loader
//! owns the liquid block and its bucket, including the bucket's crafting remainder.
use super::{ZipArchive, fs, write_json};
use serde_json::json;
use std::io::{Read, Seek};
use std::path::Path;

pub(super) fn declare(dir: &Path) -> Result<(), String> {
    let registry = dir.join("data/aeronautics/horizon");
    // Old installations have a solid block and a standalone bucket. Both would
    // conflict with registrations synthesized by FluidLook::world_{block,bucket}.
    for file in [
        "block/levitite_blend.json",
        "item/levitite_blend.json",
        "item/levitite_blend_bucket.json",
    ] {
        let path = registry.join(file);
        if let Err(e) = fs::remove_file(&path)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            return Err(format!("{}: {e}", path.display()));
        }
    }
    write_json(
        &registry.join("fluid/levitite_blend.json"),
        &json!({
            "sprite":"aeronautics:block/tachyon_levitite_blend",
            "world":{"tick_delay":25,"drop_off":2,"slope_find_distance":3,
                     "source_conversion":false,"bucket":true}
        }),
    )?;
    // One armour point, leather equip sound, head slot. Keep the mod's own
    // model and avoid dyeing it as if it were an ordinary leather helmet.
    write_json(
        &registry.join("item/aviators_goggles.json"),
        &json!({
            "template":"minecraft:leather_helmet", "max_stack_size":1,
            "components":{
                "minecraft:equippable":{"slot":"head","equip_sound":"minecraft:item.armor.equip_leather",
                    "asset_id":"aeronautics:aviators_goggles"},
                "minecraft:enchantable":{"value":15}
            }
        }),
    )?;
    write_json(
        &dir.join("data/minecraft/tags/item/freeze_immune_wearables.json"),
        &json!({"replace":false,"values":["aeronautics:aviators_goggles"]}),
    )?;
    write_json(
        &dir.join("assets/aeronautics/equipment/aviators_goggles.json"),
        &json!({"layers":{"humanoid":[{"texture":"aeronautics:aviators_goggles"}]}}),
    )?;
    write_json(
        &registry.join("item/end_stone_powder.json"),
        &json!({"template":"minecraft:gunpowder",
                "components":{"aeronautics:levitating":{"drag_fraction":0.85}}}),
    )?;
    write_json(
        &registry.join("item/music_disc_cloud_skipper.json"),
        &json!({"template":"minecraft:music_disc_cat", "max_stack_size":1,"rarity":"rare",
                "components":{"minecraft:jukebox_playable":"aeronautics:cloud_skipper",
                    "aeronautics:levitating":{"drag_fraction":0.93}}}),
    )?;
    write_json(
        &dir.join("data/c/tags/item/music_discs.json"),
        &json!({"replace":false,"values":["aeronautics:music_disc_cloud_skipper"]}),
    )?;
    // Only the jukebox metadata. The sound event resolves through the player's
    // local resource packs, as for any other song in the jukebox registry.
    write_json(
        &dir.join("data/aeronautics/jukebox_song/cloud_skipper.json"),
        &json!({"sound_event":"aeronautics:music_disc.cloud_skipper", "length_in_seconds":225.0,
                "comparator_output":12,"description":{"translate":"jukebox_song.aeronautics.cloud_skipper"}}),
    )
}

pub(super) fn stage_fluid_sprites(textures: &Path) -> Result<(), String> {
    for (name, target) in [
        ("still", "tachyon_levitite_blend"),
        ("flow", "tachyon_levitite_blend_flow"),
    ] {
        for suffix in ["png", "png.mcmeta"] {
            let src = textures.join(format!("fluid/levitite_blend_{name}.{suffix}"));
            if src.is_file() {
                let dst = textures.join(format!("block/{target}.{suffix}"));
                fs::create_dir_all(dst.parent().unwrap()).map_err(|e| e.to_string())?;
                fs::copy(src, &dst).map_err(|e| format!("{}: {e}", dst.display()))?;
            }
        }
    }
    Ok(())
}

/// Restore the 1.21 head layer, liquid sprites and crystal sparkle frames
/// from the user's local archive when carry omitted them on the first import.
pub(super) fn restore<R: Read + Seek>(dir: &Path, zip: &mut ZipArchive<R>) -> Result<(), String> {
    let textures = dir.join("assets/aeronautics/textures");
    let mut frames = Vec::new();
    for src in [
        "models/armor/aviators_goggles_layer_1.png",
        "fluid/levitite_blend_still.png",
        "fluid/levitite_blend_still.png.mcmeta",
        "fluid/levitite_blend_flow.png",
        "fluid/levitite_blend_flow.png.mcmeta",
        "particle/levitite1.png",
        "particle/levitite2.png",
        "particle/levitite3.png",
        "particle/levitite4.png",
        "particle/levitite5.png",
        "particle/levitite6.png",
        "particle/levitite7.png",
        "particle/levitite8.png",
    ] {
        let name = format!("assets/aeronautics/textures/{src}");
        let entry = match zip.by_name(&name) {
            Ok(entry) => entry,
            Err(zip::result::ZipError::FileNotFound) => continue,
            Err(e) => return Err(format!("{name}: {e}")),
        };
        let mut data = Vec::new();
        const LIMIT: u64 = 1024 * 1024;
        entry
            .take(LIMIT + 1)
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        if data.len() as u64 > LIMIT
            || (src.ends_with(".png") && !data.starts_with(b"\x89PNG\r\n\x1a\n"))
        {
            return Err(format!("invalid Aeronautics texture {name}"));
        }
        let dst = textures.join(if src.starts_with("models/") {
            "entity/equipment/humanoid/aviators_goggles.png"
        } else {
            src
        });
        fs::create_dir_all(dst.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::write(&dst, data).map_err(|e| format!("{}: {e}", dst.display()))?;
        if let Some(frame) = src
            .strip_prefix("particle/")
            .and_then(|s| s.strip_suffix(".png"))
        {
            frames.push(format!("aeronautics:{frame}"));
        }
    }
    if frames.len() == 8 {
        write_json(
            &dir.join("assets/aeronautics/particles/levitite_sparkle.json"),
            &json!({"textures":frames}),
        )?;
    }
    stage_fluid_sprites(&textures)
}

#[cfg(test)]
mod tests {
    use super::super::{fix, read_json, tests::scratch};
    use super::*;
    use horizon_mod_package::{Content, content::Rarity, manifest::Manifest};

    #[test]
    fn levitite_sparkle_restores_only_complete_sprite_sets_from_the_local_archive() {
        use std::io::{Cursor, Write};
        let dir = scratch("crystal-sprites");
        let path = dir.join("assets/aeronautics/particles/levitite_sparkle.json");
        for count in [7, 8] {
            let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
            for i in 1..=count {
                archive
                    .start_file(
                        format!("assets/aeronautics/textures/particle/levitite{i}.png"),
                        zip::write::SimpleFileOptions::default(),
                    )
                    .unwrap();
                archive.write_all(b"\x89PNG\r\n\x1a\n").unwrap();
            }
            let mut zip = ZipArchive::new(archive.finish().unwrap()).unwrap();
            restore(&dir, &mut zip).unwrap();
            assert_eq!(path.exists(), count == 8);
        }
        let sprite_set = read_json(&path).unwrap();
        for i in 1usize..=8 {
            assert_eq!(
                sprite_set["textures"][i - 1],
                format!("aeronautics:levitite{i}")
            );
            assert!(
                dir.join(format!(
                    "assets/aeronautics/textures/particle/levitite{i}.png"
                ))
                .is_file()
            );
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn upgrade_replaces_the_solid_with_one_world_fluid_and_one_reusable_bucket() {
        let dir = scratch("world-fluid");
        let registry = dir.join("data/aeronautics/horizon");
        for stale in [
            "block/levitite_blend",
            "item/levitite_blend",
            "item/levitite_blend_bucket",
            "item/aviators_goggles",
            "item/music_disc_cloud_skipper",
        ] {
            write_json(
                &registry.join(format!("{stale}.json")),
                &json!({"template":"minecraft:stick"}),
            )
            .unwrap();
        }
        let manifest = Manifest::parse("id = \"aeronautics\"\nname = \"Aeronautics\"\nversion = \"1.3.3\"\napi = \"0.2\"\nside = \"both\"\ncapabilities = [\"registries\"]\n").unwrap();
        fix("aeronautics", &dir).unwrap();
        fix("aeronautics", &dir).unwrap();
        let content = Content::read(&dir, &manifest).unwrap();
        let fluid = &content.fluids[0];
        assert_eq!(fluid.flowing_id(), "aeronautics:flowing_levitite_blend");
        let flow = fluid.world.unwrap();
        assert_eq!(
            (flow.tick_delay, flow.drop_off, flow.slope_find_distance),
            (25, 2, 3)
        );
        assert!(!flow.source_conversion);
        let block = content.blocks.iter().find(|b| b.id == fluid.id).unwrap();
        assert!(!block.item);
        assert_eq!(block.template, "minecraft:water");
        let item = |id: &str| content.items.iter().find(|i| i.id == id).unwrap();
        let bucket = item("aeronautics:levitite_blend_bucket");
        assert_eq!(bucket.template, "minecraft:water_bucket");
        assert_eq!(
            bucket.crafting_remainder.as_deref(),
            Some("minecraft:bucket")
        );
        assert!(content.items.iter().all(|i| i.id != fluid.id));
        let powder = item("aeronautics:end_stone_powder");
        assert_eq!(
            powder.components["aeronautics:levitating"]["drag_fraction"],
            0.85
        );
        for (name, color) in [
            ("aeronautics:levitite", 9_424_022),
            ("aeronautics:pearlescent_levitite", 15_521_489),
        ] {
            let crystal = content.blocks.iter().find(|b| b.id == name).unwrap();
            assert_eq!(
                crystal.components["aeronautics:levitating"]["particle"],
                json!({"type":"aeronautics:levitite_sparkle","color":color})
            );
            assert_eq!(
                crystal.components["aeronautics:levitating"]["drag_fraction"],
                0.93
            );
        }
        let goggles = item("aeronautics:aviators_goggles");
        assert_eq!(goggles.components["minecraft:equippable"]["slot"], "head");
        let disc = item("aeronautics:music_disc_cloud_skipper");
        assert_eq!(disc.max_stack_size, Some(1));
        assert_eq!(disc.rarity, Some(Rarity::Rare));
        assert_eq!(
            disc.components["aeronautics:levitating"]["drag_fraction"],
            0.93
        );
        let song = disc.components["minecraft:jukebox_playable"]
            .as_str()
            .unwrap()
            .split_once(':')
            .unwrap();
        let entry =
            read_json(&dir.join(format!("data/{}/jukebox_song/{}.json", song.0, song.1))).unwrap();
        assert_eq!(entry["comparator_output"], 12);
        assert_eq!(entry["length_in_seconds"], 225.0);
        assert_eq!(entry["sound_event"], "aeronautics:music_disc.cloud_skipper");
        fs::remove_dir_all(dir).unwrap();
    }
}
