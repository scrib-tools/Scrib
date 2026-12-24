//! The creation screen (`chargen_screen.rs`): typing stays in the field, a pad alone gets through, long lists scroll.

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::text::EditableText;
use bevy::window::Ime;

use super::*;
use crate::{ChargenBody, ChargenIntent, ChargenOptionView, ChargenPart, ChargenScreen, ChargenScreenEvent, ChargenScreenModel, ChargenScreenParts, ChargenTab};

pub(super) fn model() -> ChargenScreenModel {
    let options = (0..40).map(|i| ChargenOptionView { name: format!("Sort {i}"), text: format!("About sort {i}") }).collect();
    let tab = |title: &str, body| ChargenTab { title: title.into(), missing: false, must_see: false, body };
    ChargenScreenModel {
        heading: "Who are you?".into(),
        tabs: vec![
            tab("Moniker", ChargenBody::Text { value: "Ash".into(), hint: "Any name".into(), suggest: Some("Another".into()) }),
            tab("Sort", ChargenBody::Options { options, picked: Some(35) }),
        ],
        preview: "Health 40".into(),
        note: "All set".into(),
        confirm_label: "Begin".into(),
        ready: true,
        figure: true,
    }
}

/// The demo registry has no creation screen: any menu screen's id will do.
fn open(ui: &mut Ui) -> Entity {
    ui.open("lockpick", ChargenScreen::new(model()))
}

/// Every intent since the last look (messages live two frames).
#[derive(Resource, Default)]
struct Got(Vec<ChargenIntent>);

fn intents(ui: &mut Ui) -> Vec<ChargenIntent> {
    std::mem::take(&mut ui.world_mut().resource_mut::<Got>().0)
}

/// A key as the window sends it: the message and the button state.
pub(super) fn key(ui: &mut Ui, code: KeyCode, logical: Key) {
    let window = ui.world_mut().query_filtered::<Entity, With<bevy::window::PrimaryWindow>>().single(ui.world()).unwrap();
    let text = if let Key::Character(c) = &logical { Some(c.clone()) } else { None };
    for state in [ButtonState::Pressed, ButtonState::Released] {
        let event = KeyboardInput { key_code: code, logical_key: logical.clone(), state, text: text.clone(), repeat: false, window };
        ui.world_mut().write_message(event);
        ui.frames(2);
    }
}

fn typing_ui() -> Ui {
    typing_ui_with(|app| {
        app.init_resource::<Got>()
            .add_systems(Last, |mut events: MessageReader<ChargenScreenEvent>, mut got: ResMut<Got>| got.0.extend(events.read().map(|e| e.intent.clone())));
    })
}

/// The screens with Bevy's text input and a window.
pub(super) fn typing_ui_with(extra: impl FnOnce(&mut App)) -> Ui {
    Ui::with(|app| {
        if !app.is_plugin_added::<bevy::input_focus::InputDispatchPlugin>() {
            app.add_plugins(bevy::input_focus::InputDispatchPlugin);
        }
        app.add_message::<Ime>().add_plugins(bevy::ui_widgets::TextInputPlugin);
        extra(app);
        app.world_mut().spawn((Window::default(), bevy::window::PrimaryWindow));
    })
}

#[test]
fn letters_and_backspace_stay_in_the_field() {
    let mut ui = typing_ui();
    let root = open(&mut ui);
    ui.frames(3);
    intents(&mut ui);
    let tab = |ui: &Ui| ui.world().get::<ChargenScreen>(root).map(ChargenScreen::tab);
    // E is "next tab" and Backspace is "back" everywhere else.
    key(&mut ui, KeyCode::KeyE, Key::Character("e".into()));
    assert_eq!(tab(&ui), Some(0));
    let got = intents(&mut ui);
    let Some(ChargenIntent::Text { tab: 0, value }) = got.last() else { panic!("{got:?}") };
    assert!(value.contains('e') && value.len() == 4, "{value}");
    key(&mut ui, KeyCode::Backspace, Key::Backspace);
    let field = ui.world().get::<ChargenScreenParts>(root).unwrap().entry(0, ChargenPart::Text).unwrap();
    assert_eq!(ui.world().get::<EditableText>(field).unwrap().value().to_string(), "Ash", "one letter gone");
    assert_eq!(tab(&ui), Some(0), "Backspace edits, it does not close the screen");
    key(&mut ui, KeyCode::Enter, Key::Enter);
    assert_eq!(tab(&ui), Some(1), "Enter goes on to the next tab");
    key(&mut ui, KeyCode::KeyQ, Key::Character("q".into()));
    assert_eq!(tab(&ui), Some(0), "off the field the letters are tab keys again");
    key(&mut ui, KeyCode::Escape, Key::Escape);
    assert_eq!(tab(&ui), None, "Escape leaves");
}

