//! How far a long piece of work is, told by its thread and read by whoever shows it: [`Progress`] is what the worker counts
//! into, [`Estimator`] makes one bar and the time left of it. Nobody has to read it: [`Progress::default`] works alone, and
//! [`Progress::telling`] calls back at each stage (a line for a command's output).
//!
//! Beside the stages, which follow each other, a worker may name the work that runs side by side ([`Progress::begin_work`]) and what
//! failed without ending it ([`Progress::failed`]); the parts of a page are made of those (`setup_parts.rs`).
//!
//! Work may be left for later while the worker runs ([`Progress::leave`]). A worker that has such work asks right before it begins
//! ([`Progress::wants`]) and says at its end what it went without ([`Progress::passed_by`]).

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

/// The stage in which a worker looks over what was made earlier ([`Progress::to_look_over`]).
pub const LOOK_STAGE: &str = "look";

/// No time is told before this much work was really done (not found ready).
pub const KNOWN_AFTER_S: Def<f32> = def!(float "ui.setup.known_after_s" = 8.0)
    .range(0.0, 600.0)
    .unit(Unit::Seconds)
    .help("Preparing: how long real work must have run before the time left is told")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// See [`KNOWN_AFTER_S`]: the share of everything that work must be too.
pub const KNOWN_AFTER_SHARE: Def<f32> = def!(float "ui.setup.known_after_share" = 0.02)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Preparing: the share of all work that must really be done before the time left is told")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// How far the bar goes, by time alone, in a stage that cannot say how much it has to do.
pub const UNKNOWN_MOST: Def<f32> = def!(float "ui.setup.unknown_most" = 0.95)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Preparing: the share of a stage of unknown length the bar may fill before the stage ends")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The seconds a weight of 1 is taken for while nothing is measured: for the bar's creep only, never for the time told.
pub const WEIGHT_S: Def<f32> = def!(float "ui.setup.weight_s" = 1.0)
    .range(0.01, 600.0)
    .unit(Unit::Seconds)
    .help("Preparing: the seconds a stage's weight of 1 stands for until real work was measured (moves the bar only)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Every tunable of the estimate.
pub const PROGRESS_TUNABLES: &[&dyn sf_tunables::AnyDef] = &[&KNOWN_AFTER_S, &KNOWN_AFTER_SHARE, &UNKNOWN_MOST, &WEIGHT_S];

/// A stage that ended.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StageDone {
    pub id: String,
    pub done: u64,
    /// How many of `done` were ready before.
    pub reused: u64,
    pub seconds: f64,
}

/// The stage under way.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StageNow {
    pub id: String,
    pub done: u64,
    pub reused: u64,
    /// 0: not known.
    pub total: u64,
    pub seconds: f64,
}

/// What [`Progress`] holds at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProgressSnapshot {
    pub stage: Option<StageNow>,
    pub finished: Vec<StageDone>,
    /// Since the [`Progress`] was made.
    pub seconds: f64,
}

/// When named work ran, in seconds since the [`Progress`] was made. A stage is work too.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorkTime {
    pub id: String,
    pub began: f64,
    /// None: it runs.
    pub ended: Option<f64>,
    /// It ended after the worker was asked to stop, so perhaps not whole.
    pub cut: bool,
}

/// Something that could not be made while the rest went on.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkFailure {
    /// The kind of product, or the name of the work.
    pub step: String,
    /// Why, in words for the player.
    pub line: String,
}

