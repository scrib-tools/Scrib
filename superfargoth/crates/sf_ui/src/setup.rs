//! The first start: what has to be there before the game can run. The steps are `ui.setup_step` records ([`SetupStepDef`]):
//! a folder to find, or work over a verb the host registers ([`SetupVerbs`]); one more step is one more record.
//! [`SetupRun`] checks them and carries them out, the work on a thread of its own; a screen shows its [`SetupState`].

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::{Builder, JoinHandle};

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError};

use crate::own_file::{self, OwnFileError};
use crate::progress::{EstimateRules, Estimator, Progress, StageDone, WorkTime, minutes_shown};
use crate::setup_folders::find_in;
use crate::setup_parts::{PartKept, PartState, SetupPartDef, Stocks};

mod parts;

/// Record kind of [`SetupStepDef`].
pub const SETUP_STEP_KIND: &str = "ui.setup_step";

/// Registers [`SETUP_STEP_KIND`].
pub fn register_setup_kind(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<SetupStepDef>(SETUP_STEP_KIND)
}

fn yes() -> bool {
    true
}

/// `ui.setup_step`: one step of the first start. Its texts are keys of strings, or plain text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupStepDef {
    pub label: String,
    #[serde(default)]
    pub note: String,
    /// Lowest first; ties in record order.
    #[serde(default)]
    pub order: i32,
    /// Without it the player may go on without the step.
    #[serde(default = "yes")]
    pub required: bool,
    pub kind: SetupKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum SetupKind {
    /// A folder that holds any of `holds` (none given: any folder), whatever the case of their letters; another one is refused. What it
    /// lacks of `expects` is only told ([`SetupRun::lacking`]): whether the folder serves without it the work knows, not the step.
    Folder {
        #[serde(default)]
        holds: Vec<String>,
        #[serde(default)]
        expects: Vec<SetupFile>,
        /// What a folder without any of `holds` is told to lack.
        #[serde(default)]
        missing: String,
    },
    /// The host's verb `run`, after the steps `needs`.
    Work {
        run: String,
        #[serde(default)]
        needs: Vec<String>,
        /// In the order the verb reports them.
        #[serde(default)]
        stages: Vec<SetupStage>,
        /// What a page lists of it; none: the step is its own one part.
        #[serde(default)]
        parts: Vec<SetupPartDef>,
    },
}

/// A path a whole folder has.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupFile {
    pub path: String,
    /// Only expected beside this path; empty: always.
    #[serde(default)]
    pub beside: String,
    /// What a folder without it is told to lack; empty: the path itself.
    #[serde(default)]
    pub missing: String,
}

/// A stage of a verb's work, as it tells [`Progress::begin`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupStage {
    pub id: String,
    pub label: String,
    /// What it costs beside the others, about its seconds on a usual machine.
    pub weight: f32,
    /// Work that runs inside it and may be left for later, with what each costs: without some the stage costs what the others come to, at
    /// most its `weight`.
    #[serde(default)]
    pub holds: BTreeMap<String, f32>,
}

/// A step with its record's id.
#[derive(Clone, Debug, PartialEq)]
pub struct SetupStep {
    pub id: String,
    pub def: SetupStepDef,
}

/// The steps of `db`, first to last.
#[must_use]
pub fn setup_steps(db: &RecordDb) -> Vec<SetupStep> {
    let mut steps: Vec<_> = db.iter::<SetupStepDef>().map(|(id, def)| SetupStep { id: id.to_string(), def: def.clone() }).collect();
    steps.sort_by_key(|step| step.def.order);
    steps
}

/// The folders found, by their steps' ids.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folders(BTreeMap<String, PathBuf>);

impl Folders {
    #[must_use]
    pub fn get(&self, step: &str) -> Option<&Path> {
        self.0.get(step).map(PathBuf::as_path)
    }

    pub fn set(&mut self, step: impl Into<String>, folder: impl Into<PathBuf>) {
        self.0.insert(step.into(), folder.into());
    }
}

/// How a verb's work stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupCheck {
    Done,
    /// Done for what is there now, but for the work a run was told to leave ([`Progress::passed_by`]). Which that was is kept with the parts, by
    /// what they were made from: a verb that gives this answer gives [`SetupVerbs::made_from`] too, or its work is asked for again.
    DoneButLeft,
    /// Never done, or not to its end.
    Missing,
    /// Done, but for something else than is there now; `usable`: the game runs with it as it is.
    Changed { usable: bool },
}

/// How the work stands, or why nobody can say ([`SetupVerbs::with`]).
pub type SetupLook = Result<SetupCheck, SetupReason>;

impl From<SetupCheck> for SetupLook {
    fn from(check: SetupCheck) -> Self {
        Ok(check)
    }
}

/// Why a verb left its work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetupError {
    /// It was asked to ([`Progress::stopped`]); no failure.
    Stopped,
    /// In words for the player.
    Failed(String),
}

impl From<String> for SetupError {
    fn from(reason: String) -> Self {
        Self::Failed(reason)
    }
}

type Check = Arc<dyn Fn(&Folders) -> SetupLook + Send + Sync>;
type Action = Arc<dyn Fn(&Folders, &Progress) -> Result<(), SetupError> + Send + Sync>;

type Content = Arc<dyn Fn(&Folders) -> Option<String> + Send + Sync>;
type Stock = Arc<dyn Fn(&Folders) -> Stocks + Send + Sync>;

