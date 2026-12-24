//! Staged rows, Apply and Revert, and the keep-or-revert countdown (menus.md §5), with made-up
//! settings: `t.hat` (on trial for 3 s), `t.pet` (staged, its options given while running) and
//! `t.vol` (acts at once) on page `p`, `t.other` on page `q`.

use std::time::Duration;

use bevy::time::TimeUpdateStrategy;
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_ui::{SettingOption, SettingValue, SettingsStore, UiRegistry, register_kinds};
use sf_ui_bevy::UiSettingsStore;

use super::options_pane::window_rect;
use super::*;

const SETTINGS: &str = r#"
[[define]]
kind = "ui.setting"
id = "t.hat"
value = { label = "set-hat", page = "p", kind = { Choice = { default = "red", options = ["red", "blue"] } }, scope = "Machine", apply = { Confirm = { keep_seconds = 3 } } }

[[define]]
kind = "ui.setting"
id = "t.pet"
value = { label = "set-pet", page = "p", kind = { Choice = { default = "none", options = ["none"], options_from = "zoo.pets" } }, apply = { Confirm = { keep_seconds = 0 } } }

[[define]]
kind = "ui.setting"
id = "t.vol"
value = { label = "set-vol", page = "p", kind = { Int = { default = 5, min = 0, max = 9 } } }

[[define]]
kind = "ui.setting"
id = "t.other"
value = { label = "set-other", page = "q", kind = { Bool = { default = false } } }
"#;

fn text(s: &str) -> SettingValue {
    SettingValue::Text(s.into())
}

fn pets(ids: &[&str]) -> Vec<SettingOption> {
    let pet = |id: &&str| SettingOption {
        id: (*id).to_owned(),
        label: format!("The {id}"),
    };
    ids.iter().map(pet).collect()
}

/// The screen on page `p`, `t.hat` focused, over a store in the world; the game's clock is
/// paused and a frame lasts 100 ms of real time.
fn open() -> (Ui, Entity) {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let base = db.add_source("t", &[]);
    let outcome = apply_record_file(&mut db, base, SETTINGS, RecordFormat::Toml).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    let registry = UiRegistry::build(&db).0;
    let mut store = SettingsStore::new(&registry);
    store.offer_options("zoo.pets", pets(&["cat", "dog"]));
    let model = OptionsModel::from_settings(&registry, Some(&store), None);
    let (mut ui, root) = open_options_with(model);
    ui.world_mut().insert_resource(UiSettingsStore(store));
    ui.app
        .insert_resource(TimeUpdateStrategy::ManualDuration(
            Duration::from_millis(100),
        ));
    ui.world_mut()
        .resource_mut::<Time<Virtual>>()
        .pause();
    show_options_page(&mut ui, root, "p");
    ui.frames(2);
    (ui, root)
}

fn screen(ui: &Ui, root: Entity) -> &OptionsScreen {
    ui.world().get::<OptionsScreen>(root).unwrap()
}

fn stored(ui: &Ui, key: &str) -> SettingValue {
    ui.world().resource::<UiSettingsStore>().0.get(key).unwrap().clone()
}

fn shown_value(ui: &Ui, root: Entity, key: &str) -> SettingValue {
    screen(ui, root).model.row(key).unwrap().value.clone()
}

fn drawn(ui: &Ui, entity: Entity) -> bool {
    ui.world().get::<Node>(entity).unwrap().display != Display::None
}

fn saved_hat(ui: &Ui) -> Option<String> {
    let machine = ui.world().resource::<UiSettingsStore>().0.to_machine();
    Some(machine.get("t")?.get("hat")?.as_str()?.to_owned())
}

fn press(ui: &mut Ui, entity: Entity) {
    ui.world_mut().trigger(Activate { entity });
    ui.frames(2);
}

/// Stages the blue hat with the keyboard and applies it from the footer.
fn try_the_blue_hat(ui: &mut Ui, root: Entity) {
    let [apply, _] = options_parts(ui, root).staged_buttons();
    tap_key(ui, KeyCode::ArrowRight);
    while ui.focus() != Some(apply) {
        let before = ui.focus();
        tap_key(ui, KeyCode::ArrowDown);
        assert_ne!(ui.focus(), before, "Apply is not on the way down");
    }
    tap_key(ui, KeyCode::Enter);
}

