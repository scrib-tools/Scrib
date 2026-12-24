//! Headless tests for free time in the shell (slice `AI27c`, ai-freetime.md 1-2): a storm edge
//! pushes the shelter pair for an awake actor (the edge system) and a tier-0 one (the edge system,
//! state woken), each leaves at its own minute once the storm clears (tier 1-2: the edge system;
//! tier 0: its step's leave edge); tier 0 casts no rays; dusk gives the awake and the tier-0
//! lamplighter the same round; the first reading after the rules appear is no dusk.
//!
//! Fakes: a test clock and weather ([`Now`]), body positions ([`Bodies`]), and the game's two
//! systems: Step ([`AiTierZero::step_ambient`]) then Edges ([`AiAmbientTick::apply`]), both with
//! `ModernPolicy`.

use std::collections::BTreeMap;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use glam::DVec3;
use sf_ai::{
    ActorKey, AmbientInput, AmbientRules, DirectiveDone, DirectiveEnd, DirectiveId, DirectiveKind, DirectiveSource, DirectiveSpec,
    DirectiveStack, GameTime, LampEnv, LogicalCtx, LogicalEnv, LogicalState, LogicalTransitions, ModernPolicy, NightEdges, RouteRef,
    ShelterEnv, leave_at,
};
use sf_calendar::{Calendar, CalendarView};
use sf_coords::WorldPos;
use sf_ids::GameInstant;
use sf_world::{Location, PlacementId, WorldspaceId};

use crate::ambient::apply_ambient_edges_noting;
use crate::{
    AiAmbient, AiAmbientEdges, AiAmbientSettings, AiAmbientStats, AiAmbientSystems, AiAmbientTick, AiDirectives, AiLogical,
    AiLogicalStats, AiPromoteQueue, AiPromoteSettings, AiTierZero, AmbientSeams,
};

const AWAKE: ActorKey = ActorKey(0x5C);
const SLEEPER: ActorKey = ActorKey(0x77);
const MIN: u64 = 60_000;
const TS: f64 = 30.0;

fn t(h: u64, m: u64) -> GameInstant {
    GameInstant((h * 60 + m) * MIN)
}

fn ext(x: f64) -> Location {
    Location::new(WorldspaceId::new("test.ext"), WorldPos::from_f64(DVec3::new(x, 0.0, 0.0)))
}

fn tavern() -> Location {
    Location::new(WorldspaceId::new("test.tavern"), WorldPos::ORIGIN)
}

fn cal() -> CalendarView {
    CalendarView::new(&Calendar::default()).unwrap()
}

/// Both actors shelter; both walk lamps 1-3 when `lamps`.
struct Rules {
    lamps: Vec<PlacementId>,
}

impl AmbientRules for Rules {
    fn night(&self) -> NightEdges {
        NightEdges { dusk_h: 19.0, dawn_h: 6.0 }
    }

    fn shelters(&self, _actor: ActorKey) -> bool {
        true
    }

    fn lamp_round(&self, _actor: ActorKey) -> &[PlacementId] {
        &self.lamps
    }
}

/// Outdoors is `test.ext`; cover is the tavern (`public`), else a covered spot at x 3.
#[derive(Resource, Clone, Copy)]
struct Cover {
    public: bool,
}

impl ShelterEnv for Cover {
    fn outdoors(&self, _: ActorKey, at: &Location) -> bool {
        at.worldspace == WorldspaceId::new("test.ext")
    }

    fn public_interior(&self, _: ActorKey, _: &Location) -> Option<Location> {
        self.public.then(tavern)
    }

    fn covered_spot(&self, _: ActorKey, _: &Location) -> Option<Location> {
        Some(ext(3.0))
    }
}

/// Lamps at x 5, -6, 11, all out.
struct Lamps;

impl LampEnv for Lamps {
    fn lamp_at(&self, id: PlacementId) -> Option<Location> {
        match id.0 {
            1 => Some(ext(5.0)),
            2 => Some(ext(-6.0)),
            3 => Some(ext(11.0)),
            _ => None,
        }
    }

    fn lamp_out(&self, _: PlacementId) -> bool {
        true
    }
}

