//! A game with no wander and no fights: a made-up [`Person`] takes a made-up box to a place, then hands it to another one,
//! with the engine's hosts alone ([`add`] over [`Person`] and [`NoOrder`], [`crate::npc_hold::add`]). No navmesh:
//! everything is in reach. The box's class has a carry and no clips, so it is set down at once.

use std::time::Duration;

use bevy_time::TimeUpdateStrategy;
use bevy_time::prelude::*;
use bevy_transform::components::Transform;
use sf_controller::MoverParams;
use sf_controller_bevy::MoveIntent;
use sf_ids::{ActorKey, GameInstant};
use sf_interaction_bevy::sf_interaction::data::{Vocabulary, register_kinds};
use sf_interaction_bevy::sf_interaction::Frame;
use sf_interaction_bevy::{HolderBones, InteractionPlugin, ObjectUseSystems, rebuild_interaction_data, rebuild_object_use_data};
use sf_physics_bevy::PhysicsPlugin;
use sf_physics_bevy::sf_physics::{BodyDesc, BodyKind, HolderLimits, ShapeRef};
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_world::{RecordRef, WorldspaceId};
use sf_world_bevy::ActiveWorldspace;

use super::*;

const BOX: PlacementId = PlacementId(1);
const RECORDS: &str = r#"[
    define(kind: "sf.anim.hand_frame", id: "humanoid", value: (left_bone: "l", right_bone: "r")),
    define(kind: "sf.interact.prop_class", id: "box", value: (keypoints: { "body": "centre" })),
    define(kind: "sf.interact.use", id: "box.carry", value: (grips: { "main": (at: "body") }, clips: "use.carry.box")),
    define(kind: "sf.interact.def", id: "use/box", value: (prop_class: "box")),
    define(kind: "sf.interact.bind", id: "use/boxes", value: (match: (prefix: "box"), def: "use/box")),
]"#;

pub(crate) fn room() -> WorldspaceId {
    WorldspaceId::new("made-up room")
}

#[derive(Resource, Default)]
struct Ended(Vec<ErrandDone>);

/// The hands at a fixed pose: nothing is drawn here.
fn bones(mut bodies: Query<&mut HolderBones>) {
    for mut b in &mut bodies {
        for name in ["l", "r"] {
            b.0.insert(name.into(), Frame { translation: Vec3::new(0.3, 1.0, 0.4), rotation: Quat::IDENTITY });
        }
    }
}

fn app() -> App {
    app_with("[]")
}

/// The room with `more` records (a file of their own).
pub(crate) fn app_with(more: &str) -> App {
    let mut app = App::new();
    app.add_plugins((bevy_time::TimePlugin, PhysicsPlugin::default(), InteractionPlugin))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(GameClock::new(GameInstant(0), 1.0))
        .insert_resource(ActiveWorldspace(Some(room())))
        .init_resource::<Ended>()
        .add_systems(Update, |mut done: MessageReader<ErrandDone>, mut ended: ResMut<Ended>| ended.0.extend(done.read().copied()));
    crate::npc_hold::add(&mut app);
    add::<Person, NoOrder>(&mut app);
    app.add_systems(Update, bones.after(crate::npc_hold::link).before(ObjectUseSystems::Step));
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    for (name, text) in [("made up", RECORDS), ("more", more)] {
        let source = db.add_source(name, &[]);
        let read = apply_record_file(&mut db, source, text, RecordFormat::Ron).expect("parses");
        assert!(read.errors.is_empty(), "{:?}", read.errors);
    }
    rebuild_interaction_data(app.world_mut(), &db, &Vocabulary::default());
    rebuild_object_use_data(app.world_mut(), &db, &Vocabulary::default());
    let floor = BodyDesc::new(BodyKind::Fixed, at(Vec3::NEG_Y * 0.5), ShapeRef::Box(Vec3::new(10.0, 0.5, 10.0)), Layer::STATIC);
    app.world_mut().resource_mut::<Physics>().insert(&room(), &floor);
    app
}

fn at(p: Vec3) -> WorldTransform {
    WorldTransform { pos: world_pos(p), ..WorldTransform::IDENTITY }
}

pub(crate) fn person(app: &mut App, key: u128, feet: Vec3) -> Entity {
    let (key, ws) = (ActorKey(key), room());
    let mover = Mover::new(world_pos(feet), 0.0, MoverParams::default(), WorldPos::ORIGIN);
    let nav = NavCorridor::new(key, sf_nav::AgentClassId(0), ws.clone(), 1.5);
    app.world_mut().spawn((Person, sf_ai_bevy::AiActor(key), BodySpace(ws), mover, MoveIntent::default(), WalkerBody::default(), nav, Transform::default())).id()
}

pub(crate) fn a_box(app: &mut App, p: Vec3) -> Entity {
    let mut desc = BodyDesc::new(BodyKind::Dynamic { asleep: true }, at(p + Vec3::Y * 0.15), ShapeRef::Box(Vec3::splat(0.15)), Layer::DEBRIS);
    desc.mass = Some(2.0);
    let body = app.world_mut().resource_mut::<Physics>().insert(&room(), &desc);
    app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(&room(), BOX, body);
    app.world_mut().spawn((ItemPivot { worldspace: room(), id: BOX, origin: WorldPos::ORIGIN }, ItemBase { base: RecordRef::new("THING", "box"), model: None }, Transform::default())).id()
}

pub(crate) fn lies(app: &App) -> Vec3 {
    let body = app.world().resource::<PhysicsStreaming>().body(&room(), BOX).expect("its body");
    app.world().resource::<Physics>().worlds.get(&room()).and_then(|w| w.pose(body)).expect("a pose").pos.to_f64().as_vec3()
}

pub(crate) fn holds(app: &App, e: Entity) -> bool {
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
