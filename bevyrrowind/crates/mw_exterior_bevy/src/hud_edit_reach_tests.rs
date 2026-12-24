//! The HUD's edit mode as a player reaches it: Esc or Start, Options, Arrange the HUD, a part moved and kept, over the shipped records, and a
//! new game reading it.

use bevy::ecs::system::SystemState;
use bevy::prelude::*;
use sf_mods::Profile;
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_ui::HudLayoutDef;
use sf_ui_bevy::{HudBoxes, HudLayout, UiProfile};
use sf_ui_screens::{HudEditNodes, HudEditScreen, HudEditStop, HudMarks, HudScreen, PauseChoice};

use mw_player_bevy::hud::HUD_EDIT_SCREEN;
use mw_player_bevy::{Focus, PlayerMode};

use crate::pause_menu::{HUD_LAYOUT, OPTIONS, PAUSE};
use crate::pause_menu::tests::{activate_row, activate_row_by, app_with, frames, open, paused, pick_entry, roots, tap};

const MARKS: &str = "hud.marks";

/// The game's menus over its HUD, with the player's files in `dir`.
fn game(dir: &std::path::Path) -> App {
    let mut app = app_with(|app| {
        app.init_resource::<Focus>();
        app.add_plugins((sf_tunables_bevy::TunablesPlugin, mw_rpg_bevy::player_options::PlayerOptionsPlugin));
        mw_player_bevy::hud::add(app);
        let body = app.world_mut().spawn_empty().id();
        app.world_mut().resource_mut::<PlayerMode>().body = Some(body);
        let mut db = RecordDb::new();
        sf_ui::register_hud_kinds(&mut db).unwrap();
        let base = db.add_source("base", &[]);
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../superfargoth/base/framework/records/hud_parts.ron");
        let outcome = apply_record_file(&mut db, base, &std::fs::read_to_string(file).unwrap(), RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        app.world_mut().get_resource_or_init::<HudLayout>().set_records(&db);
    });
    app.cleanup();
    app.insert_resource(UiProfile { profile: Profile::new("anna", []), dir: Some(dir.to_owned()), dirty: false, last_error: None });
    app.insert_resource(HudMarks([("level".to_owned(), "Ready".to_owned())].into()));
    frames(&mut app, 4);
    app
}

fn screen(app: &mut App) -> &HudEditScreen {
    app.world_mut().query::<&HudEditScreen>().single(app.world()).expect("the edit mode")
}

fn player(app: &App) -> HudLayoutDef {
    app.world().resource::<HudLayout>().player().clone()
}

fn corner(app: &mut App) -> Vec2 {
    SystemState::<HudBoxes>::new(app.world_mut()).get(app.world()).unwrap().drawn(MARKS).expect("the marks show").min
}

fn hud_in_view(app: &mut App) -> bool {
    app.world_mut().query_filtered::<&Visibility, With<HudScreen>>().single(app.world()).expect("one HUD") != Visibility::Hidden
}

/// What the menu's lines and the panel's say.
fn texts(app: &mut App) -> Vec<String> {
    app.world_mut().query::<&Text>().iter(app.world()).map(|t| t.0.clone()).collect()
}

/// From the menu to Keep with `press` for each action; the file it wrote is what a new game shows.
fn moved_and_kept(press: impl Fn(&mut App, &str)) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = game(dir.path());
    assert!(hud_in_view(&mut app));
    let before = corner(&mut app);
    press(&mut app, "menu");
    assert!(open(&app, PAUSE) && !hud_in_view(&mut app));
    let choices = app.world_mut().query::<&sf_ui_screens::PauseMenuScreen>().single(app.world()).unwrap().model.choices();
    for _ in 0..choices.iter().position(|c| *c == PauseChoice::Options).expect("the menu lists it") {
        press(&mut app, "down");
    }
    press(&mut app, "confirm");
    activate_row_by(&mut app, HUD_LAYOUT, &press);
    assert!(open(&app, HUD_EDIT_SCREEN) && open(&app, OPTIONS), "on top of the options");
    assert!(hud_in_view(&mut app) && paused(&app));
    assert_eq!(app.world_mut().query::<&HudEditNodes>().iter(app.world()).count(), 1);

    for _ in 0..12 {
        if screen(&mut app).picked() == MARKS {
            break;
        }
        press(&mut app, "next part");
    }
    assert_eq!(screen(&mut app).picked(), MARKS);
    let said = texts(&mut app);
    assert!(!said.iter().map(|t| t.to_lowercase()).any(|t| t.contains("hud edit") || t.contains("hud part")), "every word is in the file: {said:?}");
    press(&mut app, "confirm");
    assert!(screen(&mut app).holds());
    for _ in 0..4 {
        press(&mut app, "down");
    }
    press(&mut app, "confirm");
    for _ in 0..12 {
        if screen(&mut app).focus() == HudEditStop::Keep {
            break;
        }
        press(&mut app, "down");
    }
    assert_eq!(screen(&mut app).focus(), HudEditStop::Keep);
    press(&mut app, "confirm");
    assert!(!open(&app, HUD_EDIT_SCREEN) && open(&app, OPTIONS), "back in the options");
    assert_eq!(roots(&mut app, HUD_EDIT_SCREEN), 0);
    press(&mut app, "back");
    press(&mut app, "back");
    assert!(!open(&app, PAUSE) && !paused(&app) && hud_in_view(&mut app));
    let (kept, moved) = (player(&app), corner(&mut app) - before);
    assert!((moved - Vec2::new(0.0, 4.0)).abs().max_element() <= 1.0, "{moved}");

    let mut again = game(dir.path());
    assert_eq!(player(&again), kept);
    let there = corner(&mut again) - before;
    assert!((there - moved).abs().max_element() <= 1.0, "{there} {moved}");
}

