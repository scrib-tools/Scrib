//! Cost of a "physics tint" (partial physics on an animated character): per-tick cost of N Delirium agents in each
//! drive state, on Morrowind's humanoid skeleton (`meshes/base_anim.nif`), headless. Skips (passes) when no Morrowind
//! install is detected. Measurement only, no timing limits:
//! `cargo test -p mw_delirium --release --test tint_cost -- --ignored --nocapture`.
//!
//! Each `Sim` owns its own floor world and agent, so N agents are N independent sims (they do not collide).
//! States are a table (`STATES`): a name, a setup run once and an optional per-tick drive run before each step.
//! `tint_group_cost` instead puts N agents in one floor world and steps them together (`Agent::step_group`).
//! `tint_fanout_cost` (state G only): grouped at N = 3..7, then a provider-side fan-out at N = 1..5 (one long-lived
//! worker thread per agent, each stepping its own plain `Sim`; the main thread times release-to-all-done).

#![allow(clippy::cast_precision_loss)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Barrier, OnceLock};
use std::time::Instant;

use delirium::prelude::*;
use mw_delirium::delirium;
use mw_delirium::delirium::collision::Collision;
use mw_delirium::delirium::msg::Value;
use mw_delirium::delirium::nm::Agent;
use mw_delirium::delirium::ragdoll::{Build, Capsule, Group, Obstacle, Ragdoll};
use mw_delirium::sim::{DT, Sim, SpawnPose, Spawned, floor_world, spawn};
use mw_delirium::{Options, character_from_skeleton};
use mw_install::MorrowindInstall;
use sf_vfs::{Vfs, VfsPath};

/// The `setStiffness` message's own damping default (`Stiffness::default`, delirium `msg.rs:516`), sent explicitly so
/// the printed value is the one used.
const SET_STIFFNESS_DAMPING: f32 = 1.0;
const WARM_UP: usize = 60;
const TIMED: usize = 600;
/// Ticks after setup (warm-up included) at which `fallen` is counted, and the span of the "first 2 s" median: 2 s at
/// 60 Hz (a tint lives 0.5-2 s).
const FALLEN_AT: usize = 120;
/// The disturbance D and E react to, as `real_install.rs` `parts_round_trip` uses: the chest (part 10), forward.
const PUSH_PART: usize = 10;
const PUSH_NS: f32 = 45.0;

/// `tint_group_cost`: spacing of the agents along +x, metres, so they never touch; states it measures; repetitions
/// of the start and drop timing.
const GROUP_SPACING: f32 = 2.0;
const GROUP_STATES: [&str; 3] = ["A ", "C ", "G "];
const START_REPS: usize = 50;

/// Ticks after setup at which `tint_pose_error` samples (0.5, 1 and 2 s at 60 Hz: a tint lives 0.5-2 s).
const POSE_SAMPLES: [usize; 3] = [30, 60, 120];

/// The same build laid out twice: `bind` (where every sim starts) and `zero` (the asset's zero pose, the pose target
/// `tint_pose_error` feeds, so the target differs from the natural stand).
struct Layouts {
    body: mw_delirium::Body,
    bind: Spawned,
    zero: Spawned,
}

fn layouts() -> Option<&'static Layouts> {
    static F: OnceLock<Option<Layouts>> = OnceLock::new();
    F.get_or_init(|| {
        let Ok((install, _)) = MorrowindInstall::detect(None) else {
            eprintln!("no Morrowind install detected; skipping");
            return None;
        };
        let vfs: Vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
        let bytes = vfs.read(&VfsPath::new("meshes/base_anim.nif").unwrap()).unwrap();
        let skeleton = mw_anim::rig::skeleton(&mw_nif::load(&bytes).unwrap()).unwrap();
        let body = character_from_skeleton(&skeleton, &Options::default()).unwrap();
        let (bind, zero) = (spawn(&body, SpawnPose::Bind, None), spawn(&body, SpawnPose::Zero, None));
        Some(Layouts { body, bind, zero })
    })
    .as_ref()
}

fn fixture() -> Option<&'static Spawned> {
    layouts().map(|l| &l.bind)
}

/// A drive state: `setup` runs once on a fresh sim, `tick` (if any) before every step, inside the timed region.
struct State {
    name: &'static str,
    setup: fn(&mut Sim),
    tick: Option<fn(&mut Sim, &[Transform])>,
}

