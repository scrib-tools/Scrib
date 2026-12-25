//! The console `ab` / `sweep` in a headless app: synthetic frames through the F3 feed, the value
//! restored on every end, no number on an abort, the ledger line into a temp file (never the real
//! `docs/ledger/perf.md`: the target is [`LedgerTarget::Path`] or, in a test, nothing).

#![allow(clippy::float_cmp, clippy::cast_possible_truncation, reason = "tests: set values read back exactly, ms to f32")]

use bevy_transform::components::GlobalTransform;
use bevy_window::{PrimaryWindow, Window};
use mw_game_core::exterior::ExteriorCamera;
use sf_console_bevy::{ConsoleOpen, ConsolePlugin, ConsoleSubmit, DevConsole};
use sf_tunables_bevy::sf_tunables::{Def, Lifetime, SetBy, def};
use sf_tunables_bevy::{AnyDef, Tunables, TunablesAppExt, TunablesPlugin, Value};

use super::*;
use crate::perf_panel::PerfFrameFeed;
use crate::perf_panel::graph::FrameSample;
use crate::perf::console_ab_model::{Abort, insert_ledger_line};

const LIVE: Def<f32> = def!(float "test.ab.live" = 1.0).range(0.0, 100.0);
const RESTART: Def<bool> = def!(bool "test.ab.restart" = false).lifetime(Lifetime::Restart);
const BAKE: Def<bool> = def!(bool "test.ab.bake" = false).lifetime(Lifetime::Bake);
const TEST_TUNABLES: &[&dyn AnyDef] = &[&LIVE, &RESTART, &BAKE];

/// A temp folder per test, removed at the end.
struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("console_ab_{name}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

const LEDGER: &str = "# Perf ledger\n\nintro line\n\n2026-12-01 | older | m | v | s\n2026-11-30 | oldest | m | v | s\n";

fn app(ledger: &std::path::Path) -> App {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), bevy_time::TimePlugin, TunablesPlugin, ConsolePlugin))
        .register_tunables(switch_probe::TUNABLES)
        .register_tunables(TEST_TUNABLES)
        .init_resource::<PerfFrameFeed>()
        .add_plugins(ConsoleAbPlugin);
    app.world_mut().resource_mut::<ConsoleAb>().ledger = LedgerTarget::Path(ledger.to_owned());
    // A short run: 0.5 s phases, 0.1 s settle.
    let id_set = |app: &mut App, name: &str, v: f32| {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let id = t.id(name).unwrap();
        t.0.set_by(id, Value::Float(f64::from(v)), SetBy::Code).unwrap();
    };
    id_set(&mut app, "diag.ab.phase_s", 0.5);
    id_set(&mut app, "diag.switch.settle_s", 0.1);
    app.update();
    app
}

fn live(app: &App) -> f64 {
    let t = app.world().resource::<Tunables>();
    t.get(t.id("test.ab.live").unwrap()).as_float().unwrap()
}

fn layer(app: &App) -> Option<Value> {
    let t = app.world().resource::<Tunables>();
    t.var(t.id("test.ab.live").unwrap()).layer(SetBy::Console).cloned()
}

fn running(app: &App) -> bool {
    app.world().resource::<ConsoleAb>().wants_gauges()
}

/// The command as the console runs it: the store out of the world.
fn console_command(app: &mut App, kind: Kind, name: &str, values: &str, pairs: &str) -> Result<String, String> {
    app.world_mut().resource_scope(|world, mut t: Mut<Tunables>| command(world, &mut t.0, kind, name, values, pairs))
}

fn stop_run(app: &mut App) -> String {
    app.world_mut().resource_scope(|world, mut t: Mut<Tunables>| stop(world, &mut t.0))
}

fn ab(app: &mut App, name: &str, values: &str, pairs: &str) -> Result<String, String> {
    console_command(app, Kind::Ab, name, values, pairs)
}

/// One frame of `ms` (main, render, GPU ms under it) with the value's cost added: `cost_per_unit`
/// ms for each unit of `test.ab.live`.
fn frame(app: &mut App, cost_per_unit: f32) {
    let ms = 10.0 + cost_per_unit * live(app) as f32;
    app.world_mut().resource_mut::<PerfFrameFeed>().0 =
        Some(FrameSample { frame_ms: ms, main_ms: Some(ms - 1.0), render_ms: Some(ms - 2.0), gpu_ms: Some(ms - 3.0), ..Default::default() });
    app.update();
}

fn run_to_end(app: &mut App, cost: f32) {
    for _ in 0..400 {
        if !running(app) {
            return;
        }
        frame(app, cost);
    }
    panic!("the run did not end");
}

fn last(app: &App) -> String {
    app.world().resource::<ConsoleAb>().last.join("\n")
}

fn camera(app: &mut App) -> Entity {
    app.world_mut().spawn((ExteriorCamera, GlobalTransform::default())).id()
}

