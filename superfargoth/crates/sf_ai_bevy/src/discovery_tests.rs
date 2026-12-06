//! Headless tests for [`crate::discovery`] (`AI21`): the owner of a concern finds it at tier 2 (its ray), tier 1
//! (its room) and tier 0 (a schedule edge at its place) and does exactly the same about it (tier invariance: the
//! same notice, the same investigation pushed over its schedule); a tier-2 decision queues at most
//! `ai.discover.max_checks` concern requests; a wall hides a concern from tier 2; a burst of tier-0 edges is served
//! `ai.discover.edges_per_tick` per tick, the rest carried (BG-143); the tunables bind.

use bevy::MinimalPlugins;
use bevy_app::{App, FixedUpdate};
use glam::{DVec3, Vec3};
use sf_ai::{
    ConcernIn, ConcernObject, DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, LogicalState, LogicalTransitions,
    GameTime, ModernPolicy, NoticeAct, RaiseOutcome, Rung, Tier,
};
use sf_console_bevy::ConsolePlugin;
use sf_coords::WorldPos;
use sf_ids::{ActorKey, GameInstant};
use sf_records::RecordId;
use sf_tunables_bevy::{SetBy, SetTunable};
use sf_world::{Location, PlacementId};

use super::*;
use crate::logical::step_logical;
use crate::sight_tests::{Walls, app, observer, step};

const OWNER: ActorKey = ActorKey(41);
const ACTOR_AT: Vec3 = Vec3::ZERO;
const CONCERN_AT: Vec3 = Vec3::new(0.0, 0.0, 3.0);

/// What the test's discovery system saw.
#[derive(Resource, Default)]
struct Got {
    noticed: Vec<AiNoticed>,
    stats: Vec<DiscoverStats>,
}

fn run_discovery(mut disc: AiDiscovery, mut got: ResMut<Got>) {
    let mut events = Vec::new();
    let stats = disc.step(GameInstant::ZERO, &ModernPolicy, &mut events);
    got.stats.push(stats);
}

fn collect(mut got: ResMut<Got>, mut reader: MessageReader<AiNoticed>) {
    got.noticed.extend(reader.read().cloned());
}

fn wpos(v: Vec3) -> WorldPos {
    WorldPos::from_f64(DVec3::new(f64::from(v.x), f64::from(v.y), f64::from(v.z)))
}

fn t0() -> GameTime {
    GameTime::from_instant(GameInstant::ZERO)
}

/// The concern scene: discovery run by a test system, `OWNER`'s stack serving a schedule directive.
fn scene() -> App {
    let mut app = app(60.0);
    app.add_plugins(AiConcernPlugin::<Walls>::default());
    app.init_resource::<Got>();
    app.add_systems(FixedUpdate, (run_discovery.in_set(AiDiscoverySystems), collect.after(AiDiscoverySystems)));
    let mut stack = DirectiveStack::new(OWNER, t0());
    let mut ev = Vec::new();
    let _ = stack.push(DirectiveSpec::new(DirectiveKind::Custom(RecordId::new("work")), DirectiveSource::Schedule), t0(), &ModernPolicy, &mut ev);
    let _ = app.world_mut().resource_mut::<AiDirectives>().insert(stack);
    app
}

/// Raises an unwitnessed `trespass` owned by `OWNER` at `at` (placement `object`).
fn raise(app: &mut App, object: u128, at: Vec3) {
    raise_owned(app, object, at, OWNER);
}

/// Raises an unwitnessed `trespass` owned by `owner` at `at` (placement `object`).
fn raise_owned(app: &mut App, object: u128, at: Vec3, owner: ActorKey) {
    let kind = app.world().resource::<AiConcernFeeds>().table.kind("trespass").unwrap();
    let clock = app.world().resource::<AiPerceptClock>().clock();
    let mut board = app.world_mut().resource_mut::<AiConcernBoard>();
    let input = ConcernIn {
        kind,
        object: Some(ConcernObject::Placement(PlacementId(object))),
        room: None,
        owner: Some(owner),
        owner_group: None,
        space: board.active.clone(),
        at: wpos(at),
        culprit: None,
        known_by: Vec::new(),
        severity: 0.6,
        ttl_s: 3600.0,
        merge_by_room: false,
    };
    assert!(matches!(board.board.raise(&input, clock), RaiseOutcome::New { .. }));
}

