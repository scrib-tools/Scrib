//! `cargo run -p sf_sample`: the main menu, for `levels/start.ron`; with a level named, straight into `levels/<level>.ron`;
//! with a file named (`<path>.ron`, another game's level say), into that one. The log says what of it the sample does not have.
//! With the folder of a generated world named (`scrib-worldgen world`), into that world.
//! `cargo run -p sf_sample -- --mod <folder> [level]` plays the mod in that folder over the sample (`docs/starter-guide.md`).
//! `--set <name>=<value>` and `--tunables <file.toml>`, as often as one likes, change the game's numbers for this run.
//! `cargo run --release -p sf_sample -- [--mod <folder>] --bench <name>` measures `benchmarks/<name>.ron` and prints where its report is.
//! `cargo run -p sf_sample --features net -- --host [port]` opens a game to others (`levels/together.ron` unless a level is named),
//! `-- --join <address>[:port]` goes to it (the main menu's "Join a game" and the pause menu's "Play together" do the same), `--name <name>` says who one is; both on one computer need two names.
//! With `--ab <name>=<A>,<B>`, as often as one likes, a benchmark without a way compares two values of a number in one run.

use std::error::Error;
use std::path::PathBuf;
use std::process::{ExitCode, Termination};

use bevy::prelude::*;
#[cfg(feature = "net")]
use sf_sample::net::{Meeting, Together};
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

#[cfg(not(feature = "net"))]
const USAGE: &str = "usage: sf_sample [--mod <folder>] [--set <name>=<value>] [--tunables <file>] [<level> | <file>.ron | <world folder> | --bench <name> [--ab <name>=<A>,<B>]]";

#[cfg(feature = "net")]
const USAGE: &str = "usage: sf_sample [--mod <folder>] [--set <name>=<value>] [--tunables <file>] [<level> | <file>.ron | <world folder> | --bench <name> [--ab <name>=<A>,<B>]]
       sf_sample [--mod <folder>] [--host [port] | --join <address>[:port]] [--name <name>] [<level> | <file>.ron]";

/// What the command line asks for.
#[derive(Default)]
struct Asked {
    /// The mod's folder.
    folder: Option<PathBuf>,
    level: Option<String>,
    benchmark: Option<String>,
    /// What the benchmark compares, `name=A,B` each.
    ab: Vec<String>,
    /// Open the game to others, or go to theirs.
    #[cfg(feature = "net")]
    meeting: Option<Meeting>,
    /// What the others call this player.
    #[cfg(feature = "net")]
    name: Option<String>,
    /// `name=value` each.
    set: Vec<String>,
    /// Files of such.
    tunables: Vec<PathBuf>,
}

fn asked(args: impl Iterator<Item = String>) -> Result<Asked, String> {
    let mut args = args.peekable();
    let mut asked = Asked::default();
    while let Some(arg) = args.next() {
        let free = asked.level.is_none() && asked.benchmark.is_none();
        match arg.as_str() {
            "--mod" if asked.folder.is_none() => asked.folder = Some(args.next().ok_or(USAGE)?.into()),
            "--set" => asked.set.push(args.next().ok_or(USAGE)?),
            "--tunables" => asked.tunables.push(args.next().ok_or(USAGE)?.into()),
            "--ab" => asked.ab.push(args.next().ok_or(USAGE)?),
            "--bench" if free => asked.benchmark = Some(args.next().ok_or(USAGE)?),
            #[cfg(feature = "net")]
            "--host" if asked.meeting.is_none() => {
                let port = args.peek().and_then(|p| p.parse().ok());
                if port.is_some() {
                    args.next();
                }
                asked.meeting = Some(Meeting::Host(port.unwrap_or(sf_sample::net::PORT)));
            }
            #[cfg(feature = "net")]
            "--join" if asked.meeting.is_none() => asked.meeting = Some(Meeting::Join(args.next().ok_or(USAGE)?)),
            #[cfg(feature = "net")]
            "--name" if asked.name.is_none() => asked.name = Some(args.next().ok_or(USAGE)?),
            word if free && !word.starts_with('-') => asked.level = Some(arg),
            _ => return Err(format!("{arg}?\n{USAGE}")),
        }
    }
    Ok(asked)
}

fn run() -> Result<AppExit, Box<dyn Error>> {
    let asked = asked(std::env::args().skip(1))?;
    #[cfg(feature = "net")]
    let (meeting, player) = (asked.meeting, asked.name);
    let Asked { folder, level, benchmark, ab, set, tunables, .. } = asked;
    let tools = DevTools::new(&set, &tunables)?.saving_levels_in(user_folder().join("levels"));
    #[cfg(feature = "net")]
    if benchmark.is_some() && meeting.is_some() {
        return Err(USAGE.into());
    }
    #[cfg(feature = "net")]
    let level = level.or_else(|| meeting.is_some().then(|| "together".to_owned())); // content: code (the program's own level for it)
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
    #[cfg(feature = "net")]
    // A benchmark and a generated world are played alone; asked for all the same, the latter says so.
    let together = (benchmark.is_none() && (meeting.is_some() || content.can_be_shared()))
        .then(|| {
            // Whoever is logged in, unless they say another name.
            let name = player.or_else(|| ["USER", "USERNAME"].into_iter().find_map(|v| std::env::var(v).ok())).unwrap_or_default();
            let key = sf_sample::net::key(&user_folder(), &name);
            Together::new(&content, meeting, name, key).map(|together| together.keeping_in(user_folder()))
        })
        .transpose()?;
    let (styles, window) = (content.styles(), content.window());
    let mut game = SamplePlugin::new(content)?.saving_in(user_folder()).seeded(seed()).with_loading();
    for warning in game.warnings() {
        eprintln!("{warning}");
    }
    if level.is_none() {
        game = game.with_menu();
    }
    let mut app = App::new();
    app.add_plugins((styles, DefaultPlugins.set(window).disable::<TransformPlugin>(), game, ViewPlugin, tools));
    #[cfg(feature = "net")]
    if let Some(together) = together {
        app.add_plugins(together);
    }
    Ok(app.run())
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
