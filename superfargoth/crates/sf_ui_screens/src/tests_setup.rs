//! The setup screen (`setup_screen.rs`) and its driver (`setup_run.rs`), as a player goes through them: a made-up game,
//! "Harbour", on a disk of its own, through the real router.
#![allow(clippy::float_cmp)] // half of four knots

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::time::Instant;

use bevy::input::keyboard::Key;
use bevy::text::EditableText;
use bevy::ui::ScrollPosition;
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_tunables_bevy::{SetBy, Tunables, Value};
use sf_ui::setup::*;
use sf_ui::setup_folders::{FolderPage, FolderSpot};
use sf_ui::{L10nSource, LanguageIdentifier, Localizer};
use sf_ui_bevy::{FileDragAndDrop, UiLocalizer};
use tempfile::TempDir;

use super::tests_chargen::{key, typing_ui_with};
use super::*;

const STEPS: &str = r#"[
    define(kind: "ui.setup_step", id: "harbour", value: (label: "Where is the harbour?", note: "Any quay will do.", kind: Folder(holds: ["Quay/Bell.dat"], missing: "the bell",
        expects: [(path: "Quay/lamp.dat", beside: "Quay/Bell.dat", missing: "the lamp"), (path: "Quay/rope.dat")]))),
    define(kind: "ui.setup_step", id: "nets", value: (label: "Mend the nets", kind: Work(run: "mend", needs: ["harbour"], stages: [(id: "knots", label: "Knots", weight: 4)]))),
]"#;

const RUN: u32 = 0;
const FAIL: u32 = 1;
/// The verb waits after its second knot, for a stop or another mood.
const WAIT: u32 = 2;

#[derive(Resource, Default)]
struct Ended(Vec<SetupEvent>);

struct Harbour {
    dir: TempDir,
    knots: Arc<AtomicU32>,
    mood: Arc<AtomicU32>,
    /// The four knots are of other rope.
    changed: Arc<AtomicU32>,
}

impl Harbour {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        for folder in ["game/quay", "empty", "other/quay"] {
            fs::create_dir_all(dir.path().join(folder)).unwrap();
        }
        for file in ["game/quay/bell.dat", "game/quay/lamp.dat", "game/quay/rope.dat", "other/quay/bell.dat"] {
            fs::write(dir.path().join(file), "").unwrap();
        }
        Self { dir, knots: Arc::default(), mood: Arc::default(), changed: Arc::default() }
    }

    fn at(&self, path: &str) -> PathBuf {
        self.dir.path().join(path)
    }

    fn run(&self, place: &str) -> SetupRun {
        let mut db = RecordDb::new();
        sf_ui::register_kinds(&mut db).unwrap();
        let source = db.add_source("harbour", &[]);
        assert!(apply_record_file(&mut db, source, STEPS, RecordFormat::Ron).unwrap().errors.is_empty());
        let (knots, changed) = (self.knots.clone(), self.changed.clone());
        let check = move |_: &Folders| match (knots.load(SeqCst), changed.load(SeqCst)) {
            (4, 0) => SetupCheck::Done,
            (4, _) => SetupCheck::Changed { usable: true },
            _ => SetupCheck::Missing,
        };
        let (knots, mood, changed) = (self.knots.clone(), self.mood.clone(), self.changed.clone());
        let verbs = SetupVerbs::default().with("mend", check, move |_, progress| {
            progress.begin("knots", 4);
            progress.add(u64::from(knots.load(SeqCst)));
            while knots.load(SeqCst) < 4 {
                while mood.load(SeqCst) == WAIT && knots.load(SeqCst) == 2 && !progress.stopped() {
                    std::thread::yield_now();
                }
                if progress.stopped() {
                    return Err(SetupError::Stopped);
                }
                if mood.compare_exchange(FAIL, RUN, SeqCst, SeqCst).is_ok() {
                    return Err(SetupError::Failed("the rope broke".into()));
                }
                knots.fetch_add(1, SeqCst);
                progress.add(1);
            }
            changed.store(0, SeqCst);
            Ok(())
        });
        let places = vec![SetupPlace { step: "harbour".into(), path: self.at(place), origin: "Fish shop".into(), given: false }];
        SetupRun::start(SetupPlan { steps: setup_steps(&db), places, verbs, choices: Some(self.at("own/setup.ron")), ..SetupPlan::default() })
    }

    /// The screen over the run, with `place` looked at first.
    fn open(&self, place: &str) -> (Ui, Entity) {
        let mut ui = rig(|app| _ = app.add_plugins(SetupPlugin));
        ui.world_mut().insert_resource(SetupDriver::new(self.run(place)));
        let root = ui.open("setup", SetupScreen::default());
        (ui, root)
    }
}

