//! The index equals one built anew over the actors after every way an actor comes, goes or changes, and is not touched
//! meanwhile.

use bevy_app::Update;
use sf_controller_bevy::Dormant;

use super::*;

fn fresh(world: &mut World) -> ActorIndex {
    ActorIndex::of(world.query::<(Entity, &AiActor)>().iter(world).map(|(e, a)| (a.0, e)))
}

/// The kept index, checked against a fresh one.
fn index(app: &mut App) -> ActorIndex {
    let new = fresh(app.world_mut());
    let kept = app.world().resource::<ActorIndex>().clone();
    assert_eq!(kept, new);
    kept
}

fn actor(key: u128) -> AiActor {
    AiActor(ActorKey(key))
}

#[test]
fn it_follows_every_way_an_actor_comes_goes_or_changes() {
    let mut app = App::new();
    let early = app.world_mut().spawn(actor(9)).id();
    add(&mut app);
    let any = |i: &ActorIndex, key: u128| i.find(ActorKey(key), |_| true);
    assert_eq!(any(&index(&mut app), 9), Some(early), "there before the index was");

    let e = app.world_mut().spawn(actor(5)).id();
    assert_eq!(any(&index(&mut app), 5), Some(e), "spawned");
    app.world_mut().entity_mut(e).insert(actor(7));
    let i = index(&mut app);
    assert_eq!((any(&i, 5), any(&i, 7)), (None, Some(e)), "another key on the same entity");
    app.world_mut().entity_mut(e).insert(actor(7));
    assert_eq!(index(&mut app).0.len(), 2, "the same key again");

    // Two entities with one key: the first the reader's query matches; the other one when that one goes.
    let twin = app.world_mut().spawn((actor(7), Dormant)).id();
    let i = index(&mut app);
    assert_eq!(any(&i, 7), Some(e.min(twin)));
    assert_eq!(i.find(ActorKey(7), |x| x == twin), Some(twin));
    assert_eq!(i.find(ActorKey(7), |_| false), None, "no query matches");
    app.world_mut().entity_mut(e).despawn();
    assert_eq!(any(&index(&mut app), 7), Some(twin), "despawned");
    app.world_mut().entity_mut(twin).remove::<AiActor>();
    assert_eq!(any(&index(&mut app), 7), None, "the component removed");

    // A load: every actor goes and comes back as another entity, in one go.
    let keys = [9, 3, 1, 4];
    let old: Vec<Entity> = app.world_mut().query_filtered::<Entity, With<AiActor>>().iter(app.world()).collect();
    for e in old {
        assert!(app.world_mut().despawn(e));
    }
    app.world_mut().spawn_batch(keys.map(actor));
    assert_eq!(index(&mut app).0.len(), keys.len());
    assert!(any(&app.world().resource::<ActorIndex>().clone(), 9).is_some_and(|e| e != early));
}

#[derive(Resource, Default)]
struct Seen(Vec<Option<Entity>>);

/// A reader sees who was spawned, and no longer who was despawned, by the commands of a system before it in the same tick.
#[test]
fn a_reader_sees_what_the_same_tick_spawned_and_despawned() {
    let mut app = App::new();
    add(&mut app);
    app.init_resource::<Seen>().add_systems(
        Update,
        (
            |mut commands: Commands, old: Query<Entity, With<AiActor>>| {
                for e in &old {
                    commands.entity(e).despawn();
                }
                commands.spawn(actor(2));
            },
            |index: Res<ActorIndex>, bodies: Query<Entity, With<AiActor>>, mut seen: ResMut<Seen>| {
                let found = index.find(ActorKey(2), |e| bodies.contains(e));
                assert_eq!(found, bodies.single().ok());
                seen.0.push(found);
            },
        )
            .chain(),
    );
    for _ in 0..3 {
        app.update();
    }
    let seen = &app.world().resource::<Seen>().0;
    assert!(seen.len() == 3 && seen[0].is_some() && seen[0] != seen[1] && seen[1] != seen[2], "{seen:?}");
}

/// A hundred ticks of the game's tier 0 with nobody new: the index is not written once.
#[test]
fn nobody_new_writes_no_index() {
    use crate::walkers::test_harness::{app_with, spawn_wanderer};
    let mut app = app_with(|app| {
        app.insert_resource(sf_sky_bevy::GameClock::default());
    });
    let ws = sf_world::WorldspaceId::new("nav_room");
    for key in 1..=3 {
        let e = spawn_wanderer(&mut app, &ws, sf_coords::WorldPos::ORIGIN, key, 11);
        app.world_mut().entity_mut(e).insert(actor(key));
    }
    app.update();
    assert_eq!(index(&mut app).0.len(), 3);
    let written = |app: &App| app.world().resource_ref::<ActorIndex>().last_changed();
    let (before, mut writes) = (written(&app), 0);
    for _ in 0..100 {
        app.update();
        writes += usize::from(written(&app) != before);
    }
    assert_eq!(writes, 0);
    // One the readers' queries leave out stays in it: they ask their query.
    let e = index(&mut app).find(ActorKey(1), |_| true).expect("an actor");
    app.world_mut().entity_mut(e).insert(Disabled);
    let kept = app.world().resource::<ActorIndex>().clone();
    let bodies: Vec<Entity> = app.world_mut().query_filtered::<Entity, With<AiActor>>().iter(app.world()).collect();
    assert_eq!((kept.0.len(), kept.find(ActorKey(1), |e| bodies.contains(&e))), (3, None));
}

/// A parked place (`sf_world_bevy`'s park) disables its people: they come, change and go there as anywhere else.
#[test]
fn it_follows_the_people_of_a_parked_place() {
    let mut app = App::new();
    let early = app.world_mut().spawn((actor(1), Disabled)).id();
    add(&mut app);
    let late = app.world_mut().spawn((Disabled, Dormant)).id();
    app.world_mut().entity_mut(late).insert(actor(2));
    let entries = |app: &App| app.world().resource::<ActorIndex>().0.clone();
    assert_eq!(entries(&app), [(ActorKey(1), early), (ActorKey(2), late)], "there before the index, and given a key while parked");
    app.world_mut().entity_mut(late).insert(actor(3));
    assert_eq!(entries(&app), [(ActorKey(1), early), (ActorKey(3), late)], "another key while parked");
    app.world_mut().entity_mut(early).despawn();
    app.world_mut().entity_mut(late).despawn();
    assert_eq!(entries(&app), [], "the world left while its place is parked");
}
