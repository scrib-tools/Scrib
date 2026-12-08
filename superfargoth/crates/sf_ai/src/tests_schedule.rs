//! ai-schedules.md `AI11a`: window edges on the calendar day (plain, midnight crossing, weekday
//! lists vs a day out of the week, a 26 h day, `24:00`, a day that is not whole minutes), every
//! error message, unresolved places, and the record kind.

use glam::DVec3;
use serde_json::json;
use sf_calendar::{Calendar, CalendarView, Month};
use sf_coords::WorldPos;
use sf_ids::GameInstant;
use sf_records::{RecordDb, RecordId};
use sf_world::{Location, WorldspaceId};

use crate::schedule::resolve;
use crate::*;

const MIN: u64 = 60_000;
const DAY: u64 = 1440 * MIN;

/// Day `day`, `h:m`, on a 24 h calendar.
fn t(day: u64, h: u64, m: u64) -> GameInstant {
    GameInstant(day * DAY + (h * 60 + m) * MIN)
}

fn shop() -> Location {
    Location::new(WorldspaceId::new("test.shop"), WorldPos::from_f64(DVec3::new(1.0, 0.0, 2.0)))
}

fn window(days: Option<&[&str]>, from: (u32, u32), to: (u32, u32)) -> WindowDef {
    WindowDef {
        days: days.map(|d| d.iter().map(|s| (*s).to_owned()).collect()),
        from: DayMinute::hm(from.0, from.1),
        to: DayMinute::hm(to.0, to.1),
        place: PlaceRef::Anchor("work".to_owned()),
        occasion: None,
        act: WindowAct::Stay { radius_m: 4.0 },
    }
}

fn view(cal: &Calendar) -> CalendarView {
    CalendarView::new(cal).expect("valid calendar")
}

fn resolved(cal: &CalendarView, windows: Vec<WindowDef>) -> ResolvedSchedule {
    resolve(RecordId::new("test.sched"), &ScheduleDef { windows }, cal, |_| Some(shop()))
        .expect("valid schedule")
        .expect("places resolve")
}

fn err(cal: &CalendarView, windows: Vec<WindowDef>) -> String {
    resolve(RecordId::new("test.sched"), &ScheduleDef { windows }, cal, |_| Some(shop()))
        .expect_err("invalid schedule")
        .to_string()
}

#[expect(clippy::unnecessary_wraps, reason = "compared against `active_window`'s Option")]
fn span(index: usize, start: GameInstant, end: GameInstant) -> Option<WindowSpan> {
    Some(WindowSpan { index, start, end })
}

#[test]
fn plain_window_edges() {
    let cal = view(&Calendar::default());
    let s = resolved(&cal, vec![window(None, (8, 0), (20, 0))]);
    assert_eq!(s.active_window(&cal, t(0, 7, 59)), None);
    assert_eq!(s.active_window(&cal, t(0, 8, 0)), span(0, t(0, 8, 0), t(0, 20, 0)));
    assert_eq!(s.active_window(&cal, t(0, 19, 59)), span(0, t(0, 8, 0), t(0, 20, 0)));
    assert_eq!(s.active_window(&cal, t(0, 20, 0)), None);
    assert_eq!(s.next_edge(&cal, t(0, 0, 0)), Some(t(0, 8, 0)));
    assert_eq!(s.next_edge(&cal, t(0, 8, 0)), Some(t(0, 20, 0)));
    assert_eq!(s.next_edge(&cal, t(0, 20, 0)), Some(t(1, 8, 0)));
    assert_eq!(s.windows[0].place, shop());
}

#[test]
fn midnight_crossing_belongs_to_its_start_day() {
    // Calendar::default: day 0 is a Monday.
    let cal = view(&Calendar::default());
    let s = resolved(&cal, vec![window(Some(&["Monday"]), (22, 0), (2, 0))]);
    assert_eq!(s.active_window(&cal, t(1, 1, 0)), span(0, t(0, 22, 0), t(1, 2, 0)), "Tuesday 01:00");
    assert_eq!(s.active_window(&cal, t(1, 22, 30)), None, "Tuesday night");
    assert_eq!(s.active_window(&cal, t(0, 21, 59)), None);
    assert_eq!(s.next_edge(&cal, t(0, 22, 0)), Some(t(1, 2, 0)));
    assert_eq!(s.next_edge(&cal, t(1, 2, 0)), Some(t(7, 22, 0)), "next Monday");
}

