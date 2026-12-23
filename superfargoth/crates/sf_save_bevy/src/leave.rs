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
//! - A leave that makes no exit save still waits, as long, for a quicksave or manual save the player asked for just before.
//! - An app that tears its world down calls [`abandon_session`]: nothing queued may save the empty world, and no load may
//!   end in the next one.
//! - While leaving, a further request starts no second save (Desktop wins over the front end) and loads are refused
//!   ([`crate::LoadError::Leaving`]).

use std::path::PathBuf;
use std::time::Duration;

use bevy_app::AppExit;
use bevy_ecs::prelude::*;
use bevy_platform::time::Instant;
use sf_save::SaveReason;
use sf_tunables::{Def, Source, Unit, def};

use crate::{AutosaveTrigger, LOAD_FAILED, LoadRequest, Runner, SaveDone, SaveError, SaveGate, SaveReport, SaveRequest, refusal, start_held};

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
    /// The exit save is asked for; the app may say so. Not said when only a save the player asked for is waited for.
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
    /// Why it makes no exit save.
    skip: Option<String>,
    /// The exit save's answer, or the error of the player's own save it waits for.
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
    barred(world, runner)
}

/// Why no save can be made now, whatever the switch says.
fn barred(world: &World, runner: &Runner) -> Option<String> {
    if runner.load.is_some() || runner.loading.is_some() || runner.ready.is_some() {
        return Some("a load is running".into());
    }
    if world.resource::<SaveGate>().blockers().any(|b| b == LOAD_FAILED) {
        return Some(LOAD_FAILED.into());
    }
    refusal(world, SaveReason::Exit)
}

/// A save the player pressed a key for.
fn asked_for(reason: SaveReason) -> bool {
    matches!(reason, SaveReason::Quick | SaveReason::Manual)
}

/// One of those can still be written, or any save is being written: the app's exit would cut it off.
fn owed(world: &World, runner: &Runner) -> bool {
    runner.saving.is_some()
        || runner.saves.iter().any(|r| asked_for(r.reason)) && barred(world, runner).is_none()
}

/// A leave has used up half its time: a save still waiting for its picture is written without one.
pub(crate) fn hurried(world: &World, runner: &Runner) -> bool {
    runner.leaving.as_ref().is_some_and(|l| l.since.elapsed() >= world.resource::<SaveOnExit>().max_wait / 2)
}

/// Takes the frame's requests: the first one queues the exit save, if one can be made.
pub(crate) fn begin(world: &mut World, runner: &mut Runner, asked: impl Iterator<Item = LeaveTo>) {
    let Some(to) = asked.max() else { return };
    if let Some(leaving) = &mut runner.leaving {
        leaving.to = leaving.to.max(to);
        return;
    }
    let skip = no_save(world, runner);
    if skip.is_none() {
        runner.saves.push_back(SaveRequest::slot(SaveReason::Exit));
        world.write_message(LeaveEvent::Saving(to));
    }
    runner.leaving = Some(Leaving { to, since: Instant::now(), skip, saved: None });
}

/// A finished save: an exit save answers the leave, and so does the failure of one it waits for instead; any written one clears an earlier failure.
pub(crate) fn note(runner: &mut Runner, reason: SaveReason, done: &Result<SaveReport, SaveError>) {
    if done.is_ok() {
        runner.leave_failed = false;
    }
    let Some(leaving) = &mut runner.leaving else { return };
    let lost = leaving.skip.is_some() && asked_for(reason) && done.as_ref().is_err_and(|e| !matches!(e, SaveError::Refused(_)));
    if reason == SaveReason::Exit || lost {
        leaving.saved = Some(done.as_ref().map(|r| r.path.clone()).map_err(Clone::clone));
    }
}

