//! An action's row (`kind = "Action"`): it shows its words, takes the focus by pad, keys and mouse, and says its key when activated.

use bevy::input::keyboard::KeyCode;
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_ui::{UiRegistry, register_kinds};

use super::*;
use crate::tests_hud_edit::Mouse;

const KEY: &str = "t.tidy";

const SETTINGS: &str = r#"
[[define]]
kind = "ui.option_page"
id = "p"
value = { order = -1 }

[[define]]
kind = "ui.setting"
id = "t.lamp"
value = { label = "set-lamp", page = "p", kind = { Bool = { default = true } } }

[[define]]
kind = "ui.setting"
id = "t.tidy"
value = { label = "set-tidy", description = "set-tidy-desc", page = "p", kind = "Action", enabled_if = [{ setting = "t.lamp", is = true }], visible_if = [{ phase = "frontend" }, { trait = "broom" }] }
"#;

fn model(broom: bool) -> OptionsModel {
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("UI record kinds register");
    let base = db.add_source("t", &[]);
    let outcome = apply_record_file(&mut db, base, SETTINGS, RecordFormat::Toml).expect("parse");
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    let (registry, errors) = UiRegistry::build(&db);
    assert!(errors.is_empty(), "{errors:?}");
    let source = sf_ui::L10nSource {
        mod_id: "t".into(),
        locale: "en".parse().unwrap(),
        path: "l10n/en/t.ftl".into(),
        text: "set-tidy = Tidy up\nset-tidy-desc = Sweeps the floor.\n".into(),
    };
    let words = sf_ui::Localizer::build(&["en".parse().unwrap()], &[source], false).0;
    let mut store = sf_ui::SettingsStore::new(&registry);
    store.set_trait("broom", broom);
    assert_eq!(store.get(KEY), None, "an action has no value");
    OptionsModel::from_settings(&registry, Some(&store), Some(&words))
}

/// The options with the lamp's row focused, on a screen the mouse can be on.
fn screen() -> (Ui, Entity) {
    let mut ui = Ui::sized(UVec2::new(1280, 720), |app| {
        app.add_plugins(bevy::ui_widgets::ButtonPlugin);
        app.init_resource::<OptionChanges>().add_systems(Update, collect_options.after(ScreenSystems::Sync));
    });
    let root = ui.open("options", OptionsScreen::new(model(true)));
    ui.frames(2);
    assert_eq!(options_parts(&ui, root).row_keys(), ["t.lamp", KEY]);
    (ui, root)
}

fn key(ui: &mut Ui, key: KeyCode) {
    ui.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
    ui.frames(1);
    ui.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(key);
    ui.frames(2);
}

fn told() -> [OptionsChange; 1] {
    [OptionsChange::Activate(KEY.into())]
}

#[test]
fn it_shows_its_words_and_no_value() {
    let (mut ui, root) = screen();
    ui.tap(GamepadButton::DPadDown);
    let parts = options_parts(&ui, root);
    let (row, pane) = (parts.row(KEY).unwrap(), parts.pane());
    assert_eq!(ui.text_of(row), "Tidy up", "its label alone");
    assert!(parts.value(KEY).is_none() && parts.arrows(KEY).is_none() && parts.checkbox(KEY).is_none());
    assert_eq!([pane.label, pane.description, pane.default].map(|e| ui.text_of(e)), ["Tidy up", "Sweeps the floor.", ""]);
    assert!(ui.class_of(row).contains("action"));
}

#[test]
fn pad_and_keys_reach_and_activate_it() {
    let (mut ui, root) = screen();
    ui.tap(GamepadButton::DPadDown);
    assert_eq!(ui.focus(), options_parts(&ui, root).row(KEY));
    for sideways in [GamepadButton::DPadLeft, GamepadButton::DPadRight] {
        ui.tap(sideways);
    }
    assert_eq!(take_options(&mut ui), [], "left and right change nothing");
    ui.tap(GamepadButton::South);
    assert_eq!(take_options(&mut ui), told());
    assert!(options_open(&ui), "the app decides what comes of it");

    key(&mut ui, KeyCode::ArrowUp);
    key(&mut ui, KeyCode::ArrowDown);
    assert_eq!(ui.focus(), options_parts(&ui, root).row(KEY));
    key(&mut ui, KeyCode::Enter);
    assert_eq!(take_options(&mut ui), told());
}

#[test]
fn a_click_activates_it_and_the_pointer_shows_its_description() {
    let (mut ui, root) = screen();
    let mut mouse = Mouse::new(&mut ui.app, 1.0);
    let parts = options_parts(&ui, root);
    let (row, description) = (parts.row(KEY).unwrap(), parts.pane().description);
    let at = ui.world().get::<UiGlobalTransform>(row).unwrap().translation;
    mouse.go(&mut ui.app, at);
    ui.frames(2);
    assert_eq!(ui.text_of(description), "Sweeps the floor.");
    assert_ne!(ui.focus(), Some(row), "hovering moves no focus");
    mouse.press(&mut ui.app);
    mouse.release(&mut ui.app);
    assert_eq!(take_options(&mut ui), told());
    assert_eq!(ui.focus(), Some(row));
}

#[test]
fn its_conditions_hold_as_for_any_row() {
    let (mut ui, root) = screen();
    ui.tap(GamepadButton::South);
    assert_eq!(take_options(&mut ui), [set("t.lamp", sf_ui::SettingValue::Bool(false))]);
    let row = options_parts(&ui, root).row(KEY).unwrap();
    ui.world_mut().trigger(Activate { entity: row });
    ui.frames(2);
    assert_eq!(take_options(&mut ui), [], "disabled without the lamp");

    let shown = |broom: bool, phase: &str| {
        let mut model = model(broom);
        model.set_condition_context(Some(phase), None);
        model.row(KEY).is_some()
    };
    assert_eq!([shown(true, "frontend"), shown(false, "frontend"), shown(true, "in_game")], [true, false, false]);
}