#[test]
fn weekday_lists_skip_days_out_of_the_week() {
    // 7 in-week days, one festival day out of the week, then 20 more: day 7 has no weekday and
    // day 8 resumes the week on Monday.
    let c = Calendar {
        months: vec![
            Month { name: "A".to_owned(), days: 7, leap_days: 0, in_week: true },
            Month { name: "Fest".to_owned(), days: 1, leap_days: 0, in_week: false },
            Month { name: "B".to_owned(), days: 20, leap_days: 0, in_week: true },
        ],
        ..Calendar::default()
    };
    let cal = view(&c);
    let s = resolved(&cal, vec![window(None, (6, 0), (7, 0)), window(Some(&["monday"]), (8, 0), (9, 0))]);
    assert_eq!(s.active_window(&cal, t(7, 6, 30)), span(0, t(7, 6, 0), t(7, 7, 0)), "every-day window on the festival");
    assert_eq!(s.active_window(&cal, t(7, 8, 30)), None, "no weekday window on the festival");
    assert_eq!(s.active_window(&cal, t(8, 8, 30)), span(1, t(8, 8, 0), t(8, 9, 0)), "Monday after it");
    assert_eq!(s.next_edge(&cal, t(7, 7, 0)), Some(t(8, 6, 0)));
    assert_eq!(s.next_edge(&cal, t(8, 7, 0)), Some(t(8, 8, 0)));
}

#[test]
fn long_and_odd_days() {
    // A 26 h day: 24:00-26:00 is its last two hours, and 26:00 is the next day's start.
    let cal = view(&Calendar { hours_per_day: 26.0, ..Calendar::default() });
    let day26 = 26 * 60 * MIN;
    let s = resolved(&cal, vec![window(None, (24, 0), (26, 0))]);
    let start = GameInstant(24 * 60 * MIN);
    assert_eq!(s.active_window(&cal, GameInstant(25 * 60 * MIN)), span(0, start, GameInstant(day26)));
    assert_eq!(s.next_edge(&cal, start), Some(GameInstant(day26)));
    assert_eq!(s.next_edge(&cal, GameInstant(day26)), Some(GameInstant(day26 + 24 * 60 * MIN)));

    // "24:00" on a 24 h day ends at the next midnight; 00:00-06:00 does not overlap it.
    let cal = view(&Calendar::default());
    let s = resolved(&cal, vec![window(None, (20, 0), (24, 0)), window(None, (0, 0), (6, 0))]);
    assert_eq!(s.active_window(&cal, t(0, 23, 59)), span(0, t(0, 20, 0), t(1, 0, 0)));
    assert_eq!(s.active_window(&cal, t(1, 0, 0)), span(1, t(1, 0, 0), t(1, 6, 0)));

    // A 24.01 h day (~86 436 s): day 1 starts at 1440.6 min, so its 00:00 edge rounds down to 1440.
    let cal = view(&Calendar { hours_per_day: 24.01, ..Calendar::default() });
    assert_eq!(cal.day_ms(), 86_436_001, "f32 hours, rounded by sf_ids::clock::day_ms");
    let s = resolved(&cal, vec![window(None, (0, 0), (1, 0))]);
    assert_eq!(s.next_edge(&cal, GameInstant(60 * MIN)), Some(GameInstant(DAY)), "day 1 00:00 at 1440.6 min -> 1440");
    assert_eq!(s.next_edge(&cal, GameInstant(DAY)), Some(GameInstant(1500 * MIN)), "day 1 01:00 at 1500.6 min -> 1500");
    assert_eq!(s.active_window(&cal, GameInstant(DAY)), span(0, GameInstant(DAY), GameInstant(1500 * MIN)));
}

