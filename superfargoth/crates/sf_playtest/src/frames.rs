//! What the frames of a playthrough cost, step by step: so a milestone is proven at its frame rate, not only at its end.

use std::fmt::Write as _;

use sf_diag::pacing::{GPU_TIMED, MAIN_BUSY, RENDER_BUSY, STUTTER_WINDOW, stutters};
use sf_diag::{Stat, Stats};

use crate::Step;

/// The stages of a frame that get a column: its heading, and the counter of `sf_diag` it is read from.
pub const STAGES: [(&str, &str); 9] = [
    ("main", MAIN_BUSY),
    ("render", RENDER_BUSY),
    ("gpu", GPU_TIMED),
    ("first", "stage/main/first"),
    ("pre", "stage/main/pre_update"),
    ("fixed", "stage/main/fixed_main_loop"),
    ("update", "stage/main/update"),
    ("post", "stage/main/post_update"),
    ("last", "stage/main/last"),
];
/// A stutter is a frame this many times the median of the frames before it, as in a benchmark (`sf_diag::Scenario`).
const STUTTER_FACTOR: f64 = 1.5; // tunables: const (the benchmarks' definition)
/// Fewer frames than this say nothing about a step's frame rate: it is not held against the target.
const ENOUGH: usize = 60; // tunables: const (one second at 60 fps)

/// One frame, ms. A stage nobody measured is NaN.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub ms: f64,
    pub stages: [f64; STAGES.len()],
}

/// The frame rate a run is held against, ms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub median_ms: f64,
    pub p99_ms: f64,
}

/// The frames of a run, each with the step (counted from 0) that was on; `None`: the game was loading.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frames(Vec<(Option<usize>, Frame)>);

/// What the page says about the run.
#[derive(Clone, Copy, Debug)]
pub struct About<'a> {
    pub name: &'a str,
    pub seed: u64,
    pub steps: &'a [Step],
    /// How it was played: build, window or none.
    pub how: &'a str,
    pub target: Option<Target>,
}

impl Frames {
    pub fn push(&mut self, step: Option<usize>, frame: Frame) {
        self.0.push((step, frame));
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The page: a row for the whole run without its loading, one for the loading, one per step.
    #[must_use]
    pub fn page(&self, about: &About) -> String {
        let played: Vec<_> = self.0.iter().filter_map(|(step, frame)| step.map(|s| (s, *frame))).collect();
        let times: Vec<f64> = played.iter().map(|(_, f)| f.ms).collect();
        // Over the whole run: a step's first frame is compared with those of the step before.
        let stuttered: Vec<usize> = stutters(&times, STUTTER_FACTOR, STUTTER_WINDOW).into_iter().map(|i| played[i].0).collect();
        let of = |step: usize| played.iter().filter(|(s, _)| *s == step).map(|(_, f)| *f).collect::<Vec<_>>();

        let mut page = format!("# {}, seed {}: its frames\n\n{}. Times in ms, the stages by their medians, `-` where nobody measured.\n", about.name, about.seed, about.how);
        let all: Vec<Frame> = played.iter().map(|(_, f)| *f).collect();
        if let Some(target) = about.target {
            let slow = (0..about.steps.len()).filter(|&i| over(&of(i), target)).map(|i| (i + 1).to_string()).collect::<Vec<_>>();
            let verdict = if over(&all, target) { "NOT met" } else if all.len() < ENOUGH { "too few frames to say" } else { "met" };
            _ = writeln!(page, "\nTarget: median {} ms, p99 {} ms, over the whole run {verdict}. Steps over it: {}.", target.median_ms, target.p99_ms, if slow.is_empty() { "none".to_owned() } else { slow.join(", ") });
        }
        _ = write!(page, "\n| step | does | frames | s | median | p99 | max | stutters | a minute |");
        for (name, _) in STAGES {
            _ = write!(page, " {name} |");
        }
        page.push_str("\n|---|---|");
        page.push_str(&"---:|".repeat(7 + STAGES.len()));
        page.push('\n');
        row(&mut page, "all", "", &all, Some(stuttered.len()));
        let loading: Vec<Frame> = self.0.iter().filter(|(step, _)| step.is_none()).map(|(_, f)| *f).collect();
        row(&mut page, "-", "loading", &loading, None);
        for (i, step) in about.steps.iter().enumerate() {
            row(&mut page, &(i + 1).to_string(), &step.verb, &of(i), Some(stuttered.iter().filter(|s| **s == i).count()));
        }
        page
    }
}

fn stats(frames: &[Frame], value: impl Fn(&Frame) -> f64) -> Option<Stats> {
    Stats::from_samples(&frames.iter().map(value).collect::<Vec<_>>())
}

fn over(frames: &[Frame], target: Target) -> bool {
    frames.len() >= ENOUGH && stats(frames, |f| f.ms).is_some_and(|s| s.median > target.median_ms || s.p99 > target.p99_ms)
}

/// One row; none for a step without frames.
fn row(page: &mut String, step: &str, does: &str, frames: &[Frame], stutters: Option<usize>) {
    let Some(time) = stats(frames, |f| f.ms) else { return };
    let seconds = frames.iter().map(|f| f.ms).sum::<f64>() / 1000.0;
    _ = write!(page, "| {step} | {does} | {} | {seconds:.1} | {:.2} | {:.2} | {:.2} |", time.count, time.median, time.p99, time.max);
    #[allow(clippy::cast_precision_loss)] // a run has far fewer than 2^52 stutters
    match stutters {
        Some(n) if seconds > 0.0 => _ = write!(page, " {n} | {:.1} |", n as f64 * 60.0 / seconds),
        _ => page.push_str(" - | - |"),
    }
    for i in 0..STAGES.len() {
        match stats(frames, |f| f.stages[i]) {
            Some(s) => _ = write!(page, " {:.2} |", s.get(Stat::Median)),
            None => page.push_str(" - |"),
        }
    }
    page.push('\n');
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ms: f64) -> Frame {
        let mut stages = [f64::NAN; STAGES.len()];
        stages[0] = ms / 2.0;
        Frame { ms, stages }
    }