#[test]
fn the_hud_layout_entry_moves_a_part_by_keys_and_a_new_game_has_it() {
    moved_and_kept(|app, action| {
        tap(
            app,
            match action {
                "menu" | "back" => KeyCode::Escape,
                "confirm" => KeyCode::Enter,
                "next part" | "next page" => KeyCode::KeyE,
                _ => KeyCode::ArrowDown,
            },
        );
    });
}

#[test]
fn the_hud_layout_entry_moves_a_part_by_pad_and_a_new_game_has_it() {
    moved_and_kept(|app, action| {
        let button = match action {
            "menu" => GamepadButton::Start,
            "back" => GamepadButton::East,
            "confirm" => GamepadButton::South,
            "next part" | "next page" => GamepadButton::RightTrigger,
            _ => GamepadButton::DPadDown,
        };
        let pad = app.world_mut().query_filtered::<Entity, With<Gamepad>>().iter(app.world()).next();
        let pad = pad.unwrap_or_else(|| app.world_mut().spawn(Gamepad::default()).id());
        for (value, wait) in [(1.0, 1), (0.0, 3)] {
            let mut gamepad = app.world_mut().get_mut::<Gamepad>(pad).unwrap();
            if value > 0.0 {
                gamepad.digital_mut().press(button);
            } else {
                gamepad.digital_mut().release(button);
            }
            gamepad.analog_mut().set(button, value);
            frames(app, wait);
        }
    });
}

/// Left without Keep the menu is back and nothing changed; the entry opens it again.
#[test]
fn the_hud_layout_entry_opens_again_after_back() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = game(dir.path());
    let start = player(&app);
    tap(&mut app, KeyCode::Escape);
    pick_entry(&mut app, PauseChoice::Options);
    activate_row(&mut app, HUD_LAYOUT);
    assert!(open(&app, HUD_EDIT_SCREEN));
    tap(&mut app, KeyCode::Escape);
    assert!(!open(&app, HUD_EDIT_SCREEN) && open(&app, OPTIONS));
    // The entry has the focus still.
    tap(&mut app, KeyCode::Enter);
    assert!(open(&app, HUD_EDIT_SCREEN));
    assert_eq!((roots(&mut app, HUD_EDIT_SCREEN), player(&app)), (1, start));
}
