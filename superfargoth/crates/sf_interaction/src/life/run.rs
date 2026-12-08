//! The runner of activity model 2: the brain states what it wants ([`Wanted`]: a base, riders, how to leave), the runner
//! makes one actor's body match it through the host's jobs and reports how each part goes ([`Report`]). The brain alone
//! decides what follows.
//!
//! - **Jobs.** The runner gives [`Job`]s, each with an id; the host carries each out over as many ticks as it needs and
//!   reports it ([`JobEvent`]: progress, a mark reached, done, failed). Several run at once (the base and the riders).
//! - **Base and riders.** Riders run once the base holds the body (or with no base at all), on the channels the base
//!   does not hold. Riders whose moves share a channel take turns, the one that waited longest first; a filler goes
//!   last. A `may` rider whose moves all need a channel of the `must` riders is dropped with [`Why::Channels`].
//! - **Choice.** One move at a time, by weight among those whose `when` holds and whose channels are free, seeded by the
//!   actor's seed, the game time, the activity and the run's pick count: two actors differ, a replay is the same.
//! - **Goal.** Read off the world ([`Props`] for `prop.` facts, the host for the rest) before each pick; when it holds,
//!   the rider unwinds and reports [`Report::Done`]. A failed move is left out for the rest of the run; a failed rider
//!   never leaves the base.
//! - **Interruption** ([`Seen::cut`]): a borrow lets the running move play to its next safe mark, then the rider pauses
//!   until the channels come back; a displace unwinds politely (undos newest first, props returned, the base left); an
//!   abort is one [`Job::Abort`] the host carries out at once. Nothing here is saved: a new run continues from what the
//!   things say.
//! - **Effects** happen at a move's marks, with their [`Cause`] (the seam for logical effects out of view, LF-5).

use std::sync::Arc;

use sf_records::RecordId;
use sf_rpg::rules::{Condition, FactKey, FactValue};

use super::props::{Bound, Props};
use super::record::{Activity, Base, BaseAt, Do, Effect, LifeTable, Move, Part, Role, RoleKind, weighted};
use crate::def::fnv1a32;
use crate::destroy::splitmix64;
use crate::performer::{Channels, Strength};

/// A job's id, unique within one runner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct JobId(pub u32);

/// What the host does; clips are the picked part alternatives (`None`: a blend).
#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    /// Bring the body into the base (into the slot, to the spot, onto the move).
    Enter { base: RecordId, slot: Option<Bound>, enter: Option<String>, hold: String },
    /// Leave the base by its way out.
    Leave { base: RecordId, slot: Option<Bound>, exit: Option<String> },
    /// The thing into the hand: from where it rests, or from the actor's belongings (`own`).
    Take { thing: Bound, own: bool },
    /// The thing back where it was taken, or stowed (`own`).
    Return { thing: Bound, own: bool },
    /// Play a move on the thing.
    Play { use_id: RecordId, thing: Bound, enter: Option<String>, hold: String, exit: Option<String> },
    /// Play a clip once over the base at a spot (`channels`: what it moves; `length_s`: a stand-in's).
    Clip { clip: String, channels: Channels, length_s: Option<f32> },
    /// Let go of the thing (its use's `on_interrupt`).
    Drop { thing: Bound },
    /// End everything now: every running job, the things in the hands dropped, the base by its fast exit.
    Abort { fast_exit: Option<String>, drop: Vec<Bound> },
}

/// What the host reports of a job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobEvent {
    /// Still at it, and closer: the timeout starts again.
    Progressed,
    /// A mark of the playing move was reached.
    Mark(String),
    Done,
    Failed(String),
}

/// How much a rider matters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    Must,
    May,
    /// Only on channels nobody else wants.
    Filler,
}

/// How what is no longer wanted ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Leave {
    /// Undos, props back, the base left by its way out.
    #[default]
    Polite,
    /// At once.
    Urgent,
}

/// The base the brain wants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WantBase {
    /// A base record (an `sf.interact.clip_family` with a `base`).
    pub base: RecordId,
    /// The slot, for a base `at: slot` (where a base `at: spot` stands is the activity's `spot`, the host's to find).
    pub slot: Option<Bound>,
}

/// A rider the brain wants: an activity, its roles bound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WantRider {
    pub activity: RecordId,
    pub need: Need,
    pub roles: Vec<(String, Bound)>,
}

/// What the brain wants this tick.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub base: Option<WantBase>,
    pub riders: Vec<WantRider>,
    pub leave: Leave,
}

/// Why a part failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// No such record.
    Unknown,
    /// The brain bound no thing to this role.
    Unbound(String),
    /// The activity does not ride on this base, or the base could not be entered.
    Base,
    /// Its moves need channels that are not to be had.
    Channels,
    /// Every move failed or has none for the bound things.
    NoMove,
}

