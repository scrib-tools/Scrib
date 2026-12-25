//! The console `ab` / `sweep` (frame-budget spec §5), pure part: the run fed one frame at a time
//! ([`Run`]), its outcome ([`Outcome`]: a measurement, or why there is none), the console lines and
//! the ledger line ([`Measured::ledger_line`]), the ledger file ([`insert_ledger_line`]). The
//! schedule, the per-phase stats and the deltas are `sf_diag::flip_ab` (the A/B) and
//! `sf_diag::sweep` (the sweep); the Bevy side is [`super::console_ab`].
//!
//! Rules: a frame of an unfocused window or a camera that moved past the still limits ends the run
//! with no number ([`Abort`]), unless the camera is free (`diag.ab.moving`: a fight, a walk), then the
//! result says how far it went; values are set for the frame that starts at the time the schedule
//! names (the feed is one frame late, the settle covers it).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sf_diag_bevy::sf_diag::ab::median;
use sf_diag_bevy::sf_diag::flip_ab::{AbSchedule, Arm, Columns, Delta, Metric, PhaseStats, deltas, phase_stats};
use sf_diag_bevy::sf_diag::sweep::{SweepSchedule, ValueDelta, ValueStats, deltas_vs_first, value_stats};

pub use crate::switch_probe_model::Pose;

/// Top render passes by GPU delta listed in the result.
pub const TOP_PASSES: usize = 3;

/// What runs: the A B A B flip or the one-way sweep.
#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    Ab(AbSchedule),
    Sweep(SweepSchedule),
}

impl Plan {
    pub fn tunable(&self) -> &str {
        match self {
            Self::Ab(s) => &s.tunable,
            Self::Sweep(s) => &s.tunable,
        }
    }

    /// The value texts, in the order the plan names them (A, B; or the sweep's list).
    pub fn values(&self) -> Vec<&str> {
        match self {
            Self::Ab(s) => vec![&s.a, &s.b],
            Self::Sweep(s) => s.values.iter().map(String::as_str).collect(),
        }
    }

    pub fn total_s(&self) -> f64 {
        match self {
            Self::Ab(s) => s.total_s(),
            Self::Sweep(s) => s.total_s(),
        }
    }

    /// The index into [`Plan::values`] to run at measured time `t`.
    pub fn index_at(&self, t: f64) -> usize {
        match self {
            Self::Ab(s) => usize::from(s.arm_at(t) == Arm::B),
            Self::Sweep(s) => s.index_at(t),
        }
    }

    /// `ab <tunable> A,B` / `sweep <tunable> v1,v2,...` as typed, plus the schedule.
    pub fn describe(&self) -> String {
        match self {
            Self::Ab(s) => format!("ab {} {},{} ({} pair(s) of {:.1} s, {:.2} s settle)", s.tunable, s.a, s.b, s.phases, s.phase_s, s.settle_s),
            Self::Sweep(s) => format!("sweep {} {} ({:.1} s each, {:.2} s settle)", s.tunable, s.values.join(","), s.phase_s, s.settle_s),
        }
    }
}

/// One measured frame, as the Bevy side collects it.
#[derive(Clone, Debug, Default)]
pub struct Frame {
    pub frame_ms: f64,
    pub main_ms: Option<f64>,
    pub render_ms: Option<f64>,
    pub gpu_ms: Option<f64>,
    /// The latest GPU time of every timed pass (`render/<pass>/elapsed_gpu`), by pass.
    pub passes: Vec<(String, f64)>,
    pub pose: Option<Pose>,
    pub focused: bool,
}

/// How far the camera may drift before the run is `moved` (`diag.switch.still_m`, `still_deg`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Still {
    pub m: f32,
    pub deg: f32,
    /// The camera may move (`diag.ab.moving`): never `moved`, the result says how far it went.
    pub free: bool,
}

/// Why a run has no number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Abort {
    /// The camera moved past the still limits.
    Moved,
    /// The window lost focus.
    Unfocused,
    /// `ab stop`.
    Cancelled,
    /// Anything else (the console opened, no frame samples, ...).
    Other(String),
}