#[test]
fn record_load_errors() {
    let w = |from: &str, to: &str| json!({ "from": from, "to": to, "place": { "Anchor": "work" }, "act": { "Stay": { "radius_m": 4.0 } } });
    let load = |v: serde_json::Value| serde_json::from_value::<WindowDef>(v).map_err(|e| e.to_string());
    assert_eq!(load(w("08:00", "20:00")).map(|d| (d.from, d.to)), Ok((DayMinute::hm(8, 0), DayMinute::hm(20, 0))));
    assert_eq!(load(w("08:00", "08:00")), Err("window from 08:00 to 08:00 is empty".to_owned()));
    assert_eq!(load(w("8h00", "20:00")), Err("\"8h00\" is not a time of day (HH:MM)".to_owned()));
    assert_eq!(load(w("08:60", "20:00")), Err("\"08:60\" is not a time of day (HH:MM)".to_owned()));
    let mut v = w("08:00", "20:00");
    v["days"] = json!([]);
    assert_eq!(load(v), Err("a window's day list is empty (leave `days` out for every day)".to_owned()));
    let mut v = w("08:00", "20:00");
    v["act"] = json!({ "Stay": { "radius_m": -1.0 } });
    assert_eq!(load(v), Err("stay radius -1 m is not a distance".to_owned()));
    let mut v = w("08:00", "20:00");
    v["dayz"] = json!(["Monday"]);
    assert!(load(v).is_err(), "unknown fields are refused");
    // The record round-trips through its own serde form.
    let def = ScheduleDef { windows: vec![window(Some(&["Monday"]), (22, 0), (2, 0))] };
    let back: ScheduleDef = serde_json::from_value(serde_json::to_value(&def).unwrap()).unwrap();
    assert_eq!(back, def);
}

#[test]
fn resolve_errors() {
    let cal = view(&Calendar::default());
    assert_eq!(err(&cal, vec![window(Some(&["Morndas"]), (8, 0), (9, 0))]), "window 0: no weekday \"Morndas\" in the calendar");
    assert_eq!(err(&cal, vec![window(None, (8, 0), (12, 0)), window(None, (11, 0), (13, 0))]), "windows 0 and 1 overlap");
    assert_eq!(err(&cal, vec![window(None, (24, 0), (2, 0))]), "window 0: 24:00 is past the end of the day");
    assert_eq!(err(&cal, vec![window(None, (8, 0), (24, 1))]), "window 0: 24:01 is past the end of the day");
    // After-midnight parts count: Monday 22-02 runs into Tuesday 01-03, not into Wednesday's.
    assert_eq!(
        err(&cal, vec![window(Some(&["Monday"]), (22, 0), (2, 0)), window(Some(&["Tuesday"]), (1, 0), (3, 0))]),
        "windows 0 and 1 overlap"
    );
    let ok = resolve(
        RecordId::new("s"),
        &ScheduleDef { windows: vec![window(Some(&["Monday"]), (22, 0), (2, 0)), window(Some(&["Wednesday"]), (1, 0), (3, 0))] },
        &cal,
        |_| Some(shop()),
    );
    assert!(matches!(ok, Ok(Some(_))));
    // Back-to-back windows touch, they don't overlap.
    assert!(resolve(RecordId::new("s"), &ScheduleDef { windows: vec![window(None, (8, 0), (12, 0)), window(None, (12, 0), (20, 0))] }, &cal, |_| Some(shop())).is_ok());

    let mut c = Calendar::default();
    c.weekdays.clear();
    c.epoch.weekday = None;
    let no_weeks = view(&c);
    assert_eq!(err(&no_weeks, vec![window(Some(&["Monday"]), (8, 0), (9, 0))]), "window 0 names weekdays, but the calendar has no weeks");
}

#[test]
fn unresolved_place_leaves_the_actor_unscheduled() {
    let cal = view(&Calendar::default());
    let windows = vec![window(None, (8, 0), (20, 0)), window(None, (20, 0), (8, 0))];
    let mut seen = 0;
    let r = resolve(RecordId::new("s"), &ScheduleDef { windows }, &cal, |_| {
        seen += 1;
        (seen == 1).then(shop)
    });
    assert_eq!(r, Ok(None));
}

#[test]
fn record_kind_registers() {
    let mut db = RecordDb::new();
    register_schedule_kinds(&mut db).unwrap();
    assert!(db.is_serde_kind(SCHEDULE_KIND));
    assert_eq!(SCHEDULE_KIND, "sf.ai.schedule");
}

// --- AI11b: reconcile ------------------------------------------------------------------------

const NPC: ActorKey = ActorKey(0x5C);

fn home() -> Location {
    Location::new(WorldspaceId::new("test.home"), WorldPos::from_f64(DVec3::new(9.0, 0.0, 9.0)))
}

/// The shop's day in two windows that share the 12:00 edge.
fn two_shifts(cal: &CalendarView) -> ResolvedSchedule {
    resolved(cal, vec![window(None, (8, 0), (12, 0)), window(None, (12, 0), (20, 0))])
}

fn record_stack(at: GameInstant) -> DirectiveStack {
    let mut s = DirectiveStack::new(NPC, GameTime::from_instant(at));
    let wander = DirectiveSpec::new(DirectiveKind::StayNear { home: home(), radius: 5.0 }, DirectiveSource::Record);
    s.push(wander, GameTime::from_instant(at), &ModernPolicy, &mut Vec::new());
    s
}

