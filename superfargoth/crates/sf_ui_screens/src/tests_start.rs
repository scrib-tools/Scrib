//! The start page (`start_page.rs`) with a made-up game, "Harbour", through the real router: what each state shows, and that keys, pad
//! and mouse reach every button.

use bevy::input::keyboard::Key;
use sf_ui::progress::WorkFailure;
use sf_ui::setup_parts::{PartNow, PartState, Stock};

use super::tests_chargen::{key, typing_ui_with};
use super::*;

#[derive(Resource, Default)]
struct Asked(Vec<StartIntent>);

fn part(id: &str, state: PartState) -> PartNow {
    let label = id[..1].to_uppercase() + &id[1..];
    PartNow { step: "nets".into(), id: id.into(), label, can_wait: matches!(id, "lamps" | "tar"), can_leave: matches!(id, "lamps" | "tar") && !matches!(state, PartState::Ready | PartState::Running | PartState::Left), without: format!("the {id}"), state, ..PartNow::default() }
}

fn of(id: &str) -> PartId {
    PartId { step: "nets".into(), id: id.into() }
}

fn harbour(play: bool, parts: Vec<PartNow>) -> StartPageModel {
    StartPageModel { title: "Harbour".into(), version: "0.4.2".into(), play, parts, part_by_part: true, ..StartPageModel::default() }
}

fn quay(path: &str, lacks: &[&str]) -> SetupFolder {
    SetupFolder { step: "quay".into(), label: "The quay".into(), path: path.into(), lacks: lacks.iter().map(ToString::to_string).collect() }
}

/// `n` mods that are on, "Net 0" first.
fn mods(n: usize) -> StartMods {
    let row = |i| StartMod { id: format!("net{i}"), name: format!("Net {i}"), version: "1.0".into(), files: 7, on: true, ..StartMod::default() };
    StartMods { rows: (0..n).map(row).collect(), ..StartMods::default() }
}

fn open(model: StartPageModel) -> (Ui, Entity) {
    let mut ui = typing_ui_with(|app| {
        app.insert_resource(UiRegistryRes(demo::sizes::registry()));
        if !app.is_plugin_added::<bevy::ui_widgets::ButtonPlugin>() {
            app.add_plugins(bevy::ui_widgets::ButtonPlugin);
        }
        app.init_resource::<Asked>();
        app.add_systems(Last, |mut events: MessageReader<StartPageEvent>, mut asked: ResMut<Asked>| asked.0.extend(events.read().map(|e| e.intent.clone())));
    });
    let root = ui.open("start", StartPage::new(model));
    ui.frames(3);
    (ui, root)
}

fn page(ui: &Ui, root: Entity) -> &StartPage {
    ui.world().get::<StartPage>(root).unwrap()
}

fn change(ui: &mut Ui, root: Entity, change: impl FnOnce(&mut StartPageModel)) {
    change(&mut ui.world_mut().get_mut::<StartPage>(root).unwrap().model);
    ui.frames(3);
}

#[track_caller]
fn focused(ui: &Ui, root: Entity, act: &StartAct) {
    assert_eq!(page(ui, root).focus(), Some(act));
    let entity = ui.world().get::<StartPageParts>(root).unwrap().entry(act);
    assert!(entity.is_some() && ui.focus() == entity, "{act:?} has no button with the focus");
}

fn asked(ui: &mut Ui) -> Vec<StartIntent> {
    std::mem::take(&mut ui.world_mut().resource_mut::<Asked>().0)
}

fn enter(ui: &mut Ui) {
    key(ui, KeyCode::Enter, Key::Enter);
}

fn press(ui: &mut Ui, code: KeyCode) {
    let name = match code {
        KeyCode::ArrowUp => Key::ArrowUp,
        KeyCode::ArrowDown => Key::ArrowDown,
        KeyCode::ArrowLeft => Key::ArrowLeft,
        _ => Key::ArrowRight,
    };
    key(ui, code, name);
}

