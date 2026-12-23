//! In-process A/B of a benchmark run (`docs/reviews/bench-method-2026-11-23.md` §3, slice 1): `--ab
//! NAME=A,B` (or the scenario's `ab` field) flips one tunable A B A B ... every `phase_s` seconds of
//! the measurement, at the `CommandLine` layer through the normal tunable store ([`SetTunable`]).
//! The schedule, the per-phase stats and `ab.md` are [`sf_diag::flip_ab`]; `sf_diag_bevy` writes
//! the files at the end. The warm-up runs with A.
//!
//! Live only: a tunable whose lifetime is `restart` or `bake`, a startup-only feature switch, or a
//! switch not built this run is refused before the first frame (exit 2, as a refused `--set`);
//! those take one run per arm (`perf suite --arm`). Standing scenarios only: a path scenario is
//! refused (a phase would have to span whole laps of the path to compare the same views).
//!
//! The flip itself mirrors the switch probe's (`crate::switch_probe` quick A/B: one value away and
//! back at a layer above the defaults), but for any live tunable, on a timed schedule, no panel.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::{error, info};
use sf_diag_bevy::sf_diag::flip_ab::{AbDefaults, AbSchedule, AbSpec, Arm, in_a_row};
use sf_diag_bevy::sf_diag::{Measure, Phase, Scenario};
use sf_diag_bevy::{DiagScenario, DiagSystems};
use sf_tunables_bevy::overrides::parse_set;
use sf_tunables_bevy::sf_tunables::{self, AnyDef, Availability, Def, Lifetime, SetBy, Source, Unit, def};
use sf_tunables_bevy::{FeatureSwitches, SetTunable, TunableId, Tunables, TunablesAppExt, TunablesPlugin};

/// `bench.ab.phase_s`: seconds per A or B phase.
pub const PHASE_S: Def<f32> = def!(float "bench.ab.phase_s" = 3.0)
    .range(0.5, 60.0)
    .unit(Unit::Seconds)
    .help("In-process A/B (--ab): seconds of measurement per A or B phase")
    .source(Source::Guess)
    .lifetime(Lifetime::Restart);

/// `bench.ab.phases`: measured phases per value (one more A+B cycle runs first and is discarded).
pub const PHASES: Def<u32> = def!(count "bench.ab.phases" = 3)
    .range(1, 20)
    .unit(Unit::Count)
    .help("In-process A/B (--ab): measured phases per value; one more A+B cycle runs first and is discarded")
    .source(Source::Guess)
    .lifetime(Lifetime::Restart);

/// `bench.ab.settle_s`: seconds left out at the start of every phase (the flip's compiles, uploads).
pub const SETTLE_S: Def<f32> = def!(float "bench.ab.settle_s" = 0.5)
    .range(0.0, 10.0)
    .unit(Unit::Seconds)
    .help("In-process A/B (--ab): seconds left out at the start of every phase, after the flip")
    .source(Source::Guess)
    .lifetime(Lifetime::Restart);

/// `bench.ab.noise_ms`: a |Δ| under this is noise in `ab.md`.
pub const NOISE_MS: Def<f32> = def!(float "bench.ab.noise_ms" = 0.5)
    .range(0.0, 5.0)
    .unit(Unit::Millis)
    .help("In-process A/B (--ab): a paired frame-time delta smaller than this is noise")
    .source(Source::Measured("docs/ledger: A/B noise floor ~0.5 ms"))
    .lifetime(Lifetime::Restart);

/// This module's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[&PHASE_S, &PHASES, &SETTLE_S, &NOISE_MS];

/// The run's A/B specs, in running order: every `--ab` (they replace the scenario's `ab`), else the
/// scenario's; then the `--ab-phase-s` / `--ab-phases` / `--ab-settle-s` flags on top of each.
pub fn specs(scenario: Option<&AbSpec>, ab: &[String], phase_len_s: Option<f64>, per_value: Option<u32>, settle_s: Option<f64>) -> Result<Vec<AbSpec>, String> {
    let mut specs = if ab.is_empty() { scenario.cloned().into_iter().collect() } else { ab.iter().map(|text| AbSpec::parse(text)).collect::<Result<Vec<_>, _>>()? };
    if specs.is_empty() && (phase_len_s.is_some() || per_value.is_some() || settle_s.is_some()) {
        return Err("--ab-phase-s / --ab-phases / --ab-settle-s need --ab NAME=A,B or a scenario `ab`".to_owned());
    }
    for spec in &mut specs {
        spec.phase_s = phase_len_s.or(spec.phase_s);
        spec.phases = per_value.or(spec.phases);
        spec.settle_s = settle_s.or(spec.settle_s);
    }
    Ok(specs)
}

