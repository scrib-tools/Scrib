//! Creation in windows (`chargen_windows.rs`): a list's move is its pick, what counts as Done, Back, another window's start.

use bevy::input::keyboard::Key;
use bevy::math::CompassOctant::{East, North, South, West};
use bevy::picking::events::PointerPress;
use bevy::text::EditableText;

use super::tests_chargen::{key, typing_ui_with};
use super::*;
use crate::ChargenWindowsIntent as Intent;
use crate::ChargenWindowsPart::{Back, Done, Field, Item, Suggest};
use crate::{ChargenLink, ChargenWindowPart, ChargenWindowsEvent, ChargenWindowsModel, ChargenWindowsPart, ChargenWindowsParts, ChargenWindowsScreen};

fn window(id: &str, parts: Vec<ChargenWindowPart>, back: bool) -> ChargenWindowsModel {
    ChargenWindowsModel { window: id.into(), parts, back: back.then(|| "Back".into()), done: "Next".into(), ..ChargenWindowsModel::default() }
}

fn moniker(value: &str) -> ChargenWindowsModel {
    window("moniker", vec![ChargenWindowPart::Text { title: "Moniker".into(), value: value.into(), suggest: None }], false)
}

/// The same with a button for a text of the app's.
fn moniker_or(value: &str) -> ChargenWindowsModel {
    window("moniker", vec![ChargenWindowPart::Text { title: "Moniker".into(), value: value.into(), suggest: Some("Another".into()) }], false)
}

fn list(count: usize, picked: usize) -> ChargenWindowPart {
    ChargenWindowPart::List { title: String::new(), options: (0..count).map(|i| format!("Sort {i}")).collect(), picked: Some(picked) }
}

fn kin(sort: usize, hats: usize) -> ChargenWindowsModel {
    ChargenWindowsModel { detail: format!("About sort {sort}"), ..window("kin", vec![list(40, sort), list(hats, 0)], true) }
}

fn summary() -> ChargenWindowsModel {
    let link = |label: &str, value: &str| ChargenLink { label: label.into(), value: value.into() };
    window("summary", vec![ChargenWindowPart::Links(vec![link("Moniker", "Ash"), link("Kin", "Sort 35")])], true)
}

#[test]
fn moving_in_a_list_picks_and_enter_on_the_pick_goes_on() {
    let mut s = ChargenWindowsScreen::new(kin(35, 3));
    assert_eq!(s.focus(), Some(Item(0, 35)), "it opens on the pick");
    assert_eq!(s.navigate(South), Some(Intent::Pick { part: 0, option: 36 }));
    s.model = kin(36, 3);
    assert_eq!(s.navigate(East), None, "onto the other list's pick: nothing changes");
    assert_eq!(s.navigate(South), Some(Intent::Pick { part: 1, option: 1 }));
    assert_eq!(s.activate(Item(1, 0), false), None, "Enter in the second list never goes on");
    assert_eq!(s.navigate(West), None);
    assert_eq!(s.focus(), Some(Item(0, 36)));
    assert_eq!(s.activate(Item(0, 36), false), Some(Intent::Done));
    // The mouse: a click picks, a second one on the same goes on.
    let mut s = ChargenWindowsScreen::new(kin(35, 3));
    assert_eq!(s.activate(Item(0, 35), true), None, "one click on what is picked is no Done");
    assert_eq!(s.activate(Item(0, 7), true), Some(Intent::Pick { part: 0, option: 7 }));
    s.model = kin(7, 3);
    assert_eq!(s.activate(Item(0, 7), true), Some(Intent::Done));
}

#[test]
fn the_end_of_a_list_leads_to_done_and_left_of_it_is_back() {
    let mut s = ChargenWindowsScreen::new(kin(39, 3));
    assert_eq!((s.navigate(South), s.focus()), (None, Some(Done)));
    assert_eq!((s.navigate(West), s.focus()), (None, Some(Back)));
    assert_eq!(s.activate(Back, false), Some(Intent::Back));
    assert_eq!((s.navigate(North), s.focus()), (None, Some(Item(0, 39))));
    let mut first = ChargenWindowsScreen::new(moniker("Ash"));
    first.navigate(South);
    assert_eq!((first.navigate(West), first.focus()), (None, Some(Done)), "the first window has no Back");
    assert_eq!(first.activate(Field(0), false), Some(Intent::Done), "Enter in the field");
    let mut last = ChargenWindowsScreen::new(summary());
    assert_eq!(last.focus(), Some(Done));
    last.navigate(North);
    assert_eq!(last.navigate(South), None);
    assert_eq!(last.activate(Item(0, 1), true), Some(Intent::Open { part: 0, link: 1 }));
}

