//! The Display page's reach in the game: over the shipped files, from Esc to a window of another size and back.

use bevy::prelude::*;
use bevy::window::{Monitor, PrimaryMonitor, PrimaryWindow, WindowMode};
use sf_ui::display::{MONITOR_KEY, RESOLUTION_KEY, VSYNC_KEY, WINDOW_MODE_KEY};
use sf_ui_screens::{OptionsFocus, OptionsScreen, PauseChoice};

use super::*;
use crate::pause_menu::OPTIONS;
use crate::pause_menu::tests::{app_with, frames, open, pick_entry, tap};

fn screen(app: &mut App) -> Mut<'_, OptionsScreen> {
    let mut screens = app.world_mut().query::<&mut OptionsScreen>();
    screens.single_mut(app.world_mut()).expect("options screen")
}

fn window(app: &mut App) -> (WindowMode, UVec2) {
    let mut windows = app.world_mut().query_filtered::<&Window, With<PrimaryWindow>>();
    let w = windows.single(app.world()).expect("the window");
    (w.mode, w.physical_size())
}

fn monitor(name: &str, x: i32) -> Monitor {
    Monitor {
        name: Some(name.into()),
        physical_width: 1920,
        physical_height: 1080,
        physical_position: IVec2::new(x, 0),
        refresh_rate_millihertz: None,
        scale_factor: 1.0,
        video_modes: Vec::new(),
    }
}

fn focus(app: &mut App, on: &OptionsFocus) {
    for _ in 0..40 {
        if screen(app).focus() == on {
            return;
        }
        tap(app, KeyCode::ArrowDown);
    }
    panic!("{on:?} is not reached, the focus is on {:?}", screen(app).focus());
}

/// Esc, Options, Display: the shipped rows have their words, the size waits for a window, and Apply opens the window at the
/// size picked; Revert (where the focus is) brings the borderless window back.
#[test]
fn display_page_goes_from_esc_to_another_window_and_back() {
    let base = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../superfargoth/base");
    let vfs = Vfs::builder().mount(sf_vfs::DirSource::scan("framework", base).expect("the framework's base content")).build();
    let page = plugin(&vfs, true).expect("the shipped page");
    let mut app = app_with(|app| {
        let mode = WindowMode::BorderlessFullscreen(MonitorSelection::Primary);
        app.world_mut().spawn((Window { mode, ..default() }, PrimaryWindow));
        app.world_mut().spawn((monitor("desk", 0), PrimaryMonitor));
        app.add_plugins(page);
    });
    app.cleanup();
    frames(&mut app, 2);

    tap(&mut app, KeyCode::Escape);
    pick_entry(&mut app, PauseChoice::Options);
    assert!(open(&app, OPTIONS));
    let at = screen(&mut app).model.pages.iter().position(|p| p.id == "graphics").expect("the Graphics page");
    for _ in 0..at {
        tap(&mut app, KeyCode::KeyE);
    }
    assert_eq!(screen(&mut app).page(), at);
    let shown = screen(&mut app);
    assert_eq!(shown.model.pages[at].label, "Graphics");
    assert_eq!(shown.model.heading(WINDOW_MODE_KEY), Some("Screen"));
    let words = mw_base::GAME.text("l10n/en/bevyrrowind.ftl");
    let rows: Vec<_> = shown.model.pages[at].rows.iter().filter(|r| sf_ui::display::is_display_key(&r.key)).collect();
    let keys: Vec<_> = rows.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(keys, [WINDOW_MODE_KEY, MONITOR_KEY, RESOLUTION_KEY, VSYNC_KEY]);
    for row in rows {
        assert!(words.contains(&format!(" = {}\n", row.label)), "{}", row.label);
        assert!(row.description.is_some(), "{}", row.label);
    }
    let size = shown.model.row(RESOLUTION_KEY).expect("the size");
    assert!(!size.enabled && size.disabled_reason.is_some(), "greyed out while borderless");
    let which = shown.model.row(MONITOR_KEY).expect("the monitor");
    assert!(!which.enabled && which.disabled_reason.is_some(), "greyed out with one monitor");

    focus(&mut app, &OptionsFocus::Row(WINDOW_MODE_KEY.into()));
    tap(&mut app, KeyCode::ArrowRight);
    focus(&mut app, &OptionsFocus::Row(RESOLUTION_KEY.into()));
    tap(&mut app, KeyCode::ArrowRight);
    tap(&mut app, KeyCode::ArrowRight);
    assert_ne!(window(&mut app).0, WindowMode::Windowed, "nothing before Apply");
    focus(&mut app, &OptionsFocus::Apply);
    tap(&mut app, KeyCode::Enter);
    assert!(screen(&mut app).asking_keep());
    assert_eq!(window(&mut app), (WindowMode::Windowed, UVec2::new(1600, 900)));
    tap(&mut app, KeyCode::Enter);
    assert!(!screen(&mut app).asking_keep());
    assert_ne!(window(&mut app).0, WindowMode::Windowed, "the focus was on Revert");

    // Another monitor is plugged in while the page is open, and gets the window.
    let tv = app.world_mut().spawn(monitor("tv", 1920)).id();
    frames(&mut app, 2);
    focus(&mut app, &OptionsFocus::Row(MONITOR_KEY.into()));
    tap(&mut app, KeyCode::ArrowRight);
    tap(&mut app, KeyCode::ArrowRight);
    focus(&mut app, &OptionsFocus::Apply);
    tap(&mut app, KeyCode::Enter);
    assert_eq!(window(&mut app).0, WindowMode::BorderlessFullscreen(MonitorSelection::Entity(tv)));
}
