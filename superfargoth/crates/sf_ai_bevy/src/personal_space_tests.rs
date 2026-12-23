//! `AI50` headless tests for [`crate::personal_space`]: standing close to an NPC raises crowding carrying that NPC
//! once due and not a tick before, pressing on turns it into the pressed stage, stepping back ends it; following a
//! walking NPC raises tailing, standing by one that stands still never does; another NPC restarts the clock; the
//! tunables bind from the store.

// Exact assertions on purpose (values from the data file come back bit for bit).
#![allow(clippy::float_cmp)]

use glam::Vec3;
use sf_ai::{ConcernObject, PerceptClock};
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;
use sf_ids::ActorKey;

use super::*;
use crate::personal_space::{SpaceClock, states, step_crowd};
use crate::sight_tests::{PLAYER, Walls, app, observer, step as tick, target, wpos};

/// 60 Hz: a clock is due 27 ticks after it starts (0.44 s), pressed 27 ticks later; tailing needs 1 m walked.
const CFG: AiPersonalSpaceConfig =
    AiPersonalSpaceConfig { personal_r_m: 1.2, crowd_s: 0.44, tail_r_m: 5.0, tail_s: 0.44, tail_travel_m: 1.0, press_s: 0.44 };

/// The player at z 10, marked; NPC 1 at `npc_z` facing +Z.
fn scene(npc_z: f32) -> (App, Entity, Entity) {
    let mut app = app(60.0);
    app.add_plugins(AiConcernPlugin::<Walls>::default());
    app.insert_resource(CFG);
    let player = target(&mut app, Vec3::new(0.0, 0.0, 10.0));
    app.world_mut().entity_mut(player).insert((AiActorStates::default(), AiPersonalSpace));
    let npc = observer(&mut app, 1, Vec3::new(0.0, 0.0, npc_z));
    (app, player, npc)
}

fn place(app: &mut App, e: Entity, z: f32) {
    app.world_mut().get_mut::<Mover>(e).unwrap().loco.position = wpos(Vec3::new(0.0, 0.0, z));
}

/// (kind, severity, owner) of every concern.
fn rows(app: &App) -> Vec<(String, f32, Option<ActorKey>)> {
    let feeds = app.world().resource::<AiConcernFeeds>();
    let b = app.world().resource::<AiConcernBoard>();
    b.board
        .iter()
        .map(|c| {
            assert_eq!(c.object, Some(ConcernObject::Actor(PLAYER)));
            (feeds.table.name(c.kind).unwrap().to_owned(), c.severity, c.owner)
        })
        .collect()
}

fn ticks(app: &mut App, n: usize) {
    for _ in 0..n {
        tick(app);
    }
}

#[test]
fn crowding_an_npc_raises_then_presses_then_ends_on_stepping_back() {
    let (mut app, player, npc) = scene(11.0);
    // The clock starts on the first tick: nothing for 27 ticks, crowding (owned by the NPC) on the 28th.
    ticks(&mut app, 27);
    assert!(rows(&app).is_empty());
    tick(&mut app);
    assert_eq!(rows(&app), [("crowding".to_owned(), 0.3, Some(ActorKey(1)))]);
    // Pressing on: pressed once 0.88 s have passed since the start (53 ticks), replacing it.
    ticks(&mut app, 25);
    assert_eq!(rows(&app), [("crowding".to_owned(), 0.3, Some(ActorKey(1)))]);
    tick(&mut app);
    assert_eq!(rows(&app), [("crowding_pressed".to_owned(), 0.5, Some(ActorKey(1)))]);
    // It steps back out of personal space (still within the tail radius, but it walked only 0.5 m): nothing.
    place(&mut app, npc, 11.5);
    ticks(&mut app, 60);
    assert!(rows(&app).is_empty());
    let space = *app.world().get::<AiSpace>(player).unwrap();
    assert_eq!(space.crowd, None);
    assert_eq!(space.tail.map(|c| c.walked_m), Some(0.5), "the NPC moved 0.5 m from where the tail clock began");
}

#[test]
fn following_a_walking_npc_is_tailing_and_standing_by_a_still_one_is_not() {
    // 3 m behind a still NPC: in tail reach, out of personal space, for long: nothing.
    let (mut app, player, npc) = scene(13.0);
    ticks(&mut app, 120);
    assert!(rows(&app).is_empty());

    // It walks 0.05 m a tick with the player 3 m behind; the tail clock (started above) is long due, so tailing
    // shows the tick the NPC has walked 1 m (20 ticks), then pressed (the clock started 120 ticks ago).
    for i in 1..=19u8 {
        let z = 13.0 + f32::from(i) * 0.05;
        place(&mut app, npc, z);
        place(&mut app, player, z - 3.0);
        tick(&mut app);
    }
    assert!(rows(&app).is_empty(), "walked under 1 m");
    place(&mut app, npc, 14.0);
    place(&mut app, player, 11.0);
    tick(&mut app);
    assert_eq!(rows(&app), [("tailing_pressed".to_owned(), 0.5, Some(ActorKey(1)))]);

    // Another NPC closer than the first: the first stays in reach, so its clock holds.
    let other = observer(&mut app, 2, Vec3::new(0.0, 0.0, 12.0));
    tick(&mut app);
    assert_eq!(rows(&app).iter().map(|r| r.2).collect::<Vec<_>>(), [Some(ActorKey(1))]);
    // The first walks off out of reach: the clock restarts on the second, which has not walked: nothing.
    place(&mut app, npc, 40.0);
    tick(&mut app);
    assert!(rows(&app).is_empty());
    assert_eq!(app.world().get::<AiSpace>(player).unwrap().tail.map(|c| c.npc), Some(ActorKey(2)));
    let _ = other;
}