/// (kind, source, until) top first.
fn shape(s: &DirectiveStack) -> Vec<(&'static str, DirectiveSource, Option<Limit>)> {
    s.iter().map(|d| (d.spec.kind.name(), d.spec.source, d.spec.limit)).collect()
}

#[expect(clippy::unnecessary_wraps, reason = "compared against `DirectiveSpec::limit`")]
fn until(i: GameInstant) -> Option<Limit> {
    Some(Limit::Until(GameTime::from_instant(i)))
}

#[test]
fn reconcile_pushes_the_pair_once_and_it_expires() {
    let cal = view(&Calendar::default());
    let sched = two_shifts(&cal);
    let mut s = record_stack(t(0, 7, 0));
    let mut ev = Vec::new();
    let go = |s: &mut DirectiveStack, at: GameInstant, ev: &mut Vec<DirectiveDone>| reconcile(s, Some(&sched), &cal, at, &ModernPolicy, ev);

    assert_eq!(go(&mut s, t(0, 7, 0), &mut ev), Reconciled::default(), "no window before 08:00");
    assert_eq!(go(&mut s, t(0, 8, 0), &mut ev), Reconciled { cancelled: 0, pushed: true });
    let noon = until(t(0, 12, 0));
    assert_eq!(
        shape(&s),
        vec![
            ("go_to", DirectiveSource::Schedule, noon),
            ("stay_near", DirectiveSource::Schedule, noon),
            ("stay_near", DirectiveSource::Record, None)
        ]
    );
    let top = s.top().unwrap();
    assert_eq!(top.spec.kind, DirectiveKind::GoTo(shop()));
    assert_eq!(top.spec.origin, Some(RecordId::new("test.sched")));
    assert_eq!(s.iter().nth(1).unwrap().spec.kind, DirectiveKind::StayNear { home: shop(), radius: 4.0 });
    assert_eq!(go(&mut s, t(0, 8, 0), &mut ev), Reconciled::default(), "idempotent");
    assert_eq!(go(&mut s, t(0, 9, 30), &mut ev), Reconciled::default(), "inside the window");
    assert!(ev.is_empty());

    // The 12:00 edge: the morning pair ends Expired (not Cancelled), the afternoon pair comes.
    let morning: Vec<DirectiveId> = s.iter().take(2).map(|d| d.id).collect();
    assert_eq!(go(&mut s, t(0, 12, 0), &mut ev), Reconciled { cancelled: 0, pushed: true });
    let noon_t = GameTime::from_instant(t(0, 12, 0));
    assert_eq!(
        ev,
        morning.iter().map(|&id| DirectiveDone { actor: NPC, id, end: DirectiveEnd::Expired, at: noon_t }).collect::<Vec<_>>()
    );
    let eight = until(t(0, 20, 0));
    assert_eq!(shape(&s)[..2], [("go_to", DirectiveSource::Schedule, eight), ("stay_near", DirectiveSource::Schedule, eight)]);

    // Its own limit ends the afternoon pair; the record wander is left.
    ev.clear();
    s.advance(GameTime::from_instant(t(0, 20, 0)), &ModernPolicy, &mut ev);
    assert_eq!(ev.len(), 2);
    assert!(ev.iter().all(|e| e.end == DirectiveEnd::Expired));
    assert_eq!(shape(&s), vec![("stay_near", DirectiveSource::Record, None)]);
    assert_eq!(go(&mut s, t(0, 20, 0), &mut ev), Reconciled::default(), "a gap: records serve");
}

#[test]
fn a_quest_serves_first_and_the_routine_resumes() {
    let cal = view(&Calendar::default());
    let sched = two_shifts(&cal);
    let mut s = record_stack(t(0, 7, 0));
    let mut ev = Vec::new();
    let quest = s.push(
        DirectiveSpec::new(DirectiveKind::GoTo(home()), DirectiveSource::Quest),
        GameTime::from_instant(t(0, 7, 30)),
        &ModernPolicy,
        &mut ev,
    );
    reconcile(&mut s, Some(&sched), &cal, t(0, 8, 0), &ModernPolicy, &mut ev);
    assert_eq!(s.serving().map(|d| d.id), Some(quest), "the quest outranks the schedule");
    assert!(s.finish(quest, GameTime::from_instant(t(0, 9, 0)), &ModernPolicy, &mut ev));
    let served = s.serving().unwrap();
    assert_eq!((served.spec.kind.name(), served.spec.source), ("go_to", DirectiveSource::Schedule));
}