impl Abort {
    /// The one-word result and its reason.
    pub fn text(&self) -> String {
        match self {
            Self::Moved => "moved: the camera moved during the run; no number (stand still, or `diag.ab.moving = on` for a fight or a walk; run again)".to_owned(),
            Self::Unfocused => "unfocused: the window lost focus during the run; no number".to_owned(),
            Self::Cancelled => "stopped: cancelled; no number".to_owned(),
            Self::Other(why) => format!("stopped: {why}; no number"),
        }
    }
}

/// A pass's GPU delta (B - A, median over the pairs).
#[derive(Clone, Debug, PartialEq)]
pub struct PassDelta {
    pub pass: String,
    pub delta: Delta,
}

/// A finished measurement.
#[derive(Clone, Debug, PartialEq)]
pub enum Measured {
    Ab { schedule: AbSchedule, phases: Vec<PhaseStats>, deltas: Vec<Delta>, passes: Vec<PassDelta>, gpu_timed: bool },
    Sweep { schedule: SweepSchedule, stats: Vec<ValueStats>, deltas: Vec<ValueDelta>, gpu_timed: bool },
}

/// The end of a run.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Done(Measured),
    Aborted(Abort),
}

/// What [`Run::push`] asks for after a frame.
#[derive(Debug, Default, PartialEq)]
pub struct Step {
    /// Set value `plan.values()[i]` for the frames from now on.
    pub set: Option<usize>,
    pub done: Option<Outcome>,
}

/// A run fed frame by frame. The value 0 is set by the starter before the first frame.
#[derive(Debug)]
pub struct Run {
    plan: Plan,
    still: Still,
    t: f64,
    applied: usize,
    frame_ms: Vec<f64>,
    main_ms: Vec<f64>,
    render_ms: Vec<f64>,
    gpu_ms: Vec<f64>,
    passes: BTreeMap<String, Vec<f64>>,
    reference: Option<Pose>,
    /// The farthest the camera went from the reference: metres, degrees.
    travel: (f32, f32),
}

fn nan(v: Option<f64>) -> f64 {
    v.unwrap_or(f64::NAN)
}

impl Run {
    pub fn new(plan: Plan, still: Still) -> Self {
        Self {
            plan,
            still,
            t: 0.0,
            applied: 0,
            frame_ms: Vec::new(),
            main_ms: Vec::new(),
            render_ms: Vec::new(),
            gpu_ms: Vec::new(),
            passes: BTreeMap::new(),
            reference: None,
            travel: (0.0, 0.0),
        }
    }

    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    /// Measured seconds so far and in all.
    pub fn progress(&self) -> (f64, f64) {
        (self.t, self.plan.total_s())
    }

    /// What a result with a free camera carries: the picture changed on its own during the run.
    pub fn moving_note(&self) -> Option<String> {
        let (m, deg) = self.travel;
        self.still.free.then(|| format!("camera free, went up to {m:.1} m and {deg:.0} deg: the scene changed too, trust only a difference that every pair shows"))
    }

    /// Adds one frame (which ran with the value last asked for).
    pub fn push(&mut self, f: &Frame) -> Step {
        if !f.focused {
            return Step { set: None, done: Some(Outcome::Aborted(Abort::Unfocused)) };
        }
        if let Some(pose) = f.pose {
            let r = *self.reference.get_or_insert(pose);
            let far = r.translation.distance(pose.translation);
            let turned = r.rotation.angle_between(pose.rotation).to_degrees();
            self.travel = (self.travel.0.max(far), self.travel.1.max(turned));
            if !self.still.free && (far > self.still.m || turned > self.still.deg) {
                return Step { set: None, done: Some(Outcome::Aborted(Abort::Moved)) };
            }
        }
        let n = self.frame_ms.len();
        self.frame_ms.push(f.frame_ms);
        self.main_ms.push(nan(f.main_ms));
        self.render_ms.push(nan(f.render_ms));
        self.gpu_ms.push(nan(f.gpu_ms));
        for col in self.passes.values_mut() {
            col.push(f64::NAN);
        }
        for (pass, ms) in &f.passes {
            let col = self.passes.entry(pass.clone()).or_insert_with(|| vec![f64::NAN; n + 1]);
            if let Some(last) = col.last_mut() {
                *last = *ms;
            }
        }
        self.t += f.frame_ms / 1000.0;
        if self.t >= self.plan.total_s() {
            return Step { set: None, done: Some(Outcome::Done(self.measure())) };
        }
        let next = self.plan.index_at(self.t);
        if next == self.applied {
            return Step::default();
        }
        self.applied = next;
        Step { set: Some(next), done: None }
    }

