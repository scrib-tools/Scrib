//! A made-up def with a motion and nothing but data: what is drawn follows its state, its body follows once it is over,
//! a state that was there already is no move, and the switch.

use bevy_time::TimeUpdateStrategy;
use bevy_transform::components::Transform;
use glam::{Quat, Vec3};
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction::data::{VerbData, Vocabulary, register_kinds};
use sf_physics_bevy::Physics;
use sf_physics_bevy::sf_physics::{BodyDesc, BodyId, Layer, ShapeRef};
use sf_interaction::TagId;
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world::WorldspaceId;

use super::*;

const CRANK: PlacementId = PlacementId(5);
const RECORD: &str = r#"[define(kind: "sf.interact.def", id: "yard/crank", value: (
    verbs: { "heave": Some(()) },
    motions: { "lean": Some((while: (all: ["bent"]), turn: Some((axis: (1.0, 0.0, 0.0), degrees: 90.0)))) },
))]"#;

fn app() -> (App, Entity, BodyId) {
    let mut app = App::new();
    app.add_plugins((bevy_time::TimePlugin, TunablesPlugin, InteractionPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .init_resource::<Physics>();
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let source = db.add_source("mod_0", &[]);
    assert!(apply_record_file(&mut db, source, RECORD, RecordFormat::Ron).expect("parses").errors.is_empty());
    let mut v = Vocabulary::default();
    v.add_verb("heave", VerbData::default());
    v.tags.insert("bent".into());
    rebuild_interaction_data(app.world_mut(), &db, &v);
    let facts = sf_interaction::data::ObjectFacts { record: RecordId::new("yard/crank"), model: None, class: TagId::default() };
    let mut data = app.world_mut().resource_mut::<InteractionData>();
    assert!(data.issues().is_empty(), "{:?}", data.issues());
    let Resolved::Data(def) = data.resolve(&facts, None) else { panic!("a def") };
    // Turned a quarter to the left: its own x is the world's -z.
    let rest = Transform::from_xyz(1.0, 0.0, 0.0).with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
    let at = WorldTransform { pos: WorldPos::ORIGIN.offset(rest.translation), rotation: rest.rotation, scale: Vec3::ONE };
    let ws = WorldspaceId::new("test");
    let body = app.world_mut().resource_mut::<Physics>().insert(&ws, &BodyDesc::fixed(at, ShapeRef::Box(Vec3::splat(0.1)), Layer::STATIC));
    let drawn = app.world_mut().spawn(rest).id();
    app.world_mut().resource_mut::<Movers>().insert(CRANK, Mover::new(drawn, rest).with_body(ws, at, body));
    let owner = app.world_mut().spawn_empty().id();
    let object = Frame { translation: rest.translation, rotation: rest.rotation };
    app.world_mut().write_message(IndexChange::Insert { placement: CRANK, def: Arc::new(def.def.clone()), object, owner, disabled: SmallVec::new() });
    run(&mut app, 5);
    (app, drawn, body)
}

fn run(app: &mut App, n: usize) {
    (0..n).for_each(|_| app.update());
}

fn bend(app: &mut App, on: bool) {
    let mut tags = app.world_mut().resource_mut::<InteractionStateTags>();
    if on { tags.insert(CRANK, TagId::of("bent")) } else { tags.remove(CRANK, TagId::of("bent")) }
}

/// Where its top points: what is drawn, its body.
fn tops(app: &App, drawn: Entity, body: BodyId) -> (Vec3, Vec3) {
    let world = app.world().resource::<Physics>().world(&WorldspaceId::new("test")).expect("a world");
    (app.world().get::<Transform>(drawn).expect("drawn").rotation * Vec3::Y, world.pose(body).expect("a body").rotation * Vec3::Y)
}

#[test]
fn a_made_up_object_moves_with_its_state_and_then_its_body() {
    let (mut app, drawn, body) = app();
    let near = |(a, b): (Vec3, Vec3), (x, y): (Vec3, Vec3)| assert!(a.distance(x) < 1e-3 && b.distance(y) < 1e-3, "{a} {b}");
    near(tops(&app, drawn, body), (Vec3::Y, Vec3::Y));
    assert!(!app.world().resource::<Movers>().get(CRANK).expect("listed").moving(), "at rest it costs nothing");
    bend(&mut app, true);
    run(&mut app, 10);
    let (mid, still) = tops(&app, drawn, body);
    assert!(mid.x > 0.1 && mid.y > 0.1 && still.distance(Vec3::Y) < 1e-3, "{mid} {still}");
    run(&mut app, 20);
    near(tops(&app, drawn, body), (Vec3::X, Vec3::X));
    assert!(!app.world().resource::<Movers>().get(CRANK).expect("listed").moving());
    bend(&mut app, false);
    run(&mut app, 30);
    near(tops(&app, drawn, body), (Vec3::Y, Vec3::Y));

    app.world_mut().write_message(ObjectStatesRest { placement: CRANK, bytes: Vec::new() });
    bend(&mut app, true);
    run(&mut app, 2);
    near(tops(&app, drawn, body), (Vec3::X, Vec3::X));

    let mut set = |name: &str, value: &str| {
        app.world_mut().write_message(SetTunable::new(name, value.to_owned(), SetBy::Console));
        run(&mut app, 4);
        tops(&app, drawn, body).0
    };
    assert!(set(MOTION_ENABLED.name(), "false").distance(Vec3::Y) < 1e-3, "switched off it stands still");
    assert!(set(MOTION_ENABLED.name(), "true").distance(Vec3::X) < 1e-3);
    set(MOTION_MOVE_S.name(), "2.0");
    bend(&mut app, false);
    run(&mut app, 40);
    assert!(app.world().resource::<Movers>().get(CRANK).expect("listed").moving(), "the slower time counts");
}
