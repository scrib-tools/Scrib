//! The first start's app without a window or a renderer: the shipped records, words and theme, over made-up folders and a made-up bake.

use std::time::{Duration, Instant};

use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use sf_ui_css::{UiCssReport, UiCssState};
use sf_ui_screens::demo::clip::shown_texts;
use sf_ui_screens::SetupPage;

use super::*;
use crate::first_start::tests::{Machine, words};

fn app(run: SetupRun) -> (App, SetupEnded) {
    let mut app = App::new();
    add_source(&mut app).unwrap();
    app.add_plugins((MinimalPlugins, TransformPlugin, AssetPlugin::default(), ImagePlugin::default(), bevy::image::TextureAtlasPlugin))
        .add_plugins((WindowPlugin { primary_window: None, exit_condition: bevy::window::ExitCondition::DontExit, ..default() }, bevy::text::TextPlugin))
        .add_plugins((bevy::input::InputPlugin, PickingPlugin, InteractionPlugin, bevy::ui::UiPlugin))
        .init_resource::<ManualTextureViews>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)));
    let ended = add(&mut app, run, UiLocalizer(words()));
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
    assert!(!all.contains("setup-") && !all.contains('{'), "{all}");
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
