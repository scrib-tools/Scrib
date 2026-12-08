//! `AI11a`: schedules as content (`docs/specs/ai-schedules.md`). Pure, Bevy-free, host-only.
//!
//! - [`ScheduleDef`] (`sf.ai.schedule`, [`SCHEDULE_KIND`]): time windows, each `days` (every day,
//!   or weekday names of the calendar), `from`/`to` as `"HH:MM"` minutes of the **calendar** day
//!   (not `GameTime`'s 1,440-minute bookkeeping day: a calendar day need not be 24 h), a
//!   [`PlaceRef`] and a [`WindowAct`]. A window with `to < from` crosses midnight and belongs to
//!   the day it starts on. `from == to` is a record load error ([`WindowDef`] deserializes through
//!   its checks).
//! - [`resolve`]: the calendar-dependent checks (weekday names, a calendar with weeks, the day's
//!   length, no two windows overlapping on any day, after-midnight parts included) and the places
//!   ([`PlaceRef`] → [`Location`] by the adapter; one unresolved place = no schedule).
//! - [`ResolvedSchedule::active_window`] and [`ResolvedSchedule::next_edge`]: the window serving
//!   at an instant and the next window start or end strictly after one. Edges are rounded down to
//!   the minute (a directive's `Limit::Until` is a `GameTime` minute).
//!
//! - `AI11b`: the [`ScheduleRules`] seam (which actor runs which resolved schedule; the adapter's
//!   quest-safety validator vetoes by answering `None`), [`NoSchedules`] (classic rules), and
//!   [`reconcile`], the one function that pushes or cancels [`DirectiveSource::Schedule`]
//!   directives: it makes the stack agree with the window active at an instant (a `GoTo` +
//!   `StayNear` pair, both `Limit::Until(end)`), and doing it twice changes nothing.
//! - `AI11c`: [`ScheduledEnv`], a host [`LogicalEnv`] with the schedule edges as tier-0 events.
//!
//! The overlap check is conservative on calendars with days out of the week (festivals): the
//! after-midnight part of a window is checked against every day that may follow its own.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sf_calendar::CalendarView;
use sf_ids::GameInstant;
use sf_ids::clock::MS_PER_MINUTE;
use sf_ids::ActorKey;
use sf_records::{RecordDb, RecordError, RecordId};
use sf_rpg::GameTime;
use sf_world::{Location, PlacementId};

use crate::directive::{
    DirectiveDone, DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, Limit, SlotWant, StackPolicy,
};
use crate::doing::DoNear;
use crate::logical::{LogicalEnv, RouteRef};

/// `sf_records` kind of schedules.
pub const SCHEDULE_KIND: &str = "sf.ai.schedule";

/// Registers [`SCHEDULE_KIND`] and what a `Do` window resolves through ([`crate::place`]'s kinds). Call once before
/// loading mods.
///
/// # Errors
/// The kind already registered with another type.
pub fn register_schedule_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<ScheduleDef>(SCHEDULE_KIND)?;
    crate::place::register_kinds(db)
}

// tunables: const (maths: minutes per hour)
const MINUTES_PER_HOUR: u32 = 60;

/// A minute of the calendar day; `"HH:MM"` in content (`"24:00"` and, on a longer day, later hours
/// are allowed; [`resolve`] checks them against the day's length).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DayMinute(pub u32);

impl DayMinute {
    pub const fn hm(hour: u32, minute: u32) -> Self {
        Self(hour * MINUTES_PER_HOUR + minute)
    }

    /// Parses `"HH:MM"` (one or two hour digits, two minute digits, minute < 60).
    ///
    /// # Errors
    /// [`ScheduleError::BadTime`].
    pub fn parse(s: &str) -> Result<Self, ScheduleError> {
        let bad = || ScheduleError::BadTime(s.to_owned());
        let (h, m) = s.split_once(':').ok_or_else(bad)?;
        let digits = |t: &str, len: std::ops::RangeInclusive<usize>| len.contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit());
        if !digits(h, 1..=2) || !digits(m, 2..=2) {
            return Err(bad());
        }
        let (h, m): (u32, u32) = (h.parse().map_err(|_| bad())?, m.parse().map_err(|_| bad())?);
        if m >= MINUTES_PER_HOUR {
            return Err(bad());
        }
        Ok(Self::hm(h, m))
    }

    fn ms(self) -> u64 {
        u64::from(self.0) * MS_PER_MINUTE
    }
}

