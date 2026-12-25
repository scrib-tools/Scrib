//! The options and the keys, through the real screens: what is changed works at once and is there in the next run.

use std::path::Path;

use sf_app_bevy::AppPhase;
use sf_records::{RecordFormat, apply_record_file};
use sf_sample::Feel;
use sf_tunables_bevy::Tunables;
use sf_ui_bevy::{UiKeymap, UiRegistryRes};
use sf_ui_screens::{KeybindsFocus, KeybindsScreen, OptionsFocus, OptionsModel, OptionsScreen, ScreenLabels};

use super::save::{files, yard};
use super::*;

const MOUSE: &str = "sample.camera.mouse_rad";
const ON_EXIT: &str = "save.on_exit";

impl Run {
    fn options(&mut self) -> &OptionsScreen {
        let world = self.app.world_mut();
        world.query::<&OptionsScreen>().single(world).expect("the options are open")
    }

    /// The pause menu's options.
    pub(super) fn open_options(&mut self, down: usize) {
        self.tap(KeyCode::Escape);
        self.taps(&vec![KeyCode::ArrowDown; down]);
        self.tap(KeyCode::Enter);
        assert!(self.open("options"));
    }

    fn go_to(&mut self, focus: &OptionsFocus) {
        for _ in 0..12 {
            if self.options().focus() == focus {
                return;
            }
            self.tap(KeyCode::ArrowDown);
        }
        panic!("no way to {focus:?} from {:?}", self.options().focus());
    }

    pub(super) fn step_row(&mut self, key: &str, direction: KeyCode) {
        self.go_to(&OptionsFocus::Row(key.to_owned()));
        self.tap(direction);
    }

    pub(super) fn close_all(&mut self) {
        for _ in 0..4 {
            if self.menu_open() {
                self.tap(KeyCode::Escape);
            }
        }
        assert!(!self.menu_open());
    }

    fn open_keys(&mut self) {
        self.go_to_keys_row();
        self.tap(KeyCode::Enter);
        assert!(self.open("keybinds"));
    }

    /// The focus on the row that opens the keys, on whichever page it is.
    fn go_to_keys_row(&mut self) {
        let keys = OptionsFocus::Row(sf_ui::KEYBINDS_KEY.to_owned());
        let options = self.options();
        let page = options.model.pages.iter().position(|p| p.rows.iter().any(|r| r.key == sf_ui::KEYBINDS_KEY)).expect("a page has it");
        for _ in options.page()..page {
            self.tap(KeyCode::KeyE);
        }
        self.go_to(&keys);
    }

    /// The focus on column `col` of `action`'s row.
    fn go_to_key(&mut self, action: &str, col: usize) {
        let rows = self.app.world().resource::<UiKeymap>().0.rows(Some("gameplay"));
        let row = rows.iter().position(|r| r.action.action == action).expect("it has a row");
        for _ in 0..40 {
            let world = self.app.world_mut();
            let focus = world.query::<&KeybindsScreen>().single(world).expect("the keys are open").focus();
            let KeybindsFocus::Cell { row: at, col: at_col } = focus else { panic!("{focus:?}") };
            let key = match (at.cmp(&row), at_col.cmp(&col)) {
                (std::cmp::Ordering::Less, _) => KeyCode::ArrowDown,
                (std::cmp::Ordering::Greater, _) => KeyCode::ArrowUp,
                (_, std::cmp::Ordering::Less) => KeyCode::ArrowRight,
                (_, std::cmp::Ordering::Greater) => KeyCode::ArrowLeft,
                _ => return,
            };
            self.tap(key);
        }
        panic!("no way to {action}");
    }

    fn choose_key(&mut self, action: &str, key: KeyCode) {
        self.go_to_key(action, 0);
        self.taps(&[KeyCode::Enter, key]);
    }

    fn moves(&mut self, key: KeyCode) -> bool {
        let from = self.feet();
        self.until(&[key], 60, |r| r.feet().distance(from) > 0.5)
    }

    fn toasts(&self) -> usize {
        self.app.world().resource::<sf_ui_bevy::Toasts>().queue().visible().iter().count()
    }

    fn quiet(&mut self) {
        self.app.insert_resource(sf_ui_bevy::Toasts::default());
    }

    fn feel(&self) -> Feel {
        *self.app.world().resource::<Feel>()
    }

    fn exit(mut self) {
        self.app.world_mut().write_message(AppExit::Success);
        self.app.update();
    }
}

