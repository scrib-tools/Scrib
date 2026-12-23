//! The Display page from the store to the `Window` component (menus.md §6): no OS window here, the tests play its part.

use std::path::Path;
use std::time::Duration;

use bevy::input::InputPlugin;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::window::{
    HasWindows, Monitor, OnMonitor, PresentMode, PrimaryMonitor, PrimaryWindow, VideoMode,
    WindowMode, WindowPosition,
};
use bevy_enhanced_input::prelude::*;
use sf_records::RecordDb;
use sf_ui::display::{
    DISPLAY_PATH, MONITOR_KEY, MONITOR_OPTIONS, MULTI_MONITOR, RESOLUTION_KEY, RESOLUTION_OPTIONS,
    VSYNC_KEY, WINDOW_MODE_KEY, read_display,
};
use sf_ui::{SettingValue, SettingsStore, UiRegistry};

use crate::*;

/// The game's order: the page, the store, the machine file; the window is spawned at build.
fn start(file: Option<&Path>, apply_saved: bool, window: Window) -> App {
    let base = concat!(env!("CARGO_MANIFEST_DIR"), "/../../base/");
    let text = std::fs::read_to_string(format!("{base}{DISPLAY_PATH}")).unwrap();
    let (rows, sizes) = read_display(&text).unwrap();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, InputPlugin, EnhancedInputPlugin, SfUiPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs(1)))
        .insert_resource(UiRegistryRes(UiRegistry::build(&RecordDb::new()).0));
    app.world_mut().spawn((window, PrimaryWindow));
    app.add_plugins(DisplaySettingsPlugin {
        rows,
        sizes,
        apply_saved,
    });
    let store = SettingsStore::new(&app.world().resource::<UiRegistryRes>().0);
    app.insert_resource(UiSettingsStore(store));
    if let Some(path) = file {
        assert_eq!(
            load_machine_settings(app.world_mut(), path.to_path_buf()).unwrap(),
            []
        );
    }
    app.finish();
    app.cleanup();
    app
}

fn borderless() -> Window {
    Window {
        mode: WindowMode::BorderlessFullscreen(MonitorSelection::Primary),
        ..default()
    }
}

fn monitor(app: &mut App, width: u32, height: u32) -> Entity {
    let monitor = named_monitor(None, 0, width, height);
    app.world_mut().spawn((monitor, PrimaryMonitor)).id()
}

fn named_monitor(name: Option<&str>, x: i32, width: u32, height: u32) -> Monitor {
    let mode = |w, h| VideoMode {
        physical_size: UVec2::new(w, h),
        bit_depth: 32,
        refresh_rate_millihertz: 60_000,
    };
    Monitor {
        name: name.map(str::to_owned),
        physical_width: width,
        physical_height: height,
        physical_position: IVec2::new(x, 0),
        refresh_rate_millihertz: None,
        scale_factor: 1.5,
        video_modes: vec![mode(640, 480), mode(1680, 1050), mode(width, height)],
    }
}

fn store(app: &mut App) -> Mut<'_, UiSettingsStore> {
    app.world_mut().resource_mut::<UiSettingsStore>()
}

/// What the options screen's Apply does.
fn apply(app: &mut App, values: &[(&str, &str)]) -> bool {
    let values = values
        .iter()
        .map(|(k, v)| ((*k).to_owned(), SettingValue::Text((*v).into())));
    let values: Vec<_> = values.collect();
    store(app).0.begin_trial(values).unwrap()
}

fn window(app: &mut App) -> (bool, (u32, u32), PresentMode) {
    let mut windows = app
        .world_mut()
        .query_filtered::<&Window, With<PrimaryWindow>>();
    let w = windows.single(app.world()).unwrap();
    let size = w.physical_size();
    (
        w.mode == WindowMode::Windowed,
        (size.x, size.y),
        w.present_mode,
    )
}