#[derive(Clone)]
struct Verb {
    check: Check,
    action: Action,
    content: Option<Content>,
    stock: Option<Stock>,
    looks_over: bool,
}

/// What the host can do, by the names the records use.
#[derive(Clone, Default)]
pub struct SetupVerbs(BTreeMap<String, Verb>);

impl SetupVerbs {
    /// Verb `name`. The action keeps what it finished, so a second run goes on from there. A check that fails (what it compares with does
    /// not read, and the action would trip over the same) is told as [`SetupState::Failed`] before any work; "try again" looks again.
    #[must_use]
    pub fn with<L: Into<SetupLook>>(
        mut self,
        name: &str,
        check: impl Fn(&Folders) -> L + Send + Sync + 'static,
        action: impl Fn(&Folders, &Progress) -> Result<(), SetupError> + Send + Sync + 'static,
    ) -> Self {
        self.0.insert(name.to_owned(), Verb { check: Arc::new(move |folders| check(folders).into()), action: Arc::new(action), content: None, stock: None, looks_over: false });
        self
    }

    /// Verb `name` looks over what it made earlier when it is asked to ([`Progress::to_look_over`]): its parts can be prepared again one by one.
    #[must_use]
    pub fn looks_over(mut self, name: &str) -> Self {
        if let Some(verb) = self.0.get_mut(name) {
            verb.looks_over = true;
        }
        self
    }

    /// What verb `name` works from, in a word that is another one as soon as that changes (a hash); none: not known. Asked after a check, on
    /// the frame, so it gives what the check found. With it a failure the player starts the game with all the same is not asked for again
    /// ([`SetupChoices::accepted`]).
    #[must_use]
    pub fn made_from(mut self, name: &str, content: impl Fn(&Folders) -> Option<String> + Send + Sync + 'static) -> Self {
        if let Some(verb) = self.0.get_mut(name) {
            verb.content = Some(Arc::new(content));
        }
        self
    }

    /// What is there of the products of verb `name`, by their kinds ([`SetupPartDef::steps`]): the sizes of its parts. Asked after each check, off the
    /// frame.
    #[must_use]
    pub fn stocks(mut self, name: &str, stock: impl Fn(&Folders) -> Stocks + Send + Sync + 'static) -> Self {
        if let Some(verb) = self.0.get_mut(name) {
            verb.stock = Some(Arc::new(stock));
        }
        self
    }
}

/// A place where the folder of `step` may be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetupPlace {
    pub step: String,
    pub path: PathBuf,
    /// Where the host has it from (a store's name); empty: the player's own choice of another day.
    pub origin: String,
    /// The host was told this very folder (a command line): it comes before the player's choice, and no other is taken in its place.
    pub given: bool,
}

impl SetupPlace {
    /// The host came upon it: neither told nor chosen.
    fn found(&self) -> bool {
        !self.given && !self.origin.is_empty()
    }
}

/// What the player chose and how far it came, a file of its own.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SetupChoices {
    pub folders: BTreeMap<String, PathBuf>,
    /// Steps the player goes without.
    pub skipped: BTreeSet<String>,
    /// Work that began and did not end.
    pub begun: BTreeSet<String>,
    /// Work that failed and whose failure the player read and started with, and what it was made from ([`SetupVerbs::made_from`]): done, for
    /// exactly that.
    pub accepted: BTreeMap<String, String>,
    /// By step and part: how long it took and what went wrong the last time.
    pub parts: BTreeMap<String, BTreeMap<String, PartKept>>,
}

impl SetupChoices {
    /// None without a file.
    pub fn read(path: &Path) -> Result<Option<Self>, OwnFileError> {
        own_file::read(path)
    }

    /// Whole or not at all; a file there that does not read is moved aside first, returns where to.
    pub fn write(&self, path: &Path) -> Result<Option<PathBuf>, OwnFileError> {
        own_file::write(path, self)
    }
}

/// What the host brings.
#[derive(Clone, Default)]
pub struct SetupPlan {
    pub steps: Vec<SetupStep>,
    pub places: Vec<SetupPlace>,
    pub verbs: SetupVerbs,
    /// The file of [`SetupChoices`]; none: nothing is remembered.
    pub choices: Option<PathBuf>,
    pub rules: EstimateRules,
    /// What could not be read of the steps, in the reader's words: then nothing is ready, and the player reads why.
    pub faults: Vec<String>,
    /// Work that is done is done over: its action looks at everything again.
    pub again: bool,
}

/// Why something was refused or failed. Its own text is for logs; a screen words it.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SetupReason {
    /// The verb's own words.
    #[error("{0}")]
    Said(String),
    #[error("it broke off: {0}")]
    Panicked(String),
    #[error("it ended without being done")]
    Unfinished,
    #[error("no verb `{0}`")]
    UnknownVerb(String),
    #[error("no step `{0}`")]
    UnknownNeed(String),
    #[error("it waits for itself")]
    Circle,
    #[error("no thread: {0}")]
    NoThread(String),
    /// The folder is not there.
    #[error("no such folder")]
    NoFolder,
    /// The folder lacks this ([`SetupKind::Folder`]'s `missing`).
    #[error("the folder lacks {0}")]
    Lacks(String),
    #[error("the choices' file: {0}")]
    File(String),
    /// The records of the steps: none, or not all could be read.
    #[error("the steps' records: {0}")]
    Records(String),
}