    fn page(frames: &Frames, target: Option<Target>) -> String {
        let steps = [Step::new("press", "()").expect("RON"), Step::new("fight", "()").expect("RON"), Step::new("rest", "()").expect("RON")];
        frames.page(&About { name: "made-up", seed: 7, steps: &steps, how: "a test", target })
    }

    fn cells(page: &str, step: &str) -> Vec<String> {
        let line = page.lines().find(|l| l.starts_with(&format!("| {step} |"))).unwrap_or_else(|| panic!("no row {step} in\n{page}"));
        line.trim_matches('|').split('|').map(|c| c.trim().to_owned()).collect()
    }

    #[test]
    fn every_step_has_its_own_numbers_and_loading_counts_for_none() {
        let mut frames = Frames::default();
        frames.push(None, frame(900.0));
        for _ in 0..100 {
            frames.push(Some(0), frame(10.0));
        }
        // The first frame of the second step is long: it is that step's stutter, compared with the frames before it.
        frames.push(Some(1), frame(40.0));
        for _ in 0..99 {
            frames.push(Some(1), frame(12.0));
        }
        let page = page(&frames, Some(Target { median_ms: 11.0, p99_ms: 13.0 }));
        assert_eq!(cells(&page, "1")[..10], ["1", "press", "100", "1.0", "10.00", "10.00", "10.00", "0", "0.0", "5.00"]);
        let fight = cells(&page, "2");
        assert_eq!((fight[4].as_str(), fight[6].as_str(), fight[7].as_str()), ("12.00", "40.00", "1"));
        assert_eq!(fight[10], "-", "nobody measured the render thread");
        let all = cells(&page, "all");
        assert_eq!((all[2].as_str(), all[6].as_str(), all[7].as_str()), ("200", "40.00", "1"));
        assert_eq!(cells(&page, "-")[1..3], ["loading", "1"]);
        assert!(!page.contains("| 3 |"), "a step that never came has no row");
        assert!(page.contains("Steps over it: 2."), "{page}");
    }

    #[test]
    fn a_target_is_met_missed_or_not_to_be_said() {
        let run = |n: usize, ms: f64| {
            let mut frames = Frames::default();
            for _ in 0..n {
                frames.push(Some(0), frame(ms));
            }
            page(&frames, Some(Target { median_ms: 11.0, p99_ms: 13.0 }))
        };
        assert!(run(100, 9.0).contains("whole run met. Steps over it: none."));
        assert!(run(100, 12.0).contains("NOT met"));
        assert!(run(10, 12.0).contains("too few frames"));
        assert!(!page(&Frames::default(), None).contains("Target"));
    }
}