fn soft_stiffness(s: &mut Sim, stiffness: f32, mask: &str) {
    s.send(
        "setStiffness",
        &[("bodyStiffness", Value::Float(stiffness)), ("mask", Value::Str(mask.into())), ("damping", Value::Float(SET_STIFFNESS_DAMPING))],
    );
}

/// Feeds the target pose and drives the `mask` joints to it (`activePose`).
fn pose_follow(s: &mut Sim, target: &[Transform], mask: &str) {
    s.agent.incoming.clear();
    s.agent.incoming.extend_from_slice(target);
    s.send("activePose", &[("mask", Value::Str(mask.into()))]);
}

/// A reaction behaviour on top of the balancer, then the disturbance it reacts to.
fn reaction(s: &mut Sim, name: &str) {
    s.start("bodyBalance");
    s.start(name);
    let (fwd, _) = s.facing();
    s.push(PUSH_PART, fwd * PUSH_NS);
}

const STATES: &[State] = &[
    // A: the balancer alone.
    State { name: "A bodyBalance", setup: |s| s.start("bodyBalance"), tick: None },
    // B: balancer plus a soft upper body.
    State {
        name: "B balance+soft ub",
        setup: |s| {
            s.start("bodyBalance");
            soft_stiffness(s, 4.0, "ub");
        },
        tick: None,
    },
    // F: no balancer, whole body driven to a pose (the bind pose; a fixed target is fine for cost).
    State {
        name: "F pose fb",
        setup: |s| soft_stiffness(s, 12.0, "fb"),
        tick: Some(|s, target| pose_follow(s, target, "fb")),
    },
    // C: balancer legs, upper body pose-followed.
    State { name: "C balance+pose ub", setup: |s| s.start("bodyBalance"), tick: Some(|s, target| pose_follow(s, target, "ub")) },
    // D: stumble after a chest push.
    State { name: "D stumble", setup: |s| reaction(s, "stumble"), tick: None },
    // E: staggerFall after a chest push.
    State { name: "E staggerFall", setup: |s| reaction(s, "staggerFall"), tick: None },
    // G: F plus the pelvis held on its target (`hardConstraint` reads `agent.incoming`, which F's tick feeds).
    State {
        name: "G pose fb+pinned pelvis",
        setup: |s| {
            soft_stiffness(s, 12.0, "fb");
            s.send(
                "hardConstraint",
                &[
                    ("partIndex", Value::Str("0".into())),
                    ("constrainOrientation", Value::Str("1".into())),
                    ("constrainTranslation", Value::Str("1".into())),
                    ("start", Value::Bool(true)),
                ],
            );
        },
        tick: Some(|s, target| pose_follow(s, target, "fb")),
    },
];

fn sorted(t: &[f64]) -> Vec<f64> {
    let mut t = t.to_vec();
    t.sort_by(f64::total_cmp);
    t
}

fn tick_all(sims: &mut [Sim], state: &State, target: &[Transform]) {
    for s in sims {
        if let Some(t) = state.tick {
            t(s, target);
        }
        s.step();
    }
}

#[test]
#[ignore = "measurement: ms per tick of N Delirium agents per tint drive state"]
fn tint_step_cost() {
    let Some(spawned) = fixture() else { return };
    let pelvis0 = f64::from(spawned.frames[0].translation.z);
    println!(
        "tint cost: setStiffness damping {SET_STIFFNESS_DAMPING}, push part {PUSH_PART}, {PUSH_NS} N s, {WARM_UP} warm-up + {TIMED} timed ticks"
    );
    for state in STATES {
        for n in [1usize, 2, 4, 8] {
            let mut sims: Vec<Sim> = (0..n).map(|i| Sim::new(spawned, 0.3 + 0.1 * i as f32, false)).collect();
            for s in &mut sims {
                (state.setup)(s);
            }
            // Every tick is timed from tick 0: ticks WARM_UP.. are the steady-state numbers, ticks ..FALLEN_AT the
            // "first 2 s" a tint lives in.
            let mut all: Vec<f64> = Vec::with_capacity(WARM_UP + TIMED);
            let mut fallen = None;
            for done in 1..=WARM_UP + TIMED {
                let t0 = Instant::now();
                tick_all(&mut sims, state, &spawned.frames);
                all.push(t0.elapsed().as_secs_f64() * 1000.0);
                if done == FALLEN_AT {
                    fallen = Some(sims.iter().filter(|s| s.agent.fallen).count());
                }
            }
            assert!(sims.iter().all(Sim::finite), "{} N={n}: non-finite frames", state.name);
            let t = sorted(&all[WARM_UP..]);
            let first = sorted(&all[..FALLEN_AT]);
            let mean = t.iter().sum::<f64>() / t.len() as f64;
            let median = t[t.len() / 2];
            let pelvis = sims.iter().map(|s| f64::from(s.pelvis_z())).sum::<f64>() / n as f64 / pelvis0 * 100.0;
            println!(
                "tint cost {} N={n}: {mean:.3} ms/tick mean, {:.3} min, {median:.3} median, {:.3} p99, {:.3} max, {:.3} ms/body; fallen {}/{n} at 2 s; pelvis {pelvis:.0} %; first 2 s {:.3} median, {:.3} p99 ms/tick",
                state.name,
                t[0],
                t[t.len() * 99 / 100],
                t[t.len() - 1],
                median / n as f64,
                fallen.unwrap_or(0),
                first[first.len() / 2],
                first[first.len() * 99 / 100],
            );
        }
    }
}

