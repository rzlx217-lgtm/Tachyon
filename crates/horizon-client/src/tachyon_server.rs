//! Headless Tachyon with the same staged native packages as the launchers.
#![forbid(unsafe_code)]

use horizon_client::{brand, crash, entry, game, logging, tachyon_native_mods};
use horizon_mod_package::selection::{Argument, LaunchArguments};
use std::path::PathBuf;
use std::process::ExitCode;

#[allow(dead_code)]
#[path = "tachyon/brand.rs"]
mod tachyon;

fn server_resources(launch: &LaunchArguments) -> Option<PathBuf> {
    if !matches!(launch.rest.last(), Some(Argument::Dedicated(_))) {
        return None;
    }
    launch.rest.iter().rev().find_map(|arg| match arg {
        Argument::Value(name, path) if name == "--resources" => Some(path.into()),
        _ => None,
    })
}

fn run() -> horizon_client::Result<()> {
    let cwd = std::env::current_dir()?;
    let launch = LaunchArguments::parse(
        std::env::args().skip(1),
        &cwd,
        &logging::game_home(),
        std::env::var_os("HORIZON_HOME").as_deref(),
    )?;
    let resources = server_resources(&launch)
        .ok_or("tachyon-server --resources PATH --game-dir PATH --dedicated --nogui")?;
    let home = launch.context.game_dir;
    logging::set_game_home(home.clone());
    logging::init(&home, "Server thread");
    crash::install(home, "server");
    brand::set(tachyon::NAME);
    brand::set_content(cwd.join(resources).join(tachyon::CONTENT));
    horizon_threads::configure_allocator();
    horizon_client::spans::startup::init(std::time::Instant::now());
    entry::install_hooks();
    let native = tachyon_native_mods::install_server();
    // Never open a modded world with silently missing registries.
    for id in ["create", "create_quantum", "tachyon_aeronautics"] {
        if !native.packages().iter().any(|p| p.manifest.id == id) {
            return Err(format!("Tachyon: missing server package {id}").into());
        }
    }
    for m in native.built() {
        log::info!("Tachyon: {} {}", m.id, m.version);
    }
    game::run_tachyon(native)
}

fn main() -> ExitCode {
    let result = run();
    horizon_hooks::engine::shutdown();
    logging::flush();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_engine_resources_before_the_server_tail_select_content() {
        let root = std::path::Path::new(".");
        let parse = |args: &str| {
            let launch = LaunchArguments::parse(
                args.split_whitespace().map(str::to_owned),
                root,
                root,
                None,
            )
            .unwrap();
            server_resources(&launch)
        };
        assert_eq!(parse("--resources pack"), None);
        assert_eq!(parse("--dedicated --resources pack"), None);
        assert_eq!(
            parse("--resources pack --game-dir game --dedicated --nogui"),
            Some(PathBuf::from("pack"))
        );
    }
}
