//! Which executor runs each main-loop schedule (perf pass 2026-12-06).
//!
//! Bevy gives every schedule its multithreaded executor, except the loop schedules it runs one by
//! one (`Main`, `FixedMain`, `RunFixedMainLoop` use `SingleThreadedExecutor`, `bevy_app`
//! `main_schedule.rs:315-319`). The multithreaded executor hands each system to a worker as a task
//! and runs its bookkeeping (`multithreaded executor` spans) after each completion; for a schedule of
//! hundreds of systems that mostly find nothing to do, that bookkeeping and the hand-offs cost more
//! than the systems. Bevy documents the single-threaded executor for exactly that case ("just
//! trying minimize overhead", `bevy_ecs` `schedule/executor/single_threaded.rs:28`): it runs the
//! systems in their topological order on the calling thread. Systems still use the task pools
//! inside (`par_iter`), so only parallelism *between* systems is given up.
//!
//! Trace of `balmora_walk` (2026-12-06, traced build): `Update` ran ~420 systems per frame with no
//! system running for 46 % of its wall time and two or more for 16 %; `PostUpdate` ~460 systems,
//! none running 19 %, two or more 22 %. Each schedule's switch below is live, so one launch A/Bs it.
//!
//! `FixedUpdate` and `Update` are on (2026-12-23, `docs/ledger/perf.md`: 0.5 and 0.45 ms less per frame, both runs):
//! hundreds of tiny systems. `PostUpdate` is off: its few large parallel loops lost 0.5 ms.

use bevy_app::{App, First, FixedUpdate, Plugin, PostUpdate, PreUpdate, Update};
use bevy_ecs::intern::Interned;
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::{MultiThreadedExecutor, ScheduleLabel, SingleThreadedExecutor};
use sf_tunables::{AnyDef, Def, Source, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::rest::{self, IdleRest};

const SOURCE: Source = Source::BevyDefault(
    "bevy_ecs SingleThreadedExecutor: 'trying minimize overhead'; bevy_app runs Main/FixedMain single-threaded",
);

/// `app.executor.single.pre_update`: `PreUpdate` on the single-threaded executor.
pub const PRE_UPDATE: Def<bool> = def!(bool "app.executor.single.pre_update" = false)
    .help("Run PreUpdate's systems one after another on the main thread (less scheduling overhead, no overlap)")
    .source(SOURCE);
/// `app.executor.single.update`: `Update` on the single-threaded executor.
pub const UPDATE: Def<bool> = def!(bool "app.executor.single.update" = true)
    .help("Run Update's systems one after another on the main thread (less scheduling overhead, no overlap)")
    .source(SOURCE);
/// `app.executor.single.post_update`: `PostUpdate` on the single-threaded executor.
pub const POST_UPDATE: Def<bool> = def!(bool "app.executor.single.post_update" = false)
    .help("Run PostUpdate's systems one after another on the main thread (less scheduling overhead, no overlap)")
    .source(SOURCE);
/// `app.executor.single.fixed_update`: `FixedUpdate` on the single-threaded executor.
pub const FIXED_UPDATE: Def<bool> = def!(bool "app.executor.single.fixed_update" = true)
    .help("Run FixedUpdate's systems one after another on the main thread (less scheduling overhead, no overlap)")
    .source(SOURCE);

/// This module's tunables, for the game's catalog.
pub const TUNABLES: &[&dyn AnyDef] = &[&PRE_UPDATE, &UPDATE, &POST_UPDATE, &FIXED_UPDATE];

/// The schedules the switches cover, in [`SingleThreaded`]'s order.
fn labels() -> [Interned<dyn ScheduleLabel>; 4] {
    [PreUpdate.intern(), Update.intern(), PostUpdate.intern(), FixedUpdate.intern()]
}

/// Which covered schedules run single-threaded (bound live from the tunables), in the order
/// `PreUpdate`, `Update`, `PostUpdate`, `FixedUpdate`.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SingleThreaded(pub [bool; 4]);

/// The executors last given to each covered schedule (all multithreaded at start: Bevy's default).
#[derive(Resource, Default)]
struct Applied([bool; 4]);

/// Registers the switches and applies them in `First`, before the schedules they name run.
pub struct ScheduleExecutorPlugin;

impl Plugin for ScheduleExecutorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SingleThreaded>().init_resource::<Applied>().register_tunables(TUNABLES);
        let _bound = app.add_tunable(&PRE_UPDATE).bind_resource(|s: &mut SingleThreaded, v| s.0[0] = v);
        let _bound = app.add_tunable(&UPDATE).bind_resource(|s: &mut SingleThreaded, v| s.0[1] = v);
        let _bound = app.add_tunable(&POST_UPDATE).bind_resource(|s: &mut SingleThreaded, v| s.0[2] = v);
        let _bound = app.add_tunable(&FIXED_UPDATE).bind_resource(|s: &mut SingleThreaded, v| s.0[3] = v);
        // The other half of the hand-off: a system with nothing to do is not started.
        app.init_resource::<IdleRest>().register_tunables(rest::TUNABLES);
        let _bound = app.add_tunable(&rest::REST).bind_resource(|s: &mut IdleRest, v| s.0 = v);
        app.add_systems(First, apply_executors.run_if(resource_changed::<SingleThreaded>));
    }
}

/// Gives each covered schedule the executor its switch asks for, when it differs from the last one.
/// `First` runs before every covered schedule, none of which is running then.
fn apply_executors(world: &mut World) {
    let wanted = world.resource::<SingleThreaded>().0;
    let applied = world.resource::<Applied>().0;
    if wanted == applied {
        return;
    }
    let mut schedules = world.resource_mut::<Schedules>();
    for ((label, single), was) in labels().into_iter().zip(wanted).zip(applied) {
        if single == was {
            continue;
        }
        if let Some(schedule) = schedules.get_mut(label) {
            if single {
                schedule.set_executor(SingleThreadedExecutor::new());
            } else {
                schedule.set_executor(MultiThreadedExecutor::new());
            }
            bevy_log::info!("schedule {label:?}: {} executor", if single { "single-threaded" } else { "multithreaded" });
        }
    }
    world.resource_mut::<Applied>().0 = wanted;
}
