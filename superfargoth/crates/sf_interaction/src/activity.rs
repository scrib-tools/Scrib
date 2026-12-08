//! Activities: chains of object uses as data (interaction-activities.md, ACT1). The `sf.interact.activity` record, its
//! validation, and the [`Runner`] that steps one for a host. Bevy-free: the host finds the roles, walks, plays and
//! claims; the runner says what to do next and how to end.
//!
//! - **Asks.** The runner gives one [`Ask`] at a time; the host carries it out over as many ticks as it needs and
//!   reports it with an [`Event`]. A step names what it wants (`take` the cup), never how to get there.
//! - **Undo stack.** A use that ran reports the use that undoes it; leaving a slot asks for those of the steps inside
//!   it, newest first, then for the way out (whose own undo, a chair pushed back, is the host's).
//! - **One way out.** Every end unwinds (the held prop put back, the undos, the slots left) or aborts ([`Ask::Abort`]:
//!   everything dropped at once). Over means nothing is held and no slot is used.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};

use crate::data::{DataIssue, Problem, last_source};
use crate::def::TagId;
use crate::object_use::ObjectUseTable;

/// Record kind of an activity ([`ActivityData`]).
pub const ACTIVITY_KIND: &str = "sf.interact.activity";

/// Registers the kind (called by [`crate::data::register_kinds`]).
///
/// # Errors
/// The kind name is already registered with another type.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<ActivityData>(ACTIVITY_KIND)
}

/// An activity in a file: the `steps` form (this module's runner), or the moves form ([`crate::life`]: `bases`,
/// `start`, `goal`, `moves`; no `steps`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ActivityData {
    pub roles: BTreeMap<String, RoleData>,
    pub steps: Vec<StepData>,
    /// Moves form: the bases (pose families, or their kinds) it rides on; empty: any, or none.
    pub bases: Vec<String>,
    /// Moves form: role -> quantity -> the value a thing bound to it starts with when it has none.
    pub start: BTreeMap<String, BTreeMap<String, f32>>,
    /// Moves form: done when these criteria hold (all of them); empty: until the brain withdraws it.
    pub goal: Vec<String>,
    /// Moves form: what it does, one at a time, by weight.
    pub moves: Vec<crate::life::MoveEntryData>,
}

impl ActivityData {
    /// Whether it is in the moves form ([`crate::life`]): it has a field of that form (one with `steps` as well is
    /// refused there). A record with neither is the steps form's, refused there for having no steps.
    #[must_use]
    pub fn moves_form(&self) -> bool {
        !(self.bases.is_empty() && self.start.is_empty() && self.goal.is_empty() && self.moves.is_empty())
    }
}

/// What fills a role.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoleData {
    /// A slot with all these tags.
    Slot { all: Vec<String> },
    /// A resting prop of one of these classes, within `within_m` of the slot of role `near`.
    Prop { any: Vec<String>, near: String, within_m: f32 },
    /// Moves form: a thing of one of these classes the actor carries.
    Own { any: Vec<String> },
}

/// A step in a file; `role` names one of the activity's roles.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepData {
    /// Be in the slot while the steps run.
    In { role: String, steps: Vec<StepData> },
    /// Take the prop in the hand.
    Take { role: String },
    /// Put the prop back where it was taken.
    PutBack { role: String },
    /// Run the use of this name (`drink`, of whatever class fills the role).
    Use { role: String, name: String },
    /// Between these many seconds.
    Wait { s: [f32; 2] },
    /// The steps, between these many times.
    Repeat { times: [u32; 2], steps: Vec<StepData> },
}

/// What fills a role, validated.
#[derive(Clone, Debug, PartialEq)]
pub enum Role {
    Slot { all: Vec<TagId> },
    /// `near`: index of a slot role.
    Prop { any: Vec<RecordId>, near: usize, within_m: f32 },
}

/// A step, validated; roles by index into [`Activity::roles`].
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    In { role: usize, steps: Vec<Step> },
    Take(usize),
    PutBack(usize),
    Use { role: usize, name: String },
    Wait([f32; 2]),
    Repeat { times: [u32; 2], steps: Vec<Step> },
}

/// An activity the host can run.
#[derive(Clone, Debug, PartialEq)]
pub struct Activity {
    pub id: RecordId,
    pub roles: Vec<(String, Role)>,
    pub steps: Vec<Step>,
}

/// Every activity of the records.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActivityTable(pub BTreeMap<RecordId, Arc<Activity>>);

impl ActivityTable {
    #[must_use]
    pub fn get(&self, id: &RecordId) -> Option<&Arc<Activity>> {
        self.0.get(id)
    }

