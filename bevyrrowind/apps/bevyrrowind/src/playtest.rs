//! `bevyrrowind playtest <name> [--window [--stay]]`: a file of `base/playtests/`, or every file of a folder there (`quests`), played by the test player (`superfargoth/docs/specs/playtest.md`).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use bevy::prelude::*;
use bevy::window::{PresentMode, PrimaryWindow};
use bevy::winit::{UpdateMode, WinitSettings};
use mw_game_core::exterior::Settled;
use mw_install::MorrowindInstall;
use sf_app_bevy::AppPhase;
use sf_diag_bevy::sf_diag::crash;
use sf_playtest::{About, Playthrough, Skill, Start, State as Played, Target, Travel};
use sf_playtest_bevy::sf_ui_bevy::ScreenStackRes;
use sf_playtest_bevy::{Host, LOADS_MOST, Listed, Outcome, Play, Playtest, batch, begin, leave_unsaved};
use sf_world_bevy::{ActiveWorldspace, FadeTransition, RevealGate, Streaming};

/// Pages about failed steps, crash reports, and each playthrough's own user folder.
pub(crate) const FOLDER: &str = "target/playtest";
/// Updates after the last step.
const AFTER: u32 = 120; // tunables: const (what the last step set going still reaches the log)

/// How the command line wants it played.
#[derive(Clone, Default)]
pub(crate) struct How {
    pub window: Option<Window>,
    /// Each file of a folder in a start of its own.
    pub alone: bool,
    /// The bake's folder, if it is not the usual one.
    pub cache: Option<PathBuf>,
}

pub(crate) fn run(morrowind: Option<&Path>, profile: &str, name: &str, how: How) -> crate::Result {
    let How { window, alone, cache } = how;
    sf_playtest::plain_name(name)?;
    let user = Path::new(FOLDER).join("user").join(name);
    mw_boot_bevy::mods::select(mw_boot_bevy::mods::Selection { user_data: Some(user.clone()), profile: profile.to_owned() });
    let (install, _) = MorrowindInstall::detect(morrowind)?;
    let (vfs, _) = crate::load(&install, false)?;
    let files = Playthrough::names(&vfs, name);
    if !files.is_empty() {
        if window.is_some() {
            return Err(format!("{name} is a folder of playthroughs: only one of them can be watched, such as {}", files[0]).into());
        }
        return folder((&install, cache.as_deref()), &vfs, name, &files, &user, alone);
    }
    let play = Playthrough::read(&vfs, name)?;
    let skill = Skill::read(&vfs, &play.skill)?;
    println!("playtest {name}: {} ({} steps, seed {}, skill {})", play.description, play.steps.len(), play.seed, play.skill);
    let todo = Play { name, play: &play, skill: &skill, reports: Path::new(FOLDER), after: AFTER };
    if let Some(window) = window {
        empty(&user)?;
        return watched((&install, cache.as_deref()), todo, window);
    }
    let (outcome, _) = todo.run(|| Game::new((&install, cache.as_deref()), &play.start, &user))?;
    let how = if outcome == Outcome::Passed && play.travel == Travel::Jump { ", by jumps" } else { "" };
    println!("playtest {name}: {outcome}{how}");
    println!("playtest {name}: what its frames cost the CPU, step by step: {}", todo.frames(false).display());
    if outcome == Outcome::Passed { Ok(()) } else { Err(format!("{name} is red: see {}", todo.report(false).display()).into()) }
}

/// Every playthrough of a folder, one line each: in one life of the game while they pass ([`Game::back`]) unless each is to be `alone`, all as one user.
fn folder(install: Baked, vfs: &sf_vfs::Vfs, name: &str, files: &[String], user: &Path, alone: bool) -> crate::Result {
    let read = |file: &String| {
        let play = Playthrough::read(vfs, file).map_err(|e| e.to_string())?;
        let skill = Skill::read(vfs, &play.skill).map_err(|e| e.to_string())?;
        Ok((play, skill))
    };
    let quests: Vec<Listed> = files.iter().map(|file| (file.clone(), read(file))).collect();
    println!("playtest {name}: {} playthroughs", quests.len());
    let lines = batch(&quests, Path::new(FOLDER), AFTER, alone, |play| Game::new(install, &play.start, user), |line| println!("playtest {line}"));
    // Once more together: the game's own log stands between them.
    println!("\nplaytest {name}:");
    for line in &lines {
        println!("  {line}");
    }
    let failed = lines.iter().filter(|l| !l.passed()).count();
    if failed > 0 {
        return Err(format!("{name}: {failed} of {} are red; their pages: {FOLDER}/{name}/", lines.len()).into());
    }
    println!("playtest {name}: all {} passed", lines.len());
    Ok(())
}

