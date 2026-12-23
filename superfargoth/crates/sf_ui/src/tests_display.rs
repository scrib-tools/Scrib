//! The Display page's plan (menus.md §6), exact.

use crate::display::*;
use crate::{SettingValue, SettingsStore};

const FULL_HD: PixelSize = (1920, 1080);
const QHD: PixelSize = (2560, 1440);

fn shipped() -> (crate::UiRegistry, WindowSizes) {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../base/");
    let text = std::fs::read_to_string(format!("{path}{DISPLAY_PATH}")).unwrap();
    read_display(&text).unwrap()
}

fn sizes() -> WindowSizes {
    WindowSizes {
        smallest: (1280, 720),
        auto_share: 0.8,
        sizes: vec![(1280, 720), (1600, 900), (1920, 1080)],
    }
}

fn borderless() -> DisplayChoice {
    DisplayChoice {
        mode: DisplayMode::Borderless,
        monitor: None,
        size: WindowSize::Auto,
        vsync: true,
    }
}

fn windowed(size: PixelSize) -> DisplayChoice {
    DisplayChoice {
        mode: DisplayMode::Windowed,
        monitor: None,
        size: WindowSize::Fixed(size),
        vsync: true,
    }
}

/// The only monitor, the window on it; `None`: no monitor is known yet.
fn one(size: Option<PixelSize>) -> Monitors {
    Monitors::new(size.map(|size| monitor(1, Some("one"), 0, size)))
}

fn monitor(key: u64, name: Option<&str>, x: i32, size: PixelSize) -> ConnectedMonitor {
    ConnectedMonitor {
        key,
        name: name.map(str::to_owned),
        position: (x, 0),
        size,
        primary: key == 1,
    }
}

/// Makes the change on `window`, as the platform would.
fn apply(window: &mut PresentWindow, change: WindowChange) {
    window.mode = change.mode.unwrap_or(window.mode);
    window.size = change.size.unwrap_or(window.size);
    window.vsync = change.vsync.unwrap_or(window.vsync);
}

const FULL_SCREEN: PresentWindow = PresentWindow {
    mode: DisplayMode::Borderless,
    size: QHD,
    vsync: true,
};
const NOTHING: WindowChange = WindowChange {
    mode: None,
    monitor: None,
    size: None,
    vsync: None,
};

#[test]
fn display_the_shipped_rows_are_the_frameworks_and_read_as_a_choice() {
    let (registry, sizes) = shipped();
    let mut store = SettingsStore::new(&registry);
    assert_eq!(DisplayChoice::from_store(&store), Some(borderless()));
    store
        .set(WINDOW_MODE_KEY, SettingValue::Text("windowed".into()))
        .unwrap();
    store
        .set(RESOLUTION_KEY, SettingValue::Text("1600x900".into()))
        .unwrap();
    assert_eq!(
        DisplayChoice::from_store(&store),
        Some(windowed((1600, 900)))
    );
    let file = store.to_machine();
    assert_eq!(
        file["sf"]["window_mode"].as_str(),
        Some("windowed"),
        "under the framework, per machine: {file}"
    );
    store
        .set(RESOLUTION_KEY, SettingValue::Text("x900".into()))
        .unwrap();
    assert_eq!(
        DisplayChoice::from_store(&store).unwrap().size,
        WindowSize::Auto
    );
    assert!(sizes.sizes.contains(&sizes.smallest));
    let empty = SettingsStore::new(&crate::UiRegistry::build(&sf_records::RecordDb::new()).0);
    assert_eq!(DisplayChoice::from_store(&empty), None);
}

#[test]
fn display_a_monitor_offers_its_modes_and_the_files_sizes_that_fit() {
    let modes = [
        (640, 480),
        (1680, 1050),
        (1920, 1080),
        (1680, 1050),
        (1280, 720),
    ];
    let offered = |in_force| sizes().offered(FULL_HD, modes, in_force);
    assert_eq!(
        offered(WindowSize::Auto),
        [(1280, 720), (1600, 900), (1680, 1050)]
    );
    assert_eq!(
        offered(WindowSize::Fixed((1600, 900))).len(),
        3,
        "no size twice"
    );
    assert_eq!(
        offered(WindowSize::Fixed(QHD)).last(),
        Some(&QHD),
        "the size in force stays, also from a bigger monitor"
    );
    assert_eq!(size_options(&[(1600, 900)])[0].id, "1600x900");
}

#[test]
fn display_a_size_too_big_for_the_monitor_is_automatic() {
    let resolve = |size, monitor| sizes().resolve(size, monitor);
    assert_eq!(
        resolve(WindowSize::Fixed((1600, 900)), FULL_HD),
        (1600, 900)
    );
    assert_eq!(resolve(WindowSize::Fixed(QHD), FULL_HD), (1280, 720));
    assert_eq!(
        resolve(WindowSize::Fixed(FULL_HD), FULL_HD),
        (1280, 720),
        "its frame would be off the screen"
    );
    assert_eq!(resolve(WindowSize::Auto, QHD), (1920, 1080));
    assert_eq!(
        resolve(WindowSize::Auto, (1366, 768)),
        (1280, 720),
        "the smallest, over the share"
    );
    assert_eq!(
        resolve(WindowSize::Auto, (1280, 800)),
        (1024, 640),
        "no size of the list fits: the share itself"
    );
}

