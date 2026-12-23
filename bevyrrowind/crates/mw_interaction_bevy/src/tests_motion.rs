//! IN49: a made-up crank the world's streaming brings (`motions` of its record), over the real `WorldStreamingPlugin`,
//! physics hook and body queue: used, it tilts and its body follows; it stands as left when it is near but not in the
//! index, and after its cell went and came back. A placement without motions has none of it.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::{App, TaskPoolPlugin};
use bevy_asset::{AssetApp, AssetPlugin, AssetServer, UntypedHandle};
use bevy_ecs::prelude::*;
use bevy_math::{Affine3A, Vec3};
use bevy_mesh::MeshPlugin;
use bevy_pbr::StandardMaterial;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::Transform;
use glam::{DVec3, Quat};
use sf_controller::{CollisionBuilder, StaticShape, SurfaceId};
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction::TagId;
use sf_interaction::data::register_kinds;
use sf_interaction_bevy::{FurniturePivot, InteractionDefs, MotionPivot, MotionPivots, Movers, ScriptActivate};
use sf_physics_bevy::{Physics, PhysicsHook, PhysicsPlugin, PhysicsShapeSource, PhysicsStreaming};
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_script_bevy::PLAYER;
use sf_script_bevy::sf_script::Handle;
use sf_world::{IndexParams, IndexedPlacement, Level, MemoryIndex, Partition, PlacementClass, PlacementId, RingConfig, RingRadii, SchedulerConfig, WorldspaceId};
use sf_world_bevy::big_space::prelude::FloatingOrigin;
use sf_world_bevy::{
    ActivateCx, ActiveWorldspace, LoadedModel, PlacementSpawner, PlacementSpawners, SpawnCx, Streaming, StreamingAnchor, StreamingConfig,
    WorldIndexSource, WorldStreamingPlugin, WorldspaceRegistry, to_grid,
};

use crate::index::FurnitureHook;
use crate::tests::placement;

const CRANK: PlacementId = PlacementId(70);
const ROCK: PlacementId = PlacementId(71);
/// A piece a use may carry, with motions of its own that lose to its body.
const STOOL: PlacementId = PlacementId(72);
const RECORDS: &str = r#"[
    define(kind: "sf.interact.verb", id: "heave", value: (label: "Heave")),
    define(kind: "sf.interact.prop_class", id: "t_stool", value: (keypoints: { "seat": "top" })),
    define(kind: "sf.interact.def", id: "t_crank", value: (
        verbs: { "heave": Some(()) },
        motions: { "tilt": Some((
            while: (all: ["thrown"]), move: Some((0.0, 0.25, 0.0)), turn: Some((axis: (1.0, 0.0, 0.0), degrees: 90.0)), in_s: Some(0.5),
        )) },
    )),
    define(kind: "sf.interact.def", id: "t_stool", value: (
        prop_class: Some("t_stool"), verbs: { "heave": Some(()) },
        motions: { "tilt": Some((while: (all: ["thrown"]), move: Some((0.0, 0.25, 0.0)))) },
    )),
    define(kind: "sf.interact.outcome", id: "t_throw", value: (verb: "heave", def: Some("t_crank"), adds: { "thrown": UntilRemoved })),
]"#;
/// Where the player stands: at the crank; its cell loaded, not active; nothing near.
const AT_X: f64 = 20.0;
const NEAR_X: f64 = 200.0;
const AWAY_X: f64 = 5000.0;

fn ws() -> WorldspaceId {
    WorldspaceId::new("test")
}

/// The crank stands turned a quarter and at twice its size.
fn stands() -> WorldTransform {
    let pos = WorldPos::from_f64(DVec3::new(20.0, 1.0, 60.0));
    WorldTransform { pos, rotation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2), scale: Vec3::splat(2.0) }
}

/// Thrown: on its side about its own x, and up by twice the record's distance.
fn thrown() -> WorldTransform {
    let s = stands();
    WorldTransform { pos: s.pos.offset(Vec3::Y * 0.5), rotation: s.rotation * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), ..s }
}