fn click(ui: &mut Ui, root: Entity, act: &StartAct) {
    let entity = ui.world().get::<StartPageParts>(root).unwrap().entry(act).unwrap();
    let (pointer, hit) = pointer_hit(ui);
    let button = PointerButton::Primary;
    ui.world_mut().trigger(PointerPress { entity, pointer: pointer.clone(), hit: hit.clone(), button, count: 1 });
    ui.frames(1);
    ui.world_mut().trigger(PointerClick { entity, pointer: pointer.clone(), hit: hit.clone(), button, duration: Duration::ZERO, count: 1 });
    ui.world_mut().trigger(PointerRelease { entity, pointer, hit, button });
    ui.frames(3);
}

/// The shown texts under `under`, top to bottom, a line each.
fn said(ui: &mut Ui, under: Entity) -> String {
    let shown = demo::clip::shown_texts(ui.world_mut());
    let (mut open, mut texts) = (vec![under], Vec::new());
    while let Some(entity) = open.pop() {
        let node = ui.world().entity(entity);
        open.extend(node.get::<Children>().into_iter().flatten().rev());
        texts.extend(node.get::<Text>().filter(|_| shown.contains(&entity)).map(|t| t.0.clone()));
    }
    texts.join("\n")
}

/// The row of `id`, its texts in their order.
fn row(ui: &mut Ui, root: Entity, id: &str) -> Vec<String> {
    let parts = ui.world().get::<StartPageParts>(root).unwrap();
    let rows = [StartRow::Part(of(id)), StartRow::Mod(id.into()), StartRow::Folder(id.into())];
    let row = rows.iter().find_map(|row| parts.row(row)).unwrap_or_else(|| panic!("no row {id}"));
    said(ui, row).lines().map(str::to_owned).collect()
}

/// Every button of the page, walked to from the first with `down` and `right`, and back with `up`.
fn walk_all(ui: &mut Ui, root: Entity, mut step: impl FnMut(&mut Ui, usize)) {
    let lines = page(ui, root).lines();
    for _ in 0..lines.len() {
        step(ui, 0);
    }
    for (n, line) in lines.iter().enumerate() {
        for act in line {
            focused(ui, root, act);
            step(ui, 1);
        }
        for _ in line {
            step(ui, 2);
        }
        focused(ui, root, &line[0]);
        if n + 1 < lines.len() {
            step(ui, 3);
        }
    }
}

const KEYS: [KeyCode; 4] = [KeyCode::ArrowUp, KeyCode::ArrowRight, KeyCode::ArrowLeft, KeyCode::ArrowDown];
const PAD: [GamepadButton; 4] = [GamepadButton::DPadUp, GamepadButton::DPadRight, GamepadButton::DPadLeft, GamepadButton::DPadDown];

#[test]
fn enter_plays_when_everything_is_ready() {
    let (mut ui, root) = open(harbour(true, vec![part("knots", PartState::Ready)]));
    focused(&ui, root, &StartAct::Play);
    assert_eq!(said(&mut ui, root), "Harbour\n0.4.2\nReady\nPlay\nMods\nDetails\nQuit");
    enter(&mut ui);
    assert_eq!(asked(&mut ui), [StartIntent::Play]);
}

#[test]
fn prepare_stands_in_the_place_of_play_until_the_game_can_start() {
    let (mut ui, root) = open(harbour(false, vec![part("knots", PartState::Missing), part("lamps", PartState::Missing)]));
    assert_eq!(said(&mut ui, root), "Harbour\n0.4.2\nNeeds to be prepared once\nPrepare\nMods\nDetails\nQuit");
    enter(&mut ui);
    assert_eq!(asked(&mut ui), [StartIntent::Prepare]);

    change(&mut ui, root, |m| {
        m.run = Some(StartRun { fraction: 55.0 / 128.0, minutes: Some(3), ..StartRun::default() });
        m.parts = vec![PartNow { seconds: Some(75.0), ..part("knots", PartState::Running) }, part("lamps", PartState::Waiting)];
    });
    focused(&ui, root, &StartAct::Cancel);
    assert_eq!(said(&mut ui, root), "Harbour\n0.4.2\nAbout 3 minutes left\n42 %\nKnots\nRunning\n1:15\nCancel\nMods\nDetails\nQuit", "only what runs is listed");
    let fill = ui.world().get::<StartPageParts>(root).unwrap().fill();
    assert_eq!(ui.world().get::<Node>(fill).unwrap().width, Val::Percent(42.968_75));
    enter(&mut ui);
    assert_eq!(asked(&mut ui), [StartIntent::Cancel]);
    change(&mut ui, root, |m| m.run.as_mut().unwrap().stopping = true);
    enter(&mut ui);
    assert_eq!(asked(&mut ui), [], "one is enough");
    assert!(said(&mut ui, root).contains("Stopping..."));

    // It ended after all: the usual button is Play now, and has the focus.
    change(&mut ui, root, |m| {
        (m.run, m.play) = (None, true);
        m.parts = vec![part("knots", PartState::Ready), part("lamps", PartState::Missing)];
    });
    focused(&ui, root, &StartAct::Play);
    assert_eq!(said(&mut ui, root), "Harbour\n0.4.2\nNot prepared yet: Lamps\nPlay\nPrepare\nMods\nDetails\nQuit");
}

