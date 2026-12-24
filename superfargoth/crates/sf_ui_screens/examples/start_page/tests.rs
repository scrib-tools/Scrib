//! The scene as `main` builds it, without a window or a graphics card, through all its states.

use std::time::Duration;

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::render::RenderPlugin;
use bevy::render::settings::{RenderCreation, WgpuSettings};
use bevy::time::TimeUpdateStrategy;
use bevy::window::ExitCondition;
use sf_scenekit_bevy::{KitPanel, press};
use sf_ui::setup_parts::PartState;
use sf_ui_screens::{PartId, StartIntent, StartPageModel, StartView};

use super::*;

/// The app after a few frames of a tenth of a second.
fn started() -> App {
    let mut app = App::new();
    let render = RenderPlugin { render_creation: RenderCreation::Automatic(Box::new(WgpuSettings { backends: None, ..default() })), ..default() };
    let window = WindowPlugin { primary_window: Some(Window::default()), exit_condition: ExitCondition::DontExit, ..default() };
    app.add_plugins(DefaultPlugins.set(render).set(window).disable::<bevy::winit::WinitPlugin>().disable::<bevy::log::LogPlugin>());
    scene(&mut app).unwrap();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(100)));
    app.finish();
    app.cleanup();
    frames(&mut app, 3);
    app
}

fn frames(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

fn page(app: &mut App) -> StartPage {
    let world = app.world_mut();
    let pages: Vec<StartPage> = world.query::<&StartPage>().iter(world).cloned().collect();
    let [page] = <[StartPage; 1]>::try_from(pages).unwrap();
    page
}

fn go(app: &mut App, name: &str) -> StartPage {
    let n = app.world().resource::<Shown>().names.iter().position(|s| s == name).unwrap_or_else(|| panic!("no state {name}"));
    press(app.world_mut(), "state", Some(KitValue::Index(n))).unwrap();
    frames(app, 3);
    page(app)
}

fn texts(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    world.query::<&Text>().iter(world).map(|t| t.0.clone()).collect()
}

fn ask(app: &mut App, intent: StartIntent) {
    let world = app.world_mut();
    let screen = world.query_filtered::<Entity, With<StartPage>>().single(world).unwrap();
    world.write_message(StartPageEvent { screen, intent });
    app.update();
}

fn states(model: &StartPageModel) -> Vec<PartState> {
    model.parts.iter().map(|p| p.state).collect()
}

#[test]
fn insert_opens_a_panel_with_the_six_states_and_each_shows_what_it_is_called_after() {
    use PartState::{Failed, Left, Missing, Ready};
    let mut app = started();
    let first = page(&mut app).model;
    assert!(!first.play && first.run.is_none() && states(&first).iter().all(|s| *s == Missing));

    let window = app.world_mut().query_filtered::<Entity, With<bevy::window::PrimaryWindow>>().single(app.world()).unwrap();
    let key = KeyboardInput { key_code: KeyCode::Insert, logical_key: Key::Insert, state: ButtonState::Pressed, text: None, repeat: false, window };
    app.world_mut().write_message(key);
    frames(&mut app, 3);
    assert!(app.world().resource::<KitPanel>().open);
    let names = app.world().resource::<Shown>().names.clone();
    assert_eq!(names, ["First time", "Preparing", "Part left for later", "Part failed", "Mod added", "Everything ready"]);
    let shown = texts(&mut app);
    assert!(names.iter().all(|name| shown.contains(name)), "{shown:?}");

    let running = go(&mut app, "Preparing").model;
    assert!(running.run.is_some() && states(&running).contains(&PartState::Running), "{running:?}");
    let left = go(&mut app, "Part left for later").model;
    assert!(left.play && states(&left).contains(&Left));
    let failed = go(&mut app, "Part failed").model;
    assert!(failed.parts.iter().any(|p| p.state == Failed && !p.failures.is_empty()));
    let added = go(&mut app, "Mod added");
    assert!(added.view() == StartView::Mods && added.model.mods.changed && added.model.mods.prepare && added.model.mods.rows.iter().any(|m| m.new));
    let ready = go(&mut app, "Everything ready").model;
    assert!(ready.play && states(&ready).iter().all(|s| *s == Ready) && !ready.mods.changed);
    assert!(texts(&mut app).contains(&"Ready".to_owned()));
}

#[test]
fn preparing_moves_and_ends_with_a_game_that_can_start() {
    let mut app = started();
    let fraction = |app: &mut App| page(app).model.run.map(|r| r.fraction);
    go(&mut app, "Preparing");
    let before = fraction(&mut app).unwrap();
    frames(&mut app, 20);
    let after = fraction(&mut app).unwrap();
    assert!(before > 0.0 && after > before, "{before} {after}");
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs(1)));
    // Bevy's clock takes at most a quarter of a second a frame.
    frames(&mut app, 1000);
    let model = page(&mut app).model;
    assert!(model.run.is_none() && model.play && states(&model).iter().all(|s| *s == PartState::Ready), "{model:?}");
}

