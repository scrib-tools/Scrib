//! Save on quit (save.md "Save on quit"): the exit is held for its save, and never for good.

use std::io;
use std::path::Path;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};

use sf_save::{ReadSeek, SaveMode, SlotDir};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use super::*;
use crate::tests::{Party, app, drain, new_character, new_game, save, wire, yard};

const HELD: &str = "a bridge is moving";

/// The real file system whose writes fail, or wait for a word on `gate`.
struct FaultyFs {
    fail: Mutex<bool>,
    gate: Mutex<Option<Receiver<()>>>,
}

impl SaveFs for FaultyFs {
    fn write_synced(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        if *self.fail.lock().unwrap() {
            return Err(io::Error::from(io::ErrorKind::StorageFull));
        }
        if let Some(gate) = &*self.gate.lock().unwrap() {
            let _ = gate.recv();
        }
        StdFs.write_synced(path, bytes)
    }
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        StdFs.read(path)
    }
    fn open(&self, path: &Path) -> io::Result<Box<dyn ReadSeek>> {
        StdFs.open(path)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        StdFs.rename(from, to)
    }
    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        StdFs.copy(from, to)
    }
    fn sync_dir(&self, dir: &Path) -> io::Result<()> {
        StdFs.sync_dir(dir)
    }
    fn remove(&self, path: &Path) -> io::Result<()> {
        StdFs.remove(path)
    }
    fn exists(&self, path: &Path) -> bool {
        StdFs.exists(path)
    }
    fn create_dir_all(&self, dir: &Path) -> io::Result<()> {
        StdFs.create_dir_all(dir)
    }
    fn list(&self, dir: &Path) -> io::Result<Vec<PathBuf>> {
        StdFs.list(dir)
    }
    fn list_dirs(&self, dir: &Path) -> io::Result<Vec<PathBuf>> {
        StdFs.list_dirs(dir)
    }
}

fn faulty(app: &mut App) -> (Arc<FaultyFs>, Sender<()>) {
    let (tx, rx) = channel();
    let fs = Arc::new(FaultyFs { fail: Mutex::new(false), gate: Mutex::new(Some(rx)) });
    app.insert_resource(SaveStorage(fs.clone()));
    (fs, tx)
}

fn ask(app: &mut App, to: LeaveTo) {
    app.world_mut().write_message(LeaveRequest(to));
    app.update();
}

/// The app's exit as its runner sees it, `frames` later.
fn exits(app: &mut App, frames: usize) -> bool {
    (0..frames).for_each(|_| app.update());
    app.should_exit() == Some(AppExit::Success)
}

fn exit_saves(app: &App, root: &Path) -> Vec<PathBuf> {
    let world = app.world().resource::<SaveSession>().world_id;
    let list = SlotDir::world(root, SaveMode::Single, world).list(&StdFs);
    list.into_iter().filter(|e| e.reason == SaveReason::Exit && e.meta.is_ok()).map(|e| e.path).collect()
}

fn skipped(events: &[LeaveEvent]) -> Option<&str> {
    events.iter().find_map(|e| match e {
        LeaveEvent::Go { save: LeaveSave::Skipped(why), .. } => Some(why.as_str()),
        _ => None,
    })
}

#[test]
fn the_exit_waits_for_its_save_and_asks_for_one_only() {
    let dir = tempfile::tempdir().unwrap();
    let y = yard();
    let mut a = app(dir.path(), true);
    wire(&mut a);
    a.insert_resource(Party(vec![new_character(&y)]));
    let (_, go) = faulty(&mut a);
    assert!(leaving_saves(a.world()));
    ask(&mut a, LeaveTo::FrontEnd);
    // Pressed again, and a load, while the write is under way.
    ask(&mut a, LeaveTo::Desktop);
    a.world_mut().write_message(LoadRequest::latest(None));
    a.update();
    assert_eq!(drain::<LoadDone>(&mut a), [LoadDone(Err(LoadError::Leaving))]);
    assert!(!exits(&mut a, 5), "held while the save is written");
    assert!(drain::<SaveDone>(&mut a).is_empty());
    go.send(()).unwrap();
    let t = Instant::now();
    while a.world().resource::<SaveSession>().last_path.is_none() {
        assert!(a.should_exit().is_none(), "not before the save is done");
        assert!(t.elapsed() < Duration::from_secs(30), "the save never ended");
        a.update();
    }
    let done = drain::<SaveDone>(&mut a);
    assert_eq!(done.len(), 1, "one save: {done:?}");
    assert_eq!(done[0].0.as_ref().unwrap().reason, SaveReason::Exit);
    assert!(exits(&mut a, 1), "then it exits: the later request was for the desktop");
    assert_eq!(exit_saves(&a, dir.path()).len(), 1);
}