/// Straight routes in a worldspace, none between two; lamps placed as [`Lamps`].
struct Env;

impl LogicalEnv for Env {
    #[expect(clippy::cast_possible_truncation, reason = "test routes are short")]
    fn route(&self, _: ActorKey, from: &Location, to: &Location) -> Option<RouteRef> {
        (from.worldspace == to.worldspace).then(|| RouteRef {
            from: from.clone(),
            to: to.clone(),
            length_m: from.pos.delta(to.pos).length() as f32,
            speed_mps: 2.0,
        })
    }

    fn point_on(&self, _actor: ActorKey, route: &RouteRef, progress_m: f32) -> Location {
        let (a, b) = (route.from.pos.to_f64(), route.to.pos.to_f64());
        let f = if route.length_m > 0.0 { f64::from((progress_m / route.length_m).clamp(0.0, 1.0)) } else { 1.0 };
        Location::new(route.from.worldspace.clone(), WorldPos::from_f64(a.lerp(b, f)))
    }

    fn placement(&self, id: PlacementId) -> Option<Location> {
        Lamps.lamp_at(id)
    }

    fn actor_position(&self, _: ActorKey, _: GameInstant) -> Option<Location> {
        None
    }
}

/// The tick's instant and weather (storm strength, hour from the instant).
#[derive(Resource)]
struct Now {
    at: GameInstant,
    storm: f32,
}

#[derive(Resource, Default)]
struct Bodies(BTreeMap<ActorKey, Location>);

#[derive(Resource, Default)]
struct Log(Vec<DirectiveDone>);

#[derive(Resource)]
struct Transitions(LogicalTransitions);

/// The host's reading.
fn read(mut ambient: Option<ResMut<AiAmbient>>, settings: Res<AiAmbientSettings>, now: Res<Now>) {
    if let Some(a) = ambient.as_deref_mut() {
        #[expect(clippy::cast_precision_loss, reason = "minutes of a day")]
        let hour = (now.at.0 % (24 * 60 * MIN)) as f32 / (60 * MIN) as f32;
        a.read(AmbientInput { storm: now.storm, rain: 0.0, hour }, &settings.keys, now.at);
    }
}

/// The game's Step.
fn step(now: Res<Now>, cover: Res<Cover>, tr: Res<Transitions>, mut t0: AiTierZero, mut log: ResMut<Log>) {
    let ctx = LogicalCtx { env: &Env, transitions: &tr.0, policy: &ModernPolicy, time_scale: TS };
    let seams = AmbientSeams { shelter: &*cover, lamps: &Lamps };
    t0.step_ambient(now.at, &ctx, seams, &mut log.0);
}

/// The game's edge system.
fn edges(mut tick: AiAmbientTick, now: Res<Now>, cover: Res<Cover>, bodies: Res<Bodies>, mut log: ResMut<Log>) {
    let seams = AmbientSeams { shelter: &*cover, lamps: &Lamps };
    let pos_of = |k: ActorKey| bodies.0.get(&k).cloned();
    tick.apply(now.at, seams, &pos_of, &ModernPolicy, &mut log.0);
}

fn record_stack(actor: ActorKey, at: GameInstant) -> DirectiveStack {
    let m = GameTime::from_instant(at);
    let mut s = DirectiveStack::new(actor, m);
    let wander = DirectiveSpec::new(DirectiveKind::StayNear { home: ext(0.0), radius: 5.0 }, DirectiveSource::Record);
    s.push(wander, m, &ModernPolicy, &mut Vec::new());
    s
}

