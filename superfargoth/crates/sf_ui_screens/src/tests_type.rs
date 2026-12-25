//! The keyboard on the screen (`type_screen.rs`): opened over the creation's name field by a real `Gamepad`.

use bevy::input::keyboard::Key;
use bevy::text::EditableText;
use sf_ui_bevy::UiPadTyping;

use super::tests_chargen::{key, model, typing_ui_with};
use super::*;
use crate::type_screen::TYPE_SCREEN;
use crate::{ChargenPart, ChargenScreen, ChargenScreenEvent, ChargenScreenParts, TypeKeys, TypeScreen};

/// The name as the app heard it last.
#[derive(Resource, Default)]
struct Heard(String);

const RECORDS: &str = r#"[
  define(kind: "ui.type_keys", id: "few", value: (small: ["abcd", "wxyz"], capitals: ["ABCD", "WXYZ"], symbols: ["1234", "-'.,"])),
]"#;
const SCREEN: &str = r#"[define(kind: "ui.screen", id: "sf.typing", value: (layer: Modal, implementation: Template("typing")))]"#;

/// The name field, focused, in a game with the switch `on` and, if `placed`, the keyboard's screen. The field too.
fn on_the_name(on: bool, placed: bool) -> (Ui, Entity, Entity) {
    let mut db = sf_records::RecordDb::new();
    sf_ui::register_kinds(&mut db).unwrap();
    let base = db.add_source("demo", &[]);
    let mut texts = vec![(demo::SCREENS, sf_records::RecordFormat::Toml), (demo::SETTINGS, sf_records::RecordFormat::Toml), (RECORDS, sf_records::RecordFormat::Ron)];
    if placed {
        texts.push((SCREEN, sf_records::RecordFormat::Ron));
    }
    for (text, format) in texts {
        let outcome = sf_records::apply_record_file(&mut db, base, text, format).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    }
    let mut ui = typing_ui_with(|app| {
        let mut keys = TypeKeys::default();
        keys.set_records(&db);
        app.insert_resource(UiRegistryRes(sf_ui::UiRegistry::build(&db).0)).insert_resource(keys).init_resource::<Heard>().add_systems(
            Last,
            |mut events: MessageReader<ChargenScreenEvent>, mut heard: ResMut<Heard>| {
                for event in events.read() {
                    if let ChargenIntent::Text { value, .. } = &event.intent {
                        heard.0.clone_from(value);
                    }
                }
            },
        );
    });
    ui.world_mut().insert_resource(UiPadTyping(on));
    let root = ui.open("lockpick", ChargenScreen::new(model()));
    ui.frames(3);
    let field = ui.world().get::<ChargenScreenParts>(root).unwrap().entry(0, ChargenPart::Text).unwrap();
    // The pad is in use, the focus is on the name.
    ui.tap(GamepadButton::DPadDown);
    ui.tap(GamepadButton::DPadUp);
    assert_eq!(ui.focus(), Some(field));
    (ui, root, field)
}

fn is_open(ui: &Ui) -> bool {
    ui.world().resource::<ScreenStackRes>().0.is_open(TYPE_SCREEN)
}

fn typed(ui: &mut Ui) -> String {
    let world = ui.world_mut();
    let mut screens = world.query::<&TypeScreen>();
    screens.single(world).unwrap().typist().text().to_owned()
}

fn value(ui: &Ui, field: Entity) -> String {
    ui.world().get::<EditableText>(field).unwrap().value().to_string()
}

#[test]
fn a_pad_types_a_name_and_the_screen_hears_it() {
    let (mut ui, root, field) = on_the_name(true, true);
    ui.tap(GamepadButton::South);
    assert!(is_open(&ui));
    assert_eq!(typed(&mut ui), "Ash");
    (0..3).for_each(|_| ui.tap(GamepadButton::West));
    // "B", by itself a capital; then "a", a space, "W".
    ui.tap(GamepadButton::DPadRight);
    ui.tap(GamepadButton::South);
    ui.tap(GamepadButton::DPadLeft);
    ui.tap(GamepadButton::South);
    ui.tap(GamepadButton::North);
    ui.tap(GamepadButton::DPadDown);
    ui.tap(GamepadButton::South);
    assert_eq!(typed(&mut ui), "Ba W");
    assert_eq!(value(&ui, field), "Ash", "nothing is written before Done");
    ui.tap(GamepadButton::RightTrigger);
    ui.tap(GamepadButton::South);
    assert_eq!(typed(&mut ui), "Ba W-");
    ui.tap(GamepadButton::Start);
    ui.frames(2);
    assert!(!is_open(&ui));
    assert_eq!((value(&ui, field), ui.world().resource::<Heard>().0.as_str()), ("Ba W-".to_owned(), "Ba W-"));
    assert_eq!(ui.focus(), Some(field), "back on the name");
    assert_eq!(ui.world().get::<ChargenScreen>(root).unwrap().tab(), 0);
}

