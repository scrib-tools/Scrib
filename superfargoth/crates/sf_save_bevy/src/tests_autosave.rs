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