impl fmt::Display for DayMinute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.0 / MINUTES_PER_HOUR, self.0 % MINUTES_PER_HOUR)
    }
}

impl Serialize for DayMinute {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for DayMinute {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::parse(&s).map_err(serde::de::Error::custom)
    }
}

/// Where a window sends the actor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PlaceRef {
    /// Resolved by the adapter per actor ("home", "work", a slot tag).
    Anchor(String),
    /// A fixed place.
    At(Location),
}

/// What the actor does at the place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum WindowAct {
    /// Stay within `radius_m` metres of the place.
    Stay { radius_m: f32 },
    /// Use a slot within `radius_m` metres of the place whose tags include every one of `tags`
    /// (AI14, `docs/specs/ai-slots.md`: a chair, a counter); the window's directive is a
    /// [`DirectiveKind::UseNear`], a stay where no slot can be used.
    Use { radius_m: f32, tags: Vec<String> },
    /// Do something the places within `radius_m` metres offer for the window's `occasion` (LF-3, [`crate::place`]);
    /// nothing fits: a stay. `what` narrows it to a kind of thing: an activity, or the first words of its dotted name.
    Do {
        radius_m: f32,
        #[serde(default)]
        what: Option<String>,
    },
}

impl WindowAct {
    /// The act's radius, m.
    #[must_use]
    pub fn radius_m(&self) -> f32 {
        match self {
            Self::Stay { radius_m } | Self::Use { radius_m, .. } | Self::Do { radius_m, .. } => *radius_m,
        }
    }

    /// The directive the act gives at `place` (a `Do`: for `occasion`).
    #[must_use]
    pub fn directive(&self, place: Location, occasion: Option<&str>) -> DirectiveKind {
        match self {
            Self::Stay { radius_m } => DirectiveKind::StayNear { home: place, radius: *radius_m },
            Self::Do { radius_m, what } => {
                DirectiveKind::Do(Box::new(DoNear::new(place, *radius_m, occasion.unwrap_or_default(), what.as_deref())))
            }
            Self::Use { radius_m, tags } => {
                DirectiveKind::UseNear { place, radius: *radius_m, want: SlotWant { all: tags.clone() } }
            }
        }
    }
}

/// One time window of a schedule, as content writes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "WindowRaw")]
pub struct WindowDef {
    /// `None`: every day; else the weekday names it runs on (a day out of the week gets none).
    pub days: Option<Vec<String>>,
    pub from: DayMinute,
    /// `to < from`: crosses midnight.
    pub to: DayMinute,
    pub place: PlaceRef,
    /// What kind of time it is: a tag of content (a word the places' offers are `for`), needed by a `Do`.
    pub occasion: Option<String>,
    pub act: WindowAct,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WindowRaw {
    #[serde(default)]
    days: Option<Vec<String>>,
    from: DayMinute,
    to: DayMinute,
    place: PlaceRef,
    #[serde(default)]
    occasion: Option<String>,
    act: WindowAct,
}

impl TryFrom<WindowRaw> for WindowDef {
    type Error = ScheduleError;

    fn try_from(r: WindowRaw) -> Result<Self, ScheduleError> {
        if r.from == r.to {
            return Err(ScheduleError::EmptyWindow(r.from));
        }
        if r.days.as_ref().is_some_and(Vec::is_empty) {
            return Err(ScheduleError::EmptyDays);
        }
        let radius_m = r.act.radius_m();
        if !radius_m.is_finite() || radius_m < 0.0 {
            return Err(ScheduleError::BadRadius(radius_m));
        }
        if let WindowAct::Use { tags, .. } = &r.act
            && (tags.is_empty() || tags.iter().any(String::is_empty))
        {
            return Err(ScheduleError::NoUseTags);
        }
        if matches!(r.act, WindowAct::Do { .. }) && r.occasion.as_ref().is_none_or(String::is_empty) {
            return Err(ScheduleError::NoOccasion);
        }
        Ok(Self { days: r.days, from: r.from, to: r.to, place: r.place, occasion: r.occasion, act: r.act })
    }
}

/// A schedule record (`sf.ai.schedule`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ScheduleDef {
    pub windows: Vec<WindowDef>,
}