/// The playthrough's own folder ([`FOLDER`]), as on a new machine, but for the intro videos: they hold the main menu back until they
/// have played, and no playthrough is about them (BG-492).
fn empty(user: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(user) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    std::fs::create_dir_all(user)?;
    std::fs::write(user.join(mw_exterior_bevy::INTRO_SEEN_FILE), "")
}

/// The install, and the folder of its bake if it is not the usual one.
type Baked<'a> = (&'a MorrowindInstall, Option<&'a Path>);

/// The game where a playthrough starts: its main menu, or a test level (`base/levels/`) with the player in it.
fn options((install, cache): Baked, start: &Start) -> crate::Result<(Arc<sf_vfs::Vfs>, mw_exterior_bevy::exterior::ExteriorOptions)> {
    match start {
        Start::MainMenu => crate::play_options(install, None, cache.map(Path::to_owned)),
        Start::Level(level) => crate::level::options(install, level, crate::default_flags(cache.map(Path::to_owned))),
    }
}

/// The whole game without a window, at the playthrough's start.
struct Game<'a> {
    install: Baked<'a>,
    start: Start,
    user: PathBuf,
    /// The folder is this life's: emptied before the first start; what is saved there is there at the next.
    emptied: bool,
}

impl<'a> Game<'a> {
    fn new(install: Baked<'a>, start: &Start, user: &Path) -> Self {
        Self { install, start: start.clone(), user: user.to_owned(), emptied: false }
    }
}

impl Host for Game<'_> {
    fn app(&mut self) -> Result<App, String> {
        if !std::mem::replace(&mut self.emptied, true) {
            empty(&self.user).map_err(|e| format!("{}: {e}", self.user.display()))?;
        }
        let (vfs, options) = options(self.install, &self.start).map_err(|e| e.to_string())?;
        let mut app = mw_exterior_bevy::exterior::build(vfs, options, true).map_err(|e| e.to_string())?;
        app.add_plugins(mw_playtest_bevy::PlaytestGamePlugin)
            .insert_resource(bevy::time::TimeUpdateStrategy::FixedTimesteps(1))
            // What desktop GPUs take, so the textures load.
            .insert_resource(bevy::image::CompressedImageFormatSupport(bevy::image::CompressedImageFormats::BC))
            .add_systems(First, unseen)
            .add_systems(Update, settle);
        app.finish();
        app.cleanup();
        mw_playtest_bevy::saves_at_a_tick(&mut app);
        app.update();
        Ok(app)
    }

    fn loads(&self, world: &World) -> bool {
        loads(world)
    }

    fn waits_for(&self, world: &World) -> String {
        waits_for(world)
    }

    fn panics(&self) -> u64 {
        crash::panics()
    }

    /// The menu of the same game: its content is not loaded again. A level has none, it is opened anew.
    fn back(&mut self, mut played: App) -> Result<App, String> {
        if self.start == Start::MainMenu {
            leave_unsaved(&mut played, &self.user)?;
            return Ok(played);
        }
        drop(played);
        self.emptied = false;
        self.app()
    }
}

/// The world is built, streams in for the first time, or a door's black screen waits for what is behind it.
fn loads(world: &World) -> bool {
    match world.get_resource::<State<AppPhase>>().map(State::get) {
        Some(AppPhase::Loading) => true,
        Some(AppPhase::InGame) => !world.contains_resource::<Settled>() || world.get_resource::<FadeTransition>().is_some_and(FadeTransition::is_holding),
        _ => false,
    }
}