    fn measure(&self) -> Measured {
        let cols = Columns { frame_ms: &self.frame_ms, main_ms: Some(&self.main_ms), render_ms: Some(&self.render_ms), gpu_ms: Some(&self.gpu_ms) };
        let gpu_timed = self.gpu_ms.iter().any(|v| v.is_finite());
        match &self.plan {
            Plan::Ab(schedule) => {
                let phases = phase_stats(schedule, cols, f64::MAX);
                let ds = deltas(&phases);
                let mut passes: Vec<PassDelta> = self
                    .passes
                    .iter()
                    .filter_map(|(pass, col)| {
                        let c = Columns { frame_ms: &self.frame_ms, main_ms: None, render_ms: None, gpu_ms: Some(col) };
                        let delta = deltas(&phase_stats(schedule, c, f64::MAX)).into_iter().find(|d| d.metric == Metric::Gpu)?;
                        Some(PassDelta { pass: pass.clone(), delta })
                    })
                    .collect();
                passes.sort_by(|a, b| b.delta.median.abs().total_cmp(&a.delta.median.abs()));
                passes.truncate(TOP_PASSES);
                Measured::Ab { schedule: schedule.clone(), phases, deltas: ds, passes, gpu_timed }
            }
            Plan::Sweep(schedule) => {
                let stats = value_stats(schedule, cols);
                let deltas = deltas_vs_first(&stats);
                Measured::Sweep { schedule: schedule.clone(), stats, deltas, gpu_timed }
            }
        }
    }
}

/// Splits a value list: on `|` when there is one (a value that holds commas), else on `,`.
pub fn split_values(text: &str) -> Vec<String> {
    let sep = if text.contains('|') { '|' } else { ',' };
    text.split(sep).map(|v| v.trim().to_owned()).collect()
}

fn arm_median(phases: &[PhaseStats], arm: Arm, metric: Metric) -> Option<f64> {
    let v: Vec<f64> = phases.iter().filter(|p| p.arm == arm).filter_map(|p| metric.of(p)).collect();
    median(&v)
}

fn signed(v: f64) -> String {
    format!("{v:+.2}")
}

