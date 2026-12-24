//! The first start's app without a window or a renderer: the shipped records, words and theme, over made-up folders and a made-up bake.

use std::time::{Duration, Instant};

use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use sf_ui_css::{UiCssReport, UiCssState};
use sf_ui_screens::demo::clip::shown_texts;
use sf_mods::Profile;
use sf_ui::setup_parts::PartState;
use sf_ui_screens::{SetupPage, StartAct, StartIntent, StartPageEvent, StartPageModel};

use super::*;
use crate::first_start::tests::{Machine, words};

fn app(run: SetupRun) -> (App, SetupEnded) {
    app_of(|app| add(app, run, UiLocalizer(words())))
}

fn app_of(add: impl FnOnce(&mut App) -> SetupEnded) -> (App, SetupEnded) {
    let mut app = App::new();
    add_source(&mut app).unwrap();
    app.add_plugins((MinimalPlugins, TransformPlugin, AssetPlugin::default(), ImagePlugin::default(), bevy::image::TextureAtlasPlugin))
        .add_plugins((WindowPlugin { primary_window: None, exit_condition: bevy::window::ExitCondition::DontExit, ..default() }, bevy::text::TextPlugin))
        .add_plugins((bevy::input::InputPlugin, PickingPlugin, InteractionPlugin, bevy::ui::UiPlugin))
        .init_resource::<ManualTextureViews>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)));
    let ended = add(&mut app);
    let screen = UVec2::new(1920, 1080);
    let target_info = Some(RenderTargetInfo { physical_size: screen, scale_factor: 1.0 });
    let viewport = Some(Viewport { physical_size: screen, ..default() });
    app.world_mut().spawn((Camera2d, Camera { computed: ComputedCameraValues { target_info, ..default() }, viewport, ..default() }));
    app.world_mut().spawn((Window { resolution: screen.into(), ..default() }, bevy::window::PrimaryWindow));
    app.finish();
    (app, ended)
}

fn until(app: &mut App, met: impl Fn(&SetupPage) -> bool) {
    let start = Instant::now();
    loop {
        app.update();
        let mut screens = app.world_mut().query::<&SetupScreen>();
        let page = &screens.single(app.world()).unwrap().model.page;
        if met(page) {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(120), "still {page:?}");
        std::thread::sleep(Duration::from_millis(1));
    }
    (0..5).for_each(|_| app.update());
}

/// Every text on the screen; none is the id of a line no file has.
fn said(app: &mut App) -> String {
    let texts = shown_texts(app.world_mut());
    let text = |e: Entity| app.world().get::<Text>(e).map(|t| t.0.clone());
    let all = texts.into_iter().filter_map(text).collect::<Vec<_>>().join("\n");
    assert!(!all.contains("setup-") && !all.contains("start-") && !all.contains('{'), "{all}");
    all
}

fn press(app: &mut App, key_code: KeyCode, logical_key: Key) {
    let window = app.world_mut().query_filtered::<Entity, With<Window>>().single(app.world()).unwrap();
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(KeyboardInput { key_code, logical_key: logical_key.clone(), state, text: None, repeat: false, window });
        (0..3).for_each(|_| app.update());
    }
}

#[test]
fn a_first_start_shows_its_words_and_one_press_prepares_and_ends_in_the_game() {
    let machine = Machine::new();
    let (mut app, ended) = app(machine.start("game"));
    until(&mut app, |page| matches!(page, SetupPage::Ready { .. }));
    let text = said(&mut app);
    for word in ["Before the first game", "Prepare", "Quit", "Another folder", &machine.at("game").display().to_string()] {
        assert!(text.contains(word), "no `{word}` in:\n{text}");
    }
    assert_eq!(ended.get(), None);
    press(&mut app, KeyCode::Enter, Key::Enter);
    let start = Instant::now();
    while ended.get().is_none() {
        assert!(start.elapsed() < Duration::from_secs(120));
        app.update();
    }
    assert_eq!(app.should_exit(), Some(AppExit::Success), "in the same frame");
    assert_eq!(ended.get(), Some(SetupEnd::Start(Some(machine.at("game")))));
}

#[test]
fn a_copy_without_its_archives_reads_why_it_may_lack_something_and_one_press_goes_on() {
    let machine = Machine::new();
    let (mut app, ended) = app(machine.start("half"));
    until(&mut app, |page| matches!(page, SetupPage::Ready { .. }));
    let text = said(&mut app);
    for word in ["This copy seems incomplete. Not in it: Data Files/Morrowind.bsa. You can go on", "Prepare", "Another folder"] {
        assert!(text.contains(word), "no `{word}` in:\n{text}");
    }
    press(&mut app, KeyCode::Enter, Key::Enter);
    let start = Instant::now();
    while ended.get().is_none() {
        assert!(start.elapsed() < Duration::from_secs(120));
        app.update();
    }
    assert_eq!(ended.get(), Some(SetupEnd::Start(Some(machine.at("half")))));
}