/// The defaults of what the `specs` leave unset: this module's tunables with the run's `--set` values
/// (checked like the game checks them, in a scratch store), then the schedules, one after another.
pub fn schedules(specs: &[AbSpec], sets: &[String]) -> Result<Vec<AbSchedule>, String> {
    let mut store = sf_tunables::Tunables::default();
    store.register_all(TUNABLES).map_err(|e| e.to_string())?;
    for arg in sets {
        let o = parse_set(arg).map_err(|e| e.to_string())?;
        if let Some(id) = store.id(&o.name) {
            store.set_text_by(id, &o.value, SetBy::CommandLine).map_err(|e| format!("--set {arg}: {e}"))?;
        }
    }
    let read_f = |def: &Def<f32>| store.id_of(def).map(|id| f64::from(store.read(id))).map_err(|e| e.to_string());
    let phases = store.id_of(&PHASES).map(|id| store.read(id)).map_err(|e| e.to_string())?;
    let defaults = AbDefaults { phase_s: read_f(&PHASE_S)?, phases, settle_s: read_f(&SETTLE_S)?, noise_ms: read_f(&NOISE_MS)? };
    in_a_row(specs.iter().map(|spec| AbSchedule::new(spec, defaults)).collect::<Result<Vec<_>, _>>()?)
}

/// Fits `scenario` to its A/Bs: the measured duration becomes all their schedules. Refuses a path
/// scenario and `--bench-seconds` (both would cut the schedule).
pub fn fit_scenario(scenario: &mut Scenario, schedules: &[AbSchedule], bench_seconds: bool) -> Result<(), String> {
    if matches!(scenario.measure, Measure::Path { .. }) {
        return Err(format!(
            "--ab: `{}` is a path scenario; path scenarios are refused for now (a phase would have to span whole laps of the path): use a standing scenario",
            scenario.name
        ));
    }
    if bench_seconds {
        return Err("--ab sets the measured duration (the whole schedule): drop --bench-seconds, or set --ab-phase-s / --ab-phases".to_owned());
    }
    scenario.measure = Measure::Duration { seconds: schedules.last().map_or(0.0, AbSchedule::end_s) };
    Ok(())
}

/// Why tunable `name` can't be A/B'd in one launch, or `None` when it can: a `restart` or `bake`
/// lifetime, a startup-only feature switch (`startup_hint`), a switch not built this run
/// (`not_built`). `live`, `respawn` (new spawns: a blade field toggle respawns its fields) and
/// `recompile` (the first flip compiles: the discarded cycle) take effect in a running game.
pub fn live_refusal(name: &str, lifetime: Lifetime, startup_hint: Option<&str>, not_built: Option<&str>) -> Option<String> {
    live_refusal_as("--ab", name, lifetime, startup_hint, not_built)
}

/// [`live_refusal`] for the command `who` names (`--ab` at start-up, `ab` / `sweep` in the console).
pub fn live_refusal_as(who: &str, name: &str, lifetime: Lifetime, startup_hint: Option<&str>, not_built: Option<&str>) -> Option<String> {
    if matches!(lifetime, Lifetime::Restart | Lifetime::Bake) {
        return Some(format!(
            "{who} {name}: not live: its lifetime is `{}` ({}); A/B it with one run per value (`perf suite --arm`)",
            lifetime.name(),
            lifetime.notice().unwrap_or_default()
        ));
    }
    if let Some(hint) = startup_hint {
        return Some(format!("{who} {name}: its feature switch is startup-only ({hint}); A/B it with one run per value (`perf suite --arm`)"));
    }
    not_built.map(|reason| format!("{who} {name}: its feature switch is not built this run ({reason}): flipping it changes nothing"))
}

/// A layer above `ours` holds the value of `name`: a flip written at `ours` would not show.
/// `ours_label` names the layer in the line.
pub fn layer_refusal(who: &str, name: &str, set_by: SetBy, ours: SetBy, ours_label: &str) -> Option<String> {
    (set_by > ours).then(|| format!("{who} {name}: set by `{}`, above the {ours_label}: the flip would not show", set_by.describe()))
}

