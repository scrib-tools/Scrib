//! Headless tests for the tier 1-2 schedule edges (slice `AI11d`, ai-schedules.md "Tiers and
//! fast-forward"): one push across 08:00, a forward jump over two edges, a body demoted at the
//! edge, a tier-0 actor left alone, the clock set back, a rules swap and removal.
//!
//! Fakes: a test clock ([`Now`], set by hand), a demotion request ([`DemoteAt`]) run before the
//! edge system, and the edge system itself with `ModernPolicy`.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use glam::DVec3;
use sf_ai::schedule::resolve;
use sf_ai::{
    ActorKey, DayMinute, DirectiveDone, DirectiveEnd, DirectiveId, DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack,
    GameTime, Limit, LogicalState, ModernPolicy, NoSchedules, PlaceRef, ResolvedSchedule, ScheduleDef, ScheduleRules, WindowAct,
    WindowDef,
};
use sf_calendar::{Calendar, CalendarView};
use sf_coords::WorldPos;
use sf_ids::GameInstant;
use sf_records::RecordId;
use sf_world::{Location, WorldspaceId};

use crate::schedule::apply_schedule_edges_noting;
use crate::{AiDirectives, AiLogical, AiScheduleEdges, AiScheduleSystems, AiScheduleTick, AiSchedules, ScheduleEdgeStats};

const NPC: ActorKey = ActorKey(0x5C);
const MIN: u64 = 60_000;

fn t(h: u64, m: u64) -> GameInstant {
    GameInstant((h * 60 + m) * MIN)
}

fn at(x: f64) -> Location {
    Location::new(WorldspaceId::new("test.ws"), WorldPos::from_f64(DVec3::new(x, 0.0, 0.0)))
}

#[derive(Resource)]
struct Now(GameInstant);

/// Every tick's events and stats.
#[derive(Resource, Default)]
struct Log {
    events: Vec<DirectiveDone>,
    stats: Vec<ScheduleEdgeStats>,
}

/// Demote `.0` at `.1` (the tick whose `now` is `.1`), before the edge system.
#[derive(Resource)]
struct DemoteAt(ActorKey, GameInstant);

struct Only(ResolvedSchedule);

impl ScheduleRules for Only {
    fn schedule_of(&self, actor: ActorKey) -> Option<&ResolvedSchedule> {
        (actor == NPC).then_some(&self.0)
    }
}

fn cal() -> CalendarView {
    CalendarView::new(&Calendar::default()).unwrap()
}

/// Shop 08:00-12:00 (x 10), yard 12:00-20:00 (x 20).
fn rules(cal: &CalendarView) -> Only {
    let window = |from, to, x| WindowDef {
        days: None,
        from,
        to,
        place: PlaceRef::At(at(x)),
        occasion: None,
        act: WindowAct::Stay { radius_m: 3.0 },
    };
    let def = ScheduleDef {
        windows: vec![window(DayMinute::hm(8, 0), DayMinute::hm(12, 0), 10.0), window(DayMinute::hm(12, 0), DayMinute::hm(20, 0), 20.0)],
    };
    let place = |p: &PlaceRef| match p {
        PlaceRef::At(l) => Some(l.clone()),
        PlaceRef::Anchor(_) => None,
    };
    Only(resolve(RecordId::new("test.sched"), &def, cal, place).unwrap().unwrap())
}

fn edge_system(mut tick: AiScheduleTick, now: Res<Now>, mut log: ResMut<Log>) {
    let mut events = Vec::new();
    let stats = tick.apply(now.0, &ModernPolicy, &mut events);
    log.events.extend(events);
    log.stats.push(stats);
}

fn demote_system(mut store: ResMut<AiLogical>, now: Res<Now>, req: Option<Res<DemoteAt>>) {
    if let Some(r) = req.filter(|r| r.1 == now.0) {
        store.demote(r.0, at(0.0), now.0);
    }
}

/// `NPC` with a record wander at x 0, the clock at `start`.
fn app(start: GameInstant) -> App {
    let mut app = App::new();
    app.init_resource::<AiDirectives>()
        .init_resource::<AiLogical>()
        .init_resource::<AiScheduleEdges>()
        .init_resource::<Log>()
        .insert_resource(Now(start))
        .insert_resource(AiSchedules::new(rules(&cal()), cal()))
        .add_systems(FixedUpdate, (demote_system, edge_system.in_set(AiScheduleSystems::Edges)).chain());
    let m = GameTime::from_instant(start);
    let mut stack = DirectiveStack::new(NPC, m);
    let wander = DirectiveSpec::new(DirectiveKind::StayNear { home: at(0.0), radius: 5.0 }, DirectiveSource::Record);
    stack.push(wander, m, &ModernPolicy, &mut Vec::new());
    app.world_mut().resource_mut::<AiDirectives>().insert(stack);
    app
}