fn resize(app: &mut App, width: u32, height: u32) {
    let mut windows = app
        .world_mut()
        .query_filtered::<&mut Window, With<PrimaryWindow>>();
    let mut w = windows.single_mut(app.world_mut()).unwrap();
    w.resolution.set_physical_resolution(width, height);
}

fn offered(app: &mut App) -> Vec<String> {
    offered_by(app, RESOLUTION_OPTIONS)
}

fn offered_by(app: &mut App, provider: &str) -> Vec<String> {
    let store = store(app);
    let list = store.0.offered(provider).unwrap_or_default();
    list.iter().map(|o| o.id.clone()).collect()
}

/// Apply, no answer, back; apply, keep, restart: the window opens as kept before a monitor is known.
#[test]
fn display_a_kept_window_survives_a_restart_and_an_unanswered_one_goes_back() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("machine.toml");
    let mut app = start(Some(&file), true, borderless());
    resize(&mut app, 1920, 1080);
    app.update();
    assert_eq!(
        offered(&mut app),
        [""; 0],
        "nothing is offered before the monitors are known"
    );
    monitor(&mut app, 1920, 1080);
    app.update();
    assert_eq!(offered(&mut app), ["1280x720", "1600x900", "1680x1050"]);
    assert_eq!(window(&mut app), (false, (1920, 1080), PresentMode::Fifo));

    let wanted = [(WINDOW_MODE_KEY, "windowed"), (RESOLUTION_KEY, "1600x900")];
    assert!(apply(&mut app, &wanted), "on trial");
    app.update();
    assert_eq!(
        window(&mut app),
        (true, (1920, 1080), PresentMode::Fifo),
        "the mode first"
    );
    app.update();
    assert_eq!(window(&mut app).1, (1600, 900), "the size a frame later");
    for _ in 0..12 {
        app.update();
    }
    assert!(window(&mut app).0, "14 s: still on trial");
    app.update();
    app.update();
    assert!(!window(&mut app).0, "nobody answered: borderless again");
    assert_eq!(store(&mut app).0.trial_left(), None);
    assert!(
        !store(&mut app).0.save_machine(&file).unwrap(),
        "nothing to keep"
    );

    // The system gives a borderless window the monitor's size.
    resize(&mut app, 1920, 1080);
    assert!(apply(&mut app, &wanted));
    app.update();
    app.update();
    assert!(store(&mut app).0.keep());
    for _ in 0..20 {
        app.update();
    }
    assert_eq!(window(&mut app), (true, (1600, 900), PresentMode::Fifo));
    assert!(store(&mut app).0.save_machine(&file).unwrap());

    let mut app = start(Some(&file), true, borderless());
    assert_eq!(
        window(&mut app),
        (true, (1600, 900), PresentMode::Fifo),
        "before the first frame"
    );
    let monitor_entity = monitor(&mut app, 1920, 1080);
    app.update();
    assert_eq!(window(&mut app).1, (1600, 900));
    // Its monitor is unplugged for one the window is too big for; the choice stays for its return.
    app.world_mut().despawn(monitor_entity);
    monitor(&mut app, 1366, 768);
    app.update();
    assert_eq!(window(&mut app).1, (1280, 720));
    assert_eq!(offered(&mut app), ["1280x720", "1600x900"]);
    let kept = SettingValue::Text("1600x900".into());
    assert_eq!(store(&mut app).0.get(RESOLUTION_KEY), Some(&kept));
}

#[test]
fn display_vsync_is_live_and_read_at_the_start() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("machine.toml");
    let mut app = start(Some(&file), true, borderless());
    for (on, mode) in [
        (false, PresentMode::AutoNoVsync),
        (true, PresentMode::Fifo),
        (false, PresentMode::AutoNoVsync),
    ] {
        store(&mut app)
            .0
            .set(VSYNC_KEY, SettingValue::Bool(on))
            .unwrap();
        app.update();
        assert_eq!(window(&mut app).2, mode);
    }
    store(&mut app).0.save_machine(&file).unwrap();
    let mut app = start(Some(&file), true, borderless());
    assert_eq!(window(&mut app).2, PresentMode::AutoNoVsync);
}

