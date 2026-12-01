//! ai-freetime.md `AI27a`: the weather keys' hysteresis (exact table), night edges over a day and
//! across midnight as hours and as instants, the change report, the `None` rules, and the
//! `Ambient` source's place in the modern rank.

use sf_calendar::{Calendar, CalendarView};
use sf_ids::GameInstant;
use sf_records::RecordId;

use crate::*;

const MIN: u64 = 60_000;
const DAY: u64 = 1440 * MIN;

fn t(day: u64, h: u64, m: u64) -> GameInstant {
    GameInstant(day * DAY + (h * 60 + m) * MIN)
}

/// Morrowind's torch night (19:00 to 06:00).
const TORCH: NightEdges = NightEdges { dusk_h: 19.0, dawn_h: 6.0 };

fn input(storm: f32, rain: f32, hour: f32) -> AmbientInput {
    AmbientInput { storm, rain, hour }
}

#[test]
fn weather_keys_follow_the_hysteresis_table_exactly() {
    let cfg = AmbientConfig::default();
    // A storm that builds, hovers in the band, peaks, falls back into the band and dies.
    let storm = [0.0, 0.2, 0.4, 0.49, 0.5, 0.45, 0.31, 0.3, 0.29, 0.4, 0.5, f32::NAN];
    let expect = [false, false, false, false, true, true, true, true, false, false, true, false];
    let mut keys = AmbientKeys::default();
    let got: Vec<bool> = storm
        .iter()
        .map(|&s| {
            keys = keys.update(input(s, 0.0, 12.0), &cfg, &TORCH);
            keys.storm
        })
        .collect();
    assert_eq!(got, expect, "storm {storm:?}");
    assert!(!keys.rain);

    // Rain, the same rule with its own thresholds (0.6 on, 0.4 off).
    let rain = [0.5, 0.59, 0.6, 0.41, 0.4, 0.39, 0.55, 0.7, f32::INFINITY];
    let expect = [false, false, true, true, true, false, false, true, false];
    let mut keys = AmbientKeys::default();
    let got: Vec<bool> = rain
        .iter()
        .map(|&r| {
            keys = keys.update(input(0.0, r, 12.0), &cfg, &TORCH);
            keys.rain
        })
        .collect();
    assert_eq!(got, expect, "rain {rain:?}");

    // A first reading inside the band is off (no keys before).
    assert_eq!(AmbientKeys::first(input(0.45, 0.5, 12.0), &cfg, &TORCH), AmbientKeys::default());
    assert_eq!(
        AmbientKeys::first(input(0.9, 0.0, 22.0), &cfg, &TORCH),
        AmbientKeys { storm: true, rain: false, night: true }
    );
}

#[test]
fn night_by_the_hour_over_a_day_and_inside_one() {
    let half = |h: u16| f32::from(h) * 0.5;
    let hours: Vec<f32> = (0..48).map(half).collect();
    let night: Vec<f32> = hours.iter().copied().filter(|&h| TORCH.is_night(h)).collect();
    let mut expect: Vec<f32> = (0..12).map(half).collect(); // 0:00..5:30
    expect.extend((38..48).map(half)); // 19:00..23:30
    assert_eq!(night, expect);

    // A night inside one day (a short summer night: 01:00 to 04:00).
    let short = NightEdges { dusk_h: 1.0, dawn_h: 4.0 };
    assert_eq!(hours.iter().copied().filter(|&h| short.is_night(h)).collect::<Vec<_>>(), [1.0, 1.5, 2.0, 2.5, 3.0, 3.5]);
    // Equal edges: never night, no edge.
    let none = NightEdges { dusk_h: 20.0, dawn_h: 20.0 };
    assert!(hours.iter().all(|&h| !none.is_night(h)));
    let cal = CalendarView::new(&Calendar::default()).unwrap();
    assert_eq!(none.next_edge(&cal, t(0, 12, 0)), None);
}