    /// The activities of `db` whose uses are in `uses`; one with a problem is skipped whole, with its issues.
    #[must_use]
    pub fn from_db(db: &RecordDb, uses: &ObjectUseTable) -> (Self, Vec<DataIssue>) {
        let (mut table, mut issues) = (Self::default(), Vec::new());
        for (id, data) in db.iter::<ActivityData>().filter(|(_, d)| !d.moves_form()) {
            let mut check = Check { uses, inside: false, roles: Vec::new(), problems: Vec::new() };
            let activity = check.activity(id, data);
            if check.problems.is_empty() {
                table.0.insert(id.clone(), Arc::new(activity));
                continue;
            }
            let source = last_source::<ActivityData>(db, id);
            issues.extend(check.problems.into_iter().map(|(kind, field, message)| DataIssue {
                kind,
                record_kind: ACTIVITY_KIND,
                record: id.clone(),
                source: source.clone(),
                field,
                message,
            }));
        }
        (table, issues)
    }
}

struct Check<'a> {
    uses: &'a ObjectUseTable,
    /// Inside an `in`.
    inside: bool,
    roles: Vec<(String, Role)>,
    problems: Vec<(Problem, String, String)>,
}

impl Check<'_> {
    fn bad(&mut self, field: &str, message: String) {
        self.problems.push((Problem::BadValue, field.to_owned(), message));
    }

    fn activity(&mut self, id: &RecordId, data: &ActivityData) -> Activity {
        let names: Vec<&String> = data.roles.keys().collect();
        for (name, role) in &data.roles {
            let field = format!("roles.{name}");
            let role = match role {
                RoleData::Slot { all } => {
                    if all.is_empty() {
                        self.bad(&field, "a slot role needs a tag (it would take any slot)".into());
                    }
                    Role::Slot { all: all.iter().map(|t| TagId::of(t)).collect() }
                }
                RoleData::Prop { any, near, within_m } => {
                    if any.is_empty() || !(within_m.is_finite() && *within_m > 0.0) {
                        self.bad(&field, "a prop role needs a class and a distance above 0".into());
                    }
                    let any: Vec<RecordId> = any.iter().map(|c| RecordId::new(c)).collect();
                    for c in any.iter().filter(|c| self.uses.class(c).is_none()).cloned().collect::<Vec<_>>() {
                        self.bad(&field, format!("no prop class {:?}", c.as_str()));
                    }
                    let slot = names.iter().position(|n| *n == near).filter(|_| matches!(data.roles.get(near), Some(RoleData::Slot { .. })));
                    if slot.is_none() {
                        self.bad(&field, format!("near {near:?} is no slot role"));
                    }
                    Role::Prop { any, near: slot.unwrap_or(0), within_m: *within_m }
                }
                RoleData::Own { .. } => {
                    self.bad(&field, "an own role is of the moves form".into());
                    continue;
                }
            };
            self.roles.push((name.clone(), role));
        }
        let mut held = None;
        let steps = self.steps(&data.steps, "steps", &mut held);
        if data.steps.is_empty() {
            self.bad("steps", "no steps".into());
        }
        if held.is_some() {
            self.bad("steps", "ends with the prop still in the hand (put_back)".into());
        }
        Activity { id: id.clone(), roles: self.roles.clone(), steps }
    }

    /// The role `name`, a slot or a prop as `slot` says.
    fn role(&mut self, name: &str, slot: bool, field: &str) -> usize {
        let at = self.roles.iter().position(|(n, r)| n == name && matches!(r, Role::Slot { .. }) == slot);
        if at.is_none() {
            self.bad(field, format!("{name:?} is no {} role", if slot { "slot" } else { "prop" }));
        }
        at.unwrap_or(0)
    }

    fn steps(&mut self, steps: &[StepData], path: &str, held: &mut Option<usize>) -> Vec<Step> {
        let mut out = Vec::with_capacity(steps.len());
        for (i, step) in steps.iter().enumerate() {
            let field = format!("{path}[{i}]");
            out.push(match step {
                StepData::In { role, steps } => {
                    let role = self.role(role, true, &field);
                    if std::mem::replace(&mut self.inside, true) {
                        self.bad(&field, "a slot inside a slot (a body uses one at a time)".into());
                    }
                    let steps = self.steps(steps, &field, held);
                    self.inside = false;
                    Step::In { role, steps }
                }
                StepData::Take { role } => {
                    let role = self.role(role, false, &field);
                    if held.replace(role).is_some() {
                        self.bad(&field, "takes a prop with one in the hand already".into());
                    }
                    Step::Take(role)
                }
                StepData::PutBack { role } => {
                    let role = self.role(role, false, &field);
                    if held.take() != Some(role) {
                        self.bad(&field, "puts back a prop that is not in the hand".into());
                    }
                    Step::PutBack(role)
                }
                StepData::Use { role, name } => {
                    let at = self.roles.iter().position(|(n, _)| n == role);
                    if at.is_none() {
                        self.bad(&field, format!("no role {role:?}"));
                    }
                    if let Some(Role::Prop { any, .. }) = at.map(|i| &self.roles[i].1) {
                        for c in any.iter().filter(|c| self.uses.use_of(c, name).is_none()).cloned().collect::<Vec<_>>() {
                            self.bad(&field, format!("class {:?} has no use {name:?}", c.as_str()));
                        }
                        if *held != at {
                            self.bad(&field, "uses a prop that is not in the hand (take)".into());
                        }
                    }
                    Step::Use { role: at.unwrap_or(0), name: name.clone() }
                }
                StepData::Wait { s } => {
                    if !(s[0] >= 0.0 && s[0] <= s[1] && s[1].is_finite()) {
                        self.bad(&field, format!("{s:?} is no range of seconds"));
                    }
                    Step::Wait(*s)
                }
                StepData::Repeat { times, steps } => {
                    if times[0] > times[1] || times[1] == 0 || steps.is_empty() {
                        self.bad(&field, format!("{times:?} times {} steps repeats nothing", steps.len()));
                    } else if (times[1] - times[0]).checked_add(1).is_none() {
                        self.bad(&field, format!("{times:?} is too wide a range to pick from"));
                    }
                    let before = *held;
                    let steps = self.steps(steps, &field, held);
                    if *held != before {
                        self.bad(&field, "a repeated part must end with the hands as it started".into());
                    }
                    Step::Repeat { times: *times, steps }
                }
            });
        }
        out
    }
}