#[test]
fn display_leaving_borderless_sets_the_mode_first_and_the_size_a_step_later() {
    let (mut plan, mut window) = (DisplayPlan::default(), FULL_SCREEN);
    let mut step = |choice, window: &mut PresentWindow, monitor| {
        let change = plan.step(&choice, *window, &one(monitor), None, &sizes());
        apply(window, change);
        change
    };
    assert_eq!(step(borderless(), &mut window, Some(QHD)), NOTHING);
    let first = step(windowed((1600, 900)), &mut window, Some(QHD));
    assert_eq!(
        first,
        WindowChange {
            mode: Some(DisplayMode::Windowed),
            ..NOTHING
        }
    );
    // The system put the window's old size back.
    window.size = (1280, 720);
    let second = step(windowed((1600, 900)), &mut window, Some(QHD));
    assert_eq!(
        second,
        WindowChange {
            size: Some((1600, 900)),
            ..NOTHING
        }
    );
    assert_eq!(step(windowed((1600, 900)), &mut window, Some(QHD)), NOTHING);
    // Back: the mode alone, never a size.
    let back = step(borderless(), &mut window, Some(QHD));
    assert_eq!(
        back,
        WindowChange {
            mode: Some(DisplayMode::Borderless),
            ..NOTHING
        }
    );
    assert_eq!(step(borderless(), &mut window, Some(QHD)), NOTHING);
    // A size chosen while borderless waits for the window.
    let only_size = DisplayChoice {
        size: WindowSize::Fixed((1280, 720)),
        ..borderless()
    };
    assert_eq!(step(only_size, &mut window, Some(QHD)), NOTHING);
}

#[test]
fn display_the_size_waits_for_the_monitor_and_the_players_own_size_stays() {
    let mut plan = DisplayPlan::default();
    let mut window = PresentWindow {
        mode: DisplayMode::Windowed,
        size: QHD,
        vsync: true,
    };
    let choice = windowed(QHD);
    assert_eq!(
        plan.step(&choice, window, &one(None), None, &sizes()),
        NOTHING
    );
    let change = plan.step(&choice, window, &one(Some(FULL_HD)), None, &sizes());
    assert_eq!(change.size, Some((1280, 720)), "saved on a bigger monitor");
    // Dragged by the player; only vsync changes.
    window.size = (1111, 777);
    let free = DisplayChoice {
        vsync: false,
        ..choice.clone()
    };
    assert_eq!(
        plan.step(&free, window, &one(Some(FULL_HD)), None, &sizes()),
        WindowChange {
            vsync: Some(false),
            ..NOTHING
        }
    );
}

#[test]
fn display_a_lost_monitor_shrinks_only_a_window_too_big_for_the_next() {
    let choice = windowed((1920, 1080));
    let mut plan = DisplayPlan::following(choice.clone());
    let mut window = PresentWindow {
        mode: DisplayMode::Windowed,
        size: (1700, 1000),
        vsync: true,
    };
    plan.monitor_lost();
    assert_eq!(
        plan.step(&choice, window, &one(Some(FULL_HD)), None, &sizes()),
        NOTHING,
        "it fits, at the player's own size"
    );
    window.size = QHD;
    assert_eq!(
        plan.step(&choice, window, &one(Some(FULL_HD)), None, &sizes()),
        NOTHING,
        "dragged between monitors: left alone"
    );
    plan.monitor_lost();
    assert_eq!(
        plan.step(&choice, window, &one(None), None, &sizes()),
        NOTHING
    );
    assert_eq!(
        plan.step(&choice, window, &one(Some(FULL_HD)), None, &sizes())
            .size,
        Some((1280, 720))
    );
}

#[test]
fn display_a_run_with_its_own_window_ignores_the_saved_choice_until_it_changes() {
    let mut plan = DisplayPlan::following(windowed((1600, 900)));
    let window = PresentWindow {
        vsync: false,
        ..FULL_SCREEN
    };
    assert_eq!(
        plan.step(
            &windowed((1600, 900)),
            window,
            &one(Some(QHD)),
            None,
            &sizes()
        ),
        NOTHING
    );
    assert_eq!(
        plan.step(
            &windowed((1280, 720)),
            window,
            &one(Some(QHD)),
            None,
            &sizes()
        )
        .mode,
        Some(DisplayMode::Windowed)
    );
}

fn ids(monitors: &Monitors, in_force: Option<&str>) -> Vec<(String, String)> {
    let options = monitors.options(in_force).into_iter();
    options.map(|o| (o.id, o.label)).collect()
}

fn pair(id: &str, label: &str) -> (String, String) {
    (id.to_owned(), label.to_owned())
}