/// What the player has to know or do now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetupState {
    /// Folders or work are looked at, off the frame.
    Checking,
    /// The folder of `step` is wanted; `refused`: the one just chosen, and why not.
    Folder { step: String, refused: Option<(PathBuf, SetupReason)> },
    /// One press starts the work; `without`: the game may start as it is.
    Ready { why: SetupWhy, without: bool },
    Working,
    /// Asked to stop, not stopped yet.
    Stopping,
    /// `usable`: the game may start all the same; `skip`: this step may be left out and the rest goes on.
    Failed { step: String, reason: SetupReason, usable: bool, skip: bool },
    /// `complete`: nothing was left out.
    Finished { complete: bool },
}

/// Why there is work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupWhy {
    Never,
    /// It was stopped, or broke off, on the way.
    Stopped,
    Changed,
    /// It is done; the player wants it looked over ([`SetupPlan::again`]).
    Again,
}

/// The one bar over all the work of a run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetupNow {
    pub step: String,
    /// The stage's label; empty for one no record names.
    pub stage: String,
    pub fraction: f32,
    /// [`minutes_shown`]; none: not known yet.
    pub minutes: Option<u32>,
    pub at_most: bool,
}

type Checks = BTreeMap<String, Result<SetupCheck, SetupReason>>;

/// What a look at the folders found.
struct Looked {
    checks: Checks,
    /// By the folders' steps ([`lacking`]).
    lacking: BTreeMap<String, Vec<String>>,
    /// By the steps with work.
    stocks: BTreeMap<String, Stocks>,
}

struct Outcome {
    result: Result<(), Result<SetupError, String>>,
    check: Result<SetupCheck, SetupReason>,
    stocks: Option<Stocks>,
    /// [`Progress::works`]: what is open was open when it broke off or was stopped.
    works: (Vec<WorkTime>, f64),
}

enum Job {
    /// Checks after a choice; the folder with its step, or why not.
    Look(JoinHandle<Result<Looked, SetupReason>>, Option<(String, PathBuf)>),
    Work(JoinHandle<Outcome>, String),
}

/// The steps' state machine (module docs). Dropping it asks its worker to stop and does not wait.
pub struct SetupRun {
    plan: SetupPlan,
    choices: SetupChoices,
    folders: Folders,
    checks: Checks,
    /// The steps whose verb itself says that the work came to its end, whatever became of that in `checks`: only then is what a part
    /// made also where the game finds it.
    ended: BTreeSet<String>,
    lacking: BTreeMap<String, Vec<String>>,
    stocks: BTreeMap<String, Stocks>,
    /// Steps that cannot work as their records are.
    broken: BTreeMap<String, SetupReason>,
    /// The required steps and what they need.
    wanted: BTreeSet<String>,
    state: SetupState,
    /// What [`Self::keep_folder`] goes back to, while another folder is wanted.
    before: Option<SetupState>,
    job: Option<Job>,
    queue: VecDeque<String>,
    /// The steps of the run under way or the last one, in its order.
    ran: Vec<String>,
    progress: Progress,
    past: Vec<StageDone>,
    estimator: Estimator,
    now: SetupNow,
    stopped: bool,
    issues: Vec<(String, SetupReason)>,
}

impl Drop for SetupRun {
    fn drop(&mut self) {
        self.progress.stop();
    }
}

fn panic_words(panic: &(dyn Any + Send)) -> String {
    let words = panic.downcast_ref::<String>().map(String::as_str).or_else(|| panic.downcast_ref::<&str>().copied());
    words.unwrap_or("?").to_owned()
}

/// Whether `folder` can be what a step looks for.
fn judge(kind: &SetupKind, folder: &Path) -> Result<(), SetupReason> {
    let SetupKind::Folder { holds, missing, .. } = kind else { return Ok(()) };
    if !folder.is_dir() {
        return Err(SetupReason::NoFolder);
    }
    let right = holds.is_empty() || holds.iter().any(|path| find_in(folder, path).is_some());
    if right { Ok(()) } else { Err(SetupReason::Lacks(missing.clone())) }
}

/// What `folder` lacks of what a step expects in it, in the record's words.
fn lacking(kind: &SetupKind, folder: &Path) -> Vec<String> {
    let SetupKind::Folder { expects, .. } = kind else { return Vec::new() };
    let there = |path: &str| find_in(folder, path).is_some();
    let lacks = expects.iter().filter(|file| (file.beside.is_empty() || there(&file.beside)) && !there(&file.path));
    lacks.map(|file| if file.missing.is_empty() { &file.path } else { &file.missing }.clone()).collect()
}

fn check(plan: &SetupPlan, step: &str, folders: &Folders) -> Option<Result<SetupCheck, SetupReason>> {
    let def = &plan.steps.iter().find(|s| s.id == step)?.def;
    let SetupKind::Work { run, needs, .. } = &def.kind else { return None };
    let folder = |id: &String| plan.steps.iter().any(|s| s.id == *id && matches!(s.def.kind, SetupKind::Folder { .. }));
    if needs.iter().any(|need| folder(need) && folders.get(need).is_none()) {
        return None;
    }
    let verb = plan.verbs.0.get(run)?;
    Some(catch_unwind(AssertUnwindSafe(|| (verb.check)(folders))).unwrap_or_else(|panic| Err(SetupReason::Panicked(panic_words(&*panic)))))
}