/// A word to the listener of [`Progress::telling`].
#[derive(Clone, Copy, Debug)]
pub enum StageNews<'a> {
    Began { id: &'a str, total: u64 },
    Ended(&'a StageDone),
}

type Clock = Box<dyn Fn() -> Duration + Send + Sync>;
type Listener = Box<dyn Fn(StageNews<'_>) + Send + Sync>;

#[derive(Default)]
struct Stages {
    open: Option<(String, u64, Duration)>,
    finished: Vec<StageDone>,
    works: Vec<WorkTime>,
    failures: Vec<WorkFailure>,
    /// Not wanted now.
    left: BTreeSet<String>,
    /// The worker asked for it and goes, or went, about it.
    taken: BTreeSet<String>,
    /// The worker asked for it and goes without.
    passed: BTreeSet<String>,
    /// The kinds of product to look over first.
    look_over: Vec<String>,
}

struct Shared {
    stages: Mutex<Stages>,
    done: AtomicU64,
    reused: AtomicU64,
    stop: AtomicBool,
    clock: Clock,
    listener: Option<Listener>,
}

/// How far the work is: a cheap clone goes to its thread (module docs). `add` may be called from many threads at once.
#[derive(Clone)]
pub struct Progress(Arc<Shared>);

impl Default for Progress {
    fn default() -> Self {
        let start = Instant::now();
        Self::new(Box::new(move || start.elapsed()), None)
    }
}

impl Progress {
    fn new(clock: Clock, listener: Option<Listener>) -> Self {
        let (done, reused, stop) = Default::default();
        Self(Arc::new(Shared { stages: Mutex::default(), done, reused, stop, clock, listener }))
    }

    /// One that calls `listener` when a stage begins and ends, on the worker's thread.
    pub fn telling(listener: impl Fn(StageNews<'_>) + Send + Sync + 'static) -> Self {
        let start = Instant::now();
        Self::new(Box::new(move || start.elapsed()), Some(Box::new(listener)))
    }

    /// One that asks `clock` for the time since it was made.
    pub fn with_clock(clock: impl Fn() -> Duration + Send + Sync + 'static) -> Self {
        Self::new(Box::new(clock), None)
    }

    fn stages(&self) -> MutexGuard<'_, Stages> {
        self.0.stages.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Stage `id` begins (one still open ends), with `total` things to do; 0: not known.
    pub fn begin(&self, id: &str, total: u64) {
        self.end();
        self.0.done.store(0, Ordering::Relaxed);
        self.0.reused.store(0, Ordering::Relaxed);
        self.stages().open = Some((id.to_owned(), total, (self.0.clock)()));
        self.begin_work(id);
        if let Some(tell) = &self.0.listener {
            tell(StageNews::Began { id, total });
        }
    }

    /// `n` more are done.
    pub fn add(&self, n: u64) {
        self.0.done.fetch_add(n, Ordering::Relaxed);
    }

    /// `n` of those told to [`Self::add`] were ready before, no work.
    pub fn reused(&self, n: u64) {
        self.0.reused.fetch_add(n, Ordering::Relaxed);
    }

    /// The open stage ends.
    pub fn end(&self) {
        let mut stages = self.stages();
        let Some((id, _, since)) = stages.open.take() else { return };
        let (done, reused) = self.counts();
        let ended = StageDone { id, done, reused, seconds: (self.0.clock)().saturating_sub(since).as_secs_f64() };
        stages.finished.push(ended.clone());
        drop(stages);
        self.end_work(&ended.id);
        if let Some(tell) = &self.0.listener {
            tell(StageNews::Ended(&ended));
        }
    }

    /// Work `id` begins, beside whatever else runs; one of that name still running ends.
    pub fn begin_work(&self, id: &str) {
        self.end_work(id);
        let began = (self.0.clock)().as_secs_f64();
        let mut stages = self.stages();
        stages.taken.insert(id.to_owned());
        stages.works.push(WorkTime { id: id.to_owned(), began, ended: None, cut: false });
    }

    /// Whether work `id`, whose turn it is, is to be done. The answer holds: after a yes it can no longer be left, after a no this worker
    /// goes without it, though it may be taken back.
    #[must_use]
    pub fn wants(&self, id: &str) -> bool {
        let mut stages = self.stages();
        let wanted = !stages.left.contains(id);
        if wanted { &mut stages.taken } else { &mut stages.passed }.insert(id.to_owned());
        wanted
    }

    /// The work the worker went without ([`Self::wants`]).
    #[must_use]
    pub fn passed_by(&self) -> Vec<String> {
        self.stages().passed.iter().cloned().collect()
    }

    /// Leaves `works` for later, together or, when any of them has begun, not at all: whether they are left.
    pub fn leave<'a>(&self, works: impl IntoIterator<Item = &'a String> + Clone) -> bool {
        let mut stages = self.stages();
        let free = !works.clone().into_iter().any(|id| stages.taken.contains(id));
        if free {
            stages.left.extend(works.into_iter().cloned());
        }
        free
    }

    /// `works` are wanted again. What the worker has already passed by it does not come back to.
    pub fn take_back<'a>(&self, works: impl IntoIterator<Item = &'a String>) {
        let mut stages = self.stages();
        for id in works {
            stages.left.remove(id);
        }
    }

    /// Asks the worker to look over what there is of these kinds of product before it begins, and to make the damaged ones anew.
    pub fn look_over(&self, kinds: Vec<String>) {
        self.stages().look_over = kinds;
    }

    /// What was asked for with [`Self::look_over`]. A worker that can do it does it as stage [`LOOK_STAGE`].
    #[must_use]
    pub fn to_look_over(&self) -> Vec<String> {
        self.stages().look_over.clone()
    }

    /// Work `id` ends.
    pub fn end_work(&self, id: &str) {
        let (now, cut) = ((self.0.clock)().as_secs_f64(), self.stopped());
        if let Some(work) = self.stages().works.iter_mut().find(|w| w.id == id && w.ended.is_none()) {
            (work.ended, work.cut) = (Some(now), cut);
        }
    }

    /// The open stage and all work still running end.
    pub fn end_all(&self) {
        self.end();
        let running: Vec<String> = self.stages().works.iter().filter(|w| w.ended.is_none()).map(|w| w.id.clone()).collect();
        for id in &running {
            self.end_work(id);
        }
    }

    /// Something of `step` (a kind of product, or work by its name) could not be made, and why; the work goes on.
    pub fn failed(&self, step: &str, line: impl Into<String>) {
        self.stages().failures.push(WorkFailure { step: step.to_owned(), line: line.into() });
    }

    /// The named work so far, in the order it began, and the clock it is told by.
    #[must_use]
    pub fn works(&self) -> (Vec<WorkTime>, f64) {
        (self.stages().works.clone(), (self.0.clock)().as_secs_f64())
    }

    /// What was told to [`Self::failed`].
    #[must_use]
    pub fn failures(&self) -> Vec<WorkFailure> {
        self.stages().failures.clone()
    }

    fn counts(&self) -> (u64, u64) {
        let done = self.0.done.load(Ordering::Relaxed);
        (done, self.0.reused.load(Ordering::Relaxed).min(done))
    }

    /// Whether the worker is asked to stop; it asks between two things and leaves with what it has kept.
    #[must_use]
    pub fn stopped(&self) -> bool {
        self.0.stop.load(Ordering::Relaxed)
    }

    /// Asks the worker to stop.
    pub fn stop(&self) {
        self.0.stop.store(true, Ordering::Relaxed);
    }

    #[must_use]
    pub fn snapshot(&self) -> ProgressSnapshot {
        let now = (self.0.clock)();
        let stages = self.stages();
        let (done, reused) = self.counts();
        let stage = stages.open.as_ref().map(|(id, total, since)| {
            StageNow { id: id.clone(), done, reused, total: *total, seconds: now.saturating_sub(*since).as_secs_f64() }
        });
        ProgressSnapshot { stage, finished: stages.finished.clone(), seconds: now.as_secs_f64() }
    }
}

/// [`PROGRESS_TUNABLES`]' values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EstimateRules {
    pub known_after_s: f32,
    pub known_after_share: f32,
    pub unknown_most: f32,
    pub weight_s: f32,
}