fn rig(extra: impl FnOnce(&mut App)) -> Ui {
    typing_ui_with(|app| {
        app.insert_resource(UiRegistryRes(demo::sizes::registry()));
        if !app.is_plugin_added::<bevy::ui_widgets::ButtonPlugin>() {
            app.add_plugins(bevy::ui_widgets::ButtonPlugin);
        }
        extra(app);
        app.init_resource::<Ended>().add_message::<SetupEvent>();
        app.add_systems(Last, |mut events: MessageReader<SetupEvent>, mut ended: ResMut<Ended>| ended.0.extend(events.read()));
    })
}

fn until(ui: &mut Ui, root: Entity, met: impl Fn(&SetupScreenModel) -> bool) {
    let start = Instant::now();
    while !met(&screen(ui, root).model) {
        assert!(start.elapsed() < Duration::from_secs(60), "still {:?}", screen(ui, root).model);
        ui.frames(1);
    }
    ui.frames(3);
}

fn screen(ui: &Ui, root: Entity) -> &SetupScreen {
    ui.world().get::<SetupScreen>(root).unwrap()
}

fn entry(ui: &Ui, root: Entity, part: SetupPart) -> Entity {
    ui.world().get::<SetupScreenParts>(root).unwrap().entry(part).unwrap_or_else(|| panic!("no {part:?}"))
}

fn field(ui: &Ui, root: Entity) -> String {
    ui.world().get::<EditableText>(entry(ui, root, SetupPart::Field)).unwrap().value().to_string()
}

fn at_rest(m: &SetupScreenModel) -> bool {
    !m.busy && !matches!(&m.page, SetupPage::Folder(page) if page.reading)
}

fn refused(m: &SetupScreenModel) -> bool {
    at_rest(m) && matches!(&m.page, SetupPage::Folder(page) if page.refused.is_some())
}

fn ready(m: &SetupScreenModel) -> bool {
    !m.busy && matches!(m.page, SetupPage::Ready { .. })
}

/// The texts that are shown.
fn said(ui: &mut Ui) -> String {
    let texts = demo::clip::shown_texts(ui.world_mut());
    texts.into_iter().filter_map(|e| ui.world().get::<Text>(e).map(|t| t.0.clone())).collect::<Vec<_>>().join("\n")
}

#[track_caller]
fn says(ui: &mut Ui, words: &[&str]) {
    let said = said(ui);
    for word in words {
        assert!(said.contains(word), "no \"{word}\" in\n{said}");
    }
}

fn ended(ui: &Ui) -> &[SetupEvent] {
    &ui.world().resource::<Ended>().0
}

/// Types `text` over what the field has (chosen whole).
fn type_in(ui: &mut Ui, text: &str) {
    for c in text.chars() {
        key(ui, KeyCode::F24, Key::Character(c.to_string().into()));
    }
}

fn enter(ui: &mut Ui) {
    key(ui, KeyCode::Enter, Key::Enter);
}

fn click(ui: &mut Ui, entity: Entity) {
    let (pointer, hit) = pointer_hit(ui);
    let button = PointerButton::Primary;
    ui.world_mut().trigger(PointerPress { entity, pointer: pointer.clone(), hit: hit.clone(), button, count: 1 });
    ui.frames(1);
    ui.world_mut().trigger(PointerClick { entity, pointer: pointer.clone(), hit: hit.clone(), button, duration: Duration::ZERO, count: 1 });
    ui.world_mut().trigger(PointerRelease { entity, pointer, hit, button });
    ui.frames(3);
}

/// Steps with the pad until `part` has the focus.
#[track_caller]
fn walk(ui: &mut Ui, root: Entity, button: GamepadButton, part: SetupPart) {
    for _ in 0..12 {
        if screen(ui, root).focus() == Some(part) {
            assert_eq!(ui.focus(), Some(entry(ui, root, part)));
            return;
        }
        ui.tap(button);
    }
    panic!("{button:?} never reaches {part:?}, it is on {:?}", screen(ui, root).focus());
}

