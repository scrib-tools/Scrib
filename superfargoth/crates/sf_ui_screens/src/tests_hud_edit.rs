//! The HUD's edit mode (`hud_edit.rs`) by keys and by pad, over the nodes the screens really spawn.
#![allow(clippy::cast_precision_loss)] // screen sizes

use bevy::prelude::*;
use sf_mods::Profile;
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_ui::hud_layout::{Anchor9, HudShown};
use sf_ui::{HudLayoutDef, UiRegistry};
use sf_ui_bevy::{HudLayout, ScreenStackRes, UiProfile, UiRegistryRes, UiScreenRoot};

use crate::tests_hud_layout::{PARTS, SCREENS, app as hud_app, drawn, frames, set_records};
use crate::*;

const EDIT: &str = "hud_edit";
const FIXED: &str = r#"define(kind: "ui.hud_part", id: "hud.lantern", value: (shows: Text("Lantern"), move: false, resize: false)),"#;

fn open(app: &mut App) {
    let mut db = RecordDb::new();
    sf_ui::register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    let row = r#"[define(kind: "ui.screen", id: "hud_edit", value: (layer: Menu, pause: WhileOpen, implementation: Template("hud_edit")))]"#;
    assert!(apply_record_file(&mut db, source, row, RecordFormat::Ron).unwrap().errors.is_empty());
    let registry = UiRegistry::build(&db).0;
    app.world_mut().spawn((UiScreenRoot(EDIT.into()), HudEditScreen::default()));
    app.world_mut().resource_mut::<ScreenStackRes>().0.push(&registry, EDIT).unwrap();
    app.insert_resource(UiRegistryRes(registry));
    frames(app, 3);
}

fn editing(size: UVec2) -> App {
    let mut app = hud_app(size, 1.0, &PARTS);
    open(&mut app);
    app
}

fn tap(app: &mut App, key: KeyCode) {
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
    app.update();
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(key);
    frames(app, 3);
}

fn press(app: &mut App, pad: Entity, button: GamepadButton) {
    app.world_mut().get_mut::<Gamepad>(pad).unwrap().digital_mut().press(button);
    app.world_mut().get_mut::<Gamepad>(pad).unwrap().analog_mut().set(button, 1.0);
    app.update();
    app.world_mut().get_mut::<Gamepad>(pad).unwrap().digital_mut().release(button);
    app.world_mut().get_mut::<Gamepad>(pad).unwrap().analog_mut().set(button, 0.0);
    frames(app, 3);
}

fn screen(app: &mut App) -> &HudEditScreen {
    app.world_mut().query::<&HudEditScreen>().single(app.world()).unwrap()
}

fn pick(app: &mut App, id: &str) {
    for _ in 0..20 {
        if screen(app).picked() == id {
            return;
        }
        tap(app, KeyCode::KeyE);
    }
    panic!("no {id} to pick");
}

/// Down or up to `stop`.
fn walk(app: &mut App, stop: HudEditStop) {
    for _ in 0..12 {
        tap(app, KeyCode::ArrowUp);
    }
    for _ in 0..12 {
        if screen(app).focus() == stop {
            return;
        }
        tap(app, KeyCode::ArrowDown);
    }
    panic!("no way to {stop:?}");
}

fn player(app: &App) -> HudLayoutDef {
    app.world().resource::<HudLayout>().player().clone()
}

fn is_open(app: &App) -> bool {
    app.world().resource::<ScreenStackRes>().0.is_open(EDIT)
}

#[test]
fn a_part_is_moved_by_keys_kept_and_read_by_a_new_app() {
    let dir = tempfile::tempdir().unwrap();
    let profile = || UiProfile { profile: Profile::new("anna", []), dir: Some(dir.path().to_owned()), dirty: false, last_error: None };
    let mut app = hud_app(SCREENS[1], 1.0, &PARTS);
    app.insert_resource(profile());
    open(&mut app);
    pick(&mut app, "hud.compass");
    let before = drawn(&mut app, "hud.compass");
    tap(&mut app, KeyCode::Enter);
    assert!(screen(&mut app).holds());
    for _ in 0..5 {
        tap(&mut app, KeyCode::ArrowUp);
    }
    tap(&mut app, KeyCode::ArrowLeft);
    let moved = drawn(&mut app, "hud.compass").min - before.min;
    assert!((moved - Vec2::new(-1.0, -5.0)).abs().max_element() <= 1.0, "{moved}");
    tap(&mut app, KeyCode::Enter);
    assert!(!screen(&mut app).holds());
    walk(&mut app, HudEditStop::Keep);
    tap(&mut app, KeyCode::Enter);
    assert!(!is_open(&app));
    let kept = player(&app);
    assert_eq!(kept.parts["hud.compass"].anchor, Some(Anchor9::BottomRight));

    let mut again = hud_app(SCREENS[1], 1.0, &PARTS);
    again.insert_resource(profile());
    frames(&mut again, 4);
    assert_eq!(player(&again), kept);
    let there = drawn(&mut again, "hud.compass").min - before.min;
    assert!((there - moved).abs().max_element() <= 1.0, "{there} {moved}");
}