impl Default for EstimateRules {
    fn default() -> Self {
        Self {
            known_after_s: KNOWN_AFTER_S.default_value(),
            known_after_share: KNOWN_AFTER_SHARE.default_value(),
            unknown_most: UNKNOWN_MOST.default_value(),
            weight_s: WEIGHT_S.default_value(),
        }
    }
}

/// The bar and the time left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Estimate {
    /// 0 to 1, never less than before.
    pub fraction: f32,
    /// None: too little was really done to say.
    pub left: Option<Duration>,
    /// Part was ready before, so the rest may be too: `left` is the most it takes.
    pub at_most: bool,
}

/// [`Estimate`]s of one run of work, from its stages in the order they come with what each costs beside the others.
#[derive(Clone, Debug)]
pub struct Estimator {
    stages: Vec<(String, f64)>,
    pub rules: EstimateRules,
    shown: f32,
}

impl Estimator {
    #[must_use]
    pub fn new(stages: impl IntoIterator<Item = (String, f32)>, rules: EstimateRules) -> Self {
        let mut new = Self { stages: Vec::new(), rules, shown: 0.0 };
        new.weigh(stages);
        new
    }

    /// The stages cost something else from now on; the bar never goes back for it.
    pub fn weigh(&mut self, stages: impl IntoIterator<Item = (String, f32)>) {
        let sane = |w: f32| if w.is_finite() { f64::from(w.max(0.0)) } else { 0.0 };
        self.stages = stages.into_iter().map(|(id, w)| (id, sane(w))).collect();
    }

