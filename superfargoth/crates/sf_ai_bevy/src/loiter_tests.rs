//! `AI28c` headless tests for [`crate::loiter`]: an actor near one owner's places shows loitering once the clock is
//! due and not a tick before, the concern carries the place's owner, walking along the same owner's places keeps the
//! clock, another owner's place restarts it, leaving ends it; the actor's own places and places out of reach count
//! nothing; the tunables bind from the store.

// Exact assertions on purpose (values from the data file come back bit for bit).
#![allow(clippy::float_cmp)]

use glam::Vec3;
use sf_ai::{ConcernObject, PerceptTarget};
use sf_coords::WorldPos;
use sf_ids::{ActorKey, PlayerKey};

use super::*;
use crate::loiter::{actor_key, step};
use crate::sight_tests::{PLAYER, Walls, app, observer, step as tick, target, wpos};

/// Observer 1 at z 4 faces the player at z 10 (+Z) and sees it; the clock is due after 0.44 s (27 ticks at 60 Hz).
fn scene() -> (App, Entity) {
    let mut app = app(60.0);
    app.add_plugins(AiConcernPlugin::<Walls>::default());
    app.insert_resource(AiLoiterConfig { radius_m: 3.0, after_s: 0.44 });
    let player = target(&mut app, Vec3::new(0.0, 0.0, 10.0));
    observer(&mut app, 1, Vec3::new(0.0, 0.0, 4.0));
    app.world_mut().entity_mut(player).insert(AiActorStates::default());
    (app, player)
}

fn place(z: f32, owner: u128) -> OwnedPlace {
    OwnedPlace { at: wpos(Vec3::new(0.0, 0.0, z)), owner: Some(ActorKey(owner)), owner_group: None }
}

fn near(app: &mut App, e: Entity, places: &[OwnedPlace]) {
    app.world_mut().entity_mut(e).insert(AiOwnedNear(places.to_vec()));
}

/// (kind, severity, owner, culprit, known by) of every concern.
type Row = (String, f32, Option<ActorKey>, Option<PerceptTarget>, Vec<ActorKey>);

fn rows(app: &App) -> Vec<Row> {
    let feeds = app.world().resource::<AiConcernFeeds>();
    let b = app.world().resource::<AiConcernBoard>();
    b.board
        .iter()
        .map(|c| {
            assert_eq!(c.object, Some(ConcernObject::Actor(PLAYER)));
            (feeds.table.name(c.kind).unwrap().to_owned(), c.severity, c.owner, c.culprit, c.known_by.clone())
        })
        .collect()
}

#[test]
fn staying_by_an_owned_place_is_loitering_once_due_and_ends_on_leaving() {
    let (mut app, player) = scene();
    near(&mut app, player, &[place(11.0, 1)]);
    // The clock starts on the first tick and is due 27 ticks later: nothing for 27 ticks, the concern on the 28th.
    for _ in 0..27 {
        tick(&mut app);
    }
    assert!(rows(&app).is_empty());
    tick(&mut app);
    let want = ("loitering".to_owned(), 0.25, Some(ActorKey(1)), Some(PLAYER), vec![ActorKey(1)]);
    assert_eq!(rows(&app), vec![want.clone()]);

    // Along the same owner's counter (another of its places): the clock and the concern hold.
    near(&mut app, player, &[place(8.0, 1)]);
    tick(&mut app);
    assert_eq!(rows(&app), vec![want]);

    // Another owner's place: the clock restarts, the concern ends, and comes back with the new owner when due.
    near(&mut app, player, &[place(12.0, 2)]);
    tick(&mut app);
    assert!(rows(&app).is_empty());
    for _ in 0..27 {
        tick(&mut app);
    }
    assert_eq!(rows(&app).iter().map(|r| r.2).collect::<Vec<_>>(), [Some(ActorKey(2))]);

    // Left every owned place: no clock, no concern.
    near(&mut app, player, &[]);
    tick(&mut app);
    assert!(rows(&app).is_empty());
    assert_eq!(*app.world().get::<AiLoiter>(player).unwrap(), AiLoiter(None));
    assert!(app.world().resource::<AiActorConcerns>().0.is_empty());
}

#[test]
fn the_step_skips_own_unowned_and_far_places_and_keeps_the_owner_clock() {
    let me = actor_key(PLAYER);
    assert_eq!(me, ActorKey::player(PlayerKey(1)));
    let at = WorldPos::from_f64(glam::DVec3::ZERO);
    let p = |z: f32, owner: Option<ActorKey>, group: Option<u64>| OwnedPlace { at: wpos(Vec3::new(0.0, 0.0, z)), owner, owner_group: group };
    // Mine, unowned, or 3.5 m away: nothing.
    assert_eq!(step(None, me, at, &[p(1.0, Some(me), None), p(1.0, None, None), p(3.5, Some(ActorKey(7)), None)], 3.0, 5), None);
    // A group's place counts; the nearest owner wins.
    let c = step(None, me, at, &[p(2.0, Some(ActorKey(7)), None), p(1.0, None, Some(9))], 3.0, 5).unwrap();
    assert_eq!((c.owner, c.owner_group, c.since_tick), (None, Some(9), 5));
    // Next tick the group's place is farther than another owner's but still in reach: the clock keeps its start.
    let c2 = step(Some(c), me, at, &[p(0.5, Some(ActorKey(7)), None), p(2.5, None, Some(9))], 3.0, 6).unwrap();
    assert_eq!(c2, c);
    // Due exactly at the threshold (ticks x tick_s >= after_s).
    assert!(!c.due(sf_ai::PerceptClock::new(8, 0.25), 1.0));
    assert!(c.due(sf_ai::PerceptClock::new(9, 0.25), 1.0));
}

#[test]
fn the_loiter_tunables_bind_from_the_store() {
    use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
    let mut app = App::new();
    app.add_plugins((bevy::MinimalPlugins, TunablesPlugin));
    app.init_resource::<Walls>();
    app.add_plugins((AiSightPlugin::<Walls>::default(), AiConcernPlugin::<Walls>::default()));
    app.update();
    assert_eq!(*app.world().resource::<AiLoiterConfig>(), AiLoiterConfig { radius_m: 3.0, after_s: 30.0 });
    app.world_mut().write_message(SetTunable::new("ai.concern.loiter_s", "2", SetBy::Console));
    app.world_mut().write_message(SetTunable::new("ai.concern.loiter_r_m", "5", SetBy::Console));
    app.update();
    assert_eq!(*app.world().resource::<AiLoiterConfig>(), AiLoiterConfig { radius_m: 5.0, after_s: 2.0 });
}