fn list_at(folder: PathBuf) -> impl Fn(&SetupScreenModel) -> bool {
    move |m| at_rest(m) && matches!(&m.page, SetupPage::Folder(page) if page.list.as_ref().is_some_and(|l| l.at.as_ref() == Some(&folder)))
}

fn folder_of(ui: &Ui, root: Entity, name: &str) -> SetupPart {
    let SetupPage::Folder(page) = &screen(ui, root).model.page else { panic!("no list") };
    SetupPart::Folder(page.list.as_ref().unwrap().folders.iter().position(|f| f.ends_with(name)).unwrap())
}

#[test]
fn with_the_keys_a_wrong_folder_is_refused_a_typed_one_taken_and_one_press_does_the_rest() {
    let harbour = Harbour::new();
    let (mut ui, root) = harbour.open("nowhere");
    until(&mut ui, root, at_rest);
    let looked = format!("Fish shop: {}", harbour.at("nowhere").display());
    says(&mut ui, &["Where is the harbour?", "Any quay will do.", "It was not found. Looked at:", &looked, "Type or paste the folder"]);
    assert_eq!((screen(&ui, root).focus(), field(&ui, root)), (Some(SetupPart::Field), harbour.dir.path().display().to_string()), "the nearest folder there is");
    let empty = harbour.at("empty").display().to_string();
    type_in(&mut ui, &empty);
    assert_eq!(field(&ui, root), empty, "typed over what was there");
    enter(&mut ui);
    until(&mut ui, root, refused);
    says(&mut ui, &[&format!("{empty}: This is not the right folder: the bell is not in it.")]);
    assert!(!said(&mut ui).contains("Looked at"));
    assert_eq!(field(&ui, root), empty, "to be mended, not typed again");
    type_in(&mut ui, &harbour.at("gone").display().to_string());
    enter(&mut ui);
    until(&mut ui, root, |m| refused(m) && matches!(&m.page, SetupPage::Folder(p) if p.refused.as_ref().unwrap().1 == SetupReason::NoFolder));
    says(&mut ui, &["This folder is not there."]);
    type_in(&mut ui, &format!("\"{}\"", harbour.at("game").display()));
    enter(&mut ui);
    until(&mut ui, root, ready);
    says(&mut ui, &["Before the first game", &harbour.at("game").display().to_string(), "Prepare", "Another folder", "Quit"]);
    assert_eq!(screen(&ui, root).focus(), Some(SetupPart::Act(SetupAct::Prepare)));
    enter(&mut ui);
    until(&mut ui, root, |m| m.page == SetupPage::Finished);
    assert_eq!(ended(&ui), [SetupEvent::Finished { complete: true }]);
    assert_eq!(*harbour.run("nowhere").state(), SetupState::Finished { complete: true }, "remembered, and nothing left to do");
}