/// The parts a Delirium mask drives: its joints (`nmrs::Character::mask`), each moving its child part, `joint + 1`
/// (`nmrs::joints`: `child = i + 1`).
fn mask_parts(mask: &str) -> Vec<usize> {
    delirium::nmrs::Character::mask(mask).into_iter().map(|j| j + 1).collect()
}

/// Mean and max, degrees, over `parts` of the angle between each part's rotation relative to the pelvis (part 0) in
/// `frames` and in `target`, so drift and turning of the whole body do not count.
fn pose_error(frames: &[Transform], target: &[Transform], parts: &[usize]) -> (f64, f64) {
    let rel = |f: &[Transform], k: usize| f[0].rotation.inverse() * f[k].rotation;
    let e: Vec<f64> = parts.iter().map(|&k| f64::from(rel(frames, k).angle_between(rel(target, k)).to_degrees())).collect();
    (e.iter().sum::<f64>() / e.len() as f64, e.iter().copied().fold(0.0, f64::max))
}

#[test]
#[ignore = "measurement: per drive state, how far the simulated body is from the pose it is told to follow"]
fn tint_pose_error() {
    let Some(Layouts { bind, zero, .. }) = layouts() else { return };
    let (ub, legs) = (mask_parts("ub"), mask_parts("lb"));
    let target = &zero.frames;
    let pelvis0 = f64::from(bind.frames[0].translation.z);
    let ((ub_mean, ub_max), (lb_mean, lb_max)) = (pose_error(&bind.frames, target, &ub), pose_error(&bind.frames, target, &legs));
    println!(
        "tint pose error header: target = zero pose, start = bind pose, N=1; ub parts {ub:?}, leg parts {legs:?}; bind to target (no motion): ub mean {ub_mean:.1} max {ub_max:.1}; legs mean {lb_mean:.1} max {lb_max:.1}"
    );
    for prefix in ["A ", "C ", "F ", "G "] {
        let state = STATES.iter().find(|s| s.name.starts_with(prefix)).expect("state in STATES");
        let mut sim = Sim::new(bind, 0.3, false);
        (state.setup)(&mut sim);
        for done in 1..=POSE_SAMPLES[POSE_SAMPLES.len() - 1] {
            tick_all(std::slice::from_mut(&mut sim), state, target);
            if POSE_SAMPLES.contains(&done) {
                assert!(sim.finite(), "{} t={done}: non-finite frames", state.name);
                let frames = sim.frames();
                let ((ub_mean, ub_max), (lb_mean, lb_max)) = (pose_error(&frames, target, &ub), pose_error(&frames, target, &legs));
                let pelvis = f64::from(sim.pelvis_z()) / pelvis0 * 100.0;
                println!(
                    "tint pose error {} t={:.1} s: ub mean {ub_mean:.1} max {ub_max:.1}; legs mean {lb_mean:.1} max {lb_max:.1}; pelvis {pelvis:.0} %",
                    state.name,
                    done as f64 * f64::from(DT),
                );
            }
        }
    }
}

/// `spawned`'s frames moved by `offset` (the ragdoll's origin is its first frame, `Ragdoll::new`).
fn shifted(spawned: &Spawned, offset: Vec3) -> Vec<Transform> {
    spawned.frames.iter().map(|f| Transform { translation: f.translation + offset, ..*f }).collect()
}

