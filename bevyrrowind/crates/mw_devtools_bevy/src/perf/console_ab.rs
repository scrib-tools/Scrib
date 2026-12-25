//! The console's `ab` and `sweep` (frame-budget spec §5, "Measuring in the running game"): the
//! frame cost of a live setting, measured in the session that is open, no rebuild and no relaunch.
//!
//! - `ab <tunable> <A>,<B> [pairs]`: flips A B A B (`pairs` of them, default `diag.switch.ab_rounds`,
//!   after one discarded cycle), prints B - A.
//! - `sweep <tunable> <v1>,<v2>,...`: holds each value for one phase, prints each against the first.
//! - `ab stop` / `sweep stop`: cancels the run and puts the value back.
//!
//! A value with commas is written `a|b` instead of `a,b`. The phase length is `diag.ab.phase_s`, the
//! settle `diag.switch.settle_s`, the noise line `diag.switch.noise_ms`, the camera limits
//! `diag.switch.still_m` / `still_deg`; `diag.ab.moving` lets the camera move (a fight, a walk), and
//! the result then says so.
//!
//! How it runs: the command only checks and queues; the run starts on the first frame after the
//! console is closed (an open console draws its overlay and frees the cursor: those frames are not
//! the game's) that has a frame sample, so the F3 gauges are kept running for the run
//! ([`ConsoleAb::wants_gauges`], read by the switch probe's demand). Frames come from the F3 feed
//! ([`PerfFrameFeed`]: frame, main, render and GPU ms), the per-pass GPU times from the
//! `render/<pass>/elapsed_gpu` diagnostics. The value is set at the console layer; the run puts
//! the layer back as it was, at the end or on any abort (camera moved, window unfocused, `stop`,
//! the console opened again, no samples). The pure rules and the text are [`super::console_ab_model`].
//!
//! Refused: an unknown tunable, a value that does not parse, a `restart` / `bake` lifetime, a
//! start-up-only or not-built switch, another run (or the Features panel's quick A/B), a
//! benchmark run (it owns the counters).

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use bevy_app::prelude::*;
use bevy_camera::{Camera, MainPassResolutionOverride};
use bevy_diagnostic::DiagnosticsStore;
use bevy_ecs::prelude::*;
use bevy_log::info;
use bevy_math::EulerRot;
use bevy_time::{Real, Time};
use bevy_transform::components::GlobalTransform;
use bevy_window::{PrimaryWindow, Window};
use mw_game_core::exterior::ExteriorCamera;
use sf_console_bevy::sf_console::{ArgKind, CommandSpec, Param};
use sf_console_bevy::{ConsoleAppExt, ConsoleOpen, DevConsole};
use sf_diag_bevy::DiagScenario;
use sf_sky_bevy::sf_sky::Upscaling;
use sf_sky_bevy::ActiveUpscaling;
use sf_diag_bevy::sf_diag::flip_ab::{AbDefaults, AbSchedule, AbSpec};
use sf_diag_bevy::sf_diag::sweep::SweepSchedule;
use sf_tunables_bevy::sf_tunables::{self, Def, Source, Unit, def};
use sf_tunables_bevy::{AnyDef, SetBy, TunableId, TunableSystems, Tunables, TunablesAppExt, Value};

use super::console_ab_model::{Abort, Frame, Meta, Outcome, Plan, Pose, Run, Still, civil_date, find_ledger, insert_ledger_line, split_values};
use super::flip_ab::{check_live, layer_refusal};
use crate::perf_panel::PerfFrameFeed;
use crate::perf_panel::graph::FrameSample;
use crate::perf_panel_model::gpu_span;
use crate::switch_probe::{self, QuickAb};

/// `diag.ab.phase_s`: seconds per phase of the console `ab` / `sweep`.
pub const PHASE_S: Def<f32> = def!(float "diag.ab.phase_s" = 3.0)
    .range(0.5, 60.0)
    .unit(Unit::Seconds)
    .help("Console ab / sweep: seconds each value is held (the settle at its start is left out); longer = steadier, slower")
    .source(Source::Guess);

/// `diag.ab.wait_s`: how long a queued run waits for its first frames.
pub const WAIT_S: Def<f32> = def!(float "diag.ab.wait_s" = 30.0)
    .range(1.0, 300.0)
    .unit(Unit::Seconds)
    .help("Console ab / sweep: seconds a queued run waits for the console to close and the first frame sample before it gives up")
    .source(Source::Guess);