/// Steps until something is noticed (at most `n` ticks).
fn until_noticed(app: &mut App, n: usize) -> AiNoticed {
    for _ in 0..n {
        step(app);
        if let Some(m) = app.world().resource::<Got>().noticed.first() {
            return m.clone();
        }
    }
    panic!("nothing noticed in {n} ticks");
}

/// The top of `OWNER`'s stack: (source, kind).
fn top(app: &App) -> (DirectiveSource, DirectiveKind) {
    let d = app.world().resource::<AiDirectives>().get(OWNER).unwrap().top().unwrap().spec.clone();
    (d.source, d.kind)
}

#[test]
fn the_owner_finds_the_same_concern_at_every_tier_and_does_the_same() {
    let mut outcomes = Vec::new();
    for tier in [Tier::Full, Tier::Reduced, Tier::Logical] {
        let mut app = scene();
        raise(&mut app, 1, CONCERN_AT);
        match tier {
            Tier::Full => {
                let _ = observer(&mut app, OWNER.0, ACTOR_AT);
            }
            Tier::Reduced => {
                let e = observer(&mut app, OWNER.0, ACTOR_AT);
                app.world_mut().entity_mut(e).insert(AiTier { tier: Tier::Reduced, first_decide_tick: Some(1) });
            }
            Tier::Logical => {
                let space = app.world().resource::<AiConcernBoard>().active.clone();
                app.world_mut().resource_mut::<AiLogical>().insert(OWNER, LogicalState::new(Location::new(space, wpos(ACTOR_AT)), GameInstant::ZERO));
                // The tier-0 step reaches the actor's edge (it stands at its place).
                app.world_mut().resource_scope(|world, mut store: Mut<AiLogical>| {
                    let mut dirs = world.resource_mut::<AiDirectives>();
                    let env = NoEnv;
                    let transitions = LogicalTransitions::default();
                    let ctx = sf_ai::LogicalCtx { env: &env, transitions: &transitions, policy: &ModernPolicy, time_scale: 1.0 };
                    let _ = step_logical(&mut store, &mut dirs, GameInstant::ZERO, &ctx, &mut Vec::new());
                });
            }
        }
        let m = until_noticed(&mut app, 120);
        assert_eq!(m.tier, tier);
        assert_eq!((m.noticed.rung, m.noticed.act), (Rung::Investigate, NoticeAct::Investigate), "{tier:?}");
        assert!(m.investigation.is_some(), "{tier:?}: the notice drive beats the schedule at severity 0.6");
        let place = m.noticed.at.clone();
        assert_eq!(top(&app), (DirectiveSource::Reaction, DirectiveKind::Investigate(place)), "{tier:?}");
        let board = &app.world().resource::<AiConcernBoard>().board;
        assert_eq!(board.iter().next().unwrap().claimed_by, Some(OWNER), "{tier:?}");
        outcomes.push(m.noticed);
    }
    assert_eq!(outcomes[0], outcomes[1], "tier 2 vs tier 1");
    assert_eq!(outcomes[1], outcomes[2], "tier 1 vs tier 0");
}

/// Tier 0 env: the test actor stands still (no routes needed).
struct NoEnv;

impl sf_ai::LogicalEnv for NoEnv {
    fn route(&self, _: ActorKey, _: &Location, _: &Location) -> Option<sf_ai::RouteRef> {
        None
    }

    fn point_on(&self, _: ActorKey, route: &sf_ai::RouteRef, _: f32) -> Location {
        route.from.clone()
    }

    fn placement(&self, _: PlacementId) -> Option<Location> {
        None
    }

    fn actor_position(&self, _: ActorKey, _: GameInstant) -> Option<Location> {
        None
    }
}

/// Puts `key` at tier 0 standing at `at`, serving a schedule directive.
fn tier0_at(app: &mut App, key: ActorKey, at: Vec3) {
    let space = app.world().resource::<AiConcernBoard>().active.clone();
    app.world_mut().resource_mut::<AiLogical>().insert(key, LogicalState::new(Location::new(space, wpos(at)), GameInstant::ZERO));
    let mut stack = DirectiveStack::new(key, t0());
    let _ = stack.push(DirectiveSpec::new(DirectiveKind::Custom(RecordId::new("work")), DirectiveSource::Schedule), t0(), &ModernPolicy, &mut Vec::new());
    let _ = app.world_mut().resource_mut::<AiDirectives>().insert(stack);
}