#[test]
fn each_state_of_a_part_has_its_row() {
    let failures = ["the rope broke", "the rope broke", "the knife is lost", "no light", "no tar", "no hands"].map(|line| WorkFailure { step: "nets".into(), line: line.into() });
    let parts = vec![
        PartNow { seconds: Some(3725.0), stock: Some(Stock { count: 4, bytes: 3 << 30 }), ..part("knots", PartState::Ready) },
        PartNow { seconds: Some(9.0), stock: Some(Stock { count: 4, bytes: 5 << 20 }), ..part("floats", PartState::ToCheck) },
        part("lamps", PartState::Left),
        PartNow { seconds: Some(61.0), failures: failures.to_vec(), ..part("tar", PartState::Failed) },
        part("buoys", PartState::Missing),
    ];
    let (mut ui, root) = open(harbour(true, parts));
    assert!(said(&mut ui, root).contains("Failed: Tar"));
    click(&mut ui, root, &StartAct::Details);
    assert_eq!(page(&ui, root).view(), StartView::Details);
    focused(&ui, root, &StartAct::Again(of("tar")));
    assert_eq!(row(&mut ui, root, "knots"), ["Knots", "Ready", "3.0 GB", "1:02:05", "Prepare again"]);
    assert_eq!(row(&mut ui, root, "floats"), ["Floats", "Not checked", "5 MB", "0:09", "Prepare again"]);
    assert_eq!(row(&mut ui, root, "lamps"), ["Lamps", "Skipped", "Missing in the game: the lamps", "Don't skip"]);
    let tar = ["Tar", "Failed", "1:01", "the rope broke", "the knife is lost", "no light", "2 more", "Missing in the game: the tar", "Try again", "Skip for now"];
    assert_eq!(row(&mut ui, root, "tar"), tar);
    assert_eq!(row(&mut ui, root, "buoys"), ["Buoys", "Not prepared"]);

    change(&mut ui, root, |m| {
        m.run = Some(StartRun::default());
        m.parts[3] = part("tar", PartState::Running);
        m.parts[4].state = PartState::Waiting;
    });
    assert_eq!(row(&mut ui, root, "tar"), ["Tar", "Running"], "no buttons while work runs");
    assert_eq!(row(&mut ui, root, "buoys"), ["Buoys", "Waiting"]);
    assert_eq!(page(&ui, root).lines(), [vec![StartAct::Cancel], vec![StartAct::TakeBack(of("lamps"))]], "what is left can be taken back while the rest runs");
}