#[test]
fn cancel_ends_a_moment_later_and_keeps_what_was_finished() {
    let mut app = started();
    let before = go(&mut app, "Preparing").model;
    let ready = |m: &StartPageModel| states(m).iter().filter(|s| **s == PartState::Ready).count();
    ask(&mut app, StartIntent::Cancel);
    assert!(page(&mut app).model.run.unwrap().stopping);
    frames(&mut app, 20);
    let model = page(&mut app).model;
    assert!(model.run.is_none() && ready(&model) == ready(&before) && !states(&model).contains(&PartState::Running));
}

#[test]
fn play_says_so_on_one_line_and_quit_ends_the_scene() {
    let mut app = started();
    go(&mut app, "Everything ready");
    ask(&mut app, StartIntent::Play);
    frames(&mut app, 2);
    assert!(texts(&mut app).contains(&"The game would start here.".to_owned()));
    ask(&mut app, StartIntent::Quit);
    assert_eq!(app.should_exit(), Some(AppExit::Success));
}

/// Every button that can be pressed, on each page of each state: the page changes, or a line says something.
#[test]
fn every_button_does_something() {
    let file = Scene::read().unwrap();
    let mut pressed = 0;
    for n in 0..file.states.len() {
        for view in [None, Some(StartAct::Details), Some(StartAct::Mods)] {
            let open = || {
                let harbour = Harbour::new(file.clone(), n);
                let mut page = StartPage::new(harbour.model());
                if let Some(view) = &view {
                    page.activate(view);
                }
                (harbour, page)
            };
            for act in open().1.lines().into_iter().flatten() {
                let (mut harbour, mut page) = open();
                let before = (page.view(), page.about().map(str::to_owned));
                let Some(intent) = page.activate(&act) else { continue };
                pressed += 1;
                assert_eq!((page.view(), page.about().map(str::to_owned)), before);
                let reply = harbour.answer(intent);
                assert!(reply != Reply::Seen || harbour.model() != page.model, "{act:?} in {:?} does nothing", file.states[n].name);
            }
        }
    }
    assert!(pressed > 60, "{pressed}");
}

#[test]
fn a_mod_that_needs_preparing_leaves_the_parts_to_check_until_they_are_prepared() {
    let mut harbour = Harbour::new(Scene::read().unwrap(), 4);
    let row = |h: &Harbour, id: &str| h.model().mods.rows.into_iter().find(|m| m.id == id).unwrap();
    assert_eq!(row(&harbour, "ropes").loses_to, ["Full rigging"]);
    harbour.answer(StartIntent::SwitchMod { id: "ropes".into(), on: false });
    assert_eq!(row(&harbour, "rigging").needs, ["Better ropes"]);
    harbour.answer(StartIntent::UndoMods);
    assert!(row(&harbour, "ropes").on && row(&harbour, "rigging").new);
    harbour.answer(StartIntent::SaveModsAndPlay);
    assert!(harbour.model().run.is_some() && !harbour.model().mods.changed);
    assert_eq!(harbour.tick(1000.0).as_deref(), Some("Prepared. The game would start here."));
    let model = harbour.model();
    assert!(model.play && !model.mods.prepare && states(&model).iter().all(|s| *s == PartState::Ready));
}

#[test]
fn a_ready_part_is_prepared_again_and_after_a_cancel_it_is_to_check() {
    let mut harbour = Harbour::new(Scene::read().unwrap(), 5);
    let ships = || StartIntent::PrepareAgain(PartId::of(&harbour_part(&Harbour::new(Scene::read().unwrap(), 5), "ships")));
    harbour.answer(ships());
    assert_eq!(harbour_part(&harbour, "ships").state, PartState::Running);
    assert!(harbour.model().parts.iter().filter(|p| p.id != "ships").all(|p| p.state == PartState::Ready));
    harbour.answer(StartIntent::Cancel);
    harbour.tick(60.0);
    assert_eq!(harbour_part(&harbour, "ships").state, PartState::ToCheck);
    harbour.answer(ships());
    harbour.tick(600.0);
    assert_eq!(harbour_part(&harbour, "ships").state, PartState::Ready);
}

#[test]
fn the_folders_row_is_in_details_and_another_folder_leaves_the_parts_to_check() {
    let mut app = started();
    let folder = StartAct::Folder("harbour".into());
    let offered = |app: &mut App, state: &str| {
        let mut page = go(app, state);
        page.activate(&StartAct::Details);
        (page.model.folders[0].lacks.is_empty(), page.lines().concat().contains(&folder))
    };
    assert_eq!(offered(&mut app, "Everything ready"), (true, true));
    assert_eq!(offered(&mut app, "Part failed"), (false, true));
    assert_eq!(offered(&mut app, "Preparing"), (true, false));
    let mut harbour = Harbour::new(Scene::read().unwrap(), 5);
    let (first, change) = (harbour.model(), || StartIntent::ChangeFolder("harbour".into()));
    harbour.answer(change());
    let second = harbour.model();
    assert!(second.folders != first.folders && second.play && states(&second).iter().all(|s| *s == PartState::ToCheck));
    harbour.answer(change());
    assert_eq!(harbour.model(), first);
}

fn harbour_part(harbour: &Harbour, id: &str) -> sf_ui::setup_parts::PartNow {
    harbour.model().parts.into_iter().find(|p| p.id == id).unwrap()
}