#[test]
fn a_start_without_a_copy_says_where_it_looked_in_the_games_look() {
    let machine = Machine::new();
    let (mut app, ended) = app(machine.start("nowhere"));
    until(&mut app, |page| matches!(page, SetupPage::Folder(page) if !page.reading));
    let text = said(&mut app);
    for word in ["Morrowind", "It was not found", &format!("Steam: {}", machine.at("nowhere").display()), "Take this folder"] {
        assert!(text.contains(word), "no `{word}` in:\n{text}");
    }
    // The game's own look, not the framework's.
    let css = app.world().resource::<UiCssState>().composed().map(|sheet| sheet.css.clone()).unwrap_or_default();
    assert!(css.contains("--mw-normal") || css.contains("morrowind"), "{css}");
    let issues = &app.world().resource::<UiCssReport>().issues;
    assert!(issues.is_empty(), "{issues:?}");
    let tunables = app.world().resource::<Tunables>();
    assert_eq!(tunables.id("ui.theme.active").map(|id| tunables.get(id).to_string()), Some("morrowind".into()));
    assert_eq!(ended.get(), None);
}

/// The user folder of a start page test, with the mods "lamp" and "rope" in it.
struct Player(tempfile::TempDir);

impl Player {
    fn new() -> Self {
        let player = Self(tempfile::tempdir().unwrap());
        player.put("lamp");
        player.put("rope");
        player
    }

    fn put(&self, name: &str) {
        let root = self.0.path().join("mods").join(name);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("mod.toml"), format!("id = \"{name}\"\nname = \"The {name}\"\nversion = \"1.0.0\"\n")).unwrap();
    }

    fn profile(&self, name: &str) -> PathBuf {
        Profile::path_in(&self.0.path().join("profiles"), name)
    }

    /// The page of a start with the profile `profile` of this player; the game lies in `place`.
    fn page(&self, machine: &Machine, place: &str, again: bool, profile: &str, own: &str) -> (App, SetupEnded) {
        self.page_of(machine.plan(&[(mw_install::Origin::Steam, place)], again).0, profile, own)
    }

    fn page_of(&self, plan: SetupPlan, profile: &str, own: &str) -> (App, SetupEnded) {
        let selection = Selection { user_data: Some(self.0.path().to_path_buf()), profile: profile.into() };
        let own = vec![OverrideSet { origin: "own".into(), overrides: sf_tunables_bevy::overrides::parse_file(own).unwrap() }];
        let (mut app, ended) = app_of(|app| page_over(app, plan, selection, UiLocalizer(words()), "0.4.2", &own));
        app.update();
        (app, ended)
    }
}

fn model(app: &mut App) -> StartPageModel {
    app.world_mut().query::<&StartPage>().single(app.world()).unwrap().model.clone()
}

#[track_caller]
fn page_until(app: &mut App, met: impl Fn(&StartPageModel) -> bool) {
    let start = Instant::now();
    while !met(&model(app)) {
        assert!(start.elapsed() < Duration::from_secs(120), "still {:?}", model(app));
        app.update();
        std::thread::sleep(Duration::from_millis(1));
    }
    (0..5).for_each(|_| app.update());
}

fn intend(app: &mut App, intent: StartIntent) {
    let screen = app.world_mut().query_filtered::<Entity, With<StartPage>>().single(app.world()).unwrap();
    app.world_mut().write_message(StartPageEvent { screen, intent });
    (0..3).for_each(|_| app.update());
}

fn rows(model: &StartPageModel) -> Vec<(&str, bool)> {
    model.mods.rows.iter().map(|r| (r.id.as_str(), r.on)).collect()
}

#[test]
fn the_start_page_is_there_before_the_content_is_read_and_goes_through_prepare_to_play() {
    let (machine, player) = (Machine::new(), Player::new());
    let (plan, prepared) = machine.plan(&[(mw_install::Origin::Steam, "game")], false);
    // No look at the game's files begins while this is held.
    let held = prepared.found();
    let (mut app, ended) = player.page_of(plan, "default", "");
    {
        (0..5).for_each(|_| app.update());
        assert!(model(&mut app).busy);
        let text = said(&mut app);
        for word in ["Bevyrrowind", "0.4.2", "Checking what is there", "Quit"] {
            assert!(text.contains(word), "no `{word}` in:\n{text}");
        }
    }
    drop(held);
    page_until(&mut app, |m| !m.busy && !m.mods.locked);
    let first = model(&mut app);
    assert!(!first.play && first.parts.iter().all(|p| p.state == PartState::Missing), "{first:?}");
    assert_eq!(first.parts.len(), crate::first_start::tests::shipped_parts().len());
    let text = said(&mut app);
    // The two mods lie in the folder and no profile names them yet.
    assert!(text.contains("Prepare") && text.contains("Changes to the mods are not saved"), "{text}");
    press(&mut app, KeyCode::Enter, Key::Enter);
    page_until(&mut app, |m| m.play && m.run.is_none() && !m.busy);
    assert_eq!(ended.get(), None, "the player starts it");
    said(&mut app);
    press(&mut app, KeyCode::Enter, Key::Enter);
    assert_eq!(ended.get(), Some(SetupEnd::Start(Some(machine.at("game")))));

    // The next day there is nothing to do, and the page is asked for again: Play is the first press.
    for again in [false, true] {
        let (mut app, ended) = player.page(&machine, "game", again, "default", "");
        page_until(&mut app, |m| !m.busy);
        assert_eq!(app.world_mut().query::<&StartPage>().single(app.world()).unwrap().focus(), Some(&StartAct::Play), "{again}");
        said(&mut app);
        let screen = app.world_mut().query_filtered::<Entity, With<StartPage>>().single(app.world()).unwrap();
        app.world_mut().write_message(StartPageEvent { screen, intent: StartIntent::Quit });
        while ended.get().is_none() {
            assert!(app.should_exit().is_none());
            app.update();
        }
        assert_eq!((ended.get(), app.should_exit()), (Some(SetupEnd::Quit), Some(AppExit::Success)), "in the same frame");
    }
}