#[derive(Resource, Default)]
struct Got(Vec<ChargenWindowsEvent>);

/// The windows and what was asked in them, since the last look.
fn events(ui: &mut Ui) -> Vec<(String, Intent)> {
    std::mem::take(&mut ui.world_mut().resource_mut::<Got>().0).into_iter().map(|e| (e.window, e.intent)).collect()
}

fn intents(ui: &mut Ui) -> Vec<Intent> {
    events(ui).into_iter().map(|e| e.1).collect()
}

fn windows_ui() -> Ui {
    typing_ui_with(|app| {
        app.init_resource::<Got>().add_systems(Last, |mut events: MessageReader<ChargenWindowsEvent>, mut got: ResMut<Got>| got.0.extend(events.read().cloned()));
    })
}

fn focus(ui: &Ui, root: Entity) -> Option<ChargenWindowsPart> {
    ui.world().get::<ChargenWindowsScreen>(root).unwrap().focus()
}

fn show(ui: &mut Ui, root: Entity, model: ChargenWindowsModel) {
    ui.world_mut().get_mut::<ChargenWindowsScreen>(root).unwrap().model = model;
    ui.frames(4);
}

fn entry(ui: &Ui, root: Entity, entry: ChargenWindowsPart) -> Entity {
    ui.world().get::<ChargenWindowsParts>(root).unwrap().entry(entry).unwrap()
}

#[test]
fn the_keys_go_through_the_windows() {
    let mut ui = windows_ui();
    let root = ui.open("lockpick", ChargenWindowsScreen::new(moniker("Ash")));
    ui.frames(3);
    let value = |ui: &Ui| ui.world().get::<EditableText>(entry(ui, root, Field(0))).unwrap().value().to_string();
    assert_eq!(value(&ui), "Ash", "the name so far stands in the field");
    intents(&mut ui);
    key(&mut ui, KeyCode::KeyE, Key::Character("e".into()));
    let Some(Intent::Text { part: 0, value: typed }) = intents(&mut ui).last().cloned() else { panic!("typing goes out") };
    show(&mut ui, root, moniker(&typed));
    assert_eq!(value(&ui), typed);
    intents(&mut ui);
    key(&mut ui, KeyCode::Enter, Key::Enter);
    assert_eq!(intents(&mut ui), [Intent::Done]);

    // The app's answer is another window: its focus is on its pick, scrolled to, inside the window.
    show(&mut ui, root, kin(35, 3));
    assert!(ui.text_of(root).contains("About sort 35") && !ui.text_of(root).contains("Moniker"));
    let (pick, done) = (entry(&ui, root, Item(0, 35)), entry(&ui, root, Done));
    let y = |ui: &Ui, e: Entity| ui.world().get::<UiGlobalTransform>(e).unwrap().translation.y;
    assert!(y(&ui, pick) > 0.0 && y(&ui, pick) < y(&ui, done) && y(&ui, done) < TARGET.as_vec2().y);
    key(&mut ui, KeyCode::ArrowDown, Key::ArrowDown);
    assert_eq!(intents(&mut ui), [Intent::Pick { part: 0, option: 36 }]);
    // The other list got shorter under the pick; the first keeps its rows.
    show(&mut ui, root, kin(36, 1));
    assert_eq!(entry(&ui, root, Item(0, 35)), pick, "the same row");
    assert!(ui.world().get::<ChargenWindowsParts>(root).unwrap().entry(Item(1, 1)).is_none());
    key(&mut ui, KeyCode::Escape, Key::Escape);
    assert_eq!(intents(&mut ui), [Intent::Back]);
    assert!(ui.world().get::<ChargenWindowsScreen>(root).is_some(), "closing is the app's");

    show(&mut ui, root, summary());
    assert!(ui.text_of(root).contains("Sort 35"));
    assert_eq!(ui.world().get::<ChargenWindowsScreen>(root).unwrap().focus(), Some(Done));
    key(&mut ui, KeyCode::ArrowUp, Key::ArrowUp);
    key(&mut ui, KeyCode::ArrowDown, Key::ArrowDown);
    key(&mut ui, KeyCode::Enter, Key::Enter);
    assert_eq!(intents(&mut ui), [Intent::Open { part: 0, link: 1 }]);
}