/// How a part goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Report {
    /// Getting there (the base is not held yet).
    Seeking,
    Running,
    /// Lent these channels; goes on when they come back.
    Paused(Channels),
    /// The goal holds; unwound.
    Done,
    Failed(Why),
    /// Left by its way out (displaced, aborted, or no longer wanted).
    Unwound,
}

/// What the host tells the runner each tick.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen<'a> {
    /// Game time, ms.
    pub now_ms: u64,
    pub events: &'a [(JobId, JobEvent)],
    /// Channels another part takes, and how: a borrow for as long as it is passed; a displace or an abort once.
    pub cut: Option<(Strength, Channels)>,
}

/// Why an effect happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// The host reached the move's mark. (LF-5 adds the logical cause: the same effect out of view, on time.)
    Mark,
}

/// An effect that happened: quantities are already changed in [`Props`]; a host effect is the host's to apply.
#[derive(Clone, Debug, PartialEq)]
pub struct Fired {
    pub effect: Effect,
    pub thing: Bound,
    pub cause: Cause,
}

/// What one tick gives the host.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Out {
    pub jobs: Vec<(JobId, Job)>,
    /// Jobs to end now (their part's exit blend).
    pub stops: Vec<JobId>,
    pub fired: Vec<Fired>,
    pub base: Option<Report>,
    /// Every wanted rider, in the runner's order.
    pub riders: Vec<(RecordId, Report)>,
}

#[derive(Clone, Debug)]
enum BaseState {
    Entering(JobId),
    In,
    Leaving(JobId),
    Over(Report),
}

#[derive(Clone, Debug)]
struct BaseRun {
    want: WantBase,
    base: Arc<Base>,
    state: BaseState,
    since: u64,
    /// Leaving, to end so.
    leave: Option<Report>,
}

#[derive(Clone, Debug)]
enum Step {
    Undo(Arc<Move>, Bound),
    Return(usize),
}

/// The undo move an unwind job plays, if it plays one.
type Undoing = Option<(Arc<Move>, Bound)>;

#[derive(Clone, Debug)]
enum RState {
    Idle,
    Rest(u64),
    Take { job: JobId, entry: usize },
    Play { job: JobId, entry: usize, mv: Arc<Move>, thing: Bound },
    Clip { job: JobId, entry: usize },
    Paused(Channels),
    /// `steps` in reverse (the next is last).
    Unwind { job: Option<(JobId, Undoing)>, steps: Vec<Step>, end: Report },
    Over(Report),
}

#[derive(Clone, Debug)]
struct RiderRun {
    want: WantRider,
    act: Arc<Activity>,
    bind: Vec<Option<Bound>>,
    /// Per entry: the move for the bound thing, or the clip's (`None`: a rest, or none).
    moves: Vec<Option<Arc<Move>>>,
    failed: Vec<bool>,
    /// The channels of its usable moves.
    all: Channels,
    state: RState,
    /// Roles in the hand, and the hands they take.
    held: Vec<(usize, Channels)>,
    undo: Vec<(Arc<Move>, Bound)>,
    /// The clip entry it played last.
    last: Option<usize>,
    picks: u32,
    /// Waiting since (idle), or the job's last sign of life.
    since: u64,
    /// Lent channels: pause at the next safe mark.
    pause: Option<Channels>,
    /// The actor's.
    seed: u64,
}

impl RiderRun {
    fn active(&self) -> bool {
        matches!(self.state, RState::Take { .. } | RState::Play { .. } | RState::Clip { .. } | RState::Unwind { .. }) || !self.held.is_empty()
    }

    fn over(&self) -> bool {
        matches!(self.state, RState::Over(_))
    }

    /// The channels it moves or holds now.
    fn busy(&self) -> Channels {
        let hands = self.held.iter().fold(Channels::NONE, |a, (_, h)| a.and(*h));
        match &self.state {
            RState::Play { mv, .. } => hands.and(mv.channels),
            RState::Take { entry, .. } | RState::Clip { entry, .. } => hands.and(self.moves[*entry].as_ref().map_or(Channels::NONE, |m| m.channels)),
            _ => hands,
        }
    }

    fn job(&self) -> Option<JobId> {
        match &self.state {
            RState::Take { job, .. } | RState::Play { job, .. } | RState::Clip { job, .. } | RState::Unwind { job: Some((job, _)), .. } => Some(*job),
            _ => None,
        }
    }

    fn bound(&self, role: usize) -> Option<&Bound> {
        self.bind.get(role).and_then(Option::as_ref)
    }
}

