//! `AI11e`: the game's schedule edges (`schedule_edges.rs`) on the walkers' drive app: a record
//! wanderer given an 08:00-20:00 window gets the pair at 08:00 above its record wander, under
//! `MorrowindPolicy`, and the drive walks the pair's `GoTo` in that same tick; at 20:00 the pair
//! expires and the record wander serves again. A cleared cache (a load) pushes nothing twice.

use bevy_app::App;
use sf_ai::schedule::resolve;
use sf_ai::{
    ActorKey, DayMinute, DirectiveSource, DirectiveStatus, PlaceRef, ResolvedSchedule, ScheduleDef, ScheduleRules, WindowAct,
    WindowDef,
};
use sf_ai_bevy::{AiScheduleEdges, AiSchedules};
use sf_calendar::{Calendar, CalendarView};
use sf_ids::GameInstant;
use sf_records::RecordId;
use sf_sky_bevy::GameClock;
use sf_world::Location;

use crate::directive_drive::DirectiveDrive;
use super::directive_drive_tests::{TRAVEL, spawn, stack};
use super::drive_tests::{app_with, home, nav_ws};

const KEY: u128 = 1;
const MIN: u64 = 60_000;

fn t(h: u64, m: u64) -> GameInstant {
    GameInstant((h * 60 + m) * MIN)
}

struct Only(ResolvedSchedule);

impl ScheduleRules for Only {
    fn schedule_of(&self, actor: ActorKey) -> Option<&ResolvedSchedule> {
        (actor == ActorKey(KEY)).then_some(&self.0)
    }
}

/// Work 08:00-20:00, 3 m around the point 8 m from the wander's home.
fn work() -> AiSchedules {
    let cal = CalendarView::new(&Calendar::default()).unwrap();
    let window = WindowDef {
        days: None,
        from: DayMinute::hm(8, 0),
        to: DayMinute::hm(20, 0),
        place: PlaceRef::At(Location::new(nav_ws(), home().offset(TRAVEL))),
        occasion: None,
        act: WindowAct::Stay { radius_m: 3.0 },
    };
    let def = ScheduleDef { windows: vec![window] };
    let place = |p: &PlaceRef| match p {
        PlaceRef::At(l) => Some(l.clone()),
        PlaceRef::Anchor(_) => None,
    };
    let sched = resolve(RecordId::new("test.work"), &def, &cal, place).unwrap().unwrap();
    AiSchedules::new(Only(sched), cal)
}

fn set_clock(app: &mut App, now: GameInstant) {
    app.world_mut().resource_mut::<GameClock>().now = now;
}

fn sources(app: &App) -> Vec<(&'static str, DirectiveSource)> {
    stack(app, KEY).iter().map(|d| (d.spec.kind.name(), d.spec.source)).collect()
}

/// The wanderer at 07:59 with the work window's rules, a few ticks run.
fn wanderer_before_work() -> (App, bevy_ecs::entity::Entity) {
    // Scale 0: the clock moves only by hand.
    let mut app = app_with(|app| {
        app.insert_resource(GameClock::new(t(7, 59), 0.0));
    });
    let (e, _) = spawn(&mut app, KEY, vec![]);
    app.insert_resource(work());
    for _ in 0..3 {
        app.update();
    }
    (app, e)
}

#[test]
fn the_pair_lands_at_eight_above_the_record_wander_and_the_drive_walks_it_that_tick() {
    let (mut app, e) = wanderer_before_work();
    assert_eq!(sources(&app), [("stay_near", DirectiveSource::Record)], "07:59: the record wander alone");

    set_clock(&mut app, t(8, 0));
    app.update();
    assert_eq!(
        sources(&app),
        [
            ("go_to", DirectiveSource::Schedule),
            ("stay_near", DirectiveSource::Schedule),
            ("stay_near", DirectiveSource::Record)
        ],
        "08:00: the pair on top, the record wander kept below (MorrowindPolicy, AI11f)"
    );
    let go_to = stack(&app, KEY).top().unwrap().id;
    assert_eq!(stack(&app, KEY).status(go_to), DirectiveStatus::Serving);
    let drive = app.world().get::<DirectiveDrive>(e).unwrap();
    assert_eq!(drive.stats.goto_started, 1, "the drive took the GoTo in the edge's tick");

    // More ticks at 08:00: nothing pushed twice.
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(stack(&app, KEY).iter().filter(|d| d.spec.source == DirectiveSource::Schedule).count(), 2);

    // 20:00: the pair ends, the record wander serves again.
    set_clock(&mut app, t(20, 0));
    app.update();
    assert_eq!(sources(&app), [("stay_near", DirectiveSource::Record)], "20:00: the pair expired");
    assert_eq!(stack(&app, KEY).top().unwrap().spec.source, DirectiveSource::Record);
}

#[test]
fn a_cleared_cache_mid_window_pushes_nothing_again() {
    let (mut app, _) = wanderer_before_work();
    set_clock(&mut app, t(8, 0));
    app.update();
    let before: Vec<_> = stack(&app, KEY).iter().map(|d| d.id).collect();
    // A load drops the cache (`ai_load`); the clock has moved on to 10:00 meanwhile.
    app.world_mut().resource_mut::<AiScheduleEdges>().clear();
    set_clock(&mut app, t(10, 0));
    for _ in 0..3 {
        app.update();
    }
    let after: Vec<_> = stack(&app, KEY).iter().map(|d| d.id).collect();
    assert_eq!(after, before, "the same pair, no second push");
}