#[test]
fn back_leaves_the_name_and_the_screen_below() {
    let (mut ui, root, field) = on_the_name(true, true);
    ui.tap(GamepadButton::South);
    ui.tap(GamepadButton::South);
    assert_ne!(typed(&mut ui), "Ash");
    ui.tap(GamepadButton::East);
    assert!(!is_open(&ui) && ui.world().get::<ChargenScreen>(root).is_some());
    assert_eq!((value(&ui, field), ui.focus()), ("Ash".to_owned(), Some(field)));
}

#[test]
fn a_real_keyboard_takes_over() {
    let (mut ui, _, field) = on_the_name(true, true);
    ui.tap(GamepadButton::South);
    // Q is "previous tab" on a screen without a field.
    key(&mut ui, KeyCode::KeyQ, Key::Character("q".into()));
    assert!(!is_open(&ui));
    assert_eq!((value(&ui, field), ui.focus()), ("Ashq".to_owned(), Some(field)));
}

/// Switched off, or in a game that places no such screen, confirm goes on to the next step as it always did.
#[test]
fn without_it_confirm_goes_on() {
    for (on, placed) in [(false, true), (true, false)] {
        let (mut ui, root, _) = on_the_name(on, placed);
        ui.tap(GamepadButton::South);
        ui.frames(2);
        assert!(!is_open(&ui));
        assert_eq!(ui.world().get::<ChargenScreen>(root).unwrap().tab(), 1, "{on} {placed}");
    }
}

/// `ui.typing.enabled` and `ui.typing.keys` reach the router and the letters; it is on from the start.
#[test]
fn the_tunables_switch_it_and_choose_the_letters() {
    use sf_tunables_bevy::{SetBy, Tunables, Value};
    assert!(sf_ui::typing::ENABLED.default_value());
    let (mut ui, ..) = on_the_name(true, true);
    let mut db = sf_records::RecordDb::new();
    sf_ui::register_kinds(&mut db).unwrap();
    let base = db.add_source("demo", &[]);
    let more = r#"[define(kind: "ui.type_keys", id: "other", value: (order: 9, small: ["z"], capitals: ["Z"], symbols: ["9"]))]"#;
    for text in [RECORDS, more] {
        sf_records::apply_record_file(&mut db, base, text, sf_records::RecordFormat::Ron).unwrap();
    }
    ui.world_mut().resource_mut::<TypeKeys>().set_records(&db);
    assert_eq!(ui.world().resource::<TypeKeys>().current().unwrap().small[0], "abcd", "an unknown id: the first");
    let mut tunables = ui.world_mut().resource_mut::<Tunables>();
    for (name, value) in [("ui.typing.enabled", Value::Bool(false)), ("ui.typing.keys", Value::Str("other".into()))] {
        let id = tunables.id(name).unwrap();
        tunables.set_noted(id, value, SetBy::Console, None).unwrap();
    }
    ui.frames(2);
    assert!(!ui.world().resource::<UiPadTyping>().0);
    assert_eq!(ui.world().resource::<TypeKeys>().current().unwrap().small[0], "z");
}

/// The options row's choices are the records, by `order`; a mod's own stands there by its label, and a stored one that is gone stays, last.
#[test]
fn the_options_offer_every_order_of_letters() {
    use sf_ui::{SettingValue, SettingsStore, UiRegistry};
    use sf_ui_bevy::UiSettingsStore;
    let mut db = sf_records::RecordDb::new();
    sf_ui::register_kinds(&mut db).unwrap();
    let base = db.add_source("demo", &[]);
    let row = r#"[
      define(kind: "ui.setting", id: "ui.typing.keys", value: (label: "Letters", page: "controls", group: "pad", kind: Choice(default: "few", options_from: "typing.keys"))),
      define(kind: "ui.type_keys", id: "runes", value: (label: "Old runes", order: 9, small: ["z"], capitals: ["Z"], symbols: ["9"])),
    ]"#;
    for text in [RECORDS, row] {
        let outcome = sf_records::apply_record_file(&mut db, base, text, sf_records::RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    }
    let mut store = SettingsStore::new(&UiRegistry::build(&db).0);
    store.set("ui.typing.keys", SettingValue::Text("gone".into())).unwrap();
    let mut ui = Ui::new();
    ui.world_mut().resource_mut::<TypeKeys>().set_records(&db);
    ui.world_mut().insert_resource(UiSettingsStore(store));
    ui.frames(2);
    let offered = ui.world().resource::<UiSettingsStore>().0.offered("typing.keys").unwrap_or_default().to_vec();
    let shown: Vec<_> = offered.iter().map(|o| (o.id.as_str(), o.label.as_str())).collect();
    assert_eq!(shown[..2], [("few", "few"), ("runes", "Old runes")]);
    assert_eq!((shown.len(), shown[2].0), (3, "gone"));
}
