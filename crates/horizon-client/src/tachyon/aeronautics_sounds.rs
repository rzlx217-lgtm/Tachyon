//! Sound assets stay in the user's imported content pack. The game loads each namespace's
//! `sounds.json` on resource reload and discards references to missing files.
use super::{ZipArchive, write_json};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Seek};
use std::path::Path;

// Only this song from the user's own local Aeronautics bundle belongs in
// the jukebox registry. Other music entries remain outside this importer.
const CLOUD_SKIPPER: &str = "music/cloud_skipper";

/// Simulated ships five effects outside its event table. Keep the original event names and
/// weights intact, including the intentional aliases to Create and vanilla sounds.
const EXTRA: [(&str, &str); 5] = [
    ("item.spring.boing", "item/spring/boing"),
    (
        "item.plunger_launcher.rattle",
        "item/plunger_launcher/rattle",
    ),
    (
        "block.linked_typewriter.carriage_slide",
        "block/linked_typewriter/carriage_slide",
    ),
    (
        "block.docking_connector.extend_motor",
        "block/docking_connector/extend",
    ),
    (
        "gui.contraption_diagram.loop",
        "gui/contraption_diagram/loop",
    ),
];

fn read<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    name: &str,
    limit: u64,
) -> Result<Vec<u8>, String> {
    let entry = zip.by_name(name).map_err(|e| format!("{name}: {e}"))?;
    let mut data = Vec::new();
    entry
        .take(limit + 1)
        .read_to_end(&mut data)
        .map_err(|e| format!("{name}: {e}"))?;
    if data.len() as u64 > limit {
        return Err(format!("oversized Aeronautics asset {name}"));
    }
    Ok(data)
}

fn valid_path(path: &str) -> bool {
    path.split('/').all(|component| {
        !matches!(component, "" | "." | "..")
            && component.bytes().all(|b| {
                b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.')
            })
    })
}