/// Reads facts for one rider: `prop.` keys from the things, the rest from the host.
struct Reader<'a> {
    lib: &'a LifeTable,
    props: &'a Props,
    roles: &'a [Role],
    bind: &'a [Option<Bound>],
    target: Option<&'a Bound>,
    host: &'a mut dyn FnMut(FactKey) -> FactValue,
}

impl Reader<'_> {
    fn get(&mut self, key: FactKey) -> FactValue {
        let Some((role, quantity)) = self.lib.prop_keys.get(&key) else { return (self.host)(key) };
        let by_role = self.roles.iter().position(|r| &r.name == role).and_then(|i| self.bind.get(i)?.as_ref());
        let thing = by_role.or(if role == super::record::TARGET { self.target } else { None });
        thing.and_then(|t| self.props.get(t.thing, quantity)).map_or(FactValue::Missing, FactValue::Float)
    }

    fn holds(&mut self, condition: &Condition) -> bool {
        condition.holds(&mut |k| self.get(k))
    }
}

/// Runs one actor's base and riders.
#[derive(Clone, Debug)]
pub struct Runner {
    seed: u64,
    timeout_ms: u64,
    next: u32,
    base: Option<BaseRun>,
    riders: Vec<RiderRun>,
}

fn ms(seconds: f32) -> u64 {
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped to 0 and up, far below u64::MAX")]
    let ms = (f64::from(seconds.max(0.0)) * 1000.0).round() as u64;
    ms
}

impl Runner {
    /// A runner for one actor: `actor_seed` makes its choices its own; a job with no sign of life for `timeout_s`
    /// (`interact.activity.step_timeout_s`, the host's) fails.
    #[must_use]
    pub fn new(actor_seed: u64, timeout_s: f32) -> Self {
        Self { seed: actor_seed, timeout_ms: ms(timeout_s), next: 0, base: None, riders: Vec::new() }
    }

    fn id(&mut self) -> JobId {
        self.next += 1;
        JobId(self.next)
    }

    /// One tick: the host's events, the cut, the brain's wants; `host` answers every fact that is not a `prop.` one.
    pub fn tick(
        &mut self,
        lib: &LifeTable,
        wanted: &Wanted,
        seen: &Seen,
        props: &mut Props,
        host: &mut dyn FnMut(FactKey) -> FactValue,
    ) -> Out {
        let now = seen.now_ms;
        let mut out = Out::default();
        let mut events = seen.events.to_vec();
        events.extend(self.timed_out(now).into_iter().map(|j| (j, JobEvent::Failed("timeout".into()))));
        for (job, event) in &events {
            self.event(lib, props, host, &mut out, now, *job, event);
        }
        let borrowed = match seen.cut {
            Some((Strength::Borrow, c)) => c,
            Some((Strength::Displace, c)) => {
                self.displace(c, &mut out);
                Channels::NONE
            }
            Some((Strength::Abort, _)) => {
                self.abort(host, &mut out);
                Channels::NONE
            }
            None => Channels::NONE,
        };
        self.lend(borrowed, now);
        self.reconcile(lib, wanted, props, now, host, &mut out);
        self.step_base(lib, wanted, host, now, &mut out);
        self.step_riders(lib, wanted, props, host, now, borrowed, &mut out);
        self.report(wanted, &mut out);
        out
    }

    fn timed_out(&self, now: u64) -> Vec<JobId> {
        let late = |since: u64| now.saturating_sub(since) > self.timeout_ms;
        let mut out = Vec::new();
        if let Some(b) = &self.base
            && let BaseState::Entering(j) | BaseState::Leaving(j) = b.state
            && late(b.since)
        {
            out.push(j);
        }
        out.extend(self.riders.iter().filter(|r| late(r.since)).filter_map(RiderRun::job));
        out
    }