/// What the host does next; roles by index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Get into the slot, from wherever the body is.
    Enter(usize),
    /// Get out of it, undoing the way in.
    Leave(usize),
    /// Get the prop into the hand, from wherever it rests.
    Take(usize),
    /// The prop back where it was taken.
    PutBack(usize),
    /// Run the use `name` of what fills the role.
    Use { role: usize, name: String },
    /// Run `use_id`, the undo of a use that ran.
    Undo { role: usize, use_id: RecordId },
    /// Stay as you are for the runner's own time.
    Wait,
    /// End everything now: the running use, the prop in the hand (its `on_interrupt`), the slot.
    Abort,
}

impl Ask {
    fn role(&self) -> Option<usize> {
        match self {
            Self::Enter(r) | Self::Leave(r) | Self::Take(r) | Self::PutBack(r) | Self::Use { role: r, .. } | Self::Undo { role: r, .. } => Some(*r),
            Self::Wait | Self::Abort => None,
        }
    }
}

/// What the host reports of the current ask.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Event {
    /// Still at it.
    #[default]
    Running,
    /// Still at it, and closer (a walk): the timeout starts again.
    Progressed,
    /// Done; for a use, the use that undoes it.
    Done { undo: Option<RecordId> },
    Failed(String),
}

/// Why the host ends it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// Its time is over: finish what is running, undo, leave.
    End,
    /// Something more urgent has the body.
    Preempt,
}

/// How an activity ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Its steps ran.
    Done,
    /// The host ended it ([`Stop::End`]).
    Ended,
    Preempted,
    /// This role's object is gone.
    Lost(usize),
    /// What was asked, and why it did not work.
    Failed(Ask, String),
    /// This ask made no progress for too long.
    TimedOut(Ask),
}

/// What the host tells the runner each tick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub event: Event,
    pub stop: Option<Stop>,
    /// A role whose object is gone (taken, broken, unloaded).
    pub lost: Option<usize>,
    /// The ask under way has not begun: the body is still on its way there, nothing is touched.
    pub approaching: bool,
}

/// A list of steps under way: the activity's own, a slot's, or a repeat's.
#[derive(Clone, Debug, PartialEq)]
struct Level {
    /// Indices from the activity's steps down to the step whose list this is.
    path: Vec<usize>,
    next: usize,
    again: u32,
    slot: Option<usize>,
    /// The undos of the uses that ran here (a repeat's go to the list around it).
    undo: Vec<(usize, RecordId)>,
}

#[derive(Clone, Debug, PartialEq)]
enum Mode {
    Run,
    /// On the way out, with the outcome it will end with.
    Unwind(Outcome),
    Abort(Outcome),
    Over(Outcome),
}

