//! The server owns block rules. Read them again when Horizon reloads this world's file.
use mod_api::{Config, ConfigFile, ConfigKind};
use serde::Deserialize;
use std::sync::atomic::{AtomicBool, Ordering};

static BREAK_MOULDS: AtomicBool = AtomicBool::new(true);

#[derive(Default, Deserialize)]
struct Server {
    #[serde(default)]
    blocks: Blocks,
}

#[derive(Default, Deserialize)]
struct Blocks {
    break_blocks_on_levitite_crystallize: Option<bool>,
}

pub(crate) fn server_file() -> Config {
    Config::new(
        crate::ID,
        ConfigKind::Server,
        "[blocks]\nbreak_blocks_on_levitite_crystallize = true\n",
    )
}

fn ours(file: &ConfigFile) -> bool {
    file.mod_id == crate::ID
        && file.kind == ConfigKind::Server
        && file.file == "tachyon_aeronautics-server.toml"
}

pub(crate) fn read(file: &ConfigFile) {
    if !ours(file) {
        return;
    }
    match toml::from_str::<Server>(&file.text) {
        Ok(config) => BREAK_MOULDS.store(
            config
                .blocks
                .break_blocks_on_levitite_crystallize
                .unwrap_or(true),
            Ordering::Relaxed,
        ),
        Err(err) => log::warn!(
            "Aeronautics: keeping previous rules for {}: {err}",
            file.file
        ),
    }
}

pub(crate) fn unload(file: &ConfigFile) {
    if ours(file) {
        BREAK_MOULDS.store(true, Ordering::Relaxed);
    }
}

pub(crate) fn break_moulds() -> bool {
    BREAK_MOULDS.load(Ordering::Relaxed)
}
