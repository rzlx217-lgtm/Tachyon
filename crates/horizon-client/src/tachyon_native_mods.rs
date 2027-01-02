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

/// The mods this session runs: the base ones, Create when it is staged, and each optional add-on
/// of Create that is.
fn inventory(
    has_create: bool,
    addons: &[mod_api::__private::native::BuiltMod],
) -> Vec<mod_api::__private::native::BuiltMod> {
    if !has_create {
        return BUILTIN_BASE.to_vec();
    }
    [BUILTIN_WITH_CREATE, addons].concat()
}

static CREATE_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Whether the vendored `mod-create` native mod is active for this session.
pub fn create_active() -> bool {
    CREATE_ACTIVE.load(Ordering::Relaxed)
}

/// Marker written into `horizon-mods/create/` once `create_port::stage_create_horizon`
/// has staged the `Create-Horizon` declarations and Create 6.0.10 JAR assets.
/// v4 refreshes the placement and world fluid declarations shipped with 0.1.6.
/// v5 adds the optional Create: Connected fan catalysts to Create's catalyst tags.
pub const CREATE_HORIZON_STAMP: &str = ".tachyon-create-horizon-v5";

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
/// Require an explicit opt-in and match its identity before installing the add-on's hooks.
fn addon_ready(
    home: &std::path::Path,
    expected: mod_api::__private::native::BuiltMod,
) -> Option<packages::AdjacentManifest> {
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

/// Initializes the `horizon-mod-api` platform slots, registers Tachyon's statically linked
/// native mods, and reads their bundled asset/data manifests from `brand::content()` and
/// (when staged) `<home>/horizon-mods/create`.
///
/// Must be called after `brand::set_content(...)` (and on Android, after `content.zip` has
/// been unpacked into the content directory). Safe to call at most once per process.
pub fn install() -> Runtime {
    static INIT: Once = Once::new();
    let staged_create = create_ready();
    let has_create = staged_create.is_some();
    let addon = |expected| {
        staged_create
            .as_ref()
            .and_then(|_| addon_ready(&horizon_client::logging::game_home(), expected))
    };
    let staged_aquatic = addon(mod_create::AQUATIC_BUILT);
    let staged_connected = addon(mod_create::CONNECTED_BUILT);
    let addons: Vec<_> = [
        (staged_aquatic.is_some(), mod_create::AQUATIC_BUILT),
        (staged_connected.is_some(), mod_create::CONNECTED_BUILT),
    ]
    .into_iter()
    .filter_map(|(staged, built)| staged.then_some(built))
    .collect();
    // Built once per process: the runtime keeps the list for its whole life.
    let builtin: &'static [mod_api::__private::native::BuiltMod] =
        Box::leak(inventory(has_create, &addons).into_boxed_slice());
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
        crate::game::startup_progress::install(false);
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
            if staged_connected.is_some() {
                mods.push(mod_create::connected_entry());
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
    bundled.extend(staged_connected);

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
    fn an_addon_requires_enabled_matching_content() {
        for expected in [mod_create::AQUATIC_BUILT, mod_create::CONNECTED_BUILT] {
            addon_requires_enabled_matching_content(expected);
        }
    }

    #[test]
    fn without_an_addon_create_runs_the_same_mods_as_before() {
        let ids: Vec<_> = inventory(true, &[]).iter().map(|m| m.id).collect();
        assert_eq!(
            ids,
            [
                "horizon_quests",
                mod_aeronautics::ID,
                jei_horizon::BUILT.id,
                "create"
            ]
        );
    }

    fn addon_requires_enabled_matching_content(expected: mod_api::__private::native::BuiltMod) {
        let (id, version) = (expected.id, expected.version);
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = TempDir(
            std::env::temp_dir().join(format!("tachyon-addon-test-{}-{nonce}", std::process::id())),
        );
        let dir = tmp.0.join(horizon_client::mod_list::DIR).join(id);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("horizon-mod.toml");
        let manifest = format!(
            "id='{id}'\nname='Addon'\nversion='{version}'\napi='0.2'\nside='both'\ncapabilities=['registries']\n"
        );
        fs::write(&file, &manifest).unwrap();
        assert!(addon_ready(&tmp.0, expected).is_none());
        let switches = tmp.0.join("horizon-mods.txt");
        fs::write(&switches, format!("mod.{id}:true\n")).unwrap();
        assert_eq!(addon_ready(&tmp.0, expected).unwrap().manifest.id, id);
        fs::write(&file, manifest.replace(version, "0.0.1")).unwrap();
        assert!(addon_ready(&tmp.0, expected).is_none());
        fs::write(&file, manifest.replace(id, "other")).unwrap();
        assert!(addon_ready(&tmp.0, expected).is_none());
        fs::write(&file, &manifest).unwrap();
        fs::write(&switches, format!("mod.{id}:false\n")).unwrap();
        assert!(addon_ready(&tmp.0, expected).is_none());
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
