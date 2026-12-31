//! Shared native `horizon-mod-api` bootstrap for Tachyon on both Desktop and Android.
//!
//! Statically links Tachyon's bundled `horizon-mod-api` mods (`horizon_quests`) into
//! the engine without on-device Rust compilation or `[native]` source directories on disk.

use horizon_mod_package::{packages, runtime::Runtime};
use std::sync::{
    Once,
    atomic::{AtomicBool, Ordering},
};

// Both launchers reach the native mods through horizon-client. Keep the
// importers on the same shape lookup and structure parser as the game.
pub use mod_aeronautics::{attachment_boxes, shapes};
pub use mod_create::import_schematic;

/// Base statically linked `horizon-mod-api` mods bundled into Tachyon.
const BUILTIN_BASE: &[mod_api::__private::native::BuiltMod] = &[
    horizon_quests::BUILT,
    mod_aeronautics::BUILT,
    jei_horizon::BUILT,
];
/// Statically linked `horizon-mod-api` mods when Create (`mod-create`) is staged.
const BUILTIN_WITH_CREATE: &[mod_api::__private::native::BuiltMod] = &[
    horizon_quests::BUILT,
    mod_aeronautics::BUILT,
    jei_horizon::BUILT,
    mod_create::BUILT,
];

const WITH_AQUATIC: &[mod_api::__private::native::BuiltMod] = &[
    horizon_quests::BUILT,
    mod_aeronautics::BUILT,
    jei_horizon::BUILT,
    mod_create::BUILT,
    mod_create::AQUATIC_BUILT,
];

const WITH_QUANTUM: &[mod_api::__private::native::BuiltMod] = &[
    horizon_quests::BUILT,
    mod_aeronautics::BUILT,
    jei_horizon::BUILT,
    mod_create::BUILT,
    mod_create::QUANTUM_BUILT,
];

/// Full inventory. Keep the order identical in the hooks and bundled packages.
pub const BUILTIN_MODS: &[mod_api::__private::native::BuiltMod] = &[
    horizon_quests::BUILT,
    mod_aeronautics::BUILT,
    jei_horizon::BUILT,
    mod_create::BUILT,
    mod_create::AQUATIC_BUILT,
    mod_create::QUANTUM_BUILT,
];

fn inventory(
    create: bool,
    aquatic: bool,
    quantum: bool,
) -> &'static [mod_api::__private::native::BuiltMod] {
    match (create, aquatic, quantum) {
        (false, _, _) => BUILTIN_BASE,
        (true, false, false) => BUILTIN_WITH_CREATE,
        (true, true, false) => WITH_AQUATIC,
        (true, false, true) => WITH_QUANTUM,
        (true, true, true) => BUILTIN_MODS,
    }
}

static CREATE_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Whether the vendored `mod-create` native mod is active for this session.
pub fn create_active() -> bool {
    CREATE_ACTIVE.load(Ordering::Relaxed)
}

/// Marker written into `horizon-mods/create/` once `create_port::stage_create_horizon`
/// has staged the `Create-Horizon` declarations and Create 6.0.10 JAR assets.
/// v4 refreshes the placement and world fluid declarations shipped with 0.1.6.
pub const CREATE_HORIZON_STAMP: &str = ".tachyon-create-horizon-v4";

fn create_package_dir() -> std::path::PathBuf {
    horizon_client::logging::game_home()
        .join(horizon_client::mod_list::DIR)
        .join("create")
}

fn create_ready() -> Option<packages::AdjacentManifest> {
    let home = horizon_client::logging::game_home();
    if horizon_client::mod_list::ModList::load(&home)
        .disabled
        .contains("create")
    {
        return None;
    }
    let dir = create_package_dir();
    if !dir.join(CREATE_HORIZON_STAMP).is_file() || !dir.join("horizon-mod.toml").is_file() {
        return None;
    }
    match packages::read_bundled_native(&dir) {
        Ok(pkg)
            if pkg.manifest.id == mod_create::BUILT.id
                && pkg.manifest.version == mod_create::BUILT.version
                && pkg.manifest.side == mod_create::BUILT.side =>
        {
            Some(pkg)
        }
        Ok(pkg) => {
            log::warn!(
                "Tachyon: create package identity mismatch (got {} {} {:?}) at {}",
                pkg.manifest.id,
                pkg.manifest.version,
                pkg.manifest.side,
                dir.display()
            );
            None
        }
        Err(error) => {
            log::warn!(
                "Tachyon: staged create package unreadable at {}: {error}",
                dir.display()
            );
            None
        }
    }
}