#[test]
fn with_the_pad_the_folder_is_picked_from_the_list_and_the_work_stopped_and_gone_on_with() {
    let harbour = Harbour::new();
    harbour.mood.store(WAIT, SeqCst);
    let (mut ui, root) = harbour.open("empty/nowhere");
    until(&mut ui, root, list_at(harbour.at("empty")));
    says(&mut ui, &["No folders in "]);
    walk(&mut ui, root, GamepadButton::DPadDown, SetupPart::Up);
    ui.tap(GamepadButton::South);
    until(&mut ui, root, list_at(harbour.dir.path().into()));
    let [empty, game] = ["empty", "game"].map(|name| folder_of(&ui, root, name));
    assert_eq!(screen(&ui, root).focus(), Some(empty), "the folder it came from");
    walk(&mut ui, root, GamepadButton::DPadDown, game);
    ui.tap(GamepadButton::South);
    until(&mut ui, root, list_at(harbour.at("game")));
    assert_eq!((screen(&ui, root).focus(), field(&ui, root)), (Some(SetupPart::Up), harbour.at("game").display().to_string()));
    walk(&mut ui, root, GamepadButton::DPadRight, SetupPart::Act(SetupAct::Take));
    walk(&mut ui, root, GamepadButton::DPadLeft, SetupPart::Up);
    walk(&mut ui, root, GamepadButton::DPadDown, SetupPart::Act(SetupAct::Take));
    ui.tap(GamepadButton::South);
    until(&mut ui, root, ready);
    ui.tap(GamepadButton::South);
    until(&mut ui, root, |m| matches!(&m.page, SetupPage::Working { now, .. } if now.fraction == 0.5));
    says(&mut ui, &["Preparing the world", "Knots", "Working out the time left", "You can stop or close the game"]);
    let fill = ui.world().get::<SetupScreenParts>(root).unwrap().fill();
    assert_eq!(ui.world().get::<Node>(fill).unwrap().width, percent(50));
    assert_eq!(screen(&ui, root).focus(), Some(SetupPart::Act(SetupAct::Stop)));
    ui.tap(GamepadButton::East);
    assert!(matches!(screen(&ui, root).model.page, SetupPage::Working { stopping: false, .. }), "Back stops nothing");
    ui.tap(GamepadButton::South);
    until(&mut ui, root, ready);
    says(&mut ui, &["It goes on where it stopped.", "Go on"]);
    harbour.mood.store(RUN, SeqCst);
    ui.tap(GamepadButton::South);
    until(&mut ui, root, |m| m.page == SetupPage::Finished);
    assert_eq!((ended(&ui), harbour.knots.load(SeqCst)), (&[SetupEvent::Finished { complete: true }][..], 4));
}

#[test]
fn with_the_mouse_from_the_list_to_the_end() {
    let harbour = Harbour::new();
    let (mut ui, root) = harbour.open("nowhere");
    until(&mut ui, root, list_at(harbour.dir.path().into()));
    let row = entry(&ui, root, folder_of(&ui, root, "game"));
    click(&mut ui, row);
    until(&mut ui, root, list_at(harbour.at("game")));
    for (act, met) in [(SetupAct::Take, ready as fn(&SetupScreenModel) -> bool), (SetupAct::Prepare, |m| m.page == SetupPage::Finished)] {
        let button = entry(&ui, root, SetupPart::Act(act));
        click(&mut ui, button);
        until(&mut ui, root, met);
    }
    assert_eq!(ended(&ui), [SetupEvent::Finished { complete: true }]);
}

#[test]
fn a_folder_that_lacks_something_says_so_and_one_press_goes_on() {
    let harbour = Harbour::new();
    let (mut ui, root) = harbour.open("other");
    until(&mut ui, root, ready);
    let lacks = "This copy seems incomplete. Not in it: the lamp, Quay/rope.dat. You can go on";
    says(&mut ui, &[&harbour.at("other").display().to_string(), lacks, "Prepare", "Another folder"]);
    // A failure says it too: it may be why.
    harbour.mood.store(FAIL, SeqCst);
    enter(&mut ui);
    until(&mut ui, root, |m| matches!(m.page, SetupPage::Failed { .. }));
    says(&mut ui, &["the rope broke", lacks]);
    enter(&mut ui);
    until(&mut ui, root, |m| m.page == SetupPage::Finished);
    assert_eq!(ended(&ui), [SetupEvent::Finished { complete: true }]);
    let (mut ui, root) = Harbour::new().open("game");
    until(&mut ui, root, ready);
    assert!(!said(&mut ui).contains("incomplete"));
}

#[test]
fn another_folder_is_asked_for_and_back_keeps_the_one_there_is() {
    let harbour = Harbour::new();
    let (mut ui, root) = harbour.open("game");
    until(&mut ui, root, ready);
    walk(&mut ui, root, GamepadButton::DPadRight, SetupPart::Act(SetupAct::OtherFolder(0)));
    ui.tap(GamepadButton::South);
    until(&mut ui, root, list_at(harbour.at("game")));
    assert!(!said(&mut ui).contains("not found"));
    ui.tap(GamepadButton::East);
    until(&mut ui, root, ready);
    says(&mut ui, &[&harbour.at("game").display().to_string()]);
}

