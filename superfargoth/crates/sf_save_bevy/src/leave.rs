//! Save on quit (save.md "Save on quit"): the player asks to leave the running game, an [`SaveReason::Exit`] save is
//! written, and only its end lets the app exit or go back to its front end.
//!
//! - [`LeaveRequest`] → [`LeaveEvent::Saving`] → the exit save through the ordinary queue and gate → [`LeaveEvent::Go`].
//!   For [`LeaveTo::Desktop`] the plugin then writes `AppExit` itself, in the next frame's `First`: whatever saves its
//!   own file on `AppExit` (settings) still sees it. For [`LeaveTo::FrontEnd`] the app acts on `Go`.
//! - Nothing traps the player. What no save may capture (the gate refuses, a load runs, a load failed half way, the
//!   switch is off) leaves at once without one ([`LeaveSave::Skipped`]). A save that fails stays in the game once
//!   ([`LeaveEvent::Failed`]: the app tells the player); the next request tries again and leaves either way. A gate that
//!   stays closed or a write that hangs is given up after [`SaveOnExit::max_wait`] of real time (the game may be
//!   paused): an unfinished write leaves at most a temp file, never a broken save.
//! - While leaving, a further request starts no second save (Desktop wins over the front end) and loads are refused
//!   ([`crate::LoadError::Leaving`]).

use std::path::PathBuf;
use std::time::Duration;

use bevy_app::AppExit;
use bevy_ecs::prelude::*;
use bevy_platform::time::Instant;
use sf_save::SaveReason;
use sf_tunables::{Def, Source, Unit, def};

use crate::{LOAD_FAILED, Runner, SaveError, SaveGate, SaveReport, SaveRequest, refusal};

/// `save.on_exit`: save when the player leaves the game.
pub const ON_EXIT: Def<bool> = def!(bool "save.on_exit" = true)
    .help("Write an exit save when the player quits or goes back to the main menu")
    .source(Source::Reference("Luanti src/server.cpp Server::~Server and Endless Sky source/main.cpp save on the way out (save.md \"Save on quit\")"));
/// `save.exit_wait_s`: the longest an exit waits for its save.
pub const EXIT_WAIT_S: Def<f32> = def!(float "save.exit_wait_s" = 10.0)
    .range(0.0, 120.0)
    .unit(Unit::Seconds)
    .help("Real time an exit waits for its save (a closed gate, a hanging disk) before it leaves without it")
    .source(Source::Guess);

/// How leaving saves (`save.on_exit`, `save.exit_wait_s`).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaveOnExit {
    pub on: bool,
    /// Real time.
    pub max_wait: Duration,
}

impl Default for SaveOnExit {
    fn default() -> Self {
        Self { on: ON_EXIT.default_value(), max_wait: Duration::from_secs_f32(EXIT_WAIT_S.default_value()) }
    }
}

/// Where the player leaves to; the further one wins when both are asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LeaveTo {
    /// The app's main menu: the app tears the world down on [`LeaveEvent::Go`].
    FrontEnd,
    /// Out of the app: the plugin writes `AppExit`.
    Desktop,
}

/// Asks to leave the running game, saving first.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LeaveRequest(pub LeaveTo);

/// What became of the exit save.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LeaveSave {
    Saved(PathBuf),
    /// No save was made, and why.
    Skipped(String),
}

/// How a [`LeaveRequest`] goes on.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub enum LeaveEvent {
    /// The exit save is asked for; the app may say so.
    Saving(LeaveTo),
    /// The game may be left now.
    Go { to: LeaveTo, save: LeaveSave },
    /// The save failed and the game goes on; the next request leaves whatever its save does.
    Failed { to: LeaveTo, error: SaveError },
}

/// A leave waiting for its save.
pub(crate) struct Leaving {
    to: LeaveTo,
    since: Instant,
    /// The exit save's answer.
    saved: Option<Result<PathBuf, SaveError>>,
}

/// Whether leaving now would save (for the app's "are you sure" text).
pub fn leaving_saves(world: &World) -> bool {
    world.get_resource::<Runner>().is_some_and(|r| no_save(world, r).is_none())
}

