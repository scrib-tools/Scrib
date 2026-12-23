//! The cursor in menus follows the device in use (`menu_cursor.rs`), through a real pad and the router's screens.

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_input::InputPlugin;
use bevy_input::gamepad::GamepadButton;
use bevy_input::mouse::MouseMotion;
use bevy_math::Vec2;
use bevy_window::{CursorOptions, PrimaryWindow, Window};
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_ui::UiRegistry;
use sf_ui_bevy::{ScreenStackRes, SfUiPlugin};

use crate::tests::{hold_button, spawn_pad};
use crate::{PlayerMode, grab_cursor, menu_cursor::hide_menu_cursor};

fn tap(app: &mut App, pad: Entity) {
    hold_button(app, pad, GamepadButton::DPadDown, true);
    app.update();
    hold_button(app, pad, GamepadButton::DPadDown, false);
    app.update();
}

#[test]
fn the_pad_hides_the_menu_cursor_and_the_mouse_brings_it_back() {
    let mut app = App::new();
    app.add_plugins((bevy_app::TaskPoolPlugin::default(), bevy_time::TimePlugin, InputPlugin, bevy_enhanced_input::prelude::EnhancedInputPlugin, SfUiPlugin))
        .insert_resource(PlayerMode { on: false, paused: false, body: None, last_ground: None })
        .add_systems(Update, (grab_cursor, hide_menu_cursor).chain());
    app.finish();
    let window = app.world_mut().spawn((Window { focused: true, ..Window::default() }, CursorOptions::default(), PrimaryWindow)).id();
    let pad = spawn_pad(&mut app);
    let shown = |app: &App| app.world().get::<CursorOptions>(window).unwrap().visible;
    app.update();
    assert!(!shown(&app), "play hides it");

    let mut db = RecordDb::new();
    sf_ui::register_kinds(&mut db).unwrap();
    let base = db.add_source("base", &[]);
    let list = r#"[define(kind: "ui.screen", id: "list", value: (layer: Menu, implementation: Template("list")))]"#;
    assert!(apply_record_file(&mut db, base, list, RecordFormat::Ron).unwrap().errors.is_empty());
    let registry = UiRegistry::build(&db).0;
    app.world_mut().resource_mut::<ScreenStackRes>().0.push(&registry, "list").unwrap();
    app.world_mut().resource_mut::<PlayerMode>().paused = true;
    app.update();
    assert!(shown(&app), "a menu opened by key shows it");
    tap(&mut app, pad);
    assert!(!shown(&app), "the pad drives the menu");
    app.world_mut().write_message(MouseMotion { delta: Vec2::splat(20.0) });
    app.update();
    assert!(shown(&app), "the mouse moved");
    tap(&mut app, pad);
    assert!(!shown(&app));

    // The menu closes to something that is not play: the cursor isn't lost.
    app.world_mut().resource_mut::<ScreenStackRes>().0.close("list");
    app.update();
    assert!(shown(&app));
    app.world_mut().resource_mut::<PlayerMode>().paused = false;
    app.update();
    assert!(!shown(&app), "play again");
}