fn look_at(plan: &SetupPlan, folders: &Folders) -> Looked {
    let checks = plan.steps.iter().filter_map(|s| Some((s.id.clone(), check(plan, &s.id, folders)?))).collect();
    let stocks = plan.steps.iter().filter_map(|s| Some((s.id.clone(), stocks_of(plan, &s.id, folders)?))).collect();
    Looked { checks, lacking: lacks(plan, folders), stocks }
}

/// None: the host does not say, or could not.
fn stocks_of(plan: &SetupPlan, step: &str, folders: &Folders) -> Option<Stocks> {
    let SetupKind::Work { run, .. } = &plan.steps.iter().find(|s| s.id == step)?.def.kind else { return None };
    let stock = plan.verbs.0.get(run)?.stock.as_ref()?;
    catch_unwind(AssertUnwindSafe(|| stock(folders))).ok()
}

fn lacks(plan: &SetupPlan, folders: &Folders) -> BTreeMap<String, Vec<String>> {
    plan.steps.iter().filter_map(|s| Some((s.id.clone(), lacking(&s.def.kind, folders.get(&s.id)?)))).collect()
}

impl SetupRun {
    /// Looks at every step, on this thread. Nothing to do: [`SetupState::Finished`] at once.
    #[must_use]
    pub fn start(plan: SetupPlan) -> Self {
        let (mut run, mut refused) = Self::with_folders(plan);
        run.saw(look_at(&run.plan, &run.folders));
        run.settle();
        if let SetupState::Folder { step, refused: why } = &mut run.state {
            *why = refused.remove(step);
        }
        run
    }

    /// As [`Self::start`], but the checks run off the frame: it begins in [`SetupState::Checking`], unless a folder is wanted first.
    #[must_use]
    pub fn start_looking(plan: SetupPlan) -> Self {
        let (mut run, mut refused) = Self::with_folders(plan);
        run.state = run.next();
        if let SetupState::Folder { step, refused: why } = &mut run.state {
            *why = refused.remove(step);
        } else {
            run.look_again();
        }
        run
    }

    /// The plan with the folders that serve, and those that were given and do not.
    fn with_folders(plan: SetupPlan) -> (Self, BTreeMap<String, (PathBuf, SetupReason)>) {
        let mut issues = Vec::new();
        let read = plan.choices.as_deref().map(SetupChoices::read).transpose();
        let choices = read.unwrap_or_else(|e| {
            issues.push((String::new(), SetupReason::File(e.to_string())));
            None
        });
        let mut run = Self {
            choices: choices.flatten().unwrap_or_default(),
            folders: Folders::default(),
            checks: Checks::new(),
            ended: BTreeSet::new(),
            lacking: BTreeMap::new(),
            stocks: BTreeMap::new(),
            broken: BTreeMap::new(),
            wanted: BTreeSet::new(),
            state: SetupState::Checking,
            before: None,
            job: None,
            queue: VecDeque::new(),
            ran: Vec::new(),
            progress: Progress::default(),
            past: Vec::new(),
            estimator: Estimator::new([], plan.rules),
            now: SetupNow::default(),
            stopped: false,
            issues,
            plan,
        };
        let steps = run.plan.steps.clone();
        run.forget_wrong_left();
        let mut refused = BTreeMap::new();
        for step in &steps {
            if step.def.required {
                run.want(&step.id);
            }
            if let Some(reason) = run.fault(&step.id, &mut Vec::new()) {
                run.issues.push((step.id.clone(), reason.clone()));
                run.broken.insert(step.id.clone(), reason);
            }
            if !matches!(step.def.kind, SetupKind::Folder { .. }) {
                continue;
            }
            // Serves, but not whole: only when no other found place is.
            let mut partial = None;
            for place in run.places(&step.id) {
                match judge(&step.def.kind, &place.path) {
                    Ok(()) if place.found() && !lacking(&step.def.kind, &place.path).is_empty() => {
                        partial.get_or_insert(place.path);
                        continue;
                    }
                    Ok(()) => run.folders.set(&step.id, place.path),
                    Err(reason) if place.given => _ = refused.insert(step.id.clone(), (place.path, reason)),
                    Err(_) => continue,
                }
                partial = None;
                break;
            }
            if let Some(path) = partial {
                run.folders.set(&step.id, path);
            }
        }
        (run, refused)
    }

    fn saw(&mut self, looked: Looked) {
        let whole: Vec<String> = looked.checks.iter().filter(|(_, check)| **check == Ok(SetupCheck::Done)).map(|(step, _)| step.clone()).collect();
        // Every one, not up to the first with news.
        let news = whole.iter().filter(|step| self.none_left(step)).count();
        if news > 0 {
            self.remember();
        }
        let ended = looked.checks.iter().filter(|(_, check)| matches!(check, Ok(SetupCheck::Done | SetupCheck::DoneButLeft)));
        self.ended = ended.map(|(step, _)| step.clone()).collect();
        self.checks = self.not_left_open(looked.checks);
        self.lacking = looked.lacking;
        self.stocks = looked.stocks;
    }