/// One tier-0 step at time zero: every due actor's edge.
fn step_tier0(app: &mut App) {
    app.world_mut().resource_scope(|world, mut store: Mut<AiLogical>| {
        let mut dirs = world.resource_mut::<AiDirectives>();
        let env = NoEnv;
        let transitions = LogicalTransitions::default();
        let ctx = sf_ai::LogicalCtx { env: &env, transitions: &transitions, policy: &ModernPolicy, time_scale: 1.0 };
        let _ = step_logical(&mut store, &mut dirs, GameInstant::ZERO, &ctx, &mut Vec::new());
    });
}

#[test]
fn a_burst_of_tier_0_edges_is_served_edges_per_tick_and_the_rest_carried() {
    // BG-143: 12 off-screen owners reach their places on one tick, each 40 m from the next (beyond
    // place_radius_m) with a trespass of its own there; the budget is 4 edges a tick.
    let mut app = scene();
    app.world_mut().resource_mut::<AiDiscoverConfig>().0.edges_per_tick = 4;
    let keys: Vec<ActorKey> = (0..12u8).map(|i| ActorKey(100 + u128::from(i))).collect();
    for (i, &key) in (0u8..).zip(&keys) {
        let at = Vec3::new(f32::from(i) * 40.0, 0.0, 0.0);
        tier0_at(&mut app, key, at);
        raise_owned(&mut app, u128::from(i) + 1, at + Vec3::Z, key);
    }
    step_tier0(&mut app);
    // Before their turn: one actor was promoted (left tier 0), one walks on (a route), so neither is served.
    let space = app.world().resource::<AiConcernBoard>().active.clone();
    let mut logical = app.world_mut().resource_mut::<AiLogical>();
    let _ = logical.remove(keys[9]);
    let here = Location::new(space, wpos(Vec3::ZERO));
    let mut walking = logical.get(keys[10]).unwrap().clone();
    walking.route = Some(sf_ai::RouteRef { from: here.clone(), to: here, length_m: 1.0, speed_mps: 1.0 });
    let _ = logical.insert(keys[10], walking);
    for _ in 0..5 {
        step(&mut app);
    }
    let got = app.world().resource::<Got>();
    let served: Vec<(u32, u32)> = got.stats.iter().map(|s| (s.edges, s.edges_waiting)).collect();
    assert_eq!(served, [(4, 8), (4, 4), (2, 0), (0, 0), (0, 0)], "4 a tick, oldest first; the promoted and the walking dropped");
    let noticed: Vec<ActorKey> = got.noticed.iter().map(|m| m.actor).collect();
    let mut want = keys.clone();
    want.retain(|k| *k != keys[9] && *k != keys[10]);
    assert_eq!(noticed, want, "every one still standing at its place notices its own trespass, in edge order");
    assert!(got.noticed.iter().all(|m| m.tier == Tier::Logical && m.investigation.is_some()));
    assert!(app.world().resource::<AiEdgeBacklog>().is_empty());
}

#[test]
fn a_tier_2_decision_queues_at_most_max_checks_and_a_wall_hides_the_concern() {
    let mut app = scene();
    for i in 0..10u8 {
        raise(&mut app, u128::from(i) + 1, Vec3::new(f32::from(i) - 5.0, 0.0, 4.0));
    }
    app.world_mut().resource_mut::<AiDiscoverConfig>().0.max_checks = 2;
    // A wall between the actor and every concern, higher than both ray ends.
    app.world_mut().resource_mut::<Walls>().0.push((Vec3::new(-20.0, -1.0, 2.0), Vec3::new(20.0, 5.0, 2.5)));
    let _ = observer(&mut app, OWNER.0, ACTOR_AT);
    for _ in 0..120 {
        step(&mut app);
    }
    let got = app.world().resource::<Got>();
    let decisions: Vec<&DiscoverStats> = got.stats.iter().filter(|s| s.decisions > 0).collect();
    assert!(decisions.len() >= 2, "it decided more than once");
    assert!(decisions.iter().all(|s| s.rays_queued <= 2), "{decisions:?}");
    assert!(got.noticed.is_empty(), "behind the wall, nothing is seen");
}