/// What the loading screen, the first streaming or a door's black waits for: what is in, what the reveal's gate is at, and the oldest loads.
fn waits_for(world: &World) -> String {
    const OLDEST: usize = 5; // tunables: const (log format)
    let phase = world.get_resource::<State<AppPhase>>().map(State::get);
    let Some(streaming) = world.get_resource::<Streaming>() else { return format!("{phase:?}, no streaming yet") };
    let here = world.get_resource::<ActiveWorldspace>().and_then(|w| w.0.clone());
    let held: Vec<_> = streaming.held().into_iter().filter(|(_, n)| *n > 0).map(|(name, n)| format!("{name} {n}")).collect();
    let requests: Vec<_> = streaming.scheduler().requests().collect();
    let oldest: Vec<_> = requests
        .iter()
        .take(OLDEST)
        .map(|r| format!("{} {} {:?} {:?} to {:?} ({:?}, {} done, {:.0} s old)", r.worldspace.as_str(), r.cell, r.kind, r.stage, r.target, if r.running { "at work" } else { "waits" }, r.progress, streaming.now() - r.created))
        .collect();
    let gate = world.get_resource::<RevealGate>().map(|g| (g.is_holding(), g.cpu_ready(), g.progress()));
    format!(
        "{phase:?} in {:?}, its directory in: {}, burst {}, idle {}, reveal (holds, cells and textures in, progress) {gate:?}; held: {}; {} loads, the oldest: {}",
        here.as_ref().map(sf_world::WorldspaceId::as_str),
        here.as_ref().is_some_and(|w| streaming.has_directory(w)),
        streaming.in_burst(),
        streaming.is_idle(),
        held.join(", "),
        requests.len(),
        oldest.join("; ")
    )
}

/// Without a window nobody sees a fade: a travel is over when its place is there. Its patience is counted in the game's time, which runs
/// ahead of the disk here, so the runner's own (`loads`) takes its place. Nothing compiles pipelines either: the loading screen does not wait
/// for them. A new world has the defaults of both again: each frame.
fn unseen(fade: Option<ResMut<FadeTransition>>, gate: Option<ResMut<RevealGate>>) {
    if let Some(mut gate) = gate.filter(|g| g.precompile_max_secs > 0.0) {
        gate.precompile_max_secs = 0.0;
    }
    if let Some(mut fade) = fade.filter(|f| f.fade_secs > 0.0) {
        (fade.fade_secs, fade.max_hold_secs) = (0.0, f32::INFINITY);
    }
}

/// The frame rate the game is held against: the target lines of the perf panel (F3).
fn target(world: &World) -> Option<Target> {
    let [median, p99] = mw_devtools_bevy::perf_panel::target_ms(world)?;
    Some(Target { median_ms: f64::from(median), p99_ms: f64::from(p99) })
}

/// The start counts as streamed in once the streaming is idle: the terrain's levels, which the game waits for too, come from a GPU.
fn settle(mut commands: Commands, phase: Option<Res<State<AppPhase>>>, streaming: Option<Res<Streaming>>, here: Option<Res<ActiveWorldspace>>, done: Option<Res<Settled>>) {
    let (Some(phase), Some(streaming), Some(here)) = (phase, streaming, here) else { return };
    if done.is_none() && *phase.get() == AppPhase::InGame && here.0.as_ref().is_some_and(|w| streaming.has_directory(w)) && streaming.is_idle() {
        commands.insert_resource(Settled);
    }
}

/// The game's window.
#[derive(Clone, Copy)]
pub(crate) struct Window {
    /// It stays open after the end.
    pub stay: bool,
}

/// How far a playthrough in a window has got, seen from outside the app: that is gone when the window is.
#[derive(Clone, Debug, Default, PartialEq)]
struct Watched {
    /// `None`: not begun.
    state: Option<Played>,
    /// The step that is on, counted from 1, of how many.
    step: (usize, usize),
    waits_for_a_new_start: bool,
}

impl Watched {
    /// What it came to when the window closed; an error is a red run.
    fn end(&self, name: &str) -> Result<String, String> {
        let (at, of) = self.step;
        match &self.state {
            None => Err(format!("{name}: the window closed before the first step")),
            Some(Played::Passed) => Ok("passed".to_owned()),
            Some(Played::Failed(failure)) => Err(format!("{name} is red: {failure}")),
            Some(Played::Running) if self.waits_for_a_new_start => {
                Ok(format!("steps 1 to {} of {of} passed; step {at} starts the game again, which one process with a window can't: play the rest without --window", at - 1))
            }
            Some(Played::Running) => Err(format!("{name}: the window closed at step {at} of {of}, before the end")),
        }
    }
}

/// While a playthrough runs no frame waits for the monitor, whatever the settings say; the setting comes back with the person's next change or start.
fn unpaced(test: Option<Res<Playtest>>, mut windows: Query<&mut bevy::window::Window, With<PrimaryWindow>>) {
    if test.is_none_or(|t| *t.state() != Played::Running) {
        return;
    }
    for mut window in windows.iter_mut().filter(|w| w.present_mode != PresentMode::AutoNoVsync) {
        window.present_mode = PresentMode::AutoNoVsync;
    }
}