/// A `Sim` whose agent stands at `frames` (as `Sim::new` with `set_zero` false, placed anywhere). Its own floor world
/// is used only by `send`; the grouped step uses one shared floor world.
fn sim_at(spawned: &Spawned, frames: &[Transform], seed: f32) -> Sim {
    let doll = Ragdoll::new(&spawned.build, frames, Vec3::ZERO);
    let agent = Agent::new(&spawned.build, doll, Quat::IDENTITY, seed);
    Sim { build: spawned.build.clone(), world: floor_world(), agent }
}

/// One member of `Agent::step_group`: the agent, its id in the group, its build, its obstacles, the other capsules.
type GroupEntry<'a> = (&'a mut Agent, usize, &'a Build, &'a [Obstacle], &'a [Capsule]);

/// One grouped tick: each agent gets the state's drive with its own (shifted) target, then all step together.
fn tick_group(sims: &mut [Sim], targets: &[Vec<Transform>], state: &State, world: &Collision, group: &mut Group) {
    if let Some(t) = state.tick {
        for (s, target) in sims.iter_mut().zip(targets) {
            t(s, target);
        }
    }
    let none_ob: &[Obstacle] = &[];
    let none_cap: &[Capsule] = &[];
    let mut agents: Vec<GroupEntry> =
        sims.iter_mut().enumerate().map(|(i, Sim { agent, build, .. })| (agent, i, &*build, none_ob, none_cap)).collect();
    Agent::step_group(&mut agents, world, DT, group, &mut |_, _, _| {}, &mut []);
}

/// One result line: `kind` is `group` or `fanout`; `all` holds every tick's ms from tick 0, `fallen` the count at
/// `FALLEN_AT`, `pelvis` the mean pelvis height as a % of the spawn pose's.
fn print_cost(kind: &str, state: &State, n: usize, all: &[f64], fallen: usize, pelvis: f64) {
    let t = sorted(&all[WARM_UP..]);
    let first = sorted(&all[..FALLEN_AT]);
    let mean = t.iter().sum::<f64>() / t.len() as f64;
    let median = t[t.len() / 2];
    println!(
        "tint cost {kind} {} N={n}: {mean:.3} ms/tick mean, {:.3} min, {median:.3} median, {:.3} p99, {:.3} max, {:.3} ms/body; fallen {fallen}/{n} at 2 s; pelvis {pelvis:.0} %; first 2 s {:.3} median, {:.3} p99 ms/tick",
        state.name,
        t[0],
        t[t.len() * 99 / 100],
        t[t.len() - 1],
        median / n as f64,
        first[first.len() / 2],
        first[first.len() * 99 / 100],
    );
}

/// N agents of `state` in one floor world, `GROUP_SPACING` apart, stepped together (`Agent::step_group`) for
/// `WARM_UP + TIMED` ticks; prints one `tint cost group` line.
fn group_run(spawned: &Spawned, state: &State, n: usize, world: &Collision) {
    let pelvis0 = f64::from(spawned.frames[0].translation.z);
    let targets: Vec<Vec<Transform>> = (0..n).map(|i| shifted(spawned, Vec3::X * GROUP_SPACING * i as f32)).collect();
    let mut sims: Vec<Sim> = targets.iter().enumerate().map(|(i, f)| sim_at(spawned, f, 0.3 + 0.1 * i as f32)).collect();
    for s in &mut sims {
        (state.setup)(s);
    }
    let mut group = Group::default();
    let mut all: Vec<f64> = Vec::with_capacity(WARM_UP + TIMED);
    let mut fallen = None;
    for done in 1..=WARM_UP + TIMED {
        let t0 = Instant::now();
        tick_group(&mut sims, &targets, state, world, &mut group);
        all.push(t0.elapsed().as_secs_f64() * 1000.0);
        if done == FALLEN_AT {
            fallen = Some(sims.iter().filter(|s| s.agent.fallen).count());
        }
    }
    assert!(sims.iter().all(Sim::finite), "group {} N={n}: non-finite frames", state.name);
    let pelvis = sims.iter().map(|s| f64::from(s.pelvis_z())).sum::<f64>() / n as f64 / pelvis0 * 100.0;
    print_cost("group", state, n, &all, fallen.unwrap_or(0), pelvis);
}