#[test]
fn a_start_page_without_the_game_asks_for_its_folder_over_the_page() {
    let (machine, player) = (Machine::new(), Player::new());
    let (mut app, ended) = player.page(&machine, "nowhere", false, "default", "");
    let start = Instant::now();
    while app.world_mut().query::<&SetupScreen>().iter(app.world()).next().is_none() {
        assert!(start.elapsed() < Duration::from_secs(120));
        app.update();
    }
    page_until(&mut app, |m| m.trouble.is_some());
    assert!(model(&mut app).trouble.unwrap().contains("the folder of Morrowind is not known yet"));
    let screen = app.world_mut().query_filtered::<Entity, With<SetupScreen>>().single(app.world()).unwrap();
    app.world_mut().write_message(sf_ui_screens::SetupScreenEvent { screen, intent: sf_ui_screens::SetupIntent::Take(machine.at("game")) });
    page_until(&mut app, |m| !m.busy && !m.mods.locked && m.trouble.is_none());
    assert_eq!(rows(&model(&mut app)), [("lamp", true), ("rope", true)]);
    assert_eq!(ended.get(), None);
}

/// A profile beside it, and the default one, are other starts'. The game's own mods are no rows, and stay where they are.
#[test]
fn the_start_page_saves_the_mods_into_this_starts_profile_alone() {
    let (machine, player) = (Machine::new(), Player::new());
    std::fs::create_dir_all(player.0.path().join("profiles")).unwrap();
    let own = "enabled = [\"mw\", \"morrowind.esm\", \"lamp\", \"morrowind-data\", \"morrowind-weather\", \"rope\"]\nknown = [\"lamp\", \"rope\"]\n";
    for name in ["default", "day", "night"] {
        std::fs::write(player.profile(name), own).unwrap();
    }
    let (mut app, _) = player.page(&machine, "game", false, "night", "");
    page_until(&mut app, |m| !m.busy && !m.mods.locked);
    assert_eq!(rows(&model(&mut app)), [("lamp", true), ("rope", true)]);
    intend(&mut app, StartIntent::MoveMod { id: "lamp".into(), down: true });
    intend(&mut app, StartIntent::SwitchMod { id: "rope".into(), on: false });
    for fixed in ["mw", "morrowind.esm", "morrowind-data", "morrowind-weather"] {
        intend(&mut app, StartIntent::SwitchMod { id: fixed.into(), on: false });
        intend(&mut app, StartIntent::MoveMod { id: fixed.into(), down: true });
    }
    assert_eq!(std::fs::read_to_string(player.profile("night")).unwrap(), own, "only Save writes");
    intend(&mut app, StartIntent::SaveMods);
    page_until(&mut app, |m| !m.busy && !m.mods.changed);
    let saved = Profile::load(player.profile("night")).unwrap();
    let ids: Vec<_> = saved.enabled.iter().map(sf_mods::ModId::as_str).collect();
    assert_eq!(ids, ["mw", "morrowind.esm", "morrowind-data", "morrowind-weather", "lamp"]);
    for name in ["default", "day"] {
        assert_eq!(std::fs::read_to_string(player.profile(name)).unwrap(), own, "{name}");
    }
    assert_eq!(std::fs::read_dir(player.0.path().join("profiles")).unwrap().count(), 3);
}

/// The player's `tunables.toml` reaches the page.
#[test]
fn the_start_page_reads_the_mods_folder_again_after_the_players_settle_time() {
    let (machine, player) = (Machine::new(), Player::new());
    let has = |app: &mut App, name: &str| model(app).mods.rows.iter().any(|r| r.id == name);
    let (mut app, _) = player.page(&machine, "game", false, "default", "ui.setup.mods_settle_s = 0.05\n");
    page_until(&mut app, |m| !m.busy && !m.mods.locked);
    player.put("sail");
    page_until(&mut app, |m| m.mods.rows.iter().any(|r| r.id == "sail"));
    let (mut app, _) = player.page(&machine, "game", false, "default", "ui.setup.mods_settle_s = 30.0\n");
    page_until(&mut app, |m| !m.busy && !m.mods.locked);
    player.put("oar");
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(2) {
        app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(has(&mut app, "sail") && !has(&mut app, "oar"));
}
