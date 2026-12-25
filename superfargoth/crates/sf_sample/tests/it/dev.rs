//! The developer tools without a window: who has the keys while one is open, and what the command line changes.

use bevy::app::AppExit;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::window::PrimaryWindow;
use sf_console_bevy::{ConsoleOpen, ConsoleSubmit};
use sf_devpanel_bevy::MeasuredCamera;
use sf_devpanel_bevy::console_ab::ConsoleAb;
use sf_devpanel_bevy::features_panel::FeaturesPanel;
use sf_devpanel_bevy::perf_panel::PerfPanel;
use sf_devpanel_bevy::perf_panel_model::PanelMode;
use sf_devpanel_bevy::run_tunables::TUNABLES_META;
use sf_diag_bevy::{DiagReport, DiagScenario};
use sf_camera_bevy::PlayerCamera;
use sf_sample::{DevTools, Feel};
use sf_tunables_bevy::{OverrideRefusals, Tunables};

use super::*;

const DISTANCE: &str = "sample.camera.distance_m";

fn with_tools(content: Content, set: &[&str]) -> Run {
    saving(content, set, None)
}

fn saving(content: Content, set: &[&str], folder: Option<&std::path::Path>) -> Run {
    let set: Vec<String> = set.iter().map(|s| (*s).to_owned()).collect();
    let tools = DevTools::new(&set, &[]).expect("they are sound");
    Run::built(content, folder, false, |app| {
        app.init_asset::<Mesh>().add_plugins(tools);
    })
}

fn start() -> Run {
    let mut run = with_tools(Content::load("start").expect("the sample's files load"), &[]);
    run.frames(120);
    run
}

impl Run {
    /// A key as the window sends it: the panels want the press itself, the console reads nothing else.
    fn sent(&mut self, code: KeyCode, state: ButtonState) {
        let window = self.app.world_mut().query_filtered::<Entity, With<PrimaryWindow>>().single(self.app.world()).expect("a window");
        self.app.world_mut().write_message(KeyboardInput { key_code: code, logical_key: Key::Unidentified(NativeKey::Unidentified), state, text: None, repeat: false, window });
        self.frames(2);
    }

    fn typed(&mut self, code: KeyCode) {
        self.sent(code, ButtonState::Pressed);
        self.sent(code, ButtonState::Released);
    }

    fn walked(&mut self) -> f32 {
        let from = self.feet();
        self.key(KeyCode::KeyW, true);
        self.frames(60);
        self.key(KeyCode::KeyW, false);
        self.frames(30);
        (self.feet() - from).length()
    }

    fn game_waits(&self) -> bool {
        self.app.world().resource::<Time<Virtual>>().is_paused()
    }
}

/// The Features panel takes the player's keys, not the game's time, and gives them back.
#[test]
fn an_open_panel_has_the_keys_and_the_game_goes_on() {
    let mut run = start();
    run.sent(KeyCode::ControlLeft, ButtonState::Pressed);
    run.typed(KeyCode::F3);
    run.sent(KeyCode::ControlLeft, ButtonState::Released);
    assert!(run.app.world().resource::<FeaturesPanel>().open);
    assert!(!run.game_waits());
    let held = run.walked();
    assert!(held < 0.01, "it walked {held} m under the panel");
    run.app.world_mut().resource_mut::<FeaturesPanel>().open = false;
    run.frames(3);
    let free = run.walked();
    assert!(free > 1.0, "it walked only {free} m after the panel closed");
}

/// The list of things waits too: whichever of the two closes first, the keys come back with the last one.
#[test]
fn a_screen_and_a_panel_leave_nobody_stuck() {
    let panel = |run: &mut Run, open: bool| {
        run.app.world_mut().resource_mut::<FeaturesPanel>().open = open;
        run.frames(3);
    };
    for panel_first in [true, false] {
        let mut run = start();
        run.tap(KeyCode::KeyI);
        assert!(run.game_waits(), "the list is open");
        panel(&mut run, true);
        if panel_first {
            panel(&mut run, false);
            assert!(run.game_waits(), "the list still holds the game");
        } else {
            run.tap(KeyCode::KeyI);
            assert!(!run.game_waits(), "the list is closed");
        }
        assert!(run.walked() < 0.01, "one of them still has the keys");
        if panel_first { run.tap(KeyCode::KeyI) } else { panel(&mut run, false) }
        let free = run.walked();
        assert!(free > 1.0, "panel first {panel_first}: it walked only {free} m");
    }
}