/// A run with a window of its own (a given resolution, a benchmark) keeps it; a row the player changes still works.
#[test]
fn display_a_run_with_its_own_window_ignores_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("machine.toml");
    std::fs::write(
        &file,
        "[sf]\nwindow_mode = \"windowed\"\nresolution = \"1600x900\"\nvsync = false\n",
    )
    .unwrap();
    let mut app = start(Some(&file), false, Window::default());
    monitor(&mut app, 1920, 1080);
    let own = window(&mut app);
    app.update();
    app.update();
    assert_eq!(window(&mut app), own);
    assert!(apply(&mut app, &[(RESOLUTION_KEY, "1680x1050")]));
    app.update();
    assert_eq!(window(&mut app).1, (1680, 1050));
}

/// Applied and unanswered on a monitor the saved size doesn't fit: the size is back, in the store and in the list.
#[test]
fn display_a_size_from_a_bigger_monitor_comes_back_after_a_revert() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("machine.toml");
    let saved = "[sf]\nwindow_mode = \"windowed\"\nresolution = \"2560x1440\"\n";
    std::fs::write(&file, saved).unwrap();
    let mut app = start(Some(&file), true, borderless());
    monitor(&mut app, 1920, 1080);
    app.update();
    assert_eq!(window(&mut app).1, (1280, 720), "it stands in");
    assert!(apply(&mut app, &[(RESOLUTION_KEY, "1600x900")]));
    app.update();
    assert_eq!(window(&mut app).1, (1600, 900));
    for _ in 0..16 {
        app.update();
    }
    assert_eq!(store(&mut app).0.trial_left(), None, "nobody answered");
    let kept = SettingValue::Text("2560x1440".into());
    assert_eq!(store(&mut app).0.get(RESOLUTION_KEY), Some(&kept));
    assert_eq!(offered(&mut app).last().unwrap(), "2560x1440");
    assert_eq!(window(&mut app).1, (1280, 720));
    store(&mut app).0.save_machine(&file).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("2560x1440"), "{text}");
}

/// Where the window was last asked to be: its mode's monitor, or the one it is centred on.
fn sent_to(app: &mut App) -> MonitorSelection {
    let mut windows = app
        .world_mut()
        .query_filtered::<&Window, With<PrimaryWindow>>();
    let w = windows.single(app.world()).unwrap();
    match (w.mode, w.position) {
        (WindowMode::BorderlessFullscreen(on), _) | (_, WindowPosition::Centered(on)) => on,
        other => panic!("{other:?}"),
    }
}

/// What the system does once the window has moved.
fn arrive(app: &mut App, on: Entity) {
    let mut windows = app
        .world_mut()
        .query_filtered::<Entity, With<PrimaryWindow>>();
    let window = windows.single(app.world()).unwrap();
    app.world_mut().entity_mut(window).insert(OnMonitor(on));
    app.update();
}