#[test]
fn a_press_on_the_field_after_a_refused_done_lets_one_type() {
    let mut ui = windows_ui();
    let root = ui.open("lockpick", ChargenWindowsScreen::new(moniker("")));
    ui.frames(3);
    let (field, done) = (entry(&ui, root, Field(0)), entry(&ui, root, Done));
    ui.world_mut().trigger(Activate { entity: done });
    ui.frames(2);
    assert_eq!(intents(&mut ui), [Intent::Done]);
    show(&mut ui, root, ChargenWindowsModel { notice: "Say one".into(), ..moniker("") });
    assert_eq!((focus(&ui, root), ui.focus()), (Some(Done), Some(done)));
    let (pointer, hit) = pointer_hit(&mut ui);
    ui.world_mut().trigger(PointerPress { entity: field, pointer, hit, button: PointerButton::Primary, count: 1 });
    ui.frames(3);
    assert_eq!((focus(&ui, root), ui.focus()), (Some(Field(0)), Some(field)));
    key(&mut ui, KeyCode::KeyA, Key::Character("a".into()));
    assert_eq!(intents(&mut ui).last(), Some(&Intent::Text { part: 0, value: "a".into() }));
}

/// Enter in the very frame of the last letter, and in the next one: the letter goes out first, both under the window they were made in.
#[test]
fn the_last_letter_goes_out_before_the_done_that_came_with_it() {
    use bevy::input::{ButtonState, keyboard::KeyboardInput};
    for apart in [0, 1] {
        let mut ui = windows_ui();
        ui.open("lockpick", ChargenWindowsScreen::new(moniker("As")));
        ui.frames(3);
        events(&mut ui);
        let window = ui.world_mut().query_filtered::<Entity, With<bevy::window::PrimaryWindow>>().single(ui.world()).unwrap();
        let press = |ui: &mut Ui, key_code, logical_key, text: Option<&str>| {
            ui.world_mut().write_message(KeyboardInput { key_code, logical_key, state: ButtonState::Pressed, text: text.map(Into::into), repeat: false, window });
        };
        press(&mut ui, KeyCode::KeyH, Key::Character("h".into()), Some("h"));
        ui.frames(apart);
        press(&mut ui, KeyCode::Enter, Key::Enter, None);
        ui.frames(3);
        let typed = Intent::Text { part: 0, value: "Ash".into() };
        let got = events(&mut ui);
        println!("{apart} frames apart: {got:?}");
        assert_eq!(got.last(), Some(&("moniker".to_owned(), Intent::Done)));
        assert_eq!(got.iter().filter(|e| e.1 == Intent::Done).count(), 1);
        assert!(got.iter().all(|e| e.0 == "moniker") && got.iter().any(|e| e.1 == typed), "{got:?}");
    }
}

#[test]
fn a_pad_alone_gets_a_text_and_goes_on() {
    let mut ui = windows_ui();
    let root = ui.open("lockpick", ChargenWindowsScreen::new(moniker_or("")));
    ui.frames(3);
    events(&mut ui);
    ui.tap(GamepadButton::DPadDown);
    assert_eq!(focus(&ui, root), Some(Suggest(0)));
    ui.tap(GamepadButton::South);
    assert_eq!(intents(&mut ui), [Intent::Suggest { part: 0 }]);
    show(&mut ui, root, moniker_or("Rowan"));
    assert_eq!(ui.world().get::<EditableText>(entry(&ui, root, Field(0))).unwrap().value().to_string(), "Rowan");
    assert!(ui.text_of(root).contains("Another"));
    ui.tap(GamepadButton::DPadUp);
    assert_eq!(focus(&ui, root), Some(Field(0)));
    ui.tap(GamepadButton::DPadDown);
    ui.tap(GamepadButton::DPadDown);
    assert_eq!((focus(&ui, root), intents(&mut ui)), (Some(Done), vec![]));
    ui.tap(GamepadButton::DPadUp);
    assert_eq!(focus(&ui, root), Some(Suggest(0)), "up again the same way");
    ui.tap(GamepadButton::DPadDown);
    ui.tap(GamepadButton::South);
    assert_eq!(intents(&mut ui), [Intent::Done]);
}

/// A theme writes a label's colour once; a later pick must not put the unthemed one back over the rows it did not touch.
#[test]
fn a_pick_leaves_the_theme_colour_of_the_other_rows() {
    let mut ui = typing_ui_with(|_| {});
    let root = ui.open("lockpick", ChargenWindowsScreen::new(kin(3, 3)));
    ui.frames(3);
    let label = |ui: &Ui, i: usize| ui.world().get::<Children>(entry(ui, root, Item(0, i))).unwrap()[0];
    let theme = Color::srgb(0.8, 0.6, 0.4);
    let (still, old) = (label(&ui, 1), label(&ui, 3));
    for e in [still, old] {
        ui.world_mut().entity_mut(e).insert(TextColor(theme));
    }
    show(&mut ui, root, kin(7, 3));
    let color = |ui: &Ui, e| ui.world().get::<TextColor>(e).unwrap().0;
    assert_eq!(color(&ui, still), theme);
    assert_ne!(color(&ui, old), theme);
}