#[test]
fn refusals_name_the_reason() {
    let t = Temp::new("refuse");
    let mut app = app(&t.0.join("perf.md"));
    assert!(ab(&mut app, "no.such", "1,2", "").unwrap_err().contains("no such tunable"));
    assert!(ab(&mut app, "test.ab.restart", "false,true", "").unwrap_err().contains("not live"));
    assert!(ab(&mut app, "test.ab.bake", "false,true", "").unwrap_err().contains("not live"));
    assert!(ab(&mut app, "test.ab.live", "1,banana", "").unwrap_err().contains("banana"));
    assert!(ab(&mut app, "test.ab.live", "1,200", "").is_err(), "out of range");
    assert!(ab(&mut app, "test.ab.live", "1,2,3", "").unwrap_err().contains("exactly two"));
    assert!(ab(&mut app, "test.ab.live", "1", "").is_err());
    assert!(ab(&mut app, "test.ab.live", "1,2", "x").unwrap_err().contains("whole number"));
    assert!(ab(&mut app, "test.ab.live", "1,1", "").is_err(), "A equals B");
    assert!(console_command(&mut app, Kind::Sweep, "test.ab.live", "1", "").is_err());
    assert!(console_command(&mut app, Kind::Ab, "", "", "").unwrap_err().contains("usage"));
    assert!(!running(&app), "a refusal queues nothing");
    assert_eq!(live(&app), 1.0);
    assert!(layer(&app).is_none());
}

#[test]
fn a_second_run_is_refused_and_stop_cancels() {
    let t = Temp::new("busy");
    let mut app = app(&t.0.join("perf.md"));
    ab(&mut app, "test.ab.live", "1,2", "1").unwrap();
    assert!(ab(&mut app, "test.ab.live", "1,2", "1").unwrap_err().contains("still goes on"));
    assert_eq!(stop_run(&mut app), "test.ab.live: stopped, value restored");
    assert_eq!(stop_run(&mut app), "no ab or sweep is running");
}

#[test]
fn a_synthetic_stream_gives_the_known_delta_and_a_ledger_line() {
    let t = Temp::new("delta");
    let ledger = t.0.join("perf.md");
    std::fs::write(&ledger, LEDGER).unwrap();
    let mut app = app(&ledger);
    camera(&mut app);
    let line = ab(&mut app, "test.ab.live", "1,2", "2").unwrap();
    assert!(line.contains("starts when the console is closed"), "{line}");
    assert!(running(&app));
    run_to_end(&mut app, 2.5);
    let text = last(&app);
    // B (2.0) costs 2.5 ms more per unit than A (1.0): a delta of +2.50.
    assert!(text.contains("frame  A 12.50 -> B 15.00 ms  d +2.50 ms"), "{text}");
    assert!(text.contains("GPU    A 9.50 -> B 12.00 ms  d +2.50"), "{text}");
    assert!(text.contains("verdict: B slower"), "{text}");
    assert_eq!(live(&app), 1.0, "the default is back");
    assert!(layer(&app).is_none(), "the console layer is peeled");
    let file = std::fs::read_to_string(&ledger).unwrap();
    let lines: Vec<&str> = file.lines().collect();
    let at = lines.iter().position(|l| l.contains("console `ab test.ab.live 1,2`")).expect("the ledger line");
    assert_eq!(lines[at + 1], "2026-12-01 | older | m | v | s", "newest first, before the older entries");
    assert!(lines[at].contains("+2.50"), "{}", lines[at]);
    // What it ran at: window, upscaler, build, power. A test world has no window or battery reading: "?".
    assert!(lines[at].contains("window ?, ?, dev build, ?, tree test"), "{}", lines[at]);
    assert_eq!(file.matches("console `ab test.ab.live").count(), 1);
}

/// A submitted line, as the console and BRP send it (first live run, 2026-12-21: "no tunable store
/// this run", the store being out of the world while a command runs).
#[test]
fn lines_through_the_real_console_start_and_stop_a_run() {
    let t = Temp::new("console");
    let mut app = app(&t.0.join("perf.md"));
    let submit = |app: &mut App, line: &str| {
        app.world_mut().write_message(ConsoleSubmit::exec(line));
        app.update();
        app.world().resource::<DevConsole>().log().lines().map(|l| l.text.clone()).collect::<Vec<_>>().join("\n")
    };
    for start in ["ab test.ab.live 1,2 1", "sweep test.ab.live 1,2,4"] {
        let log = submit(&mut app, start);
        assert!(running(&app), "{start}: {log}");
        for _ in 0..3 {
            frame(&mut app, 1.0);
        }
        assert!(layer(&app).is_some(), "{start}: the first value is set");
        let log = submit(&mut app, "ab stop");
        assert!(log.contains("stopped, value restored"), "{log}");
        assert!(!running(&app) && layer(&app).is_none(), "{start}: {log}");
    }
}