/// A Java import produces a content folder, never an external code package.
/// Require an explicit opt-in and match its identity before installing hooks.
fn aquatic_ready(home: &std::path::Path) -> Option<packages::AdjacentManifest> {
    let expected = mod_create::AQUATIC_BUILT;
    let list = horizon_client::mod_list::ModList::load(home);
    if !list.enabled.contains(expected.id) || list.disabled.contains(expected.id) {
        return None;
    }
    let dir = home.join(horizon_client::mod_list::DIR).join(expected.id);
    if !dir.join("horizon-mod.toml").is_file() {
        return None;
    }
    let pkg = packages::read_bundled_native(&dir).ok()?;
    let m = &pkg.manifest;
    (m.id == expected.id
        && m.version == expected.version
        && m.side == expected.side
        && m.native.is_none()
        && m.wasm.is_none())
    .then_some(pkg)
}

/// Nested content keeps the ordinary built-in content scan from admitting the
/// recipes and blocks without their code. Older installations can lack this folder.
fn quantum_ready(
    root: &std::path::Path,
    home: &std::path::Path,
) -> Option<packages::AdjacentManifest> {
    let expected = mod_create::QUANTUM_BUILT;
    if horizon_client::mod_list::ModList::load(home)
        .disabled
        .contains(expected.id)
    {
        return None;
    }
    let dir = root.join("_create_addons").join(expected.id);
    if !dir.join("horizon-mod.toml").is_file() {
        return None;
    }
    let pkg = packages::read_bundled_native(&dir)
        .inspect_err(|error| {
            log::warn!(
                "Tachyon: cannot load Quantum Voyages at {}: {error}",
                dir.display()
            );
        })
        .ok()?;
    let m = &pkg.manifest;
    (m.id == expected.id
        && m.version == expected.version
        && m.side == expected.side
        && m.native.is_none()
        && m.wasm.is_none())
    .then_some(pkg)
}

/// Initializes the `horizon-mod-api` platform slots, registers Tachyon's statically linked
/// native mods, and reads their bundled asset/data manifests from `brand::content()` and
/// (when staged) `<home>/horizon-mods/create`.
///
/// Must be called after `brand::set_content(...)` (and on Android, after `content.zip` has
/// been unpacked into the content directory). Safe to call at most once per process.
pub fn install() -> Runtime {
    install_for(false)
}

/// The standalone host reports mod loading through its server log.
pub fn install_server() -> Runtime {
    install_for(true)
}

