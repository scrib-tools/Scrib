//! A made-up yard: what becomes a body, a door, a prop, and what is left standing when it is taken down.

use bevy_ecs::system::RunSystemOnce;
use sf_interaction_bevy::rebuild_interaction_data;
use sf_interaction_bevy::sf_interaction::data::{Vocabulary, register_kinds};
use sf_controller::ProbeQuery;
use sf_records::{RecordDb, RecordFormat, apply_record_file};

use super::*;

const YARD: &str = r#"(name: "yard", cameras: [(name: "all", eye: (5.0, 5.0, 5.0), target: (0.0, 0.0, 0.0))], objects: [
    (name: "floor", shape: Ground(size: (20.0, 20.0)), no_shelter: true, surface: Some("gravel")),
    (name: "gate", shape: Box(size: (1.0, 2.0, 0.1)), at: (300.0, 0.0, 0.0), yaw: 90.0, interact: Some("made/gate")),
    (name: "crate", shape: Box(size: (0.5, 0.5, 0.5)), at: (0.0, 3.0, 2.0), dynamic: Some(5.0), interact: Some("made/bell")),
    (name: "ghost", shape: Box(size: (0.5, 1.5, 0.5)), at: (0.0, 0.0, -2.0), collide: false),
    (shape: Box(size: (0.5, 1.5, 0.5)), at: (4.0, 0.0, 0.0), interact: Some("made/bell")),
])"#;

const DEFS: &str = r#"[
    define(kind: "sf.interact.verb", id: "open", value: (label: "Open")),
    define(kind: "sf.interact.verb", id: "ring", value: (label: "Ring")),
    define(kind: "sf.interact.def", id: "made/gate", value: (slots: { "leaf": Some((
        kind: Door((hinge: (-0.5, 0.0, 0.0), axis: (0.0, 1.0, 0.0), open_deg: 90.0, both_ways: true, close_behind: false)), verb: "open",
    )) })),
    define(kind: "sf.interact.def", id: "made/bell", value: (verbs: { "ring": Some(()) })),
]"#;

fn world() -> World {
    let mut app = App::new();
    add(&mut app);
    app.init_resource::<Physics>().init_resource::<DoorBodies>().init_resource::<Movers>();
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let source = db.add_source("made", &[]);
    let read = apply_record_file(&mut db, source, DEFS, RecordFormat::Ron).expect("the records parse");
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    rebuild_interaction_data(app.world_mut(), &db, &Vocabulary::default());
    std::mem::take(app.world_mut())
}

fn ws() -> WorldspaceId {
    WorldspaceId::new("yard")
}

fn build(world: &mut World) -> Vec<PlacedObject> {
    world.run_system_once(|mut host: LevelHost| host.place(&Level::parse(YARD).expect("the level parses"), &ws())).expect("it is built")
}

fn bodies(world: &World) -> usize {
    world.resource::<Physics>().worlds.body_count()
}

#[test]
fn each_object_becomes_what_its_fields_say() {
    let mut world = world();
    let placed = build(&mut world);
    let kinds: Vec<_> = placed.iter().map(|p| (p.name.as_str(), p.kind, p.body.is_some(), p.point.is_some())).collect();
    assert_eq!(
        kinds,
        [
            ("floor", PlacedAs::Still, true, false),
            ("gate", PlacedAs::Door, true, true),
            ("crate", PlacedAs::Prop, true, true),
            ("ghost", PlacedAs::Still, false, false),
            ("level object 4", PlacedAs::Mover, true, true),
        ]
    );
    let (gate, crate_) = (&placed[1], &placed[2]);
    assert!(world.resource::<DoorBodies>().contains(gate.point.as_ref().expect("a point").placement));
    // A cell away from the middle: the pivot's parent is the cell's middle.
    let pivot = world.get::<DoorPivot>(gate.entity).expect("the gate is hung");
    assert_eq!((pivot.origin.delta_f32(WorldPos::from_f64(glam::DVec3::new(300.0, 0.0, 0.0))), pivot.doorway), (world.get::<bevy_transform::components::Transform>(gate.entity).expect("placed").translation, Vec3::Y));
    let entry = world.resource::<WorldspaceRegistry>().get(&ws()).expect("its worldspace");
    for p in &placed {
        assert_eq!(world.get::<ChildOf>(p.entity).map(ChildOf::parent), Some(entry.root), "{}", p.name);
        assert_eq!(world.get::<RenderLayers>(p.entity), Some(&RenderLayers::layer(entry.layer)), "{}", p.name);
        assert!(world.get::<Mesh3d>(p.entity).is_none(), "without assets nothing is drawn");
        assert_eq!(world.get::<SurfaceGrowthReceiver>(p.entity).is_some(), p.kind == PlacedAs::Still, "moss only on what stands still: {}", p.name);
    }
    let physics = world.resource::<Physics>().world(&ws()).expect("its physics");
    let middle = physics.pose_at(crate_.body.expect("a body"), 1.0).expect("a pose").pos;
    assert!((WorldPos::ORIGIN.delta_f32(middle) - Vec3::new(0.0, 3.25, 2.0)).length() < 1e-4, "a prop's body is about its middle");
    assert_eq!(world.get::<LevelProp>(crate_.entity).and_then(|p| p.interact.as_deref()), Some("made/bell"));
    assert_ne!(world.resource_mut::<Surfaces>().0.id("gravel"), SurfaceId::DEFAULT);
}