/// `diag.ab.moving`: a run goes on while the camera moves.
pub const MOVING: Def<bool> = def!(bool "diag.ab.moving" = false)
    .help("Console ab / sweep: measure while the camera moves (a fight, a walk); the result says how far it went. Off: a camera that moves ends the run")
    .source(Source::Guess);

/// This module's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[&PHASE_S, &WAIT_S, &MOVING];

/// Where the ledger line goes.
#[derive(Clone, Debug, Default)]
pub enum LedgerTarget {
    /// `docs/ledger/perf.md` found from the working folder or the exe's (in a test: not found).
    #[default]
    Auto,
    /// This file (tests).
    Path(PathBuf),
}

#[derive(Debug)]
enum Stage {
    /// Waiting for the console to close and a first frame sample (seconds waited).
    Waiting(f64),
    Running,
}

#[derive(Debug)]
struct Active {
    id: TunableId,
    /// The parsed value of each [`Plan::values`] entry.
    values: Vec<Value>,
    /// The console layer before the run: its value, or none (the value came from below).
    restore: Option<Value>,
    stage: Stage,
    run: Run,
}

/// The run in progress, and the last result's lines.
#[derive(Resource, Debug, Default)]
pub struct ConsoleAb {
    active: Option<Active>,
    /// The lines of the last finished or stopped run.
    pub last: Vec<String>,
    pub ledger: LedgerTarget,
}

impl ConsoleAb {
    /// The tunable being measured and its progress (measured s, total s), once running.
    pub fn running(&self) -> Option<(&str, (f64, f64))> {
        self.active.as_ref().map(|a| (a.run.plan().tunable(), a.run.progress()))
    }

    /// A run is queued or running: the F3 gauges must run (the switch probe sets the demand).
    pub fn wants_gauges(&self) -> bool {
        self.active.is_some()
    }
}

/// Adds the commands, the run's system and its tunables; after the console wiring.
pub struct ConsoleAbPlugin;

impl Plugin for ConsoleAbPlugin {
    fn build(&self, app: &mut App) {
        app.register_tunables(TUNABLES).init_resource::<ConsoleAb>().add_systems(
            PreUpdate,
            // The feed is read before the probe takes it, after this frame's tunable requests apply.
            drive.after(TunableSystems::Apply).before(switch_probe::probe),
        );
        if app.world().contains_resource::<DevConsole>() {
            app.add_console_command(
                CommandSpec::new("ab")
                    .help("Frame cost of a live setting, A B A B: `ab <tunable> <A>,<B> [pairs]` (a value with commas: `a|b`); `ab stop` cancels")
                    .param(Param::new("tunable", ArgKind::Str).optional())
                    .param(Param::new("values", ArgKind::Str).optional())
                    .param(Param::new("pairs", ArgKind::Str).optional()),
                |inv| {
                    let arg = |n: &str| inv.args.str(n).unwrap_or_default().trim().to_owned();
                    let line = command(inv.ctx, inv.vars, Kind::Ab, &arg("tunable"), &arg("values"), &arg("pairs"))?;
                    inv.log.info(&line);
                    Ok(())
                },
            );
            app.add_console_command(
                CommandSpec::new("sweep")
                    .help("Frame cost of a live setting over several values, each against the first: `sweep <tunable> <v1>,<v2>,...`; `sweep stop` cancels")
                    .param(Param::new("tunable", ArgKind::Str).optional())
                    .param(Param::new("values", ArgKind::Str).optional()),
                |inv| {
                    let arg = |n: &str| inv.args.str(n).unwrap_or_default().trim().to_owned();
                    let line = command(inv.ctx, inv.vars, Kind::Sweep, &arg("tunable"), &arg("values"), "")?;
                    inv.log.info(&line);
                    Ok(())
                },
            );
        }
    }
}

/// Which command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ab,
    Sweep,
}

impl Kind {
    fn who(self) -> &'static str {
        match self {
            Self::Ab => "ab",
            Self::Sweep => "sweep",
        }
    }
}

