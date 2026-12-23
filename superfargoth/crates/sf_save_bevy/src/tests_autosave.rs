//! Held refusals (the player is dead) and the game's autosave triggers (save.md "Autosave triggers").

use bevy_time::{Time, Virtual};
use sf_save::{SaveMode, SaveReason, SlotDir, StdFs};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use super::*;
use crate::tests::{drain, new_game, save};

#[test]
fn a_held_refusal_answers_every_save_at_once_and_keeps_an_autosave_pending() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    a.insert_resource(Time::<Virtual>::default());
    a.world_mut().resource_mut::<SaveGate>().refuse("the player is dead");
    for req in [SaveRequest::quick(), SaveRequest::slot(SaveReason::Manual), SaveRequest::slot(SaveReason::Exit)] {
        a.world_mut().write_message(req);
        a.update();
        assert_eq!(drain::<SaveDone>(&mut a), [SaveDone(Err(SaveError::Refused("the player is dead".into())))]);
    }
    a.world_mut().write_message(AutosaveTrigger::Travel);
    a.update();
    assert_eq!(drain::<SaveDone>(&mut a), [SaveDone(Err(SaveError::Refused("the player is dead".into())))]);
    for _ in 0..3 {
        a.world_mut().resource_mut::<Time<Virtual>>().advance_by(AUTOSAVE_RETRY);
        a.update();
        assert!(drain::<SaveDone>(&mut a).is_empty(), "retried silently while refused");
    }
    assert_eq!(a.world().resource::<SaveGate>().refusal(), Some("the player is dead"));
    // Allowed again, the pending autosave goes through at its next retry.
    let world = a.world().resource::<SaveSession>().world_id;
    assert_eq!(world, 0, "nothing was saved while refused");
    a.world_mut().resource_mut::<SaveGate>().allow("the player is dead");
    a.world_mut().resource_mut::<Time<Virtual>>().advance_by(AUTOSAVE_RETRY);
    a.update();
    let done = drain::<SaveDone>(&mut a);
    assert_eq!(done.len(), 1, "{done:?}");
    assert_eq!(done[0].0.as_ref().unwrap().reason, SaveReason::Auto);
}

/// BG-393: in a main menu no autosave comes up, waits or is retried, and the next game is not saved for the last one.
#[test]
fn without_a_running_game_no_autosave_comes_up_or_waits() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    a.insert_resource(Time::<Virtual>::default());
    // The tunable's own value is bound in the first frame.
    a.update();
    a.world_mut().resource_mut::<Autosave>().interval = Some(Duration::from_secs(10));
    // One pending from play, as the game ends.
    a.world_mut().resource_mut::<SaveGate>().refuse("the player is dead");
    a.world_mut().write_message(AutosaveTrigger::Travel);
    a.update();
    assert_eq!(drain::<SaveDone>(&mut a).len(), 1);
    a.world_mut().resource_mut::<SaveGate>().allow("the player is dead");

    a.world_mut().resource_mut::<SaveGate>().end_game("no game");
    for _ in 0..30 {
        a.world_mut().write_message(AutosaveTrigger::Rest);
        a.world_mut().resource_mut::<Time<Virtual>>().advance_by(AUTOSAVE_RETRY);
        a.update();
        assert!(drain::<SaveDone>(&mut a).is_empty(), "nothing said in the menu");
    }
    assert_eq!(a.world().resource::<SaveSession>().play_time, Duration::ZERO, "a menu is no play time");
    // What the player asks for is still answered.
    a.world_mut().write_message(SaveRequest::quick());
    a.update();
    assert_eq!(drain::<SaveDone>(&mut a), [SaveDone(Err(SaveError::Refused("no game".into())))]);

    a.world_mut().resource_mut::<SaveGate>().start_game("no game");
    for s in 1..=10 {
        a.world_mut().resource_mut::<Time<Virtual>>().advance_by(AUTOSAVE_RETRY);
        a.update();
        assert_eq!(drain::<SaveDone>(&mut a).len(), usize::from(s == 10), "a full interval of play first ({s} s)");
    }
}

#[test]
fn travel_and_rest_triggers_autosave_behind_their_switches() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    a.add_plugins(TunablesPlugin);
    a.world_mut().write_message(AutosaveTrigger::Travel);
    a.update();
    let done = drain::<SaveDone>(&mut a);
    assert_eq!(done.len(), 1, "{done:?}");
    assert_eq!(done[0].0.as_ref().unwrap().reason, SaveReason::Auto);
    // Both triggers in one frame: one autosave.
    a.world_mut().write_message(AutosaveTrigger::Travel);
    a.world_mut().write_message(AutosaveTrigger::Rest);
    a.update();
    assert_eq!(drain::<SaveDone>(&mut a).len(), 1);
    // The switches are the tunables: off, the trigger saves nothing.
    a.world_mut().write_message(SetTunable::new("save.autosave.on_travel", "false", SetBy::Console));
    a.update();
    assert!(!a.world().resource::<Autosave>().on_travel);
    a.world_mut().write_message(AutosaveTrigger::Travel);
    a.update();
    assert!(drain::<SaveDone>(&mut a).is_empty());
    a.world_mut().write_message(AutosaveTrigger::Rest);
    a.update();
    assert_eq!(drain::<SaveDone>(&mut a).len(), 1, "rest still on");
}