#[test]
fn reconcile_cancels_other_schedules_and_none_cancels_all() {
    let cal = view(&Calendar::default());
    let sched = two_shifts(&cal);
    let mut s = record_stack(t(0, 7, 0));
    let mut ev = Vec::new();
    let foreign = s.push(
        DirectiveSpec::new(DirectiveKind::GoTo(home()), DirectiveSource::Schedule)
            .limit(Limit::Until(GameTime::from_instant(t(0, 12, 0))))
            .origin("other.sched"),
        GameTime::from_instant(t(0, 8, 30)),
        &ModernPolicy,
        &mut ev,
    );
    assert_eq!(reconcile(&mut s, Some(&sched), &cal, t(0, 9, 0), &ModernPolicy, &mut ev), Reconciled { cancelled: 1, pushed: true });
    assert_eq!(ev, vec![DirectiveDone { actor: NPC, id: foreign, end: DirectiveEnd::Cancelled, at: GameTime::from_instant(t(0, 9, 0)) }]);
    assert_eq!(s.len(), 3);

    // Rules swapped to none: every Schedule directive goes, the record wander stays.
    ev.clear();
    let none = NoSchedules.schedule_of(NPC);
    assert!(none.is_none());
    assert_eq!(reconcile(&mut s, none, &cal, t(0, 9, 30), &ModernPolicy, &mut ev), Reconciled { cancelled: 2, pushed: false });
    assert!(ev.iter().all(|e| e.end == DirectiveEnd::Cancelled));
    assert_eq!(shape(&s), vec![("stay_near", DirectiveSource::Record, None)]);
}

// --- AI11c: tier-0 hooks, fast-forward = minute steps -----------------------------------------

/// 30 game seconds per simulated second at 2 m/s: 4 m per game minute.
const TS: f64 = 30.0;

fn ext(x: f64) -> Location {
    Location::new(WorldspaceId::new("test.ext"), WorldPos::from_f64(DVec3::new(x, 0.0, 0.0)))
}

fn inside(x: f64) -> Location {
    Location::new(WorldspaceId::new("test.shop"), WorldPos::from_f64(DVec3::new(x, 0.0, 0.0)))
}

/// Straight routes within a worldspace; between the two, through the door: `test.ext` x 60 to
/// `test.shop` x 0.
struct DoorEnv;

impl DoorEnv {
    fn door(ws: &WorldspaceId) -> DVec3 {
        if *ws == WorldspaceId::new("test.ext") { DVec3::new(60.0, 0.0, 0.0) } else { DVec3::ZERO }
    }

    /// (first leg start, first leg end, second leg start); one leg when the worldspace is the same.
    fn legs(route: &RouteRef) -> (DVec3, DVec3, DVec3) {
        let (a, b) = (route.from.pos.to_f64(), route.to.pos.to_f64());
        if route.from.worldspace == route.to.worldspace {
            (a, b, b)
        } else {
            (a, Self::door(&route.from.worldspace), Self::door(&route.to.worldspace))
        }
    }
}

impl LogicalEnv for DoorEnv {
    #[expect(clippy::cast_possible_truncation, reason = "test routes are short")]
    fn route(&self, _actor: ActorKey, from: &Location, to: &Location) -> Option<RouteRef> {
        let mut r = RouteRef { from: from.clone(), to: to.clone(), length_m: 0.0, speed_mps: 2.0 };
        let (a, door_out, door_in) = Self::legs(&r);
        r.length_m = ((door_out - a).length() + (to.pos.to_f64() - door_in).length()) as f32;
        Some(r)
    }

    fn point_on(&self, _actor: ActorKey, route: &RouteRef, progress_m: f32) -> Location {
        let (a, door_out, door_in) = Self::legs(route);
        let along = f64::from(progress_m);
        let first = (door_out - a).length();
        if along < first {
            let p = a + (door_out - a).normalize_or_zero() * along;
            return Location::new(route.from.worldspace.clone(), WorldPos::from_f64(p));
        }
        let b = route.to.pos.to_f64();
        let p = door_in + (b - door_in).normalize_or_zero() * (along - first).min((b - door_in).length());
        Location::new(route.to.worldspace.clone(), WorldPos::from_f64(p))
    }

    fn placement(&self, _id: sf_world::PlacementId) -> Option<Location> {
        None
    }

    fn actor_position(&self, _actor: ActorKey, _at: GameInstant) -> Option<Location> {
        None
    }
}