    #[expect(clippy::too_many_arguments, reason = "one event reads the whole tick")]
    fn event(
        &mut self,
        lib: &LifeTable,
        props: &mut Props,
        host: &mut dyn FnMut(FactKey) -> FactValue,
        out: &mut Out,
        now: u64,
        job: JobId,
        event: &JobEvent,
    ) {
        if let Some(b) = &mut self.base {
            match (&b.state, event) {
                (BaseState::Entering(j) | BaseState::Leaving(j), JobEvent::Progressed | JobEvent::Mark(_)) if *j == job => {
                    b.since = now;
                }
                (BaseState::Entering(j), JobEvent::Done) if *j == job => b.state = BaseState::In,
                (BaseState::Entering(j), JobEvent::Failed(_)) if *j == job => b.state = BaseState::Over(Report::Failed(Why::Base)),
                (BaseState::Leaving(j), JobEvent::Done | JobEvent::Failed(_)) if *j == job => {
                    b.state = BaseState::Over(b.leave.take().unwrap_or(Report::Unwound));
                }
                _ => {}
            }
        }
        let Some(i) = self.riders.iter().position(|r| r.job() == Some(job)) else { return };
        let r = &mut self.riders[i];
        if matches!(event, JobEvent::Progressed | JobEvent::Mark(_)) {
            r.since = now;
        }
        match (&mut r.state, event) {
            (RState::Play { mv, thing, .. }, JobEvent::Mark(name)) => {
                let safe = fire(mv, name, thing, props, out);
                if safe && let Some(c) = r.pause.take() {
                    out.stops.push(job);
                    r.state = RState::Paused(c);
                }
            }
            (RState::Play { mv, thing, .. }, JobEvent::Done) => {
                if let Some(undo) = mv.undo.as_ref().and_then(|u| lib.moves.get(u)) {
                    r.undo.push((undo.clone(), thing.clone()));
                }
                r.state = r.pause.take().map_or(RState::Idle, RState::Paused);
                r.since = now;
            }
            (RState::Play { entry, .. } | RState::Clip { entry, .. }, event @ (JobEvent::Done | JobEvent::Failed(_))) => {
                r.failed[*entry] |= matches!(event, JobEvent::Failed(_));
                r.state = r.pause.take().map_or(RState::Idle, RState::Paused);
                r.since = now;
            }
            (RState::Take { entry, .. }, JobEvent::Done) => {
                let entry = *entry;
                let (Do::Use { role, .. }, Some(mv)) = (&r.act.entries[entry].what, r.moves[entry].clone()) else { return };
                r.held.push((*role, mv.channels.common(Channels::HANDS)));
                let thing = r.bound(*role).cloned();
                if let Some(thing) = thing {
                    self.next += 1;
                    let id = JobId(self.next);
                    let r = &mut self.riders[i];
                    out.jobs.push((id, play(lib, r, &mv, &thing, host, props, now)));
                    r.state = RState::Play { job: id, entry, mv, thing };
                    r.since = now;
                }
            }
            (RState::Take { entry, .. }, JobEvent::Failed(_)) => {
                let lost = match &r.act.entries[*entry].what {
                    Do::Use { role, .. } => *role,
                    Do::Rest(_) | Do::Play(_) => usize::MAX,
                };
                for (e, failed) in r.act.entries.iter().zip(r.failed.iter_mut()) {
                    *failed |= matches!(e.what, Do::Use { role, .. } if role == lost);
                }
                r.state = RState::Idle;
                r.since = now;
            }
            (RState::Unwind { job: Some((_, Some((mv, thing)))), .. }, JobEvent::Mark(name)) => {
                fire(mv, name, thing, props, out);
            }
            (RState::Unwind { job, .. }, JobEvent::Done | JobEvent::Failed(_)) => *job = None,
            _ => {}
        }
    }

    /// A borrow: what moves the lent channels pauses at its next safe mark; what waits pauses now. Back when they are.
    fn lend(&mut self, borrowed: Channels, now: u64) {
        for r in &mut self.riders {
            let meets = r.all.meets(borrowed);
            match &r.state {
                RState::Play { .. } | RState::Clip { .. } if meets => r.pause = Some(borrowed),
                RState::Idle | RState::Rest(_) if meets => r.state = RState::Paused(borrowed),
                RState::Paused(_) if !meets => {
                    r.state = RState::Idle;
                    r.since = now;
                }
                _ if !meets => r.pause = None,
                _ => {}
            }
        }
    }

    fn displace(&mut self, cut: Channels, out: &mut Out) {
        let everything = self.base.as_ref().is_some_and(|b| !matches!(b.state, BaseState::Over(_)) && b.base.holds.meets(cut));
        for r in &mut self.riders {
            if everything || r.all.meets(cut) || r.busy().meets(cut) {
                unwind(r, Report::Unwound, out);
            }
        }
        if everything && let Some(b) = &mut self.base {
            b.leave = Some(Report::Unwound);
        }
    }

    fn abort(&mut self, host: &mut dyn FnMut(FactKey) -> FactValue, out: &mut Out) {
        let mut drop = Vec::new();
        let mut any = false;
        for r in &mut self.riders {
            if r.over() {
                continue;
            }
            any = true;
            out.stops.extend(r.job());
            drop.extend(r.held.drain(..).filter_map(|(role, _)| r.bind.get(role).cloned().flatten()));
            r.state = RState::Over(Report::Unwound);
        }
        let mut fast_exit = None;
        if let Some(b) = &mut self.base
            && !matches!(b.state, BaseState::Over(_))
        {
            any = true;
            if let BaseState::Entering(j) | BaseState::Leaving(j) = b.state {
                out.stops.push(j);
            }
            let roll = roll(self.seed, b.since, &b.base.id, 0);
            fast_exit = b.base.parts.pick(Part::FastExit, host, roll).map(str::to_owned);
            b.state = BaseState::Over(Report::Unwound);
        }
        if any {
            self.next += 1;
            out.jobs.push((JobId(self.next), Job::Abort { fast_exit, drop }));
        }
    }