/// In the real window at normal speed. A window can be opened once per process, so a file that quits and starts again ends there.
fn watched(install: Baked, todo: Play, window: Window) -> crate::Result {
    let (vfs, options) = options(install, &todo.play.start)?;
    let preset = format!("{:?}", options.quality);
    let panics = crash::panics();
    let mut app = mw_exterior_bevy::exterior::build(vfs, options, false)?;
    let (play, skill, name, page) = (todo.play.clone(), todo.skill.clone(), todo.name.to_owned(), todo.report(false));
    let frames = todo.frames(false);
    let mut loads_since: Option<Instant> = None;
    let seen: Arc<Mutex<Watched>> = Arc::new(Mutex::new(Watched { step: (0, play.steps.len()), ..Watched::default() }));
    let note = seen.clone();
    // A page of an older run says nothing about this one, however it ends.
    for old in [&page, &frames] {
        _ = std::fs::remove_file(old);
    }
    // As a benchmark does (`mw_devtools_bevy::perf`): Bevy holds a window nobody is in at 60 Hz, and vsync measures the monitor.
    app.insert_resource(WinitSettings { focused_mode: UpdateMode::Continuous, unfocused_mode: UpdateMode::Continuous }).add_systems(First, unpaced);
    app.add_plugins(mw_playtest_bevy::PlaytestGamePlugin).add_systems(Last, move |world: &mut World| {
        if !world.contains_resource::<Playtest>() {
            // The words and the keys are there once the first screen is; a level has none that hears keys, but is there at once.
            let there = match play.start {
                Start::MainMenu => world.get_resource::<ScreenStackRes>().is_some_and(|s| s.0.input_target().is_some()),
                Start::Level(_) => world.contains_resource::<Settled>(),
            };
            if there
                && let Err(e) = begin(world, &play, &skill)
            {
                eprintln!("playtest {name}: {e}");
                world.write_message(AppExit::error());
            }
            return;
        }
        let loading = loads(world);
        let mut test = world.resource_mut::<Playtest>();
        test.set_waits(loading);
        if !loading {
            loads_since = None;
        } else if *test.state() == Played::Running && loads_since.get_or_insert_with(Instant::now).elapsed() > LOADS_MOST {
            let why = format!("the game loads and loads: {}", waits_for(world));
            world.resource_mut::<Playtest>().give_up(&why);
        }
        // Once it has passed the keys may be a person's: what breaks then is not the playthrough's.
        if crash::panics() > panics && *world.resource::<Playtest>().state() == Played::Running {
            world.resource_mut::<Playtest>().broke("something in the game panicked on another thread: see the log");
        }
        let test = world.resource::<Playtest>();
        let now = Watched { state: Some(test.state().clone()), step: test.step(), waits_for_a_new_start: test.waits_for_a_new_start() };
        let mut was = note.lock().unwrap_or_else(PoisonError::into_inner);
        if *was == now {
            return;
        }
        let ended = now.state != was.state && now.state != Some(Played::Running);
        // As far as a window goes: a file that starts the game again ends there.
        if ended || (now.waits_for_a_new_start && !was.waits_for_a_new_start) {
            let build = if cfg!(debug_assertions) { "dev" } else { "release" };
            let window = world.try_query_filtered::<&bevy::window::Window, With<PrimaryWindow>>().and_then(|mut q| {
                q.iter(world).next().map(|w| format!("{} x {} px, {:?}", w.physical_width(), w.physical_height(), w.present_mode))
            });
            let how = format!("Played by a {build} build in its window ({}), start preset {preset}, at normal speed", window.unwrap_or_default());
            let table = test.frames().page(&About { name: &name, seed: play.seed, steps: &play.steps, how: &how, target: target(world) });
            match frames.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&frames, table)) {
                Ok(()) => println!("playtest {name}: its frames, step by step: {}", frames.display()),
                Err(e) => eprintln!("{}: {e}", frames.display()),
            }
        }
        *was = now;
        if !ended {
            return;
        }
        if let (Some(text), Some(folder)) = (test.report(&name), page.parent())
            && let Err(e) = std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&page, text))
        {
            eprintln!("{}: {e}", page.display());
        }
        println!("playtest {name}: {}", was.end(&name).unwrap_or_else(|red| red));
        if window.stay {
            println!("playtest {name}: the keys are yours; close the window when you are done");
        } else {
            world.write_message(AppExit::Success);
        }
    });
    let exit = app.run();
    let end = seen.lock().unwrap_or_else(PoisonError::into_inner).end(todo.name)?;
    if let AppExit::Error(code) = exit {
        return Err(format!("{}: the game ended with an error ({code})", todo.name).into());
    }
    if !window.stay && crash::panics() > panics {
        return Err(format!("{}: something in the game panicked on another thread: see the log", todo.name).into());
    }
    println!("playtest {}: {end}", todo.name);
    Ok(())
}