#[test]
fn a_part_is_left_for_later_and_taken_back_on_its_row() {
    let (mut ui, root) = open(harbour(true, vec![part("knots", PartState::Ready), part("lamps", PartState::Missing)]));
    for code in [KeyCode::ArrowDown; 3] {
        press(&mut ui, code);
    }
    focused(&ui, root, &StartAct::Details);
    enter(&mut ui);
    focused(&ui, root, &StartAct::Prepare);
    for code in [KeyCode::ArrowDown, KeyCode::ArrowDown] {
        press(&mut ui, code);
    }
    focused(&ui, root, &StartAct::Leave(of("lamps")));
    enter(&mut ui);
    change(&mut ui, root, |m| (m.parts[1].state, m.parts[1].can_leave) = (PartState::Left, false));
    focused(&ui, root, &StartAct::TakeBack(of("lamps")));
    enter(&mut ui);
    press(&mut ui, KeyCode::ArrowUp);
    enter(&mut ui);
    let lamps = || of("lamps");
    assert_eq!(asked(&mut ui), [StartIntent::LeaveForLater(lamps()), StartIntent::TakeBack(lamps()), StartIntent::PrepareAgain(of("knots"))]);
    ui.tap(GamepadButton::East);
    assert_eq!(page(&ui, root).view(), StartView::Home);
    focused(&ui, root, &StartAct::Details);
    assert!(said(&mut ui, root).contains("Skipped for now: Lamps"));
    ui.tap(GamepadButton::East);
    assert!(ui.world().resource::<ScreenStackRes>().0.is_open("start"), "Back does not close it");
}

#[test]
fn a_folder_has_its_row_over_the_parts_and_another_one_is_asked_for_there() {
    let folder = StartAct::Folder("quay".into());
    let (mut ui, root) = open(StartPageModel { folders: vec![quay("/games/quay", &[])], ..harbour(true, vec![part("knots", PartState::Ready)]) });
    assert!(!said(&mut ui, root).contains("The quay"), "not at home");
    click(&mut ui, root, &StartAct::Details);
    assert_eq!(page(&ui, root).lines(), [vec![folder.clone()], vec![StartAct::Again(of("knots"))]]);
    assert_eq!(row(&mut ui, root, "quay"), ["The quay", "Another folder", "/games/quay"]);
    focused(&ui, root, &folder);
    enter(&mut ui);
    assert_eq!(asked(&mut ui), [StartIntent::ChangeFolder("quay".into())]);
    change(&mut ui, root, |m| m.folders[0].lacks = vec!["the lamp".into(), "rope.dat".into()]);
    assert_eq!(row(&mut ui, root, "quay"), ["The quay", "Another folder", "/games/quay", "Not in this folder: the lamp, rope.dat"]);

    // While the host looks it does not answer, and keeps the focus.
    change(&mut ui, root, |m| m.busy = true);
    enter(&mut ui);
    click(&mut ui, root, &folder);
    assert_eq!(asked(&mut ui), []);
    focused(&ui, root, &folder);
    change(&mut ui, root, |m| (m.busy, m.run) = (false, Some(StartRun::default())));
    assert_eq!(row(&mut ui, root, "quay")[..2], ["The quay", "/games/quay"], "no button while work runs");

    // However long the path is, the button stays in the row.
    change(&mut ui, root, |m| (m.run, m.folders[0].path) = (None, format!("/{}/{}", "deep/".repeat(80), "x".repeat(400)).into()));
    let parts = ui.world().get::<StartPageParts>(root).unwrap();
    let (button, row) = (parts.entry(&folder).unwrap(), parts.row(&StartRow::Folder("quay".into())).unwrap());
    let sides = |e: Entity| {
        let (x, width) = (ui.world().get::<UiGlobalTransform>(e).unwrap().translation.x, ui.world().get::<ComputedNode>(e).unwrap().size().x);
        (x - width / 2.0, x + width / 2.0)
    };
    let ((left, right), (from, to), screen) = (sides(button), sides(row), sides(root));
    assert!(left < right && from <= left && right <= to && screen.0 <= from && to <= screen.1, "{left} {right} in {from} {to} in {screen:?}");
}

#[test]
fn keys_and_pad_reach_every_button() {
    let parts = || vec![part("knots", PartState::Ready), part("tar", PartState::Failed), part("lamps", PartState::Left)];
    for pad in [false, true] {
        for view in [None, Some(StartAct::Details), Some(StartAct::Mods)] {
            let (mut ui, root) = open(StartPageModel { mods: mods(3), folders: vec![quay("/quay", &[])], ..harbour(true, parts()) });
            if let Some(view) = view {
                click(&mut ui, root, &view);
            }
            walk_all(&mut ui, root, |ui, n| if pad { ui.tap(PAD[n]) } else { press(ui, KEYS[n]) });
        }
    }
}

