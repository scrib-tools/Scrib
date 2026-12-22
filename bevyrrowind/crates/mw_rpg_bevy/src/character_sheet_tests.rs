//! The window's rows over the shipped sections file and a real player sheet.

use std::sync::Arc;

use bevy::prelude::{KeyCode, With};
use bevy_math::CompassOctant;
use mw_game_core::player::PlayerCharacter;
use sf_stats_bevy::Stats;
use sf_stats_bevy::sf_stats::page::{SheetSection, register_kinds};
use sf_ui_bevy::{ScreenStackRes, UiKeymap};
use sf_ui_screens::{LoadingModel, LoadingScreen, SheetPart, SheetScreen, SheetScreenModel};

use crate::level_up_tests::{app, fill_tally};
use crate::stats::MwStats;

/// The shipped sections file, and nothing else.
fn sections() -> sf_records::RecordDb {
    let mut db = sf_records::RecordDb::new();
    register_kinds(&mut db).unwrap();
    let source = db.add_source("made up", &[]);
    let file = mw_base::GAME.text("records/character_sheet.ron");
    let outcome = sf_records::apply_record_file(&mut db, source, &file, sf_records::RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    db
}

fn shown(app: &mut bevy_app::App) -> SheetScreenModel {
    let db = sections();
    assert_eq!(db.iter::<SheetSection>().count(), 5);
    let stats = app.world().resource::<MwStats>().clone();
    let sheet = app.world_mut().query::<(&PlayerCharacter, &Stats)>().single(app.world()).unwrap().1.clone();
    super::model(&db, None, &stats, None, &sheet.view(&stats.table.table))
}

#[test]
fn the_window_lists_every_attribute_and_skill_once_and_follows_the_sheet() {
    let mut app = app();
    let before = shown(&mut app);
    let rows = |title: &str| before.columns.iter().flatten().filter(|s| s.title == title).map(|s| s.rows.len()).sum::<usize>();
    assert_eq!(rows("character-attributes"), 8);
    assert_eq!(rows("chargen-major") + rows("chargen-minor") + rows("character-misc"), 27);
    let level = |m: &SheetScreenModel| m.columns[0][0].rows[0].progress;
    assert_eq!(level(&before), Some(0.0));
    fill_tally(&mut app);
    assert_eq!(level(&shown(&mut app)), Some(1.0), "a full tally fills the level's line");
}

#[test]
fn focus_moves_over_rows_and_columns_and_stops_at_the_edges() {
    let mut app = app();
    let mut screen = SheetScreen::new(shown(&mut app));
    screen.navigate(CompassOctant::North);
    screen.navigate(CompassOctant::West);
    assert_eq!(screen.focus(), SheetPart { column: 0, row: 0 });
    for _ in 0..99 {
        screen.navigate(CompassOctant::South);
    }
    assert_eq!(screen.focus().row, 12, "five of the condition, eight attributes");
    screen.navigate(CompassOctant::East);
    assert_eq!(screen.focus().column, 1);
    assert!(screen.focused().is_some());
}

/// The window's host with the real input, UI and controls, on the made-up player.
fn playing() -> bevy_app::App {
    use bevy::prelude::*;
    let mut app = crate::level_up_tests::unstarted();
    app.add_plugins((TransformPlugin, AssetPlugin::default(), ImagePlugin::default(), bevy::image::TextureAtlasPlugin, bevy::text::TextPlugin, bevy::ui::UiPlugin))
        .add_plugins((bevy::input::InputPlugin, PickingPlugin, InteractionPlugin, bevy_enhanced_input::prelude::EnhancedInputPlugin))
        .add_plugins((sf_ui_bevy::SfUiPlugin, sf_ui_bevy::UiTextPlugin, sf_ui_screens::SfScreensPlugin))
        .insert_resource(sf_ui_bevy::UiRegistryRes(sf_ui::UiRegistry::build(&sf_records::RecordDb::new()).0));
    app.world_mut().resource_mut::<MwStats>().db = Arc::new(sections());
    super::add(&mut app);
    mw_controls_bevy::add(&mut app);
    app.finish();
    (0..3).for_each(|_| app.update());
    app
}

/// The keys down for a frame, then up, as the window sends them.
fn press(app: &mut bevy_app::App, keys: &[KeyCode]) {
    use bevy::input::{ButtonState, keyboard::{Key, KeyboardInput}};
    for state in [ButtonState::Pressed, ButtonState::Released] {
        for key in keys {
            app.world_mut().write_message(KeyboardInput { key_code: *key, logical_key: Key::Escape, state, text: None, repeat: false, window: bevy::prelude::Entity::PLACEHOLDER });
        }
        (0..2).for_each(|_| app.update());
    }
}

/// The key the tests bind the window to (it has none of its own).
const BOUND: KeyCode = KeyCode::KeyP;

/// Binds [`BOUND`] as the key bindings screen does.
fn bind(app: &mut bevy_app::App) {
    let id = mw_controls_bevy::Control::Character.id();
    app.world_mut().resource_mut::<UiKeymap>().0.set(&id, sf_ui::Device::Kbm, &["key:KeyP"]).unwrap();
    (0..2).for_each(|_| app.update());
}

fn open(app: &bevy_app::App) -> bool {
    app.world().resource::<ScreenStackRes>().0.is_open(super::CHARACTER)
}

#[test]
fn a_key_the_player_binds_opens_and_closes_the_window_and_an_open_one_follows_the_sheet() {
    let mut app = playing();
    press(&mut app, &[KeyCode::KeyU]);
    assert!(!open(&app), "no default key");
    bind(&mut app);
    press(&mut app, &[BOUND]);
    assert!(open(&app));
    let level = |app: &mut bevy_app::App| app.world_mut().query::<&SheetScreen>().single(app.world()).unwrap().model.columns[0][0].rows[0].progress;
    assert_eq!(level(&mut app), Some(0.0));
    fill_tally(&mut app);
    assert_eq!(level(&mut app), Some(1.0), "while it is open");
    press(&mut app, &[BOUND]);
    assert!(!open(&app));
}

#[test]
fn nothing_opens_over_a_menu_a_loading_screen_or_without_a_character() {
    let mut app = playing();
    bind(&mut app);
    let registry = app.world().resource::<sf_ui_bevy::UiRegistryRes>().0.clone();
    app.world_mut().resource_mut::<ScreenStackRes>().0.push(&registry, mw_controls_bevy::KEYBINDS_SCREEN).unwrap();
    press(&mut app, &[BOUND]);
    assert!(!open(&app), "a menu is open, as the main menu and the creation screen are");
    app.world_mut().resource_mut::<ScreenStackRes>().0.close(mw_controls_bevy::KEYBINDS_SCREEN);
    let loading = app.world_mut().spawn(LoadingScreen::new(LoadingModel { image: None, progress: None, hint: String::new() })).id();
    press(&mut app, &[BOUND]);
    assert!(!open(&app), "the world is still loading");
    app.world_mut().despawn(loading);
    press(&mut app, &[BOUND]);
    assert!(open(&app), "the same press opens it in a free moment");
    press(&mut app, &[BOUND]);
    assert!(!open(&app));
    let player = app.world_mut().query_filtered::<bevy::prelude::Entity, With<PlayerCharacter>>().single(app.world()).unwrap();
    app.world_mut().despawn(player);
    press(&mut app, &[BOUND]);
    assert!(!open(&app), "no character");
}

#[test]
fn the_key_is_rebindable_and_named() {
    let id = mw_controls_bevy::Control::Character.id();
    let app = playing();
    assert!(app.world().resource::<UiKeymap>().0.def(&id).is_some(), "the key bindings screen lists it");
    assert_eq!(mw_controls_bevy::strings().0.format("keybind-gameplay-character", None), "Character");
}