/// A schedule's errors; windows are 0-based indices.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum ScheduleError {
    #[error("\"{0}\" is not a time of day (HH:MM)")]
    BadTime(String),
    #[error("window from {0} to {0} is empty")]
    EmptyWindow(DayMinute),
    #[error("a window's day list is empty (leave `days` out for every day)")]
    EmptyDays,
    #[error("stay radius {0} m is not a distance")]
    BadRadius(f32),
    #[error("a `Use` window names no slot tag (or an empty one)")]
    NoUseTags,
    #[error("a `Do` window names no occasion")]
    NoOccasion,
    #[error("window {window}: no weekday \"{name}\" in the calendar")]
    UnknownWeekday { window: usize, name: String },
    #[error("window {window} names weekdays, but the calendar has no weeks")]
    NoWeeks { window: usize },
    #[error("window {window}: {at} is past the end of the day")]
    PastDayEnd { window: usize, at: DayMinute },
    #[error("windows {a} and {b} overlap")]
    Overlap { a: usize, b: usize },
}

/// A window with its weekdays as calendar indices and its place resolved.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedWindow {
    /// `None`: every day.
    pub days: Option<Vec<u32>>,
    pub from: DayMinute,
    pub to: DayMinute,
    pub place: Location,
    /// [`WindowDef::occasion`].
    pub occasion: Option<String>,
    pub act: WindowAct,
}

/// One occurrence of a window: `start <= t < end` (minute-rounded instants).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowSpan {
    /// Index into [`ResolvedSchedule::windows`].
    pub index: usize,
    pub start: GameInstant,
    pub end: GameInstant,
}

/// A schedule ready for one actor.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedSchedule {
    /// The record it came from (the `origin` of its directives).
    pub id: RecordId,
    pub windows: Vec<ResolvedWindow>,
}

/// Checks `def` against `cal` and resolves its places. `Ok(None)` when a place does not resolve
/// (the actor stays unscheduled, never half scheduled).
///
/// # Errors
/// An unknown weekday, weekdays on a calendar without weeks, a time past the day's end, or two
/// windows overlapping on some day.
pub fn resolve(
    id: RecordId,
    def: &ScheduleDef,
    cal: &CalendarView,
    mut place: impl FnMut(&PlaceRef) -> Option<Location>,
) -> Result<Option<ResolvedSchedule>, ScheduleError> {
    let calendar = cal.calendar();
    let weeks = !calendar.weekdays.is_empty() && calendar.epoch.weekday.is_some();
    let day_ms = cal.day_ms();
    let mut days = Vec::with_capacity(def.windows.len());
    for (window, w) in def.windows.iter().enumerate() {
        for at in [w.from, w.to] {
            let past = if at == w.from { at.ms() >= day_ms } else { at.ms() > day_ms };
            if past {
                return Err(ScheduleError::PastDayEnd { window, at });
            }
        }
        days.push(match &w.days {
            None => None,
            Some(_) if !weeks => return Err(ScheduleError::NoWeeks { window }),
            Some(names) => Some(weekday_indices(window, names, &calendar.weekdays)?),
        });
    }
    let types = DayTypes { weeks: if weeks { calendar.weekdays.len() } else { 0 }, out: !weeks || calendar.months.iter().any(|m| !m.in_week) };
    check_overlaps(def, &days, &types, day_ms)?;
    let mut windows = Vec::with_capacity(def.windows.len());
    for (w, days) in def.windows.iter().zip(days) {
        let Some(place) = place(&w.place) else { return Ok(None) };
        windows.push(ResolvedWindow { days, from: w.from, to: w.to, place, occasion: w.occasion.clone(), act: w.act.clone() });
    }
    Ok(Some(ResolvedSchedule { id, windows }))
}

fn weekday_indices(window: usize, names: &[String], weekdays: &[String]) -> Result<Vec<u32>, ScheduleError> {
    names
        .iter()
        .map(|name| {
            weekdays
                .iter()
                .position(|w| w.eq_ignore_ascii_case(name))
                .and_then(|i| u32::try_from(i).ok())
                .ok_or_else(|| ScheduleError::UnknownWeekday { window, name: name.clone() })
        })
        .collect()
}

/// The kinds of day a window can fall on: each weekday, and days out of the week.
struct DayTypes {
    /// Weekdays (0: no weeks).
    weeks: usize,
    /// Whether days without a weekday exist (always, without weeks).
    out: bool,
}