/// N agents of `state`, each a plain `Sim` (own floor world, plain `Agent::step`) owned by its own long-lived worker
/// thread; per tick the main thread releases all workers (`start`) and waits for all (`done`), timing that span (the
/// frame cost of a provider with a warm pool). Prints one `tint cost fanout` line.
fn fanout_run(spawned: &Spawned, state: &State, n: usize) {
    let pelvis0 = f64::from(spawned.frames[0].translation.z);
    let start = Barrier::new(n + 1);
    let done = Barrier::new(n + 1);
    let stop = AtomicBool::new(false);
    let mut all: Vec<f64> = Vec::with_capacity(WARM_UP + TIMED);
    let results: Vec<(bool, bool, f32)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..n)
            .map(|i| {
                let mut sim = Sim::new(spawned, 0.3 + 0.1 * i as f32, false);
                (state.setup)(&mut sim);
                let (start, done, stop) = (&start, &done, &stop);
                scope.spawn(move || {
                    let mut ticks = 0;
                    let mut fallen = false;
                    loop {
                        start.wait();
                        if stop.load(Ordering::Acquire) {
                            break;
                        }
                        tick_all(std::slice::from_mut(&mut sim), state, &spawned.frames);
                        ticks += 1;
                        if ticks == FALLEN_AT {
                            fallen = sim.agent.fallen;
                        }
                        done.wait();
                    }
                    (fallen, sim.finite(), sim.pelvis_z())
                })
            })
            .collect();
        for _ in 0..WARM_UP + TIMED {
            let t0 = Instant::now();
            start.wait();
            done.wait();
            all.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        stop.store(true, Ordering::Release);
        start.wait();
        workers.into_iter().map(|w| w.join().expect("fan-out worker")).collect()
    });
    assert!(results.iter().all(|r| r.1), "fanout {} N={n}: non-finite frames", state.name);
    let fallen = results.iter().filter(|r| r.0).count();
    let pelvis = results.iter().map(|r| f64::from(r.2)).sum::<f64>() / n as f64 / pelvis0 * 100.0;
    print_cost("fanout", state, n, &all, fallen, pelvis);
}

#[test]
#[ignore = "measurement: state G, grouped Agent::step_group at N=3..7, and fan-out (one worker thread per agent, plain Agent::step) at N=1..5"]
fn tint_fanout_cost() {
    let Some(spawned) = fixture() else { return };
    let state = STATES.iter().find(|s| s.name.starts_with("G ")).expect("state G in STATES");
    let parallelism = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    println!(
        "tint cost group: one floor world, agents {GROUP_SPACING} m apart along +x (shifted frames), Agent::step_group, {WARM_UP} warm-up + {TIMED} timed ticks; available parallelism {parallelism}"
    );
    let world = floor_world();
    for n in [3usize, 4, 5, 6, 7] {
        group_run(spawned, state, n, &world);
    }
    println!(
        "tint cost fanout: own floor world per agent, one worker thread per agent, plain Agent::step, {WARM_UP} warm-up + {TIMED} timed ticks; available parallelism {parallelism}"
    );
    for n in [1usize, 2, 3, 4, 5] {
        fanout_run(spawned, state, n);
    }
}

fn median_max_us(t: &[f64]) -> (f64, f64) {
    let t = sorted(t);
    (t[t.len() / 2], t[t.len() - 1])
}

#[test]
#[ignore = "measurement: ms per tick of N Delirium agents stepped together (Agent::step_group), and start/drop cost"]
fn tint_group_cost() {
    let Some(spawned) = fixture() else { return };
    println!(
        "tint cost group: one floor world, agents {GROUP_SPACING} m apart along +x (shifted frames), Agent::step_group, {WARM_UP} warm-up + {TIMED} timed ticks; available parallelism {}",
        std::thread::available_parallelism().map_or(1, std::num::NonZero::get)
    );
    let world = floor_world();
    for prefix in GROUP_STATES {
        let state = STATES.iter().find(|s| s.name.starts_with(prefix)).expect("state in STATES");
        for n in [1usize, 2, 4, 8] {
            group_run(spawned, state, n, &world);
        }
    }
    // Start and drop: one agent, alone (`Sim::new` + setup, its first plain `step`, then `drop`).
    for prefix in GROUP_STATES {
        let state = STATES.iter().find(|s| s.name.starts_with(prefix)).expect("state in STATES");
        let (mut construct, mut first, mut dropped) = (Vec::new(), Vec::new(), Vec::new());
        for _ in 0..START_REPS {
            let t0 = Instant::now();
            let mut sim = Sim::new(spawned, 0.3, false);
            (state.setup)(&mut sim);
            construct.push(t0.elapsed().as_secs_f64() * 1e6);
            let t0 = Instant::now();
            tick_all(std::slice::from_mut(&mut sim), state, &spawned.frames);
            first.push(t0.elapsed().as_secs_f64() * 1e6);
            assert!(sim.finite(), "start {}: non-finite frames", state.name);
            let t0 = Instant::now();
            drop(sim);
            dropped.push(t0.elapsed().as_secs_f64() * 1e6);
        }
        let ((cm, cx), (fm, fx), (dm, dx)) = (median_max_us(&construct), median_max_us(&first), median_max_us(&dropped));
        println!(
            "tint cost start {}: construct {cm:.0} us median {cx:.0} us max; first tick {fm:.0} us median {fx:.0} us max; drop {dm:.0} us median {dx:.0} us max ({START_REPS} reps)",
            state.name
        );
    }
}