/// `AWAKE` with a body at x 0, `SLEEPER` stored at tier 0 at x 0, both with a record wander;
/// the rules inserted with `lamps`.
fn app(start: GameInstant, public: bool, lamps: Vec<PlacementId>) -> App {
    let mut app = App::new();
    app.init_resource::<AiDirectives>()
        .init_resource::<AiLogical>()
        .init_resource::<AiLogicalStats>()
        .init_resource::<AiPromoteQueue>()
        .init_resource::<AiPromoteSettings>()
        .init_resource::<AiAmbientEdges>()
        .init_resource::<AiAmbientSettings>()
        .init_resource::<AiAmbientStats>()
        .init_resource::<Bodies>()
        .init_resource::<Log>()
        .insert_resource(Transitions(LogicalTransitions::new()))
        .insert_resource(Cover { public })
        .insert_resource(Now { at: start, storm: 0.0 })
        .insert_resource(AiAmbient::new(Rules { lamps }, cal()))
        .add_systems(FixedUpdate, (read, step, edges.in_set(AiAmbientSystems::Edges)).chain());
    let w = app.world_mut();
    w.resource_mut::<AiDirectives>().insert(record_stack(AWAKE, start));
    w.resource_mut::<AiDirectives>().insert(record_stack(SLEEPER, start));
    w.resource_mut::<Bodies>().0.insert(AWAKE, ext(0.0));
    w.resource_mut::<AiLogical>().insert(SLEEPER, LogicalState::new(ext(0.0), start));
    app
}

fn tick(app: &mut App, at: GameInstant, storm: f32) {
    *app.world_mut().resource_mut::<Now>() = Now { at, storm };
    app.world_mut().run_schedule(FixedUpdate);
}

/// (kind, source, lamp) top first.
fn shape(app: &App, actor: ActorKey) -> Vec<(&'static str, DirectiveSource, Option<u128>)> {
    let stack = app.world().resource::<AiDirectives>().get(actor).unwrap();
    stack
        .iter()
        .map(|d| {
            let lamp = if let DirectiveKind::Use(id) = d.spec.kind { Some(id.0) } else { None };
            (d.spec.kind.name(), d.spec.source, lamp)
        })
        .collect()
}

fn targets(app: &App, actor: ActorKey) -> Vec<Location> {
    let stack = app.world().resource::<AiDirectives>().get(actor).unwrap();
    stack
        .iter()
        .filter_map(|d| match &d.spec.kind {
            DirectiveKind::GoTo(at) => Some(at.clone()),
            _ => None,
        })
        .collect()
}

const REC: (&str, DirectiveSource, Option<u128>) = ("stay_near", DirectiveSource::Record, None);
const PAIR: [(&str, DirectiveSource, Option<u128>); 3] =
    [("go_to", DirectiveSource::Ambient, None), ("stay_near", DirectiveSource::Ambient, None), REC];

#[test]
fn a_storm_pushes_for_awake_and_tier_0_and_each_leaves_at_its_minute() {
    let mut app = app(t(12, 0), true, Vec::new());
    tick(&mut app, t(12, 0), 0.0);
    assert_eq!(shape(&app, AWAKE), vec![REC], "fair weather: the first pick pushes nothing");
    assert_eq!(*app.world().resource::<AiAmbientStats>(), AiAmbientStats::default());

    tick(&mut app, t(13, 0), 0.8);
    assert_eq!(shape(&app, AWAKE), PAIR.to_vec());
    assert_eq!(shape(&app, SLEEPER), PAIR.to_vec());
    assert_eq!(targets(&app, AWAKE), vec![tavern()]);
    assert_eq!(targets(&app, SLEEPER), vec![tavern()], "tier 0 takes the public interior");
    assert_eq!(*app.world().resource::<AiAmbientStats>(), AiAmbientStats { picked: 2, left: 0, woken: 1 });
    tick(&mut app, t(13, 1), 0.4);
    assert_eq!(app.world().resource::<AiAmbientStats>().picked, 2, "no edge, no pick (0.4 holds the storm)");
    assert_eq!(shape(&app, AWAKE).len(), 3);

    // Clears at 15:00; a tick a minute until 15:12.
    let settings = *app.world().resource::<AiAmbientSettings>();
    let leave = |k| leave_at(k, t(15, 0), &settings.free);
    assert_ne!(leave(AWAKE), leave(SLEEPER), "the fixture's two keys leave at different minutes");
    for m in 0..=12 {
        tick(&mut app, t(15, m), 0.2);
        for k in [AWAKE, SLEEPER] {
            let want = if t(15, m) < leave(k) { PAIR.to_vec() } else { vec![REC] };
            assert_eq!(shape(&app, k), want, "{k:?} at 15:{m:02}");
        }
    }
    let at = |k| GameTime::from_instant(leave(k));
    let done = |k, id| DirectiveDone { actor: k, id: DirectiveId(id), end: DirectiveEnd::Completed, at: at(k) };
    let mut ends: Vec<DirectiveDone> = app.world().resource::<Log>().0.clone();
    ends.sort_by_key(|d| (d.actor, d.id.0));
    let mut want = vec![done(AWAKE, 1), done(AWAKE, 2), done(SLEEPER, 1), done(SLEEPER, 2)];
    want.sort_by_key(|d| (d.actor, d.id.0));
    assert_eq!(ends, want, "each pair Completed at its own leave minute");
    assert_eq!(app.world().resource::<AiAmbientStats>().left, 1, "the awake actor's leave (tier 0's is its step's)");
}