    fn reconcile(
        &mut self,
        lib: &LifeTable,
        wanted: &Wanted,
        props: &mut Props,
        now: u64,
        host: &mut dyn FnMut(FactKey) -> FactValue,
        out: &mut Out,
    ) {
        let is_wanted = |id: &RecordId| wanted.riders.iter().any(|w| &w.activity == id);
        self.riders.retain(|r| !r.over() || is_wanted(&r.want.activity));
        for r in &mut self.riders {
            if is_wanted(&r.want.activity) || matches!(r.state, RState::Unwind { .. } | RState::Over(_)) {
                continue;
            }
            match wanted.leave {
                Leave::Polite => unwind(r, Report::Unwound, out),
                Leave::Urgent => {
                    out.stops.extend(r.job());
                    for (role, _) in std::mem::take(&mut r.held) {
                        if let Some(thing) = r.bound(role).cloned() {
                            self.next += 1;
                            out.jobs.push((JobId(self.next), Job::Drop { thing }));
                        }
                    }
                    r.state = RState::Over(Report::Unwound);
                }
            }
        }
        let same = match (&self.base, &wanted.base) {
            (Some(b), Some(w)) => &b.want == w,
            (None, None) => true,
            _ => false,
        };
        if !same && let Some(b) = &self.base {
            if matches!(b.state, BaseState::Over(_)) {
                self.base = None;
            } else if wanted.leave == Leave::Urgent {
                self.abort(host, out);
                self.base = None;
            } else if b.leave.is_none() {
                for r in &mut self.riders {
                    unwind(r, Report::Unwound, out);
                }
                if let Some(b) = &mut self.base {
                    b.leave = Some(Report::Unwound);
                }
            }
        }
        let base_id = wanted.base.as_ref().map(|w| &w.base);
        let holds = base_id.and_then(|b| lib.bases.get(b)).map_or(Channels::NONE, |b| b.holds);
        let mut new: Vec<&WantRider> =
            wanted.riders.iter().filter(|w| !self.riders.iter().any(|r| r.want.activity == w.activity)).collect();
        new.sort_by_key(|w| w.need);
        for w in new {
            let mut r = start(lib, w, base_id, holds, props, now, self.seed);
            if w.need != Need::Must && !r.over() {
                let musts = self
                    .riders
                    .iter()
                    .filter(|m| m.want.need == Need::Must && !m.over())
                    .fold(Channels::NONE, |a, m| a.and(m.all));
                let moves: Vec<&Arc<Move>> = r.moves.iter().zip(&r.failed).filter(|(_, f)| !**f).filter_map(|(m, _)| m.as_ref()).collect();
                if w.need == Need::May && !moves.is_empty() && moves.iter().all(|m| m.channels.meets(musts)) {
                    r.state = RState::Over(Report::Failed(Why::Channels));
                }
            }
            self.riders.push(r);
        }
    }

    fn step_base(&mut self, lib: &LifeTable, wanted: &Wanted, host: &mut dyn FnMut(FactKey) -> FactValue, now: u64, out: &mut Out) {
        let busy = self.riders.iter().any(RiderRun::active);
        match &mut self.base {
            None => {
                let Some(w) = &wanted.base else { return };
                if self.riders.iter().any(|r| matches!(r.state, RState::Unwind { .. })) {
                    return;
                }
                let Some(base) = lib.bases.get(&w.base).cloned() else {
                    // tunables: const (no record: a base that ends at once)
                    let none = Arc::new(Base { id: w.base.clone(), at: BaseAt::Spot, holds: Channels::NONE, sleeps: false, hips_on_top: false, parts: super::record::Parts::default(), blend_s: None, settle_in: Vec::new(), settle_out: Vec::new() });
                    self.base = Some(BaseRun { want: w.clone(), base: none, state: BaseState::Over(Report::Failed(Why::Unknown)), since: now, leave: None });
                    return;
                };
                let enter = base.parts.pick(Part::Enter, host, roll(self.seed, now, &base.id, 1)).map(str::to_owned);
                let hold = base.parts.pick(Part::Loop, host, roll(self.seed, now, &base.id, 2)).unwrap_or_default().to_owned();
                let id = self.id();
                out.jobs.push((id, Job::Enter { base: base.id.clone(), slot: w.slot.clone(), enter, hold }));
                self.base = Some(BaseRun { want: w.clone(), base, state: BaseState::Entering(id), since: now, leave: None });
            }
            Some(b) => {
                if b.leave.is_some() && matches!(b.state, BaseState::In | BaseState::Entering(_)) && !busy {
                    // Still on the way in: that job stops, the way out starts from wherever the body is.
                    if let BaseState::Entering(j) = b.state {
                        out.stops.push(j);
                    }
                    let exit = b.base.parts.pick(Part::Exit, host, roll(self.seed, now, &b.base.id, 3)).map(str::to_owned);
                    let (base, slot) = (b.base.id.clone(), b.want.slot.clone());
                    self.next += 1;
                    let id = JobId(self.next);
                    out.jobs.push((id, Job::Leave { base, slot, exit }));
                    b.state = BaseState::Leaving(id);
                    b.since = now;
                }
            }
        }
    }