/// Why leaving now makes no save.
fn no_save(world: &World, runner: &Runner) -> Option<String> {
    if !world.resource::<SaveOnExit>().on {
        return Some(format!("{} is off", ON_EXIT.name()));
    }
    if runner.load.is_some() || runner.loading.is_some() || runner.ready.is_some() {
        return Some("a load is running".into());
    }
    if world.resource::<SaveGate>().blockers().any(|b| b == LOAD_FAILED) {
        return Some(LOAD_FAILED.into());
    }
    refusal(world, SaveReason::Exit)
}

/// Takes the frame's requests: the first one queues the exit save.
pub(crate) fn begin(world: &mut World, runner: &mut Runner, asked: impl Iterator<Item = LeaveTo>) {
    let Some(to) = asked.max() else { return };
    if let Some(leaving) = &mut runner.leaving {
        leaving.to = leaving.to.max(to);
        return;
    }
    if let Some(why) = no_save(world, runner) {
        go(world, to, LeaveSave::Skipped(why));
        return;
    }
    runner.leaving = Some(Leaving { to, since: Instant::now(), saved: None });
    runner.saves.push_back(SaveRequest::slot(SaveReason::Exit));
    world.write_message(LeaveEvent::Saving(to));
}

/// A finished save: an exit save answers the leave; any written one clears an earlier failure.
pub(crate) fn note(runner: &mut Runner, reason: SaveReason, done: &Result<SaveReport, SaveError>) {
    if done.is_ok() {
        runner.leave_failed = false;
    }
    if reason == SaveReason::Exit
        && let Some(leaving) = &mut runner.leaving
    {
        leaving.saved = Some(done.as_ref().map(|r| r.path.clone()).map_err(Clone::clone));
    }
}

/// Ends a leave whose save is done, refused meanwhile, or overdue.
pub(crate) fn finish(world: &mut World, runner: &mut Runner) {
    let Some(mut leaving) = runner.leaving.take() else { return };
    let to = leaving.to;
    let queued = runner.saves.iter().any(|r| r.reason == SaveReason::Exit);
    let limit = world.resource::<SaveOnExit>().max_wait;
    let save = match leaving.saved.take() {
        Some(Ok(path)) => LeaveSave::Saved(path),
        Some(Err(SaveError::Refused(why))) => LeaveSave::Skipped(why),
        Some(Err(error)) if !runner.leave_failed => {
            runner.leave_failed = true;
            log::error!("sf_save_bevy: not leaving, the exit save failed: {error}");
            world.write_message(LeaveEvent::Failed { to, error });
            return;
        }
        Some(Err(error)) => LeaveSave::Skipped(error.to_string()),
        None => match no_save(world, runner).filter(|_| queued) {
            Some(why) => LeaveSave::Skipped(why),
            None if leaving.since.elapsed() >= limit => {
                let held = world.resource::<SaveGate>().blockers().collect::<Vec<_>>().join(", ");
                LeaveSave::Skipped(format!("no save after {:.1} s (gate held by [{held}])", limit.as_secs_f32()))
            }
            None => {
                runner.leaving = Some(leaving);
                return;
            }
        },
    };
    // One still queued must not save what comes after.
    runner.saves.retain(|r| r.reason != SaveReason::Exit);
    runner.leave_failed = false;
    go(world, to, save);
}

fn go(world: &mut World, to: LeaveTo, save: LeaveSave) {
    match &save {
        LeaveSave::Saved(path) => log::info!("sf_save_bevy: leaving ({to:?}), saved {}", path.display()),
        LeaveSave::Skipped(why) => log::warn!("sf_save_bevy: leaving ({to:?}) without a save: {why}"),
    }
    world.write_message(LeaveEvent::Go { to, save });
}

/// `Go` to the desktop exits the app (`First`: the frame's own exit writers see it).
pub(crate) fn exit_app(mut events: MessageReader<LeaveEvent>, mut exit: MessageWriter<AppExit>) {
    if events.read().any(|e| matches!(e, LeaveEvent::Go { to: LeaveTo::Desktop, .. })) {
        exit.write(AppExit::Success);
    }
}