    pub fn update(&mut self, now: &ProgressSnapshot) -> Estimate {
        let estimate = estimate(&self.stages, &self.rules, now);
        self.shown = estimate.fraction.clamp(self.shown, 1.0);
        Estimate { fraction: self.shown, ..estimate }
    }
}

/// The arithmetic of [`Estimator::update`]. Pace: the seconds of real work by its weight; what was ready before is left out of
/// both. A listed stage passed over counts as passed; one no list has weighs as much as the listed ones do on average.
fn estimate(stages: &[(String, f64)], rules: &EstimateRules, now: &ProgressSnapshot) -> Estimate {
    #[allow(clippy::cast_precision_loss, reason = "counts of things")]
    let share = |n: u64, of: u64| if of == 0 { 0.0 } else { (n as f64 / of as f64).min(1.0) };
    #[allow(clippy::cast_precision_loss, reason = "a handful of stages")]
    let usual = if stages.is_empty() { 1.0 } else { stages.iter().map(|s| s.1).sum::<f64>() / stages.len() as f64 };
    let weight = |id: &str| stages.iter().find(|s| s.0 == id).map_or(usual, |s| s.1);
    let mut told: BTreeSet<&str> = BTreeSet::new();
    let (mut total, mut passed, mut to_do, mut work, mut seconds) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for stage in &now.finished {
        let w = if told.insert(&stage.id) { weight(&stage.id) } else { 0.0 };
        total += w;
        passed += w;
        let ready = share(stage.reused, stage.done);
        if ready < 1.0 {
            work += w * (1.0 - ready);
            seconds += stage.seconds;
        }
    }
    if let Some(stage) = &now.stage
        && told.insert(&stage.id)
    {
        let w = weight(&stage.id);
        let part = if stage.total > 0 {
            let (part, ready) = (share(stage.done, stage.total), share(stage.reused, stage.total));
            if ready == 0.0 || part > ready {
                work += w * (part - ready);
                seconds += stage.seconds;
            }
            part
        } else {
            let measured = (work > 0.0).then(|| seconds / work);
            let expected = w * measured.unwrap_or(f64::from(rules.weight_s));
            let part = if expected > 0.0 { (stage.seconds / expected).min(f64::from(rules.unknown_most)) } else { 0.0 };
            // Longer than expected slows the pace; without a measure it says nothing.
            if measured.is_some() {
                work += w * part;
                seconds += stage.seconds;
            }
            part
        };
        total += w;
        passed += w * part;
        to_do += w * (1.0 - part);
    }
    let reached = stages.iter().rposition(|s| told.contains(s.0.as_str())).unwrap_or(0);
    for (i, (id, w)) in stages.iter().enumerate() {
        if !told.contains(id.as_str()) {
            total += w;
            *(if i < reached { &mut passed } else { &mut to_do }) += w;
        }
    }
    let known = work > 0.0 && work >= total * f64::from(rules.known_after_share) && seconds >= f64::from(rules.known_after_s);
    #[allow(clippy::cast_possible_truncation, reason = "a fraction")]
    Estimate {
        fraction: if total > 0.0 { (passed / total) as f32 } else { 0.0 },
        left: known.then(|| Duration::try_from_secs_f64(to_do * seconds / work).unwrap_or(Duration::MAX)),
        at_most: now.finished.iter().any(|s| s.reused > 0) || now.stage.as_ref().is_some_and(|s| s.reused > 0),
    }
}

/// The whole minutes to tell for `left`, 0 for less than one. `shown`, the number told before, stays until it is a whole
/// minute off, so it does not flicker; with `at_most` it is never less than `left`.
#[must_use]
pub fn minutes_shown(left: Duration, at_most: bool, shown: Option<u32>) -> u32 {
    let minutes = left.as_secs_f64() / 60.0;
    let keep = shown.filter(|&n| {
        let over = f64::from(n) - minutes;
        if at_most { n > 0 && (0.0..2.0).contains(&over) } else if n == 0 { minutes < 1.5 } else { minutes >= 1.0 && over.abs() < 1.0 }
    });
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "minutes, not negative; `as` saturates")]
    keep.unwrap_or(if at_most { minutes.ceil().max(1.0) } else if minutes < 1.0 { 0.0 } else { minutes.round() } as u32)
}
