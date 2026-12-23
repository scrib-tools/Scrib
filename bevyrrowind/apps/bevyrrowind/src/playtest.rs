//! `bevyrrowind playtest <name> [--window]`: a file of `base/playtests/` played by the test player (`superfargoth/docs/specs/playtest.md`).

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use mw_game_core::exterior::Settled;
use mw_install::MorrowindInstall;
use sf_app_bevy::AppPhase;
use sf_playtest::{Playthrough, Skill, Start, State as Played};
use sf_playtest_bevy::sf_ui_bevy::ScreenStackRes;
use sf_playtest_bevy::{Host, Outcome, Play, Playtest, begin};
use sf_world_bevy::{ActiveWorldspace, RevealGate, Streaming};

/// Pages about failed steps, and each playthrough's own user folder.
const FOLDER: &str = "target/playtest";
/// Updates after the last step.
const AFTER: u32 = 120; // tunables: const (what the last step set going still reaches the log)

pub(crate) fn run(morrowind: Option<&Path>, profile: &str, name: &str, window: bool) -> crate::Result {
    let user = Path::new(FOLDER).join("user").join(name);
    mw_boot_bevy::mods::select(mw_boot_bevy::mods::Selection { user_data: Some(user.clone()), profile: profile.to_owned() });
    let (install, _) = MorrowindInstall::detect(morrowind)?;
    let (vfs, _) = crate::load(&install, false)?;
    let play = Playthrough::read(&vfs, name)?;
    let skill = Skill::read(&vfs, &play.skill)?;
    if play.start != Start::MainMenu {
        return Err(format!("{name}: only `start: MainMenu` is played here").into());
    }
    println!("playtest {name}: {} ({} steps, seed {}, skill {})", play.description, play.steps.len(), play.seed, play.skill);
    let todo = Play { name, play: &play, skill: &skill, reports: Path::new(FOLDER), after: AFTER };
    if window {
        empty(&user)?;
        return watched(&install, todo);
    }
    let (outcome, _) = todo.run(|| Game { install: &install, user: Some(user.clone()) })?;
    println!("playtest {name}: {outcome}");
    if outcome == Outcome::Passed { Ok(()) } else { Err(format!("{name} is red: see {}", todo.report(false).display()).into()) }
}

/// The playthrough's own folder ([`FOLDER`]), as on a new machine.
fn empty(user: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(user) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    std::fs::create_dir_all(user)
}

/// The whole game without a window, on its main menu.
struct Game<'a> {
    install: &'a MorrowindInstall,
    /// To be emptied before the first start; what is saved there is there at the next.
    user: Option<PathBuf>,
}

impl Host for Game<'_> {
    fn app(&mut self) -> Result<App, String> {
        if let Some(user) = self.user.take() {
            empty(&user).map_err(|e| format!("{}: {e}", user.display()))?;
        }
        let (vfs, options) = crate::play_options(self.install).map_err(|e| e.to_string())?;
        let mut app = mw_exterior_bevy::exterior::build(vfs, options, true).map_err(|e| e.to_string())?;
        app.add_plugins(mw_playtest_bevy::PlaytestGamePlugin)
            .insert_resource(bevy::time::TimeUpdateStrategy::FixedTimesteps(1))
            // What desktop GPUs take, so the textures load.
            .insert_resource(bevy::image::CompressedImageFormatSupport(bevy::image::CompressedImageFormats::BC))
            .add_systems(Update, settle);
        app.finish();
        app.cleanup();
        // Nothing compiles pipelines here: the loading screen does not wait for them.
        if let Some(mut gate) = app.world_mut().get_resource_mut::<RevealGate>() {
            gate.precompile_max_secs = 0.0;
        }
        app.update();
        Ok(app)
    }

    fn loads(&self, world: &World) -> bool {
        world.get_resource::<State<AppPhase>>().is_some_and(|p| *p.get() == AppPhase::InGame) && !world.contains_resource::<Settled>()
    }
}

/// The start counts as streamed in once the streaming is idle: the terrain's levels, which the game waits for too, come from a GPU.
fn settle(mut commands: Commands, phase: Option<Res<State<AppPhase>>>, streaming: Option<Res<Streaming>>, here: Option<Res<ActiveWorldspace>>, done: Option<Res<Settled>>) {
    let (Some(phase), Some(streaming), Some(here)) = (phase, streaming, here) else { return };
    if done.is_none() && *phase.get() == AppPhase::InGame && here.0.as_ref().is_some_and(|w| streaming.has_directory(w)) && streaming.is_idle() {
        commands.insert_resource(Settled);
    }
}

/// In the real window at normal speed. A window can be opened once per process, so a file that quits and starts again ends there.
fn watched(install: &MorrowindInstall, todo: Play) -> crate::Result {
    let (vfs, options) = crate::play_options(install)?;
    let mut app = mw_exterior_bevy::exterior::build(vfs, options, false)?;
    let (play, skill, name, page) = (todo.play.clone(), todo.skill.clone(), todo.name.to_owned(), todo.report(false));
    app.add_plugins(mw_playtest_bevy::PlaytestGamePlugin).add_systems(Last, move |world: &mut World| {
        let Some(test) = world.get_resource::<Playtest>() else {
            // The words and the keys are there once the first screen is.
            if world.get_resource::<ScreenStackRes>().is_some_and(|s| s.0.input_target().is_some())
                && let Err(e) = begin(world, &play, &skill)
            {
                eprintln!("playtest {name}: {e}");
                world.write_message(AppExit::error());
            }
            return;
        };
        let exit = match test.state() {
            Played::Running => return,
            Played::Passed => AppExit::Success,
            Played::Failed(failure) => {
                eprintln!("playtest {name}: {failure}");
                if let (Some(text), Some(folder)) = (test.report(&name), page.parent())
                    && let Err(e) = std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&page, text))
                {
                    eprintln!("{}: {e}", page.display());
                }
                AppExit::error()
            }
        };
        world.write_message(exit);
    });
    match app.run() {
        AppExit::Success => { println!("playtest {}: the window closed without a failed step; the log says how far it got", todo.name); Ok(()) }
        AppExit::Error(_) => Err(format!("{} is red", todo.name).into()),
    }
}