/// One activity under way (module docs).
#[derive(Clone, Debug, PartialEq)]
pub struct Runner {
    activity: Arc<Activity>,
    levels: Vec<Level>,
    /// The ask under way, and the seconds since it was made or last progressed (a wait: the seconds left).
    doing: Option<(Ask, f32)>,
    held: Option<usize>,
    mode: Mode,
}

impl Runner {
    #[must_use]
    pub fn new(activity: Arc<Activity>) -> Self {
        let root = Level { path: Vec::new(), next: 0, again: 0, slot: None, undo: Vec::new() };
        Self { activity, levels: vec![root], doing: None, held: None, mode: Mode::Run }
    }

    #[must_use]
    pub fn activity(&self) -> &Arc<Activity> {
        &self.activity
    }

    /// What the host is to be doing.
    #[must_use]
    pub fn doing(&self) -> Option<&Ask> {
        self.doing.as_ref().map(|(a, _)| a)
    }

    /// The prop role in the hand.
    #[must_use]
    pub fn held(&self) -> Option<usize> {
        self.held
    }

    /// The innermost slot it is in.
    #[must_use]
    pub fn slot(&self) -> Option<usize> {
        self.levels.iter().rev().find_map(|l| l.slot)
    }

    /// How it ended, once it has.
    #[must_use]
    pub fn outcome(&self) -> Option<&Outcome> {
        match &self.mode {
            Mode::Over(o) => Some(o),
            _ => None,
        }
    }

    /// One tick: what to start doing now, if that changed. `chance` gives numbers in 0..1 (waits and repeats).
    pub fn step(&mut self, seen: &Seen, dt: f32, timeout_s: f32, chance: &mut dyn FnMut() -> f32) -> Option<Ask> {
        if matches!(self.mode, Mode::Over(_)) {
            return None;
        }
        if seen.stop == Some(Stop::Preempt) && !matches!(self.mode, Mode::Abort(_)) {
            return Some(self.abort(Outcome::Preempted));
        }
        // Before a lost role drops the ask: a take that just ended did put the prop in the hand.
        if let Some(ask) = self.report(seen, dt, timeout_s) {
            return Some(ask);
        }
        if let Some(role) = seen.lost {
            self.lose(role, seen.approaching);
        }
        if seen.stop == Some(Stop::End) {
            self.unwind(Outcome::Ended, seen.approaching);
        }
        if self.doing.is_some() || matches!(self.mode, Mode::Over(_)) {
            return None;
        }
        let ask = self.next(chance)?;
        self.doing.get_or_insert_with(|| (ask.clone(), 0.0));
        Some(ask)
    }

    /// The host's report on the ask under way; an abort it leads to.
    fn report(&mut self, seen: &Seen, dt: f32, timeout_s: f32) -> Option<Ask> {
        let (ask, t) = self.doing.as_mut()?;
        if *ask == Ask::Wait {
            *t -= dt;
            if *t <= 0.0 {
                self.doing = None;
            }
            return None;
        }
        match &seen.event {
            Event::Running => {
                *t += dt;
                if *t > timeout_s && *ask != Ask::Abort {
                    let stuck = ask.clone();
                    return Some(self.abort(Outcome::TimedOut(stuck)));
                }
                None
            }
            Event::Progressed => {
                *t = 0.0;
                None
            }
            Event::Done { undo } => {
                let (ask, _) = self.doing.take()?;
                self.done(ask, undo.clone());
                None
            }
            Event::Failed(why) => {
                let (ask, _) = self.doing.take()?;
                match ask {
                    // The rest of the way out still runs.
                    Ask::Undo { .. } => None,
                    Ask::Abort => {
                        self.done(Ask::Abort, None);
                        None
                    }
                    Ask::PutBack(_) | Ask::Leave(_) => Some(self.abort(Outcome::Failed(ask, why.clone()))),
                    _ => {
                        self.unwind(Outcome::Failed(ask, why.clone()), seen.approaching);
                        None
                    }
                }
            }
        }
    }

    fn done(&mut self, ask: Ask, undo: Option<RecordId>) {
        match ask {
            Ask::Enter(role) => {
                let Some(around) = self.levels.last() else { return };
                let mut path = around.path.clone();
                path.push(around.next - 1);
                self.levels.push(Level { path, next: 0, again: 0, slot: Some(role), undo: Vec::new() });
            }
            Ask::Leave(_) => {
                self.levels.pop();
            }
            Ask::Take(role) => self.held = Some(role),
            Ask::PutBack(_) => self.held = None,
            Ask::Use { role, .. } => {
                if let Some(undo) = undo {
                    let at = self.levels.iter().rposition(|l| l.slot.is_some()).unwrap_or(0);
                    self.levels[at].undo.push((role, undo));
                }
            }
            Ask::Undo { .. } | Ask::Wait => {}
            Ask::Abort => {
                if let Mode::Abort(o) = &self.mode {
                    self.mode = Mode::Over(o.clone());
                }
                self.held = None;
                self.levels.clear();
            }
        }
    }