#[test]
fn while_the_host_looks_only_the_ways_out_answer() {
    let (mut ui, root) = open(StartPageModel { busy: true, ..harbour(true, vec![part("knots", PartState::ToCheck)]) });
    assert!(said(&mut ui, root).contains("Checking what is there"));
    enter(&mut ui);
    click(&mut ui, root, &StartAct::Prepare);
    assert_eq!(asked(&mut ui), []);
    click(&mut ui, root, &StartAct::Quit);
    assert_eq!(asked(&mut ui), [StartIntent::Quit]);
}

#[test]
fn trouble_beside_the_parts_is_the_status() {
    let (mut ui, root) = open(StartPageModel { trouble: Some("The list of parts could not be read.".into()), ..harbour(false, Vec::new()) });
    assert_eq!(said(&mut ui, root), "Harbour\n0.4.2\nThe list of parts could not be read.\nPrepare\nMods\nDetails\nQuit");
}

#[test]
fn a_mod_shows_its_marks_and_what_is_wrong_with_it() {
    let mut mods = mods(3);
    mods.rows[0] = StartMod { new: true, absent: vec!["Pitch.dat".into()], needs: vec!["Rope".into(), "Tar".into()], refuses: vec!["Old net".into()], errors: vec!["net.toml cannot be read".into()], ..mods.rows[0].clone() };
    mods.rows[1] = StartMod { missing: true, on: false, needs: vec!["Rope".into()], ..mods.rows[1].clone() };
    mods.rows[2] = StartMod { about: "A finer net.".into(), loses_to: vec!["Net 1".into()], unused: vec!["Not used: songs (2 files)".into()], ..mods.rows[2].clone() };
    let (mut ui, root) = open(StartPageModel { mods, ..harbour(true, Vec::new()) });
    click(&mut ui, root, &StartAct::Mods);
    focused(&ui, root, &StartAct::AddMods);
    let wrong = ["Net 0", "New", "On", "Up", "Down", "Details", "Missing: Pitch.dat. Add the mod it belongs to.", "Needs: Rope, Tar", "Conflicts with: Old net", "net.toml cannot be read"];
    assert_eq!(row(&mut ui, root, "net0"), wrong);
    assert_eq!(row(&mut ui, root, "net1"), ["Net 1", "Not in the folder", "Off", "Up", "Down", "Details"], "off, so what it lacks harms nothing");
    let about = StartAct::About("net2".into());
    click(&mut ui, root, &about);
    let details = ["Net 2", "On", "Up", "Down", "Details", "Not used: songs (2 files)", "Version 1.0", "A finer net.", "Files: 7", "Some files replaced by: Net 1"];
    assert_eq!(row(&mut ui, root, "net2"), details);
    enter(&mut ui);
    assert_eq!(row(&mut ui, root, "net2").len(), 6, "closed again");
    let all = said(&mut ui, root);
    assert!(all.starts_with("Mods\nIf two mods have the same file, the one lower in the list wins.\nAdd mods\nOpen mods folder\nNet 0"), "{all}");
    assert!(all.ends_with("Reload\nUndo changes\nSave\nSave and play"), "{all}");
    assert_eq!(asked(&mut ui), [], "the page changed nothing and asked for nothing");
}