#[test]
fn f3_steps_the_frame_times() {
    let mut run = start();
    let mode = |run: &Run| run.app.world().resource::<PerfPanel>().mode;
    assert_eq!(mode(&run), PanelMode::Off);
    run.typed(KeyCode::F3);
    assert_eq!(mode(&run), PanelMode::Compact);
    assert!(run.walked() > 1.0, "it only shows");
}

/// What is typed into the console does nothing in the game, and what a line sets is there at once.
#[test]
fn the_console_has_the_keys_and_sets_the_games_numbers() {
    let mut run = start();
    run.typed(KeyCode::Backquote);
    assert!(run.app.world().resource::<ConsoleOpen>().0);
    assert!(run.walked() < 0.01, "it walks while one types");
    run.tap(KeyCode::KeyI);
    assert!(!run.game_waits(), "a typed letter opened the list of things");
    run.app.world_mut().write_message(ConsoleSubmit::typed(format!("{DISTANCE} 5.5")));
    run.frames(3);
    assert!((run.app.world().resource::<Feel>().distance - 5.5).abs() < 1e-6);
    run.app.world_mut().write_message(ConsoleSubmit::typed(format!("ab {DISTANCE} 3,6")));
    run.frames(2);
    assert!(run.app.world().resource::<ConsoleAb>().wants_gauges(), "the A/B waits for the console to close");
    run.typed(KeyCode::Backquote);
    assert!(run.walked() > 1.0);
}

/// The camera one plays with is the one a measurement watches.
#[test]
fn the_players_camera_is_measured() {
    let mut run = start();
    let world = run.app.world_mut();
    assert_eq!(world.query_filtered::<(), (With<PlayerCamera>, With<MeasuredCamera>)>().iter(world).count(), 1);
}

/// `--set` wins over the game's own file; the names that are not there are refused (the start ends there, `RunTunables`).
#[test]
fn the_command_line_changes_the_games_numbers() {
    let content = || Content::load("start").expect("the sample's files load");
    let run = with_tools(content(), &["sample.camera.distance_m=6"]);
    assert!((run.app.world().resource::<Feel>().distance - 6.0).abs() < 1e-6);
    assert!(run.app.world().resource::<OverrideRefusals>().0.is_empty());
    assert!(DevTools::new(&["sample.camera.distance_m".to_owned()], &[]).is_err(), "no value");
    assert!(DevTools::new(&[], &["no/such/file.toml".into()]).is_err());
}

/// Every tunable of a run is in the list the tools are given, or the start warns about it. The sky's are not here: they need a window.
#[test]
fn the_list_has_every_tunable_of_a_run() {
    let user = tempfile::TempDir::new().expect("a folder");
    let run = saving(Content::load("start").expect("the sample's files load"), &[], Some(user.path()));
    let missing = DevTools::catalog().uncatalogued(run.app.world().resource::<Tunables>());
    assert!(missing.is_empty(), "not in src/dev.rs `TUNABLES`: {missing:#?}");
}

/// Measured, there are no panels and no console, and the report names what was changed.
#[test]
fn a_benchmark_has_no_panels_and_reports_what_was_set() {
    let hall = bench::hall(&[("walk", bench::WAY)]);
    let content = Content::load_benchmark(Some(hall.path()), "walk").expect("it is sound");
    let user = tempfile::TempDir::new().expect("a folder");
    let tools = DevTools::new(&[format!("{DISTANCE}=6")], &[]).expect("sound");
    let mut run = Run::built(content, Some(user.path()), false, |app| {
        app.add_plugins(tools);
    });
    assert!(!run.app.world().contains_resource::<PerfPanel>() && !run.app.world().contains_resource::<ConsoleOpen>());
    assert_eq!(run.play_out(600).0, AppExit::Success);
    let report = run.app.world().resource::<DiagReport>();
    let said = report.report.meta.get(TUNABLES_META).expect("the report has the line");
    assert!(said.contains("sample.camera.distance_m=6 (command line"), "{said}");
}

/// Stands where the player does. How long it measures is up to what it compares.
const STILL: &str = r#"(level: "hall", warmup: (seconds: 0.5, frames: 10), measure: (kind: "duration", seconds: 9))"#;