#[test]
fn a_sweep_reports_each_value_against_the_first() {
    let t = Temp::new("sweep");
    let ledger = t.0.join("perf.md");
    std::fs::write(&ledger, LEDGER).unwrap();
    let mut app = app(&ledger);
    console_command(&mut app, Kind::Sweep, "test.ab.live", "1,2,4", "").unwrap();
    run_to_end(&mut app, 1.0);
    let text = last(&app);
    assert!(text.contains("2: frame d +1.00 ms"), "{text}");
    assert!(text.contains("4: frame d +3.00 ms"), "{text}");
    assert_eq!(live(&app), 1.0);
    assert!(std::fs::read_to_string(&ledger).unwrap().contains("console `sweep test.ab.live 1,2,4`"));
}

#[test]
fn the_sessions_own_console_value_comes_back_on_the_normal_end() {
    let t = Temp::new("own");
    let mut app = app(&t.0.join("perf.md"));
    {
        let mut tun = app.world_mut().resource_mut::<Tunables>();
        let id = tun.id("test.ab.live").unwrap();
        tun.0.set_by(id, Value::Float(7.0), SetBy::Console).unwrap();
    }
    ab(&mut app, "test.ab.live", "1,2", "1").unwrap();
    run_to_end(&mut app, 0.5);
    assert_eq!(live(&app), 7.0);
    assert_eq!(layer(&app), Some(Value::Float(7.0)));
    assert!(last(&app).contains("verdict"));
}

/// Starts a run, lets it run `warm` frames, calls `abort`, and checks: the value is back, the
/// result says why, there is no number and no ledger line.
fn aborted(name: &str, own: Option<f64>, warm: usize, abort: impl FnOnce(&mut App), why: &str) {
    let t = Temp::new(name);
    let ledger = t.0.join("perf.md");
    std::fs::write(&ledger, LEDGER).unwrap();
    let mut app = app(&ledger);
    if let Some(v) = own {
        let mut tun = app.world_mut().resource_mut::<Tunables>();
        let id = tun.id("test.ab.live").unwrap();
        tun.0.set_by(id, Value::Float(v), SetBy::Console).unwrap();
    }
    ab(&mut app, "test.ab.live", "3,9", "3").unwrap();
    for _ in 0..warm {
        frame(&mut app, 1.0);
    }
    assert!(running(&app), "still running before the abort");
    assert!(warm == 0 || [3.0, 9.0].contains(&live(&app)), "the run's values are set");
    abort(&mut app);
    for _ in 0..3 {
        frame(&mut app, 1.0);
    }
    assert!(!running(&app), "{name}: the run ended");
    let text = last(&app);
    assert!(text.contains(why), "{name}: {text}");
    assert!(text.contains("no number"), "{name}: {text}");
    assert!(!text.contains("verdict"), "{name}: {text}");
    match own {
        Some(v) => assert_eq!(layer(&app), Some(Value::Float(v)), "{name}: own value back"),
        None => assert!(layer(&app).is_none(), "{name}: layer peeled"),
    }
    assert_eq!(live(&app), own.unwrap_or(1.0), "{name}");
    assert_eq!(std::fs::read_to_string(&ledger).unwrap(), LEDGER, "{name}: no ledger line");
}

#[test]
fn every_abort_restores_the_value_and_reports_no_number() {
    // The camera moved.
    for own in [None, Some(7.0)] {
        aborted(
            "moved",
            own,
            8,
            |app| {
                let e = camera(app);
                app.world_mut().entity_mut(e).insert(GlobalTransform::default());
                // The first frame with the camera fixes the reference; move it past `still_m` (0.5).
                frame(app, 1.0);
                app.world_mut().entity_mut(e).insert(GlobalTransform::from_translation(bevy_math::Vec3::new(5.0, 0.0, 0.0)));
            },
            "moved",
        );
        aborted(
            "unfocused",
            own,
            8,
            |app| {
                app.world_mut().spawn((Window { focused: false, ..Default::default() }, PrimaryWindow));
            },
            "unfocused",
        );
        aborted("cancelled", own, 8, |app| drop(stop_run(app)), "cancelled");
        aborted("reopened", own, 8, |app| app.world_mut().resource_mut::<ConsoleOpen>().0 = true, "console was opened again");
    }
}