    /// Whether riders may run: the base holds the body, or none is wanted or held.
    fn ready(&self, wanted: &Wanted) -> bool {
        match &self.base {
            None => wanted.base.is_none(),
            Some(b) => matches!(b.state, BaseState::In) && b.leave.is_none(),
        }
    }

    #[expect(clippy::too_many_arguments, reason = "the riders' step reads the whole tick")]
    fn step_riders(
        &mut self,
        lib: &LifeTable,
        wanted: &Wanted,
        props: &mut Props,
        host: &mut dyn FnMut(FactKey) -> FactValue,
        now: u64,
        borrowed: Channels,
        out: &mut Out,
    ) {
        let ready = self.ready(wanted);
        let holds = self.base.as_ref().map_or(Channels::NONE, |b| b.base.holds);
        for r in &mut self.riders {
            if let RState::Rest(until) = r.state
                && now >= until
            {
                r.state = RState::Idle;
                r.since = now;
            }
            let idle = matches!(r.state, RState::Idle | RState::Rest(_));
            if ready && idle && let Some(goal) = &r.act.goal {
                let mut read = Reader { lib, props, roles: &r.act.roles, bind: &r.bind, target: None, host: &mut *host };
                if read.holds(goal) {
                    unwind(r, Report::Done, out);
                }
            }
        }
        if ready {
            let mut order: Vec<usize> = (0..self.riders.len()).filter(|&i| matches!(self.riders[i].state, RState::Idle)).collect();
            order.sort_by_key(|&i| (self.riders[i].want.need == Need::Filler, self.riders[i].since, i));
            for i in order {
                let busy = self
                    .riders
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| *j != i)
                    .fold(borrowed, |a, (_, o)| a.and(o.busy()));
                self.pick(lib, i, (busy, holds), props, host, now, out);
            }
        }
        for i in 0..self.riders.len() {
            self.step_unwind(lib, i, props, host, now, out);
        }
    }

    #[expect(clippy::too_many_arguments, reason = "one rider's pick reads the whole tick")]
    fn pick(
        &mut self,
        lib: &LifeTable,
        i: usize,
        (busy, holds): (Channels, Channels),
        props: &Props,
        host: &mut dyn FnMut(FactKey) -> FactValue,
        now: u64,
        out: &mut Out,
    ) {
        let seed = self.seed;
        let r = &mut self.riders[i];
        let mut open = Vec::new();
        // Rests alone do not keep a rider with uses going: its goal could never come.
        let uses = r.act.entries.iter().any(|e| !matches!(e.what, Do::Rest(_)));
        let mut usable = !uses;
        for (e, entry) in r.act.entries.iter().enumerate() {
            if r.failed[e] {
                continue;
            }
            usable |= !matches!(entry.what, Do::Rest(_));
            let fits = match &entry.what {
                Do::Rest(_) => true,
                Do::Use { .. } => r.moves[e].as_ref().is_some_and(|m| !m.channels.meets(busy.and(holds))),
                // What the base holds is its own standing: a clip over it has that for as long.
                Do::Play(m) => !m.channels.meets(busy.and(r.busy())),
            };
            let mut read = Reader { lib, props, roles: &r.act.roles, bind: &r.bind, target: None, host: &mut *host };
            if fits && read.holds(&entry.when) {
                open.push(e);
            }
        }
        if !usable {
            unwind(r, Report::Failed(Why::NoMove), out);
            return;
        }
        // Nobody makes the same gesture twice in a row, when there is another.
        let other = |e: &usize| matches!(r.act.entries[*e].what, Do::Play(_)) && Some(*e) != r.last;
        if open.iter().any(other) {
            open.retain(|e| Some(*e) != r.last);
        }
        let roll1 = roll(seed, now, &r.act.id, r.picks);
        r.picks += 1;
        let Some(e) = weighted(&open, |e| r.act.entries[e].weight, roll1) else { return };
        match &r.act.entries[e].what {
            Do::Rest([lo, hi]) => {
                let roll2 = roll(seed, now, &r.act.id, r.picks);
                r.picks += 1;
                #[expect(clippy::cast_possible_truncation, reason = "a share of a range of seconds")]
                let s = lo + (hi - lo) * roll2 as f32;
                r.state = RState::Rest(now + ms(s));
            }
            Do::Play(m) => {
                let clip = m.parts.loop_.first().map(|a| a.clip.clone()).unwrap_or_default();
                self.next += 1;
                let id = JobId(self.next);
                out.jobs.push((id, Job::Clip { clip, channels: m.channels, length_s: m.length_s }));
                r.last = Some(e);
                r.state = RState::Clip { job: id, entry: e };
                r.since = now;
            }
            Do::Use { role, .. } => {
                let (role, mv) = (*role, r.moves[e].clone().expect("an open use has a move"));
                let Some(thing) = r.bound(role).cloned() else { return };
                let in_hand = r.held.iter().any(|(h, _)| *h == role);
                let own = r.act.roles[role].kind == RoleKind::Own;
                self.next += 1;
                let id = JobId(self.next);
                let r = &mut self.riders[i];
                if mv.held && !in_hand {
                    out.jobs.push((id, Job::Take { thing, own }));
                    r.state = RState::Take { job: id, entry: e };
                } else {
                    out.jobs.push((id, play(lib, r, &mv, &thing, host, props, now)));
                    r.state = RState::Play { job: id, entry: e, mv, thing };
                }
                r.since = now;
            }
        }
    }

    fn step_unwind(&mut self, lib: &LifeTable, i: usize, props: &Props, host: &mut dyn FnMut(FactKey) -> FactValue, now: u64, out: &mut Out) {
        let RState::Unwind { job: None, steps, end } = &mut self.riders[i].state else { return };
        let Some(step) = steps.pop() else {
            let end = end.clone();
            self.riders[i].state = RState::Over(end);
            return;
        };
        self.next += 1;
        let id = JobId(self.next);
        let r = &mut self.riders[i];
        let (job, current) = match step {
            Step::Undo(mv, thing) => (play(lib, r, &mv, &thing, host, props, now), Some((mv, thing))),
            Step::Return(role) => {
                r.held.retain(|(h, _)| *h != role);
                let own = r.act.roles[role].kind == RoleKind::Own;
                let Some(thing) = r.bound(role).cloned() else { return };
                (Job::Return { thing, own }, None)
            }
        };
        out.jobs.push((id, job));
        if let RState::Unwind { job, .. } = &mut r.state {
            *job = Some((id, current));
        }
        r.since = now;
    }

    fn report(&self, wanted: &Wanted, out: &mut Out) {
        out.base = self.base.as_ref().map(|b| match &b.state {
            BaseState::Entering(_) => Report::Seeking,
            BaseState::In | BaseState::Leaving(_) => Report::Running,
            BaseState::Over(r) => r.clone(),
        });
        let ready = self.ready(wanted);
        out.riders = self
            .riders
            .iter()
            .map(|r| {
                let report = match &r.state {
                    RState::Over(end) => end.clone(),
                    RState::Paused(c) => Report::Paused(*c),
                    RState::Idle if !ready => Report::Seeking,
                    _ => Report::Running,
                };
                (r.want.activity.clone(), report)
            })
            .collect();
    }
}

