//! Who catches a pushed walker: a made-up layer that takes one skeleton, on walkers without a world.

use std::sync::Arc;
use std::time::Duration;

use bevy_transform::components::Transform;
use sf_character::OutfitKey;
use sf_character_bevy::{OutfitCacheKey, SmoothBodies};
use sf_controller::sf_tunables::{SetBy, Value};
use sf_controller::{GroundHit, SurfaceId, balance};
use sf_controller_bevy::MoverParams;
use sf_coords::WorldPos;
use sf_tunables_bevy::{Tunables, TunablesAppExt};

use super::*;

#[derive(Resource, Clone, Default)]
struct Asked(Arc<std::sync::Mutex<Vec<(Entity, TakeoverKind)>>>);

/// `n` people and one animal on their feet, the steps on, at most `max` of them the layer's.
fn town(n: usize, max: i64, layer: bool) -> (App, Vec<Entity>, Entity) {
    let mut app = App::new();
    app.init_resource::<Tunables>().init_resource::<Time>().init_resource::<Asked>().add_message::<Shove>().register_tunables(balance::TUNABLES);
    add(&mut app);
    let mut t = app.world_mut().resource_mut::<Tunables>();
    let (on, most) = (t.id_of(&balance::ENABLED).unwrap().untyped(), t.id_of(&balance::ACTIVE_MAX).unwrap().untyped());
    t.0.set_by(on, Value::Bool(true), SetBy::Console).unwrap();
    t.0.set_by(most, Value::Int(max), SetBy::Console).unwrap();
    if layer {
        let asked = app.world().resource::<Asked>().clone();
        app.insert_resource(RagdollTakeover(Arc::new(move |t: &PhysicsTakeover, _: &mut Commands| {
            let take = t.skeleton == "person";
            if take {
                asked.0.lock().unwrap().push((t.root, t.kind));
            }
            take
        })));
    }
    let mut walker = |skeleton: &str| {
        let body = app.world_mut().spawn_empty().id();
        let key = OutfitCacheKey { skeleton: skeleton.to_owned(), outfit: OutfitKey(0), lod: 0, shape: 0, bodies: SmoothBodies::default(), roles: false };
        let character = CharacterBody { body, skeleton: skeleton.to_owned(), key, outfit: Arc::default(), meshes: Vec::new(), cloth_joints: Vec::new() };
        let mut mover = Mover::new(WorldPos::ORIGIN, 0.0, MoverParams::default(), WorldPos::ORIGIN);
        mover.loco.grounded = Some(GroundHit::new(WorldPos::ORIGIN, Vec3::Y, 0.0, SurfaceId::default()));
        app.world_mut().spawn((character, mover, Transform::IDENTITY)).id()
    };
    let people = (0..n).map(|_| walker("person")).collect();
    let animal = walker("animal");
    (app, people, animal)
}

/// Pushes everybody in `who` and runs a tick; who the layer has now.
fn push(app: &mut App, who: &[Entity], ns: f32) -> Vec<Entity> {
    app.world_mut().resource_mut::<Caught>().0.clear();
    for &entity in who {
        app.world_mut().write_message(Shove { entity, push: Vec3::X * ns, at: None });
    }
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(16));
    app.world_mut().run_schedule(FixedUpdate);
    let caught = &app.world().resource::<Caught>().0;
    who.iter().copied().filter(|e| caught.contains(e)).collect()
}

#[test]
fn the_layer_steps_for_the_first_few_and_the_engine_for_the_rest() {
    let (mut app, people, animal) = town(3, 2, true);
    let all = [people.clone(), vec![animal]].concat();
    assert_eq!(push(&mut app, &all, 80.0), people[..2], "two at most, and no animal");
    let asked = app.world().resource::<Asked>().0.lock().unwrap().clone();
    assert_eq!(asked, [(people[0], TakeoverKind::Stumble), (people[1], TakeoverKind::Stumble)]);
    assert_eq!(push(&mut app, &people[2..], 80.0), [], "the two still step");
    // One is held and handed back, the other dies held: both places are free again.
    app.world_mut().entity_mut(people[0]).insert(Held);
    app.world_mut().entity_mut(people[1]).insert((Held, Dead));
    push(&mut app, &[], 0.0);
    app.world_mut().entity_mut(people[0]).remove::<Held>();
    push(&mut app, &[], 0.0);
    assert_eq!(push(&mut app, &[people[2], people[0]], 80.0), [people[2], people[0]]);
}

#[test]
fn a_push_one_stands_or_falls_from_is_not_the_layers_steps() {
    let (mut app, people, _) = town(1, 4, true);
    assert_eq!(push(&mut app, &people, 15.0), []);
    assert_eq!(push(&mut app, &people, 400.0), []);
}

#[test]
fn without_a_layer_or_with_a_limit_of_none_the_engine_steps() {
    for (max, layer) in [(4, false), (0, true)] {
        let (mut app, people, _) = town(1, max, layer);
        assert_eq!(push(&mut app, &people, 80.0), []);
    }
}
