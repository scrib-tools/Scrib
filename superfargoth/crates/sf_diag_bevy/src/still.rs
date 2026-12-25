//! What a still world costs: every system of the schedules in [`schedules`] is watched over a number of frames in which nothing
//! happens, and the table says, per schedule and crate, how many ran and how many of those changed nothing.
//!
//! - [`Still::watch`] puts each system into an exclusive one that runs it, applies its commands, and then looks for what
//!   it marked as changed: components and resources by their change ticks, entities by the archetypes' sizes.
//! - A system "changed nothing" when it marked nothing, spawned nothing and removed nothing. A system that writes an equal
//!   value through a mutable borrow *did* mark something: it is in [`Report::writers`], with what it marked.
//! - Not seen: writes through `bypass_change_detection` (a clock often sets its time so), a system's own `Local`s, interior mutability (atomics, mutexes, the GPU's queues), work given to a task,
//!   non-send data, hooks' and observers' effects apart from the system that set them off (they count as its own).
//! - Not watched: the systems straight in `RunFixedMainLoop` (camera look, input for the fixed step, interpolation), `SpawnScene`,
//!   state transitions, and the render world. The fixed step's own schedules are.
//! - Run conditions stay: a system held by one did not run. One whose parameters are missing (`Single`, `If`) did not either.
//! - Commands are applied right after their system, not at the next sync point, so a system may see a frame early what
//!   another one spawned. Good for counting, not for timing: no number here is a cost in milliseconds.
//!
//! The names need Bevy's `debug` feature on the command line (`--features bevy/debug`); without it the watch panics.

use std::any::TypeId;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use bevy_app::{App, First, FixedFirst, FixedLast, FixedPostUpdate, FixedPreUpdate, FixedUpdate, Last, PostUpdate, PreUpdate, Update};
use bevy_ecs::change_detection::Tick;
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::{ApplyDeferred, InternedScheduleLabel, ScheduleLabel, SingleThreadedExecutor, SystemWithAccess};
use bevy_ecs::system::{IntoSystem, RunSystemError, System};

use crate::short_type_name;

/// What the watch saw of one system since the last [`Still::start`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    pub schedule: String,
    pub system: String,
    /// Times it ran.
    pub ran: u32,
    /// Times it ran and marked, spawned or removed something.
    pub changed: u32,
    /// Times it failed, not in `ran` (a missing resource: usual with no GPU or window).
    pub failed: u32,
    /// What it marked as changed, with in how many of its runs.
    pub marked: BTreeMap<String, u32>,
}

impl Seen {
    /// The crate the system is from: the start of its path, for a generic, a closure or a pipe (its first system) too.
    pub fn krate(&self) -> &str {
        let mut path = self.system.as_str();
        while let Some(inner) = path.strip_prefix("Pipe(") {
            path = inner;
        }
        let path = path.trim_start_matches(|c: char| !(c.is_alphanumeric() || c == '_'));
        path.split("::").next().unwrap_or(path)
    }
}

#[derive(Default)]
struct Log {
    on: AtomicBool,
    seen: Mutex<Vec<Seen>>,
}

/// The watch over an app's schedules (module docs).
pub struct Still(Arc<Log>);

/// The schedules of a frame and of a fixed step, in their order.
fn schedules() -> [InternedScheduleLabel; 10] {
    [
        First.intern(),
        PreUpdate.intern(),
        FixedFirst.intern(),
        FixedPreUpdate.intern(),
        FixedUpdate.intern(),
        FixedPostUpdate.intern(),
        FixedLast.intern(),
        Update.intern(),
        PostUpdate.intern(),
        Last.intern(),
    ]
}