/// A rider for `w`, its things given their start quantities.
fn start(lib: &LifeTable, w: &WantRider, base: Option<&RecordId>, holds: Channels, props: &mut Props, now: u64, seed: u64) -> RiderRun {
    let over = |act: Arc<Activity>, why: Why| RiderRun {
        want: w.clone(),
        bind: Vec::new(),
        moves: Vec::new(),
        failed: Vec::new(),
        all: Channels::NONE,
        state: RState::Over(Report::Failed(why)),
        held: Vec::new(),
        undo: Vec::new(),
        last: None,
        picks: 0,
        since: now,
        pause: None,
        seed,
        act,
    };
    let Some(act) = lib.activities.get(&w.activity).cloned() else {
        let none = Activity { id: w.activity.clone(), bases: Vec::new(), spot: None, roles: Vec::new(), goal: None, entries: Vec::new() };
        return over(Arc::new(none), Why::Unknown);
    };
    if !act.rides_on(base) {
        return over(act, Why::Base);
    }
    let bind: Vec<Option<Bound>> =
        act.roles.iter().map(|r| w.roles.iter().find(|(n, _)| *n == r.name).map(|(_, b)| b.clone())).collect();
    if let Some(i) = bind.iter().position(Option::is_none) {
        let name = act.roles[i].name.clone();
        return over(act, Why::Unbound(name));
    }
    for (role, b) in act.roles.iter().zip(&bind) {
        let Some(b) = b else { continue };
        for (q, v) in &role.start {
            props.start(b.thing, q, *v);
        }
    }
    let mut channel_bound = false;
    let mut moves = Vec::with_capacity(act.entries.len());
    let mut failed = Vec::with_capacity(act.entries.len());
    for e in &act.entries {
        let (m, bad) = match &e.what {
            Do::Rest(_) => (None, false),
            Do::Play(m) => {
                let stands = base.and_then(|b| lib.bases.get(b)).is_some_and(|b| b.at == BaseAt::Spot);
                channel_bound |= !stands;
                (Some(m.clone()), !stands)
            }
            Do::Use { name, role } => {
                let class = bind[*role].as_ref().map(|b| b.class.as_str()).unwrap_or_default();
                let m = lib.moves.get(&RecordId::new(&format!("{class}.{name}"))).cloned();
                let fits = m.as_ref().is_some_and(|m| !m.channels.meets(holds));
                channel_bound |= m.is_some() && !fits;
                (m, !fits)
            }
        };
        moves.push(m);
        failed.push(bad);
    }
    let all = moves.iter().zip(&failed).filter(|(_, f)| !**f).filter_map(|(m, _)| m.as_ref()).fold(Channels::NONE, |a, m| a.and(m.channels));
    let mut r = RiderRun {
        want: w.clone(),
        act,
        bind,
        moves,
        failed,
        all,
        state: RState::Idle,
        held: Vec::new(),
        undo: Vec::new(),
        last: None,
        picks: 0,
        since: now,
        pause: None,
        seed,
    };
    if r.failed.iter().all(|f| *f) {
        r.state = RState::Over(Report::Failed(if channel_bound { Why::Channels } else { Why::NoMove }));
    }
    r
}