/// One actor, one schedule: the shop 08:00-09:30.
struct OneShop(ResolvedSchedule);

impl ScheduleRules for OneShop {
    fn schedule_of(&self, actor: ActorKey) -> Option<&ResolvedSchedule> {
        (actor == NPC).then_some(&self.0)
    }
}

/// At home (outside, x 0) from 07:30 with a record wander; the shop window 08:00-09:30 at
/// `test.shop` x 20 (60 m to the door, 20 m inside: 20 game minutes each way).
fn shop_day(cal: &CalendarView) -> (OneShop, DirectiveStack, LogicalState) {
    let def = ScheduleDef { windows: vec![window(None, (8, 0), (9, 30))] };
    let sched = resolve(RecordId::new("test.sched"), &def, cal, |_| Some(inside(20.0))).unwrap().unwrap();
    let mut stack = DirectiveStack::new(NPC, GameTime::from_instant(t(0, 7, 30)));
    let wander = DirectiveSpec::new(DirectiveKind::StayNear { home: ext(0.0), radius: 5.0 }, DirectiveSource::Record);
    stack.push(wander, GameTime::from_instant(t(0, 7, 30)), &ModernPolicy, &mut Vec::new());
    (OneShop(sched), stack, LogicalState::new(ext(0.0), t(0, 7, 30)))
}

#[test]
fn fast_forward_equals_minute_steps_across_two_edges_and_a_door() {
    let cal = view(&Calendar::default());
    let tr = LogicalTransitions::new();
    let (rules, mut ff_stack, mut ff_state) = shop_day(&cal);
    let env = ScheduledEnv { inner: &DoorEnv, rules: &rules, cal: &cal };
    let ctx = LogicalCtx { env: &env, transitions: &tr, policy: &ModernPolicy, time_scale: TS };
    assert_eq!(env.next_window_edge(NPC, t(0, 7, 30)), Some(t(0, 8, 0)));
    assert_eq!(env.next_window_edge(ActorKey(0x77), t(0, 7, 30)), None, "unscheduled");

    // A 3 h wait.
    let mut ff = Vec::new();
    let reached = fast_forward(&mut ff_state, &mut ff_stack, 3.0, &ctx, &ModernFastForward, &mut ff);
    assert_eq!(reached, t(0, 10, 30));

    // The same 3 h played a minute at a time.
    let (_, mut stack, mut state) = shop_day(&cal);
    let mut steps = Vec::new();
    for minute in 1..=180 {
        state.step(&mut stack, t(0, 7, 30).plus(minute * MIN), &ctx, &mut steps);
    }

    // The pair is pushed at 08:00 (ids 1 StayNear, 2 GoTo), the GoTo arrives through the door at
    // 08:20, the pair expires at 09:30 and the wander walks home through the door by 09:50.
    let done = |id, end, at| DirectiveDone { actor: NPC, id: DirectiveId(id), end, at: GameTime::from_instant(at) };
    let expected = vec![done(2, DirectiveEnd::Completed, t(0, 8, 20)), done(1, DirectiveEnd::Expired, t(0, 9, 30))];
    assert_eq!(ff, expected);
    assert_eq!(steps, expected);
    assert_eq!(ff_stack, stack);
    assert_eq!(shape(&stack), vec![("stay_near", DirectiveSource::Record, None)]);
    assert_eq!(ff_state, state);
    assert_eq!(state.pos, ext(0.0));
    assert_eq!(state.activity, Some(ActivityRef::Wait));
    assert_eq!(state.until, Some(t(1, 8, 0)), "tomorrow's 08:00 edge is the next event");
}

#[test]
fn the_shop_leg_is_inside_at_nine() {
    let cal = view(&Calendar::default());
    let tr = LogicalTransitions::new();
    let (rules, mut stack, mut state) = shop_day(&cal);
    let env = ScheduledEnv { inner: &DoorEnv, rules: &rules, cal: &cal };
    let ctx = LogicalCtx { env: &env, transitions: &tr, policy: &ModernPolicy, time_scale: TS };
    let mut ev = Vec::new();
    state.step(&mut stack, t(0, 8, 10), &ctx, &mut ev);
    assert_eq!(state.pos.worldspace, WorldspaceId::new("test.ext"), "08:10: 40 m along, outside");
    state.step(&mut stack, t(0, 9, 0), &ctx, &mut ev);
    assert_eq!(state.pos, inside(20.0), "09:00: at work");
    assert_eq!(stack.serving().map(|d| d.spec.source), Some(DirectiveSource::Schedule));
}