/// It goes back and forth between the two values in the running game, for as long as the comparison takes, and writes what came of it.
#[test]
fn a_benchmark_compares_two_values_of_a_number() {
    let hall = bench::hall(&[("still", STILL)]);
    let user = tempfile::TempDir::new().expect("a folder");
    let set = ["bench.ab.phase_s=0.5", "bench.ab.phases=2", "bench.ab.settle_s=0.1"].map(str::to_owned);
    let mut content = Content::load_benchmark(Some(hall.path()), "still").expect("it is sound");
    content.compare(&[format!("{DISTANCE}=3,8")], &set).expect("it can be compared");
    let tools = DevTools::new(&set, &[]).expect("sound");
    let mut run = Run::built(content, Some(user.path()), false, |app| {
        app.add_plugins(tools);
    });
    // The value in the middle of each half second that is measured.
    let mut seen = Vec::new();
    let exit = (0..600).find_map(|_| {
        run.app.update();
        let t = run.app.world().resource::<DiagScenario>().measured_s();
        #[allow(clippy::cast_precision_loss, reason = "a handful")]
        if t > 0.25 + 0.5 * seen.len() as f64 && seen.len() < 6 {
            seen.push(run.app.world().resource::<Feel>().distance);
        }
        run.app.should_exit()
    });
    assert_eq!(exit, Some(AppExit::Success));
    assert_eq!(seen, [3.0, 8.0, 3.0, 8.0, 3.0, 8.0], "one round first, then two that count");
    let report = run.app.world().resource::<DiagReport>();
    let frames = report.report.frames.as_ref().expect("it was measured").stats.count;
    assert!((179..=183).contains(&frames), "{frames} frames: six times half a second, not the nine of the file");
    assert!(report.report.meta.get("ab").is_some_and(|ab| ab.contains(DISTANCE)));
    let folder = user.path().join("mods/hall/benchmarks");
    let said = std::fs::read_to_string(folder.join("ab.md")).expect("it is written");
    assert!(said.contains(DISTANCE), "{said}");
    assert!(folder.join("ab.csv").is_file());
}

/// What cannot be compared is refused before the game starts, and says why; the shipped one that stands can be.
#[test]
fn what_cannot_be_compared_is_refused() {
    let hall = bench::hall(&[("walk", bench::WAY), ("still", STILL)]);
    let compare = |mut content: Content, ab: &str| content.compare(&[ab.to_owned()], &[]);
    let of = |name: &str| Content::load_benchmark(Some(hall.path()), name).expect("it is sound");
    let good = format!("{DISTANCE}=3,8");
    assert!(compare(of("walk"), &good).expect_err("it flies a way").contains("path"));
    assert!(compare(of("still"), DISTANCE).is_err(), "no values");
    assert!(compare(of("still"), &format!("{DISTANCE}=3,3")).is_err(), "twice the same");
    assert!(compare(Content::load("start").expect("the sample's files load"), &good).expect_err("nothing measures").contains("--bench"));
    compare(Content::load_benchmark(None, "street").expect("the sample's files load"), &good).expect("it stands");
}

/// An object of the shipped level is changed from the console and saved as a level the sample opens.
#[test]
fn the_level_is_changed_from_the_console_and_saved_as_one_to_play() {
    let folder = std::env::temp_dir().join(format!("sf_sample-levels-{}", std::process::id()));
    let tools = DevTools::new(&[], &[]).expect("they are sound").saving_levels_in(&folder);
    let mut run = Run::built(Content::load("start").expect("the sample's files load"), None, false, |app| {
        app.init_asset::<Mesh>().add_plugins(tools);
    });
    run.frames(60);
    let level = run.app.world().resource::<sf_sample::ActiveLevel>().0.clone();
    let named = level.objects.iter().find(|o| o.name.is_some() && o.interact.is_none() && o.held.is_none() && matches!(o.shape, sf_level::Shape::Box { .. }));
    let (name, at) = named.map(|o| (o.name.clone().expect("named"), o.at)).expect("the level has a box");
    for line in [format!("prid {name}"), "level.move 0 2.5 0".into(), "level.copy".into(), "level.save changed".into()] {
        run.app.world_mut().write_message(ConsoleSubmit::typed(line));
        run.frames(2);
    }
    let file = folder.join("changed.ron");
    let content = Content::load(file.to_str().expect("a path")).expect("the sample loads what it saved");
    let mut again = with_tools(content, &[]);
    again.frames(60);
    let changed = &again.app.world().resource::<sf_sample::ActiveLevel>().0;
    assert_eq!(changed.objects.len(), level.objects.len() + 1);
    let moved = changed.objects.iter().find(|o| o.name.as_deref() == Some(&name)).expect("it is there");
    assert!((moved.at.y - at.y - 2.5).abs() < 1e-5);
    std::fs::remove_dir_all(folder).expect("cleaned up");
}