#[test]
fn options_confirm_row_is_only_staged_and_the_footer_offers_apply_and_revert() {
    let (mut ui, root) = open();
    let rect = window_rect(&ui, root);
    let [apply, revert] = options_parts(&ui, root).staged_buttons();
    assert!(!drawn(&ui, apply) && !drawn(&ui, revert), "nothing is staged");

    tap_key(&mut ui, KeyCode::ArrowRight);
    assert_eq!(shown_value(&ui, root, "t.hat"), text("blue"));
    assert_eq!(stored(&ui, "t.hat"), text("red"), "only staged");
    assert_eq!(take_options(&mut ui), [], "the app hears nothing");
    assert!(drawn(&ui, apply) && drawn(&ui, revert));
    assert_eq!(window_rect(&ui, root), rect);

    // A row that acts at once still does, beside a staged one.
    let vol = options_parts(&ui, root).arrows("t.vol").unwrap()[1];
    press(&mut ui, vol);
    assert_eq!(
        take_options(&mut ui),
        [OptionsChange::Set("t.vol".into(), SettingValue::Int(6))]
    );

    press(&mut ui, revert);
    assert_eq!(shown_value(&ui, root, "t.hat"), text("red"));
    assert!(!drawn(&ui, apply));
    assert_eq!(ui.focus(), options_parts(&ui, root).row("t.hat"));
}

#[test]
fn options_apply_counts_down_with_revert_focused_and_the_end_puts_the_old_value_back() {
    let (mut ui, root) = open();
    try_the_blue_hat(&mut ui, root);
    let parts = options_parts(&ui, root);
    let (overlay, line, [_, revert]) = (parts.keep_overlay(), parts.keep_text(), parts.keep_buttons());
    assert_eq!(stored(&ui, "t.hat"), text("blue"), "in force");
    assert_eq!(saved_hat(&ui), None, "the file still has the old one");
    assert!(drawn(&ui, overlay));
    assert_eq!(ui.text_of(line), "Keep these settings? Reverting in 3 s");
    assert_eq!(ui.focus(), Some(revert));

    ui.frames(12);
    assert_eq!(ui.text_of(line), "Keep these settings? Reverting in 2 s");
    ui.frames(20);
    assert_eq!(stored(&ui, "t.hat"), text("red"), "real time ran while the game was paused");
    assert_eq!(shown_value(&ui, root, "t.hat"), text("red"));
    assert!(!drawn(&ui, overlay));
    assert!(!screen(&ui, root).can_apply());
    assert_eq!(ui.focus(), options_parts(&ui, root).row("t.hat"));
}

#[test]
fn options_keep_stays_and_revert_or_esc_go_back_by_key_mouse_and_pad() {
    // Keyboard: left to Keep, confirm.
    let (mut ui, root) = open();
    try_the_blue_hat(&mut ui, root);
    tap_key(&mut ui, KeyCode::ArrowLeft);
    tap_key(&mut ui, KeyCode::Enter);
    assert!(!screen(&ui, root).asking_keep());
    assert_eq!(saved_hat(&ui).as_deref(), Some("blue"));
    ui.frames(40);
    assert_eq!(stored(&ui, "t.hat"), text("blue"), "kept for good");

    // Mouse: a click on Revert.
    let (mut ui, root) = open();
    try_the_blue_hat(&mut ui, root);
    let [_, revert] = options_parts(&ui, root).keep_buttons();
    press(&mut ui, revert);
    assert_eq!(stored(&ui, "t.hat"), text("red"));

    // Esc is Revert, and closes only the question.
    let (mut ui, root) = open();
    try_the_blue_hat(&mut ui, root);
    tap_key(&mut ui, KeyCode::Escape);
    assert_eq!(stored(&ui, "t.hat"), text("red"));
    assert!(options_open(&ui));

    // Pad: stage, down to Apply, A; then A on Revert.
    let (mut ui, root) = open();
    let [apply, _] = options_parts(&ui, root).staged_buttons();
    ui.tap(GamepadButton::DPadRight);
    for _ in 0..8 {
        if ui.focus() != Some(apply) {
            ui.tap(GamepadButton::DPadDown);
        }
    }
    assert_eq!(ui.focus(), Some(apply));
    ui.tap(GamepadButton::South);
    ui.frames(1);
    assert_eq!(stored(&ui, "t.hat"), text("blue"));
    ui.tap(GamepadButton::South);
    ui.frames(1);
    assert_eq!(stored(&ui, "t.hat"), text("red"));
}