#[test]
fn the_tunables_reach_discovery_through_the_store() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, ConsolePlugin));
    app.init_resource::<Walls>();
    app.add_plugins((AiSightPlugin::<Walls>::default(), AiConcernPlugin::<Walls>::default()));
    app.update();
    assert_eq!(app.world().resource::<AiDiscoverConfig>().0, sf_ai::DiscoverConfig::default());
    for (name, value) in [
        ("ai.discover.sight_radius_m", "20"),
        ("ai.discover.room_radius_m", "5"),
        ("ai.discover.place_radius_m", "9"),
        ("ai.discover.max_checks", "2"),
        ("ai.discover.ray_low_m", "0.5"),
        ("ai.discover.ray_high_m", "1.5"),
        ("ai.discover.edges_per_tick", "8"),
    ] {
        app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    }
    app.update();
    let c = app.world().resource::<AiDiscoverConfig>().0;
    assert_eq!(
        (c.sight_radius_m, c.room_radius_m, c.place_radius_m, c.max_checks, c.ray_low_m, c.ray_high_m, c.edges_per_tick),
        (20.0, 5.0, 9.0, 2, 0.5, 1.5, 8)
    );
    assert!(app.world().resource::<AiDrives>().notice().is_some(), "the framework drives load by default");
}

/// `AIM2` timing of the discovery step alone (the game's system body).
#[derive(Resource, Default)]
struct Timed {
    us: f64,
    /// The slowest step (µs).
    max_us: f64,
    ticks: u32,
    stats: DiscoverStats,
}

fn timed_discovery(mut disc: AiDiscovery, mut t: ResMut<Timed>) {
    let mut events = Vec::new();
    let start = std::time::Instant::now();
    let s = disc.step(GameInstant::ZERO, &ModernPolicy, &mut events);
    let us = start.elapsed().as_secs_f64() * 1e6;
    t.us += us;
    t.max_us = t.max_us.max(us);
    t.ticks += 1;
    t.stats.decisions += s.decisions;
    t.stats.edges += s.edges;
    t.stats.rays_queued += s.rays_queued;
    t.stats.noticed += s.noticed;
    t.stats.investigations += s.investigations;
}

/// `AIM2`: `n` actors on a grid over a 30 m square and `concerns` trespasses spread over it, every other one owned by an
/// actor (so owners rate it Investigate, the rest Glance or Ignore); `tier` Full or Reduced staggers decisions as the
/// allocator does; `with_concerns` false is the baseline (same actors, empty board).
fn measure_scene(n: u16, concerns: u16, tier: Tier, with_concerns: bool) -> App {
    let mut app = app(60.0);
    app.add_plugins(AiConcernPlugin::<Walls>::default());
    app.init_resource::<Timed>();
    app.add_systems(FixedUpdate, timed_discovery.in_set(AiDiscoverySystems));
    let side = (1..=n).find(|s| s * s >= n).unwrap_or(1);
    let step_m = 30.0 / f32::from(side.max(2) - 1);
    for i in (0..n).filter(|_| tier != Tier::Logical) {
        let at = Vec3::new(f32::from(i % side) * step_m - 15.0, 0.0, f32::from(i / side) * step_m - 15.0);
        let e = observer(&mut app, 1000 + u128::from(i), at);
        app.world_mut().entity_mut(e).insert(AiTier { tier, first_decide_tick: Some(u64::from(i)) });
    }
    if with_concerns {
        let kind = app.world().resource::<AiConcernFeeds>().table.kind("trespass").unwrap();
        let clock = app.world().resource::<AiPerceptClock>().clock();
        let mut board = app.world_mut().resource_mut::<AiConcernBoard>();
        for c in 0..concerns {
            let a = f32::from(c) * 2.399_963; // golden angle: spread without a grid
            let r = 15.0 * (f32::from(c) / f32::from(concerns)).sqrt();
            let input = ConcernIn {
                kind,
                object: Some(ConcernObject::Placement(PlacementId(u128::from(c) + 1))),
                room: None,
                owner: (c % 2 == 0).then(|| ActorKey(1000 + u128::from(c % n))),
                owner_group: None,
                space: board.active.clone(),
                at: wpos(Vec3::new(a.cos() * r, 0.0, a.sin() * r)),
                culprit: None,
                known_by: Vec::new(),
                severity: 0.6,
                ttl_s: 3600.0,
                merge_by_room: false,
            };
            let _ = board.board.raise(&input, clock);
        }
    }
    app
}