/// Ends a leave whose save is done, refused meanwhile, or overdue.
pub(crate) fn finish(world: &mut World, runner: &mut Runner) {
    let Some(mut leaving) = runner.leaving.take() else { return };
    let to = leaving.to;
    if leaving.skip.is_none() && leaving.saved.is_none() && runner.saves.iter().any(|r| r.reason == SaveReason::Exit) {
        leaving.skip = no_save(world, runner);
    }
    if leaving.skip.is_some() {
        runner.saves.retain(|r| r.reason != SaveReason::Exit);
        // An automatic save is waited for, its picture is not.
        if runner.saving.as_ref().is_some_and(|s| !asked_for(s.reason)) {
            start_held(world, runner, true);
        }
    }
    let limit = world.resource::<SaveOnExit>().max_wait;
    let save = match leaving.saved.take() {
        Some(Ok(path)) => LeaveSave::Saved(path),
        Some(Err(SaveError::Refused(why))) => LeaveSave::Skipped(why),
        Some(Err(error)) if !runner.leave_failed => {
            runner.leave_failed = true;
            log::error!("sf_save_bevy: not leaving, the save failed: {error}");
            world.write_message(LeaveEvent::Failed { to, error });
            return;
        }
        Some(Err(error)) => LeaveSave::Skipped(error.to_string()),
        None => match leaving.skip.take_if(|_| !owed(world, runner)) {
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
    // Overdue: a save still held for its picture gets its chance to be written.
    start_held(world, runner, true);
    go(world, to, save);
}

fn go(world: &mut World, to: LeaveTo, save: LeaveSave) {
    match &save {
        LeaveSave::Saved(path) => log::info!("sf_save_bevy: leaving ({to:?}), saved {}", path.display()),
        LeaveSave::Skipped(why) => log::warn!("sf_save_bevy: leaving ({to:?}) without a save: {why}"),
    }
    world.write_message(LeaveEvent::Go { to, save });
}

/// The world is going (the app's teardown): forgets every queued or unread save and load, a load being read or waiting for
/// its cut, a refused autosave's retry and a waiting leave (one to the desktop goes on without a save). A save being
/// written has its snapshot and is finished, without a picture that is not here yet. Queued saves the player asked for are answered [`SaveError::Cancelled`];
/// automatic saves and loads end silently: their hosts go with the world, and the next world must not read an answer
/// meant for the last one. The app refuses saves itself while no world runs ([`SaveGate::end_game`]).
pub fn abandon_session(world: &mut World) {
    let Some(mut runner) = world.remove_resource::<Runner>() else { return };
    for req in std::mem::take(&mut runner.saves) {
        log::info!("sf_save_bevy: the game was left: a queued {} save is dropped", req.reason);
        if asked_for(req.reason) {
            world.write_message(SaveDone(Err(SaveError::Cancelled("the game was left"))));
        }
    }
    if runner.load.take().is_some() | runner.loading.take().is_some() | runner.ready.take().is_some() {
        log::info!("sf_save_bevy: the game was left: the load under way is dropped");
    }
    // The next frame shows no more of this world.
    start_held(world, &mut runner, true);
    runner.auto_retry = None;
    runner.leave_failed = false;
    if let Some(Leaving { to: LeaveTo::Desktop, .. }) = runner.leaving.take() {
        go(world, LeaveTo::Desktop, LeaveSave::Skipped("the game was left".into()));
    }
    world.insert_resource(runner);
    forget::<SaveRequest>(world);
    forget::<LoadRequest>(world);
    forget::<AutosaveTrigger>(world);
}

fn forget<M: Message>(world: &mut World) {
    if let Some(mut messages) = world.get_resource_mut::<Messages<M>>() {
        messages.clear();
    }
}

/// `Go` to the desktop exits the app (`First`: the frame's own exit writers see it).
pub(crate) fn exit_app(mut events: MessageReader<LeaveEvent>, mut exit: MessageWriter<AppExit>) {
    if events.read().any(|e| matches!(e, LeaveEvent::Go { to: LeaveTo::Desktop, .. })) {
        exit.write(AppExit::Success);
    }
}