#[test]
fn night_edges_are_minute_instants_stepped_over_two_days() {
    let cal = CalendarView::new(&Calendar::default()).unwrap();
    let mut at = t(0, 0, 0);
    let mut edges = Vec::new();
    while let Some(e) = TORCH.next_edge(&cal, at) {
        if e > t(2, 0, 0) {
            break;
        }
        edges.push((e, TORCH.is_night_at(&cal, e)));
        at = e;
    }
    assert_eq!(edges, [(t(0, 6, 0), false), (t(0, 19, 0), true), (t(1, 6, 0), false), (t(1, 19, 0), true)]);
    // Just before each edge the other state holds; the instant rule agrees with the hour rule.
    assert!(TORCH.is_night_at(&cal, GameInstant(t(0, 6, 0).0 - 1)));
    assert!(!TORCH.is_night_at(&cal, GameInstant(t(0, 19, 0).0 - 1)));
    for h in 0u16..24 {
        assert_eq!(TORCH.is_night_at(&cal, t(3, u64::from(h), 0)), TORCH.is_night(f32::from(h)), "{h}:00");
    }
    // Fractional hours round down to the minute (19.99 h = 19:59:24 -> 19:59).
    let odd = NightEdges { dusk_h: 19.99, dawn_h: 5.5 };
    assert_eq!(odd.next_edge(&cal, t(0, 12, 0)), Some(t(0, 19, 59)));
    assert_eq!(odd.next_edge(&cal, t(0, 19, 59)), Some(t(1, 5, 30)));
}

#[test]
fn changes_report_shelter_and_night_edges_only() {
    let calm_day = AmbientKeys::default();
    let storm_day = AmbientKeys { storm: true, ..calm_day };
    let storm_and_rain = AmbientKeys { rain: true, ..storm_day };
    let rain_night = AmbientKeys { storm: false, rain: true, night: true };
    assert!(calm_day.change_from(&calm_day).is_none());
    assert_eq!(storm_day.change_from(&calm_day), AmbientChange { shelter: Some(true), night: None });
    // Rain joining a storm is no new shelter edge; the storm ending under rain neither.
    assert!(storm_and_rain.change_from(&storm_day).is_none());
    assert_eq!(rain_night.change_from(&storm_and_rain), AmbientChange { shelter: None, night: Some(true) });
    assert_eq!(calm_day.change_from(&rain_night), AmbientChange { shelter: Some(false), night: Some(false) });
}

#[test]
fn the_none_rules_shelter_nobody_and_keep_their_edges() {
    let rules = NoAmbientRules(TORCH);
    let actor = ActorKey(7);
    assert!(!rules.shelters(actor));
    assert!(rules.lamp_round(actor).is_empty());
    assert_eq!(rules.night(), TORCH);
}

#[test]
fn ambient_ranks_above_schedule_and_below_memory_scripts_and_quests() {
    use DirectiveSource as S;
    let ranks: Vec<(&str, u8)> = DirectiveSource::ALL.iter().map(|s| (s.name(), s.modern_rank())).collect();
    assert_eq!(
        ranks,
        [("record", 0), ("schedule", 1), ("memory", 4), ("script", 5), ("quest", 6), ("ambient", 2), ("reaction", 3)]
    );

    // Pushed in a scrambled order at one priority, the modern stack reads quest first, record last.
    let mut stack = DirectiveStack::new(ActorKey(1), GameTime { day: 0, minute: 0 });
    let mut ev = Vec::new();
    for source in [S::Schedule, S::Quest, S::Record, S::Reaction, S::Ambient, S::Script, S::Memory] {
        let spec = DirectiveSpec::new(DirectiveKind::Custom(RecordId::new("x")), source);
        stack.push(spec, GameTime { day: 0, minute: 1 }, &ModernPolicy, &mut ev);
    }
    let order: Vec<&str> = stack.iter().map(|d| d.spec.source.name()).collect();
    assert_eq!(order, ["quest", "script", "memory", "reaction", "ambient", "schedule", "record"]);

    // A higher priority never lifts an ambient pick over a script.
    let lifted = DirectiveSpec::new(DirectiveKind::Custom(RecordId::new("y")), DirectiveSource::Ambient).priority(255);
    stack.push(lifted, GameTime { day: 0, minute: 2 }, &ModernPolicy, &mut ev);
    let order: Vec<(&str, u8)> = stack.iter().map(|d| (d.spec.source.name(), d.spec.priority)).collect();
    assert_eq!(order[3..6], [("reaction", 0), ("ambient", 255), ("ambient", 0)]);
    // `Ord` follows the rank, not the declaration order.
    assert!(DirectiveSource::Ambient < DirectiveSource::Memory);
    assert!(DirectiveSource::Schedule < DirectiveSource::Ambient);
}
