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