    /// A check knows what is there, not whether the work came to its end: done, but failed or broken off before
    /// ([`SetupChoices::begun`]), or to be done over, is work to do that the game can run without. A failure the player knows is none.
    fn not_left_open(&self, mut checks: Checks) -> Checks {
        for (step, check) in &mut checks {
            let left_open = self.plan.again || self.choices.begun.contains(step);
            match check {
                Ok(SetupCheck::Done | SetupCheck::DoneButLeft) if left_open => *check = Ok(SetupCheck::Changed { usable: true }),
                Ok(SetupCheck::Changed { usable: true } | SetupCheck::DoneButLeft) if !left_open => {
                    let accepted = self.choices.accepted.get(step);
                    if accepted.is_some() && accepted == self.made_from(step).as_ref() {
                        *check = Ok(SetupCheck::Done);
                    }
                }
                _ => {}
            }
        }
        checks
    }

    fn made_from(&self, step: &str) -> Option<String> {
        let Some(SetupKind::Work { run, .. }) = self.step(step).map(|s| &s.def.kind) else { return None };
        self.plan.verbs.0.get(run)?.content.as_ref()?(&self.folders)
    }

    fn want(&mut self, step: &str) {
        if self.wanted.insert(step.to_owned())
            && let Some(SetupKind::Work { needs, .. }) = self.step(step).map(|s| s.def.kind.clone())
        {
            for need in &needs {
                self.want(need);
            }
        }
    }

    fn fault(&self, step: &str, above: &mut Vec<String>) -> Option<SetupReason> {
        let Some(found) = self.step(step) else { return Some(SetupReason::UnknownNeed(step.to_owned())) };
        let SetupKind::Work { run, needs, .. } = &found.def.kind else { return None };
        if !self.plan.verbs.0.contains_key(run) {
            return Some(SetupReason::UnknownVerb(run.clone()));
        }
        if above.iter().any(|id| id == step) {
            return Some(SetupReason::Circle);
        }
        above.push(step.to_owned());
        let fault = needs.iter().find_map(|need| self.fault(need, above));
        above.pop();
        fault
    }

    #[must_use]
    pub fn state(&self) -> &SetupState {
        &self.state
    }

    #[must_use]
    pub fn steps(&self) -> &[SetupStep] {
        &self.plan.steps
    }

    #[must_use]
    pub fn step(&self, id: &str) -> Option<&SetupStep> {
        self.plan.steps.iter().find(|s| s.id == id)
    }

    #[must_use]
    pub fn folders(&self) -> &Folders {
        &self.folders
    }

    /// What the folder of `step` lacks of what a whole one has, as of the last look at it. It is taken all the same.
    #[must_use]
    pub fn lacking(&self, step: &str) -> &[String] {
        self.lacking.get(step).map_or(&[], Vec::as_slice)
    }

    /// The bar, as of the last [`Self::poll`].
    #[must_use]
    pub fn now(&self) -> &SetupNow {
        &self.now
    }

    /// Other rules for the bar and the time left, from now on.
    pub fn set_rules(&mut self, rules: EstimateRules) {
        (self.plan.rules, self.estimator.rules) = (rules, rules);
    }

    /// Where the folder of `step` was looked for: what the host was given, the player's own choice, the rest.
    #[must_use]
    pub fn places(&self, step: &str) -> Vec<SetupPlace> {
        let own = self.choices.folders.get(step).map(|path| SetupPlace { step: step.into(), path: path.clone(), origin: String::new(), given: false });
        let of = |given: bool| self.plan.places.iter().filter(move |p| p.step == step && p.given == given).cloned();
        of(true).chain(own).chain(of(false)).collect()
    }

    /// What is wrong with the records or the choices' file since the last call, by step.
    pub fn take_issues(&mut self) -> Vec<(String, SetupReason)> {
        std::mem::take(&mut self.issues)
    }

    fn left_out(&self, step: &SetupStep) -> bool {
        self.broken.contains_key(&step.id) || (!self.wanted.contains(&step.id) && self.choices.skipped.contains(&step.id))
    }

    fn done(&self, step: &str) -> bool {
        self.folders.get(step).is_some() || self.checks.get(step) == Some(&Ok(SetupCheck::Done)) || self.done_but_left(step)
    }

    /// The work to do, what others need first; `again` is done over.
    fn to_do(&self, again: &[String]) -> VecDeque<String> {
        let mut queue = VecDeque::new();
        let next = |queue: &VecDeque<String>| {
            self.plan.steps.iter().find(|s| {
                let SetupKind::Work { needs, .. } = &s.def.kind else { return false };
                let open = matches!(self.checks.get(&s.id), Some(Ok(check)) if *check != SetupCheck::Done) && !self.done(&s.id);
                (open || again.contains(&s.id)) && !self.all_left(&s.id) && !queue.contains(&s.id) && !self.left_out(s) && needs.iter().all(|need| self.done(need) || queue.contains(need))
            })
        };
        while let Some(step) = next(&queue) {
            queue.push_back(step.id.clone());
        }
        queue
    }

    /// Everything the game cannot do without is there.
    fn usable(&self) -> bool {
        if self.no_steps().is_some() {
            return false;
        }
        let usable = |id: &String| self.done(id) || self.checks.get(id) == Some(&Ok(SetupCheck::Changed { usable: true })) || self.checks.get(id) == Some(&Ok(SetupCheck::DoneButLeft));
        self.wanted.iter().all(usable)
    }

