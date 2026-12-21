//! Direct import of the exact NeoForge release. No Java execution, no downloading assets.
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Cursor, Write},
    path::Path,
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

#[derive(Deserialize)]
struct Overlay {
    sha256: String,
    size: u64,
    copy: BTreeSet<String>,
    aliases: BTreeMap<String, String>,
    patches: BTreeMap<String, serde_json::Value>,
}

/// None delegates a different JAR, including another version, to the generic porter.
pub fn convert(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let overlay: Overlay = serde_json::from_str(include_str!("overlay.json"))?;
    if fs::metadata(path)?.len() != overlay.size {
        return Ok(None);
    }
    let bytes = fs::read(path)?;
    if format!("{:x}", Sha256::digest(&bytes)) != overlay.sha256 {
        return Ok(None);
    }
    let mut jar = ZipArchive::new(Cursor::new(bytes))?;
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for i in 0..jar.len() {
        let mut entry = jar.by_index(i)?;
        let name = entry.name()?;
        let path = name.as_ref();
        if !entry.is_dir()
            && (path.starts_with("assets/farmersdelight/") || overlay.copy.contains(path))
            && !overlay.patches.contains_key(path)
        {
            out.start_file(path, options)?;
            io::copy(&mut entry, &mut out)?;
        }
    }
    for (name, source) in overlay.aliases {
        out.start_file(name, options)?;
        io::copy(&mut jar.by_name(&source)?, &mut out)?;
    }
    for (name, value) in overlay.patches {
        out.start_file(&name, options)?;
        if name == "horizon-mod.toml" {
            out.write_all(value.as_str().expect("generated manifest").as_bytes())?;
        } else {
            serde_json::to_writer(&mut out, &value)?;
        }
    }
    out.start_file("data/farmersdelight/license.txt", options)?;
    out.write_all(include_bytes!("../../../LICENSES/FarmersDelight.txt"))?;
    Ok(Some(out.finish()?.into_inner()))
}
