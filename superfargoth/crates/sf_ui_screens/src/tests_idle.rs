//! What the screens cost while nothing happens, counted in systems that start, never in time.

use bevy::ecs::schedule::{InternedSystemSet, SystemSet};
use sf_ui_bevy::{UiAction, UiActionEvent};

use super::*;
use crate::open::Open;

/// How many systems of `sets` started in one more frame.
fn started(ui: &mut Ui, sets: &[InternedSystemSet]) -> usize {
    let runs = |ui: &Ui| {
        let update = ui.world().resource::<Schedules>().get(Update).unwrap();
        let ours: Vec<_> = sets.iter().flat_map(|set| update.graph().systems_in_set(*set).unwrap()).copied().collect();
        update.systems().unwrap().filter(|(key, _)| ours.contains(key)).map(|(_, s)| s.get_last_run()).collect::<Vec<_>>()
    };
    let before = runs(ui);
    ui.frames(1);
    runs(ui).iter().zip(&before).filter(|(now, before)| now != before).count()
}

fn all() -> [InternedSystemSet; 3] {
    [ScreenSystems::Spawn.intern(), ScreenSystems::Input.intern(), ScreenSystems::Sync.intern()]
}

/// The HUD as in play: every part shown once, nothing changing.
fn playing() -> Ui {
    let mut ui = Ui::with(|app| {
        app.add_plugins(QuestLinePlugin)
            .insert_resource(demo::hud())
            .init_resource::<HudMarks>()
            .init_resource::<HudReticle>()
            .init_resource::<ReplyPanelView>();
    });
    ui.open("hud", HudScreen);
    ui.frames(10);
    ui
}

#[test]
fn with_every_screen_closed_no_screen_system_starts() {
    let mut ui = playing();
    let count: usize = (0..100).map(|_| started(&mut ui, &all())).sum();
    assert_eq!(count, 0);

    ui.world_mut().resource_mut::<HudView>().heading = Some(90.0);
    assert_eq!(started(&mut ui, &all()), 1, "only the part of the HUD that shows it");
    assert_eq!(started(&mut ui, &all()), 0);
}

#[test]
fn an_open_screen_starts_only_its_own_systems() {
    let mut ui = playing();
    open_inventory(&mut ui, 40);
    ui.frames(10);
    let others = [Open::Dialogue, Open::Journal, Open::Container, Open::Trade, Open::Map, Open::Options, Open::Loading].map(|set| set.intern());
    for _ in 0..20 {
        assert_eq!(started(&mut ui, &others), 0);
        assert!(started(&mut ui, &[Open::Inventory.intern()]) > 0);
    }
}

/// A press from before a screen was there is not for it.
#[test]
fn a_screen_does_not_answer_to_what_came_before_it_opened() {
    let mut ui = playing();
    // Written during a frame, as the router does: it can still be read in the next one.
    let press = |mut sent: Local<bool>, mut out: MessageWriter<UiActionEvent>| {
        if !std::mem::replace(&mut *sent, true) {
            out.write(UiActionEvent { action: UiAction::Back, screen: "inventory".into() });
        }
    };
    ui.app.add_systems(Update, press.in_set(UiSystems::Dispatch));
    ui.frames(1);
    let root = open_inventory(&mut ui, 40);
    assert!(ui.world().get_entity(root).is_ok() && ui.world().resource::<ScreenStackRes>().0.is_open("inventory"));
}

/// Closed and opened again, a screen is drawn and answers as the first time.
#[test]
fn a_screen_opened_again_works() {
    let mut ui = playing();
    for _ in 0..2 {
        let root = ui.open("pause", PauseMenuScreen::new(PauseMenuModel::default()));
        assert!(ui.world().get::<Children>(root).is_some_and(|c| !c.is_empty()));
        assert!(ui.focus().is_some());
        ui.world_mut().resource_mut::<ScreenStackRes>().0.close("pause");
        ui.frames(3);
        assert!(ui.world().get_entity(root).is_err());
        assert_eq!(started(&mut ui, &all()), 0);
    }
}