#[test]
fn a_folder_dropped_on_the_window_is_taken_and_a_wrong_one_refused() {
    let harbour = Harbour::new();
    let (mut ui, root) = harbour.open("nowhere");
    until(&mut ui, root, at_rest);
    let drop = |ui: &mut Ui, path: PathBuf| {
        let window = ui.world_mut().query_filtered::<Entity, With<bevy::window::PrimaryWindow>>().single(ui.world()).unwrap();
        ui.world_mut().write_message(FileDragAndDrop::DroppedFile { window, path_buf: path });
        ui.frames(1);
    };
    let game = |path: PathBuf| move |m: &SetupScreenModel| ready(m) && matches!(&m.page, SetupPage::Ready { folders, .. } if folders[0].path == path);
    drop(&mut ui, harbour.at("empty"));
    until(&mut ui, root, refused);
    drop(&mut ui, harbour.at("game"));
    until(&mut ui, root, game(harbour.at("game")));
    drop(&mut ui, harbour.at("other"));
    until(&mut ui, root, game(harbour.at("other")));
    drop(&mut ui, harbour.at("empty"));
    until(&mut ui, root, refused);
    key(&mut ui, KeyCode::Escape, Key::Escape);
    until(&mut ui, root, game(harbour.at("other")));
}

#[test]
fn what_failed_is_told_and_tried_again_or_left() {
    let harbour = Harbour::new();
    harbour.mood.store(FAIL, SeqCst);
    let (mut ui, root) = harbour.open("game");
    until(&mut ui, root, ready);
    enter(&mut ui);
    let failed = |m: &SetupScreenModel| !m.busy && matches!(m.page, SetupPage::Failed { .. });
    until(&mut ui, root, failed);
    says(&mut ui, &["One step did not work", "Mend the nets: the rope broke", "What is finished stays.", "Try again", "Another folder", "Quit"]);
    assert!(!said(&mut ui).contains("Start anyway"));
    harbour.mood.store(FAIL, SeqCst);
    enter(&mut ui);
    until(&mut ui, root, |m| !failed(m) || harbour.mood.load(SeqCst) == RUN);
    until(&mut ui, root, failed);
    walk(&mut ui, root, GamepadButton::DPadRight, SetupPart::Act(SetupAct::Quit));
    ui.tap(GamepadButton::South);
    assert_eq!(ended(&ui), [SetupEvent::Quit]);
    let (mut ui, root) = harbour.open("game");
    until(&mut ui, root, ready);
    harbour.mood.store(FAIL, SeqCst);
    enter(&mut ui);
    until(&mut ui, root, failed);
    enter(&mut ui);
    until(&mut ui, root, |m| m.page == SetupPage::Finished);
}

#[test]
fn what_changed_may_be_left_as_it_is_also_after_a_failure() {
    let harbour = Harbour::new();
    harbour.knots.store(4, SeqCst);
    harbour.changed.store(1, SeqCst);
    let (mut ui, root) = harbour.open("game");
    until(&mut ui, root, ready);
    says(&mut ui, &["Your mods have changed", "Only what the change touches", "Start without it"]);
    walk(&mut ui, root, GamepadButton::DPadRight, SetupPart::Act(SetupAct::StartWithout));
    ui.tap(GamepadButton::South);
    until(&mut ui, root, |m| m.page == SetupPage::Finished);
    assert_eq!(ended(&ui), [SetupEvent::Finished { complete: false }]);
    // Failed, and usable.
    let mut ui = rig(|_| {});
    let page = SetupPage::Failed { step: "Mend the nets".into(), reason: SetupReason::Said("a storm".into()), usable: true, skip: false, folders: Vec::new() };
    let root = ui.open("setup", shown_page(page));
    walk(&mut ui, root, GamepadButton::DPadRight, SetupPart::Act(SetupAct::StartWithout));
    says(&mut ui, &["Start anyway"]);
    ui.world_mut().init_resource::<Messages<SetupScreenEvent>>();
    ui.set_button(GamepadButton::South, true);
    ui.frames(1);
    let asked: Vec<SetupIntent> = ui.world_mut().resource_mut::<Messages<SetupScreenEvent>>().drain().map(|e| e.intent).collect();
    assert_eq!(asked, [SetupIntent::StartWithout]);
}