/// Mean µs per tick of the discovery step and of the whole fixed tick over `ticks` ticks after a 2 s warm-up.
fn measure_ticks(app: &mut App, ticks: u32) -> (f64, f64, DiscoverStats) {
    for _ in 0..120 {
        step(app);
    }
    *app.world_mut().resource_mut::<Timed>() = Timed::default();
    let start = std::time::Instant::now();
    for _ in 0..ticks {
        step(app);
    }
    let whole = start.elapsed().as_secs_f64() * 1e6 / f64::from(ticks);
    let t = app.world().resource::<Timed>();
    (t.us / f64::from(t.ticks.max(1)), whole, t.stats)
}

#[test]
#[ignore = "measurement: AIM2 concern-check ms per tier (run --release)"]
fn measure_concern_checks_per_tier() {
    // AIM2 (ai.md "Tiers and budget"): what concern discovery adds to a tick at the High caps (tier 2 128, tier 1
    // 400), 64 live concerns in a 30 m square (a busy market block), fake LOS; and at tier 0, the cost of one schedule
    // edge (an off-screen actor arriving at its place). Rays are cast in the sight step, so the whole-tick delta
    // (concerns minus an empty board, same actors) carries them.
    let ticks = 600;
    for (tier, n) in [(Tier::Full, 128u16), (Tier::Reduced, 400)] {
        let (_, base_whole, _) = measure_ticks(&mut measure_scene(n, 64, tier, false), ticks);
        let (step_us, whole, s) = measure_ticks(&mut measure_scene(n, 64, tier, true), ticks);
        let per = f64::from(ticks);
        println!(
            "AIM2 {tier:?} x{n}, 64 concerns: discovery step {:.4} ms/tick, whole tick +{:.4} ms over the empty board; per tick {:.2} decisions, {:.2} rays queued, {:.3} notices",
            step_us / 1000.0,
            (whole - base_whole) / 1000.0,
            f64::from(s.decisions) / per,
            f64::from(s.rays_queued) / per,
            f64::from(s.noticed) / per,
        );
    }
    // Tier 0: `n` actors each standing at its place with a schedule directive; one logical step reaches all their
    // edges, then one discovery step serves them.
    let n = 512u16;
    let mut app = measure_scene(n, 64, Tier::Logical, true);
    let space = app.world().resource::<AiConcernBoard>().active.clone();
    for i in 0..n {
        let key = ActorKey(1000 + u128::from(i));
        let a = f32::from(i) * 2.399_963;
        let r = 15.0 * (f32::from(i) / f32::from(n)).sqrt();
        app.world_mut().resource_mut::<AiLogical>().insert(key, LogicalState::new(Location::new(space.clone(), wpos(Vec3::new(a.cos() * r, 0.0, a.sin() * r))), GameInstant::ZERO));
        let mut stack = DirectiveStack::new(key, t0());
        let _ = stack.push(DirectiveSpec::new(DirectiveKind::Custom(RecordId::new("work")), DirectiveSource::Schedule), t0(), &ModernPolicy, &mut Vec::new());
        let _ = app.world_mut().resource_mut::<AiDirectives>().insert(stack);
    }
    app.world_mut().resource_scope(|world, mut store: Mut<AiLogical>| {
        let mut dirs = world.resource_mut::<AiDirectives>();
        let env = NoEnv;
        let transitions = LogicalTransitions::default();
        let ctx = sf_ai::LogicalCtx { env: &env, transitions: &transitions, policy: &ModernPolicy, time_scale: 1.0 };
        let _ = step_logical(&mut store, &mut dirs, GameInstant::ZERO, &ctx, &mut Vec::new());
    });
    // BG-143: served `ai.discover.edges_per_tick` a tick until the backlog is empty.
    let budget = app.world().resource::<AiDiscoverConfig>().0.edges_per_tick;
    let mut ticks = 0;
    loop {
        step(&mut app);
        ticks += 1;
        if app.world().resource::<AiEdgeBacklog>().is_empty() {
            break;
        }
    }
    let t = app.world().resource::<Timed>();
    let edges = f64::from(t.stats.edges.max(1));
    println!(
        "AIM2 Logical: {} edges at {budget}/tick over {ticks} ticks, slowest step {:.4} ms, total {:.4} ms ({:.2} us/edge), {} notices, {} investigations",
        t.stats.edges,
        t.max_us / 1000.0,
        t.us / 1000.0,
        t.us / edges,
        t.stats.noticed,
        t.stats.investigations
    );
}