impl DayTypes {
    /// Day types `0..weeks` are weekdays, `weeks` is "out of the week".
    fn all(&self) -> impl Iterator<Item = usize> {
        (0..self.weeks).chain(self.out.then_some(self.weeks))
    }

    fn applies(days: Option<&Vec<u32>>, d: usize) -> bool {
        days.is_none_or(|list| list.iter().any(|&w| w as usize == d))
    }

    /// Whether a day of type `next` may follow one of type `d` (conservative across festivals).
    fn may_follow(&self, d: usize, next: usize) -> bool {
        if d < self.weeks {
            next == (d + 1) % self.weeks || next == self.weeks
        } else {
            true
        }
    }
}

fn check_overlaps(def: &ScheduleDef, days: &[Option<Vec<u32>>], types: &DayTypes, day_ms: u64) -> Result<(), ScheduleError> {
    // The ms intervals window `w` covers on a day of type `d`: its own part and the
    // after-midnight part of a crossing window from the day before.
    let segments = |w: usize, d: usize| {
        let win = &def.windows[w];
        let crosses = win.to < win.from;
        let mut out = Vec::new();
        if DayTypes::applies(days[w].as_ref(), d) {
            out.push((win.from.ms(), if crosses { day_ms } else { win.to.ms() }));
        }
        if crosses && win.to.0 > 0 && types.all().any(|p| DayTypes::applies(days[w].as_ref(), p) && types.may_follow(p, d)) {
            out.push((0, win.to.ms()));
        }
        out
    };
    for d in types.all() {
        for a in 0..def.windows.len() {
            for b in a + 1..def.windows.len() {
                let (sa, sb) = (segments(a, d), segments(b, d));
                if sa.iter().any(|x| sb.iter().any(|y| x.0 < y.1 && y.0 < x.1)) {
                    return Err(ScheduleError::Overlap { a, b });
                }
            }
        }
    }
    Ok(())
}

fn floor_minute(ms: u64) -> GameInstant {
    GameInstant(ms - ms % MS_PER_MINUTE)
}

impl ResolvedWindow {
    fn applies_on(&self, cal: &CalendarView, day: u64) -> bool {
        match &self.days {
            None => true,
            Some(list) => cal.date(GameInstant(day * cal.day_ms())).weekday.is_some_and(|w| list.contains(&w)),
        }
    }

    /// This window's occurrence starting on `day` (days since the epoch).
    fn span_on(&self, day: u64, day_ms: u64) -> (GameInstant, GameInstant) {
        let start = day * day_ms;
        let end = if self.to < self.from { start + day_ms + self.to.ms() } else { start + self.to.ms() };
        (floor_minute(start + self.from.ms()), floor_minute(end))
    }
}

impl ResolvedSchedule {
    /// The window serving at `t`, if any.
    pub fn active_window(&self, cal: &CalendarView, t: GameInstant) -> Option<WindowSpan> {
        let day_ms = cal.day_ms();
        let today = t.0 / day_ms;
        // Tomorrow too: on a day that is not whole minutes, its rounded start may precede it.
        for day in today.saturating_sub(1)..=today + 1 {
            for (index, w) in self.windows.iter().enumerate() {
                if !w.applies_on(cal, day) {
                    continue;
                }
                let (start, end) = w.span_on(day, day_ms);
                if start <= t && t < end {
                    return Some(WindowSpan { index, start, end });
                }
            }
        }
        None
    }

    /// The first window start or end strictly after `after`; `None` when no window ever runs
    /// (searched over a year and a week).
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a year's days, finite and > 0")]
    pub fn next_edge(&self, cal: &CalendarView, after: GameInstant) -> Option<GameInstant> {
        if self.windows.is_empty() {
            return None;
        }
        let day_ms = cal.day_ms();
        let first = (after.0 / day_ms).saturating_sub(1);
        let span = cal.mean_year_days().ceil() as u64 + cal.calendar().weekdays.len() as u64 + 2;
        let mut best: Option<GameInstant> = None;
        for day in first..=first + span {
            if best.is_some_and(|b| b <= floor_minute(day * day_ms)) {
                break;
            }
            for w in self.windows.iter().filter(|w| w.applies_on(cal, day)) {
                let (start, end) = w.span_on(day, day_ms);
                for e in [start, end] {
                    if e > after && best.is_none_or(|b| e < b) {
                        best = Some(e);
                    }
                }
            }
        }
        best
    }