impl Measured {
    /// The frame-median verdict against the noise line.
    pub fn verdict(&self) -> String {
        match self {
            Self::Ab { schedule, deltas, .. } => match deltas.iter().find(|d| d.metric == Metric::Median) {
                Some(d) => d.verdict(schedule.noise_ms),
                None => "no complete pair measured".to_owned(),
            },
            Self::Sweep { schedule, deltas, .. } => {
                if deltas.is_empty() {
                    return "no value measured".to_owned();
                }
                deltas
                    .iter()
                    .map(|d| format!("{}: {}", schedule.values[d.index], d.verdict(schedule.noise_ms)))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        }
    }

    /// The console lines: the title, one line per thread (frame median, main, render, GPU), the
    /// top passes and the verdict. A sweep: one line per value against the first.
    pub fn lines(&self) -> Vec<String> {
        match self {
            Self::Ab { schedule, phases, deltas, passes, gpu_timed } => {
                let mut out = vec![format!("ab {} {} -> {}: {} pair(s) of {:.1} s (B - A, positive = B costs more)", schedule.tunable, schedule.a, schedule.b, schedule.phases, schedule.phase_s)];
                for (label, metric) in [("frame", Metric::Median), ("main", Metric::Main), ("render", Metric::Render), ("GPU", Metric::Gpu)] {
                    let Some(d) = deltas.iter().find(|d| d.metric == metric) else {
                        let why = if metric == Metric::Gpu { " (GPU timers are off: `help diag.panel.gpu_timers` names the environment variable that starts them; `--set` comes too late)" } else { "" };
                        out.push(format!("  {label:<6} no measurement{why}"));
                        continue;
                    };
                    let [a, b] = [Arm::A, Arm::B].map(|arm| arm_median(phases, arm, metric).map_or_else(|| "?".to_owned(), |v| format!("{v:.2}")));
                    out.push(format!(
                        "  {label:<6} A {a} -> B {b} ms  d {} ms ({}..{}, {} pair(s)): {}",
                        signed(d.median),
                        signed(d.min),
                        signed(d.max),
                        d.pairs,
                        d.verdict(schedule.noise_ms)
                    ));
                }
                if !*gpu_timed {
                    out.push("  passes no per-pass GPU times: GPU timers are off".to_owned());
                } else if passes.is_empty() {
                    out.push("  passes none timed in both arms".to_owned());
                } else {
                    let list: Vec<String> = passes.iter().map(|p| format!("{} {}", p.pass, signed(p.delta.median))).collect();
                    out.push(format!("  passes (GPU d ms, top {TOP_PASSES}): {}", list.join(", ")));
                }
                out.push(format!("  verdict: {} (noise line {:.2} ms)", self.verdict(), schedule.noise_ms));
                out
            }
            Self::Sweep { schedule, stats, deltas, gpu_timed } => {
                let mut out = vec![format!("sweep {} {}: {:.1} s per value, against the first (positive = slower)", schedule.tunable, schedule.values.join(","), schedule.phase_s)];
                let cell = |v: Option<f64>| v.map_or_else(|| "?".to_owned(), |v| format!("{v:.2}"));
                if let Some(base) = stats.iter().find(|s| s.index == 0) {
                    out.push(format!(
                        "  {} (first): frame {:.2} ms, main {}, render {}, GPU {}",
                        schedule.values[0],
                        base.median_ms,
                        cell(base.main_ms),
                        cell(base.render_ms),
                        cell(base.gpu_ms)
                    ));
                }
                for d in deltas {
                    out.push(format!(
                        "  {}: frame d {} ms, main d {}, render d {}, GPU d {}: {}",
                        schedule.values[d.index],
                        signed(d.frame_ms),
                        d.main_ms.map_or_else(|| "?".to_owned(), signed),
                        d.render_ms.map_or_else(|| "?".to_owned(), signed),
                        d.gpu_ms.map_or_else(|| "?".to_owned(), signed),
                        d.verdict(schedule.noise_ms)
                    ));
                }
                if !*gpu_timed {
                    out.push("  GPU timers are off: no GPU column".to_owned());
                }
                let missing: Vec<&str> =
                    (0..schedule.values.len()).filter(|i| !stats.iter().any(|s| s.index == *i)).map(|i| schedule.values[i].as_str()).collect();
                if !missing.is_empty() {
                    out.push(format!("  no frames kept for: {}", missing.join(", ")));
                }
                out
            }
        }
    }

    /// The one ledger line (`docs/ledger/perf.md` format: date | tried | measured | verdict | source).
    pub fn ledger_line(&self, meta: &Meta) -> String {
        let place = meta.place();
        let verdict = meta.with_notes(self.verdict());
        let (tried, measured) = match self {
            Self::Ab { schedule, deltas, passes, gpu_timed, .. } => {
                let d = |m: Metric| deltas.iter().find(|d| d.metric == m).map_or_else(|| "?".to_owned(), |d| format!("{} ({}..{})", signed(d.median), signed(d.min), signed(d.max)));
                let mut m = format!("frame median d {} ms, main {}, render {}, GPU timed {}", d(Metric::Median), d(Metric::Main), d(Metric::Render), d(Metric::Gpu));
                if *gpu_timed {
                    let list: Vec<String> = passes.iter().map(|p| format!("{} {}", p.pass, signed(p.delta.median))).collect();
                    m.push_str("; top passes ");
                    m.push_str(&list.join(", "));
                } else {
                    m.push_str("; no per-pass GPU times (GPU timers off)");
                }
                (
                    format!("console `ab {} {},{}` ({} pair(s) of {:.1} s, B - A), {place}", schedule.tunable, schedule.a, schedule.b, schedule.phases, schedule.phase_s),
                    m,
                )
            }
            Self::Sweep { schedule, stats, deltas, .. } => {
                let base = stats.iter().find(|s| s.index == 0).map_or_else(|| "?".to_owned(), |s| format!("{:.2}", s.median_ms));
                let per: Vec<String> = deltas.iter().map(|d| format!("{} {} (GPU {})", schedule.values[d.index], signed(d.frame_ms), d.gpu_ms.map_or_else(|| "?".to_owned(), signed))).collect();
                (
                    format!("console `sweep {} {}` ({:.1} s each, against the first), {place}", schedule.tunable, schedule.values.join(","), schedule.phase_s),
                    format!("frame median of the first value {base} ms; d vs first: {}", per.join(", ")),
                )
            }
        };
        format!("{} | {tried} | {measured} | {} | console `ab` / `sweep`, sf_devpanel_bevy console_ab.rs", meta.date, verdict)
    }
}

/// Where and when, for the ledger line.
#[derive(Clone, Debug, PartialEq)]
pub struct Meta {
    pub date: String,
    /// The commit of the source tree, `+dirty N` when files differ.
    pub tree: String,
    pub scene: Option<String>,
    pub camera: Option<String>,
    pub preset: String,
    /// The window's physical size; `None` when there is no window.
    pub window: Option<(u32, u32)>,
    /// The main view's render size (shown only when it differs from the window).
    pub render: Option<(u32, u32)>,
    /// The temporal resolve running: `MSAA`, `TAA`, `DLSS quality`...; `None` when unknown.
    pub upscaler: Option<String>,
    /// `dev` / `release` ([`crate::build_label`]).
    pub build: &'static str,
    /// `None` when the power source could not be read.
    pub on_battery: Option<bool>,
    /// [`Run::moving_note`] of a run with a free camera.
    pub moving: Option<String>,
}

impl Meta {
    /// Where it ran: scene, camera, preset, window (and render size when it differs), upscaler, build,
    /// power source, tree. An unknown value prints `?`.
    pub fn place(&self) -> String {
        let size = |s: Option<(u32, u32)>| s.map_or_else(|| "?".to_owned(), |(w, h)| format!("{w}x{h}"));
        let render = match (self.window, self.render) {
            (w, Some(r)) if w != Some(r) => format!(", render {}", size(Some(r))),
            _ => String::new(),
        };
        let power = match self.on_battery {
            Some(true) => "battery",
            Some(false) => "mains",
            None => "?",
        };
        format!(
            "scene {}, camera {}, {}, window {}{render}, {}, {} build, {power}, tree {}",
            self.scene.as_deref().unwrap_or("none"),
            self.camera.as_deref().unwrap_or("none"),
            self.preset,
            size(self.window),
            self.upscaler.as_deref().unwrap_or("?"),
            self.build,
            self.tree
        )
    }