#[test]
fn the_focus_goes_with_a_moved_mod_and_the_list_scrolls_to_it() {
    let (mut ui, root) = open(StartPageModel { mods: mods(60), ..harbour(true, Vec::new()) });
    click(&mut ui, root, &StartAct::Mods);
    let down = StartAct::Down("net0".into());
    click(&mut ui, root, &down);
    let mut at = 0;
    for _ in 0..58 {
        assert_eq!(asked(&mut ui), [StartIntent::MoveMod { id: "net0".into(), down: true }]);
        change(&mut ui, root, |m| m.mods.rows.swap(at, at + 1));
        at += 1;
        focused(&ui, root, &down);
        enter(&mut ui);
    }
    let button = ui.world().get::<StartPageParts>(root).unwrap().entry(&down).unwrap();
    let place = |e: Entity| (ui.world().get::<UiGlobalTransform>(e).unwrap().translation.y, ui.world().get::<ComputedNode>(e).unwrap().size().y);
    let mut around = std::iter::successors(Some(button), |e| ui.world().get::<ChildOf>(*e).map(ChildOf::parent));
    let body = around.find(|e| ui.world().get::<bevy::ui_widgets::ScrollArea>(*e).is_some()).unwrap();
    let ((y, height), (middle, all)) = (place(button), place(body));
    assert!(height > 0.0 && (y - middle).abs() + height / 2.0 <= all / 2.0 + 1.0, "{y} is out of sight: {middle}, {all}");

    asked(&mut ui);
    change(&mut ui, root, |m| m.mods.rows.swap(at, at + 1));
    enter(&mut ui);
    assert_eq!(asked(&mut ui), [], "the last one goes no further");
    focused(&ui, root, &down);
    press(&mut ui, KeyCode::ArrowLeft);
    enter(&mut ui);
    assert_eq!(asked(&mut ui), [StartIntent::MoveMod { id: "net0".into(), down: false }]);
}

#[test]
fn the_mods_are_switched_saved_and_undone_by_the_host() {
    let (mut ui, root) = open(StartPageModel { mods: mods(2), ..harbour(true, Vec::new()) });
    click(&mut ui, root, &StartAct::Mods);
    for act in [StartAct::Save, StartAct::Undo] {
        click(&mut ui, root, &act);
    }
    assert_eq!(asked(&mut ui), [], "nothing to save");
    let switch = StartAct::Switch("net1".into());
    click(&mut ui, root, &switch);
    assert_eq!(asked(&mut ui), [StartIntent::SwitchMod { id: "net1".into(), on: false }]);
    change(&mut ui, root, |m| {
        m.mods.rows[1].on = false;
        (m.mods.changed, m.mods.prepare) = (true, true);
    });
    focused(&ui, root, &switch);
    assert!(said(&mut ui, root).contains("The game has to be prepared for these mods"));
    for act in [switch, StartAct::Undo, StartAct::Save, StartAct::SaveAndPlay, StartAct::Reload, StartAct::AddMods, StartAct::OpenFolder] {
        click(&mut ui, root, &act);
    }
    let on = StartIntent::SwitchMod { id: "net1".into(), on: true };
    let rest = [StartIntent::UndoMods, StartIntent::SaveMods, StartIntent::SaveModsAndPlay, StartIntent::ReloadMods, StartIntent::AddMods, StartIntent::OpenModsFolder];
    assert_eq!(asked(&mut ui), [vec![on], rest.into()].concat());
    ui.tap(GamepadButton::East);
    focused(&ui, root, &StartAct::Mods);
    assert!(said(&mut ui, root).contains("Unsaved changes"));

    // The work under way was begun with the mods as they are.
    click(&mut ui, root, &StartAct::Mods);
    change(&mut ui, root, |m| m.run = Some(StartRun::default()));
    click(&mut ui, root, &StartAct::Switch("net0".into()));
    click(&mut ui, root, &StartAct::Save);
    assert_eq!(asked(&mut ui), []);
}

/// All is ready and nothing can be done one by one: the rows are only read.
#[test]
fn a_page_without_a_button_scrolls_and_back_leaves_it() {
    let parts = (0..60).map(|n| part(&format!("knot{n}"), PartState::Ready)).collect();
    let (mut ui, root) = open(StartPageModel { part_by_part: false, ..harbour(true, parts) });
    click(&mut ui, root, &StartAct::Details);
    assert!(page(&ui, root).lines().is_empty() && page(&ui, root).focus().is_none());
    assert_eq!(ui.focus(), None);
    let first = ui.world().get::<StartPageParts>(root).unwrap().row(&StartRow::Part(of("knot0"))).unwrap();
    let rows = ui.world().get::<ChildOf>(first).unwrap().parent();
    let body = ui.world().get::<ChildOf>(rows).unwrap().parent();
    let at = |ui: &Ui| ui.world().get::<ScrollPosition>(body).unwrap().y;
    press(&mut ui, KeyCode::ArrowDown);
    ui.frames(2);
    let down = at(&ui);
    press(&mut ui, KeyCode::ArrowUp);
    ui.frames(2);
    assert!(down > 0.0 && at(&ui) < down, "{down} {}", at(&ui));
    enter(&mut ui);
    assert_eq!(asked(&mut ui), []);
    ui.tap(GamepadButton::East);
    focused(&ui, root, &StartAct::Details);
}