#[test]
fn display_a_chosen_monitor_gets_the_window_and_an_absent_one_does_not() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("machine.toml");
    let mut app = start(Some(&file), true, borderless());
    let desk = named_monitor(Some("desk"), 0, 1920, 1080);
    let desk = app.world_mut().spawn((desk, PrimaryMonitor)).id();
    app.update();
    arrive(&mut app, desk);
    let several = |app: &mut App| store(app).0.traits()[MULTI_MONITOR];
    assert_eq!(offered_by(&mut app, MONITOR_OPTIONS), ["desk"]);
    assert!(
        !several(&mut app),
        "nothing to choose: the row is greyed out"
    );
    let tv = || named_monitor(Some("tv"), 1920, 3840, 2160);
    let first = app.world_mut().spawn(tv()).id();
    app.update();
    assert_eq!(offered_by(&mut app, MONITOR_OPTIONS), ["desk", "tv"]);
    assert!(several(&mut app));
    assert_eq!(
        sent_to(&mut app),
        MonitorSelection::Primary,
        "automatic: left alone"
    );

    // Unanswered (the other monitor may be dark): back where it was.
    assert!(apply(&mut app, &[(MONITOR_KEY, "tv")]));
    app.update();
    assert_eq!(sent_to(&mut app), MonitorSelection::Entity(first));
    assert!(
        offered(&mut app).contains(&"3200x1800".to_owned()),
        "its sizes"
    );
    arrive(&mut app, first);
    for _ in 0..16 {
        app.update();
    }
    assert_eq!(sent_to(&mut app), MonitorSelection::Entity(desk));
    arrive(&mut app, desk);

    // Kept, in a window: the monitor first, then the size that suits it.
    let wanted = [(MONITOR_KEY, "tv"), (WINDOW_MODE_KEY, "windowed")];
    assert!(apply(&mut app, &wanted));
    store(&mut app).0.keep();
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(sent_to(&mut app), MonitorSelection::Entity(first));
    assert_eq!(window(&mut app).1, (2560, 1440));
    arrive(&mut app, first);

    // Unplugged: the choice stays, listed, and the window has it back with the monitor.
    // As `bevy_winit` does: the link first, or the window goes too.
    app.world_mut().entity_mut(first).remove::<HasWindows>();
    app.world_mut().despawn(first);
    arrive(&mut app, desk);
    app.update();
    assert_eq!(
        window(&mut app).1,
        (1280, 720),
        "it fits the one it is on now"
    );
    assert_eq!(
        sent_to(&mut app),
        MonitorSelection::Current,
        "not sent anywhere"
    );
    assert_eq!(offered_by(&mut app, MONITOR_OPTIONS), ["desk", "tv"]);
    assert!(!several(&mut app));
    let kept = SettingValue::Text("tv".into());
    assert_eq!(store(&mut app).0.get(MONITOR_KEY), Some(&kept));
    let second = app.world_mut().spawn(tv()).id();
    app.update();
    assert_eq!(sent_to(&mut app), MonitorSelection::Entity(second));
}

/// The saved window opens at once on the primary monitor and goes to the chosen one in the first frame that knows it; not
/// when it is absent, nor in a run with a window of its own.
#[test]
fn display_a_saved_monitor_gets_the_window_in_the_first_frame() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("machine.toml");
    let run = |mode: &str, saved: bool, plugged: bool| {
        let text = format!(
            "[sf]\nmonitor = \"tv\"\nwindow_mode = \"{mode}\"\nresolution = \"1600x900\"\n"
        );
        std::fs::write(&file, text).unwrap();
        let mut app = start(Some(&file), saved, borderless());
        assert_eq!(
            sent_to(&mut app),
            MonitorSelection::Primary,
            "none is known yet"
        );
        let desk = named_monitor(Some("desk"), 0, 1920, 1080);
        app.world_mut().spawn((desk, PrimaryMonitor));
        let tv = plugged.then(|| {
            let tv = named_monitor(Some("tv"), 1920, 3840, 2160);
            app.world_mut().spawn(tv).id()
        });
        app.update();
        let kept = SettingValue::Text("tv".into());
        assert_eq!(store(&mut app).0.get(MONITOR_KEY), Some(&kept));
        (sent_to(&mut app), tv.map(MonitorSelection::Entity))
    };
    for mode in ["borderless", "windowed"] {
        let (at, tv) = run(mode, true, true);
        assert_eq!(Some(at), tv, "{mode}");
        assert_eq!(
            run(mode, true, false).0,
            MonitorSelection::Primary,
            "{mode}"
        );
        assert_eq!(
            run(mode, false, true).0,
            MonitorSelection::Primary,
            "{mode}"
        );
    }
}