/// Begins the polite way out: the running job stopped, the undos newest first, the things returned; then `end`.
fn unwind(r: &mut RiderRun, end: Report, out: &mut Out) {
    if matches!(r.state, RState::Unwind { .. } | RState::Over(_)) {
        return;
    }
    out.stops.extend(r.job());
    let mut steps: Vec<Step> = r.held.iter().map(|(role, _)| Step::Return(*role)).collect();
    steps.extend(r.undo.drain(..).map(|(m, b)| Step::Undo(m, b)));
    r.pause = None;
    r.state = RState::Unwind { job: None, steps, end };
}

/// Applies the effects of `mv` at mark `name` to `thing`; whether the mark is safe to stop at.
fn fire(mv: &Move, name: &str, thing: &Bound, props: &mut Props, out: &mut Out) -> bool {
    let Some(m) = mv.marks.iter().position(|m| m.name == name) else { return false };
    for effect in mv.effects.iter().filter(|e| e.mark() == m) {
        match effect {
            Effect::Add { quantity, by, .. } => {
                props.add(thing.thing, quantity, *by);
            }
            Effect::Set { quantity, to, .. } => props.set(thing.thing, quantity, *to),
            Effect::Host { .. } => {}
        }
        out.fired.push(Fired { effect: effect.clone(), thing: thing.clone(), cause: Cause::Mark });
    }
    mv.marks[m].safe
}

/// The play job of `mv` on `thing`: its parts picked against the facts.
fn play(
    lib: &LifeTable,
    r: &mut RiderRun,
    mv: &Move,
    thing: &Bound,
    host: &mut dyn FnMut(FactKey) -> FactValue,
    props: &Props,
    now: u64,
) -> Job {
    let mut picked = [None, None, None];
    for (slot, part) in picked.iter_mut().zip([Part::Enter, Part::Loop, Part::Exit]) {
        let roll = roll(r.seed, now, &mv.id, r.picks);
        r.picks += 1;
        let mut read = Reader { lib, props, roles: &r.act.roles, bind: &r.bind, target: Some(thing), host: &mut *host };
        *slot = mv.parts.pick(part, &mut |k| read.get(k), roll).map(str::to_owned);
    }
    let [enter, hold, exit] = picked;
    Job::Play { use_id: mv.id.clone(), thing: thing.clone(), enter, hold: hold.unwrap_or_default(), exit }
}

/// A number in `0..1` from the actor's seed, the time, a record and a count.
fn roll(seed: u64, now: u64, id: &RecordId, count: u32) -> f64 {
    let x = splitmix64(seed ^ now.rotate_left(17) ^ (u64::from(fnv1a32(id.as_str().as_bytes())) << 32) ^ u64::from(count));
    f64::from(u32::try_from(x >> 32).unwrap_or(0)) / 4_294_967_296.0
}