#[cfg(test)]
mod tests {
    use sf_playtest::Failure;

    use super::*;

    /// A folder is made of the name, and emptied: nothing is touched before it is looked at.
    #[test]
    fn a_name_that_leads_elsewhere_is_refused_first() {
        for name in ["../../precious", "a/../b", "..", ""] {
            let e = run(Some(Path::new("no such folder")), "default", name, How::default()).expect_err("no name").to_string();
            assert!(e.contains("is no name of a playthrough"), "{e}");
        }
        let folder = tempfile::tempdir().expect("a folder");
        let user = folder.path().join("m1");
        std::fs::create_dir_all(user.join("saves")).expect("a folder");
        empty(&user).expect("it empties");
        let left: Vec<_> = std::fs::read_dir(&user).expect("it is there").map(|e| e.expect("an entry").file_name()).collect();
        assert_eq!(left, [mw_exterior_bevy::INTRO_SEEN_FILE], "the saves are gone, and the intro counts as seen");
        assert_eq!(std::fs::read_dir(folder.path()).expect("it is there").count(), 1);
    }

    /// A new world brings the fade back, and it is off again before the next frame's travel.
    #[test]
    fn a_run_nobody_sees_has_no_fades_and_waits_for_the_disk() {
        let mut app = App::new();
        app.init_resource::<FadeTransition>().add_systems(First, unseen);
        for _ in 0..2 {
            let mut gate = RevealGate::default();
            gate.precompile_max_secs = 120.0;
            app.insert_resource(gate);
            app.update();
            assert!(app.world().resource::<RevealGate>().precompile_max_secs <= 0.0, "the loading screen waits for pipelines nobody makes");
            let fade = app.world().resource::<FadeTransition>();
            assert_eq!((fade.fade_secs, fade.max_hold_secs), (0.0, f32::INFINITY));
            FadeTransition::reset(app.world_mut());
        }
    }

    /// The game's own setting asks for vsync; while the playthrough runs the window has none.
    #[test]
    fn frames_do_not_wait_for_the_monitor_while_it_plays() {
        let mut app = App::new();
        app.add_systems(First, unpaced);
        let window = app.world_mut().spawn((bevy::window::Window { present_mode: PresentMode::Fifo, ..default() }, PrimaryWindow)).id();
        let mode = |app: &App| app.world().get::<bevy::window::Window>(window).expect("a window").present_mode;
        app.update();
        assert_eq!(mode(&app), PresentMode::Fifo, "not without a playthrough");
        let vfs = sf_vfs::Vfs::builder().mount(sf_vfs::DirSource::scan("base", concat!(env!("CARGO_MANIFEST_DIR"), "/../../base")).expect("the base")).build();
        app.add_plugins(mw_playtest_bevy::PlaytestGamePlugin);
        let play = Playthrough::read(&vfs, "bench-fight").expect("the file");
        let skill = Skill::read(&vfs, &play.skill).expect("the skill");
        let play = Playthrough { steps: vec![play.steps[0].clone()], ..play };
        begin(app.world_mut(), &play, &skill).expect("the verb");
        app.world_mut().run_system_cached(unpaced).expect("it runs");
        assert_eq!(mode(&app), PresentMode::AutoNoVsync);
    }

    #[test]
    fn a_window_closed_too_early_is_red() {
        let at = |state, step, waits_for_a_new_start| Watched { state, step: (step, 9), waits_for_a_new_start }.end("m1");
        assert!(at(None, 0, false).is_err());
        let e = at(Some(Played::Running), 4, false).expect_err("not at its end");
        assert!(e.contains("step 4 of 9"), "{e}");
        let failure = Failure { step: 4, verb: "use".to_owned(), tick: sf_playtest::Sight::default().tick, why: "why".to_owned() };
        assert!(at(Some(Played::Failed(failure)), 4, false).expect_err("a red step").contains("why"));
        assert_eq!(at(Some(Played::Passed), 10, false), Ok("passed".to_owned()));
        let end = at(Some(Played::Running), 5, true).expect("as far as a window goes");
        assert!(end.contains("1 to 4 of 9") && end.contains("step 5 starts the game again"), "{end}");
    }
}