#[test]
fn a_pad_alone_suggests_picks_and_confirms() {
    let mut ui = typing_ui();
    let root = open(&mut ui);
    ui.frames(3);
    let press = |ui: &mut Ui, button| {
        ui.set_button(button, true);
        ui.frames(2);
        ui.set_button(button, false);
        ui.frames(2);
    };
    press(&mut ui, GamepadButton::DPadDown);
    intents(&mut ui);
    press(&mut ui, GamepadButton::South);
    assert_eq!(intents(&mut ui), [ChargenIntent::Suggest { tab: 0 }]);
    // The app's answer reaches the field.
    let mut screen = ui.world_mut().get_mut::<ChargenScreen>(root).unwrap();
    let ChargenBody::Text { value, .. } = &mut screen.model.tabs[0].body else { panic!() };
    "Rowan".clone_into(value);
    ui.frames(3);
    let field = ui.world().get::<ChargenScreenParts>(root).unwrap().entry(0, ChargenPart::Text).unwrap();
    assert_eq!(ui.world().get::<EditableText>(field).unwrap().value().to_string(), "Rowan");
    press(&mut ui, GamepadButton::DPadRight);
    assert_eq!(ui.world().get::<ChargenScreen>(root).unwrap().focus(), Some(ChargenPart::Option(35)));
    assert!(ui.text_of(root).contains("About sort 35"));
    press(&mut ui, GamepadButton::DPadDown);
    intents(&mut ui);
    press(&mut ui, GamepadButton::South);
    assert_eq!(intents(&mut ui), [ChargenIntent::Pick { tab: 1, option: 36 }]);
    ui.world_mut().get_mut::<ChargenScreen>(root).unwrap().activate(ChargenPart::Confirm);
    ui.frames(2);
    press(&mut ui, GamepadButton::South);
    assert_eq!(intents(&mut ui), [ChargenIntent::Confirm]);
}

/// A text that has a default is still asked for: the first Confirm opens its tab, wherever it is, the second finishes.
#[test]
fn a_pad_alone_is_asked_for_the_text_it_never_saw_before_confirm_finishes() {
    let mut ui = typing_ui();
    let mut asked = model();
    asked.tabs.rotate_left(1);
    asked.tabs[1].must_see = true;
    let root = ui.open("lockpick", ChargenScreen::new(asked));
    ui.frames(3);
    let at = |ui: &Ui| ui.world().get::<ChargenScreen>(root).map(|s| (s.tab(), s.focus())).unwrap();
    for _ in 0..5 {
        ui.tap(GamepadButton::DPadDown);
    }
    assert_eq!(at(&ui), (0, Some(ChargenPart::Confirm)), "past the last of the list");
    intents(&mut ui);
    ui.tap(GamepadButton::South);
    assert_eq!((at(&ui), intents(&mut ui)), ((1, Some(ChargenPart::Text)), vec![]), "the name first");
    let field = ui.world().get::<ChargenScreenParts>(root).unwrap().entry(1, ChargenPart::Text).unwrap();
    assert_eq!(ui.focus(), Some(field), "one can type at once");
    ui.tap(GamepadButton::South);
    assert_eq!(at(&ui), (1, Some(ChargenPart::Confirm)), "the text as it is");
    ui.tap(GamepadButton::South);
    assert_eq!(intents(&mut ui), [ChargenIntent::Confirm]);
}

#[test]
fn a_long_list_scrolls_to_the_pick_inside_the_window() {
    let mut ui = typing_ui();
    let root = open(&mut ui);
    ui.world_mut().get_mut::<ChargenScreen>(root).unwrap().open_tab(1);
    ui.frames(6);
    let parts = ui.world().get::<ChargenScreenParts>(root).unwrap();
    let (pick, confirm) = (parts.entry(1, ChargenPart::Option(35)).unwrap(), parts.entry(1, ChargenPart::Confirm).unwrap());
    let y = |e: Entity| ui.world().get::<UiGlobalTransform>(e).unwrap().translation.y;
    assert!(y(pick) > 0.0 && y(pick) < y(confirm), "pick at {}, confirm at {}", y(pick), y(confirm));
    assert!(y(confirm) < TARGET.as_vec2().y, "Confirm is on the screen: {}", y(confirm));
}

/// BG-386: a theme writes a label's colour once; a later pick must not put the unthemed one back over it on the rows
/// it did not touch.
#[test]
fn a_pick_leaves_the_theme_colour_of_the_other_rows() {
    let mut ui = typing_ui();
    let root = open(&mut ui);
    ui.world_mut().get_mut::<ChargenScreen>(root).unwrap().open_tab(1);
    ui.frames(3);
    let label = |ui: &Ui, i: usize| {
        let row = ui.world().get::<ChargenScreenParts>(root).unwrap().entry(1, ChargenPart::Option(i)).unwrap();
        ui.world().get::<Children>(row).unwrap()[0]
    };
    let theme = Color::srgb(0.8, 0.6, 0.4);
    let (still, old) = (label(&ui, 3), label(&ui, 35));
    for e in [still, old] {
        ui.world_mut().entity_mut(e).insert(TextColor(theme));
    }
    let mut next = model();
    if let ChargenBody::Options { picked, .. } = &mut next.tabs[1].body {
        *picked = Some(7);
    }
    next.preview = "Health 50".into();
    ui.world_mut().get_mut::<ChargenScreen>(root).unwrap().model = next;
    ui.frames(2);
    let color = |ui: &Ui, e| ui.world().get::<TextColor>(e).unwrap().0;
    assert_eq!(color(&ui, still), theme, "a row whose state did not change");
    assert_ne!(color(&ui, old), theme, "the old pick is no longer the pick");
}

#[test]
fn the_figure_has_room_only_while_there_is_one() {
    let mut ui = typing_ui();
    let root = open(&mut ui);
    ui.frames(3);
    let display = |ui: &Ui| {
        let figure = ui.world().get::<ChargenScreenParts>(root).unwrap().figure();
        ui.world().get::<Node>(figure).unwrap().display
    };
    assert_eq!(display(&ui), Display::Flex);
    ui.world_mut().get_mut::<ChargenScreen>(root).unwrap().model.figure = false;
    ui.frames(2);
    assert_eq!(display(&ui), Display::None);
}