/// `AI14b`: a `Use` act's window pushes `GoTo` + `UseNear`, validated at load.
#[test]
fn a_use_window_pushes_use_near_and_its_tags_are_checked() {
    let cal = view(&Calendar::default());
    let act = WindowAct::Use { radius_m: 6.0, tags: vec!["sit".to_owned(), "seat.chair".to_owned()] };
    let sched = resolved(&cal, vec![WindowDef { act: act.clone(), ..window(None, (18, 0), (22, 0)) }]);
    let mut s = record_stack(t(0, 17, 0));
    let mut ev = Vec::new();
    assert_eq!(reconcile(&mut s, Some(&sched), &cal, t(0, 18, 0), &ModernPolicy, &mut ev), Reconciled { cancelled: 0, pushed: true });
    let ten = until(t(0, 22, 0));
    assert_eq!(
        shape(&s),
        vec![
            ("go_to", DirectiveSource::Schedule, ten),
            ("use_near", DirectiveSource::Schedule, ten),
            ("stay_near", DirectiveSource::Record, None)
        ]
    );
    let want = SlotWant { all: vec!["sit".to_owned(), "seat.chair".to_owned()] };
    let kind = &s.iter().nth(1).unwrap().spec.kind;
    assert_eq!(kind, &DirectiveKind::UseNear { place: shop(), radius: 6.0, want });
    assert_eq!(kind.stay_near(), Some((&shop(), 6.0)), "its fallback stay");
    assert_eq!(act.directive(home(), None), DirectiveKind::UseNear { place: home(), radius: 6.0, want: SlotWant { all: vec!["sit".to_owned(), "seat.chair".to_owned()] } });

    let w = |act: serde_json::Value| json!({ "from": "18:00", "to": "22:00", "place": { "Anchor": "tavern" }, "act": act });
    let load = |v: serde_json::Value| serde_json::from_value::<WindowDef>(v).map(|d| d.act).map_err(|e| e.to_string());
    assert_eq!(load(w(json!({ "Use": { "radius_m": 6.0, "tags": ["sit"] } }))), Ok(WindowAct::Use { radius_m: 6.0, tags: vec!["sit".to_owned()] }));
    let no_tags = "a `Use` window names no slot tag (or an empty one)".to_owned();
    assert_eq!(load(w(json!({ "Use": { "radius_m": 6.0, "tags": [] } }))), Err(no_tags.clone()));
    assert_eq!(load(w(json!({ "Use": { "radius_m": 6.0, "tags": ["sit", ""] } }))), Err(no_tags));
    assert!(load(w(json!({ "Use": { "radius_m": "far", "tags": ["sit"] } }))).is_err());
    assert_eq!(
        load(w(json!({ "Use": { "radius_m": -2.0, "tags": ["sit"] } }))),
        Err("stay radius -2 m is not a distance".to_owned())
    );
}

// --- AIX-1: stagger ------------------------------------------------------------------------

#[test]
fn stagger_offsets_are_seeded_by_the_actor_and_bounded() {
    let keys = [ActorKey(1), ActorKey(0xdead_beef), ActorKey(u128::MAX)];
    let got: Vec<i32> = keys.iter().map(|k| stagger_minutes(*k, 20)).collect();
    assert_eq!(got, [14, -14, -15], "exact offsets of three seeded actors");
    assert!(keys.iter().all(|k| stagger_minutes(*k, 0) == 0), "no stagger at 0");
    for k in 0..2000u128 {
        let m = stagger_minutes(ActorKey(k * 7919), 20);
        assert!((-20..=20).contains(&m), "{m}");
    }
    let spread: std::collections::BTreeSet<i32> = (0..2000u128).map(|k| stagger_minutes(ActorKey(k * 7919), 20)).collect();
    assert_eq!(spread.len(), 41, "every minute of -20..=20 is used");
}