#[test]
fn autosaves_rotate_among_themselves_and_never_replace_a_manual_save() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    let manual = save(&mut a, SaveRequest::slot(SaveReason::Manual)).path;
    let keep = a.world().resource::<SaveConfig>().rotation.auto;
    for _ in 0..keep + 3 {
        a.world_mut().write_message(AutosaveTrigger::Travel);
        a.update();
        assert!(drain::<SaveDone>(&mut a)[0].0.is_ok());
    }
    assert!(manual.exists(), "the manual save survives autosave rotation");
    let world = a.world().resource::<SaveSession>().world_id;
    let slot = SlotDir::world(dir.path(), SaveMode::Single, world);
    let list = slot.list(&StdFs);
    assert_eq!(list.iter().filter(|e| e.reason == SaveReason::Auto).count(), keep);
    assert_eq!(list.iter().filter(|e| e.reason == SaveReason::Manual).count(), 1);
}

/// A tunable's value from the console, applied.
fn set(a: &mut App, name: &str, value: &str) {
    a.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    a.update();
}

/// `min` minutes of play in one frame, then how many saves came out of it.
fn play_minutes(a: &mut App, min: u64) -> usize {
    a.world_mut().resource_mut::<Time<Virtual>>().advance_by(Duration::from_secs(min * 60));
    a.update();
    // No time passes in the next frame.
    a.world_mut().resource_mut::<Time<Virtual>>().advance_by(Duration::ZERO);
    a.update();
    drain::<SaveDone>(a).len()
}

#[test]
fn the_interval_is_a_tunable_and_zero_turns_the_timer_off() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    a.insert_resource(Time::<Virtual>::default());
    a.add_plugins(TunablesPlugin);
    a.update();
    assert_eq!(play_minutes(&mut a, 9), 0);
    assert_eq!(play_minutes(&mut a, 1), 1, "every 10 minutes by default");
    set(&mut a, "save.autosave.interval_min", "3");
    assert_eq!(play_minutes(&mut a, 3), 1);
    set(&mut a, "save.autosave.interval_min", "0");
    assert_eq!(a.world().resource::<Autosave>().interval, None);
    assert_eq!(play_minutes(&mut a, 600), 0, "off");
    a.world_mut().write_message(AutosaveTrigger::Rest);
    a.update();
    a.update();
    assert_eq!(drain::<SaveDone>(&mut a).len(), 1, "the triggers have their own switches");
}

#[test]
fn how_many_are_kept_is_a_tunable() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    a.add_plugins(TunablesPlugin);
    a.update();
    set(&mut a, "save.autosave.keep", "1");
    set(&mut a, "save.quick.keep", "4");
    for _ in 0..6 {
        save(&mut a, SaveRequest::quick());
        save(&mut a, SaveRequest::slot(SaveReason::Auto));
    }
    let list = SlotDir::world(dir.path(), SaveMode::Single, a.world().resource::<SaveSession>().world_id).list(&StdFs);
    let of = |reason| list.iter().filter(|e| e.reason == reason).count();
    assert_eq!((of(SaveReason::Auto), of(SaveReason::Quick)), (1, 4));
}

/// Fewer kept than there are: the next automatic save removes older automatic ones, never a manual save or itself.
#[test]
fn keeping_fewer_never_removes_a_manual_save_or_the_new_one() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    a.add_plugins(TunablesPlugin);
    a.update();
    let manual: Vec<_> = (0..3).map(|_| save(&mut a, SaveRequest::slot(SaveReason::Manual)).path).collect();
    for reason in [SaveReason::Auto, SaveReason::Quick] {
        set(&mut a, "save.autosave.keep", "5");
        set(&mut a, "save.quick.keep", "5");
        let old: Vec<_> = (0..2).map(|_| save(&mut a, SaveRequest::slot(reason)).path).collect();
        for name in ["save.autosave.keep", "save.quick.keep"] {
            // Below the range too: one stays whatever is asked.
            set(&mut a, name, "1");
            set(&mut a, name, "0");
        }
        assert!(old.iter().all(|p| p.exists()), "changing the setting deletes nothing");
        let new = save(&mut a, SaveRequest::slot(reason)).path;
        assert!(new.exists() && !old.iter().any(|p| p.exists()), "{reason}");
    }
    assert!(manual.iter().all(|p| p.exists()));
}

#[test]
fn a_run_without_automatic_saves_writes_only_what_the_player_asks_for() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    a.insert_resource(Time::<Virtual>::default());
    a.world_mut().resource_mut::<Autosave>().enabled = false;
    a.world_mut().write_message(AutosaveTrigger::Travel);
    a.world_mut().write_message(AutosaveTrigger::Rest);
    assert_eq!(play_minutes(&mut a, 60), 0);
    assert_eq!(a.world().resource::<SaveSession>().world_id, 0, "nothing was written");
    save(&mut a, SaveRequest::quick());
}

/// An autosave asked for while a load waits for its cut would save the world being left, or the one just loaded.
#[test]
fn a_load_under_way_drops_an_autosave() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    let quick = save(&mut a, SaveRequest::quick()).path;
    a.insert_resource(LoadTransition { begin: Some(Arc::new(|_: &mut World| {})) });
    a.world_mut().write_message(LoadRequest::path(quick));
    a.update();
    assert!(load_pending(a.world()));
    a.world_mut().write_message(AutosaveTrigger::Rest);
    a.update();
    assert!(apply_pending_load(a.world_mut()));
    a.update();
    a.update();
    assert!(drain::<SaveDone>(&mut a).is_empty());
}
