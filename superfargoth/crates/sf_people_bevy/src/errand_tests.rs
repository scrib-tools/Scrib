//! A game with no wander and no fights: a made-up [`Person`] takes a made-up box to a place, then hands it to another one,
//! with the engine's hosts alone ([`add`] over [`Person`] and [`NoOrder`], [`crate::npc_hold::add`]). No navmesh, no
//! object-use data: everything is in reach, and the box is carried by its carrier only.

use std::time::Duration;

use bevy_time::TimeUpdateStrategy;
use bevy_time::prelude::*;
use bevy_transform::components::Transform;
use sf_controller::MoverParams;
use sf_controller_bevy::MoveIntent;
use sf_ids::{ActorKey, GameInstant};
use sf_interaction_bevy::InteractionPlugin;
use sf_physics_bevy::PhysicsPlugin;
use sf_physics_bevy::sf_physics::{BodyDesc, BodyKind, HolderLimits, ShapeRef};
use sf_world::WorldspaceId;

use super::*;

const BOX: PlacementId = PlacementId(1);

fn room() -> WorldspaceId {
    WorldspaceId::new("made-up room")
}

#[derive(Resource, Default)]
struct Ended(Vec<ErrandDone>);

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((bevy_time::TimePlugin, PhysicsPlugin::default(), InteractionPlugin))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(GameClock::new(GameInstant(0), 1.0))
        .init_resource::<Ended>()
        .add_systems(Update, |mut done: MessageReader<ErrandDone>, mut ended: ResMut<Ended>| ended.0.extend(done.read().copied()));
    crate::npc_hold::add(&mut app);
    add::<Person, NoOrder>(&mut app);
    let floor = BodyDesc::new(BodyKind::Fixed, at(Vec3::NEG_Y * 0.5), ShapeRef::Box(Vec3::new(10.0, 0.5, 10.0)), Layer::STATIC);
    app.world_mut().resource_mut::<Physics>().insert(&room(), &floor);
    app.world_mut().resource_mut::<Physics>().worlds.set_active(Some(room()));
    app
}

fn at(p: Vec3) -> WorldTransform {
    WorldTransform { pos: world_pos(p), ..WorldTransform::IDENTITY }
}

fn person(app: &mut App, key: u128, feet: Vec3) -> Entity {
    let (key, ws) = (ActorKey(key), room());
    let mover = Mover::new(world_pos(feet), 0.0, MoverParams::default(), WorldPos::ORIGIN);
    let nav = NavCorridor::new(key, sf_nav::AgentClassId(0), ws.clone(), 1.5);
    app.world_mut().spawn((Person, sf_ai_bevy::AiActor(key), BodySpace(ws), mover, MoveIntent::default(), WalkerBody::default(), nav, Transform::default())).id()
}

fn a_box(app: &mut App, p: Vec3) -> Entity {
    let mut desc = BodyDesc::new(BodyKind::Dynamic { asleep: true }, at(p + Vec3::Y * 0.15), ShapeRef::Box(Vec3::splat(0.15)), Layer::DEBRIS);
    desc.mass = Some(2.0);
    let body = app.world_mut().resource_mut::<Physics>().insert(&room(), &desc);
    app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(&room(), BOX, body);
    app.world_mut().spawn((ItemPivot { worldspace: room(), id: BOX, origin: WorldPos::ORIGIN }, Transform::default())).id()
}

fn lies(app: &App) -> Vec3 {
    let body = app.world().resource::<PhysicsStreaming>().body(&room(), BOX).expect("its body");
    app.world().resource::<Physics>().worlds.get(&room()).and_then(|w| w.pose(body)).expect("a pose").pos.to_f64().as_vec3()
}

fn holds(app: &App, e: Entity) -> bool {
    app.world().get::<Holder>(e).is_some_and(|h| h.carrier.held().is_some())
}

/// Runs the errand to its end: its result, and whether its person held the box meanwhile.
fn run(app: &mut App, holder: Entity, prop: Entity, to: ErrandTarget) -> (Option<ErrandResult>, bool) {
    app.world_mut().resource_mut::<Ended>().0.clear();
    app.world_mut().write_message(StartErrand { holder, prop, to });
    let mut held = false;
    for _ in 0..600 {
        app.world_mut().resource_mut::<GameClock>().advance(Duration::from_secs_f64(1.0 / 60.0));
        app.update();
        held |= holds(app, holder);
        if let Some(done) = app.world().resource::<Ended>().0.first() {
            return (Some(done.result), held);
        }
    }
    (None, held)
}

#[test]
fn a_person_of_a_game_without_fights_takes_a_box_to_its_place() {
    let mut app = app();
    let who = person(&mut app, 1, Vec3::ZERO);
    let prop = a_box(&mut app, Vec3::new(0.0, 0.0, 0.5));
    let place = Vec3::new(0.5, 0.0, 0.0);
    app.update();
    let to = ErrandTarget::Place { at: world_pos(place), placement: None, spot: TagFilter::default() };
    assert_eq!(run(&mut app, who, prop, to), (Some(ErrandResult::Delivered), true));
    for _ in 0..60 {
        app.update();
    }
    assert!((lies(&app) - place).with_y(0.0).length() < 0.1, "the box lies at {}", lies(&app));
    assert!(!holds(&app, who) && app.world().get::<WalkerErrand>(who).is_none(), "the hands are free again");
    assert!(app.world().get::<WalkerBody>(who).unwrap().asked(Part::Errand).is_none(), "its body is its own again");
}

#[test]
fn a_box_is_handed_to_who_is_strong_enough_only() {
    for (carry_mass, taken) in [(5.0, true), (1.0, false)] {
        let mut app = app();
        let (who, other) = (person(&mut app, 1, Vec3::ZERO), person(&mut app, 2, Vec3::new(0.6, 0.0, 0.0)));
        app.world_mut().entity_mut(other).insert(HandLimits(HolderLimits { carry_mass, ..HolderLimits::default() }));
        let prop = a_box(&mut app, Vec3::new(0.0, 0.0, 0.5));
        app.update();
        app.world_mut().resource_mut::<AiErrandSettings>().give_wait_s = 1.0;
        let (result, _) = run(&mut app, who, prop, ErrandTarget::Give(other));
        assert_eq!(result == Some(ErrandResult::Delivered), taken, "carries {carry_mass} kg: {result:?}");
        assert_eq!(holds(&app, other), taken, "carries {carry_mass} kg");
        assert!(!holds(&app, who), "the giver has empty hands");
    }
}