#[test]
fn options_leaving_the_page_or_the_screen_with_staged_rows_asks() {
    let (mut ui, root) = open();
    let page = screen(&ui, root).page();
    tap_key(&mut ui, KeyCode::ArrowRight);
    let [yes, no] = options_parts(&ui, root).confirm_buttons();
    let [apply, _] = options_parts(&ui, root).staged_buttons();

    // The tab key: No stays, still staged.
    tap_key(&mut ui, KeyCode::KeyE);
    assert!(screen(&ui, root).asking_leave());
    assert_eq!((screen(&ui, root).page(), ui.focus()), (page, Some(no)));
    press(&mut ui, no);
    assert_eq!(ui.focus(), Some(apply));
    assert_eq!(shown_value(&ui, root, "t.hat"), text("blue"));
    // Yes goes there, the staged value dropped.
    tap_key(&mut ui, KeyCode::KeyE);
    press(&mut ui, yes);
    assert_ne!(screen(&ui, root).page(), page);
    assert_eq!(shown_value(&ui, root, "t.hat"), text("red"));

    // Esc: the same question, then the screen closes.
    show_options_page(&mut ui, root, "p");
    tap_key(&mut ui, KeyCode::ArrowRight);
    tap_key(&mut ui, KeyCode::Escape);
    assert!(options_open(&ui) && screen(&ui, root).asking_leave());
    assert_eq!(take_options(&mut ui), []);
    press(&mut ui, yes);
    assert!(!options_open(&ui));
    assert_eq!(take_options(&mut ui), [OptionsChange::Back]);
    assert_eq!(stored(&ui, "t.hat"), text("red"));
}

#[test]
fn options_reset_page_stages_confirm_rows_and_sends_only_the_others() {
    let (mut ui, root) = open();
    try_the_blue_hat(&mut ui, root);
    let [keep, _] = options_parts(&ui, root).keep_buttons();
    press(&mut ui, keep);
    let vol = options_parts(&ui, root).arrows("t.vol").unwrap()[1];
    press(&mut ui, vol);
    let _ = take_options(&mut ui);

    let (reset, [yes, _]) = {
        let parts = options_parts(&ui, root);
        (parts.reset_page(), parts.confirm_buttons())
    };
    press(&mut ui, reset);
    press(&mut ui, yes);
    assert_eq!(take_options(&mut ui), [OptionsChange::Reset(vec!["t.vol".into()])]);
    assert_eq!(shown_value(&ui, root, "t.hat"), text("red"));
    assert_eq!(stored(&ui, "t.hat"), text("blue"), "staged at its default");
    assert_eq!(ui.focus(), Some(options_parts(&ui, root).staged_buttons()[0]));
}

#[test]
fn options_given_while_running_fill_the_row_and_a_new_list_reaches_the_open_screen() {
    let (mut ui, root) = open();
    let more = options_parts(&ui, root).arrows("t.pet").unwrap()[1];
    press(&mut ui, more);
    press(&mut ui, more);
    assert_eq!(option_value(&ui, root, "t.pet"), "The dog");
    // No seconds: Apply keeps it at once, without a question.
    let [apply, _] = options_parts(&ui, root).staged_buttons();
    press(&mut ui, apply);
    assert!(!screen(&ui, root).asking_keep());
    assert_eq!(stored(&ui, "t.pet"), text("dog"));

    let offer = |ui: &mut Ui, ids: &[&str]| {
        let mut store = ui.world_mut().resource_mut::<UiSettingsStore>();
        store.0.offer_options("zoo.pets", pets(ids));
        ui.frames(2);
    };
    offer(&mut ui, &["dog", "cow"]);
    press(&mut ui, more);
    assert_eq!(option_value(&ui, root, "t.pet"), "The cow");
    // The staged cow goes with its option; then the dog in force does.
    offer(&mut ui, &["dog"]);
    assert_eq!(option_value(&ui, root, "t.pet"), "The dog");
    assert!(!screen(&ui, root).can_apply());
    offer(&mut ui, &["cat"]);
    assert_eq!(shown_value(&ui, root, "t.pet"), text("none"));
}

/// Apply is one press away from any row, by key and by pad; its key stands on the button, and the focus stays where it was.
#[test]
fn options_apply_is_one_press_away_and_its_button_says_which() {
    let (mut ui, root) = open();
    let parts = options_parts(&ui, root);
    let ([apply, _], hat) = (parts.staged_buttons(), parts.row("t.hat").unwrap());
    tap_key(&mut ui, KeyCode::KeyF);
    assert!(!screen(&ui, root).asking_keep(), "nothing is staged: nothing happens");

    tap_key(&mut ui, KeyCode::ArrowRight);
    assert_eq!(ui.text_of(apply), "ApplyF");
    tap_key(&mut ui, KeyCode::KeyF);
    assert_eq!(stored(&ui, "t.hat"), text("blue"));
    assert!(screen(&ui, root).asking_keep());
    tap_key(&mut ui, KeyCode::KeyF);
    assert!(screen(&ui, root).asking_keep(), "the question is not answered by it");
    tap_key(&mut ui, KeyCode::Escape);
    assert_eq!((stored(&ui, "t.hat"), ui.focus()), (text("red"), Some(hat)));

    ui.tap(GamepadButton::DPadRight);
    ui.tap(GamepadButton::West);
    ui.frames(1);
    assert_eq!(stored(&ui, "t.hat"), text("blue"));
}
