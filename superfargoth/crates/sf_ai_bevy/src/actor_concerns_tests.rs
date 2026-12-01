//! `AI28b` headless tests for [`crate::actor_concerns`]: an actor's drawn weapon and sneaking stance raise one
//! concern each about the actor with the shipped severity, the witness who saw it knows who, the concern follows
//! the actor without merging, ends with the state, and a tag with no feed row raises nothing.

// Exact assertions on purpose (values from the data file come back bit for bit).
#![allow(clippy::float_cmp)]

use glam::Vec3;
use sf_ai::{ConcernObject, PerceptTarget};
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_interaction::TagId;

use super::*;
use crate::sight_tests::{PLAYER, Walls, app, observer, step, target};

/// Observer 1 at z 4 faces the player at z 10 (+Z), observer 2 at z 16 faces away.
fn scene() -> (App, Entity) {
    let mut app = app(60.0);
    app.add_plugins(AiConcernPlugin::<Walls>::default());
    let player = target(&mut app, Vec3::new(0.0, 0.0, 10.0));
    observer(&mut app, 1, Vec3::new(0.0, 0.0, 4.0));
    observer(&mut app, 2, Vec3::new(0.0, 0.0, 16.0));
    (app, player)
}

fn set(app: &mut App, e: Entity, states: &[TagId]) {
    app.world_mut().entity_mut(e).insert(AiActorStates(states.to_vec()));
    step(app);
}

/// (kind, severity, ttl, count, culprit, known by, at) of every concern, by kind name.
type Row = (String, f32, f32, u32, Option<PerceptTarget>, Vec<ActorKey>, WorldPos);

fn rows(app: &App) -> Vec<Row> {
    let feeds = app.world().resource::<AiConcernFeeds>();
    let b = app.world().resource::<AiConcernBoard>();
    let mut v: Vec<Row> = b
        .board
        .iter()
        .map(|c| {
            assert_eq!(c.object, Some(ConcernObject::Actor(PLAYER)));
            (feeds.table.name(c.kind).unwrap().to_owned(), c.severity, c.ttl_s, c.count, c.culprit, c.known_by.clone(), c.at)
        })
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

#[test]
fn a_drawn_weapon_is_one_concern_that_follows_the_actor_and_ends_with_it() {
    let (mut app, player) = scene();
    let at = |z: f64| WorldPos::from_f64(glam::DVec3::new(0.0, 0.0, z));
    set(&mut app, player, &[ACTOR_WEAPON_DRAWN]);
    assert_eq!(rows(&app), vec![("weapon_drawn".to_owned(), 0.5, 10.0, 1, Some(PLAYER), vec![ActorKey(1)], at(10.0))]);
    let id = app.world().resource::<AiConcernBoard>().board.iter().next().unwrap().id;

    // Held while the actor walks: the same concern moves with it, nothing merges.
    for z in [11.0, 12.0, 13.0] {
        app.world_mut().get_mut::<Mover>(player).unwrap().loco.position = at(z);
        step(&mut app);
    }
    let b = app.world().resource::<AiConcernBoard>();
    let c = b.board.iter().next().unwrap();
    assert_eq!((c.id, c.count, c.at), (id, 1, at(13.0)));
    assert_eq!(b.board.iter().count(), 1);

    // Sneaking too: a second concern; then the weapon is sheathed: only sneaking stays.
    set(&mut app, player, &[ACTOR_WEAPON_DRAWN, ACTOR_SNEAKING]);
    assert_eq!(rows(&app).iter().map(|r| (r.0.as_str(), r.1, r.3)).collect::<Vec<_>>(), [("sneaking", 0.4, 1), ("weapon_drawn", 0.5, 1)]);
    set(&mut app, player, &[ACTOR_SNEAKING]);
    assert_eq!(rows(&app).iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["sneaking"]);

    // Every state over: no concern left, nothing held.
    set(&mut app, player, &[]);
    assert!(rows(&app).is_empty());
    assert!(app.world().resource::<AiActorConcerns>().0.is_empty());
}

#[test]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a positive tick count
fn a_held_state_outlives_its_ttl_and_an_unknown_tag_raises_nothing() {
    let (mut app, player) = scene();
    set(&mut app, player, &[ACTOR_WEAPON_DRAWN, TagId::of("actor.whistling")]);
    assert_eq!(rows(&app).len(), 1, "no feed row for whistling");
    // Twice the 10 s ttl of fixed ticks: refreshed every tick, never expired.
    let secs_per_tick = app.world().resource::<AiPerceptClock>().clock().tick_s;
    let steps = (20.0 / secs_per_tick).ceil() as u32;
    for _ in 0..steps {
        step(&mut app);
    }
    assert_eq!(rows(&app).len(), 1);
}