#[test]
fn physics_knows_each_hook_and_each_loose_thing_by_its_placement() {
    let mut world = world();
    world.init_resource::<PhysicsStreaming>();
    let text = YARD.replace("dynamic: Some(5.0), interact: Some(\"made/bell\")", "dynamic: Some(5.0)");
    let level = Level::parse(&text).expect("the level parses");
    let placed = world.run_system_once(move |mut host: LevelHost| host.place(&level, &ws())).expect("it is built");
    let (gate, loose) = (&placed[1], &placed[2]);
    assert!(loose.point.is_none(), "no hook says which placement it is");
    let streamed = world.resource::<PhysicsStreaming>();
    assert_eq!(streamed.body(&ws(), gate.point.as_ref().expect("a point").placement), gate.body);
    assert_eq!(streamed.body(&ws(), prop_id(&ws(), 2)), loose.body);
}

#[test]
fn with_assets_it_is_drawn_one_material_a_colour() {
    let mut world = world();
    world.init_resource::<Assets<Mesh>>();
    world.init_resource::<Assets<StandardMaterial>>();
    world.init_resource::<Assets<Image>>();
    let placed = build(&mut world);
    assert!(placed.iter().all(|p| world.get::<Mesh3d>(p.entity).is_some()));
    let counts = (world.resource::<Assets<Mesh>>().len(), world.resource::<Assets<StandardMaterial>>().len(), world.resource::<Assets<Image>>().len());
    assert_eq!(counts, (5, 1, 1));
}

#[test]
fn taken_down_and_built_again_it_leaves_no_old_body() {
    let mut world = world();
    build(&mut world);
    assert_eq!(bodies(&world), 4);
    world.run_system_once(take_down).expect("it is taken down");
    // The prop's goes with its entity (`PhysicsBody`).
    assert_eq!(bodies(&world), 1);
    build(&mut world);
    assert_eq!(bodies(&world), 5, "one more prop, no more of the rest");
    world.run_system_once(take_down).expect("it is taken down");
    assert_eq!(bodies(&world), 2);
}

#[test]
fn without_physics_nothing_has_a_body() {
    let mut world = world();
    world.remove_resource::<Physics>();
    let placed = build(&mut world);
    assert!(placed.iter().all(|p| p.body.is_none()));
    assert_eq!(placed[2].kind, PlacedAs::Mover, "a prop stands still");
}

const HILL: &str = r#"(name: "hill", cameras: [(name: "all", eye: (5.0, 5.0, 5.0), target: (0.0, 0.0, 0.0))], objects: [],
    land: Some((size: (8.0, 8.0), height: 1.0, cell: 2.0, rocks: [(at: (1.0, 1.0), up: 0.5, half: (0.5, 0.5))], ground_layer: Some("grass"), rock_layer: Some("stone"))), land_draw: DRAW)"#;

fn build_land(world: &mut World, draw: &str) -> Vec<Entity> {
    let level = Level::parse(&HILL.replace("DRAW", draw)).expect("the level parses");
    world.run_system_once(move |mut host: LevelHost| host.place_land(&level, &ws())).expect("it is built")
}

#[test]
fn a_land_left_and_entered_again_stands_there_once() {
    let mut world = world();
    let built = build_land(&mut world, "Mesh");
    assert_eq!((built.len(), bodies(&world)), (2, 2), "the ground and its rock");
    let entry = world.resource::<WorldspaceRegistry>().get(&ws()).expect("its worldspace");
    for e in &built {
        assert_eq!(world.get::<ChildOf>(*e).map(ChildOf::parent), Some(entry.root));
    }
    let height = |world: &mut World| {
        let from = WorldPos::from_f64(glam::DVec3::new(-2.0, 9.0, -2.0));
        let mut physics = world.resource_mut::<Physics>();
        let world = physics.world_mut(&ws()).expect("its physics");
        world.refresh_queries();
        world.probe(Layer::STATIC).cast(&ProbeQuery::ray(from, Vec3::NEG_Y, 20.0)).map(|(_, hit)| hit.distance)
    };
    let first = height(&mut world).expect("there is ground");
    world.run_system_once(take_down).expect("it is taken down");
    assert_eq!((bodies(&world), height(&mut world)), (0, None), "nothing of it is left");
    build_land(&mut world, "Mesh");
    assert_eq!((bodies(&world), height(&mut world)), (2, Some(first)), "not a second set");
}

#[test]
fn a_land_drawn_as_terrain_is_left_to_its_host() {
    let mut world = world();
    assert!(build_land(&mut world, "Terrain").is_empty());
    assert_eq!(bodies(&world), 0);
}