impl Still {
    /// Puts every system the main schedules hold under watch; nothing is looked at before [`Still::start`]. After
    /// `App::finish` and `cleanup` and before the first update: a schedule that ran once keeps its systems to itself.
    ///
    /// # Panics
    /// Without Bevy's `debug` feature (no names), or when a schedule has run already.
    pub fn watch(app: &mut App) -> Self {
        let log = Arc::new(Log::default());
        let world = app.world_mut();
        for label in schedules() {
            let Some(mut schedule) = world.resource_mut::<Schedules>().remove(label) else { continue };
            schedule.set_executor(SingleThreadedExecutor::new());
            let systems = &mut schedule.graph_mut().systems;
            let keys: Vec<_> = systems.iter().map(|(key, ..)| key).collect();
            assert_eq!(keys.len(), systems.len(), "{label:?} has run already");
            for key in keys {
                let slot = systems.get_mut(key).expect("listed");
                if slot.system_type() == TypeId::of::<ApplyDeferred>() {
                    continue;
                }
                let inner = std::mem::replace(slot, SystemWithAccess::new(Box::new(IntoSystem::into_system(|| {}))));
                let at = {
                    let mut seen = log.seen.lock().unwrap_or_else(PoisonError::into_inner);
                    let system = inner.name().to_string();
                    assert!(!system.starts_with('<') || system.contains("::"), "no system names: run with `--features bevy/debug`");
                    seen.push(Seen { schedule: format!("{label:?}"), system, ..Seen::default() });
                    seen.len() - 1
                };
                *slot = SystemWithAccess::new(Box::new(IntoSystem::into_system(watched(inner, world, at, log.clone()))));
            }
            world.resource_mut::<Schedules>().insert(schedule);
        }
        Self(log)
    }

    /// Forgets what was seen so far and watches from here on.
    pub fn start(&self) {
        for seen in self.0.seen.lock().unwrap_or_else(PoisonError::into_inner).iter_mut() {
            *seen = Seen { schedule: std::mem::take(&mut seen.schedule), system: std::mem::take(&mut seen.system), ..Seen::default() };
        }
        self.0.on.store(true, Ordering::Relaxed);
    }

    /// What was seen since [`Still::start`].
    pub fn report(&self) -> Report {
        Report(self.0.seen.lock().unwrap_or_else(PoisonError::into_inner).clone())
    }
}

/// `inner` as an exclusive system that also looks at what it did.
fn watched(mut inner: SystemWithAccess, world: &mut World, at: usize, log: Arc<Log>) -> impl FnMut(&mut World) + Send + Sync + 'static {
    inner.initialize(world);
    move |world: &mut World| {
        let on = log.on.load(Ordering::Relaxed);
        let before = world.change_tick();
        world.increment_change_tick();
        let sizes = if on { sizes(world) } else { Vec::new() };
        let result = inner.run_without_applying_deferred((), world);
        inner.apply_deferred(world);
        world.flush();
        if !on {
            return;
        }
        let (mut marked, moved) = (marked_since(world, before), sizes_differ(&sizes, world));
        if moved && marked.is_empty() {
            marked.push("(removed)".to_owned());
        }
        let mut all = log.seen.lock().unwrap_or_else(PoisonError::into_inner);
        let seen = &mut all[at];
        match result {
            Err(RunSystemError::Skipped(_)) => return,
            // Its body did not run, or not to its end.
            Err(RunSystemError::Failed(_)) => {
                seen.failed += 1;
                return;
            }
            Ok(()) => {}
        }
        seen.ran += 1;
        seen.changed += u32::from(!marked.is_empty());
        for name in marked {
            *seen.marked.entry(name).or_default() += 1;
        }
    }
}

/// Entities per archetype.
fn sizes(world: &World) -> Vec<u32> {
    world.archetypes().iter().map(bevy_ecs::archetype::Archetype::len).collect()
}

/// Whether an entity came, went or changed its archetype (a new archetype counts when it holds one).
fn sizes_differ(before: &[u32], world: &World) -> bool {
    world.archetypes().iter().enumerate().any(|(i, a)| a.len() != before.get(i).copied().unwrap_or_default())
}

