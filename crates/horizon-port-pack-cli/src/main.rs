//! `horizon-port-pack`: port a Java modpack to Horizon (`docs/modpacks.md`).
//!
//! - `import <pack> <work>`: a `.mrpack`, CurseForge zip or instance folder
//!   to `<work>/pack.json`.
//! - `inventory <work> [--offline]`: Modrinth metadata (cached in
//!   `<work>/modrinth.json`), the jars in the instance or `<work>/jars/`,
//!   classes, tiers and dependency layers in `<work>/inventory.json` and
//!   `inventory.csv`.
//! - `fetch <work> [--from <folder>] [<mod id>...]`: the jars of the
//!   portable mods (content, data tier; or the ones named) into
//!   `<work>/jars/`: copied from the player's folder, or downloaded from the
//!   pack's own links or Modrinth's CDN, hash checked. What only CurseForge
//!   has needs a key and is listed in `<work>/fetch.json`.
//! - `carry <work> [--resources <prepared>] [<mod id>...]`: the content
//!   mods' data and assets into `<work>/mods/<id>/carry/`, a folder mod for
//!   local use. With the NeoForge oracle's `<work>/oracle/facts.json`
//!   (`tools/neoforge_oracle.py`), blocks and items come from its facts;
//!   `--resources` limits templates to the blocks Horizon's tables have.
//! - `tachyon <instance>`: probe local All of Create data and print a JSON summary.
//! - `quests <instance or quests folder> <out> [--lang <code>]`: an FTB Quests
//!   book as a Horizon Quests pack, to copy into the game folder
//!   (`docs/tachyon/ftb-quests.md`).
//! - `report <work>`: the coverage report, per mod ported, partial, not yet
//!   or not needed with the reason, in `<work>/coverage.json` and
//!   `coverage.md`.
//! - `check <jar> <out>`: one mod jar on its own, as the launcher's mod
//!   browser installs it: carried over into `<out>/carry/`, its classes
//!   read, and the verdict (Works, Partly, Doesn't run) in
//!   `<out>/check.json`.
//! - `events <jar or folder> [--hooks <hook-counterparts.json>]`: the NeoForge
//!   events a mod listens to and the capabilities it uses, each with the
//!   hooks for it (the catalog's `neoforge` names, built in or `--hooks`);
//!   over a folder of jars, ranked by how many mods use each.
//! - `port <pack> <work> [--from <folder>] [--resources <prepared>]`: every
//!   step for the portable mods, as the launcher's "Import modpack" runs it.
//!   A jar that is only a data pack goes to the profile's packs for new worlds
//!   (`<work>/home/new-world-datapacks/`), not through the carry.
//! - `playtest <instance> <out> [--plan <csv> --waves W1,W4b]`: everything the game can
//!   take from an instance as folders to copy into a game folder: content mods (every mod
//!   with content, or the plan's waves), world data packs, the quest book, resource packs.
//! - `upgrade-datapack <pack> <out> | --world <world>`: a 26.2 data pack
//!   (zip or folder) with its world generation rewritten in 26.3's formats
//!   (`docs/datapack-upgrade.md`), into the folder `<out>`, or into
//!   `<world>/datapacks/<pack name>-26.3`.
//!
//! The work folder belongs to the user: jars and carried-over files stay
//! there and are never uploaded or committed.
use horizon_port_pack::{
    events, fetch, ftb_quests, inventory::Record, pipeline, playtest, upgrade,
};
use std::{
    path::{Path, PathBuf},
    process::ExitCode,
};

