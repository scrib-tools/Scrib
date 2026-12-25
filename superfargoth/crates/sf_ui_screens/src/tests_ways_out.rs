//! No dead end: from every stock screen, and from a question asked on top of it, the way back by keyboard and by pad.

use sf_ui_bevy::{MessageBoxConfig, MessageBoxes};

use super::tests_legend::STOCK;
use super::*;

/// The way out was asked of the app, which closes the screen then.
#[derive(Resource, Default)]
struct Leaving(bool);

fn note<M: Message + std::fmt::Debug>(mut events: MessageReader<M>, mut leaving: ResMut<Leaving>) {
    leaving.0 |= events.read().any(|e| {
        let e = format!("{e:?}");
        ["Close", "Leave", "Goodbye", "intent: Back"].iter().any(|w| e.contains(w))
    });
}

fn ui() -> Ui {
    Ui::with(|app| {
        app.insert_resource(UiRegistryRes(registry_with_modal()))
            .insert_resource(MessageBoxConfig { screen: "confirm".into(), ..MessageBoxConfig::default() })
            .init_resource::<Leaving>()
            .add_systems(Last, (note::<ChargenScreenEvent>, note::<ComposeScreenEvent>, note::<ContainerEvent>, note::<CraftScreenEvent>))
            .add_systems(Last, (note::<DialogueRequestEvent>, note::<InventoryEvent>, note::<LevelUpScreenEvent>, note::<MapScreenEvent>))
            .add_systems(Last, (note::<OptionsEvent>, note::<PauseMenuEvent>, note::<RestScreenEvent>, note::<SaveLoadEvent>))
            .add_systems(Last, (note::<SweetSpotEvent>, note::<ServiceScreenEvent>, note::<ChargenWindowsEvent>));
    })
}

fn target(ui: &Ui) -> Option<sf_ui::ScreenId> {
    ui.world().resource::<ScreenStackRes>().0.input_target().map(|s| s.id.clone())
}

#[derive(Clone, Copy, Debug)]
enum By {
    Keys,
    Pad,
}

impl By {
    fn confirm(self, ui: &mut Ui) {
        match self {
            Self::Keys => tap_key(ui, KeyCode::Enter),
            Self::Pad => ui.tap(GamepadButton::South),
        }
        ui.frames(2);
    }

    fn back(self, ui: &mut Ui) {
        match self {
            Self::Keys => tap_key(ui, KeyCode::Escape),
            Self::Pad => ui.tap(GamepadButton::East),
        }
        ui.frames(2);
    }
}

/// Back leaves the screen, or asks the app to.
fn leaves(ui: &mut Ui, by: By) -> bool {
    let screen = target(ui);
    ui.world_mut().resource_mut::<Leaving>().0 = false;
    by.back(ui);
    target(ui) != screen || ui.world().resource::<Leaving>().0
}

/// Esc does what B does (`tests_pad.rs`) on every stock screen.
#[test]
fn escape_leaves_every_stock_screen_back_leaves() {
    for (name, back, open) in STOCK {
        let mut ui = ui();
        open(&mut ui);
        ui.frames(3);
        assert!(target(&ui).is_some(), "{name} did not open");
        assert_eq!(leaves(&mut ui, By::Keys), *back, "{name}");
    }
}

/// A script asks something while a screen is open: the question takes the input, one press answers it, and the screen below
/// has its focus and its own way out again.
#[test]
fn a_question_over_any_screen_is_answered_and_gives_the_screen_back() {
    for by in [By::Keys, By::Pad] {
        for (name, back, open) in STOCK {
            let mut ui = ui();
            open(&mut ui);
            ui.frames(3);
            let (screen, focus) = (target(&ui), ui.focus());
            let config = ui.world().resource::<MessageBoxConfig>().clone();
            ui.world_mut().resource_mut::<MessageBoxes>().show("Sure?", vec!["Yes".into(), "No".into()], &config);
            ui.frames(3);
            assert_eq!(target(&ui).as_ref().map(sf_ui::ScreenId::as_str), Some("confirm"), "{name}, {by:?}: the question has the input");
            by.back(&mut ui);
            assert!(!ui.world().resource::<MessageBoxes>().0.is_empty(), "{name}, {by:?}: Back answers nothing it was not told to");
            by.confirm(&mut ui);
            assert!(ui.world().resource::<MessageBoxes>().0.is_empty(), "{name}, {by:?}: answered");
            assert_eq!((target(&ui), ui.focus()), (screen, focus), "{name}, {by:?}: back where the player was");
            assert_eq!(leaves(&mut ui, by), *back, "{name}, {by:?}: the way out");
        }
    }
}

/// The screen below goes while its question is up (somebody walks off, the player dies): the answer ends in play.
#[test]
fn a_question_outlives_the_screen_below_and_still_ends() {
    for by in [By::Keys, By::Pad] {
        for (name, _, open) in STOCK {
            let mut ui = ui();
            open(&mut ui);
            ui.frames(3);
            let config = ui.world().resource::<MessageBoxConfig>().clone();
            ui.world_mut().resource_mut::<MessageBoxes>().show("Sure?", vec!["Yes".into()], &config);
            ui.frames(3);
            ui.world_mut().resource_mut::<ScreenStackRes>().0.clear(sf_ui::Layer::Menu);
            ui.frames(3);
            by.confirm(&mut ui);
            assert!(ui.world().resource::<MessageBoxes>().0.is_empty(), "{name}, {by:?}: answered");
            assert_eq!(target(&ui), None, "{name}, {by:?}: play has the input");
            let world = ui.world_mut();
            let roots = world.query::<&UiScreenRoot>().iter(world).count();
            assert_eq!(roots, 0, "{name}, {by:?}: nothing stays drawn");
        }
    }
}