/// `diag.ab.moving`: a run in a fight or on a walk ends with a number, and both places say that the camera moved.
#[test]
fn a_free_camera_gives_a_number_that_says_it_moved() {
    let t = Temp::new("free");
    let ledger = t.0.join("perf.md");
    std::fs::write(&ledger, LEDGER).unwrap();
    let mut app = app(&ledger);
    {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let id = t.id("diag.ab.moving").unwrap();
        t.0.set_by(id, Value::Bool(true), SetBy::Code).unwrap();
    }
    let e = camera(&mut app);
    app.world_mut().entity_mut(e).insert(GlobalTransform::default());
    let line = ab(&mut app, "test.ab.live", "1,2", "2").unwrap();
    assert!(line.contains("the camera may move"), "{line}");
    for _ in 0..8 {
        frame(&mut app, 2.5);
    }
    app.world_mut().entity_mut(e).insert(GlobalTransform::from_translation(bevy_math::Vec3::new(5.0, 0.0, 0.0)));
    run_to_end(&mut app, 2.5);
    let text = last(&app);
    assert!(text.contains("d +2.50 ms") && text.contains("verdict: B slower"), "{text}");
    assert!(text.contains("camera free, went up to 5.0 m"), "{text}");
    let file = std::fs::read_to_string(&ledger).unwrap();
    assert!(file.lines().any(|l| l.contains("console `ab test.ab.live 1,2`") && l.contains("camera free, went up to 5.0 m")), "{file}");
}

#[test]
fn a_queue_waits_for_the_console_to_close_and_gives_up() {
    let t = Temp::new("wait");
    let mut app = app(&t.0.join("perf.md"));
    app.world_mut().resource_mut::<ConsoleOpen>().0 = true;
    ab(&mut app, "test.ab.live", "1,2", "1").unwrap();
    for _ in 0..5 {
        frame(&mut app, 1.0);
    }
    assert!(running(&app), "queued while the console is open");
    assert_eq!(live(&app), 1.0, "nothing set before the run starts");
    // The wait counts real time: pretend 30 s went by.
    let mut ab_res = app.world_mut().resource_mut::<ConsoleAb>();
    if let Some(a) = ab_res.active.as_mut() {
        a.stage = Stage::Waiting(30.5);
    }
    frame(&mut app, 1.0);
    assert!(!running(&app));
    assert!(last(&app).contains("console stayed open"), "{}", last(&app));
    assert_eq!(live(&app), 1.0);
}

#[test]
fn the_gauges_are_wanted_while_a_run_is_queued() {
    let t = Temp::new("gauges");
    let mut app = app(&t.0.join("perf.md"));
    assert!(!running(&app));
    ab(&mut app, "test.ab.live", "1,2", "1").unwrap();
    assert!(running(&app));
    stop_run(&mut app);
    assert!(!running(&app));
}

#[test]
fn the_ledger_line_goes_first_among_the_entries_in_either_line_ending() {
    let t = Temp::new("eol");
    for eol in ["\n", "\r\n"] {
        let p = t.0.join("l.md");
        std::fs::write(&p, LEDGER.replace('\n', eol)).unwrap();
        insert_ledger_line(&p, "2026-12-21 | new | m | v | s").unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        let expect = LEDGER.replacen("2026-12-01", "2026-12-21 | new | m | v | s\n2026-12-01", 1).replace('\n', eol);
        assert_eq!(text, expect);
        assert_eq!(text.matches("\r\n").count(), if eol == "\n" { 0 } else { text.matches('\n').count() }, "one line ending throughout");
    }
    // No entries yet: appended, even without a final newline.
    let p = t.0.join("e.md");
    std::fs::write(&p, "# head").unwrap();
    insert_ledger_line(&p, "2026-12-21 | x | m | v | s").unwrap();
    assert_eq!(std::fs::read_to_string(&p).unwrap(), "# head\n2026-12-21 | x | m | v | s\n");
}

#[test]
fn an_abort_names_itself_in_words() {
    assert!(Abort::Moved.text().starts_with("moved"));
    assert!(Abort::Unfocused.text().starts_with("unfocused"));
}

#[test]
fn the_ledger_line_says_what_it_ran_at_and_flags_battery() {
    use crate::perf::console_ab_model::Meta;
    let meta = Meta {
        date: "2026-12-21".to_owned(),
        tree: "abc1234".to_owned(),
        scene: Some("level-village".to_owned()),
        camera: None,
        preset: "high".to_owned(),
        window: Some((2560, 1440)),
        render: Some((1707, 960)),
        upscaler: Some("DLSS quality".to_owned()),
        build: "release",
        on_battery: Some(true),
        moving: None,
    };
    let line = meta.place();
    assert!(line.contains("window 2560x1440, render 1707x960, DLSS quality, release build, battery, tree abc1234"), "{line}");
    assert_eq!(meta.with_notes("B slower".to_owned()), "B slower; on battery: not comparable");
    let same = Meta { render: Some((2560, 1440)), on_battery: Some(false), ..meta };
    let line = same.place();
    assert!(line.contains("window 2560x1440, DLSS quality, release build, mains,"), "{line}");
    assert!(!line.contains("render "), "{line}");
    assert_eq!(same.with_notes("B slower".to_owned()), "B slower");
}