#[test]
fn the_front_end_is_the_apps_to_open() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    save(&mut a, SaveRequest::quick());
    ask(&mut a, LeaveTo::FrontEnd);
    let events = drain::<LeaveEvent>(&mut a);
    let path = exit_saves(&a, dir.path()).pop().expect("an exit save");
    assert_eq!(events, [LeaveEvent::Saving(LeaveTo::FrontEnd), LeaveEvent::Go { to: LeaveTo::FrontEnd, save: LeaveSave::Saved(path) }]);
    assert!(!exits(&mut a, 2));
}

#[test]
fn a_refused_save_leaves_without_one() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    // Refused while also blocked: no point in waiting.
    a.world_mut().resource_mut::<SaveGate>().refuse("the player is dead");
    a.world_mut().resource_mut::<SaveGate>().block(HELD);
    assert!(!leaving_saves(a.world()));
    ask(&mut a, LeaveTo::Desktop);
    assert!(drain::<SaveDone>(&mut a).is_empty());
    assert!(exits(&mut a, 1));
    // The adapter's rule, and a world a load left half applied.
    for blocked in [false, true] {
        let (mut a, _) = new_game(dir.path());
        if blocked {
            a.world_mut().resource_mut::<SaveGate>().block(LOAD_FAILED);
        } else {
            a.world_mut().resource_mut::<SaveGate>().can_save = Some(Arc::new(|_: &World, _| Err("foes nearby".into())));
        }
        ask(&mut a, LeaveTo::Desktop);
        let events = drain::<LeaveEvent>(&mut a);
        assert_eq!(skipped(&events), Some(if blocked { LOAD_FAILED } else { "foes nearby" }));
        assert_eq!(a.world().resource::<SaveSession>().world_id, 0, "nothing was saved");
    }
}

#[test]
fn a_gate_that_stays_closed_is_given_up_after_the_tunable_wait() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    a.add_plugins(TunablesPlugin);
    a.world_mut().resource_mut::<SaveGate>().block(HELD);
    ask(&mut a, LeaveTo::FrontEnd);
    a.update();
    assert_eq!(drain::<LeaveEvent>(&mut a), [LeaveEvent::Saving(LeaveTo::FrontEnd)], "held within the default wait");
    a.world_mut().write_message(SetTunable::new("save.exit_wait_s", "0", SetBy::Console));
    a.update();
    a.update();
    assert_eq!(a.world().resource::<SaveOnExit>().max_wait, Duration::ZERO);
    let events = drain::<LeaveEvent>(&mut a);
    assert!(skipped(&events).is_some_and(|w| w.contains(HELD)), "{events:?}");
    // The save given up does not come later, in the next world.
    a.world_mut().resource_mut::<SaveGate>().unblock(HELD);
    a.update();
    assert!(drain::<SaveDone>(&mut a).is_empty());
}

#[test]
fn a_hanging_write_is_given_up_and_breaks_no_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(dir.path(), true);
    wire(&mut a);
    let (_, go) = faulty(&mut a);
    // The tunable's binding writes the default in the first frame.
    a.update();
    a.world_mut().resource_mut::<SaveOnExit>().max_wait = Duration::ZERO;
    ask(&mut a, LeaveTo::Desktop);
    assert!(exits(&mut a, 1), "left with the write still hanging");
    assert!(exit_saves(&a, dir.path()).is_empty(), "no half save");
    go.send(()).unwrap();
}