    /// AIX-1 (ai-schedules.md "Stagger"): every window moved by `shift_min` minutes, wrapping round the
    /// calendar day; a window pushed into the next or the previous day takes the next or previous weekday. A
    /// whole-day window (`00:00`-end of day) has no edge to move and stays. The windows keep their order and
    /// lengths, so a schedule that passed [`resolve`] still has no overlap.
    #[must_use]
    #[expect(clippy::cast_possible_truncation, clippy::cast_possible_wrap, reason = "minutes of a day")]
    pub fn shifted(&self, shift_min: i32, cal: &CalendarView) -> Self {
        let day = (cal.day_ms() / MS_PER_MINUTE) as i64;
        let weeks = cal.calendar().weekdays.len() as i64;
        let shift = i64::from(shift_min);
        let windows = self
            .windows
            .iter()
            .map(|w| {
                let (from, to) = (i64::from(w.from.0), i64::from(w.to.0));
                if shift == 0 || day <= 0 || (from == 0 && to >= day) {
                    return w.clone();
                }
                let moved = from + shift;
                let days_moved = moved.div_euclid(day);
                let days = w.days.as_ref().map(|list| {
                    let mut out: Vec<u32> =
                        list.iter().map(|&d| if weeks > 0 { (i64::from(d) + days_moved).rem_euclid(weeks) as u32 } else { d }).collect();
                    out.sort_unstable();
                    out
                });
                ResolvedWindow {
                    days,
                    from: DayMinute(moved.rem_euclid(day) as u32),
                    // `to` stays in 1..=day: an end landing on midnight is the day's end, not its start.
                    to: DayMinute(((to + shift - 1).rem_euclid(day) + 1) as u32),
                    place: w.place.clone(),
                    occasion: w.occasion.clone(),
                    act: w.act.clone(),
                }
            })
            .collect();
        Self { id: self.id.clone(), windows }
    }
}

/// AIX-1: `actor`'s schedule offset in whole minutes, in `-max_min..=max_min`, seeded by its key alone
/// ([`crate::actor_hash`]), so it is the same on every load and in every save; `0` when `max_min` is 0.
#[must_use]
#[expect(clippy::cast_possible_truncation, clippy::cast_possible_wrap, reason = "the remainder is below 2 * max_min + 1")]
pub fn stagger_minutes(actor: ActorKey, max_min: u32) -> i32 {
    if max_min == 0 {
        return 0;
    }
    let span = 2 * u64::from(max_min) + 1;
    (crate::sight::actor_hash(actor) % span) as i32 - max_min as i32
}

// --- AI11b: the seam and reconcile -----------------------------------------------------------

/// Which schedule each actor runs (ai-schedules.md "The seam"). The adapter resolves anchors when
/// it builds its rules and answers `None` for actors its quest-safety validator excludes.
pub trait ScheduleRules: Send + Sync {
    /// The actor's resolved schedule; `None`: unscheduled (classic rules, not assigned, vetoed,
    /// or an anchor that does not resolve).
    fn schedule_of(&self, actor: ActorKey) -> Option<&ResolvedSchedule>;
}

/// Classic rules: nobody is scheduled, every stack keeps its record directives only.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoSchedules;

impl ScheduleRules for NoSchedules {
    fn schedule_of(&self, _actor: ActorKey) -> Option<&ResolvedSchedule> {
        None
    }
}

/// What a [`reconcile`] changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reconciled {
    /// `Schedule` directives cancelled (another schedule's, or a window no longer active).
    pub cancelled: usize,
    /// Whether the active window's pair was pushed.
    pub pushed: bool,
}