#[test]
fn a_pad_moves_scales_fades_and_hides_and_back_restores_all() {
    let mut app = editing(SCREENS[1]);
    let pad = app.world_mut().spawn(Gamepad::default()).id();
    let start = player(&app);
    let compass = drawn(&mut app, "hud.compass");
    while screen(&mut app).picked() != "hud.compass" {
        press(&mut app, pad, GamepadButton::RightTrigger);
    }
    press(&mut app, pad, GamepadButton::South);
    press(&mut app, pad, GamepadButton::DPadUp);
    // Back puts a held part back, and stays.
    press(&mut app, pad, GamepadButton::East);
    assert!(is_open(&app) && player(&app) == start);
    press(&mut app, pad, GamepadButton::South);
    press(&mut app, pad, GamepadButton::DPadUp);
    press(&mut app, pad, GamepadButton::South);
    for _ in 0..3 {
        press(&mut app, pad, GamepadButton::DPadDown);
        press(&mut app, pad, GamepadButton::DPadRight);
        press(&mut app, pad, GamepadButton::DPadLeft);
        press(&mut app, pad, GamepadButton::DPadLeft);
    }
    let place = player(&app).parts["hud.compass"];
    assert_eq!((place.scale, place.opacity), (Some(0.9), Some(0.9)), "from 100 a step down, from the top two");
    assert_eq!(place.shown, Some(HudShown::Never));
    press(&mut app, pad, GamepadButton::East);
    assert!(is_open(&app) && screen(&mut app).asks(), "it asks first");
    press(&mut app, pad, GamepadButton::DPadUp);
    press(&mut app, pad, GamepadButton::South);
    frames(&mut app, 2);
    assert!(!is_open(&app));
    assert_eq!(player(&app), start);
    assert_eq!(drawn(&mut app, "hud.compass"), compass);
}

#[test]
fn resets_and_undo_and_a_hidden_part_found_again() {
    let mut app = editing(SCREENS[1]);
    for id in ["hud.compass", "hud.marks"] {
        pick(&mut app, id);
        walk(&mut app, HudEditStop::Shown);
        tap(&mut app, KeyCode::Enter);
    }
    assert_eq!(player(&app).parts.len(), 2);
    // Its box is still there; the same row shows it again.
    assert!(screen(&mut app).box_of("hud.marks").unwrap().size().min_element() > 0.0);
    tap(&mut app, KeyCode::Enter);
    assert!(!player(&app).parts.contains_key("hud.marks"), "as without the player: nothing to keep");
    walk(&mut app, HudEditStop::Undo);
    tap(&mut app, KeyCode::Enter);
    assert_eq!(player(&app).parts.len(), 2);
    tap(&mut app, KeyCode::KeyR);
    assert_eq!(player(&app).parts.keys().collect::<Vec<_>>(), ["hud.compass"], "the part reset");
    walk(&mut app, HudEditStop::ResetAll);
    tap(&mut app, KeyCode::Enter);
    tap(&mut app, KeyCode::Enter);
    assert_eq!(player(&app).parts.len(), 1, "No is what the question starts on");
    tap(&mut app, KeyCode::Enter);
    tap(&mut app, KeyCode::ArrowUp);
    tap(&mut app, KeyCode::Enter);
    assert!(player(&app).parts.is_empty());
}

#[test]
fn a_fixed_part_offers_only_what_it_allows() {
    let mut app = hud_app(SCREENS[1], 1.0, &PARTS);
    set_records(&mut app, &PARTS, FIXED);
    open(&mut app);
    pick(&mut app, "hud.lantern");
    tap(&mut app, KeyCode::Enter);
    assert!(!screen(&mut app).holds());
    tap(&mut app, KeyCode::ArrowDown);
    assert_eq!(screen(&mut app).focus(), HudEditStop::Opacity);
}

#[test]
fn every_box_is_on_the_screen_at_every_size() {
    for size in SCREENS {
        let mut app = editing(size);
        for id in PARTS {
            let rect = screen(&mut app).box_of(id).unwrap();
            assert!(rect.min.min_element() >= -1.0 && rect.max.x <= size.x as f32 + 1.0 && rect.max.y <= size.y as f32 + 1.0, "{id} {size}: {rect:?}");
            assert!(rect.size().min_element() > 0.0, "{id}");
        }
        // Pushed far beyond the edge it stops there.
        pick(&mut app, "hud.compass");
        tap(&mut app, KeyCode::Enter);
        for _ in 0..60 {
            tap(&mut app, KeyCode::ArrowDown);
        }
        let rect = drawn(&mut app, "hud.compass");
        assert!((rect.max.y - size.y as f32).abs() <= 1.5, "{size}: {rect:?}");
    }
}