#[test]
fn after_a_failure_another_folder_may_be_taken() {
    let harbour = Harbour::new();
    harbour.mood.store(FAIL, SeqCst);
    let (mut ui, root) = harbour.open("game");
    until(&mut ui, root, ready);
    enter(&mut ui);
    until(&mut ui, root, |m| matches!(m.page, SetupPage::Failed { .. }));
    walk(&mut ui, root, GamepadButton::DPadRight, SetupPart::Act(SetupAct::OtherFolder(0)));
    ui.tap(GamepadButton::South);
    until(&mut ui, root, at_rest);
    type_in(&mut ui, &harbour.at("other").display().to_string());
    enter(&mut ui);
    until(&mut ui, root, ready);
    says(&mut ui, &[&harbour.at("other").display().to_string(), "Go on"]);
}

#[test]
fn what_is_typed_while_the_first_list_is_read_stays() {
    let mut ui = rig(|_| {});
    let page = SetupFolderPage { step: "harbour".into(), label: "Where?".into(), reading: true, ..SetupFolderPage::default() };
    let shown = |page: &SetupFolderPage| SetupPage::Folder(Box::new(page.clone()));
    let root = ui.open("setup", shown_page(shown(&page)));
    ui.frames(3);
    type_in(&mut ui, "/q");
    let say = |ui: &mut Ui, path: &str, walked: bool| {
        let read = SetupFolderPage { path: path.into(), walked, reading: false, ..page.clone() };
        ui.world_mut().get_mut::<SetupScreen>(root).unwrap().model.page = shown(&read);
        ui.frames(3);
        field(ui, root)
    };
    assert_eq!(say(&mut ui, "/a", false), "/q");
    assert_eq!(say(&mut ui, "/b", true), "/b", "gone to in the list");
    assert_eq!(say(&mut ui, "/c", false), "/c", "nothing typed since");
}

#[test]
fn while_it_stops_one_can_leave() {
    let mut ui = rig(|_| {});
    let root = ui.open("setup", shown_page(SetupPage::Working { now: SetupNow::default(), stopping: true }));
    ui.frames(3);
    says(&mut ui, &["Stopping...", "Quit"]);
    walk(&mut ui, root, GamepadButton::DPadRight, SetupPart::Act(SetupAct::Quit));
    assert_eq!(ui.world_mut().get_mut::<SetupScreen>(root).unwrap().activate(SetupPart::Act(SetupAct::Quit), ""), Some(SetupIntent::Quit));
}

#[test]
fn a_game_without_its_steps_says_so_and_never_that_all_is_ready() {
    let mut ui = rig(|app| _ = app.add_plugins(SetupPlugin));
    ui.world_mut().insert_resource(SetupDriver::new(SetupRun::start(SetupPlan::default())));
    let root = ui.open("setup", SetupScreen::default());
    until(&mut ui, root, |m| matches!(m.page, SetupPage::Failed { usable: false, .. }));
    says(&mut ui, &["list of what to prepare could not be read (none)", "Quit"]);
    assert_eq!(ended(&ui), []);
}

fn shown_page(page: SetupPage) -> SetupScreen {
    let mut screen = SetupScreen::default();
    screen.model.page = page;
    screen
}

#[test]
fn a_slow_folder_says_it_is_read_a_locked_one_why_and_a_look_leaves_only_quit() {
    let mut ui = rig(|_| {});
    let at = |path: &str| FolderPage { at: Some(path.into()), up: Some(FolderSpot::Drives), folders: vec![Path::new(path).join("Quay")], failed: None };
    let page = SetupFolderPage { step: "harbour".into(), label: "Where?".into(), path: "/a".into(), list: Some(at("/a")), reading: true, ..SetupFolderPage::default() };
    let root = ui.open("setup", shown_page(SetupPage::Folder(page.clone().into())));
    says(&mut ui, &["Reading...", "Quay"]);
    let show = |ui: &mut Ui, page: SetupFolderPage, busy| {
        ui.world_mut().get_mut::<SetupScreen>(root).unwrap().model = SetupScreenModel { page: SetupPage::Folder(page.into()), busy };
        ui.frames(3);
    };
    show(&mut ui, SetupFolderPage { list: Some(FolderPage { folders: Vec::new(), failed: Some("no entry".into()), ..at("/b") }), reading: false, ..page.clone() }, false);
    says(&mut ui, &["/b: A file could not be read or written: no entry", ".. up"]);
    let many = FolderPage { at: None, up: None, folders: (0..450).map(|n| format!("/{n}").into()).collect(), failed: None };
    show(&mut ui, SetupFolderPage { list: Some(many), reading: false, ..page.clone() }, false);
    says(&mut ui, &["Drives:", "50 more are not shown."]);
    show(&mut ui, page, true);
    says(&mut ui, &["Looking at the folder..."]);
    let mut screen = ui.world_mut().get_mut::<SetupScreen>(root).unwrap();
    let asked = [SetupPart::Field, SetupPart::Up, SetupPart::Folder(0), SetupPart::Act(SetupAct::Take), SetupPart::Act(SetupAct::Quit)].map(|part| screen.activate(part, "/a"));
    assert_eq!(asked, [None, None, None, None, Some(SetupIntent::Quit)]);
}

