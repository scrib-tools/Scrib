//! What every screen plays (`feel.rs`): one cue for one thing done, in every way of doing it, and the way in.

use bevy_ecs::message::Messages;
use sf_records::RecordId;
use sf_ui::motion::{FeelDef, FeelTable, Motion};
use sf_ui_bevy::motion::{UiCue, UiFeel, UiMotion};

use super::*;
use crate::{ListGroup, ListRow, ListScreen, ListScreenModel, ListScreenParts, ScreenBody};

const ACTIONS: [&str; 5] = ["screen.open", "screen.move", "screen.choose", "screen.back", "screen.refuse"];

/// A table where every action's cue is its own name; `more` after it.
fn with_rows(more: &[(&str, &str)]) -> Ui {
    let mut ui = Ui::new();
    let row = |id: &str, cue: &str| {
        let motion = (id == "screen.open").then_some(Motion::Glide);
        (RecordId::new(id), FeelDef { motion, time: motion.map(|_| "long".to_owned()), sound: Some(RecordId::new(cue)), ..FeelDef::default() })
    };
    let table = ACTIONS.iter().map(|a| row(a, a)).chain(more.iter().map(|(id, cue)| row(id, cue))).collect();
    ui.world_mut().insert_resource(UiFeel { table: FeelTable(table), times: [("long".to_owned(), 1000.0)].into(), ..UiFeel::default() });
    ui
}

fn heard(ui: &mut Ui) -> Vec<String> {
    ui.world_mut().resource_mut::<Messages<UiCue>>().drain().map(|c| c.cue.as_str().to_owned()).collect()
}

fn list() -> ListScreen {
    let row = |i: usize| ListRow { key: format!("k{i}"), name: format!("Craft {i}"), ..ListRow::default() };
    ListScreen::new(ListScreenModel { title: "Ash".into(), groups: vec![ListGroup { rows: (0..3).map(row).collect(), ..ListGroup::default() }], ..ListScreenModel::default() })
}

/// Cues are drained after every frame: messages live for two.
fn tap(ui: &mut Ui, button: GamepadButton) -> Vec<String> {
    heard(ui);
    let mut out = Vec::new();
    ui.set_button(button, true);
    ui.frames(1);
    out.extend(heard(ui));
    ui.set_button(button, false);
    for _ in 0..4 {
        ui.frames(1);
        out.extend(heard(ui));
    }
    out
}

#[test]
fn moving_choosing_and_going_back_are_told_once_each() {
    let mut ui = with_rows(&[]);
    let root = ui.open("lockpick", list());
    assert_eq!(tap(&mut ui, GamepadButton::DPadDown), ["screen.move"]);
    assert_eq!(tap(&mut ui, GamepadButton::DPadUp), ["screen.move"]);
    assert!(tap(&mut ui, GamepadButton::DPadUp).is_empty(), "the end of the list: nothing moved");
    assert_eq!(tap(&mut ui, GamepadButton::South), ["screen.choose"]);
    assert!(tap(&mut ui, GamepadButton::LeftThumb).is_empty(), "nothing done");
    let _ = root;
    ui.world_mut().resource_mut::<ScreenStackRes>().0.close("lockpick");
    ui.frames(1);
    assert_eq!(heard(&mut ui), ["screen.back"]);
}

#[test]
fn a_press_on_what_is_off_is_refused_and_one_screen_may_have_its_own_cue() {
    let mut ui = with_rows(&[("screen.refuse.lockpick", "clunk")]);
    let root = ui.open("lockpick", list());
    heard(&mut ui);
    let row = ui.world().get::<ListScreenParts>(root).unwrap().row(0).unwrap();
    ui.world_mut().entity_mut(row).insert(bevy_ui::InteractionDisabled);
    ui.world_mut().trigger(Activate { entity: row });
    ui.frames(1);
    assert_eq!(heard(&mut ui), ["clunk"]);
}

/// A press that closes its screen is one sound, not two.
#[test]
fn a_press_that_closes_the_screen_is_told_as_the_press_only() {
    let mut ui = with_rows(&[]);
    let root = ui.open("lockpick", list());
    heard(&mut ui);
    let row = ui.world().get::<ListScreenParts>(root).unwrap().row(0).unwrap();
    ui.world_mut().trigger(Activate { entity: row });
    ui.world_mut().resource_mut::<ScreenStackRes>().0.close("lockpick");
    ui.frames(1);
    let mut all = heard(&mut ui);
    ui.frames(3);
    all.extend(heard(&mut ui));
    assert_eq!(all, ["screen.choose"]);
}

#[test]
fn a_full_screen_comes_in_once_and_only_its_body_moves() {
    let mut ui = with_rows(&[]);
    let root = ui.open("lockpick", list());
    let body = ui.world().get::<ScreenBody>(root).unwrap().0;
    assert!(ui.world().get::<UiMotion>(body).is_some(), "on its way");
    assert!(ui.world().get::<UiMotion>(root).is_none(), "the ground stands still");
    ui.world_mut().entity_mut(body).remove::<UiMotion>();
    ui.tap(GamepadButton::DPadDown);
    assert!(ui.world().get::<UiMotion>(body).is_none(), "once");
}

/// The bag's own rows (`inventory.*`) are not doubled.
#[test]
fn the_bag_keeps_its_own_cues() {
    let mut ui = with_rows(&[]);
    open_carry(&mut ui, 40);
    let mut all = heard(&mut ui);
    for button in [GamepadButton::DPadRight, GamepadButton::South] {
        all.extend(tap(&mut ui, button));
    }
    ui.world_mut().resource_mut::<ScreenStackRes>().0.close("inventory");
    ui.frames(2);
    all.extend(heard(&mut ui));
    assert!(all.is_empty(), "{all:?}");
}