    /// The verdict, with "on battery: not comparable" when the power source was the battery, and the
    /// note of a free camera.
    pub fn with_notes(&self, mut verdict: String) -> String {
        if self.on_battery == Some(true) {
            verdict.push_str("; on battery: not comparable");
        }
        if let Some(moving) = &self.moving {
            verdict.push_str("; ");
            verdict.push_str(moving);
        }
        verdict
    }
}

/// `YYYY-MM-DD` (UTC) of a Unix time.
pub fn civil_date(unix_secs: u64) -> String {
    // Howard Hinnant's days-to-civil.
    #[allow(clippy::cast_possible_wrap, reason = "days since 1970: far below i64::MAX")]
    let z = (unix_secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// `docs/ledger/perf.md` found from each start folder or its parents.
pub fn find_ledger(starts: &[PathBuf]) -> Option<PathBuf> {
    starts.iter().flat_map(|s| s.ancestors()).map(|dir| dir.join("docs/ledger/perf.md")).find(|p| p.is_file())
}

/// Puts `line` first among the entries of the ledger file at `path` (newest first: before the first
/// line that starts with a date), in the file's own line endings.
pub fn insert_ledger_line(path: &Path, line: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let is_entry = |l: &str| l.len() > 12 && l.as_bytes()[..4].iter().all(u8::is_ascii_digit) && l.as_bytes()[4] == b'-' && l[10..].starts_with(" | ");
    let mut at = text.len();
    let mut pos = 0;
    for l in text.split_inclusive('\n') {
        if is_entry(l) {
            at = pos;
            break;
        }
        pos += l.len();
    }
    let mut out = String::with_capacity(text.len() + line.len() + 2);
    out.push_str(&text[..at]);
    if at == text.len() && !text.is_empty() && !text.ends_with('\n') {
        out.push_str(eol);
    }
    out.push_str(line);
    out.push_str(eol);
    out.push_str(&text[at..]);
    std::fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))
}
