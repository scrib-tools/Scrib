//! A made-up level with a tub on a roof, a gutter and a bell under water.

use bevy_app::App;
use bevy_asset::Assets;
use bevy_camera::visibility::RenderLayers;
use bevy_ecs::prelude::*;
use bevy_math::{DVec3, IVec3};
use bevy_mesh::Mesh;
use bevy_time::TimePlugin;
use bevy_transform::components::Transform;
use sf_coords::WorldPos;
use sf_level::Level;
use sf_tunables_bevy::sf_tunables::SetBy;
use sf_tunables_bevy::{SetTunable, TunablesPlugin};
use sf_water::{WaterQuery, WaterSample, WaterWorld};
use sf_water_bevy::{WaterLook, WaterMeshSurface};
use sf_world::WorldspaceId;
use sf_world_bevy::{ActiveWorldspace, WorldspaceRegistry};

use crate::volumes::{self, VolumeSurface};
use crate::{Pools, Water, WaterOrigin};

const YARD: &str = r#"(name: "yard", cameras: [(name: "c", eye: (0, 5, 9), target: (0, 0, 0))],
    objects: [(shape: Ground(size: (300, 60)), at: (0, -20, 0))],
    volumes: [
        (name: "tub", shape: Box(size: (4, 2, 4)), at: (0, 10, 0)),
        (name: "gutter", shape: Slope(width: 2, run: 10, rise: 5, depth: 1), at: (20, 0, 0), yaw: 90, current: (0, 0, 2)),
        (name: "lake", shape: Box(size: (20, 10, 20)), at: (100, -10, 0)),
        (name: "torn", shape: Mesh(points: [(0, 0, 0), (1, 0, 0), (0, 0, 1)], triangles: [(0, 1, 2)]), at: (0, 50, 0)),
    ],
    dry: [(name: "bell", shape: Pipe(radius: 1.5, length: 6), at: (100, -6, 0))])"#;

fn yard() -> WorldspaceId {
    WorldspaceId::new("yard")
}

fn app() -> App {
    let level = Level::parse(YARD).expect("it is read");
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin)).insert_resource(ActiveWorldspace(Some(yard()))).init_resource::<WorldspaceRegistry>().insert_resource(Assets::<Mesh>::default());
    WorldspaceRegistry::ensure_in(app.world_mut(), &yard());
    crate::add(&mut app, WaterWorld::new(), Pools::default());
    volumes::add(&mut app, &level, &yard(), WaterLook::default());
    app.update();
    app.update();
    app
}

fn at(app: &App, x: f64, y: f64, z: f64) -> Option<WaterSample> {
    app.world().resource::<Water>().world.sample(&yard(), WorldPos::from_f64(DVec3::new(x, y, z)))
}

fn surfaces(app: &mut App) -> Vec<(Transform, WaterMeshSurface)> {
    app.world_mut().query_filtered::<(&Transform, &WaterMeshSurface, &RenderLayers), With<VolumeSurface>>().iter(app.world()).map(|(t, s, _)| (*t, s.clone())).collect()
}

#[test]
fn the_level_s_shapes_are_its_water_and_are_drawn() {
    let mut app = app();
    let tub = at(&app, 0.0, 11.0, 0.0).expect("in the tub");
    assert!((tub.height - 12.0).abs() < 1e-3 && (tub.depth - 2.0).abs() < 1e-3, "{tub:?}");
    // Yaw 90 turns the raised end west; the water runs east, down.
    let gutter = at(&app, 20.0, 2.0, 0.0).expect("in the gutter");
    assert!((gutter.height - 2.5).abs() < 1e-3 && gutter.velocity.x > 1.99 && gutter.normal.x > 0.4, "{gutter:?}");
    assert!(at(&app, 100.0, -3.0, 0.0).is_some() && at(&app, 100.0, -6.0, 2.5).is_none(), "dry in the bell only");
    assert!(at(&app, 0.0, 50.0, 0.0).is_none(), "what does not close is left out");
    let drawn = surfaces(&mut app);
    assert_eq!(drawn.len(), 3);
    assert_eq!(drawn.iter().filter(|(_, s)| s.levels.is_some()).count(), 1, "only the gutter slopes");
    let meshes = app.world().resource::<Assets<Mesh>>();
    for (_, s) in &drawn {
        assert_eq!(meshes.get(&s.mesh).expect("its mesh").count_vertices(), 6, "the top and nothing else");
    }
}

#[test]
fn the_switch_takes_them_away_and_brings_them_back() {
    let mut app = app();
    for on in [false, true] {
        app.world_mut().write_message(SetTunable::new("water.volume.enabled", if on { "true" } else { "false" }, SetBy::Console));
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(surfaces(&mut app).len(), if on { 3 } else { 0 });
        assert_eq!(at(&app, 0.0, 11.0, 0.0).is_some(), on);
        assert!(at(&app, 100.0, -6.0, 0.0).is_none(), "no lake, or the bell in it");
    }
}

#[test]
fn they_come_again_with_a_new_water_and_keep_their_place_when_the_origin_moves() {
    let mut app = app();
    app.world_mut().resource_mut::<Water>().world = WaterWorld::new();
    app.insert_resource(WaterOrigin(IVec3::new(0, 1, 0)));
    app.update();
    assert!(at(&app, 0.0, 11.0, 0.0).is_some());
    assert!(surfaces(&mut app).iter().any(|(t, _)| (t.translation.y - (11.0 - sf_coords::GRID_CELL)).abs() < 1e-3));
    app.insert_resource(ActiveWorldspace(Some(WorldspaceId::new("elsewhere"))));
    app.update();
    app.update();
    assert!(surfaces(&mut app).is_empty());
}