#[test]
fn a_mod_that_goes_leaves_the_focus_beside_it() {
    let (mut ui, root) = open(StartPageModel { mods: mods(3), ..harbour(true, Vec::new()) });
    click(&mut ui, root, &StartAct::Mods);
    click(&mut ui, root, &StartAct::About("net1".into()));
    change(&mut ui, root, |m| _ = m.mods.rows.remove(1));
    focused(&ui, root, &StartAct::About("net2".into()));
    change(&mut ui, root, |m| m.mods.rows.clear());
    assert!(said(&mut ui, root).contains("The mods folder is empty"));
    assert!(ui.focus().is_some());
}

#[test]
fn a_download_is_one_row_that_opens() {
    let mut mods = mods(3);
    let mut parts = std::mem::take(&mut mods.rows);
    let alone = parts.pop().unwrap();
    parts[1].on = false;
    mods.rows = vec![StartMod { id: "0/Nets".into(), name: "Nets".into(), on: true, parts, ..StartMod::default() }, alone];
    let (mut ui, root) = open(StartPageModel { mods, ..harbour(true, Vec::new()) });
    click(&mut ui, root, &StartAct::Mods);
    assert_eq!(row(&mut ui, root, "0/Nets"), ["Nets", "On", "Up", "Down", "Show parts", "Parts on: 1 of 2"]);
    assert!(!said(&mut ui, root).contains("Net 0"));
    click(&mut ui, root, &StartAct::Parts("0/Nets".into()));
    assert_eq!(row(&mut ui, root, "0/Nets")[4], "Hide parts");
    assert_eq!(row(&mut ui, root, "net1"), ["Net 1", "Off", "Up", "Down", "Details"]);
    for act in [StartAct::Up("net0".into()), StartAct::Down("net1".into())] {
        click(&mut ui, root, &act);
    }
    assert_eq!(asked(&mut ui), [], "a part stays in its download");
    for act in [StartAct::Switch("net1".into()), StartAct::Down("0/Nets".into())] {
        click(&mut ui, root, &act);
    }
    assert_eq!(asked(&mut ui), [StartIntent::SwitchMod { id: "net1".into(), on: true }, StartIntent::MoveMod { id: "0/Nets".into(), down: true }]);
    click(&mut ui, root, &StartAct::Parts("0/Nets".into()));
    assert!(!said(&mut ui, root).contains("Net 1"));
}

#[test]
fn a_mod_that_may_do_little_is_switched_on_by_a_second_press() {
    let mut mods = mods(2);
    mods.rows[0] = StartMod { on: false, asks: true, unused: vec!["Not used: songs (2 files)".into()], ..mods.rows[0].clone() };
    let (mut ui, root) = open(StartPageModel { mods, ..harbour(true, Vec::new()) });
    click(&mut ui, root, &StartAct::Mods);
    assert_eq!(row(&mut ui, root, "net0"), ["Net 0", "Off", "Up", "Down", "Details", "Not used: songs (2 files)"]);
    let switch = StartAct::Switch("net0".into());
    click(&mut ui, root, &switch);
    assert_eq!(asked(&mut ui), []);
    assert_eq!(row(&mut ui, root, "net0"), ["Net 0", "Switch on anyway", "Up", "Down", "Details", "Not used: songs (2 files)", "Much of this mod may not work."]);
    // Anything else takes the question back.
    click(&mut ui, root, &StartAct::About("net1".into()));
    assert_eq!(row(&mut ui, root, "net0")[1], "Off");
    click(&mut ui, root, &switch);
    click(&mut ui, root, &switch);
    assert_eq!(asked(&mut ui), [StartIntent::SwitchMod { id: "net0".into(), on: true }]);
}
