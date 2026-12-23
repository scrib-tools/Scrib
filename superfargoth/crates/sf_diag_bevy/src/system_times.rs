//! Wall time of every system, summed in the process: which systems fill a schedule, without a trace file.
//!
//! Needs an exe built with `bevy/trace` (Bevy's `system` spans; without it the table stays empty) and
//! `bevy/debug` (without it every system has the same placeholder name). The layer
//! only adds up durations, so a run of any length writes a few megabytes, where a Chrome trace of one walk
//! takes 14 GB. With a schedule on the single-threaded executor its systems run one after another on the
//! main thread: the rows of that schedule then sum to its wall time and rank what to cut.
//!
//! [`install`] names the output, [`layer`] goes in `LogPlugin::custom_layer`, [`SystemTimesPlugin`] writes one
//! block of rows every [`WINDOW_FRAMES`] frames and starts again. Tab-separated: window, frames, schedule
//! (`-` = not on the schedule's own thread; a render system under a main schedule = the main thread lent
//! itself to the render world while it waited), kind (`system` or `commands`), name, runs and ms per frame.

use std::cell::RefCell;
use std::fmt::{Debug, Write as _};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use bevy_app::{App, Last, Plugin};
use bevy_ecs::prelude::*;
use bevy_log::BoxedLayer;
use bevy_log::tracing::field::{Field, Visit};
use bevy_log::tracing::span::{Attributes, Id};
use bevy_log::tracing::Subscriber;
use bevy_log::tracing_subscriber::Layer;
use bevy_log::tracing_subscriber::layer::Context;
use bevy_log::tracing_subscriber::registry::LookupSpan;
use bevy_platform::collections::HashMap;
use bevy_platform::time::Instant;

/// Frames in one block of the table: about 10 s of a walk, long enough for a mean.
const WINDOW_FRAMES: u32 = 600; // tunables: const (a measuring tool's window)

/// One named span's sums since the last block.
#[derive(Default)]
struct Slot {
    kind: &'static str,
    name: String,
    runs: Mutex<Runs>,
}

/// A system runs in several schedules, and on a thread that is inside another one: one sum for each.
#[derive(Default)]
struct Runs {
    entered: u64,
    /// The row of `sums` the running one counts in.
    current: usize,
    sums: Vec<Sum>,
}

struct Sum {
    schedule: Option<Arc<str>>,
    nanos: u64,
    runs: u64,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Table {
    path: PathBuf,
    base: Instant,
    slots: Mutex<Vec<Arc<Slot>>>,
    schedules: Mutex<HashMap<String, Arc<Slot>>>,
}

static TABLE: OnceLock<Table> = OnceLock::new();

thread_local! {
    static SCHEDULES: RefCell<Vec<Arc<str>>> = const { RefCell::new(Vec::new()) };
}

/// Measures into `path` from now on. Call it before the log plugin is added; once per process.
pub fn install(path: PathBuf) {
    let _ = TABLE.set(Table {
        path,
        base: Instant::now(),
        slots: Mutex::default(),
        schedules: Mutex::default(),
    });
}

/// The adding layer, `None` when nothing is installed.
pub fn layer() -> Option<BoxedLayer> {
    TABLE.get().map(|table| Box::new(Times(table)) as BoxedLayer)
}

struct Times(&'static Table);

/// A span's `name` field.
#[derive(Default)]
struct Name(String);

impl Visit for Name {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        if field.name() == "name" {
            self.0.clear();
            let _ = write!(self.0, "{value:?}");
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "name" {
            value.clone_into(&mut self.0);
        }
    }
}

impl Times {
    fn now(&self) -> u64 {
        u64::try_from(self.0.base.elapsed().as_nanos()).unwrap_or(u64::MAX)
    }
}

impl<S: Subscriber + for<'a> LookupSpan<'a>> Layer<S> for Times {
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        let kind = match attrs.metadata().name() {
            "system" => "system",
            "system_commands" => "commands",
            "schedule" => "schedule",
            _ => return,
        };
        let mut name = Name::default();
        attrs.record(&mut name);
        // A schedule's span is made anew for every run, a system's once.
        let new = |name: String| Arc::new(Slot { kind, name, ..Slot::default() });
        let slot = if kind == "schedule" {
            let mut schedules = lock(&self.0.schedules);
            schedules.entry(name.0).or_insert_with_key(|name| new(name.clone())).clone()
        } else {
            let slot = new(name.0);
            lock(&self.0.slots).push(slot.clone());
            slot
        };
        if let Some(span) = ctx.span(id) {
            span.extensions_mut().insert(slot);
        }
    }

    fn on_enter(&self, id: &Id, ctx: Context<'_, S>) {
        let Some(span) = ctx.span(id) else { return };
        let extensions = span.extensions();
        let Some(slot) = extensions.get::<Arc<Slot>>() else { return };
        let schedule = if slot.kind == "schedule" {
            SCHEDULES.with_borrow_mut(|s| s.push(slot.name.as_str().into()));
            None
        } else {
            SCHEDULES.with_borrow(|s| s.last().cloned())
        };
        let mut runs = lock(&slot.runs);
        runs.current = runs.sums.iter().position(|sum| sum.schedule == schedule).unwrap_or_else(|| {
            runs.sums.push(Sum { schedule, nanos: 0, runs: 0 });
            runs.sums.len() - 1
        });
        runs.entered = self.now();
    }

    fn on_exit(&self, id: &Id, ctx: Context<'_, S>) {
        let now = self.now();
        let Some(span) = ctx.span(id) else { return };
        let extensions = span.extensions();
        let Some(slot) = extensions.get::<Arc<Slot>>() else { return };
        if slot.kind == "schedule" {
            SCHEDULES.with_borrow_mut(Vec::pop);
        }
        let mut runs = lock(&slot.runs);
        let (nanos, current) = (now.saturating_sub(runs.entered), runs.current);
        if let Some(sum) = runs.sums.get_mut(current) {
            sum.nanos += nanos;
            sum.runs += 1;
        }
    }
}

/// Writes the table ([`install`]); does nothing when none is installed.
pub struct SystemTimesPlugin;

impl Plugin for SystemTimesPlugin {
    fn build(&self, app: &mut App) {
        if TABLE.get().is_some() {
            app.add_systems(Last, write_window);
        }
    }
}

fn write_window(mut frames: Local<u32>, mut window: Local<u32>) {
    *frames += 1;
    if *frames < WINDOW_FRAMES {
        return;
    }
    let Some(table) = TABLE.get() else { return };
    let rows = take_rows(table, *window, *frames);
    let written = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&table.path)
        .and_then(|mut file| file.write_all(rows.as_bytes()));
    if let Err(e) = written {
        bevy_log::warn!("system times: {}: {e}", table.path.display());
    }
    *frames = 0;
    *window += 1;
}

