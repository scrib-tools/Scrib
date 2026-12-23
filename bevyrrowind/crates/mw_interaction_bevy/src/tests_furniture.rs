//! `IN6a` game side: a static whose record binds a prop class (the base mod's `object_use.ron`) is
//! movable furniture: it spawns under a `FurniturePivot` and is listed in `Furniture` in R0 (an
//! unbound static is neither); leaving R0 unlists it; a rested piece is re-indexed where it stands.

use std::sync::{Arc, Mutex, PoisonError};

use bevy_app::App;
use bevy_asset::{AssetServer, UntypedHandle};
use bevy_camera::visibility::RenderLayers;
use bevy_ecs::prelude::*;
use bevy_transform::components::Transform;
use glam::{DVec3, Quat, Vec3};
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::{Furniture, FurniturePivot, FurnitureRested, IndexChange, home};
use sf_records::{RecordDb, RecordId};
use sf_world::{IndexedPlacement, Level, Location, PlacementId, WorldspaceId};
use sf_world_bevy::{AuthoredPoses, EndInputs, LoadedModel, PlacementSpawner, SpawnCx, StreamingConfig, WorldOverlay};

use crate::FurnitureDefs;
use crate::index::{FurnitureHook, frame_of};
use crate::tests::{Seen, cell, chair_def, placement, residency, set_sit, tick};

const BOUND: PlacementId = PlacementId(61);
const UNBOUND: PlacementId = PlacementId(62);
/// Binds `use/chair` (prefix `furn_com_r_chair`).
const BOUND_RECORD: &str = "furn_com_r_chair_01";

/// Records the parent of every spawn; one entity each.
#[derive(Default)]
struct Recorder(Mutex<Vec<(Entity, Transform)>>);

impl PlacementSpawner for Recorder {
    fn spawn(&self, _: &mut World, cx: &SpawnCx<'_>, _: &IndexedPlacement) -> u32 {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push((cx.parent, cx.local));
        1
    }
    fn prepare(&self, _: &AssetServer, _: &IndexedPlacement, _: Option<&LoadedModel>) -> Option<UntypedHandle> {
        None
    }
}

/// The game app with the base mod's object-use records, the bound chair given a code def too.
fn app() -> App {
    let mut db = RecordDb::new();
    crate::tests_object_use::apply(&mut db);
    let mut app = crate::tests_object_use::rebuilt(&db);
    app.world_mut().resource_mut::<FurnitureDefs>().0.insert(RecordId::new(BOUND_RECORD), chair_def());
    app
}

fn spawn(app: &mut App, hook: &FurnitureHook, p: &IndexedPlacement, local: Transform) -> (u32, Entity) {
    let lod = StreamingConfig::default().lod;
    let layers = RenderLayers::default();
    let world = app.world_mut();
    let parent = world.spawn(Transform::IDENTITY).id();
    let worldspace = WorldspaceId::new("test");
    let cx = SpawnCx {
        worldspace: &worldspace,
        cell: cell(),
        level: Level::Near,
        parent,
        layers: &layers,
        local,
        model: None,
        max_distance: 200.0,
        end_band: 0.0,
        end: EndInputs::fixed(200.0, 0.0),
        lod: &lod,
    };
    (hook.spawn(world, &cx, p), parent)
}