/// The yard with `text` for its `controls.toml`, as a mod's.
fn with_controls(text: &str) -> Content {
    let mut content = yard(&[]);
    content.controls = toml::from_str(text).expect("sound toml");
    content
}

fn at_home(folder: &Path) -> Run {
    Run::at_home(folder, yard(&[]))
}

#[test]
fn a_row_moves_its_tunable_and_is_there_in_the_next_run() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut run = at_home(folder.path());
    run.open_options(3);
    let shown: Vec<_> = run.options().model.pages.iter().flat_map(|p| &p.rows).map(|r| (r.key.clone(), r.value_text(&ScreenLabels::default()))).collect();
    let want = [(MOUSE, "0.0025"), ("sample.camera.stick_radps", "2.6"), ("sample.camera.distance_m", "3.5"), (ON_EXIT, "On"), (sf_ui::KEYBINDS_KEY, "")];
    assert_eq!(shown, want.map(|(k, v)| (k.to_owned(), v.to_owned())), "no row for sound or start videos");
    run.step_row(MOUSE, KeyCode::ArrowRight);
    assert!((run.feel().mouse - 0.003).abs() < 1e-6, "{}", run.feel().mouse);
    run.step_row(ON_EXIT, KeyCode::Enter);
    // Back to the menu it was opened from.
    run.tap(KeyCode::Escape);
    assert!(run.open("pause") && !run.open("options"));
    assert!(files(folder.path()).is_empty(), "nothing is written before the menus are closed");
    run.close_all();
    run.frames(3);
    assert_eq!(files(folder.path()), [folder.path().join("options.toml")]);

    let run = at_home(folder.path());
    assert!((run.feel().mouse - 0.003).abs() < 1e-6, "{}", run.feel().mouse);
    let tunables = run.app.world().resource::<Tunables>();
    assert_eq!(tunables.get(tunables.id(ON_EXIT).expect("it is declared")).as_bool(), Some(false));
}

#[test]
fn options_of_the_main_menu_are_kept_when_the_game_ends_there() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut run = Run::opened(yard(&[]), Some(folder.path()), true);
    run.frames(30);
    run.taps(&[KeyCode::ArrowDown, KeyCode::Enter]);
    run.step_row("sample.camera.distance_m", KeyCode::ArrowRight);
    run.tap(KeyCode::Escape);
    assert!(run.open("main_menu") && !run.open("options") && run.phase() == AppPhase::Frontend);
    run.exit();
    assert!((at_home(folder.path()).feel().distance - 4.0).abs() < 1e-6);
}