/// The checks every live flip shares (start-up `--ab` and the console's `ab` / `sweep`): the store
/// is there, the tunable exists, it is live ([`live_refusal_as`]) and its switch is built. Gives
/// the tunable's id. The store is a parameter: while a console command runs, it is out of the world.
pub(crate) fn check_live(world: &World, tunables: Option<&sf_tunables::Tunables>, who: &str, name: &str) -> Result<TunableId, String> {
    let switch = world.get_resource::<FeatureSwitches>().and_then(|switches| {
        let tunables = tunables?;
        let id = tunables.id(name)?;
        let switch = switches.iter().find(|s| switches.tunable(s.name()) == Some(id))?;
        let not_built = match switches.state(tunables, switch.name()).map(|s| s.availability) {
            Some(Availability::NotBuilt { reason }) => Some(reason.to_string()),
            _ => None,
        };
        Some((switch.startup_hint(), not_built))
    });
    let (hint, not_built) = switch.unwrap_or_default();
    let tunables = tunables.ok_or_else(|| format!("{who}: no tunable store this run"))?;
    let id = tunables.id(name).ok_or_else(|| format!("{who} {name}: no such tunable (`bevyrrowind tunables --md` lists them)"))?;
    match live_refusal_as(who, name, tunables.var(id).meta().lifetime, hint, not_built.as_deref()) {
        Some(why) => Err(why),
        None => Ok(id),
    }
}

/// The flip schedules, each with the value last asked for.
#[derive(Resource, Debug)]
struct FlipAb(Vec<(AbSchedule, Arm)>);

/// Flips each A/B's tunable along its schedule. Add after the run's tunable overrides and the part
/// switches (its `finish` checks the tunable once every plugin registered and marked).
pub struct FlipAbPlugin(pub Vec<AbSchedule>);

impl Plugin for FlipAbPlugin {
    fn build(&self, app: &mut App) {
        // The store's request messages and their `PreUpdate` apply: a benchmark is not interactive,
        // so the console (which brings them in a played run) is not there, and without them
        // `drive`'s `SetTunable` writer fails validation every frame and no flip happens (first
        // real run, 2026-11-23: A vs A).
        if !app.is_plugin_added::<TunablesPlugin>() {
            app.add_plugins(TunablesPlugin);
        }
        app.register_tunables(TUNABLES)
            .insert_resource(FlipAb(self.0.iter().map(|s| (s.clone(), Arm::A)).collect()))
            .add_systems(First, drive.after(DiagSystems::Boundary));
    }

    fn finish(&self, app: &mut App) {
        for schedule in &self.0 {
            if let Err(why) = start(app.world_mut(), schedule) {
                error!("{why}");
                eprintln!("error: {why}");
                sf_diag_bevy::sf_diag::crash::exit(2);
            }
            info!("perf ab: {}", schedule.describe());
        }
    }
}

/// Checks the tunable and both values, then sets A for the warm-up.
fn start(world: &mut World, ab: &AbSchedule) -> Result<(), String> {
    let name = ab.tunable.as_str();
    let id = check_live(world, world.get_resource::<Tunables>().map(|t| &t.0), "--ab", name)?;
    let mut tunables = world.get_resource_mut::<Tunables>().ok_or("--ab: no tunable store this run")?;
    let kind = tunables.var(id).kind().clone();
    let [a, b] = [&ab.a, &ab.b].map(|v| kind.parse(v).map_err(|e| format!("--ab {name}={v}: {e}")));
    let (a, _) = (a?, b?);
    tunables.set_noted(id, a, SetBy::CommandLine, Some("perf ab: A".to_owned())).map_err(|e| format!("--ab {name}: {e}"))?;
    match layer_refusal("--ab", name, tunables.var(id).set_by(), SetBy::CommandLine, "command line") {
        Some(why) => Err(why),
        None => Ok(()),
    }
}

/// `First`, after the scenario advanced: asks for the values of the frame that starts now (A during
/// the warm-up and while another A/B runs), on a change only; it applies in this frame's `PreUpdate`.
#[allow(clippy::needless_pass_by_value, reason = "system parameters")]
fn drive(scenario: Option<Res<DiagScenario>>, mut flip: ResMut<FlipAb>, mut sets: MessageWriter<SetTunable>) {
    let Some(scenario) = scenario else { return };
    let t = match scenario.phase() {
        Phase::Warmup => 0.0,
        Phase::Measure => scenario.measured_s(),
        Phase::Done => return,
    };
    for (s, applied) in &mut flip.0 {
        let arm = s.arm_at(t);
        if arm == *applied {
            continue;
        }
        *applied = arm;
        let phase = s.phase_at(t);
        info!("perf ab: phase {phase} at {t:.2} s: {}={} ({})", s.tunable, s.value(arm), arm.label());
        sets.write(SetTunable::new(s.tunable.clone(), s.value(arm), SetBy::CommandLine).note(format!("perf ab: phase {phase} {}", arm.label())));
    }
}

#[cfg(test)]
#[path = "flip_ab_tests.rs"]
mod tests;