/// The rows of every span that ran since the last call, which starts the sums again.
fn take_rows(table: &Table, window: u32, frames: u32) -> String {
    let mut slots = lock(&table.slots).clone();
    slots.extend(lock(&table.schedules).values().cloned());
    let mut rows = String::new();
    for slot in slots {
        for sum in &mut lock(&slot.runs).sums {
            let (runs, nanos) = (std::mem::take(&mut sum.runs), std::mem::take(&mut sum.nanos));
            if runs == 0 {
                continue;
            }
            let per_frame = std::time::Duration::from_nanos(nanos).as_secs_f64() * 1000.0 / f64::from(frames);
            let schedule = sum.schedule.as_deref().unwrap_or("-");
            let _ =
                writeln!(rows, "{window}\t{frames}\t{schedule}\t{}\t{}\t{runs}\t{per_frame:.5}", slot.kind, slot.name);
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy_log::tracing::{info_span, subscriber::with_default};
    use bevy_log::tracing_subscriber::{layer::SubscriberExt, registry};

    use super::*;

    /// A system's time lands in one row under its schedule; the next block starts at zero.
    #[test]
    fn a_span_is_summed_under_its_schedule_and_the_sums_start_again() {
        let table: &'static Table = Box::leak(Box::new(Table {
            path: PathBuf::new(),
            base: Instant::now(),
            slots: Mutex::default(),
            schedules: Mutex::default(),
        }));
        with_default(registry().with(Times(table)), || {
            let system = info_span!(parent: None, "system", name = "walk".to_owned());
            for schedule in ["Update", "Update", "Render"] {
                let _schedule = info_span!("schedule", name = ?schedule).entered();
                let _system = system.enter();
                std::thread::sleep(Duration::from_millis(3));
            }
        });
        let rows = take_rows(table, 0, 2);
        assert!(rows.contains("\"Render\"\tsystem\twalk\t1\t"), "each run counts where it ran: {rows}");
        let row = rows.lines().find(|l| l.contains("walk")).expect("a row for the system");
        let cells: Vec<&str> = row.split('\t').collect();
        assert_eq!(cells[2..6], ["\"Update\"", "system", "walk", "2"]);
        assert!(cells[6].parse::<f64>().unwrap() >= 3.0, "{row}");
        assert!(rows.contains("schedule\t\"Update\"\t2"), "{rows}");
        assert!(take_rows(table, 1, 2).is_empty());
    }
}