#[test]
fn the_steps_keep_the_same_npc_and_stage_by_time() {
    let at = WorldPos::from_f64(glam::DVec3::ZERO);
    let n = |k: u128, z: f32| (ActorKey(k), wpos(Vec3::new(0.0, 0.0, z)));
    // Nearest in reach starts the clock; out of reach counts nothing.
    assert_eq!(step_crowd(None, at, &[n(1, 1.3), n(2, 1.0)], &CFG, 5).map(|c| c.npc), Some(ActorKey(2)));
    assert_eq!(step_crowd(None, at, &[n(1, 1.3)], &CFG, 5), None);
    // The clock's NPC still in reach keeps it though another is nearer, and keeps its farthest walk.
    let c = SpaceClock { npc: ActorKey(1), since_tick: 5, from: wpos(Vec3::new(0.0, 0.0, 1.0)), walked_m: 0.0 };
    let c2 = step_crowd(Some(c), at, &[n(1, 0.5), n(2, 0.2)], &CFG, 6).unwrap();
    assert_eq!((c2.npc, c2.since_tick, c2.walked_m), (ActorKey(1), 5, 0.5));
    let c3 = step_crowd(Some(c2), at, &[n(1, 0.9)], &CFG, 7).unwrap();
    assert_eq!(c3.walked_m, 0.5, "the farthest so far");
    // Stages: due at after_s, pressed at after_s + press_s (ticks x tick_s).
    let space = AiSpace { crowd: Some(c), tail: Some(SpaceClock { walked_m: 1.0, ..c }) };
    let at_tick = |t: u64| states(&space, PerceptClock::new(t, 0.25), &AiPersonalSpaceConfig { crowd_s: 1.0, tail_s: 2.0, press_s: 1.0, ..CFG });
    assert!(at_tick(8).is_empty());
    assert_eq!(at_tick(9), [(ACTOR_CROWDING, ActorKey(1))]);
    assert_eq!(at_tick(13), [(ACTOR_CROWDING_PRESSED, ActorKey(1)), (ACTOR_TAILING, ActorKey(1))]);
    assert_eq!(at_tick(17), [(ACTOR_CROWDING_PRESSED, ActorKey(1)), (ACTOR_TAILING_PRESSED, ActorKey(1))]);
    // Not walked far enough: never tailing.
    let still = AiSpace { crowd: None, tail: Some(c) };
    assert!(states(&still, PerceptClock::new(100, 0.25), &CFG).is_empty());
}

#[test]
fn the_personal_space_tunables_bind_from_the_store() {
    use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
    let mut app = App::new();
    app.add_plugins((bevy::MinimalPlugins, TunablesPlugin));
    app.init_resource::<Walls>();
    app.add_plugins((AiSightPlugin::<Walls>::default(), AiConcernPlugin::<Walls>::default()));
    app.update();
    assert_eq!(*app.world().resource::<AiPersonalSpaceConfig>(), AiPersonalSpaceConfig::default());
    for (name, v) in [
        ("ai.concern.personal_r_m", "2"),
        ("ai.concern.crowd_s", "4"),
        ("ai.concern.tail_r_m", "6"),
        ("ai.concern.tail_s", "7"),
        ("ai.concern.tail_travel_m", "9"),
        ("ai.concern.press_s", "10"),
    ] {
        app.world_mut().write_message(SetTunable::new(name, v, SetBy::Console));
    }
    app.update();
    let want = AiPersonalSpaceConfig { personal_r_m: 2.0, crowd_s: 4.0, tail_r_m: 6.0, tail_s: 7.0, tail_travel_m: 9.0, press_s: 10.0 };
    assert_eq!(*app.world().resource::<AiPersonalSpaceConfig>(), want);
}

/// Who follows or escorts the marked actor walks with it: no tailing, no crowding; anyone else still minds.
#[test]
fn a_follower_does_not_mind_its_leader() {
    use sf_ai::{DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, GameTime, ModernPolicy};
    let near = |kind: Option<DirectiveKind>| {
        let mut app = App::new();
        let mut store = AiDirectives::default();
        let mut stack = DirectiveStack::new(ActorKey(1), GameTime::default());
        if let Some(kind) = kind {
            stack.push(DirectiveSpec::new(kind, DirectiveSource::Script), GameTime::default(), &ModernPolicy, &mut Vec::new());
        }
        store.insert(stack);
        app.insert_resource(store).init_resource::<AiPerceptClock>().insert_resource(CFG);
        app.add_systems(bevy::prelude::Update, personal_space::track_personal_space);
        let mover = |x: f64| Mover::new(WorldPos::from_f64(glam::DVec3::new(x, 0.0, 0.0)), 0.0, sf_controller_bevy::MoverParams::default(), WorldPos::ORIGIN);
        app.world_mut().spawn((AiActor(ActorKey(1)), mover(0.5)));
        let me = app.world_mut().spawn((Perceivable { target: sf_ai::PerceptTarget::Actor(ActorKey(9)), chest_m: 1.2, head_m: 1.6 }, AiPersonalSpace, mover(0.0))).id();
        app.update();
        let space = app.world().get::<AiSpace>(me).unwrap();
        (space.crowd.is_some(), space.tail.is_some())
    };
    assert_eq!(near(None), (true, true));
    assert_eq!(near(Some(DirectiveKind::Follow(ActorKey(9)))), (false, false));
    assert_eq!(near(Some(DirectiveKind::Follow(ActorKey(5)))), (true, true));
}