// --- AN40b: the partial-ragdoll tint agent (`mw_delirium::tint`), sanity (not ignored; skip without an install) ----

use mw_delirium::tint::{TintAgent, TintStep};

/// Head part (`body::NAMES`) and the chest a blow lands on.
const HEAD: usize = 12;
const CHEST: usize = 10;

/// The bind frames moved `along` (sim, m).
fn moved(frames: &[Transform], along: Vec3) -> Vec<Transform> {
    frames.iter().map(|f| Transform { translation: f.translation + along, ..*f }).collect()
}

/// Runs `ticks` steps following `target(tick)`, with `blow` at its tick; returns the first event and the worst
/// head offset from its target.
fn run_tint(a: &mut TintAgent, ticks: usize, target: &dyn Fn(usize) -> Vec<Transform>, blow: Option<(usize, Vec3)>, strength: f32) -> (Option<TintStep>, f32) {
    let mut worst = 0.0f32;
    for t in 0..ticks {
        let goal = target(t);
        a.follow(&goal);
        a.set_strength(strength);
        if let Some((at, impulse)) = blow.filter(|b| b.0 == t) {
            let point = a.frames()[CHEST].translation;
            if let Some(e) = a.hit(CHEST, point, impulse) {
                return (Some(e), worst);
            }
            let _ = at;
        }
        if let Some(e) = a.step(DT) {
            return (Some(e), worst);
        }
        worst = worst.max(a.frames()[HEAD].translation.distance(goal[HEAD].translation));
    }
    (None, worst)
}

fn started(l: &Layouts, breaks: bool) -> TintAgent {
    let mut a = TintAgent::new(&l.body, 0.3);
    a.start(&l.bind.frames, None, breaks);
    a
}

#[test]
fn tint_agent_holds_the_clip_for_two_seconds() {
    let Some(l) = layouts() else { return };
    let mut a = started(l, true);
    let (event, worst) = run_tint(&mut a, 120, &|_| l.bind.frames.clone(), None, 1.0);
    assert_eq!(event, None);
    let f = a.frames();
    let (pelvis, head) = (f[0].translation.z, f[HEAD].translation.z);
    let (pelvis0, head0) = (l.bind.frames[0].translation.z, l.bind.frames[HEAD].translation.z);
    println!("tint hold: pelvis {pelvis:.3} / {pelvis0:.3} m, head {head:.3} / {head0:.3} m, worst head offset {worst:.3} m");
    assert!((pelvis - pelvis0).abs() < 0.02 * pelvis0, "pelvis at standing height (AN38a's collapse): {pelvis} vs {pelvis0}");
    assert!(head > 0.9 * head0, "the upper body stands: head {head} vs {head0}");
    assert!(f.iter().all(|p| p.translation.is_finite() && p.translation.z > -0.1), "no NaN, nothing through the floor");
}

#[test]
fn tint_agent_gives_and_comes_back_at_the_dip() {
    let Some(l) = layouts() else { return };
    let mut a = started(l, false);
    let (event, worst) = run_tint(&mut a, 30, &|_| l.bind.frames.clone(), Some((5, Vec3::Y * 30.0)), 0.3);
    assert_eq!(event, None, "breaks off: the legs stay on the clip");
    let (event, _) = run_tint(&mut a, 120, &|_| l.bind.frames.clone(), None, 1.0);
    assert_eq!(event, None);
    let f = a.frames();
    let off = f[HEAD].translation.distance(l.bind.frames[HEAD].translation);
    let speed = (0..f.len()).map(|k| a.agent.doll.vel(k).0.length()).fold(0.0f32, f32::max);
    println!("tint blow: 30 N s chest at strength 0.3, worst head offset {worst:.3} m; 2 s later {off:.3} m, fastest part {speed:.2} m/s");
    assert!(worst > 0.01, "the blow moves the upper body ({worst} m)");
    assert!(off < 0.15 && speed < 0.5, "back near the clip and at rest: {off} m, {speed} m/s");
}

