//! The creation screen (`chargen_screen.rs`): typing stays in the field, a pad alone gets through, long lists scroll.

use bevy::input::ButtonState;
use bevy::math::CompassOctant;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::text::EditableText;
use bevy::window::Ime;

use super::*;
use crate::chargen_screen::ChargenAnswer;
use crate::chargen_rows::{RowArrow, RowSlider};
use crate::tests_hud_edit::Mouse;
use crate::{ChargenBody, ChargenIntent, ChargenOptionView, ChargenPart, ChargenRow, ChargenRowKind, ChargenScreen, ChargenScreenEvent, ChargenScreenModel, ChargenScreenParts, ChargenTab};

pub(super) fn model() -> ChargenScreenModel {
    let options = (0..40).map(|i| ChargenOptionView { name: format!("Sort {i}"), text: format!("About sort {i}"), ..ChargenOptionView::default() }).collect();
    let tab = |title: &str, body| ChargenTab { title: title.into(), question: format!("Which {title}?"), answer: format!("My {title}"), missing: false, must_see: false, body, ways: Vec::new() };
    ChargenScreenModel {
        tabs: vec![
            tab("Moniker", ChargenBody::Text { value: "Ash".into(), hint: "Any name".into(), suggest: Some("Another".into()) }),
            tab("Sort", ChargenBody::Options { options, picked: Some(35) }),
        ],
        note: String::new(),
        next_label: "Go on".into(),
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

fn keep(app: &mut App) {
    app.init_resource::<Got>()
        .add_systems(Last, |mut events: MessageReader<ChargenScreenEvent>, mut got: ResMut<Got>| got.0.extend(events.read().map(|e| e.intent.clone())));
}

fn typing_ui() -> Ui {
    typing_ui_with(keep)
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
    intents(&mut ui);
    press(&mut ui, GamepadButton::DPadDown);
    assert_eq!(intents(&mut ui), [ChargenIntent::Pick { tab: 1, option: 36 }], "moving picks");
    assert!(ui.text_of(root).contains("About sort 36"));
    // The last step: on the pick, South goes to Confirm.
    press(&mut ui, GamepadButton::South);
    assert_eq!(ui.world().get::<ChargenScreen>(root).unwrap().focus(), Some(ChargenPart::Confirm));
    ui.frames(2);
    press(&mut ui, GamepadButton::South);
    assert_eq!(intents(&mut ui), [ChargenIntent::Confirm]);
}

/// South alone, from the first step over a review to Confirm on the last one; the line of steps says the answers all the way.
#[test]
fn a_pad_alone_gets_from_the_first_chargen_step_to_confirm() {
    let mut ui = typing_ui();
    let mut all = model();
    let mut review = all.tabs[0].clone();
    let rows = vec![ChargenAnswer { label: "Sort".into(), value: "Sort 35".into(), tab: 0 }];
    review.body = ChargenBody::Review { rows, facts: Vec::new() };
    all.tabs.rotate_left(1);
    all.tabs.insert(1, review);
    let root = ui.open("lockpick", ChargenScreen::new(all));
    ui.frames(3);
    let at = |ui: &Ui| ui.world().get::<ChargenScreen>(root).map(|s| (s.tab(), s.focus())).unwrap();
    assert!(ui.text_of(root).contains("My Moniker") && ui.text_of(root).contains("Which Sort?"), "{}", ui.text_of(root));
    let order = [(1, ChargenPart::Next), (2, ChargenPart::Text), (2, ChargenPart::Confirm)];
    for (tab, part) in order {
        ui.tap(GamepadButton::South);
        assert_eq!(at(&ui), (tab, Some(part)));
    }
    intents(&mut ui);
    ui.tap(GamepadButton::South);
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
    for _ in 0..6 {
        ui.tap(GamepadButton::DPadDown);
    }
    assert_eq!(at(&ui), (0, Some(ChargenPart::Confirm)), "past the last of the list and Go on");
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

/// Chooses a sort, walks down to the first of the other ways and presses it: `press` does down and confirm.
fn walks_to_another_way(press: fn(&mut Ui, CompassOctant)) -> Ui {
    let mut ui = typing_ui();
    let mut with_ways = model();
    with_ways.tabs.rotate_left(1);
    with_ways.tabs[0].ways = vec!["Ask me".into(), "Make my own".into()];
    let root = ui.open("lockpick", ChargenScreen::new(with_ways));
    ui.frames(3);
    let focus = |ui: &Ui| ui.world().get::<ChargenScreen>(root).unwrap().focus();
    assert_eq!(focus(&ui), Some(ChargenPart::Option(35)), "the step opens on its pick");
    press(&mut ui, CompassOctant::South);
    press(&mut ui, CompassOctant::South);
    ui.frames(80);
    intents(&mut ui);
    for _ in 0..60 {
        if focus(&ui) == Some(ChargenPart::Way(0)) {
            break;
        }
        press(&mut ui, CompassOctant::South);
    }
    assert_eq!(focus(&ui), Some(ChargenPart::Way(0)));
    let way = ui.world().get::<ChargenScreenParts>(root).unwrap().entry(0, ChargenPart::Way(0));
    assert_eq!(ui.focus(), way, "the button has the focus");
    press(&mut ui, CompassOctant::East);
    ui
}

/// The last pick asked for is the one they stood on, though every one below it was passed on the way.
fn check_kept(ui: &mut Ui, kept: usize) {
    let got = intents(ui);
    assert!(got.contains(&ChargenIntent::Pick { tab: 0, option: 39 }), "the way leads over the last: {got:?}");
    assert_eq!(got[got.len() - 2..], [ChargenIntent::Pick { tab: 0, option: kept }, ChargenIntent::Way { tab: 0, way: 0 }]);
}

#[test]
fn keys_alone_reach_another_way_and_the_pick_stays() {
    let mut ui = walks_to_another_way(|ui, way| {
        tap_key(ui, match way {
            CompassOctant::South => KeyCode::ArrowDown,
            _ => KeyCode::Enter,
        });
        ui.frames(2);
    });
    check_kept(&mut ui, 37);
}

#[test]
fn a_pad_alone_reaches_another_way_and_the_pick_stays() {
    let mut ui = walks_to_another_way(|ui, way| ui.tap(if way == CompassOctant::South { GamepadButton::DPadDown } else { GamepadButton::South }));
    check_kept(&mut ui, 37);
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
/// The list gets shorter after the pick was scrolled to: what stands under it comes or grows. The pick is whole all the same.
#[test]
fn the_pick_stays_whole_when_the_list_gets_shorter() {
    for ways_at_once in [false, true] {
        let mut ui = typing_ui();
        let mut first = model();
        let ways = vec!["Answer some questions".to_owned(), "Make one".to_owned()];
        if ways_at_once {
            first.tabs[1].ways.clone_from(&ways);
        }
        let root = ui.open("lockpick", ChargenScreen::new(first));
        ui.world_mut().get_mut::<ChargenScreen>(root).unwrap().open_tab(1);
        ui.frames(5);
        let check = |ui: &Ui, when: &str| {
            let row = ui.world().get::<ChargenScreenParts>(root).unwrap().entry(1, ChargenPart::Option(35)).unwrap();
            let list = ui.world().get::<ChildOf>(row).unwrap().parent();
            let edges = |e: Entity| {
                let (at, half) = (ui.world().get::<UiGlobalTransform>(e).unwrap().translation.y, ui.world().get::<ComputedNode>(e).unwrap().size().y / 2.0);
                (at - half, at + half)
            };
            let (row, list) = (edges(row), edges(list));
            assert!(row.0 >= list.0 - 0.5 && row.1 <= list.1 + 0.5, "{when}, ways at once {ways_at_once}: the row {row:?}, the list {list:?}");
        };
        check(&ui, "open");
        let mut screen = ui.world_mut().get_mut::<ChargenScreen>(root).unwrap();
        screen.model.tabs[1].ways = ways;
        screen.model.note = "Still to be answered: your name, your sign, your people and your face.".into();
        ui.frames(5);
        check(&ui, "with more under it");
        // Back from another way: the screen is made anew, the focus on the way's button.
        let mut screen = ui.world_mut().get_mut::<ChargenScreen>(root).unwrap();
        screen.activate(ChargenPart::Way(0), false);
        let back = screen.clone();
        ui.world_mut().entity_mut(root).remove::<(ChargenScreen, ChargenScreenParts)>().insert(back);
        ui.frames(5);
        assert_eq!(ui.world().get::<ChargenScreen>(root).unwrap().focus(), Some(ChargenPart::Way(0)));
        check(&ui, "back from another way");
    }
}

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
    next.note = "Another".into();
    ui.world_mut().get_mut::<ChargenScreen>(root).unwrap().model = next;
    ui.frames(2);
    let color = |ui: &Ui, e| ui.world().get::<TextColor>(e).unwrap().0;
    assert_eq!(color(&ui, still), theme, "a row whose state did not change");
    assert_eq!(color(&ui, old), theme, "nor one whose state did: that is a class");
    let selected = |ui: &Ui, e: Entity| ui.world().get::<sf_ui_css::UiClass>(ui.world().get::<ChildOf>(e).unwrap().parent()).unwrap().0.contains("selected");
    assert!(!selected(&ui, old) && selected(&ui, label(&ui, 7)));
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

/// The picture takes room only while there is one whose size is known, and the wheel's places turn the figure round.
#[test]
fn a_chargen_picture_has_room_only_while_there_is_one() {
    let mut ui = typing_ui_with(|app| {
        app.init_resource::<Assets<Image>>();
    });
    let picture = ui.world_mut().resource_mut::<Assets<Image>>().add(Image::default());
    let mut shown = model();
    shown.tabs.rotate_left(1);
    let ChargenBody::Options { options, .. } = &mut shown.tabs[0].body else { panic!() };
    options[34].picture = Some(picture);
    let root = ui.open("lockpick", ChargenScreen::new(shown));
    ui.frames(4);
    let node = |ui: &Ui| ui.world().get::<Node>(ui.world().get::<ChargenScreenParts>(root).unwrap().picture()).unwrap().clone();
    assert_eq!(node(&ui).display, Display::None);
    ui.tap(GamepadButton::DPadUp);
    ui.frames(3);
    assert_eq!((node(&ui).display, node(&ui).max_width), (Display::Flex, Val::Px(2.0)), "one pixel, at most twice");
    ui.tap(GamepadButton::DPadUp);
    ui.frames(3);
    assert_eq!(node(&ui).display, Display::None);
}

/// A step of rows between two others: a choice, a slider, a button.
fn rows(page: usize) -> ChargenScreenModel {
    let row = |label: &str, value: &str, kind| ChargenRow { label: label.into(), value: value.into(), kind };
    let slider = ChargenRowKind::Slider { at: 0.5, range: (0.0, 1.0), step: 0.25 };
    let rows = vec![row("Start from", "Tall", ChargenRowKind::Choice), row("How much", "50 %", slider), row("Further", "", ChargenRowKind::Button)];
    let mut model = model();
    let last = ChargenTab { title: "Last".into(), ..model.tabs[1].clone() };
    model.tabs.remove(0);
    model.tabs.insert(0, last);
    model.tabs.insert(1, ChargenTab { title: "Build".into(), body: ChargenBody::Rows { page, rows }, ..model.tabs[1].clone() });
    model
}

pub(super) fn open_rows(ui: &mut Ui) -> Entity {
    let mut screen = ChargenScreen::new(rows(0));
    screen.open_tab(1);
    let root = ui.open("lockpick", screen);
    ui.frames(3);
    root
}

fn stands(ui: &Ui, root: Entity) -> (usize, ChargenPart) {
    let screen = ui.world().get::<ChargenScreen>(root).unwrap();
    (screen.tab(), screen.focus().unwrap())
}

/// Where the slider of row 1 stands: in the model, and on the screen.
fn slider_at(ui: &mut Ui, root: Entity) -> (f32, f32) {
    let at = slider_at_model(ui, root);
    let shown = ui.world_mut().query_filtered::<&bevy_ui_widgets::SliderValue, With<RowSlider>>().single(ui.world()).unwrap().0;
    (at, shown)
}

#[test]
fn keys_change_the_chargen_row_they_are_on() {
    use ChargenIntent::{Press, Slide, Step};
    use ChargenPart::{Next, Row};
    let mut ui = typing_ui();
    let root = open_rows(&mut ui);
    let tap = |ui: &mut Ui, code, logical| {
        key(ui, code, logical);
        intents(ui)
    };
    assert_eq!(stands(&ui, root), (1, Row(0)));
    let text = ui.text_of(ui.world().get::<ChargenScreenParts>(root).unwrap().entry(1, Row(0)).unwrap());
    assert!(text.contains("Start from") && text.contains("Tall"), "{text}");
    assert_eq!(tap(&mut ui, KeyCode::ArrowRight, Key::ArrowRight), [Step { tab: 1, row: 0, by: 1 }]);
    assert_eq!(tap(&mut ui, KeyCode::ArrowLeft, Key::ArrowLeft), [Step { tab: 1, row: 0, by: -1 }]);
    assert_eq!(tap(&mut ui, KeyCode::Enter, Key::Enter), [Step { tab: 1, row: 0, by: 1 }]);
    assert_eq!(tap(&mut ui, KeyCode::ArrowDown, Key::ArrowDown), []);
    assert_eq!(tap(&mut ui, KeyCode::ArrowRight, Key::ArrowRight), [Slide { tab: 1, row: 1, to: 0.75 }]);
    assert_eq!(slider_at(&mut ui, root), (0.75, 0.75), "at once, no answer yet");
    assert_eq!(tap(&mut ui, KeyCode::ArrowRight, Key::ArrowRight), [Slide { tab: 1, row: 1, to: 1.0 }]);
    assert_eq!((tap(&mut ui, KeyCode::ArrowRight, Key::ArrowRight), stands(&ui, root)), (vec![], (1, Row(1))), "at its end it stays, and so does the step");
    assert_eq!((tap(&mut ui, KeyCode::Enter, Key::Enter), stands(&ui, root)), (vec![], (1, Row(1))));
    // The tab keys leave a slider alone.
    key(&mut ui, KeyCode::KeyE, Key::Character("e".into()));
    assert_eq!((ui.world().get::<ChargenScreen>(root).unwrap().tab(), intents(&mut ui)), (2, vec![]));
    key(&mut ui, KeyCode::KeyQ, Key::Character("q".into()));
    assert_eq!(stands(&ui, root), (1, Row(0)));
    key(&mut ui, KeyCode::ArrowDown, Key::ArrowDown);
    key(&mut ui, KeyCode::KeyQ, Key::Character("q".into()));
    assert_eq!((ui.world().get::<ChargenScreen>(root).unwrap().tab(), slider_at_model(&ui, root)), (0, 1.0));
    key(&mut ui, KeyCode::KeyE, Key::Character("e".into()));
    // The button: Confirm presses it, left and right are the steps'.
    for _ in 0..2 {
        key(&mut ui, KeyCode::ArrowDown, Key::ArrowDown);
    }
    assert_eq!((tap(&mut ui, KeyCode::Enter, Key::Enter), stands(&ui, root)), (vec![Press { tab: 1, row: 2 }], (1, Row(2))));
    key(&mut ui, KeyCode::ArrowDown, Key::ArrowDown);
    assert_eq!(stands(&ui, root), (1, Next));
    key(&mut ui, KeyCode::ArrowUp, Key::ArrowUp);
    key(&mut ui, KeyCode::ArrowRight, Key::ArrowRight);
    assert_eq!((ui.world().get::<ChargenScreen>(root).unwrap().tab(), intents(&mut ui)), (2, vec![]));
}

fn slider_at_model(ui: &Ui, root: Entity) -> f32 {
    let ChargenBody::Rows { rows, .. } = &ui.world().get::<ChargenScreen>(root).unwrap().model.tabs[1].body else { panic!() };
    let ChargenRowKind::Slider { at, .. } = rows[1].kind else { panic!() };
    at
}

#[test]
fn a_pad_walks_the_chargen_rows_and_goes_on() {
    let mut ui = typing_ui();
    let root = open_rows(&mut ui);
    ui.tap(GamepadButton::DPadRight);
    ui.tap(GamepadButton::DPadDown);
    ui.tap(GamepadButton::DPadLeft);
    ui.tap(GamepadButton::DPadDown);
    ui.tap(GamepadButton::South);
    let asked = [ChargenIntent::Step { tab: 1, row: 0, by: 1 }, ChargenIntent::Slide { tab: 1, row: 1, to: 0.25 }, ChargenIntent::Press { tab: 1, row: 2 }];
    assert_eq!(intents(&mut ui), asked);
    ui.tap(GamepadButton::DPadDown);
    assert_eq!(stands(&ui, root), (1, ChargenPart::Next));
    ui.tap(GamepadButton::South);
    assert_eq!(ui.world().get::<ChargenScreen>(root).unwrap().tab(), 2);
}

/// A new value keeps every node; another page's rows are new, and the focus is on its first.
#[test]
fn a_chargen_row_keeps_its_nodes_until_another_page() {
    let mut ui = typing_ui();
    let root = open_rows(&mut ui);
    key(&mut ui, KeyCode::ArrowDown, Key::ArrowDown);
    let nodes = |ui: &Ui| -> Vec<Entity> {
        let parts = ui.world().get::<ChargenScreenParts>(root).unwrap();
        let rows = (0..3).map(|i| parts.entry(1, ChargenPart::Row(i)).unwrap());
        rows.flat_map(|row| [row].into_iter().chain(ui.world().get::<Children>(row).unwrap().iter())).collect()
    };
    let before = nodes(&ui);
    let mut answer = rows(0);
    let ChargenBody::Rows { rows: changed, .. } = &mut answer.tabs[1].body else { panic!() };
    changed[0].value = "Broad".into();
    changed[1] = ChargenRow { value: "25 %".into(), kind: ChargenRowKind::Slider { at: 0.25, range: (0.0, 1.0), step: 0.25 }, ..changed[1].clone() };
    ui.world_mut().get_mut::<ChargenScreen>(root).unwrap().model = answer;
    ui.frames(3);
    assert_eq!((nodes(&ui), stands(&ui, root)), (before.clone(), (1, ChargenPart::Row(1))));
    assert_eq!(slider_at(&mut ui, root), (0.25, 0.25));
    let text = ui.text_of(root);
    assert!(text.contains("Broad") && !text.contains("Tall") && text.matches("25 %").count() == 2, "in its row and at the right: {text}");
    ui.world_mut().get_mut::<ChargenScreen>(root).unwrap().model = rows(1);
    ui.frames(3);
    assert!(nodes(&ui).iter().all(|e| !before.contains(e)));
    assert_eq!(stands(&ui, root), (1, ChargenPart::Row(0)));
    assert_eq!(ui.focus(), Some(nodes(&ui)[0]));
}

/// A mouse over the real picking: the arrows, the slider dragged and its track pressed, the button.
#[test]
fn a_mouse_changes_the_chargen_rows() {
    let mut ui = Ui::with(|app| {
        app.add_plugins(bevy::ui_widgets::ButtonPlugin);
        keep(app);
    });
    let mut mouse = Mouse::new(&mut ui.app, 1.0);
    let root = open_rows(&mut ui);
    let place = |ui: &Ui, e: Entity| (ui.world().get::<UiGlobalTransform>(e).unwrap().translation, ui.world().get::<ComputedNode>(e).unwrap().size());
    for by in [1, -1] {
        let arrow = ui.world_mut().query::<(Entity, &RowArrow)>().iter(ui.world()).find(|(_, a)| a.by == by).unwrap().0;
        let (on, _) = place(&ui, arrow);
        mouse.go(&mut ui.app, on);
        mouse.press(&mut ui.app);
        mouse.release(&mut ui.app);
        assert_eq!((intents(&mut ui), stands(&ui, root)), (vec![ChargenIntent::Step { tab: 1, row: 0, by }], (1, ChargenPart::Row(0))));
    }
    let slider = ui.world_mut().query_filtered::<Entity, With<RowSlider>>().single(ui.world()).unwrap();
    let (middle, size) = place(&ui, slider);
    assert!(size.x > 150.0, "{size}");
    let at = |share: f32| middle + Vec2::new((share - 0.5) * size.x, 0.0);
    mouse.go(&mut ui.app, at(0.27));
    mouse.press(&mut ui.app);
    assert_eq!((slider_at(&mut ui, root), stands(&ui, root)), ((0.25, 0.25), (1, ChargenPart::Row(1))));
    mouse.go(&mut ui.app, at(0.5));
    mouse.go(&mut ui.app, at(0.76));
    assert_eq!(slider_at(&mut ui, root), (0.75, 0.75));
    mouse.go(&mut ui.app, at(2.0));
    mouse.release(&mut ui.app);
    assert_eq!(slider_at(&mut ui, root), (1.0, 1.0), "it stops at the end");
    let asked = intents(&mut ui);
    assert!(asked.iter().all(|i| matches!(i, ChargenIntent::Slide { tab: 1, row: 1, .. })) && asked.last() == Some(&ChargenIntent::Slide { tab: 1, row: 1, to: 1.0 }), "{asked:?}");
    assert_eq!(ui.world().entity(slider).get::<RowSlider>(), Some(&RowSlider(1)), "the node the drag began on");
    let button = ui.world().get::<ChargenScreenParts>(root).unwrap().entry(1, ChargenPart::Row(2)).unwrap();
    let (on, _) = place(&ui, button);
    mouse.go(&mut ui.app, on);
    mouse.press(&mut ui.app);
    mouse.release(&mut ui.app);
    assert_eq!((intents(&mut ui), stands(&ui, root)), (vec![ChargenIntent::Press { tab: 1, row: 2 }], (1, ChargenPart::Row(2))));
}