fn same(a: &WorldTransform, b: &WorldTransform) -> bool {
    a.pos.delta_f32(b.pos).length() < 1e-3 && a.rotation.angle_between(b.rotation) < 2e-3
}

/// What a placement is drawn as: one entity where its spawner put it.
#[derive(Component)]
struct Drawn(PlacementId);

struct Draws;

impl PlacementSpawner for Draws {
    fn spawn(&self, world: &mut World, cx: &SpawnCx<'_>, p: &IndexedPlacement) -> u32 {
        world.spawn((cx.local, ChildOf(cx.parent), Drawn(p.placement.id)));
        1
    }
    fn needs_model(&self, _: &IndexedPlacement) -> bool {
        false
    }
    fn prepare(&self, _: &AssetServer, _: &IndexedPlacement, _: Option<&LoadedModel>) -> Option<UntypedHandle> {
        None
    }
}

fn records(app: &mut App) {
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let source = db.add_source("mod", &[]);
    let outcome = apply_record_file(&mut db, source, RECORDS, RecordFormat::Ron).expect("parses");
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    app.insert_resource(crate::PackVocabulary(mw_interaction::data::vocabulary()));
    crate::data::rebuild(app.world_mut(), &db);
    let data = app.world().resource::<sf_interaction_bevy::InteractionData>();
    assert!(data.issues().is_empty(), "{:?}", data.issues());
}

struct Lab {
    app: App,
    anchors: [Entity; 2],
}

fn placed(id: PlacementId, record: &str, at: WorldTransform) -> IndexedPlacement {
    let mut p = placement(id, record, at.pos.to_f64(), at.rotation);
    p.placement.transform.scale = at.scale;
    p.placement.model = Some(sf_vfs::VfsPath::new(&format!("{record}.nif")).expect("a path"));
    p
}