#[test]
fn tint_agent_walks_with_its_clip() {
    let Some(l) = layouts() else { return };
    let mut a = started(l, true);
    let step = Vec3::Y * (1.4 * DT);
    #[allow(clippy::cast_precision_loss)]
    let (event, worst) = run_tint(&mut a, 120, &|t| moved(&l.bind.frames, step * (t as f32 + 1.0)), None, 1.0);
    let pelvis = a.frames()[0].translation;
    println!("tint walk: 1.4 m/s root motion, pelvis at {pelvis:?}, worst head offset {worst:.3} m");
    assert_eq!(event, None);
    assert!((pelvis.y - 1.4 * 2.0).abs() < 0.05, "the keyframed pelvis carries the root motion: {pelvis:?}");
}

#[test]
fn tint_agent_breaks_on_a_hard_blow() {
    let Some(l) = layouts() else { return };
    let mut a = started(l, true);
    let (event, _) = run_tint(&mut a, 30, &|_| l.bind.frames.clone(), Some((3, Vec3::Y * 80.0)), 1.0);
    assert!(matches!(event, Some(TintStep::Fell(_))), "80 N s >= Delirium's hard hit: promotion ({event:?})");
}

#[test]
fn four_tints_stepped_on_threads() {
    let Some(l) = layouts() else { return };
    // Each: a blow at the dip, then back at full strength; on threads, then the same serially.
    let scenario = |a: &mut TintAgent, i: usize| {
        #[allow(clippy::cast_precision_loss)]
        let blow = Some((5 + i, Vec3::Y * (10.0 + 5.0 * i as f32)));
        let (e1, _) = run_tint(a, 30, &|_| l.bind.frames.clone(), blow, 0.5);
        let (e2, _) = run_tint(a, 120, &|_| l.bind.frames.clone(), None, 1.0);
        (e1, e2)
    };
    let mut threaded: Vec<TintAgent> = (0..4).map(|_| started(l, false)).collect();
    std::thread::scope(|s| {
        for (i, a) in threaded.iter_mut().enumerate() {
            s.spawn(move || assert_eq!(scenario(a, i), (None, None)));
        }
    });
    let mut serial: Vec<TintAgent> = (0..4).map(|_| started(l, false)).collect();
    for (i, a) in serial.iter_mut().enumerate() {
        assert_eq!(scenario(a, i), (None, None));
    }
    for (a, b) in threaded.iter().zip(&serial) {
        let (fa, fb) = (a.frames(), b.frames());
        assert!(fa.iter().all(|p| p.translation.is_finite() && p.translation.z > -0.1));
        assert!(fa[HEAD].translation.z > 0.9 * l.bind.frames[HEAD].translation.z, "stands again");
        let apart = fa.iter().zip(&fb).map(|(p, q)| p.translation.distance(q.translation)).fold(0.0f32, f32::max);
        assert!(apart < 1e-4, "threads give the serial result (no shared state between agents): {apart} m");
    }
}