/// The console line of `ab` / `sweep`: `stop`, or a start (the answer line, or why not). `vars` is
/// the tunable store: the console holds it while a command runs, so it is not in `world`.
pub fn command(world: &mut World, vars: &mut sf_tunables::Tunables, kind: Kind, tunable: &str, values: &str, pairs: &str) -> Result<String, String> {
    let who = kind.who();
    if tunable == "stop" {
        return Ok(stop(world, vars));
    }
    if tunable.is_empty() || values.is_empty() {
        return Err(match kind {
            Kind::Ab => "usage: ab <tunable> <A>,<B> [pairs] | ab stop".to_owned(),
            Kind::Sweep => "usage: sweep <tunable> <v1>,<v2>,... | sweep stop".to_owned(),
        });
    }
    let pairs = if pairs.is_empty() {
        None
    } else {
        Some(pairs.parse::<u32>().map_err(|_| format!("{who} {tunable}: pairs {pairs:?} is not a whole number"))?)
    };
    begin(world, vars, kind, tunable, &split_values(values), pairs)
}

/// Cancels a queued or running run: the value goes back.
pub fn stop(world: &mut World, vars: &mut sf_tunables::Tunables) -> String {
    let Some(active) = world.resource_mut::<ConsoleAb>().active.take() else {
        return "no ab or sweep is running".to_owned();
    };
    let name = active.run.plan().tunable().to_owned();
    restore_layer(vars, active.id, active.restore.clone());
    let lines = finish_active(world, &active, &Outcome::Aborted(Abort::Cancelled));
    world.resource_mut::<ConsoleAb>().last = lines;
    format!("{name}: stopped, value restored")
}

/// Checks everything and queues the run; it starts when the console is closed.
pub fn begin(world: &mut World, tunables: &sf_tunables::Tunables, kind: Kind, name: &str, values: &[String], pairs: Option<u32>) -> Result<String, String> {
    let who = kind.who();
    let Some(ab) = world.get_resource::<ConsoleAb>() else { return Err(format!("{who}: not available in this run")) };
    if let Some((busy, _)) = ab.running() {
        return Err(format!("{who} {name}: the run of {busy} still goes on (`{who} stop` cancels it)"));
    }
    if let Some((busy, _)) = world.get_resource::<QuickAb>().and_then(QuickAb::running) {
        return Err(format!("{who} {name}: the Features panel's A/B of {busy} runs"));
    }
    if world.contains_resource::<DiagScenario>() {
        return Err(format!("{who} {name}: a benchmark run owns the counters; use `--ab` / `perf suite` there"));
    }
    let id = check_live(world, Some(tunables), who, name)?;
    let var = tunables.var(id);
    let parsed = values
        .iter()
        .map(|v| var.kind().parse(v).map_err(|e| format!("{who} {name}: value {v:?}: {e}")))
        .collect::<Result<Vec<Value>, String>>()?;
    if let Some(why) = layer_refusal(who, name, var.set_by(), SetBy::Console, "console layer") {
        return Err(why);
    }
    let restore = (var.set_by() == SetBy::Console).then(|| var.value().clone());
    let read = |def: &Def<f32>| tunables.id_of(def).map(|i| tunables.read(i)).map_err(|e| format!("{who}: {e}"));
    let phase_s = f64::from(read(&PHASE_S)?);
    let settle_s = f64::from(read(&switch_probe::SETTLE_S)?);
    let noise_ms = f64::from(read(&switch_probe::NOISE_MS)?);
    let free = tunables.id_of(&MOVING).map(|i| tunables.read(i)).map_err(|e| format!("{who}: {e}"))?;
    let still = Still { m: read(&switch_probe::STILL_M)?, deg: read(&switch_probe::STILL_DEG)?, free };
    let plan = match kind {
        Kind::Ab => {
            let [a, b] = values else {
                return Err(format!("{who} {name}: needs exactly two values A,B (a value with commas: `a|b`), got {}", values.len()));
            };
            let pairs = match pairs {
                Some(p) => p,
                None => tunables.id_of(&switch_probe::AB_ROUNDS).map(|i| tunables.read(i)).map_err(|e| format!("{who}: {e}"))?,
            };
            let spec = AbSpec { tunable: name.to_owned(), a: a.clone(), b: b.clone(), phase_s: Some(phase_s), phases: Some(pairs), settle_s: Some(settle_s) };
            let defaults = AbDefaults { phase_s, phases: pairs, settle_s, noise_ms };
            Plan::Ab(AbSchedule::new(&spec, defaults)?)
        }
        Kind::Sweep => Plan::Sweep(SweepSchedule::new(name, values, phase_s, settle_s, noise_ms)?),
    };
    let total = plan.total_s();
    let plan_text = plan.describe();
    world.resource_mut::<ConsoleAb>().active =
        Some(Active { id, values: parsed, restore, stage: Stage::Waiting(0.0), run: Run::new(plan, still) });
    Ok(format!("{plan_text}: starts when the console is closed, {total:.0} s; {}, keep the window focused; `{who} stop` cancels", if free { "the camera may move" } else { "stand still" }))
}