/// Makes `stack` agree with the window of `sched` active at `t` (ai-schedules.md "Edges"):
///
/// 0. advances the stack to `t`, so a pair whose `Until` is `t` ends `Expired`;
/// 1. cancels every [`DirectiveSource::Schedule`] directive whose origin is not `sched`'s id
///    (`sched` = `None` cancels them all) or whose `Limit::Until` is not the active window's end;
/// 2. pushes the active window's pair if the stack holds no directive of it: the act's
///    directive (`StayNear { place, radius }`, `UseNear` for a `Use` act, `Do` for a `Do`), then `GoTo(place)` (served first under a newest-first policy), both
///    `Schedule`, origin the schedule id, `Limit::Until(end)`.
///
/// Calling it again at the same `t` changes nothing. Directives of other sources are never
/// touched by it (a policy may still act on the push: that is the adapter's).
pub fn reconcile<P: StackPolicy + ?Sized>(
    stack: &mut DirectiveStack,
    sched: Option<&ResolvedSchedule>,
    cal: &CalendarView,
    t: GameInstant,
    policy: &P,
    events: &mut Vec<DirectiveDone>,
) -> Reconciled {
    let now = GameTime::from_instant(t);
    stack.advance(now, policy, events);
    let active = sched.and_then(|s| s.active_window(cal, t).map(|span| (s, span)));
    let current = active.map(|(s, span)| (s.id.clone(), Limit::Until(GameTime::from_instant(span.end))));
    let ours = |spec: &DirectiveSpec| {
        current.as_ref().is_some_and(|(id, until)| spec.origin.as_ref() == Some(id) && spec.limit == Some(*until))
    };
    let cancelled = stack.cancel_where(now, policy, events, |d| d.spec.source == DirectiveSource::Schedule && !ours(&d.spec));
    let mut pushed = false;
    if let (Some((s, span)), Some((_, until))) = (active, current.as_ref())
        && !stack.iter().any(|d| d.spec.source == DirectiveSource::Schedule && ours(&d.spec))
    {
        let w = &s.windows[span.index];
        let spec = |kind| DirectiveSpec::new(kind, DirectiveSource::Schedule).limit(*until).origin(s.id.clone());
        stack.push(spec(w.act.directive(w.place.clone(), w.occasion.as_deref())), now, policy, events);
        stack.push(spec(DirectiveKind::GoTo(w.place.clone())), now, policy, events);
        pushed = true;
    }
    Reconciled { cancelled, pushed }
}

// --- AI11c: tier-0 hooks -----------------------------------------------------------------------

/// The host's [`LogicalEnv`] with schedule window edges added (ai-schedules.md "Tiers and
/// fast-forward"): [`LogicalEnv::next_window_edge`] is the actor's next window start or end
/// strictly after `after` ([`ResolvedSchedule::next_edge`]), [`LogicalEnv::on_window_edge`]
/// calls [`reconcile`]. Everything else is `inner`'s; `inner`'s own window hooks are shadowed.
///
/// [`LogicalState::step`](crate::LogicalState::step) already takes an edge as an event among
/// arrivals and deadlines, so a [`fast_forward`](crate::fast_forward) over a span pushes the same
/// pairs, in the same order, as stepping it minute by minute.
#[derive(Clone, Copy)]
pub struct ScheduledEnv<'a> {
    /// The host env: routes, placements, other actors.
    pub inner: &'a dyn LogicalEnv,
    /// Which actor runs which schedule.
    pub rules: &'a dyn ScheduleRules,
    /// The calendar `rules` were resolved against.
    pub cal: &'a CalendarView,
}

impl LogicalEnv for ScheduledEnv<'_> {
    fn route(&self, actor: ActorKey, from: &Location, to: &Location) -> Option<RouteRef> {
        self.inner.route(actor, from, to)
    }

    fn point_on(&self, actor: ActorKey, route: &RouteRef, progress_m: f32) -> Location {
        self.inner.point_on(actor, route, progress_m)
    }

    fn placement(&self, id: PlacementId) -> Option<Location> {
        self.inner.placement(id)
    }

    fn use_arrived(&self, actor: ActorKey, id: PlacementId, source: DirectiveSource) -> bool {
        self.inner.use_arrived(actor, id, source)
    }

    fn actor_position(&self, actor: ActorKey, at: GameInstant) -> Option<Location> {
        self.inner.actor_position(actor, at)
    }

    fn next_window_edge(&self, actor: ActorKey, after: GameInstant) -> Option<GameInstant> {
        self.rules.schedule_of(actor).and_then(|s| s.next_edge(self.cal, after))
    }

    fn on_window_edge(
        &self,
        actor: ActorKey,
        at: GameTime,
        _pos: &Location,
        stack: &mut DirectiveStack,
        policy: &dyn StackPolicy,
        events: &mut Vec<DirectiveDone>,
    ) {
        reconcile(stack, self.rules.schedule_of(actor), self.cal, at.instant(), policy, events);
    }
}