#[test]
fn a_failed_save_stays_once_and_the_next_request_leaves() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    let (fs, _tx) = faulty(&mut a);
    *fs.gate.lock().unwrap() = None;
    *fs.fail.lock().unwrap() = true;
    ask(&mut a, LeaveTo::Desktop);
    let events = drain::<LeaveEvent>(&mut a);
    assert!(matches!(&events[1..], [LeaveEvent::Failed { to: LeaveTo::Desktop, error: SaveError::Write(_) }]), "{events:?}");
    assert!(!exits(&mut a, 3), "the player decides");
    // A save that works again clears the warning: a new failure is told again.
    *fs.fail.lock().unwrap() = false;
    drain::<SaveDone>(&mut a);
    save(&mut a, SaveRequest::quick());
    *fs.fail.lock().unwrap() = true;
    ask(&mut a, LeaveTo::Desktop);
    assert!(!exits(&mut a, 3));
    ask(&mut a, LeaveTo::Desktop);
    assert!(exits(&mut a, 1), "asked again: it leaves");
}

#[test]
fn switched_off_it_leaves_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    a.add_plugins(TunablesPlugin);
    a.world_mut().write_message(SetTunable::new("save.on_exit", "false", SetBy::Console));
    a.update();
    a.update();
    assert!(!a.world().resource::<SaveOnExit>().on && !leaving_saves(a.world()));
    ask(&mut a, LeaveTo::Desktop);
    assert!(drain::<SaveDone>(&mut a).is_empty());
    assert!(exits(&mut a, 1));
}

/// The switch off, as the player sets it.
fn switch_off(a: &mut App) {
    a.update();
    a.world_mut().resource_mut::<SaveOnExit>().on = false;
}

/// Updates until a save is answered.
fn until_saved(a: &mut App) -> SaveDone {
    let t = Instant::now();
    loop {
        a.update();
        if let Some(done) = drain::<SaveDone>(a).pop() {
            return done;
        }
        assert!(a.should_exit().is_none(), "not before the save is done");
        assert!(t.elapsed() < Duration::from_secs(30), "the save never ended");
    }
}

/// F5, then out: with the switch off no exit save is made, but the quicksave is on disk before the app exits.
#[test]
fn switched_off_it_still_waits_for_the_players_own_save() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(dir.path(), true);
    wire(&mut a);
    switch_off(&mut a);
    let (_, go) = faulty(&mut a);
    a.world_mut().write_message(SaveRequest::quick());
    ask(&mut a, LeaveTo::Desktop);
    assert!(!exits(&mut a, 5), "held while the quicksave is written");
    assert!(drain::<LeaveEvent>(&mut a).is_empty(), "no exit save is promised");
    go.send(()).unwrap();
    let quick = until_saved(&mut a).0.unwrap();
    assert!(quick.reason == SaveReason::Quick && quick.path.is_file());
    assert!(exits(&mut a, 1));
    assert!(exit_saves(&a, dir.path()).is_empty());

    // One the gate holds is waited for no longer than the limit.
    let (mut a, _) = new_game(dir.path());
    switch_off(&mut a);
    a.world_mut().resource_mut::<SaveGate>().block(HELD);
    a.world_mut().write_message(SaveRequest::slot(SaveReason::Manual));
    ask(&mut a, LeaveTo::Desktop);
    assert!(!exits(&mut a, 3));
    a.world_mut().resource_mut::<SaveOnExit>().max_wait = Duration::ZERO;
    assert!(exits(&mut a, 2));

    // One that fails keeps the player in the game once.
    let (mut a, _) = new_game(dir.path());
    switch_off(&mut a);
    let (fs, _tx) = faulty(&mut a);
    *fs.gate.lock().unwrap() = None;
    *fs.fail.lock().unwrap() = true;
    a.world_mut().write_message(SaveRequest::quick());
    ask(&mut a, LeaveTo::Desktop);
    assert!(!exits(&mut a, 3));
    ask(&mut a, LeaveTo::Desktop);
    assert!(exits(&mut a, 1));
}

