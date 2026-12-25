//! `cargo run -p sf_sample`: the main menu, for `levels/start.ron`; with a level named, straight into `levels/<level>.ron`;
//! with a file named (`<path>.ron`, another game's level say), into that one. The log says what of it the sample does not have.
//! With the folder of a generated world named (`scrib-worldgen world`), into that world.
//! `cargo run -p sf_sample -- --mod <folder> [level]` plays the mod in that folder over the sample (`docs/starter-guide.md`).
//! `--set <name>=<value>` and `--tunables <file.toml>`, as often as one likes, change the game's numbers for this run.
//! `cargo run --release -p sf_sample -- [--mod <folder>] --bench <name>` measures `benchmarks/<name>.ron` and prints where its report is.
//! With `--ab <name>=<A>,<B>`, as often as one likes, a benchmark without a way compares two values of a number in one run.

use std::error::Error;
use std::path::PathBuf;
use std::process::{ExitCode, Termination};

use bevy::prelude::*;
use sf_sample::{Content, DevTools, SamplePlugin, ViewPlugin};

/// Where this user's programs keep their data; beside the game when the system names no such place.
fn user_folder() -> PathBuf {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let data = var("APPDATA").or_else(|| var("XDG_DATA_HOME")).or_else(|| Some(var("HOME")?.join(".local/share")));
    data.map_or_else(|| PathBuf::from("userdata"), |d| d.join("sf_sample"))
}

/// Another number at every start: the clock's.
fn seed() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    sf_rpg::loot::seed(&[since.as_secs(), since.subsec_nanos().into()])
}

const USAGE: &str = "usage: sf_sample [--mod <folder>] [--set <name>=<value>] [--tunables <file>] [<level> | <file>.ron | <world folder> | --bench <name> [--ab <name>=<A>,<B>]]";

/// What the command line asks for.
#[derive(Default)]
struct Asked {
    /// The mod's folder.
    folder: Option<PathBuf>,
    level: Option<String>,
    benchmark: Option<String>,
    /// What the benchmark compares, `name=A,B` each.
    ab: Vec<String>,
    /// `name=value` each.
    set: Vec<String>,
    /// Files of such.
    tunables: Vec<PathBuf>,
}

fn asked(mut args: impl Iterator<Item = String>) -> Result<Asked, String> {
    let mut asked = Asked::default();
    while let Some(arg) = args.next() {
        let free = asked.level.is_none() && asked.benchmark.is_none();
        match arg.as_str() {
            "--mod" if asked.folder.is_none() => asked.folder = Some(args.next().ok_or(USAGE)?.into()),
            "--set" => asked.set.push(args.next().ok_or(USAGE)?),
            "--tunables" => asked.tunables.push(args.next().ok_or(USAGE)?.into()),
            "--ab" => asked.ab.push(args.next().ok_or(USAGE)?),
            "--bench" if free => asked.benchmark = Some(args.next().ok_or(USAGE)?),
            word if free && !word.starts_with('-') => asked.level = Some(arg),
            _ => return Err(format!("{arg}?\n{USAGE}")),
        }
    }
    Ok(asked)
}

fn run() -> Result<AppExit, Box<dyn Error>> {
    let Asked { folder, level, benchmark, ab, set, tunables } = asked(std::env::args().skip(1))?;
    let tools = DevTools::new(&set, &tunables)?.saving_levels_in(user_folder().join("levels"));
    let name = level.as_deref().unwrap_or("start");
    let mut content = match (&folder, &benchmark) {
        (_, Some(benchmark)) => Content::load_benchmark(folder.as_deref(), benchmark),
        (Some(folder), None) => Content::load_mod(folder, name),
        (None, None) => Content::load(name),
    }?;
    content.compare(&ab, &set)?;
    for warning in &content.warnings {
        eprintln!("{warning}");
    }
    let (styles, window) = (content.styles(), content.window());
    let mut game = SamplePlugin::new(content)?.saving_in(user_folder()).seeded(seed()).with_loading();
    for warning in game.warnings() {
        eprintln!("{warning}");
    }
    if level.is_none() {
        game = game.with_menu();
    }
    Ok(App::new().add_plugins((styles, DefaultPlugins.set(window).disable::<TransformPlugin>(), game, ViewPlugin, tools)).run())
}

fn main() -> ExitCode {
    match run() {
        Ok(exit) => exit.report(),
        Err(e) => {
            // As it is written, line by line: it says which file to look at.
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