const USAGE: &str = "usage: horizon-port-pack tachyon <instance> | quests <instance> <out> [--lang <code>] | import <pack> <work> | inventory <work> [--offline] | fetch <work> [--from <folder>] [<mod id>...] | carry <work> [--resources <prepared>] [<mod id>...] | report <work> | check <jar> <out> | port <pack> <work> [--from <folder>] [--resources <prepared>] | upgrade-datapack <pack> (<out> | --world <world>) | playtest <instance> <out> [--plan <csv> --waves <list>] | events <jar or folder> [--hooks <hook-counterparts.json>]";

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let result = (|| {
        let from = option(&mut args, "--from")?;
        let resources = option(&mut args, "--resources")?;
        let world = option(&mut args, "--world")?;
        let hooks = option(&mut args, "--hooks")?;
        let lang = option(&mut args, "--lang")?;
        let plan = option(&mut args, "--plan")?;
        let waves = option(&mut args, "--waves")?;
        let offline = take_flag(&mut args, "--offline");
        let path = |i: usize| args.get(i).map(Path::new).ok_or(USAGE.to_owned());
        let rest = || args.get(2..).unwrap_or_default().to_vec();
        let log = &|line: String| println!("{line}");
        match args.first().map(String::as_str) {
            Some("import") => pipeline::import(path(1)?, path(2)?, log).map(drop),
            Some("inventory") => pipeline::inventory(path(1)?, offline, log).map(drop),
            Some("fetch") => {
                let work = path(1)?;
                let records: Vec<Record> = pipeline::read_json(&work.join("inventory.json"))?;
                let only = rest();
                let want = |r: &Record| {
                    if only.is_empty() {
                        pipeline::portable(r)
                    } else {
                        only.contains(&r.key)
                    }
                };
                fetch::fetch(
                    work,
                    &records,
                    from.as_deref(),
                    &want,
                    horizon_addresses::MODPACK_DOWNLOAD_HOSTS,
                    log,
                )
                .map(drop)
            }
            Some("carry") => {
                pipeline::carry(path(1)?, resources.as_deref(), &rest(), log).map(drop)
            }
            Some("tachyon") if args.len() == 2 => {
                println!("{}", horizon_port_pack::tachyon::report(path(1)?)?);
                Ok(())
            }
            Some("playtest") => {
                let selection = playtest::Selection {
                    plan: plan.clone(),
                    waves: waves
                        .as_ref()
                        .and_then(|w| w.to_str())
                        .map(|w| w.split(',').map(str::to_owned).collect())
                        .unwrap_or_default(),
                };
                if selection.plan.is_some() == selection.waves.is_empty() {
                    return Err("--plan and --waves go together".into());
                }
                let s = playtest::build(path(1)?, path(2)?, &selection, log)?;
                println!(
                    "{} mods, {} data packs, {} quest chapters; see {}",
                    s.mods.len(),
                    s.datapacks.len(),
                    s.quest_chapters,
                    path(2)?.join("README.txt").display()
                );
                Ok(())
            }
            Some("quests") => quests(path(1)?, path(2)?, lang.as_deref()),
            Some("report") => {
                let work = path(1)?;
                pipeline::report(work, log)?;
                println!("{}", work.join("coverage.md").display());
                Ok(())
            }
            Some("check") => {
                let c = horizon_port_pack::check::check(path(1)?, path(2)?)?;
                println!("{}: {}. {}", c.mod_id, c.verdict.label(), c.summary);
                for p in &c.ports {
                    println!("  ports: {p}");
                }
                for s in &c.skipped {
                    println!("  skipped: {s}");
                }
                Ok(())
            }
            Some("port") => {
                let work = path(2)?;
                pipeline::import(path(1)?, work, log)?;
                pipeline::inventory(work, offline, log)?;
                pipeline::port(
                    work,
                    resources.as_deref(),
                    from.as_deref(),
                    horizon_addresses::MODPACK_DOWNLOAD_HOSTS,
                    log,
                )?;
                println!("{}", work.join("coverage.md").display());
                Ok(())
            }
            Some("upgrade-datapack") => {
                let pack = path(1)?;
                let out = match &world {
                    Some(world) => {
                        let name = pack.file_stem().unwrap_or_default().to_string_lossy();
                        world.join("datapacks").join(format!("{name}-26.3"))
                    }
                    None => path(2)?.to_path_buf(),
                };
                let report = upgrade::upgrade_into(pack, &out)?;
                for line in report.lines() {
                    println!("{line}");
                }
                println!("{}", out.display());
                Ok(())
            }
            Some("events") => {
                let catalog = match &hooks {
                    Some(file) => std::fs::read_to_string(file)
                        .map_err(|e| format!("{}: {e}", file.display()))?,
                    None => events::CATALOG.to_owned(),
                };
                print!("{}", events::report(path(1)?, &catalog)?);
                Ok(())
            }
            _ => Err(USAGE.to_owned()),
        }
    })();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn quests(from: &Path, out: &Path, lang: Option<&Path>) -> Result<(), String> {
    let folder = ftb_quests::locate(from)
        .ok_or_else(|| format!("{}: no FTB Quests chapters there", from.display()))?;
    let lang = lang.and_then(Path::to_str).unwrap_or("en_us");
    let converted = ftb_quests::convert(&folder, lang)?;
    ftb_quests::write(out, &converted)?;
    let report = &converted.report;
    println!(
        "{} chapters, {} quests, {} tasks, {} rewards, {} reward tables, {} filters as tags",
        report.chapters,
        report.quests,
        report.tasks,
        report.rewards,
        report.reward_tables,
        report.filter_tags
    );
    let mut notes = std::collections::BTreeMap::<&str, usize>::new();
    for note in &report.notes {
        *notes.entry(note.what).or_default() += 1;
    }
    for (what, times) in notes {
        println!("  {times} x {what}");
    }
    println!("{}", out.join(ftb_quests::REPORT_FILE).display());
    Ok(())
}

/// Removes `--name <value>` from `args`.
fn option(args: &mut Vec<String>, name: &str) -> Result<Option<PathBuf>, String> {
    match args.iter().position(|a| a == name) {
        Some(i) if i + 1 < args.len() => {
            let value = args.remove(i + 1);
            args.remove(i);
            Ok(Some(PathBuf::from(value)))
        }
        Some(_) => Err(USAGE.to_owned()),
        None => Ok(None),
    }
}

fn take_flag(args: &mut Vec<String>, name: &str) -> bool {
    let before = args.len();
    args.retain(|a| a != name);
    args.len() != before
}