#[test]
fn tier_0_casts_no_rays() {
    // No public interior: the awake actor takes the covered spot, the tier-0 one stays put.
    let mut app = app(t(12, 0), false, Vec::new());
    tick(&mut app, t(12, 0), 0.0);
    tick(&mut app, t(13, 0), 0.8);
    assert_eq!(targets(&app, AWAKE), vec![ext(3.0)]);
    assert_eq!(shape(&app, SLEEPER), vec![REC]);
    assert_eq!(app.world().resource::<AiAmbientStats>().woken, 0);
}

#[test]
fn dusk_gives_both_tiers_the_same_round_and_a_load_at_night_none() {
    let lamps = vec![PlacementId(1), PlacementId(2), PlacementId(3)];
    let mut app = app(t(18, 0), true, lamps.clone());
    tick(&mut app, t(18, 0), 0.0);
    tick(&mut app, t(18, 59), 0.0);
    assert_eq!(shape(&app, AWAKE), vec![REC]);
    tick(&mut app, t(19, 0), 0.0);
    let round = vec![
        ("use", DirectiveSource::Ambient, Some(1)),
        ("use", DirectiveSource::Ambient, Some(3)),
        ("use", DirectiveSource::Ambient, Some(2)),
        REC,
    ];
    assert_eq!(shape(&app, AWAKE), round, "the edge system at the hour reading");
    assert_eq!(shape(&app, SLEEPER), round, "tier 0's own dusk edge");
    let stats = *app.world().resource::<AiAmbientStats>();
    assert_eq!((stats.picked, stats.woken), (1, 0), "tier 0's round is its step's, not the edge system's");

    // Rules inserted at 22:00 (a load): no round on the first reading.
    let mut app = self::app(t(22, 0), true, lamps);
    tick(&mut app, t(22, 0), 0.0);
    tick(&mut app, t(22, 1), 0.0);
    assert_eq!(shape(&app, AWAKE), vec![REC]);
    assert_eq!(shape(&app, SLEEPER), vec![REC], "tier 0's next dusk is tomorrow");
}

fn walks(app: &App) -> u64 {
    app.world().resource::<AiAmbientEdges>().walks()
}

#[test]
fn in_steady_weather_no_stack_is_walked() {
    let mut app = app(t(12, 0), true, Vec::new());
    for storm in [0.0, 0.8] {
        tick(&mut app, t(12, 0), storm);
        let first = walks(&app);
        for s in 1..=100 {
            tick(&mut app, GameInstant(t(12, 0).0 + s * 500), storm);
        }
        assert_eq!(walks(&app), first, "storm {storm}");
    }
    // It clears: walked until the last leave minute has passed, then never.
    for m in 0..=12 {
        tick(&mut app, t(15, m), 0.0);
    }
    let left = walks(&app);
    tick(&mut app, t(15, 13), 0.0);
    tick(&mut app, t(16, 0), 0.0);
    assert_eq!((walks(&app), shape(&app, AWAKE)), (left, vec![REC]));
}