    fn failed(&self, step: &str, reason: SetupReason) -> SetupState {
        let usable = self.usable();
        SetupState::Failed { step: step.into(), reason, usable, skip: !usable && !step.is_empty() && !self.wanted.contains(step) }
    }

    fn settle(&mut self) {
        self.before = None;
        self.state = self.next();
    }

    fn no_steps(&self) -> Option<SetupReason> {
        let fault = self.plan.faults.first().cloned();
        fault.or_else(|| self.plan.steps.is_empty().then(|| "none".to_owned())).map(SetupReason::Records)
    }

    fn next(&self) -> SetupState {
        if let Some(reason) = self.no_steps() {
            return self.failed("", reason);
        }
        if let Some((step, reason)) = self.broken.iter().find(|(step, _)| self.wanted.contains(*step)) {
            return self.failed(step, reason.clone());
        }
        let folder = |s: &&SetupStep| matches!(s.def.kind, SetupKind::Folder { .. }) && !self.done(&s.id) && !self.left_out(s);
        if let Some(step) = self.plan.steps.iter().find(folder) {
            return SetupState::Folder { step: step.id.clone(), refused: None };
        }
        let fault = self.plan.steps.iter().filter(|s| !self.left_out(s)).find_map(|s| Some((s, self.checks.get(&s.id)?.as_ref().err()?)));
        if let Some((step, reason)) = fault {
            return self.failed(&step.id, reason.clone());
        }
        let work = self.to_do(&[]);
        if work.is_empty() {
            return match self.wanted.iter().find(|id| !self.done(id)) {
                Some(step) => self.failed(step, SetupReason::Unfinished),
                None => SetupState::Finished { complete: self.plan.steps.iter().all(|s| self.done(&s.id) && !self.leaves(&s.id)) },
            };
        }
        let changed = |id: &String| matches!(self.checks.get(id), Some(Ok(SetupCheck::Changed { .. })));
        let taken_back = |id: &String| self.checks.get(id) == Some(&Ok(SetupCheck::DoneButLeft));
        let why = if self.stopped || work.iter().any(|id| self.choices.begun.contains(id) || taken_back(id)) {
            SetupWhy::Stopped
        } else if work.iter().any(changed) {
            if self.plan.again { SetupWhy::Again } else { SetupWhy::Changed }
        } else {
            SetupWhy::Never
        };
        SetupState::Ready { why, without: self.usable() }
    }

    fn remember(&mut self) {
        if let Some(Err(e)) = self.plan.choices.as_deref().map(|path| self.choices.write(path)) {
            self.issues.push((String::new(), SetupReason::File(e.to_string())));
        }
    }

    /// The folders the failed step works with, by their steps: another one may be what it lacks.
    #[must_use]
    pub fn failed_folders(&self) -> Vec<String> {
        let SetupState::Failed { step, .. } = &self.state else { return Vec::new() };
        let Some(SetupKind::Work { needs, .. }) = self.step(step).map(|s| &s.def.kind) else { return Vec::new() };
        needs.iter().filter(|need| self.folders.get(need).is_some()).cloned().collect()
    }

    /// Another folder for `step` is wanted, though it has one. Not while anything runs or is looked at.
    pub fn change_folder(&mut self, step: &str) {
        let still = matches!(self.state, SetupState::Ready { .. } | SetupState::Failed { .. } | SetupState::Finished { .. });
        if still && self.step(step).is_some_and(|s| matches!(s.def.kind, SetupKind::Folder { .. })) {
            let wanted = SetupState::Folder { step: step.into(), refused: None };
            self.before = Some(std::mem::replace(&mut self.state, wanted));
        }
    }

    /// Back from [`Self::change_folder`], where there is a folder already: all is as it was, also after a refused one.
    pub fn keep_folder(&mut self) {
        if matches!(&self.state, SetupState::Folder { step, .. } if self.done(step))
            && let Some(before) = self.before.take()
        {
            self.state = before;
        }
    }

    /// The player's folder for the step that wants one; a file stands for the folder it is in. The answer comes with a later
    /// [`Self::poll`].
    pub fn take_folder(&mut self, folder: impl Into<PathBuf>) {
        let SetupState::Folder { step, .. } = &self.state else { return };
        let (step, mut folder) = (step.clone(), folder.into());
        // Kept for later starts, which may begin somewhere else.
        folder = std::path::absolute(&folder).unwrap_or(folder);
        let Some(kind) = self.step(&step).map(|s| s.def.kind.clone()) else { return };
        let (plan, mut folders, chosen) = (self.plan.clone(), self.folders.clone(), folder.clone());
        self.look(Some((step.clone(), chosen)), move || {
            if folder.is_file() {
                folder.pop();
            }
            judge(&kind, &folder)?;
            folders.set(step, folder);
            Ok(look_at(&plan, &folders))
        });
    }

    fn look(&mut self, folder: Option<(String, PathBuf)>, look: impl FnOnce() -> Result<Looked, SetupReason> + Send + 'static) {
        self.state = SetupState::Checking;
        match Builder::new().name("setup check".into()).spawn(look) {
            Ok(handle) => self.job = Some(Job::Look(handle, folder)),
            Err(e) => self.state = self.failed("", SetupReason::NoThread(e.to_string())),
        }
    }