fn lab() -> Lab {
    let params = IndexParams { far_min_radius: f32::MAX, ..IndexParams::default() };
    let beside = |z: f32| WorldTransform { pos: stands().pos.offset(Vec3::Z * z), ..WorldTransform::IDENTITY };
    let all = [placed(CRANK, "t_crank", stands()), placed(ROCK, "t_rock", beside(4.0)), placed(STOOL, "t_stool", beside(8.0))];
    let (pages, _) = sf_world::build_pages(&params, all.into_iter().map(|p| p.placement), &|_| None);
    let directory = sf_world::build_directory(ws(), &params, &pages);
    let mut index = MemoryIndex::new();
    index.insert(&sf_world::WorldIndex { directory, pages, stats: sf_world::IndexStats::default() });
    let rings = RingConfig {
        active: RingRadii::new(20.0, 30.0),
        near: RingRadii::new(200.0, 220.0),
        far: RingRadii::new(300.0, 320.0),
        ..RingConfig::default()
    };
    let config = StreamingConfig { scheduler: SchedulerConfig { rings, ..SchedulerConfig::default() }, ..StreamingConfig::default() };

    let mut app = crate::tests::app();
    records(&mut app);
    app.add_plugins((TaskPoolPlugin::default(), TimePlugin, AssetPlugin::default(), MeshPlugin))
        .init_asset::<StandardMaterial>()
        .add_plugins((WorldStreamingPlugin { config }, PhysicsPlugin::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(WorldIndexSource(Arc::new(index)))
        .insert_resource(ActiveWorldspace(Some(ws())));
    let mut b = CollisionBuilder::new(1e-3);
    let panel = [[-0.2, 0.0, 0.0], [0.2, 0.0, 0.0], [0.2, 0.5, 0.0], [-0.2, 0.5, 0.0]];
    b.add(&panel, &[0, 1, 2, 0, 2, 3], Affine3A::IDENTITY, SurfaceId::DEFAULT);
    let shape = Arc::new(StaticShape::new(&b.finish()).expect("a panel"));
    app.insert_resource(PhysicsShapeSource(Arc::new(move |_: &str| Some(shape.clone()))));
    app.finish();
    app.cleanup();
    let mut spawners = PlacementSpawners::default();
    spawners.set(PlacementClass::Static, Arc::new(hook()));
    app.insert_resource(spawners);

    let root = WorldspaceRegistry::ensure_in(app.world_mut(), &ws()).root;
    let (cell, at) = to_grid(WorldPos::from_f64(DVec3::new(AT_X, 0.0, 60.0)));
    let visual = app.world_mut().spawn((cell, at, StreamingAnchor::visual(), FloatingOrigin, ChildOf(root))).id();
    let gameplay = app.world_mut().spawn((cell, at, StreamingAnchor::gameplay(), ChildOf(root))).id();
    app.world_mut().resource_mut::<Streaming>().begin_burst();
    let mut lab = Lab { app, anchors: [visual, gameplay] };
    lab.settle();
    lab
}

fn hook() -> FurnitureHook {
    FurnitureHook(Arc::new(PhysicsHook { inner: Arc::new(Draws), statics: true }))
}

impl Lab {
    /// Frames until streaming stayed idle for 20 in a row (its IO and the shapes need real time).
    fn settle(&mut self) {
        let mut idle = 0;
        for frame in 0..20_000 {
            self.app.update();
            idle = if frame > 3 && self.app.world().resource::<Streaming>().is_idle() { idle + 1 } else { 0 };
            if idle >= 20 {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("streaming never stayed idle");
    }

    fn walk_to(&mut self, x: f64) -> Level {
        for anchor in self.anchors {
            self.app.world_mut().entity_mut(anchor).insert(to_grid(WorldPos::from_f64(DVec3::new(x, 0.0, 60.0))));
        }
        self.settle();
        self.app.world().resource::<Streaming>().scheduler().level(&ws(), Partition::STREAMING.cell_of(stands().pos))
    }

    fn frames(&mut self, n: usize) {
        (0..n).for_each(|_| self.app.update());
    }

    fn heave(&mut self) {
        self.app.world_mut().write_message(ScriptActivate { target: Handle(CRANK.0), actor: PLAYER, verb: Some(TagId::of("heave")) });
    }

    /// Where the crank's visuals are; its cell's origin is the pivot's parent.
    fn drawn(&self) -> Option<WorldTransform> {
        let world = self.app.world();
        let e = world.resource::<MotionPivots>().get(CRANK)?;
        let (t, rest) = (*world.get::<Transform>(e).expect("a transform"), world.get::<MotionPivot>(e).expect("a pivot").rest);
        Some(WorldTransform { pos: stands().pos.offset(t.translation - rest.translation), rotation: t.rotation, scale: stands().scale })
    }

    fn body(&self) -> Option<WorldTransform> {
        let world = self.app.world();
        let id = world.resource::<PhysicsStreaming>().body(&ws(), CRANK)?;
        world.resource::<Physics>().world(&ws())?.pose(id)
    }

    fn both_at(&self, at: &WorldTransform) -> bool {
        [self.drawn(), self.body()].iter().all(|p| p.as_ref().is_some_and(|p| same(p, at)))
    }
}

#[test]
fn a_streamed_crank_tilts_its_body_follows_and_it_stands_as_left() {
    let mut lab = lab();
    assert!(lab.both_at(&stands()), "{:?} {:?}", lab.drawn(), lab.body());
    lab.heave();
    lab.frames(15);
    let (mid, body) = (lab.drawn().expect("drawn"), lab.body().expect("a body"));
    assert!(!same(&mid, &stands()) && !same(&mid, &thrown()) && same(&body, &stands()), "on its way, its body waits: {mid:?} {body:?}");
    lab.frames(30);
    assert!(lab.both_at(&thrown()), "{:?} {:?}", lab.drawn(), lab.body());

    // Out of the index its visuals stay as they were left; its cell loaded only that far draws it so from the first frame.
    assert_eq!(lab.walk_to(NEAR_X), Level::Near);
    assert!(lab.body().is_none() && lab.app.world().resource::<Movers>().get(CRANK).is_none());
    assert!(same(&lab.drawn().expect("still drawn"), &thrown()));
    assert!(lab.walk_to(AWAY_X) < Level::Near);
    assert!(lab.drawn().is_none(), "its pivot went with its cell");
    assert_eq!(lab.walk_to(NEAR_X), Level::Near);
    assert!(same(&lab.drawn().expect("drawn"), &thrown()), "as the save has it: {:?}", lab.drawn());
    assert_eq!(lab.walk_to(AT_X), Level::Active);
    lab.frames(5);
    assert!(lab.both_at(&thrown()), "{:?} {:?}", lab.drawn(), lab.body());
}

#[test]
fn a_crank_left_in_the_middle_of_its_move_stands_at_its_end() {
    let mut lab = lab();
    lab.heave();
    lab.frames(10);
    assert!(!same(&lab.drawn().expect("drawn"), &thrown()));
    // Its cell leaves the index at once, before the move is over.
    let p = placed(CRANK, "t_crank", stands());
    residency(&mut lab.app, &p, false);
    assert!(same(&lab.drawn().expect("drawn"), &thrown()));
}

#[test]
fn a_placement_without_motions_or_with_a_body_of_its_own_gets_no_motion_pivot() {
    let mut lab = lab();
    let world = lab.app.world_mut();
    assert!([ROCK, STOOL].iter().all(|id| world.resource::<MotionPivots>().get(*id).is_none()));
    assert!([ROCK, STOOL].iter().all(|id| world.resource::<Movers>().get(*id).is_none()));
    assert_eq!(world.query::<&FurniturePivot>().iter(world).map(|p| p.id).collect::<Vec<_>>(), [STOOL], "its body moves it");
    assert_eq!(world.query::<&MotionPivot>().iter(world).map(|p| p.id).collect::<Vec<_>>(), [CRANK]);
    let rock = world.query::<(&Drawn, &ChildOf)>().iter(world).find(|(d, _)| d.0 == ROCK).map(|(_, c)| c.parent());
    assert!(rock.is_some_and(|e| world.get::<MotionPivot>(e).is_none() && world.get::<FurniturePivot>(e).is_none()));
}

fn residency(app: &mut App, p: &IndexedPlacement, on: bool) {
    let (ws, cell) = (ws(), Partition::STREAMING.cell_of(p.placement.transform.pos));
    let cell_entity = app.world_mut().spawn_empty().id();
    let cx = ActivateCx { worldspace: &ws, cell, cell_entity, discard: false };
    let world = app.world_mut();
    if on { hook().activate(world, &cx, p) } else { hook().deactivate(world, &cx, p) }
}

/// Active before it is drawn, thrown before its body is in: each is put where it stands once it comes.
#[test]
fn the_pivot_may_come_after_the_activation() {
    let mut lab = lab();
    let _ = lab.walk_to(AWAY_X);
    let p = placed(CRANK, "t_crank", stands());
    residency(&mut lab.app, &p, true);
    lab.frames(3);
    assert!(lab.app.world().resource::<InteractionDefs>().get(CRANK).is_some());
    lab.heave();
    lab.frames(60);
    assert!(lab.drawn().is_none() && lab.body().is_some_and(|b| same(&b, &stands())), "nothing drawn: its body stays");

    let parent = lab.app.world_mut().spawn(Transform::IDENTITY).id();
    let layers = bevy_camera::visibility::RenderLayers::default();
    let lod = StreamingConfig::default().lod;
    let cx = SpawnCx {
        worldspace: &ws(),
        cell: Partition::STREAMING.cell_of(stands().pos),
        level: Level::Near,
        parent,
        layers: &layers,
        local: Transform { translation: Vec3::new(1.0, 2.0, 3.0), rotation: stands().rotation, scale: stands().scale },
        model: None,
        max_distance: 200.0,
        end_band: 0.0,
        end: sf_world_bevy::EndInputs::fixed(200.0, 0.0),
        lod: &lod,
    };
    assert_eq!(hook().spawn(lab.app.world_mut(), &cx, &p), 2);
    lab.frames(5);
    assert!(lab.both_at(&thrown()), "{:?} {:?}", lab.drawn(), lab.body());
}