    /// Starts the way out (the first reason stays); a wait and a way in or to a prop that has not begun (`approaching`)
    /// end at once, anything else first finishes.
    fn unwind(&mut self, why: Outcome, approaching: bool) {
        if self.mode == Mode::Run {
            self.mode = Mode::Unwind(why);
            if matches!(self.doing(), Some(Ask::Wait)) || approaching && matches!(self.doing(), Some(Ask::Enter(_) | Ask::Take(_))) {
                self.doing = None;
            }
        }
    }

    /// Everything dropped at once; a reason it was already leaving for stays.
    fn abort(&mut self, why: Outcome) -> Ask {
        let why = match &self.mode {
            Mode::Unwind(first) if why != Outcome::Preempted => first.clone(),
            _ => why,
        };
        self.mode = Mode::Abort(why);
        self.doing = Some((Ask::Abort, 0.0));
        Ask::Abort
    }

    /// The object of `role` is gone: so is what was done with it.
    fn lose(&mut self, role: usize, approaching: bool) {
        if matches!(self.mode, Mode::Abort(_) | Mode::Over(_)) {
            return;
        }
        if self.held == Some(role) {
            self.held = None;
        }
        if self.doing().is_some_and(|a| a.role() == Some(role)) {
            self.doing = None;
        }
        if let Some(at) = self.levels.iter().position(|l| l.slot == Some(role)) {
            self.levels.truncate(at);
        }
        for l in &mut self.levels {
            l.undo.retain(|(r, _)| *r != role);
        }
        self.unwind(Outcome::Lost(role), approaching);
    }

    /// The next thing to ask for; `None` when it is over.
    fn next(&mut self, chance: &mut dyn FnMut() -> f32) -> Option<Ask> {
        loop {
            let running = self.mode == Mode::Run;
            if let (false, Some(role)) = (running, self.held) {
                return Some(Ask::PutBack(role));
            }
            let activity = self.activity.clone();
            let level = self.levels.last_mut()?;
            let steps = list(&activity.steps, &level.path);
            if running && let Some(step) = steps.get(level.next) {
                level.next += 1;
                match step {
                    Step::In { role, .. } => return Some(Ask::Enter(*role)),
                    Step::Take(role) => return Some(Ask::Take(*role)),
                    Step::PutBack(role) => return Some(Ask::PutBack(*role)),
                    Step::Use { role, name } => return Some(Ask::Use { role: *role, name: name.clone() }),
                    Step::Wait([a, b]) => {
                        self.doing = Some((Ask::Wait, a + (b - a) * chance()));
                        return Some(Ask::Wait);
                    }
                    Step::Repeat { times: [a, b], .. } => {
                        let times = (*a..=*b).nth(pick(b - a + 1, chance())).unwrap_or(*b);
                        if times > 0 {
                            let mut path = level.path.clone();
                            path.push(level.next - 1);
                            self.levels.push(Level { path, next: 0, again: times - 1, slot: None, undo: Vec::new() });
                        }
                        continue;
                    }
                }
            }
            if running && level.again > 0 {
                level.again -= 1;
                level.next = 0;
                continue;
            }
            if let Some((role, use_id)) = level.undo.pop() {
                return Some(Ask::Undo { role, use_id });
            }
            if let Some(role) = level.slot {
                return Some(Ask::Leave(role));
            }
            self.levels.pop();
            if self.levels.is_empty() {
                self.mode = Mode::Over(match &self.mode {
                    Mode::Unwind(o) => o.clone(),
                    _ => Outcome::Done,
                });
                return None;
            }
        }
    }
}

/// Which of `n` choices `chance` (0..1) is.
fn pick(n: u32, chance: f32) -> usize {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, reason = "a small count times 0..1")]
    let at = (n as f32 * chance.clamp(0.0, 1.0)) as usize;
    at.min(n.saturating_sub(1) as usize)
}

/// The list of steps at `path`.
fn list<'a>(steps: &'a [Step], path: &[usize]) -> &'a [Step] {
    path.iter().fold(steps, |steps, i| match steps.get(*i) {
        Some(Step::In { steps, .. } | Step::Repeat { steps, .. }) => steps,
        _ => &[],
    })
}
