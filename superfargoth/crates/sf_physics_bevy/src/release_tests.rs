//! What a place that was left gives back: its physics world, and the collision meshes nothing uses.

use std::sync::Arc;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::{Affine3A, IVec3, Vec3};
use sf_controller::{CollisionBuilder, StaticShape, SurfaceId};
use sf_coords::{WorldPos, WorldTransform};
use sf_physics::{BodyDesc, Layer, ShapeRef};
use sf_tunables::{SetBy, Value};
use sf_tunables_bevy::Tunables;
use sf_vfs::VfsPath;
use sf_world::{IndexedPlacement, Placement, PlacementClass, PlacementFlags, PlacementId, RecordRef, WorldspaceId};
use sf_world_bevy::{ActivateCx, ActiveWorldspace, PlacementSpawner, SpawnCx, WorldspaceRegistry};

use crate::stream::UNUSED_TRIANGLES;
use crate::{Physics, PhysicsHook, PhysicsPlugin, PhysicsShapeSource, PhysicsStreaming};

fn app(ws: &WorldspaceId) -> App {
    bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::new);
    let mut app = App::new();
    app.add_plugins((bevy_time::TimePlugin, PhysicsPlugin::default()))
        .init_resource::<WorldspaceRegistry>()
        .insert_resource(ActiveWorldspace(Some(ws.clone())));
    app
}

fn slab(ws: &WorldspaceId, app: &mut App) -> sf_physics::BodyId {
    let desc = BodyDesc::fixed(WorldTransform::IDENTITY, ShapeRef::Box(Vec3::ONE), Layer::STATIC);
    app.world_mut().resource_mut::<Physics>().insert(ws, &desc)
}

#[test]
fn the_world_of_a_place_that_streamed_out_goes_and_its_ids_stay_dead() {
    let (road, hall) = (WorldspaceId::new("road"), WorldspaceId::new("hall"));
    let mut app = app(&road);
    slab(&road, &mut app);
    let mut old = Vec::new();
    for _ in 0..50 {
        let id = slab(&hall, &mut app);
        app.update();
        let mut physics = app.world_mut().resource_mut::<Physics>();
        assert_eq!(physics.worlds.len(), 2, "a world with a body stays");
        let w = physics.world_mut(&hall).unwrap();
        assert!(old.iter().all(|&o| !w.contains(o)), "an id of an earlier visit names a body of this one");
        assert!(w.remove(id));
        old.push(id);
        app.update();
        assert_eq!(app.world().resource::<Physics>().worlds.len(), 1, "the empty world of the hall is gone");
    }
}

#[test]
fn the_empty_world_of_a_place_still_loaded_stays() {
    let (road, hall) = (WorldspaceId::new("road"), WorldspaceId::new("hall"));
    let mut app = app(&road);
    WorldspaceRegistry::ensure_in(app.world_mut(), &hall);
    let id = slab(&hall, &mut app);
    slab(&road, &mut app);
    app.world_mut().resource_mut::<Physics>().world_mut(&hall).unwrap().remove(id);
    app.update();
    assert_eq!(app.world().resource::<Physics>().worlds.len(), 2);
}

struct Nothing;
impl PlacementSpawner for Nothing {
    fn spawn(&self, _: &mut World, _: &SpawnCx<'_>, _: &IndexedPlacement) -> u32 {
        0
    }
}

/// Two triangles.
fn floor() -> Arc<StaticShape> {
    let mut b = CollisionBuilder::new(1e-3);
    let p = [[-5.0, 0.0, -5.0], [5.0, 0.0, -5.0], [5.0, 0.0, 5.0], [-5.0, 0.0, 5.0]];
    b.add(&p, &[0, 2, 1, 0, 3, 2], Affine3A::IDENTITY, SurfaceId::DEFAULT);
    Arc::new(StaticShape::new(&b.finish()).expect("floor mesh"))
}

/// Walks past `n` models, each in for a moment, and says what is held after: meshes, unused triangles.
fn walk_past(n: u32, kept: Option<u32>) -> (usize, usize) {
    let ws = WorldspaceId::new("road");
    let mut app = app(&ws);
    app.insert_resource(PhysicsShapeSource(Arc::new(|_: &str| Some(floor()))));
    if let Some(kept) = kept {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let id = t.id_of(&UNUSED_TRIANGLES).unwrap().untyped();
        t.0.set_by(id, Value::Int(i64::from(kept)), SetBy::Console).expect("a budget");
    }
    let cell_entity = app.world_mut().spawn_empty().id();
    let hook = PhysicsHook { inner: Arc::new(Nothing), statics: true };
    let cx = ActivateCx { worldspace: &ws, cell: IVec3::ZERO, cell_entity, discard: false };
    for i in 0..n {
        let id = PlacementId(u128::from(i) + 1);
        let placement = Placement {
            id,
            base: RecordRef::new("thing", "slab"),
            model: Some(VfsPath::new(&format!("slab{i}.mdl")).unwrap()),
            transform: WorldTransform::from_pos(WorldPos::ORIGIN),
            class: PlacementClass::Static,
            flags: PlacementFlags::empty(),
        };
        let p = IndexedPlacement { placement, radius: 7.1 };
        hook.activate(app.world_mut(), &cx, &p);
        for frame in 0.. {
            app.update();
            if app.world().resource::<PhysicsStreaming>().body(&ws, id).is_some() {
                break;
            }
            assert!(frame < 500, "never inserted");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        hook.deactivate(app.world_mut(), &cx, &p);
        app.update();
    }
    app.world().resource::<PhysicsStreaming>().shape_counts()
}

#[test]
fn collision_meshes_nobody_uses_stay_under_the_budget() {
    assert_eq!(walk_past(12, Some(8)), (4, 8), "four slabs of two triangles");
    assert_eq!(walk_past(12, Some(0)), (0, 0));
    assert_eq!(walk_past(12, None), (12, 24), "far under the default");
}
