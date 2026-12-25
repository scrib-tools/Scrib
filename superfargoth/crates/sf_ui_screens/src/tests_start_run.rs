//! The start page over a real run and real mods (`start_run.rs`, `start_mod_host.rs`): a made-up game, "Harbour", on a disk of its own,
//! through the real router. The host's shop is the folder "game/bell.dat" stands in.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use bevy::input::keyboard::Key;
use sf_mods::{ModId, ModRepository, Profile};
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_ui::setup::*;
use sf_ui::setup_parts::PartState;
use tempfile::TempDir;

use super::tests_chargen::{key, typing_ui_with};
use super::*;

const STEPS: &str = r#"[
    define(kind: "ui.setup_step", id: "harbour", value: (label: "Where is the harbour?", kind: Folder(holds: ["bell.dat"], missing: "the bell"))),
    define(kind: "ui.setup_step", id: "nets", value: (label: "The nets", kind: Work(run: "mend", needs: ["harbour"], stages: [(id: "look", label: "Looking", weight: 1), (id: "knots", label: "Knots", weight: 1), (id: "tar", label: "Tar", weight: 1)],
        parts: [(id: "knots", label: "Knots", work: ["knots"]), (id: "tar", label: "Tar", work: ["tar"], steps: ["ropes"], can_wait: true, without: "the shine")]))),
]"#;

#[derive(Resource, Default)]
struct Ended(Vec<StartEnd>);
/// How often the page was written.
#[derive(Resource, Default)]
struct Written(u32);

struct Harbour {
    dir: TempDir,
    /// What the nets were mended for: the text of the profile then.
    made: Arc<Mutex<Option<String>>>,
    /// The verb waits after the knots.
    slow: Arc<AtomicBool>,
    fail: Arc<AtomicBool>,
    runs: Arc<AtomicU32>,
    /// How often the mods were read.
    reads: Arc<AtomicU32>,
}

