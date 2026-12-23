//! [`ScheduleExecutorPlugin`]: the switches move a schedule's systems onto the main thread and back,
//! live (exact), and the cost of a schedule of many small systems under each executor (measurement).

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use bevy_app::{App, PostUpdate, TaskPoolPlugin, Update};
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::{MultiThreadedExecutor, Schedule, SingleThreadedExecutor};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use super::*;

/// Resource `N` of the measurement schedules.
#[derive(Resource, Default)]
struct R<const N: usize>(u64);

fn read<const A: usize, const B: usize>(a: Res<R<A>>, mut b: ResMut<R<B>>) {
    b.0 = b.0.wrapping_add(a.0 | 1);
}

fn peek<const A: usize>(a: Res<R<A>>) {
    std::hint::black_box(a.0);
}

/// Where each run of the probe systems ran.
#[derive(Resource, Clone, Default)]
struct Threads(Arc<Mutex<HashSet<ThreadId>>>);

fn probe(threads: Res<Threads>) {
    threads.0.lock().unwrap().insert(std::thread::current().id());
    // Long enough that a multithreaded executor overlaps the probes on its workers.
    std::thread::sleep(Duration::from_micros(200));
}

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), TunablesPlugin, ScheduleExecutorPlugin)).init_resource::<Threads>();
    for _ in 0..16 {
        app.add_systems(Update, probe).add_systems(PostUpdate, probe);
    }
    app
}

fn set(app: &mut App, name: &str, value: &str) {
    app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    app.update();
}

/// The threads the probes ran on during one update.
fn threads_of_next_update(app: &mut App) -> usize {
    let threads = app.world().resource::<Threads>().clone();
    threads.0.lock().unwrap().clear();
    app.update();
    threads.0.lock().unwrap().len()
}

#[test]
fn a_switch_moves_its_schedule_to_the_main_thread_and_back_live() {
    let mut app = app();
    app.update();
    assert_eq!(app.world().resource::<SingleThreaded>().0, [false, true, false, true], "the shipped defaults");
    set(&mut app, "app.executor.single.update", "off");
    assert!(threads_of_next_update(&mut app) > 1, "multithreaded: the probes overlap on workers");

    // On: applied in the next `First` (the tunable binds in `PreUpdate`).
    set(&mut app, "app.executor.single.update", "on");
    set(&mut app, "app.executor.single.post_update", "on");
    assert_eq!(app.world().resource::<SingleThreaded>().0, [false, true, true, true]);
    assert_eq!(threads_of_next_update(&mut app), 1, "every probe on the calling thread");
    assert!(app.world().resource::<Threads>().0.lock().unwrap().contains(&std::thread::current().id()));

    // Only one of the two back: the other schedule's probes overlap again.
    set(&mut app, "app.executor.single.update", "off");
    assert!(threads_of_next_update(&mut app) > 1);
    set(&mut app, "app.executor.single.post_update", "off");
    assert!(threads_of_next_update(&mut app) > 1);
}

/// 400 small systems over 16 resources (reads, writes, read-only peeks), as the game's `Update`
/// holds ~420 per frame; the cost of one run under each executor, with Bevy's task pools.
#[test]
#[ignore = "measurement: a schedule of 400 small systems, multithreaded vs single-threaded executor"]
fn measure_small_system_schedules() {
    macro_rules! systems {
        ($s:expr; $($a:literal $b:literal),*) => {{ $( $s.add_systems((read::<$a, $b>, peek::<$a>)); )* }};
    }
    let mut world = World::new();
    macro_rules! resources {
        ($($n:literal),*) => {{ $( world.init_resource::<R<$n>>(); )* }};
    }
    resources!(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15);
    TaskPoolPlugin::default().build(&mut App::new());
    for single in [false, true, false, true] {
        let mut schedule = Schedule::default();
        if single {
            schedule.set_executor(SingleThreadedExecutor::new());
        } else {
            schedule.set_executor(MultiThreadedExecutor::new());
        }
        for _ in 0..12 {
            systems!(schedule; 0 1, 1 2, 2 3, 3 4, 4 5, 5 6, 6 7, 7 8, 8 9, 9 10, 10 11, 11 12, 12 13, 13 14, 14 15, 15 0);
        }
        // Count the systems the schedule holds (adds 2 per pair: 12 * 16 * 2 = 384).
        schedule.run(&mut world);
        let runs = 2000u32;
        let start = Instant::now();
        for _ in 0..runs {
            schedule.run(&mut world);
        }
        let per_run = start.elapsed() / runs;
        let kind = if single { "single-threaded" } else { "multithreaded" };
        println!("384 small systems, {kind}: {per_run:?} per run ({:.2} us per system)", per_run.as_secs_f64() * 1e6 / 384.0);
    }
}