#[test]
fn a_reason_longer_than_the_screen_scrolls_with_the_keys() {
    let mut ui = rig(|_| {});
    let page = SetupPage::Failed { step: "Nets".into(), reason: SetupReason::Said("The rope broke.\n".repeat(200)), usable: false, skip: false, folders: Vec::new() };
    let root = ui.open("setup", shown_page(page));
    let body = with_class(&ui, root, "sf-setup-body")[0];
    let y = |ui: &Ui| ui.world().get::<ScrollPosition>(body).unwrap().y;
    let steps = |ui: &mut Ui, code, logical: Key, n| (0..n).for_each(|_| key(ui, code, logical.clone()));
    steps(&mut ui, KeyCode::ArrowDown, Key::ArrowDown, 2);
    assert!(y(&ui) > 0.0);
    steps(&mut ui, KeyCode::ArrowUp, Key::ArrowUp, 4);
    assert_eq!(y(&ui), 0.0);
    assert_eq!(screen(&ui, root).focus(), Some(SetupPart::Act(SetupAct::TryAgain)));
}

#[test]
fn the_time_left_is_told_in_words() {
    let labels = SetupLabels::default();
    let told = [(None, false), (Some(0), false), (Some(1), false), (Some(12), false), (Some(1), true), (Some(12), true)].map(|(n, most)| labels.left(n, most));
    let words = ["Working out the time left", "Less than a minute left", "About a minute left", "About 12 minutes left", "At most a minute left", "At most 12 minutes left"];
    assert_eq!(told, words);
}

/// The estimate's tunables reach the run: with nothing to wait for, the time left is told at once.
#[test]
fn an_override_of_the_estimates_rules_reaches_the_screen() {
    let harbour = Harbour::new();
    harbour.mood.store(WAIT, SeqCst);
    let (mut ui, root) = harbour.open("game");
    let mut tunables = ui.world_mut().resource_mut::<Tunables>();
    for name in ["ui.setup.known_after_s", "ui.setup.known_after_share"] {
        let id = tunables.id(name).unwrap();
        tunables.set_noted(id, Value::Float(0.0), SetBy::User, None).unwrap();
    }
    until(&mut ui, root, ready);
    enter(&mut ui);
    until(&mut ui, root, |m| matches!(&m.page, SetupPage::Working { now, .. } if now.minutes == Some(0)));
    says(&mut ui, &["Less than a minute left"]);
}

/// A record's texts may be keys; a language chosen while the screen is open reaches them and the screen's own words.
#[test]
fn a_language_reaches_the_records_texts_and_the_screens_own() {
    let harbour = Harbour::new();
    harbour.mood.store(WAIT, SeqCst);
    let (mut ui, root) = harbour.open("game");
    until(&mut ui, root, ready);
    enter(&mut ui);
    until(&mut ui, root, |m| matches!(&m.page, SetupPage::Working { now, .. } if now.fraction == 0.5));
    says(&mut ui, &["Knots", "Stop"]);
    let locale: LanguageIdentifier = "en".parse().unwrap();
    let text = "setup-stop = Zo stop\nKnots = Zo loops\n".into();
    let (strings, issues) = Localizer::build(std::slice::from_ref(&locale), &[L10nSource { mod_id: "zo".into(), locale: locale.clone(), path: String::new(), text }], false);
    assert!(issues.is_empty(), "{issues:?}");
    ui.world_mut().insert_resource(UiLocalizer(strings));
    ui.frames(4);
    says(&mut ui, &["Zo stop", "Zo loops"]);
}