#[test]
fn a_shift_moves_every_edge_and_wraps_round_the_day() {
    let cal = view(&Calendar::default());
    // Shop hours and the night at home, tiling the day.
    let s = resolved(&cal, vec![window(None, (8, 0), (20, 0)), window(None, (20, 0), (8, 0))]);
    let late = s.shifted(15, &cal);
    assert_eq!((late.windows[0].from, late.windows[0].to), (DayMinute::hm(8, 15), DayMinute::hm(20, 15)));
    assert_eq!((late.windows[1].from, late.windows[1].to), (DayMinute::hm(20, 15), DayMinute::hm(8, 15)));
    assert_eq!(late.active_window(&cal, t(1, 8, 10)).map(|w| w.index), Some(1), "still at home at 08:10 (day 1: day 0 has no night before)");
    assert_eq!(late.next_edge(&cal, t(0, 8, 0)), Some(t(0, 8, 15)));
    assert_eq!(s.shifted(0, &cal), s);
    assert_eq!(s.shifted(-15, &cal).windows[0].from, DayMinute::hm(7, 45));

    // An end landing on midnight is the day's end; a start pushed past midnight is the next weekday's.
    let evening = resolved(&cal, vec![window(Some(&["Monday"]), (20, 0), (23, 40))]);
    let moved = evening.shifted(20, &cal);
    assert_eq!((moved.windows[0].from, moved.windows[0].to), (DayMinute::hm(20, 20), DayMinute::hm(24, 0)));
    assert_eq!(moved.windows[0].days, Some(vec![0]));
    let night = resolved(&cal, vec![window(Some(&["Monday"]), (23, 50), (2, 0))]);
    let next = night.shifted(20, &cal);
    assert_eq!((next.windows[0].from, next.windows[0].to), (DayMinute::hm(0, 10), DayMinute::hm(2, 20)));
    assert_eq!(next.windows[0].days, Some(vec![1]), "Tuesday");
    assert_eq!(next.active_window(&cal, t(1, 0, 30)).map(|w| w.index), Some(0), "Tuesday 00:30");
    let back = resolved(&cal, vec![window(Some(&["Tuesday"]), (0, 10), (2, 0))]).shifted(-20, &cal);
    assert_eq!((back.windows[0].from, back.windows[0].days.clone()), (DayMinute::hm(23, 50), Some(vec![0])), "Monday 23:50");

    // A whole day has no edge to move.
    let all_day = resolved(&cal, vec![window(None, (0, 0), (24, 0))]);
    assert_eq!(all_day.shifted(20, &cal), all_day);
}

// --- LF-3: occasions and `Do` ----------------------------------------------------------------

#[test]
fn a_do_window_names_its_occasion_and_old_files_load_unchanged() {
    let file = |windows: &str| {
        let mut db = RecordDb::new();
        register_schedule_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        let text = format!("[define(kind: \"sf.ai.schedule\", id: \"d\", value: (windows: [{windows}]))]");
        let outcome = sf_records::apply_record_file(&mut db, src, &text, sf_records::RecordFormat::Ron).unwrap();
        match outcome.errors.first() {
            Some(e) => Err(e.to_string()),
            None => Ok(db.get::<ScheduleDef>(&RecordId::new("d")).unwrap().windows.clone()),
        }
    };
    let w = file(r#"
        (from: "06:00", to: "12:00", place: Anchor("loft"), occasion: "toil", act: Do(radius_m: 12.0)),
        (from: "12:00", to: "13:00", place: Anchor("loft"), occasion: "feast", act: Do(radius_m: 6.0, what: "gulp")),
        (from: "13:00", to: "14:00", place: Anchor("loft"), act: Stay(radius_m: 4.0)),
        (from: "14:00", to: "15:00", place: Anchor("loft"), occasion: "doze", act: Use(radius_m: 3.0, tags: ["perch"])),
    "#)
    .unwrap();
    assert_eq!(w[0].act, WindowAct::Do { radius_m: 12.0, what: None });
    assert_eq!(w[1].act, WindowAct::Do { radius_m: 6.0, what: Some("gulp".to_owned()) });
    let occasions: Vec<Option<&str>> = w.iter().map(|w| w.occasion.as_deref()).collect();
    assert_eq!(occasions, [Some("toil"), Some("feast"), None, Some("doze")]);
    assert_eq!(w[2], window_at((13, 0), (14, 0), "loft"), "a file from before occasions");
    let e = file(r#"(from: "06:00", to: "12:00", place: Anchor("loft"), act: Do(radius_m: 12.0))"#).unwrap_err();
    assert!(e.contains("a `Do` window names no occasion"), "{e}");
    // It survives resolving and the stagger.
    let cal = view(&Calendar::default());
    let s = resolved(&cal, w);
    assert_eq!(s.shifted(7, &cal).windows[0].occasion.as_deref(), Some("toil"));
}

fn window_at(from: (u32, u32), to: (u32, u32), anchor: &str) -> WindowDef {
    WindowDef { place: PlaceRef::Anchor(anchor.to_owned()), ..window(None, from, to) }
}
