//! Measures the frames of a playthrough ([`sf_playtest::Frames`]): wall time from one `First` to the next, and the stages `sf_diag_bevy`
//! times. The clock is the wall's, not `Time`'s: without a window that one is set by hand.

use std::collections::HashMap;
use std::time::Instant;

use bevy_diagnostic::DiagnosticsStore;
use bevy_ecs::prelude::*;
use sf_diag_bevy::DiagCounters;
use sf_diag_bevy::sf_diag::pacing::GPU_TIMED;
use sf_playtest::{Frame, Frames, STAGES, State};

use crate::Playtest;

/// Bevy's name for a GPU pass's time ends so.
const GPU: &str = "/elapsed_gpu";
/// A pass without a new time for so long has stopped.
const GPU_STALE_S: f64 = 1.0; // tunables: const (times arrive a few frames late, not a second)

/// The frame that is running.
#[derive(Default)]
pub(crate) struct Meter {
    pub(crate) frames: Frames,
    since: Option<Instant>,
    /// The step that was on as it began; `None`: the game was loading.
    on: Option<usize>,
}

impl Meter {
    /// The game was built anew: the time between belongs to no frame.
    pub(crate) fn breaks(&mut self) {
        self.since = None;
    }
}

/// At the start of a frame: the one before it is over.
pub(crate) fn measure(mut test: ResMut<Playtest>, counters: Option<Res<DiagCounters>>, store: Option<Res<DiagnosticsStore>>) {
    let mut seen: HashMap<String, f64> = HashMap::new();
    if let Some(counters) = &counters {
        counters.drain(|_, def, value| {
            if let Some(value) = value
                && STAGES.iter().any(|(_, name)| *name == def.name)
            {
                seen.insert(def.name.clone(), value);
            }
        });
    }
    let running = *test.state() == State::Running;
    let on = (!test.waits).then(|| test.step().0 - 1);
    let now = Instant::now();
    let meter = &mut test.meter;
    let before = std::mem::replace(&mut meter.on, on);
    let since = std::mem::replace(&mut meter.since, running.then_some(now));
    let Some(since) = since else { return };
    if let Some(gpu) = store.as_deref().and_then(gpu_ms) {
        seen.insert(GPU_TIMED.to_owned(), gpu);
    }
    let stages = STAGES.map(|(_, name)| seen.get(name).copied().unwrap_or(f64::NAN));
    meter.frames.push(before, Frame { ms: (now - since).as_secs_f64() * 1000.0, stages });
}

/// The GPU's passes by their latest times, summed as in a benchmark.
fn gpu_ms(store: &DiagnosticsStore) -> Option<f64> {
    let passes = store.iter().filter(|d| d.path().as_str().ends_with(GPU)).filter_map(|d| d.measurement());
    let fresh = passes.filter(|m| m.time.elapsed().as_secs_f64() < GPU_STALE_S && m.value.is_finite());
    fresh.map(|m| m.value).reduce(|a, b| a + b)
}