#[test]
fn who_has_no_body_yet_is_asked_alone_until_it_has_one() {
    let mut app = app(t(12, 0), true, Vec::new());
    tick(&mut app, t(12, 0), 0.8);
    let body = app.world_mut().resource_mut::<Bodies>().0.remove(&AWAKE).unwrap();
    // A new stack in the storm, and nobody to serve: it waits, the others rest.
    let late = ActorKey(0x99);
    app.world_mut().resource_mut::<AiDirectives>().insert(record_stack(late, t(12, 1)));
    tick(&mut app, t(12, 1), 0.8);
    let first = walks(&app);
    tick(&mut app, t(12, 2), 0.8);
    assert_eq!((walks(&app), app.world().resource::<AiAmbientEdges>().waiting()), (first, 2));
    assert_eq!(shape(&app, late), vec![REC]);
    app.world_mut().resource_mut::<Bodies>().0.extend([(late, body.clone()), (AWAKE, body)]);
    tick(&mut app, t(12, 3), 0.8);
    assert_eq!(shape(&app, late), PAIR.to_vec(), "its first pick, on the tick its body came");
    assert_eq!((walks(&app), app.world().resource::<AiAmbientEdges>().waiting()), (first, 0));
}

#[test]
fn a_shelterer_that_comes_after_everybody_left_leaves_too() {
    let mut app = app(t(12, 0), true, Vec::new());
    tick(&mut app, t(12, 0), 0.8);
    let sheltering = app.world().resource::<AiDirectives>().get(AWAKE).unwrap().clone();
    tick(&mut app, t(15, 0), 0.0);
    tick(&mut app, t(16, 0), 0.0);
    tick(&mut app, t(16, 1), 0.0);
    assert_eq!(shape(&app, AWAKE), vec![REC]);
    app.world_mut().resource_mut::<AiDirectives>().insert(sheltering);
    tick(&mut app, t(16, 2), 0.0);
    assert_eq!(shape(&app, AWAKE), vec![REC]);
}

#[test]
fn a_stack_is_noted_as_it_was_before_the_tick_first() {
    let mut app = app(t(12, 0), true, Vec::new());
    tick(&mut app, t(12, 0), 0.8);
    let mut directives = app.world().resource::<AiDirectives>().clone();
    let settings = *app.world().resource::<AiAmbientSettings>();
    let mut ambient = AiAmbient::new(Rules { lamps: Vec::new() }, cal());
    let reading = |storm| AmbientInput { storm, rain: 0.0, hour: 12.0 };
    ambient.read(reading(0.8), &settings.keys, t(12, 0));
    ambient.read(reading(0.0), &settings.keys, t(12, 1));
    let (mut edges, mut store, mut noted) = (AiAmbientEdges::default(), AiLogical::default(), Vec::new());
    let seams = AmbientSeams { shelter: &Cover { public: true }, lamps: &Lamps };
    // Both are seen for the first time an hour after the storm: a first pick and a leave in one tick, then a rest.
    for now in [t(13, 0), t(13, 1)] {
        apply_ambient_edges_noting(
            &mut edges, &mut directives, &mut store, Some(&ambient), settings.free, seams, &|_| Some(ext(0.0)), now, &ModernPolicy,
            &mut Vec::new(), &mut |s| noted.push((s.actor(), s.len())),
        );
    }
    let first = |k| noted.iter().find(|(a, _)| *a == k).map(|(_, n)| *n);
    assert_eq!((first(AWAKE), first(SLEEPER)), (Some(3), Some(3)), "with its shelter still on it");
    assert_eq!(noted.len(), 4, "a pick and a leave each, on the first tick alone");
    assert!(directives.iter().all(|s| s.len() == 1));
}

/// The hour was set back in a storm: a stack that is ahead of the clock waits for its minute and gets its first pick then.
#[test]
fn a_stack_ahead_of_the_clock_is_asked_when_its_minute_comes() {
    let mut app = app(t(12, 0), true, Vec::new());
    tick(&mut app, t(12, 0), 0.8);
    let late = ActorKey(0x99);
    app.world_mut().resource_mut::<Bodies>().0.insert(late, ext(0.0));
    app.world_mut().resource_mut::<AiDirectives>().insert(record_stack(late, t(12, 5)));
    tick(&mut app, t(12, 1), 0.8);
    let first = walks(&app);
    tick(&mut app, t(12, 4), 0.8);
    assert_eq!((shape(&app, late), app.world().resource::<AiAmbientEdges>().waiting()), (vec![REC], 1));
    tick(&mut app, t(12, 5), 0.8);
    assert_eq!((shape(&app, late), walks(&app)), (PAIR.to_vec(), first));
}