    /// Checks every step again, off the frame: something they are made from may be another now. Not while work runs or a folder is wanted.
    pub fn look_again(&mut self) {
        let busy = self.job.is_some() || matches!(self.state, SetupState::Folder { .. } | SetupState::Working | SetupState::Stopping);
        if !busy {
            let (plan, folders) = (self.plan.clone(), self.folders.clone());
            self.look(None, move || Ok(look_at(&plan, &folders)));
        }
    }

    /// Everything that is not ready is made, whatever [`SetupState`] has no work or failed: also a part that failed in work that ended.
    pub fn prepare_open(&mut self) {
        match self.state {
            SetupState::Ready { .. } => self.prepare(),
            SetupState::Failed { .. } => self.try_again(),
            SetupState::Finished { .. } => {
                let open = |step: &&SetupStep| self.parts_of(step).iter().any(|p| !matches!(p.state, PartState::Ready | PartState::Left));
                let work = self.plan.steps.iter().filter(|s| matches!(s.def.kind, SetupKind::Work { .. }) && !self.left_out(s));
                let again: Vec<String> = work.filter(open).map(|s| s.id.clone()).collect();
                let work = self.to_do(&again);
                if !work.is_empty() {
                    self.begin(work);
                }
            }
            _ => {}
        }
    }

    /// [`SetupState::Ready`]: starts the work.
    pub fn prepare(&mut self) {
        if matches!(self.state, SetupState::Ready { .. }) {
            self.begin(self.to_do(&[]));
        }
    }

    /// [`SetupState::Failed`]: does it over; what is finished stays.
    pub fn try_again(&mut self) {
        let SetupState::Failed { step, .. } = &self.state else { return };
        let ran = matches!(self.checks.get(step), Some(Ok(_)));
        let work = self.to_do(if ran { std::slice::from_ref(step) } else { &[] });
        if ran && !work.is_empty() {
            return self.begin(work);
        }
        self.look_again();
    }

    /// Starts the game as it is, where [`SetupState`] allows it. Optional work never done is not asked for again, nor is a failure, as long
    /// as the work would be made from the same ([`SetupChoices::accepted`]).
    pub fn start_without(&mut self) {
        match &self.state {
            SetupState::Ready { without: true, .. } => {
                let never: Vec<_> = self.to_do(&[]).into_iter().filter(|id| self.checks.get(id) == Some(&Ok(SetupCheck::Missing))).collect();
                self.choices.skipped.extend(never);
                self.remember();
            }
            SetupState::Failed { step, usable: true, .. } => {
                if let Some(content) = self.made_from(step) {
                    self.choices.begun.remove(step);
                    self.choices.accepted.insert(step.clone(), content);
                    self.remember();
                }
            }
            _ => return,
        }
        self.state = SetupState::Finished { complete: false };
    }

    /// Whether the step whose folder is wanted may be left out ([`Self::skip`]).
    #[must_use]
    pub fn may_skip(&self) -> bool {
        matches!(&self.state, SetupState::Folder { step, .. } if !self.wanted.contains(step))
    }

    /// Leaves out the optional step that is asked for or failed, for good, and goes on.
    pub fn skip(&mut self) {
        let (step, go_on) = match &self.state {
            SetupState::Folder { step, .. } => (step.clone(), false),
            SetupState::Failed { step, skip: true, .. } => (step.clone(), true),
            _ => return,
        };
        if self.wanted.contains(&step) {
            return;
        }
        self.choices.skipped.insert(step);
        self.remember();
        self.settle();
        if go_on {
            self.prepare();
        }
    }

    /// Asks the worker to stop; what it finished stays.
    pub fn stop(&mut self) {
        if self.state == SetupState::Working {
            self.progress.stop();
            self.state = SetupState::Stopping;
        }
    }

    fn begin(&mut self, work: VecDeque<String>) {
        self.ran = work.iter().cloned().collect();
        self.estimator = Estimator::new(self.weights(), self.plan.rules);
        self.plan.again = false;
        (self.queue, self.past, self.now, self.stopped) = (work, Vec::new(), SetupNow::default(), false);
        self.work_on();
    }

    fn work_on(&mut self) {
        let Some(id) = self.queue.pop_front() else { return self.settle() };
        let Some(SetupKind::Work { run, .. }) = self.step(&id).map(|s| &s.def.kind) else { return self.settle() };
        let Some(Verb { action, .. }) = self.plan.verbs.0.get(run).cloned() else { return self.settle() };
        // Left while an earlier step ran.
        if self.all_left(&id) {
            return self.work_on();
        }
        self.choices.begun.insert(id.clone());
        self.choices.accepted.remove(&id);
        self.remember();
        self.progress = Progress::default();
        self.progress.leave(&self.left_works(&id));
        self.progress.look_over(self.kinds_again(&id));
        self.now.step.clone_from(&id);
        let (plan, folders, progress, step) = (self.plan.clone(), self.folders.clone(), self.progress.clone(), id.clone());
        let work = move || {
            let result = catch_unwind(AssertUnwindSafe(|| action(&folders, &progress)));
            // What a verb that came to its end left open has ended too.
            if matches!(result, Ok(Ok(()))) {
                progress.end_all();
            }
            let works = progress.works();
            progress.end();
            let result = match result {
                Ok(result) => result.map_err(Ok),
                Err(panic) => Err(Err(panic_words(&*panic))),
            };
            let check = check(&plan, &step, &folders).unwrap_or(Ok(SetupCheck::Missing));
            Outcome { result, check, stocks: stocks_of(&plan, &step, &folders), works }
        };
        match Builder::new().name("setup".into()).spawn(work) {
            Ok(handle) => (self.state, self.job) = (SetupState::Working, Some(Job::Work(handle, id))),
            Err(e) => self.state = self.failed(&id, SetupReason::NoThread(e.to_string())),
        }
    }