impl Harbour {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        fs::create_dir_all(dir.path().join("game")).unwrap();
        fs::write(dir.path().join("game/bell.dat"), "").unwrap();
        let harbour = Self { dir, made: Arc::default(), slow: Arc::default(), fail: Arc::default(), runs: Arc::default(), reads: Arc::default() };
        for name in ["lamp", "rope"] {
            harbour.put("user/mods", name);
        }
        harbour
    }

    fn at(&self, path: &str) -> PathBuf {
        self.dir.path().join(path)
    }

    fn put(&self, into: &str, name: &str) {
        let root = self.at(into).join(name);
        fs::create_dir_all(root.join("assets")).unwrap();
        fs::write(root.join("assets/net.dat"), "").unwrap();
        fs::write(root.join("mod.toml"), format!("id = \"{name}\"\nname = \"The {name}\"\nversion = \"1.0.0\"\n[content]\nassets = [\"assets\"]\n")).unwrap();
    }

    fn profile(&self) -> PathBuf {
        self.at("user/profiles/quay.toml")
    }

    fn write_profile(&self, text: &str) {
        fs::create_dir_all(self.at("user/profiles")).unwrap();
        fs::write(self.profile(), text).unwrap();
    }

    fn run(&self, place: &str) -> SetupRun {
        let mut db = RecordDb::new();
        sf_ui::register_kinds(&mut db).unwrap();
        let source = db.add_source("harbour", &[]);
        assert!(apply_record_file(&mut db, source, STEPS, RecordFormat::Ron).unwrap().errors.is_empty());
        let (profile, made) = (self.profile(), self.made.clone());
        let now = move || fs::read_to_string(&profile).unwrap_or_default();
        let (seen, slow, fail, runs) = (now.clone(), self.slow.clone(), self.fail.clone(), self.runs.clone());
        let check = {
            let made = made.clone();
            move |_: &Folders| match &*made.lock().unwrap() {
                None => SetupCheck::Missing,
                Some(text) if *text == seen() => SetupCheck::Done,
                Some(text) if *text == format!("{} without the tar", seen()) => SetupCheck::DoneButLeft,
                Some(_) => SetupCheck::Changed { usable: true },
            }
        };
        let content = now.clone();
        let verbs = SetupVerbs::default().with("mend", check, move |_, progress| {
            runs.fetch_add(1, SeqCst);
            if progress.to_look_over() == ["ropes"] {
                progress.begin(sf_ui::progress::LOOK_STAGE, 1);
            }
            while slow.load(SeqCst) && !progress.to_look_over().is_empty() {
                std::thread::sleep(Duration::from_millis(1));
            }
            progress.begin("knots", 1);
            while slow.load(SeqCst) {
                if progress.stopped() {
                    return Err(SetupError::Stopped);
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            if fail.load(SeqCst) {
                return Err("the rope broke".to_owned().into());
            }
            let tar = progress.wants("tar");
            if tar {
                progress.begin("tar", 1);
            }
            *made.lock().unwrap() = Some(if tar { now() } else { format!("{} without the tar", now()) });
            Ok(())
        });
        let verbs = verbs.made_from("mend", move |_| Some(content())).looks_over("mend");
        let places = vec![SetupPlace { step: "harbour".into(), path: self.at(place), origin: "Shop".into(), given: false }];
        SetupRun::start_looking(SetupPlan { steps: setup_steps(&db), places, verbs, choices: Some(self.at("user/setup.ron")), ..SetupPlan::default() })
    }

    fn mods(&self) -> StartModHost {
        let (folder, file) = (self.at("user/mods"), self.profile());
        let reads = self.reads.clone();
        let read = move |_: &Folders| {
            reads.fetch_add(1, SeqCst);
            let profile = if file.exists() { Profile::load(&file).map_err(|e| e.to_string())? } else { Profile::new("quay", []) };
            let refused = sf_mods::add_archives(&folder, &[]);
            Ok(InstalledMods { repo: ModRepository::scan(std::slice::from_ref(&folder), &[]), profile, refused })
        };
        let into = self.at("user/mods");
        let add = move |_: &Folders, folder: &Path| sf_mods::add_mods(folder, &into, &[]).map_err(|e| e.to_string());
        StartModHost { folder: self.at("user/mods"), profiles: self.at("user/profiles"), fixed: vec![ModId::new("core").unwrap()], read: Arc::new(read), add: Arc::new(add), show: None }
    }

    fn open(&self, place: &str) -> (Ui, Entity) {
        let mut ui = typing_ui_with(|app| {
            app.insert_resource(UiRegistryRes(demo::sizes::registry()));
            if !app.is_plugin_added::<bevy::ui_widgets::ButtonPlugin>() {
                app.add_plugins(bevy::ui_widgets::ButtonPlugin);
            }
            app.add_plugins(StartRunPlugin).init_resource::<Ended>().init_resource::<Written>();
            app.add_systems(Last, |mut events: MessageReader<StartEnd>, mut ended: ResMut<Ended>| ended.0.extend(events.read()));
            app.add_systems(Last, |pages: Query<(), Changed<StartPage>>, mut written: ResMut<Written>| written.0 += u32::from(!pages.is_empty()));
        });
        ui.world_mut().insert_resource(StartDriver::new(self.run(place), Some(self.mods()), "Harbour", "0.4.2"));
        let root = ui.open("start", StartPage::default());
        (ui, root)
    }

    /// As it stands on most days: all is ready, both mods saved.
    fn ready(&self) -> (Ui, Entity) {
        self.write_profile("enabled = [\"core\", \"lamp\", \"rope\"]\nknown = [\"core\", \"lamp\", \"rope\"]\n[limits]\nmemory_mib = 7\n");
        *self.made.lock().unwrap() = Some(fs::read_to_string(self.profile()).unwrap());
        let (mut ui, root) = self.open("game");
        until(&mut ui, root, |m| m.play && !m.busy && !m.mods.locked);
        (ui, root)
    }
}

fn page(ui: &Ui, root: Entity) -> &StartPage {
    ui.world().get::<StartPage>(root).unwrap()
}

#[track_caller]
fn until(ui: &mut Ui, root: Entity, met: impl Fn(&StartPageModel) -> bool) {
    let start = Instant::now();
    while !met(&page(ui, root).model) {
        assert!(start.elapsed() < Duration::from_secs(60), "still {:?}", page(ui, root).model);
        ui.frames(1);
        std::thread::sleep(Duration::from_millis(1));
    }
    ui.frames(3);
}

fn enter(ui: &mut Ui) {
    key(ui, KeyCode::Enter, Key::Enter);
}

/// Presses the button of `act`, which has to be there and answer.
#[track_caller]
fn press(ui: &mut Ui, root: Entity, act: &StartAct) {
    let button = ui.world().get::<StartPageParts>(root).unwrap().entry(act).unwrap_or_else(|| panic!("no {act:?}"));
    ui.world_mut().trigger(Activate { entity: button });
    ui.frames(3);
}

fn ended(ui: &Ui) -> &[StartEnd] {
    &ui.world().resource::<Ended>().0
}

fn states(ui: &Ui, root: Entity) -> Vec<PartState> {
    page(ui, root).model.parts.iter().map(|p| p.state).collect()
}

fn mods(ui: &Ui, root: Entity) -> Vec<(String, bool)> {
    page(ui, root).model.mods.rows.iter().map(|r| (r.id.clone(), r.on)).collect()
}

fn folder_page(ui: &mut Ui) -> Option<SetupScreenModel> {
    let mut screens = ui.world_mut().query::<&SetupScreen>();
    screens.iter(ui.world()).next().map(|s| s.model.clone())
}

fn at(path: &Path) -> SetupIntent {
    SetupIntent::Take(path.into())
}

fn folder_says(ui: &mut Ui, intent: SetupIntent) {
    let screen = ui.world_mut().query_filtered::<Entity, With<SetupScreen>>().single(ui.world()).unwrap();
    ui.world_mut().write_message(SetupScreenEvent { screen, intent });
    ui.frames(3);
}

#[test]
fn a_first_start_prepares_may_be_cancelled_and_enter_on_play_is_the_end() {
    let harbour = Harbour::new();
    harbour.slow.store(true, SeqCst);
    let (mut ui, root) = harbour.open("game");
    until(&mut ui, root, |m| !m.busy);
    assert_eq!((page(&ui, root).focus(), states(&ui, root)), (Some(&StartAct::Prepare), vec![PartState::Missing; 2]));
    enter(&mut ui);
    until(&mut ui, root, |m| m.run.is_some() && m.parts[0].state == PartState::Running);
    enter(&mut ui);
    until(&mut ui, root, |m| m.run.is_none());
    assert_eq!((page(&ui, root).focus(), harbour.runs.load(SeqCst)), (Some(&StartAct::Prepare), 1), "cancelled");
    harbour.slow.store(false, SeqCst);
    enter(&mut ui);
    until(&mut ui, root, |m| m.play && m.run.is_none());
    assert_eq!(states(&ui, root), [PartState::Ready; 2]);
    assert_eq!((page(&ui, root).focus(), ended(&ui)), (Some(&StartAct::Play), &[][..]), "ready is not the end: the player starts it");
    enter(&mut ui);
    assert_eq!(ended(&ui), [StartEnd::Play]);
}

#[test]
fn a_failure_is_on_its_part_and_try_again_does_it() {
    let harbour = Harbour::new();
    harbour.fail.store(true, SeqCst);
    let (mut ui, root) = harbour.open("game");
    until(&mut ui, root, |m| !m.busy);
    enter(&mut ui);
    until(&mut ui, root, |m| m.parts[0].state == PartState::Failed);
    let model = &page(&ui, root).model;
    assert_eq!((model.play, model.trouble.as_deref(), model.parts[0].failures[0].line.as_str()), (false, None, "the rope broke"));
    harbour.fail.store(false, SeqCst);
    press(&mut ui, root, &StartAct::Details);
    let again = StartAct::Again(PartId { step: "nets".into(), id: "knots".into() });
    assert_eq!(page(&ui, root).focus(), Some(&again));
    let offered = page(&ui, root).lines().concat();
    assert!(!offered.contains(&StartAct::Leave(PartId { step: "nets".into(), id: "knots".into() })), "it may not wait: {offered:?}");
    enter(&mut ui);
    until(&mut ui, root, |m| m.play && m.run.is_none());
    let offered = page(&ui, root).lines().concat();
    assert_eq!(offered.iter().filter(|a| matches!(a, StartAct::Again(_))).count(), 2, "each ready part: {offered:?}");
}

#[test]
fn a_wanted_folder_is_asked_for_over_the_page_and_leads_back_to_it() {
    let harbour = Harbour::new();
    let (mut ui, root) = harbour.open("nowhere");
    ui.frames(3);
    assert!(matches!(folder_page(&mut ui).unwrap().page, SetupPage::Folder(p) if p.step == "harbour" && !p.keep));
    let (user, game) = (harbour.at("user"), harbour.at("game"));
    folder_says(&mut ui, at(&user));
    refused(&mut ui, &user);
    folder_says(&mut ui, at(&game));
    until(&mut ui, root, |m| !m.busy);
    assert_eq!(folder_page(&mut ui), None);
    assert!(ui.world().resource::<ScreenStackRes>().0.input_target().is_some_and(|t| t.id.as_str() == "start"));
    enter(&mut ui);
    until(&mut ui, root, |m| m.play);
}

/// The folder page once it refused `path`.
fn refused(ui: &mut Ui, path: &Path) {
    let start = Instant::now();
    while !matches!(folder_page(ui).unwrap().page, SetupPage::Folder(p) if p.refused.as_ref().is_some_and(|(refused, _)| refused == path)) {
        assert!(start.elapsed() < Duration::from_secs(60));
        ui.frames(1);
    }
}

#[test]
fn another_folder_is_asked_for_when_all_is_ready_and_back_changes_nothing() {
    let harbour = Harbour::new();
    let (mut ui, root) = harbour.ready();
    let folder = StartAct::Folder("harbour".into());
    press(&mut ui, root, &StartAct::Details);
    let before = page(&ui, root).model.clone();
    assert_eq!((before.folders[0].label.as_str(), &before.folders[0].path), ("Where is the harbour?", &harbour.at("game")));
    press(&mut ui, root, &folder);
    assert!(matches!(folder_page(&mut ui).unwrap().page, SetupPage::Folder(p) if p.step == "harbour" && p.keep));
    assert!(page(&ui, root).model == StartPageModel { busy: true, ..before.clone() }, "what stood there stands");
    folder_says(&mut ui, SetupIntent::Keep);
    assert_eq!((folder_page(&mut ui), &page(&ui, root).model), (None, &before));
    // A wrong one is refused, and the old one is there to go back to.
    let user = harbour.at("user");
    press(&mut ui, root, &folder);
    folder_says(&mut ui, at(&user));
    refused(&mut ui, &user);
    folder_says(&mut ui, SetupIntent::Keep);
    assert_eq!((folder_page(&mut ui), &page(&ui, root).model), (None, &before));
    assert_eq!((page(&ui, root).focus(), ended(&ui), harbour.runs.load(SeqCst)), (Some(&folder), &[][..], 0));
}

#[test]
fn a_new_good_folder_is_looked_at_with_its_mods_and_what_was_not_saved_stays() {
    let harbour = Harbour::new();
    fs::create_dir_all(harbour.at("other")).unwrap();
    fs::write(harbour.at("other/bell.dat"), "").unwrap();
    let (mut ui, root) = harbour.ready();
    let before = fs::read_to_string(harbour.profile()).unwrap();
    press(&mut ui, root, &StartAct::Mods);
    press(&mut ui, root, &StartAct::Switch("lamp".into()));
    press(&mut ui, root, &StartAct::Up("rope".into()));
    ui.tap(GamepadButton::East);
    press(&mut ui, root, &StartAct::Details);
    // Other than what the nets were mended for.
    *harbour.made.lock().unwrap() = Some("nets of the other harbour".into());
    press(&mut ui, root, &StartAct::Folder("harbour".into()));
    let (other, reads) = (harbour.at("other"), harbour.reads.load(SeqCst));
    folder_says(&mut ui, at(&other));
    until(&mut ui, root, |m| !m.busy && !m.mods.locked);
    assert_eq!((folder_page(&mut ui), harbour.reads.load(SeqCst)), (None, reads + 1), "its own mods are read");
    let model = page(&ui, root).model.clone();
    assert_eq!((&model.folders[0].path, states(&ui, root)), (&other, vec![PartState::ToCheck; 2]));
    assert!(model.play && model.mods.changed && model.mods.prepare);
    assert_eq!(mods(&ui, root), [("rope".into(), true), ("lamp".into(), false)]);
    assert_eq!(fs::read_to_string(harbour.profile()).unwrap(), before, "only Save writes");
    ui.tap(GamepadButton::East);
    press(&mut ui, root, &StartAct::Mods);
    press(&mut ui, root, &StartAct::Undo);
    assert_eq!(mods(&ui, root), [("lamp".into(), true), ("rope".into(), true)]);
}

#[test]
fn at_rest_the_page_is_not_written_and_nothing_runs() {
    let harbour = Harbour::new();
    let (mut ui, _) = harbour.ready();
    ui.frames(10);
    let before = ui.world().resource::<Written>().0;
    ui.frames(100);
    assert_eq!((ui.world().resource::<Written>().0, harbour.runs.load(SeqCst)), (before, 0));
}

#[test]
fn mods_are_switched_moved_undone_and_saved_with_the_rest_of_the_profile_and_checked_again() {
    let harbour = Harbour::new();
    let (mut ui, root) = harbour.ready();
    let before = fs::read_to_string(harbour.profile()).unwrap();
    press(&mut ui, root, &StartAct::Mods);
    press(&mut ui, root, &StartAct::Switch("lamp".into()));
    press(&mut ui, root, &StartAct::Up("rope".into()));
    assert_eq!(mods(&ui, root), [("rope".into(), true), ("lamp".into(), false)]);
    assert!(page(&ui, root).model.mods.changed && page(&ui, root).model.mods.prepare);
    press(&mut ui, root, &StartAct::Undo);
    assert_eq!(mods(&ui, root), [("lamp".into(), true), ("rope".into(), true)]);
    assert!(!page(&ui, root).model.mods.prepare);
    assert_eq!(fs::read_to_string(harbour.profile()).unwrap(), before, "only Save writes");
    press(&mut ui, root, &StartAct::Up("rope".into()));
    press(&mut ui, root, &StartAct::Save);
    until(&mut ui, root, |m| !m.busy && m.parts[0].state == PartState::ToCheck);
    let saved = Profile::load(harbour.profile()).unwrap();
    assert_eq!((saved.enabled.iter().map(ModId::as_str).collect::<Vec<_>>(), saved.limits.memory_mib), (vec!["core", "rope", "lamp"], Some(7)));
    let files: Vec<_> = fs::read_dir(harbour.at("user/profiles")).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(files, ["quay.toml"]);
    assert!(page(&ui, root).model.play && page(&ui, root).model.mods.prepare && !page(&ui, root).model.mods.changed);
    // What is to be prepared is prepared, then the game starts.
    press(&mut ui, root, &StartAct::SaveAndPlay);
    until(&mut ui, root, |m| !m.busy && m.run.is_none() && !m.mods.prepare);
    assert_eq!((ended(&ui), harbour.runs.load(SeqCst)), (&[StartEnd::Play][..], 1));
}

#[test]
fn a_mod_put_into_the_folder_comes_by_itself_and_one_is_copied_in() {
    let harbour = Harbour::new();
    let (mut ui, root) = harbour.ready();
    press(&mut ui, root, &StartAct::Mods);
    harbour.put("user/mods", "sail");
    until(&mut ui, root, |m| m.mods.rows.len() == 3);
    assert!(page(&ui, root).model.mods.rows[2].new && page(&ui, root).model.mods.changed);
    harbour.put("shop", "tar");
    press(&mut ui, root, &StartAct::AddMods);
    let (empty, shop) = (harbour.at("game"), harbour.at("shop"));
    folder_says(&mut ui, at(&empty));
    let start = Instant::now();
    while !matches!(folder_page(&mut ui).unwrap().page, SetupPage::Folder(p) if p.refused.is_some()) {
        assert!(start.elapsed() < Duration::from_secs(60));
        ui.frames(1);
    }
    folder_says(&mut ui, at(&shop));
    until(&mut ui, root, |m| m.mods.rows.len() == 4);
    assert_eq!((folder_page(&mut ui), page(&ui, root).view()), (None, StartView::Mods));
    // No window to open the folder with: the page says so.
    press(&mut ui, root, &StartAct::OpenFolder);
    assert!(page(&ui, root).model.trouble.as_ref().is_some_and(|t| t.contains(&harbour.at("user/mods").display().to_string())));
}

#[test]
fn a_mod_dropped_on_the_page_is_copied_in() {
    let harbour = Harbour::new();
    let (mut ui, root) = harbour.ready();
    let drop = |ui: &mut Ui, path: PathBuf| {
        let window = ui.world_mut().query_filtered::<Entity, With<bevy::window::PrimaryWindow>>().single(ui.world()).unwrap();
        ui.world_mut().write_message(FileDragAndDrop::DroppedFile { window, path_buf: path });
        ui.frames(1);
    };
    harbour.put("shop", "tar");
    drop(&mut ui, harbour.at("shop"));
    until(&mut ui, root, |m| m.mods.rows.len() == 3);
    assert_eq!(folder_page(&mut ui), None);
    // Refused: the folder page stays and says why.
    drop(&mut ui, harbour.at("game"));
    let start = Instant::now();
    while !folder_page(&mut ui).is_some_and(|m| matches!(m.page, SetupPage::Folder(p) if p.refused.is_some())) {
        assert!(start.elapsed() < Duration::from_secs(60));
        ui.frames(1);
    }
}

#[test]
fn a_profile_that_does_not_read_is_told_and_never_written() {
    let harbour = Harbour::new();
    harbour.write_profile("enabled = [oh no");
    let (mut ui, root) = harbour.open("game");
    until(&mut ui, root, |m| !m.busy && m.trouble.is_some());
    press(&mut ui, root, &StartAct::Mods);
    for act in [StartAct::Save, StartAct::SaveAndPlay, StartAct::Undo, StartAct::AddMods] {
        press(&mut ui, root, &act);
    }
    assert_eq!((fs::read_to_string(harbour.profile()).unwrap().as_str(), folder_page(&mut ui)), ("enabled = [oh no", None));
    // It broke while the page was open: Save is refused, what was changed stays.
    let harbour = Harbour::new();
    let (mut ui, root) = harbour.ready();
    press(&mut ui, root, &StartAct::Mods);
    press(&mut ui, root, &StartAct::Switch("lamp".into()));
    harbour.write_profile("enabled = [oh no");
    press(&mut ui, root, &StartAct::SaveAndPlay);
    let model = &page(&ui, root).model;
    assert!(model.trouble.is_some() && model.mods.changed && ended(&ui).is_empty());
    assert_eq!(fs::read_to_string(harbour.profile()).unwrap(), "enabled = [oh no");
}

#[test]
fn a_part_is_left_for_later_while_the_work_runs_and_taken_back_at_the_next_start() {
    let harbour = Harbour::new();
    harbour.slow.store(true, SeqCst);
    let (mut ui, root) = harbour.open("game");
    until(&mut ui, root, |m| !m.busy);
    enter(&mut ui);
    until(&mut ui, root, |m| m.run.is_some() && m.parts[0].state == PartState::Running);
    press(&mut ui, root, &StartAct::Details);
    let tar = PartId { step: "nets".into(), id: "tar".into() };
    press(&mut ui, root, &StartAct::Leave(tar.clone()));
    assert_eq!(states(&ui, root), [PartState::Running, PartState::Left]);
    harbour.slow.store(false, SeqCst);
    until(&mut ui, root, |m| m.play && m.run.is_none());
    drop(ui);
    let (mut ui, root) = harbour.open("game");
    until(&mut ui, root, |m| m.play && !m.busy);
    assert_eq!((states(&ui, root), page(&ui, root).focus()), (vec![PartState::Ready, PartState::Left], Some(&StartAct::Play)));
    press(&mut ui, root, &StartAct::Details);
    press(&mut ui, root, &StartAct::TakeBack(tar));
    press(&mut ui, root, &StartAct::Prepare);
    until(&mut ui, root, |m| m.play && m.run.is_none() && m.parts[1].state == PartState::Ready);
    assert_eq!(harbour.runs.load(SeqCst), 2);
}

#[test]
fn a_ready_part_is_prepared_again_on_its_row_and_no_row_asks_while_it_runs() {
    let harbour = Harbour::new();
    let (mut ui, root) = harbour.ready();
    let of = |id: &str| PartId { step: "nets".into(), id: id.into() };
    press(&mut ui, root, &StartAct::Details);
    harbour.slow.store(true, SeqCst);
    press(&mut ui, root, &StartAct::Again(of("tar")));
    until(&mut ui, root, |m| m.run.is_some() && m.parts[1].state == PartState::Running);
    let again = |ui: &Ui, id: &str| ui.world().get::<StartPageParts>(root).unwrap().entry(&StartAct::Again(of(id))).is_some();
    assert!(!again(&ui, "knots") && !again(&ui, "tar"));
    harbour.slow.store(false, SeqCst);
    until(&mut ui, root, |m| m.play && m.run.is_none());
    assert_eq!((states(&ui, root), harbour.runs.load(SeqCst)), (vec![PartState::Ready; 2], 1));
    assert!(again(&ui, "knots") && again(&ui, "tar"));
}

#[test]
fn an_archive_in_the_mods_folder_that_cannot_be_added_is_told() {
    let quay = Harbour::new();
    fs::write(quay.at("user/mods/Net.rar"), b"Rar!").unwrap();
    let (ui, root) = quay.ready();
    let trouble = page(&ui, root).model.trouble.clone().unwrap_or_default();
    assert!(trouble.contains("Net.rar"), "{trouble:?}");
}
