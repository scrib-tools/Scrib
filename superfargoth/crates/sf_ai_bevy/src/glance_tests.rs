//! `AI20g` headless tests for [`crate::glance`]: a Glance notice makes the body look at the concern's place for
//! `ai.notice.glance_s`, then hands back; the Flee stand-in glances too; a Bark, a body-less notice and a concern
//! about the player store none (the last also drops an earlier glance); the tunable binds from the store.

// Exact assertions on purpose (positions and tunables come back bit for bit).
#![allow(clippy::float_cmp)]

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use glam::Vec3;
use sf_ai::{ConcernId, ConcernIn, ConcernObject, NoticeAct, Noticed, RaiseOutcome, Rung, Tier};
use sf_ids::ActorKey;
use sf_world::{Location, PlacementId};

use crate::glance::{self, AiGlanceConfig, AiGlances};
use crate::sight_tests::{PLAYER, wpos};
use crate::{AiConcernBoard, AiConcernFeeds, AiNoticed, AiPerceptClock};

/// 2 ticks a second; glances last 1.5 s (3 ticks).
const TICK_S: f32 = 0.5;
const GLANCE_S: f32 = 1.5;

fn app() -> App {
    let mut app = App::new();
    app.add_message::<AiNoticed>()
        .init_resource::<AiConcernBoard>()
        .init_resource::<AiConcernFeeds>()
        .insert_resource(AiPerceptClock { tick: 0, tick_s: TICK_S });
    glance::add(&mut app);
    app.insert_resource(AiGlanceConfig { glance_s: GLANCE_S });
    app
}

/// Raises a `kind` concern about `object` at `at`; its id.
fn raise(app: &mut App, kind: &str, object: ConcernObject, at: Vec3) -> ConcernId {
    let kind = app.world().resource::<AiConcernFeeds>().table.kind(kind).unwrap();
    let clock = app.world().resource::<AiPerceptClock>().clock();
    let mut board = app.world_mut().resource_mut::<AiConcernBoard>();
    let input = ConcernIn {
        kind,
        object: Some(object),
        room: None,
        owner: None,
        owner_group: None,
        space: board.active.clone(),
        at: wpos(at),
        culprit: None,
        known_by: Vec::new(),
        severity: 0.5,
        ttl_s: 3600.0,
        merge_by_room: false,
    };
    match board.board.raise(&input, clock) {
        RaiseOutcome::New { id, .. } => id,
        other => panic!("not raised: {other:?}"),
    }
}

/// `body` noticed concern `id` at rung `rung`.
fn notice(app: &mut App, body: Option<Entity>, id: ConcernId, rung: Rung) {
    let board = app.world().resource::<AiConcernBoard>();
    let c = board.board.get(id).unwrap();
    let n = AiNoticed {
        actor: ActorKey(7),
        entity: body,
        tier: if body.is_some() { Tier::Full } else { Tier::Logical },
        noticed: Noticed {
            concern: id,
            kind: c.kind,
            rung,
            act: NoticeAct::of(rung).unwrap(),
            severity: c.severity,
            at: Location::new(c.space.clone(), c.at),
        },
        investigation: None,
    };
    app.world_mut().write_message(n);
}

/// Runs tick `tick`.
fn step(app: &mut App, tick: u64) {
    app.world_mut().resource_mut::<AiPerceptClock>().tick = tick;
    app.world_mut().run_schedule(FixedUpdate);
}

fn looks_at(app: &App, body: Entity) -> Option<Vec3> {
    app.world().resource::<AiGlances>().at(body).map(|p| sf_coords::WorldPos::ORIGIN.delta_f32(p))
}

#[test]
fn a_glance_looks_at_the_lamp_for_glance_s_then_hands_back() {
    let mut app = app();
    let body = app.world_mut().spawn_empty().id();
    let lamp = Vec3::new(3.0, 2.0, -4.0);
    let id = raise(&mut app, "darkened", ConcernObject::Placement(PlacementId(1)), lamp);
    notice(&mut app, Some(body), id, Rung::Glance);
    step(&mut app, 10);
    assert_eq!(looks_at(&app, body), Some(lamp));
    // Started at 5.0 s, ends at 6.5 s: ticks 11 and 12 still look, tick 13 (6.5 s) hands back.
    step(&mut app, 11);
    step(&mut app, 12);
    assert_eq!(looks_at(&app, body), Some(lamp));
    step(&mut app, 13);
    assert_eq!(looks_at(&app, body), None);
    assert!(app.world().resource::<AiGlances>().is_empty());
}

#[test]
fn a_longer_glance_s_holds_the_look_longer() {
    let mut app = app();
    app.insert_resource(AiGlanceConfig { glance_s: 3.0 });
    let body = app.world_mut().spawn_empty().id();
    let id = raise(&mut app, "darkened", ConcernObject::Placement(PlacementId(1)), Vec3::X);
    notice(&mut app, Some(body), id, Rung::Glance);
    step(&mut app, 10);
    step(&mut app, 15);
    assert_eq!(looks_at(&app, body), Some(Vec3::X), "5.0 s + 3.0 s: still looking at 7.5 s");
    step(&mut app, 16);
    assert_eq!(looks_at(&app, body), None);
}

#[test]
fn flee_stands_in_as_a_glance_and_a_bark_or_a_bodyless_notice_does_not() {
    let mut app = app();
    let (fleer, barker) = (app.world_mut().spawn_empty().id(), app.world_mut().spawn_empty().id());
    let fire = raise(&mut app, "darkened", ConcernObject::Placement(PlacementId(2)), Vec3::Z);
    notice(&mut app, Some(fleer), fire, Rung::Flee);
    notice(&mut app, Some(barker), fire, Rung::Bark);
    notice(&mut app, None, fire, Rung::Glance);
    step(&mut app, 1);
    assert_eq!(looks_at(&app, fleer), Some(Vec3::Z));
    assert_eq!(looks_at(&app, barker), None);
    assert_eq!(app.world().resource::<AiGlances>().len(), 1);
}

#[test]
fn a_concern_about_the_player_keeps_the_player_target() {
    let mut app = app();
    let body = app.world_mut().spawn_empty().id();
    let lamp = raise(&mut app, "darkened", ConcernObject::Placement(PlacementId(1)), Vec3::X);
    let drawn = raise(&mut app, "weapon_drawn", ConcernObject::Actor(PLAYER), Vec3::Y);
    notice(&mut app, Some(body), lamp, Rung::Glance);
    step(&mut app, 1);
    assert_eq!(looks_at(&app, body), Some(Vec3::X));
    // Noticing the player drops the lamp glance: head tracking looks at the player.
    notice(&mut app, Some(body), drawn, Rung::Glance);
    step(&mut app, 2);
    assert_eq!(looks_at(&app, body), None);
}

#[test]
fn glance_s_binds_from_the_store() {
    use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
    use crate::sight_tests::Walls;
    use crate::{AiConcernPlugin, AiSightPlugin};
    let mut app = App::new();
    app.add_plugins((bevy::MinimalPlugins, TunablesPlugin));
    app.init_resource::<Walls>();
    app.add_plugins((AiSightPlugin::<Walls>::default(), AiConcernPlugin::<Walls>::default()));
    app.update();
    assert_eq!(*app.world().resource::<AiGlanceConfig>(), AiGlanceConfig::default());
    app.world_mut().write_message(SetTunable::new("ai.notice.glance_s", "7", SetBy::Console));
    app.update();
    assert_eq!(app.world().resource::<AiGlanceConfig>().glance_s, 7.0);
}