    /// Takes what the threads have ready and moves the bar; once a frame, never waits.
    pub fn poll(&mut self) {
        let ready = |job: &mut Job| match job {
            Job::Look(handle, _) => handle.is_finished(),
            Job::Work(handle, _) => handle.is_finished(),
        };
        match self.job.take_if(ready) {
            Some(Job::Look(handle, folder)) => {
                let looked = handle.join().unwrap_or_else(|panic| Err(SetupReason::Panicked(panic_words(&*panic))));
                self.looked(looked, folder);
            }
            Some(Job::Work(handle, step)) => {
                let outcome = handle.join().unwrap_or_else(|panic| Outcome { result: Err(Err(panic_words(&*panic))), check: Ok(SetupCheck::Missing), stocks: None, works: Default::default() });
                self.worked(&step, outcome);
            }
            None if self.job.is_some() && self.state != SetupState::Checking => self.measure(),
            None => {}
        }
    }

    fn looked(&mut self, looked: Result<Looked, SetupReason>, folder: Option<(String, PathBuf)>) {
        match (looked, folder) {
            (Ok(looked), folder) => {
                if let Some((step, mut folder)) = folder {
                    if folder.is_file() {
                        folder.pop();
                    }
                    self.choices.folders.insert(step.clone(), folder.clone());
                    self.choices.skipped.remove(&step);
                    self.folders.set(step, folder);
                    self.remember();
                }
                self.saw(looked);
                self.settle();
            }
            (Err(reason), Some((step, folder))) => self.state = SetupState::Folder { step, refused: Some((folder, reason)) },
            (Err(reason), None) => self.state = self.failed("", reason),
        }
    }

    fn worked(&mut self, step: &str, Outcome { result, check, stocks, works }: Outcome) {
        let stopping = self.state == SetupState::Stopping;
        let ended = self.progress.snapshot().finished;
        self.past.extend(ended.into_iter().map(|stage| StageDone { id: format!("{step}/{}", stage.id), ..stage }));
        let done = matches!(check, Ok(SetupCheck::Done | SetupCheck::DoneButLeft));
        let whole = check == Ok(SetupCheck::Done);
        if done {
            self.ended.insert(step.to_owned());
        } else {
            self.ended.remove(step);
        }
        // What failed or was stopped stays begun, whatever its check says: it may keep what it has before it tells.
        let check = if done && result.is_err() { Ok(SetupCheck::Changed { usable: true }) } else { check };
        if done && result.is_ok() {
            self.choices.begun.remove(step);
        }
        if let Some(stocks) = stocks {
            self.stocks.insert(step.to_owned(), stocks);
        }
        let broke = match &result {
            Err(Ok(SetupError::Failed(words)) | Err(words)) => Some(words.as_str()),
            _ => None,
        };
        self.keep_parts(step, broke, &works);
        if whole {
            self.none_left(step);
        }
        self.remember();
        let reason = match (result, &check) {
            (Ok(()), _) if done => None,
            (Ok(()), Err(reason)) => Some(reason.clone()),
            (Ok(()), Ok(_)) => Some(SetupReason::Unfinished),
            (Err(Ok(SetupError::Stopped)), _) => {
                self.checks.insert(step.into(), check);
                self.stopped = true;
                return self.settle();
            }
            (Err(Ok(SetupError::Failed(words))), _) => Some(SetupReason::Said(words)),
            (Err(Err(panic)), _) => Some(SetupReason::Panicked(panic)),
        };
        self.checks.insert(step.into(), check);
        if reason.is_some() {
            // What was missing may have come meanwhile.
            self.lacking = lacks(&self.plan, &self.folders);
        }
        match reason {
            Some(reason) => self.state = self.failed(step, reason),
            None if stopping => {
                self.stopped = true;
                self.settle();
            }
            None => self.work_on(),
        }
    }

    fn measure(&mut self) {
        let mut told = self.progress.snapshot();
        let step = &self.now.step;
        let own = told.finished.into_iter().map(|stage| StageDone { id: format!("{step}/{}", stage.id), ..stage });
        told.finished = self.past.iter().cloned().chain(own).collect();
        let label = |stage: &str| match self.step(step).map(|s| &s.def.kind) {
            Some(SetupKind::Work { stages, .. }) => stages.iter().find(|s| s.id == stage).map(|s| s.label.clone()),
            _ => None,
        };
        let stage = told.stage.as_ref().and_then(|s| label(&s.id)).unwrap_or_default();
        if let Some(open) = &mut told.stage {
            open.id = format!("{step}/{}", open.id);
        }
        let estimate = self.estimator.update(&told);
        let shown = self.now.minutes.filter(|_| self.now.at_most == estimate.at_most);
        self.now.minutes = estimate.left.map(|left| minutes_shown(left, estimate.at_most, shown));
        (self.now.stage, self.now.fraction, self.now.at_most) = (stage, estimate.fraction, estimate.at_most);
    }
}