#[test]
#[ignore = "measurement: tint agent build split, re-pose (start) cost, step cost and head tracking at strength 1 / 0.3"]
fn tint_agent_cost() {
    let Some(l) = layouts() else { return };
    let (mut build, mut start) = (Vec::new(), Vec::new());
    for _ in 0..START_REPS {
        let t0 = Instant::now();
        let mut a = TintAgent::new(&l.body, 0.3);
        build.push(t0.elapsed().as_secs_f64() * 1e6);
        let t1 = Instant::now();
        a.start(&l.zero.frames, Some((&l.bind.frames, DT)), true);
        start.push(t1.elapsed().as_secs_f64() * 1e6);
    }
    let (bm, bx) = median_max_us(&build);
    let (sm, sx) = median_max_us(&start);
    println!("tint agent: build {bm:.0} us median {bx:.0} max; start (re-pose a pooled agent) {sm:.0} us median {sx:.0} max ({START_REPS} reps)");
    for strength in [1.0f32, 0.3] {
        let mut a = started(l, false);
        let mut ms = Vec::new();
        let mut err = Vec::new();
        let upper = mask_parts("ub");
        for t in 0..(WARM_UP + TIMED) {
            a.follow(&l.zero.frames);
            a.set_strength(strength);
            let t0 = Instant::now();
            assert_eq!(a.step(DT), None);
            if t >= WARM_UP {
                ms.push(t0.elapsed().as_secs_f64() * 1e3);
                err.push(pose_error(&a.frames(), &l.zero.frames, &upper).0);
            }
        }
        let s = sorted(&ms);
        #[allow(clippy::cast_precision_loss)]
        let mean_err = err.iter().sum::<f64>() / err.len() as f64;
        println!("tint agent strength {strength}: step {:.3} ms median {:.3} p99; upper body error to the zero pose {mean_err:.1} deg mean", s[s.len() / 2], s[s.len() * 99 / 100]);
    }
}

/// `AN40c`: where a takeover start's 5 ms goes (decides what a pool must hold): the character's build, its per-actor
/// scaling (`Build::scaled`), the ragdoll, Delirium's joint table (`nmrs::joints`, build-only) and `Agent::new` (which
/// builds the joint table again, then the pose-dependent effectors), the floor world, and the whole `Takeover::start`.
/// First run (release, 2026-12-01): the 50 m floor was 5.7 ms of 5.9; everything else under 0.1 ms.
#[test]
#[ignore = "measurement: takeover start cost split (build, scaled, ragdoll, joint table, agent, start)"]
fn takeover_start_split() {
    use mw_delirium::takeover::{Rules, Takeover};
    let Some(l) = layouts() else { return };
    let parts = &l.zero.frames;
    let mut cols: [Vec<f64>; 10] = Default::default();
    for _ in 0..START_REPS {
        let t = Instant::now();
        mw_delirium::sim::install(&l.body.character);
        cols[6].push(t.elapsed().as_secs_f64() * 1e6);
        let t = Instant::now();
        let mut world = Collision::default();
        world.add_floor(0.0, 0.0, 0.0, mw_delirium::sim::FLOOR_HALF_M, 0);
        cols[7].push(t.elapsed().as_secs_f64() * 1e6);
        let t = Instant::now();
        drop(floor_world());
        cols[9].push(t.elapsed().as_secs_f64() * 1e6);
        let t = Instant::now();
        let (build, bind) = l.body.character.build().expect("build");
        cols[0].push(t.elapsed().as_secs_f64() * 1e6);
        let t = Instant::now();
        let scaled = build.scaled(&bind, &[1.05; 21], 1.1).0;
        cols[1].push(t.elapsed().as_secs_f64() * 1e6);
        let t = Instant::now();
        let doll = Ragdoll::new(&scaled, parts, Vec3::ZERO);
        cols[2].push(t.elapsed().as_secs_f64() * 1e6);
        let t = Instant::now();
        let joints = delirium::nmrs::ASSET[scaled.nm].get().and_then(|a| delirium::nmrs::joints(&scaled, a));
        cols[3].push(t.elapsed().as_secs_f64() * 1e6);
        assert!(joints.is_some(), "the joint table");
        let t = Instant::now();
        let agent = Agent::new(&scaled, doll, Quat::IDENTITY, 0.3);
        cols[4].push(t.elapsed().as_secs_f64() * 1e6);
        let mut sim = Sim { build: scaled, world, agent };
        let t = Instant::now();
        sim.send("bodyBalance", &[("start", Value::Bool(true))]);
        cols[8].push(t.elapsed().as_secs_f64() * 1e6);
        drop(sim);
        let t = Instant::now();
        let take = Takeover::start(&l.body, parts, None, Some((1.05, 1.1)), 0.0, 0.3, Rules::default());
        cols[5].push(t.elapsed().as_secs_f64() * 1e6);
        drop(take);
    }
    for (name, c) in ["character.build", "Build::scaled", "Ragdoll::new", "nmrs::joints", "Agent::new", "Takeover::start", "sim::install", "floor (FLOOR_HALF_M)", "bodyBalance start", "floor 50 m (was)"].iter().zip(&cols) {
        let (m, x) = median_max_us(c);
        println!("takeover start split: {name} {m:.0} us median {x:.0} max ({START_REPS} reps)");
    }
}