#[test]
fn a_bound_static_spawns_under_a_pivot_and_is_listed_in_r0() {
    let mut app = app();
    let rot = Quat::from_rotation_y(0.4);
    let bound = placement(BOUND, BOUND_RECORD, DVec3::new(10.0, 1.0, -4.0), rot);
    let unbound = placement(UNBOUND, "furn_chair_01", DVec3::new(12.0, 1.0, -4.0), rot);
    let local = Transform { translation: Vec3::new(3.0, 1.0, -2.0), rotation: rot, scale: Vec3::splat(1.5) };

    let recorder = Arc::new(Recorder::default());
    let hook = FurnitureHook(recorder.clone());
    let (n, parent) = spawn(&mut app, &hook, &bound, local);
    assert_eq!(n, 2, "pivot + visuals");
    let (inner_parent, inner_local) = recorder.0.lock().unwrap()[0];
    let pivot = app.world().get::<FurniturePivot>(inner_parent).expect("visuals under a furniture pivot");
    assert_eq!(pivot.id, BOUND);
    assert_eq!(pivot.origin, WorldPos::from_f64(DVec3::new(7.0, 0.0, -2.0)), "the parent's origin");
    assert_eq!(app.world().get::<ChildOf>(inner_parent).map(ChildOf::parent), Some(parent));
    let t = app.world().get::<Transform>(inner_parent).unwrap();
    assert_eq!((t.translation, t.rotation, t.scale), (local.translation, rot, Vec3::ONE));
    assert_eq!(inner_local, Transform::from_scale(local.scale), "scale stays on the visuals");

    let (n, parent) = spawn(&mut app, &hook, &unbound, local);
    assert_eq!(n, 1);
    assert_eq!(recorder.0.lock().unwrap()[1].0, parent, "an unbound static spawns as before");

    residency(&mut app, &bound, true);
    residency(&mut app, &unbound, true);
    let furniture = app.world().resource::<Furniture>();
    assert_eq!(furniture.len(), 1);
    let piece = furniture.get(BOUND).expect("the bound chair is listed");
    assert_eq!(piece.cell, cell());
    assert_eq!(piece.placement.id, BOUND);
    assert_eq!(piece.class, Some(RecordId::new("chair")));
    residency(&mut app, &bound, false);
    assert!(app.world().resource::<Furniture>().is_empty(), "unlisted when it leaves R0");
}

/// A save from before homes were kept: a chair a use left out belongs where the world has it, a chair carried off where it
/// was put, and a home that is stored stays.
#[test]
fn a_chair_moved_before_homes_were_kept_belongs_where_it_is_authored() {
    let home = WorldTransform { pos: WorldPos::from_f64(DVec3::new(10.0, 1.0, -4.0)), rotation: Quat::from_rotation_y(0.4), scale: Vec3::ONE };
    let out = WorldTransform { pos: home.pos.offset(home.rotation * Vec3::new(0.0, 0.0, -0.6)), ..home };
    let carried = WorldTransform { rotation: Quat::from_rotation_y(2.0), ..out };
    for (now, known, want) in [(out, None, Some(home)), (carried, None, None), (out, Some(out), Some(out))] {
        let mut app = app();
        let mut chair = placement(BOUND, BOUND_RECORD, home.pos.to_f64(), home.rotation);
        app.init_resource::<AuthoredPoses>().init_resource::<WorldOverlay>();
        let world = app.world();
        world.resource::<AuthoredPoses>().0.write().unwrap().insert(BOUND, home);
        let overlay = world.resource::<WorldOverlay>();
        overlay.0.write().unwrap().move_to(&chair.placement, &Location::new(WorldspaceId::new("test"), now.pos), now.rotation);
        if let Some(known) = known {
            home::store(overlay, BOUND, &known);
        }
        chair.placement.transform = now;
        residency(&mut app, &chair, true);
        assert_eq!(home::stored(app.world().resource::<WorldOverlay>(), BOUND), want, "{now:?}");
    }
}

#[test]
fn a_rested_piece_is_reindexed_where_it_stands() {
    let mut app = app();
    let bound = placement(BOUND, BOUND_RECORD, DVec3::new(10.0, 1.0, -4.0), Quat::IDENTITY);
    residency(&mut app, &bound, true);
    tick(&mut app, 1);
    let moved = WorldTransform { pos: WorldPos::from_f64(DVec3::new(10.0, 1.0, -4.4)), rotation: Quat::from_rotation_y(0.1), scale: Vec3::ONE };
    app.world_mut().write_message(FurnitureRested { placement: BOUND, pose: moved });
    tick(&mut app, 1);
    set_sit(&mut app, false);
    app.update();
    tick(&mut app, 1);
    set_sit(&mut app, true);
    app.update();
    tick(&mut app, 1);
    let index = &app.world().resource::<Seen>().index;
    let last = index.iter().rev().find_map(|c| match c {
        IndexChange::Insert { placement, object, .. } if *placement == BOUND => Some(*object),
        _ => None,
    });
    assert_eq!(last, Some(frame_of(&moved)), "{index:?}");
}