/// Listed in another order after a restart, the same monitors have the same ids.
#[test]
fn display_two_monitors_of_one_name_are_told_apart_by_their_place() {
    let left = || monitor(7, Some("Twin"), -1920, FULL_HD);
    let right = || monitor(1, Some("Twin"), 0, QHD);
    let wall = || monitor(3, Some(r"\\.\DISPLAY3"), 2560, FULL_HD);
    let want = [
        pair("Twin", "Twin (1920 x 1080)"),
        pair("Twin #2", "Twin #2 (2560 x 1440)"),
        pair(r"\\.\DISPLAY3", "DISPLAY3 (1920 x 1080)"),
    ];
    assert_eq!(ids(&Monitors::new([right(), wall(), left()]), None), want);
    assert_eq!(ids(&Monitors::new([left(), right(), wall()]), None), want);
    let nameless = Monitors::new([monitor(2, None, 9, QHD), monitor(1, None, 0, FULL_HD)]);
    assert_eq!(ids(&nameless, None)[1], pair("#2", "#2 (2560 x 1440)"));
    let away = ids(&Monitors::new([left()]), Some("Twin #2"));
    assert_eq!(away[1], pair("Twin #2", "Twin #2"), "away, still chosen");
}

/// The system answers later than it is asked: the window counts as on its way until then.
#[test]
fn display_the_window_goes_to_the_chosen_monitor_first_and_gets_its_size_there() {
    let sizes = sizes();
    let both = Monitors::new([
        monitor(1, Some("desk"), 0, FULL_HD),
        monitor(2, Some("tv"), 1920, (3840, 2160)),
    ]);
    let chosen = |monitor: Option<&str>| DisplayChoice {
        monitor: monitor.map(str::to_owned),
        size: WindowSize::Auto,
        ..windowed(FULL_HD)
    };
    let mut window = PresentWindow {
        mode: DisplayMode::Windowed,
        size: (1280, 720),
        vsync: true,
    };
    let mut plan = DisplayPlan::default();
    let on = |plan: &DisplayPlan, says| plan.monitor(&both, says).unwrap().monitor.key;
    let mut step = |plan: &mut DisplayPlan, choice: &DisplayChoice, says| {
        let change = plan.step(choice, window, &both, says, &sizes);
        apply(&mut window, change);
        change
    };
    assert_eq!(step(&mut plan, &chosen(None), Some(1)), NOTHING, "it fits");
    let to = |key| WindowChange {
        monitor: Some(key),
        ..NOTHING
    };
    assert_eq!(step(&mut plan, &chosen(Some("tv")), Some(1)), to(2));
    assert_eq!(on(&plan, Some(1)), 2, "on its way");
    let there = step(&mut plan, &chosen(Some("tv")), Some(1));
    let big = Some((1920, 1080));
    assert_eq!(
        there,
        WindowChange { size: big, ..to(2) },
        "of the monitor it goes to"
    );
    assert_eq!(step(&mut plan, &chosen(Some("tv")), Some(2)), NOTHING);
    // Dragged back by the player: left there, and the page is about that monitor.
    assert_eq!(step(&mut plan, &chosen(Some("tv")), Some(1)), NOTHING);
    assert_eq!(on(&plan, Some(1)), 1);
    // Borderless covers the chosen one. Back in a window the system may put it elsewhere, so it is sent again.
    let full = DisplayChoice {
        mode: DisplayMode::Borderless,
        ..chosen(Some("tv"))
    };
    let mode = |mode| WindowChange {
        mode: Some(mode),
        ..NOTHING
    };
    let covers = step(&mut plan, &full, Some(1));
    assert_eq!(
        covers,
        WindowChange {
            monitor: Some(2),
            ..mode(DisplayMode::Borderless)
        }
    );
    assert_eq!(step(&mut plan, &full, Some(2)), NOTHING);
    assert_eq!(
        step(&mut plan, &chosen(Some("tv")), Some(2)),
        mode(DisplayMode::Windowed)
    );
    assert_eq!(step(&mut plan, &chosen(Some("tv")), Some(1)), to(2));
    // Automatic again: back where it was before a monitor was chosen.
    assert_eq!(step(&mut plan, &chosen(None), Some(2)), to(1));
}

/// Unplugged before the window got there: it is centred where it is, not on a monitor that is gone.
#[test]
fn display_a_monitor_lost_on_the_way_there_is_forgotten() {
    let sizes = sizes();
    let desk = || monitor(1, Some("desk"), 0, FULL_HD);
    let both = Monitors::new([desk(), monitor(2, Some("tv"), 1920, QHD)]);
    let choice = |size, monitor: &str| DisplayChoice {
        monitor: Some(monitor.to_owned()),
        ..windowed(size)
    };
    let window = PresentWindow {
        mode: DisplayMode::Windowed,
        size: (1600, 900),
        vsync: true,
    };
    let mut plan = DisplayPlan::following(choice((1600, 900), "auto"));
    let sent = plan.step(&choice((1600, 900), "tv"), window, &both, Some(1), &sizes);
    assert_eq!(sent.monitor, Some(2));
    let left = Monitors::new([desk()]);
    let wanted = choice((1280, 720), "tv");
    let change = plan.step(&wanted, window, &left, Some(1), &sizes);
    let size = Some((1280, 720));
    assert_eq!(change, WindowChange { size, ..NOTHING });
}