/// The components and resources marked as changed (or added) after `before`, by short name.
fn marked_since(world: &mut World, before: Tick) -> Vec<String> {
    let now = world.change_tick();
    let world: &World = world;
    let mut found: Vec<bevy_ecs::component::ComponentId> = Vec::new();
    for archetype in world.archetypes().iter().filter(|a| !a.is_empty()) {
        for entity in archetype.entities() {
            let entity = world.entity(entity.id());
            for id in archetype.components() {
                if !found.contains(id) && entity.get_change_ticks_by_id(*id).is_some_and(|t| t.is_changed(before, now)) {
                    found.push(*id);
                }
            }
        }
    }
    let name = |id| world.components().get_name(id).map_or_else(|| format!("{id:?}"), |n| short_type_name(&n).to_owned());
    found.into_iter().map(name).collect()
}

/// What [`Still`] saw, one entry per system, in schedule order.
#[derive(Clone, Debug, Default)]
pub struct Report(pub Vec<Seen>);

impl Report {
    /// The systems that ran and never changed anything.
    pub fn idle(&self) -> impl Iterator<Item = &Seen> {
        self.0.iter().filter(|s| s.ran > 0 && s.changed == 0)
    }

    /// The systems that marked something in at least half of `frames`: in a still world, work without a cause or a clock.
    pub fn writers(&self, frames: u32) -> impl Iterator<Item = &Seen> {
        self.0.iter().filter(move |s| s.changed * 2 >= frames.max(1))
    }

    /// Per schedule and crate: systems, how many ran in a frame (mean), how many of those that ran changed nothing at all,
    /// and how many marked something in at least half the frames. The largest number of idle systems first.
    pub fn table(&self, frames: u32) -> String {
        #[derive(Default, Clone, Copy)]
        struct Row {
            systems: u32,
            ran: u32,
            idle: u32,
            writes: u32,
            failed: u32,
        }
        let mut rows: BTreeMap<(&str, &str), Row> = BTreeMap::new();
        for seen in &self.0 {
            for krate in [seen.krate(), "(all)"] {
                let row = rows.entry((&seen.schedule, krate)).or_default();
                row.systems += 1;
                row.ran += seen.ran;
                row.idle += u32::from(seen.ran > 0 && seen.changed == 0);
                row.writes += u32::from(seen.changed * 2 >= frames.max(1));
                row.failed += u32::from(seen.failed > 0);
            }
        }
        let mut rows: Vec<_> = rows.into_iter().collect();
        rows.sort_by(|((sa, ka), a), ((sb, kb), b)| sa.cmp(sb).then((*kb == "(all)").cmp(&(*ka == "(all)"))).then(b.idle.cmp(&a.idle)).then(ka.cmp(kb)));
        let mut out = String::from("| schedule | crate | systems | ran per frame | ran, changed nothing | marks every other frame | failed |\n|---|---|--:|--:|--:|--:|--:|\n");
        for ((schedule, krate), r) in rows {
            let mean = f64::from(r.ran) / f64::from(frames.max(1));
            let _ = writeln!(out, "| {schedule} | {krate} | {} | {mean:.1} | {} | {} | {} |", r.systems, r.idle, r.writes, r.failed);
        }
        out
    }

    /// The systems behind [`Report::table`], of the crates whose name starts with `krate` (all: an empty one).
    pub fn details(&self, frames: u32, krate: &str) -> String {
        let mut out = String::new();
        let of = |s: &&Seen| s.krate().starts_with(krate);
        let _ = writeln!(out, "ran and changed nothing (schedule, times, system):");
        for s in self.idle().filter(of) {
            let _ = writeln!(out, "  {} {} {}{}", s.schedule, s.ran, s.system, if s.failed > 0 { " (failed)" } else { "" });
        }
        let _ = writeln!(out, "failed every time it was started (schedule, times, system):");
        for s in self.0.iter().filter(|s| s.failed > 0 && s.ran == 0).filter(of) {
            let _ = writeln!(out, "  {} {} {}", s.schedule, s.failed, s.system);
        }
        let _ = writeln!(out, "marked something in half the frames or more (schedule, times, system: what):");
        for s in self.writers(frames).filter(of) {
            let what: Vec<String> = s.marked.iter().map(|(name, n)| format!("{name} x{n}")).collect();
            let _ = writeln!(out, "  {} {} {}: {}", s.schedule, s.changed, s.system, what.join(", "));
        }
        out
    }
}

#[cfg(test)]
#[path = "tests_still.rs"]
mod tests;
