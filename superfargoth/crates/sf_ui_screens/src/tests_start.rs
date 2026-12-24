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
    PartNow { step: "nets".into(), id: id.into(), label, can_wait: matches!(id, "lamps" | "tar"), without: format!("the {id}"), state, ..PartNow::default() }
}

fn of(id: &str) -> PartId {
    PartId { step: "nets".into(), id: id.into() }
}

fn harbour(play: bool, parts: Vec<PartNow>) -> StartPageModel {
    StartPageModel { title: "Harbour".into(), version: "0.4.2".into(), play, parts, ..StartPageModel::default() }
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
    let row = ui.world().get::<StartPageParts>(root).unwrap().row(&of(id)).unwrap_or_else(|| panic!("no row {id}"));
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
    assert_eq!(said(&mut ui, root), "Harbour\n0.4.2\nReady\nPlay\nDetails\nQuit");
    enter(&mut ui);
    assert_eq!(asked(&mut ui), [StartIntent::Play]);
}

#[test]
fn prepare_stands_in_the_place_of_play_until_the_game_can_start() {
    let (mut ui, root) = open(harbour(false, vec![part("knots", PartState::Missing), part("lamps", PartState::Missing)]));
    assert_eq!(said(&mut ui, root), "Harbour\n0.4.2\nHas to be prepared once before the first game\nPrepare\nDetails\nQuit");
    enter(&mut ui);
    assert_eq!(asked(&mut ui), [StartIntent::Prepare]);

    change(&mut ui, root, |m| {
        m.run = Some(StartRun { fraction: 55.0 / 128.0, minutes: Some(3), ..StartRun::default() });
        m.parts = vec![PartNow { seconds: Some(75.0), ..part("knots", PartState::Running) }, part("lamps", PartState::Waiting)];
    });
    focused(&ui, root, &StartAct::Cancel);
    assert_eq!(said(&mut ui, root), "Harbour\n0.4.2\nAbout 3 minutes left\n42 %\nKnots\nRunning\n1:15\nCancel\nDetails\nQuit", "only what runs is listed");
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
    assert_eq!(said(&mut ui, root), "Harbour\n0.4.2\nNot prepared yet: Lamps\nPlay\nPrepare\nDetails\nQuit");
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
    assert_eq!(row(&mut ui, root, "floats"), ["Floats", "To check", "5 MB", "0:09", "Prepare again"]);
    assert_eq!(row(&mut ui, root, "lamps"), ["Lamps", "Left for later", "Missing in the game: the lamps", "Take back"]);
    let tar = ["Tar", "Failed", "1:01", "the rope broke", "the knife is lost", "no light", "2 more", "Missing in the game: the tar", "Try again", "Leave for later"];
    assert_eq!(row(&mut ui, root, "tar"), tar);
    assert_eq!(row(&mut ui, root, "buoys"), ["Buoys", "Not prepared"]);

    change(&mut ui, root, |m| {
        m.run = Some(StartRun::default());
        m.parts[3] = part("tar", PartState::Running);
        m.parts[4].state = PartState::Waiting;
    });
    assert_eq!(row(&mut ui, root, "tar"), ["Tar", "Running"], "no buttons while work runs");
    assert_eq!(row(&mut ui, root, "buoys"), ["Buoys", "Waiting"]);
    assert_eq!(page(&ui, root).lines(), [[StartAct::Back, StartAct::Cancel]]);
}

#[test]
fn a_part_is_left_for_later_and_taken_back_on_its_row() {
    let (mut ui, root) = open(harbour(true, vec![part("knots", PartState::Ready), part("lamps", PartState::Missing)]));
    for code in [KeyCode::ArrowDown, KeyCode::ArrowDown] {
        press(&mut ui, code);
    }
    focused(&ui, root, &StartAct::Details);
    enter(&mut ui);
    focused(&ui, root, &StartAct::Back);
    for code in [KeyCode::ArrowDown, KeyCode::ArrowDown] {
        press(&mut ui, code);
    }
    focused(&ui, root, &StartAct::Leave(of("lamps")));
    enter(&mut ui);
    change(&mut ui, root, |m| m.parts[1].state = PartState::Left);
    focused(&ui, root, &StartAct::TakeBack(of("lamps")));
    enter(&mut ui);
    press(&mut ui, KeyCode::ArrowUp);
    enter(&mut ui);
    let lamps = || of("lamps");
    assert_eq!(asked(&mut ui), [StartIntent::LeaveForLater(lamps()), StartIntent::TakeBack(lamps()), StartIntent::PrepareAgain(of("knots"))]);
    ui.tap(GamepadButton::East);
    assert_eq!(page(&ui, root).view(), StartView::Home);
    focused(&ui, root, &StartAct::Details);
    assert!(said(&mut ui, root).contains("Left for later: Lamps"));
    ui.tap(GamepadButton::East);
    assert!(ui.world().resource::<ScreenStackRes>().0.is_open("start"), "Back does not close it");
}

#[test]
fn keys_and_pad_reach_every_button() {
    let parts = || vec![part("knots", PartState::Ready), part("tar", PartState::Failed), part("lamps", PartState::Left)];
    for pad in [false, true] {
        for details in [false, true] {
            let (mut ui, root) = open(harbour(true, parts()));
            if details {
                click(&mut ui, root, &StartAct::Details);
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
    assert_eq!(said(&mut ui, root), "Harbour\n0.4.2\nThe list of parts could not be read.\nPrepare\nDetails\nQuit");
}