/// A load that waits for its cut when the world goes is never applied, and the next one runs to its end.
#[test]
fn an_abandoned_load_never_applies_and_the_next_one_does() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    let old = save(&mut a, SaveRequest::slot(SaveReason::Manual)).path;
    let new = save(&mut a, SaveRequest::slot(SaveReason::Manual)).path;
    a.insert_resource(LoadTransition { begin: Some(Arc::new(|_: &mut World| {})) });
    a.world_mut().write_message(LoadRequest::path(old.clone()));
    a.update();
    assert!(load_pending(a.world()));
    // A second one still queued, and one not read yet.
    a.world_mut().write_message(LoadRequest::path(old.clone()));
    a.update();
    a.world_mut().write_message(LoadRequest::path(old));
    abandon_session(a.world_mut());
    a.update();
    assert!(!apply_pending_load(a.world_mut()), "nothing left to apply at the next cut");
    a.world_mut().write_message(LoadRequest::path(new.clone()));
    a.update();
    assert!(apply_pending_load(a.world_mut()));
    let done = drain::<LoadDone>(&mut a);
    assert_eq!(done.len(), 1, "{done:?}");
    assert_eq!(done[0].0.as_ref().unwrap().path, new);
}

/// A save being written when the world goes is finished, and stays out of the session of a game started meanwhile. Queued
/// ones are dropped; only the player's own is answered.
#[test]
fn an_abandoned_session_finishes_the_write_and_drops_the_queue() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = app(dir.path(), true);
    wire(&mut a);
    let (_, go) = faulty(&mut a);
    a.world_mut().write_message(SaveRequest::quick());
    a.update();
    a.world_mut().write_message(SaveRequest::slot(SaveReason::Auto));
    a.world_mut().write_message(SaveRequest::slot(SaveReason::Manual));
    a.update();
    a.world_mut().write_message(AutosaveTrigger::Travel);
    abandon_session(a.world_mut());
    assert_eq!(drain::<SaveDone>(&mut a), [SaveDone(Err(SaveError::Cancelled("the game was left")))]);
    a.insert_resource(SaveSession::default());
    drop(go);
    let quick = until_saved(&mut a).0.unwrap();
    assert!(quick.reason == SaveReason::Quick && quick.path.is_file());
    assert_eq!((a.world().resource::<SaveSession>().sequence, &a.world().resource::<SaveSession>().last_path), (0, &None));
    for _ in 0..3 {
        a.update();
        assert!(drain::<SaveDone>(&mut a).is_empty(), "the queue is gone");
    }
}

/// An autosave held for its picture when the player quits without an exit save: the exit waits until it is on the disk.
#[test]
fn the_exit_waits_for_an_autosave_held_for_its_picture() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    a.update();
    a.world_mut().resource_mut::<SaveConfig>().background = true;
    a.world_mut().resource_mut::<SaveOnExit>().on = false;
    a.world_mut().resource_mut::<SaveOnExit>().max_wait = Duration::from_secs(3600);
    let mut pictures = a.world_mut().resource_mut::<SavePictures>();
    pictures.set_source(true);
    (pictures.on, pictures.wait) = (true, Duration::from_secs(3600));
    let (_, gate) = faulty(&mut a);
    a.world_mut().write_message(SaveRequest::slot(SaveReason::Auto));
    a.update();
    assert!(a.world().resource::<Runner>().saving.as_ref().is_some_and(|s| s.held.is_some()));
    let went = |a: &mut App| drain::<LeaveEvent>(a).iter().any(|e| matches!(e, LeaveEvent::Go { .. }));
    ask(&mut a, LeaveTo::Desktop);
    for _ in 0..5 {
        assert!(!went(&mut a), "the write is not done");
        a.update();
    }
    gate.send(()).unwrap();
    let mut left = false;
    for _ in 0..2_000 {
        a.update();
        left = went(&mut a);
        if left {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(left);
    let world = a.world().resource::<SaveSession>().world_id;
    let saves = SlotDir::world(dir.path(), SaveMode::Single, world).list(&StdFs);
    assert!(matches!(&saves[..], [s] if s.meta.is_ok()), "{saves:?}");
}
