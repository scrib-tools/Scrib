//! Headless tests for [`crate::discovery`] (`AI21`): the owner of a concern finds it at tier 2 (its ray), tier 1
//! (its room) and tier 0 (a schedule edge at its place) and does exactly the same about it (tier invariance: the
//! same notice, the same investigation pushed over its schedule); a tier-2 decision queues at most
//! `ai.discover.max_checks` concern requests; a wall hides a concern from tier 2; the tunables bind.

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
    let kind = app.world().resource::<AiConcernFeeds>().table.kind("trespass").unwrap();
    let clock = app.world().resource::<AiPerceptClock>().clock();
    let mut board = app.world_mut().resource_mut::<AiConcernBoard>();
    let input = ConcernIn {
        kind,
        object: Some(ConcernObject::Placement(PlacementId(object))),
        room: None,
        owner: Some(OWNER),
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
    ] {
        app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    }
    app.update();
    let c = app.world().resource::<AiDiscoverConfig>().0;
    assert_eq!(
        (c.sight_radius_m, c.room_radius_m, c.place_radius_m, c.max_checks, c.ray_low_m, c.ray_high_m),
        (20.0, 5.0, 9.0, 2, 0.5, 1.5)
    );
    assert!(app.world().resource::<AiDrives>().notice().is_some(), "the framework drives load by default");
}