pub(super) fn restore<R: Read + Seek>(
    ns: &str,
    dir: &Path,
    zip: &mut ZipArchive<R>,
) -> Result<(), String> {
    if !super::is_aeronautics_mod(ns) {
        return Ok(());
    }
    let root = format!("assets/{ns}/");
    let table = format!("{root}sounds.json");
    let sheets = [
        "assets/simulated/textures/gui/assembler.png",
        "assets/simulated/textures/gui/modulating_linked_receiver.png",
    ];
    let mut samples = BTreeSet::new();
    let mut has_table = false;
    let mut available = BTreeSet::new();
    let prefix = format!("{root}sounds/");
    for entry in zip.file_names() {
        let name = entry.map_err(|e| e.to_string())?;
        has_table |= name == table;
        if ns == "simulated" && sheets.contains(&name.as_ref()) {
            available.insert(name.into_owned());
            continue;
        }
        if let Some(path) = name
            .strip_prefix(&prefix)
            .and_then(|name| name.strip_suffix(".ogg"))
            && (!path.starts_with("music/") || (ns == "aeronautics" && path == CLOUD_SKIPPER))
        {
            if !valid_path(path) || samples.len() >= 256 {
                return Err(format!("invalid Aeronautics sound entry {name}"));
            }
            samples.insert(path.to_owned());
        }
    }
    for hud in available {
        let bytes = read(zip, &hud, 256 * 1024)?;
        let path = dir.join(hud);
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::write(path, bytes).map_err(|e| e.to_string())?;
    }
    // Recipe-only fixtures and old minimal installations can omit sound assets entirely.
    if !has_table && samples.is_empty() {
        return Ok(());
    }
    let mut events: Value = serde_json::from_slice(&read(zip, &table, 1024 * 1024)?)
        .map_err(|e| format!("{table}: {e}"))?;
    let map = events
        .as_object_mut()
        .ok_or_else(|| format!("invalid {table}"))?;
    for (key, event) in map.iter().filter(|(k, _)| {
        !k.starts_with("music") || (ns == "aeronautics" && k.as_str() == "music_disc.cloud_skipper")
    }) {
        let choices = event["sounds"]
            .as_array()
            .ok_or_else(|| format!("invalid event {ns}:{key}"))?;
        for choice in choices {
            if choice.get("type").and_then(Value::as_str) == Some("event") {
                continue;
            }
            let id = choice
                .as_str()
                .or_else(|| choice["name"].as_str())
                .ok_or_else(|| format!("invalid sound {ns}:{key}"))?;
            if let Some((owner, file)) = id.split_once(':')
                && owner == ns
                && !samples.contains(file)
            {
                return Err(format!("missing sample {id} for {ns}:{key}"));
            }
        }
    }
    if ns == "simulated" {
        for (event, path) in EXTRA {
            if samples.contains(path) {
                map.entry(event)
                    .or_insert_with(|| json!({"sounds": [format!("{ns}:{path}")]}));
            }
        }
    }
    let mut remaining = 32 * 1024 * 1024;
    for sample in samples {
        let name = format!("{prefix}{sample}.ogg");
        let max_mib = if sample == CLOUD_SKIPPER { 8 } else { 4 };
        let bytes = read(zip, &name, remaining.min(max_mib * 1024 * 1024))?;
        if !bytes.starts_with(b"OggS") {
            return Err(format!("invalid Ogg header: {name}"));
        }
        remaining -= bytes.len() as u64;
        let path = dir.join(&name);
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::write(path, bytes).map_err(|e| format!("{name}: {e}"))?;
    }
    write_json(&dir.join(table), &events)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    fn scratch(label: &str) -> std::path::PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "tachyon-sounds-{label}-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir(&dir).unwrap();
        dir
    }

    fn archive(files: &[(&str, &[u8])]) -> ZipArchive<Cursor<Vec<u8>>> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(bytes).unwrap();
        }
        ZipArchive::new(zip.finish().unwrap()).unwrap()
    }

    #[test]
    fn sound_restore_repairs_deleted_files_preserves_aliases_and_rejects_missing_samples() {
        let root = scratch("audio");
        let table = "assets/simulated/sounds.json";
        let sample = "assets/simulated/sounds/item/spring/boing.ogg";
        let mut zip = archive(&[
            (table, br#"{"use":{"sounds":[{"name":"minecraft:block.honey_block.place","type":"event"}]},"shift":{"sounds":[{"name":"simulated:item/spring/boing","attenuation_distance":8}]}}"#),
            (sample, b"OggStest"),
        ]);
        restore("simulated", &root, &mut zip).unwrap();
        fs::remove_file(root.join(sample)).unwrap();
        restore("simulated", &root, &mut zip).unwrap();
        assert_eq!(fs::read(root.join(sample)).unwrap(), b"OggStest");
        let data: Value = serde_json::from_slice(&fs::read(root.join(table)).unwrap()).unwrap();
        assert_eq!(
            data["item.spring.boing"]["sounds"][0],
            "simulated:item/spring/boing"
        );
        assert_eq!(data["use"]["sounds"][0]["type"], "event");
        assert_eq!(data["shift"]["sounds"][0]["attenuation_distance"], 8);
        let mut broken = archive(&[(table, br#"{"shift":{"sounds":["simulated:missing"]}}"#)]);
        assert!(restore("simulated", &root, &mut broken).is_err());
        assert!(!valid_path("../../outside"));
        assert!(!valid_path("block\\outside"));
        assert!(!valid_path("C:/outside"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cloud_skipper_is_the_only_local_jukebox_sample_and_must_have_an_ogg_header() {
        let root = scratch("jukebox");
        let table = "assets/aeronautics/sounds.json";
        let song = "assets/aeronautics/sounds/music/cloud_skipper.ogg";
        let other = "assets/aeronautics/sounds/music/unrelated.ogg";
        let events = br#"{"music_disc.cloud_skipper":{"sounds":[{"name":"aeronautics:music/cloud_skipper","stream":true}]}}"#;
        let mut zip = archive(&[(table, events), (song, b"OggStest"), (other, b"OggSskip")]);
        restore("aeronautics", &root, &mut zip).unwrap();
        assert_eq!(fs::read(root.join(song)).unwrap(), b"OggStest");
        assert!(!root.join(other).exists());
        let mut missing = archive(&[(table, events)]);
        assert!(restore("aeronautics", &root, &mut missing).is_err());
        let mut invalid = archive(&[(table, events), (song, b"invalid")]);
        assert!(restore("aeronautics", &root, &mut invalid).is_err());
        assert_eq!(fs::read(root.join(song)).unwrap(), b"OggStest");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore = "requires local Aeronautics 1.3.3 bundle"]
    fn local_bundle_effects_and_assembler_sheet_are_complete() {
        let root = scratch("bundle");
        let file = fs::File::open(std::env::var_os("TACHYON_AERO_BUNDLE").unwrap()).unwrap();
        let mut bundle = ZipArchive::new(file).unwrap();
        for inner in super::super::super::fetch::AERONAUTICS.inner {
            let ns = inner.take[0]
                .trim_matches('/')
                .strip_prefix("assets/")
                .unwrap();
            let bytes = read(&mut bundle, inner.jar, 64 * 1024 * 1024).unwrap();
            let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
            restore(ns, &root, &mut zip).unwrap();
            let data: Value = serde_json::from_slice(
                &fs::read(root.join(format!("assets/{ns}/sounds.json"))).unwrap(),
            )
            .unwrap();
            if ns == "aeronautics" {
                let event = &data["music_disc.cloud_skipper"]["sounds"][0];
                assert_eq!(event["name"], "aeronautics:music/cloud_skipper");
                assert_eq!(event["stream"], true);
                let song = root.join(format!("assets/{ns}/sounds/{CLOUD_SKIPPER}.ogg"));
                assert_eq!(fs::metadata(song).unwrap().len(), 6_824_849);
            }
            let effects = data
                .as_object()
                .unwrap()
                .keys()
                .filter(|k| !k.starts_with("music"))
                .count();
            let mut samples = 0;
            for path in zip.file_names() {
                let path = path.unwrap();
                if path.ends_with(".ogg") && !path.contains("/music/") {
                    assert!(
                        fs::read(root.join(path.as_ref()))
                            .unwrap()
                            .starts_with(b"OggS")
                    );
                    samples += 1;
                }
            }
            assert_eq!(
                (effects, samples),
                match ns {
                    "aeronautics" => (18, 34),
                    "simulated" => (34, 68),
                    "offroad" => (0, 0),
                    _ => unreachable!(),
                }
            );
        }
        let sheet = fs::read(root.join("assets/simulated/textures/gui/assembler.png")).unwrap();
        assert_eq!(&sheet[16..24], &[0, 0, 0, 32, 0, 0, 0, 32]);
        let panel =
            fs::read(root.join("assets/simulated/textures/gui/modulating_linked_receiver.png"))
                .unwrap();
        assert_eq!(&panel[16..24], &[0, 0, 1, 0, 0, 0, 1, 0]);
        fs::remove_dir_all(root).unwrap();
    }
}