/// Puts the console layer back as it was before the run.
pub fn restore_layer(tunables: &mut sf_tunables::Tunables, id: TunableId, previous: Option<Value>) {
    match previous {
        Some(value) => {
            if let Err(e) = tunables.set_noted(id, value, SetBy::Console, Some("ab restore".to_owned())) {
                info!("ab restore: {e}");
            }
        }
        None => {
            tunables.clear(id, SetBy::Console);
        }
    }
}

/// Reports the end of `active` (its value already back): the result as lines, the ledger line. The lines.
fn finish_active(world: &mut World, active: &Active, outcome: &Outcome) -> Vec<String> {
    let plan = active.run.plan();
    let mut lines = match outcome {
        Outcome::Done(m) => m.lines(),
        Outcome::Aborted(why) => vec![format!("{}: {}", plan.describe(), why.text())],
    };
    if let Outcome::Done(m) = outcome {
        let meta = Meta { moving: active.run.moving_note(), ..collect_meta(world) };
        lines.extend(meta.moving.clone());
        lines.push(write_ledger(&world.resource::<ConsoleAb>().ledger.clone(), &m.ledger_line(&meta)));
    }
    log_lines(world, &lines);
    lines
}

fn log_lines(world: &mut World, lines: &[String]) {
    for line in lines {
        info!("{line}");
    }
    if let Some(mut console) = world.get_resource_mut::<DevConsole>() {
        for line in lines {
            console.0.log_mut().info(line);
        }
    }
}

fn write_ledger(target: &LedgerTarget, line: &str) -> String {
    let path = match target {
        LedgerTarget::Path(p) => Some(p.clone()),
        LedgerTarget::Auto if cfg!(test) => None,
        LedgerTarget::Auto => {
            let starts: Vec<PathBuf> = [std::env::current_dir().ok(), std::env::current_exe().ok().and_then(|e| e.parent().map(ToOwned::to_owned))].into_iter().flatten().collect();
            find_ledger(&starts)
        }
    };
    match path {
        Some(p) => match insert_ledger_line(&p, line) {
            Ok(()) => format!("ledger: one line added to {}", p.display()),
            Err(e) => format!("ledger: not written ({e}); the line was: {line}"),
        },
        None => format!("ledger: docs/ledger/perf.md not found from the working folder or the exe (an installed copy?): nothing written; the line was: {line}"),
    }
}

fn collect_meta(world: &mut World) -> Meta {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let camera = world.query_filtered::<&GlobalTransform, With<ExteriorCamera>>().iter(world).next().map(|g| {
        let (_, rot, pos) = g.to_scale_rotation_translation();
        let (yaw, _, _) = rot.to_euler(EulerRot::YXZ);
        format!("{:.0} {:.0} {:.0} yaw {:.0}", pos.x, pos.y, pos.z, yaw.to_degrees())
    });
    let preset = world.get_resource::<Tunables>().and_then(|t| t.id("sf.graphics_preset").map(|id| t.get(id).to_string())).unwrap_or_else(|| "preset unknown".to_owned());
    let window = world.query_filtered::<&Window, With<PrimaryWindow>>().iter(world).next().map(|w| (w.physical_width(), w.physical_height()));
    // The main view's render size: the upscaler's override, else the camera's target.
    let render = world
        .query_filtered::<(&Camera, Option<&MainPassResolutionOverride>), With<ExteriorCamera>>()
        .iter(world)
        .next()
        .and_then(|(c, o)| o.map(|o| (o.0.x, o.0.y)).or_else(|| c.physical_target_size().map(|s| (s.x, s.y))));
    let upscaler = world.get_resource::<ActiveUpscaling>().map(|a| match a.0 {
        Upscaling::Off => "MSAA".to_owned(),
        Upscaling::Taa => "TAA".to_owned(),
        Upscaling::Dlss(q) => format!("DLSS {}", q.name()),
    });
    Meta {
        date: civil_date(secs),
        tree: tree_label(),
        scene: mw_game_core::scenes::active().map(|s| s.name.clone()),
        camera,
        preset,
        window,
        render,
        upscaler,
        build: super::build_label(),
        on_battery: if cfg!(test) { None } else { super::machine::read_on_battery() },
        moving: None,
    }
}

