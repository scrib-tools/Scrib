//! `cargo run -p sf_sample`: the main menu, for `levels/start.ron`; with a level named, straight into `levels/<level>.ron`.
//! `cargo run -p sf_sample -- --mod <folder> [level]` plays the mod in that folder over the sample (`docs/starter-guide.md`).

use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;

use bevy::prelude::*;
use sf_sample::{Content, SamplePlugin, ViewPlugin};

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

const USAGE: &str = "usage: sf_sample [--mod <folder>] [level]";

/// The mod's folder and the level.
fn asked(mut args: impl Iterator<Item = String>) -> Result<(Option<PathBuf>, Option<String>), String> {
    let (mut folder, mut level) = (None, None);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--mod" if folder.is_none() => folder = Some(args.next().ok_or(USAGE)?.into()),
            word if level.is_none() && !word.starts_with('-') => level = Some(arg),
            _ => return Err(format!("{arg}?\n{USAGE}")),
        }
    }
    Ok((folder, level))
}

fn run() -> Result<(), Box<dyn Error>> {
    let (folder, level) = asked(std::env::args().skip(1))?;
    let name = level.as_deref().unwrap_or("start");
    let content = folder.map_or_else(|| Content::load(name), |f| Content::load_mod(&f, name))?;
    for warning in &content.warnings {
        eprintln!("{warning}");
    }
    let styles = content.styles();
    let mut game = SamplePlugin::new(content)?.saving_in(user_folder()).seeded(seed());
    for warning in game.warnings() {
        eprintln!("{warning}");
    }
    if level.is_none() {
        game = game.with_menu();
    }
    App::new().add_plugins((styles, DefaultPlugins, game, ViewPlugin)).run();
    Ok(())
}

fn main() -> ExitCode {
    let Err(e) = run() else { return ExitCode::SUCCESS };
    // As it is written, line by line: it says which file to look at.
    eprintln!("{e}");
    ExitCode::FAILURE
}