#[test]
fn a_mod_s_value_is_what_a_row_shows_until_the_player_chooses() {
    let mut content = yard(&[]);
    for (name, record, _) in &mut content.tunables {
        if name == "sample.camera.distance_m" {
            *record = ron::from_str(r#"(value: "6", source: "guess")"#).expect("a sound record");
        }
    }
    let folder = tempfile::tempdir().expect("a folder");
    let mut run = Run::at_home(folder.path(), content);
    run.open_options(3);
    assert!((run.feel().distance - 6.0).abs() < 1e-6);
    let row = run.options().model.row("sample.camera.distance_m").expect("a row").clone();
    assert_eq!((row.value_text(&ScreenLabels::default()), row.default_text(&ScreenLabels::default())), ("6.0".to_owned(), "6.0".to_owned()));
    run.step_row("sample.camera.distance_m", KeyCode::ArrowLeft);
    assert!((run.feel().distance - 5.5).abs() < 1e-6);
}

#[test]
fn one_more_option_is_a_row() {
    let mut content = yard(&[]);
    let mods = content.records.add_source("mine", &[]);
    let row = r#"[define(kind: "ui.setting", id: "sample.move.run_mps", value: (label: "set-run", kind: Float(default: 1.0, min: 1.0, max: 9.0, step: Some(0.5))))]"#;
    assert_eq!(apply_record_file(&mut content.records, mods, row, RecordFormat::Ron).expect("it parses").errors, []);
    content.screens = sf_ui::UiRegistry::build(&content.records).0;
    let run = Run::new(content);
    let registry = &run.app.world().resource::<UiRegistryRes>().0;
    let model = OptionsModel::from_settings(registry, None, None);
    assert_eq!(model.row("sample.move.run_mps").expect("a row").value_text(&ScreenLabels::default()), "4.5");
}

#[test]
fn a_new_key_works_at_once_for_the_body_the_list_and_saving_and_after_a_restart() {
    let folder = tempfile::tempdir().expect("a folder");
    let works = |run: &mut Run| {
        assert!(!run.moves(KeyCode::KeyW) && run.moves(KeyCode::KeyT), "walking");
        run.tap(KeyCode::KeyI);
        assert!(!run.open("items"), "the old key of the list");
        run.tap(KeyCode::KeyL);
        assert!(run.open("items"));
        run.tap(KeyCode::KeyL);
        assert!(!run.open("items"));
        run.quiet();
        run.tap(KeyCode::F5);
        assert_eq!(run.toasts(), 0, "the old key of saving");
        assert_eq!(run.told(KeyCode::F6), "Saved");
    };
    let mut run = at_home(folder.path());
    run.open_options(3);
    run.open_keys();
    run.quiet();
    for (action, key) in [("move_forward", KeyCode::KeyT), ("items", KeyCode::KeyL), ("quicksave", KeyCode::F6)] {
        run.choose_key(action, key);
    }
    // The key of another action is asked about, and does nothing else while it is chosen.
    run.choose_key("jump", KeyCode::F9);
    assert_eq!(run.toasts(), 0, "a key that is being chosen did something");
    run.taps(&[KeyCode::Escape, KeyCode::Escape]);
    assert!(run.open("options") && !run.open("keybinds"));
    run.close_all();
    works(&mut run);
    works(&mut at_home(folder.path()));
}

#[test]
fn a_reset_brings_back_the_file_s_key_a_mod_s_too() {
    let folder = tempfile::tempdir().expect("a folder");
    let base = BASE.text("assets/controls.toml");
    let text = base.replace("key:KeyI", "key:KeyP").replace("[ui]", "[ui]\nconfirm = { kbm = [\"key:KeyG\"] }");
    let mut run = Run::at_home(folder.path(), with_controls(&text));
    run.taps(&[KeyCode::KeyI]);
    assert!(!run.open("items"));
    run.tap(KeyCode::KeyP);
    assert!(run.open("items"), "the mod's key");
    run.taps(&[KeyCode::KeyP, KeyCode::Escape, KeyCode::ArrowDown, KeyCode::ArrowDown, KeyCode::ArrowDown, KeyCode::KeyG]);
    assert!(run.open("options"), "the mod's key for a window");
    run.go_to_keys_row();
    run.tap(KeyCode::KeyG);
    run.go_to_key("items", 0);
    run.taps(&[KeyCode::KeyG, KeyCode::KeyL]);
    // After the slots and hold or toggle: the reset.
    run.go_to_key("items", 4);
    run.tap(KeyCode::KeyG);
    run.close_all();
    run.tap(KeyCode::KeyL);
    assert!(!run.open("items"));
    run.tap(KeyCode::KeyP);
    assert!(run.open("items"));
    assert!(!folder.path().join("options.toml").exists() || !std::fs::read_to_string(folder.path().join("options.toml")).expect("it is read").contains("KeyP"));
}

/// A window's own keys stay its own, whatever they do in the game.
#[test]
fn a_key_a_window_needs_is_the_window_s() {
    let folder = tempfile::tempdir().expect("a folder");
    let text = BASE.text("assets/controls.toml").replace("key:KeyI", "key:Enter").replace("key:F5", "key:ArrowDown");
    let mut run = Run::at_home(folder.path(), with_controls(&text));
    run.quiet();
    run.tap(KeyCode::Escape);
    run.taps(&[KeyCode::ArrowDown; 3]);
    run.tap(KeyCode::Enter);
    assert!(run.open("options") && !run.open("items"));
    assert_eq!(run.toasts(), 0, "the arrow saved");
    run.close_all();
    run.tap(KeyCode::Enter);
    assert!(run.open("items"));
    run.tap(KeyCode::Escape);
    assert_eq!(run.told(KeyCode::ArrowDown), "Saved");
}

#[test]
fn without_a_folder_the_options_hold_for_the_run() {
    let mut run = Run::start();
    run.open_options(1);
    assert!(run.options().model.row(ON_EXIT).is_none(), "nothing is saved here");
    run.step_row(MOUSE, KeyCode::ArrowRight);
    run.close_all();
    assert!((run.feel().mouse - 0.003).abs() < 1e-6);
    assert!(run.app.world().get_resource::<sf_ui_bevy::UiProfile>().is_none(), "nowhere to write to");
}