fn install_for(dedicated: bool) -> Runtime {
    static INIT: Once = Once::new();
    let staged_create = create_ready();
    let has_create = staged_create.is_some();
    let staged_aquatic = staged_create
        .as_ref()
        .and_then(|_| aquatic_ready(&horizon_client::logging::game_home()));
    let staged_quantum = staged_create
        .as_ref()
        .and_then(|_| horizon_client::brand::content())
        .and_then(|root| quantum_ready(root, &horizon_client::logging::game_home()));
    let builtin = inventory(
        has_create,
        staged_aquatic.is_some(),
        staged_quantum.is_some(),
    );
    INIT.call_once(|| {
        if let Err(error) = horizon_engine_slots::install_seal(mod_points::__private::seal) {
            log::warn!("Tachyon: engine seal already installed: {error}");
        }
        if let Err(error) = mod_platform::__private::initialize() {
            log::error!("Tachyon: mod platform instrumentation unavailable: {error}");
        }
        if let Err(error) = horizon_engine_slots::install_platform(horizon_engine_slots::Platform {
            install_packages: mod_platform::__private::install_packages,
            install_registration_data: mod_platform::__private::install_registration_data,
            install_parts: mod_platform::__private::install_parts,
            profiler_is_enabled: mod_platform::__private::profiler::is_enabled,
            profiler_start: mod_platform::__private::profiler::start,
            profiler_stop: mod_platform::__private::profiler::stop,
            profiler_summary: mod_platform::__private::profiler::summary,
            profiler_firefox_profile: mod_platform::__private::profiler::firefox_profile,
        }) {
            log::warn!("Tachyon: engine mod platform already installed: {error}");
        }
        crate::game::startup_progress::install(dedicated);
        crate::entry::install_noop_code_runtime();
        let mut mods = vec![
            mod_api::ModEntry::new(horizon_quests::hq_meta::ID, horizon_quests::hooks()),
            mod_api::ModEntry::new(mod_aeronautics::ID, mod_aeronautics::hooks()),
            mod_api::ModEntry::new(jei_horizon::BUILT.id, jei_horizon::hooks()),
        ];
        if has_create {
            mod_create::set_map_colours(&horizon_items::blocks::MAP_COLORS);
            mods.push(mod_api::ModEntry::new("create", mod_create::hooks()));
            CREATE_ACTIVE.store(true, Ordering::Relaxed);
            if staged_aquatic.is_some() {
                mods.push(mod_create::aquatic_entry());
            }
            if staged_quantum.is_some() {
                mods.push(mod_create::quantum_entry());
            }
        }
        mod_api::__private::install(mods.into());
        horizon_client::save::level_mods::set_loaded(Some(
            builtin
                .iter()
                .map(|m| horizon_client::save::level_mods::ModRecord {
                    id: m.id.to_owned(),
                    version: m.version.to_owned(),
                })
                .collect(),
        ));
    });

    let mut bundled = Vec::new();
    if let Some(root) = horizon_client::brand::content() {
        for expected in BUILTIN_BASE {
            let path = root.join(expected.id);
            match packages::read_bundled_native(&path) {
                Ok(pkg) => {
                    if pkg.manifest.id == expected.id
                        && pkg.manifest.version == expected.version
                        && pkg.manifest.side == expected.side
                    {
                        bundled.push(pkg);
                    } else {
                        log::error!(
                            "Tachyon: bundled native mod {} identity mismatch at {}",
                            expected.id,
                            path.display()
                        );
                    }
                }
                Err(error) => {
                    log::error!(
                        "Tachyon: bundled native mod {} missing or unreadable at {}: {error}",
                        expected.id,
                        path.display()
                    );
                }
            }
        }
    } else {
        log::warn!("Tachyon: brand::content() not set when loading bundled native mods");
    }

    bundled.extend(staged_create);
    bundled.extend(staged_aquatic);
    bundled.extend(staged_quantum);

    if bundled.len() == builtin.len() {
        Runtime::from_bundled(builtin, bundled)
    } else {
        Runtime::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::fs;
    use std::path::{Path, PathBuf};

    struct TempDir(PathBuf);

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
        fs::create_dir_all(dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            let dst_path = dst.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                copy_dir_recursive(&entry.path(), &dst_path)?;
            } else {
                fs::copy(entry.path(), &dst_path)?;
            }
        }
        Ok(())
    }

    #[test]
    fn quantum_earth_compiles_with_the_host_pipeline() {
        let shader = include_str!(
            "../../../tachyon/content/_create_addons/create_quantum/assets/create_quantum/shaders/pipeline/orbital_earth.wgsl"
        );
        horizon_client::mod_pipelines::compose(shader).unwrap();
    }

    #[test]
    fn quantum_is_bundled_only_alongside_create_and_respects_the_off_switch() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tachyon/content");
        let id = mod_create::QUANTUM_BUILT.id;
        let temp =
            TempDir(std::env::temp_dir().join(format!("quantum-test-{}", std::process::id())));
        fs::create_dir_all(&temp.0).unwrap();
        assert!(quantum_ready(&temp.0, &temp.0).is_none());
        assert_eq!(quantum_ready(&root, &temp.0).unwrap().manifest.id, id);
        for aquatic in [false, true] {
            let ids = |create, quantum| {
                inventory(create, aquatic, quantum)
                    .iter()
                    .map(|m| m.id)
                    .collect::<Vec<_>>()
            };
            assert!(!ids(false, true).contains(&id));
            assert!(!ids(true, false).contains(&id));
            let loaded = ids(true, true);
            assert_eq!(loaded.last(), Some(&id));
            assert!(loaded.contains(&"create"));
            assert_eq!(loaded.contains(&mod_create::AQUATIC_BUILT.id), aquatic);
        }
        fs::write(temp.0.join("horizon-mods.txt"), format!("mod.{id}:false\n")).unwrap();
        assert!(quantum_ready(&root, &temp.0).is_none());
    }

    #[test]
    fn aquatic_requires_enabled_matching_content() {
        let id = mod_create::AQUATIC_BUILT.id;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = TempDir(std::env::temp_dir().join(format!(
            "tachyon-aquatic-test-{}-{nonce}",
            std::process::id()
        )));
        let dir = tmp.0.join(horizon_client::mod_list::DIR).join(id);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("horizon-mod.toml");
        let manifest = format!(
            "id='{id}'\nname='Aquatic'\nversion='2.0.4'\napi='0.2'\nside='both'\ncapabilities=['registries']\n"
        );
        fs::write(&file, &manifest).unwrap();
        assert!(aquatic_ready(&tmp.0).is_none());
        let switches = tmp.0.join("horizon-mods.txt");
        fs::write(&switches, format!("mod.{id}:true\n")).unwrap();
        assert_eq!(aquatic_ready(&tmp.0).unwrap().manifest.id, id);
        fs::write(&file, manifest.replace("2.0.4", "2.0.5")).unwrap();
        assert!(aquatic_ready(&tmp.0).is_none());
        fs::write(&file, manifest.replace(id, "other")).unwrap();
        assert!(aquatic_ready(&tmp.0).is_none());
        fs::write(&file, &manifest).unwrap();
        fs::write(&switches, format!("mod.{id}:false\n")).unwrap();
        assert!(aquatic_ready(&tmp.0).is_none());
    }

    #[test]
    fn create_decl_loads_via_horizon_mod_package_and_matches_mod_create() {
        let decl_dir =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tachyon/content/_create_decl");
        assert!(
            decl_dir.is_dir(),
            "missing _create_decl dir at {}",
            decl_dir.display()
        );

        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = TempDir(std::env::temp_dir().join(format!(
            "tachyon-create-decl-test-{}-{nonce}",
            std::process::id()
        )));
        fs::create_dir_all(&tmp.0).unwrap();

        fs::copy(
            decl_dir.join("manifest.toml.template"),
            tmp.0.join("horizon-mod.toml"),
        )
        .unwrap();
        for dir_name in ["assets", "data"] {
            copy_dir_recursive(&decl_dir.join(dir_name), &tmp.0.join(dir_name)).unwrap();
        }

        let pkg = packages::read_bundled_native(&tmp.0)
            .expect("staged _create_decl manifest must validate as bundled native");
        assert_eq!(pkg.manifest.id, mod_create::BUILT.id);
        assert_eq!(pkg.manifest.version, mod_create::BUILT.version);
        assert_eq!(pkg.manifest.side, mod_create::BUILT.side);

        let content = horizon_mod_package::Content::read_declaring(&tmp.0, &pkg.manifest, &[])
            .expect("_create_decl content must pass horizon-mod-package validation");

        let blocks: HashSet<&str> = content.blocks.iter().map(|b| b.id.as_str()).collect();
        let items: HashSet<&str> = content
            .items
            .iter()
            .map(|i| i.id.as_str())
            .chain(
                content
                    .blocks
                    .iter()
                    .filter(|b| b.item)
                    .map(|b| b.id.as_str()),
            )
            .collect();

        for id in mod_create::declared_blocks() {
            let full = format!("create:{id}");
            assert!(
                blocks.contains(full.as_str()),
                "declared_blocks entry {full} missing from _create_decl blocks"
            );
        }
        for id in mod_create::declared_block_entities() {
            let full = format!("create:{id}");
            assert!(
                blocks.contains(full.as_str()),
                "declared_block_entities entry {full} missing from _create_decl blocks"
            );
        }
        for id in mod_create::declared_items() {
            let full = format!("create:{id}");
            assert!(
                items.contains(full.as_str()),
                "declared_items entry {full} missing from _create_decl items"
            );
        }

        let fluid_ids: HashSet<&str> = content.fluids.iter().map(|f| f.id.as_str()).collect();
        assert!(fluid_ids.contains("create:chocolate"));
        assert!(fluid_ids.contains("create:honey"));
    }
}