fn tick_at(app: &mut App, now: GameInstant) {
    app.world_mut().resource_mut::<Now>().0 = now;
    app.world_mut().run_schedule(FixedUpdate);
}

/// (kind, source, until) top first.
fn shape(app: &App) -> Vec<(&'static str, DirectiveSource, Option<Limit>)> {
    let stack = app.world().resource::<AiDirectives>().get(NPC).unwrap();
    stack.iter().map(|d| (d.spec.kind.name(), d.spec.source, d.spec.limit)).collect()
}

#[expect(clippy::unnecessary_wraps, reason = "compared against `DirectiveSpec::limit`")]
fn until(i: GameInstant) -> Option<Limit> {
    Some(Limit::Until(GameTime::from_instant(i)))
}

fn pair(end: GameInstant) -> [(&'static str, DirectiveSource, Option<Limit>); 2] {
    [("go_to", DirectiveSource::Schedule, until(end)), ("stay_near", DirectiveSource::Schedule, until(end))]
}

const RECORD: (&str, DirectiveSource, Option<Limit>) = ("stay_near", DirectiveSource::Record, None);

fn pushed(app: &App) -> usize {
    app.world().resource::<Log>().stats.iter().map(|s| s.pushed).sum()
}

#[test]
fn ticks_across_eight_push_the_pair_once() {
    let mut app = app(t(7, 58));
    for s in 0..=240 {
        tick_at(&mut app, GameInstant(t(7, 58).0 + s * 500));
    }
    // 07:58 to 08:00 in half-second ticks: the pair on the 08:00 tick, once.
    assert_eq!(pushed(&app), 1);
    let log = app.world().resource::<Log>();
    let first = log.stats.iter().position(|s| s.pushed == 1).unwrap();
    assert_eq!(first, 240, "the 08:00 tick");
    let noon = pair(t(12, 0));
    assert_eq!(shape(&app), vec![noon[0], noon[1], RECORD]);
    tick_at(&mut app, t(8, 30));
    assert_eq!(pushed(&app), 1, "inside the window: nothing more");
    assert_eq!(app.world().resource::<AiScheduleEdges>().next_of(NPC), Some(Some(t(12, 0))));
}

#[test]
fn a_forward_jump_walks_both_edges_in_order() {
    let mut app = app(t(7, 0));
    tick_at(&mut app, t(7, 0));
    tick_at(&mut app, t(13, 0));
    // 08:00 pushes ids 1-2; at 12:00 both end Expired (not Cancelled) and 3-4 come.
    assert_eq!(pushed(&app), 2);
    let noon = GameTime::from_instant(t(12, 0));
    let done = |id| DirectiveDone { actor: NPC, id: DirectiveId(id), end: DirectiveEnd::Expired, at: noon };
    assert_eq!(app.world().resource::<Log>().events, vec![done(2), done(1)]);
    let eight = pair(t(20, 0));
    assert_eq!(shape(&app), vec![eight[0], eight[1], RECORD]);
}

#[test]
fn a_body_demoted_at_the_edge_holds_the_pair() {
    let mut app = app(t(7, 59));
    app.insert_resource(DemoteAt(NPC, t(8, 0)));
    tick_at(&mut app, t(7, 59));
    tick_at(&mut app, t(8, 0));
    let noon = pair(t(12, 0));
    assert_eq!(shape(&app), vec![noon[0], noon[1], RECORD], "caught up at the demotion");
    let stats = *app.world().resource::<Log>().stats.last().unwrap();
    assert_eq!((stats.pushed, stats.woken), (1, 1));
    assert_eq!(app.world().resource::<AiScheduleEdges>().next_of(NPC), None, "left to tier 0");
    assert_eq!(app.world().resource::<AiLogical>().get(NPC).map(|s| s.at), Some(t(8, 0)));
}

#[test]
fn a_tier_zero_actor_is_left_to_tier_zero() {
    let mut app = app(t(7, 0));
    app.world_mut().resource_mut::<AiLogical>().insert(NPC, LogicalState::new(at(0.0), t(7, 0)));
    tick_at(&mut app, t(7, 0));
    tick_at(&mut app, t(9, 0));
    assert_eq!(pushed(&app), 0);
    assert_eq!(shape(&app), vec![RECORD]);
    // The first tick saw the rules arrive: one pass at 07:00 (no window), the state woken.
    assert_eq!(app.world().resource::<Log>().stats[0].woken, 1);
}

#[test]
fn the_clock_set_back_pushes_nothing_until_it_passes_the_old_instant() {
    let mut app = app(t(7, 0));
    tick_at(&mut app, t(7, 0));
    tick_at(&mut app, t(13, 0));
    let before = shape(&app);
    let pushes = pushed(&app);
    // Back to 07:00; 07:30 caches 08:00, skipped (before the stack's 12:00 clock); 12:00 again changes nothing.
    for now in [t(7, 0), t(7, 30), t(8, 0), t(12, 0), t(13, 0)] {
        tick_at(&mut app, now);
    }
    assert_eq!(pushed(&app), pushes);
    assert_eq!(shape(&app), before);
    assert_eq!(app.world().resource::<Log>().events.len(), 2, "only the 12:00 expiries of the first pass");
}

#[test]
fn a_rules_swap_empties_the_schedule_entries() {
    let mut app = app(t(7, 0));
    tick_at(&mut app, t(7, 0));
    tick_at(&mut app, t(9, 0));
    assert_eq!(shape(&app).len(), 3);
    app.insert_resource(AiSchedules::new(NoSchedules, cal()));
    tick_at(&mut app, t(9, 1));
    assert_eq!(shape(&app), vec![RECORD]);
    assert_eq!(app.world().resource::<Log>().stats.last().unwrap().cancelled, 2);
    assert!(app.world().resource::<Log>().events.iter().all(|e| e.end == DirectiveEnd::Cancelled));

    // Back to the shop rules at 09:30: the pair comes back at once; removed: gone again.
    app.insert_resource(AiSchedules::new(rules(&cal()), cal()));
    tick_at(&mut app, t(9, 30));
    let noon = pair(t(12, 0));
    assert_eq!(shape(&app), vec![noon[0], noon[1], RECORD]);
    app.world_mut().remove_resource::<AiSchedules>();
    tick_at(&mut app, t(9, 31));
    assert_eq!(shape(&app), vec![RECORD]);
}

fn walks(app: &App) -> u64 {
    app.world().resource::<AiScheduleEdges>().walks()
}

#[test]
fn between_two_edges_no_stack_is_walked() {
    let mut app = app(t(8, 30));
    tick_at(&mut app, t(8, 30));
    let first = walks(&app);
    for s in 1..=100 {
        tick_at(&mut app, GameInstant(t(8, 30).0 + s * 500));
    }
    assert_eq!(walks(&app), first, "a hundred ticks inside the window");
    tick_at(&mut app, t(12, 0));
    assert_eq!(walks(&app), first + 1, "its edge");
    assert_eq!(app.world().resource::<AiScheduleEdges>().next_of(NPC), Some(Some(t(20, 0))));
}

#[test]
fn who_comes_or_leaves_tier_0_after_a_rest_has_its_next_edge() {
    let mut app = app(t(7, 0));
    tick_at(&mut app, t(7, 0));
    tick_at(&mut app, t(7, 1));
    // Replaced by a fresh stack, then stored at tier 0 and taken out again: each time the cache follows on its tick.
    let stack = app.world().resource::<AiDirectives>().get(NPC).unwrap().clone();
    let before = walks(&app);
    app.world_mut().resource_mut::<AiDirectives>().insert(stack);
    tick_at(&mut app, t(7, 2));
    app.world_mut().resource_mut::<AiLogical>().insert(NPC, LogicalState::new(at(0.0), t(7, 3)));
    tick_at(&mut app, t(7, 3));
    assert_eq!(app.world().resource::<AiScheduleEdges>().next_of(NPC), None, "left to tier 0");
    app.world_mut().resource_mut::<AiLogical>().remove(NPC);
    tick_at(&mut app, t(7, 4));
    assert_eq!(walks(&app), before + 3);
    let pushes = pushed(&app);
    tick_at(&mut app, t(8, 0));
    assert_eq!(pushed(&app), pushes + 1, "the shop opens for it");
}

#[test]
fn a_stack_is_noted_as_it_was_before_its_edge() {
    let mut app = app(t(7, 0));
    let mut noted = Vec::new();
    app.world_mut().resource_scope(|w, mut directives: Mut<AiDirectives>| {
        let (mut edges, mut store) = (AiScheduleEdges::default(), AiLogical::default());
        let schedules = w.resource::<AiSchedules>();
        for now in [t(7, 0), t(7, 30), t(13, 0), t(13, 1)] {
            apply_schedule_edges_noting(
                &mut edges, &mut directives, &mut store, Some(schedules), false, now, &ModernPolicy, &mut Vec::new(),
                &mut |s| noted.push((now, s.len())),
            );
        }
    });
    // The first call sees the rules come; the jump over two edges notes it once, with the record package alone.
    assert_eq!(noted, vec![(t(7, 0), 1), (t(13, 0), 1)]);
}