/// `<short commit>` plus `+dirty N` (tracked files changed) of the folder the game runs from.
fn tree_label() -> String {
    if cfg!(test) {
        return "test".to_owned();
    }
    let git = |args: &[&str]| {
        std::process::Command::new("git").args(args).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
    };
    let Some(head) = git(&["rev-parse", "--short", "HEAD"]) else { return "no git".to_owned() };
    match git(&["status", "--porcelain", "--untracked-files=no"]).map(|s| s.lines().filter(|l| !l.trim().is_empty()).count()) {
        Some(n) if n > 0 => format!("{head}+dirty {n}"),
        _ => head,
    }
}

/// Sets the value at the console layer, with a note for the dump.
fn apply(world: &mut World, id: TunableId, value: Value, note: &str) {
    if let Err(e) = world.resource_mut::<Tunables>().set_noted(id, value, SetBy::Console, Some(note.to_owned())) {
        info!("{note}: {e}");
    }
}

/// One frame of the run: the feed's times, the pass timings, the camera, the focus.
fn collect_frame(world: &mut World, s: &FrameSample) -> Frame {
    let passes = world
        .get_resource::<DiagnosticsStore>()
        .map(|store| store.iter().filter_map(|d| Some((gpu_span(d.path().as_str())?.to_owned(), d.measurement()?.value))).collect())
        .unwrap_or_default();
    let pose = world.query_filtered::<&GlobalTransform, With<ExteriorCamera>>().iter(world).next().map(|g| {
        let (_, rotation, translation) = g.to_scale_rotation_translation();
        Pose { translation, rotation }
    });
    // No window (a headless run) is a focused one.
    let focused = world.query_filtered::<&Window, With<PrimaryWindow>>().iter(world).next().is_none_or(|w| w.focused);
    let ms = |v: Option<f32>| v.map(f64::from);
    Frame { frame_ms: f64::from(s.frame_ms), main_ms: ms(s.main_ms), render_ms: ms(s.render_ms), gpu_ms: ms(s.gpu_ms), passes, pose, focused }
}

/// One frame of the queue or the run: the outcome when it ends.
fn step(world: &mut World, active: &mut Active, open: bool, delta_s: f64, wait_s: f64, sample: Option<FrameSample>) -> Option<Outcome> {
    match active.stage {
        Stage::Waiting(waited) => {
            let waited = waited + delta_s;
            if waited > wait_s {
                let why = if open { "the console stayed open" } else { "no frame samples (the F3 gauges did not run)" };
                return Some(Outcome::Aborted(Abort::Other(format!("waited {wait_s:.0} s: {why}"))));
            }
            active.stage = Stage::Waiting(waited);
            if !open && sample.is_some() {
                active.stage = Stage::Running;
                // Value A is set now; the frames from the next one count.
                let first = active.values[0].clone();
                apply(world, active.id, first, "ab: first value");
            }
            None
        }
        Stage::Running => {
            if open {
                return Some(Outcome::Aborted(Abort::Other("the console was opened again".to_owned())));
            }
            let frame = collect_frame(world, &sample?);
            let step = active.run.push(&frame);
            if let Some(value) = step.set.and_then(|i| active.values.get(i).cloned()) {
                apply(world, active.id, value, "ab: next value");
            }
            step.done
        }
    }
}

/// `PreUpdate`: waits for the console to close, then feeds the frames, sets the values and ends.
fn drive(world: &mut World) {
    let Some(mut active) = world.resource_mut::<ConsoleAb>().active.take() else { return };
    let open = world.get_resource::<ConsoleOpen>().is_some_and(|o| o.0);
    let delta_s = world.get_resource::<Time<Real>>().map_or(0.0, Time::delta_secs_f64);
    let wait_s = {
        let t = world.resource::<Tunables>();
        t.id_of(&WAIT_S).map_or(30.0, |i| f64::from(t.read(i)))
    };
    let sample = world.get_resource::<PerfFrameFeed>().and_then(|f| f.0);
    match step(world, &mut active, open, delta_s, wait_s, sample) {
        Some(outcome) => {
            restore_layer(&mut world.resource_mut::<Tunables>().0, active.id, active.restore.clone());
            let lines = finish_active(world, &active, &outcome);
            world.resource_mut::<ConsoleAb>().last = lines;
        }
        None => world.resource_mut::<ConsoleAb>().active = Some(active),
    }
}

#[cfg(test)]
#[path = "console_ab_tests.rs"]
mod tests;
