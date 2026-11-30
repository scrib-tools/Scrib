//! Headless: a resident cell's `texture.demand` drives the streamer through the scene's frame.

use std::time::{Duration, Instant};

use bevy_app::{App, PostUpdate, TaskPoolPlugin};
use bevy_asset::{AssetApp, AssetPlugin, AssetServer, Assets, Handle};
use bevy_camera::{Camera, PerspectiveProjection, Projection};
use bevy_image::{CompressedImageFormatSupport, CompressedImageFormats, Image};
use bevy_mesh::Mesh;
use bevy_pbr::StandardMaterial;
use bevy::time::TimePlugin;
use bevy_transform::components::{GlobalTransform, Transform};
use sf_scene::demand::{DemandCluster, DemandTexture};
use sf_scene::Sphere as DemandSphere;
use sf_texture_bevy::{ImageRebindPlugin, TextureCapPlugin, TextureStreamPlugin, TextureStreamSystems};

use super::*;
use crate::residency::SpaceState;

const SIDE: u32 = 1024;

fn app(dir: &std::path::Path) -> App {
    let mut app = App::new();
    app.add_plugins((
        TaskPoolPlugin::default(),
        TimePlugin,
        AssetPlugin { file_path: dir.to_string_lossy().into_owned(), ..AssetPlugin::default() },
    ));
    app.init_asset::<Image>().init_asset::<Mesh>().init_asset::<StandardMaterial>().init_asset::<DemandAsset>();
    app.insert_resource(CompressedImageFormatSupport(CompressedImageFormats::BC));
    app.add_plugins((
        TextureCapPlugin { cap: None, stream_floor_px: Some(256) },
        ImageRebindPlugin::<StandardMaterial>::default(),
        TextureStreamPlugin::<StandardMaterial>::default(),
    ));
    app.init_resource::<SceneSpaces>()
        .init_resource::<SceneDemand>()
        .add_systems(PostUpdate, want_scene_demand.in_set(TextureStreamSystems::Wanted));
    app.finish();
    app.cleanup();
    app
}

fn pump(app: &mut App, until: impl Fn(&mut App) -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(20) {
        app.update();
        if until(app) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    false
}

/// The camera at `eye` looking at `target`, its frustum computed as Bevy's `update_frusta` does.
fn place(app: &mut App, camera: Entity, eye: Vec3, target: Vec3) {
    let transform = GlobalTransform::from(Transform::from_translation(eye).looking_at(target, Vec3::Z));
    let frustum = Projection::Perspective(PerspectiveProjection::default()).compute_frustum(&transform);
    app.world_mut().entity_mut(camera).insert((transform, frustum));
}

#[test]
fn a_cluster_in_view_promotes_its_texture_and_one_behind_wants_nothing() {
    let dir = std::env::temp_dir().join(format!("sf_scene_texture_demand_{}", std::process::id()));
    std::fs::create_dir_all(dir.join("textures")).unwrap();
    std::fs::write(dir.join("textures/chart.ktx2"), stream::chart::level_chart(SIDE, true, [128, 128, 128])).unwrap();
    let mut app = app(&dir);

    // One cell, origin (1, 0, 0), in a space whose frame is (0, 0, 0): the cluster sits one cell
    // east of the render origin, 2 m round, its texture at 0.25 UV/m (a 4 m tile).
    let ws = WorldspaceId::new("test");
    let origin_cell = IVec3::new(1, 0, 0);
    let local = Vec3::new(10.0, 0.0, 10.0);
    let centre = sf_scene::cell_offset(origin_cell, WorldPos::new(IVec3::ZERO, Vec3::ZERO)) + local;
    let cell = CellDemand {
        origin_cell,
        clusters: vec![DemandCluster {
            sphere: DemandSphere { center: local, radius: 2.0 },
            textures: vec![DemandTexture { id: texture_id("textures/chart.dds"), rho: Some(0.25) }],
        }],
    };
    let demand = app.world_mut().resource_mut::<Assets<DemandAsset>>().add(DemandAsset(cell));
    app.world_mut().resource_mut::<SceneSpaces>().0.insert(ws.clone(), SpaceState::new(sf_scene::SpaceConfig::default(), IVec3::ZERO));
    app.world_mut().resource_mut::<SceneDemand>().cells.insert((ws, origin_cell), demand);

    let image: Handle<Image> = app.world().resource::<AssetServer>().load("textures/chart.ktx2");
    let id = image.id();
    let camera = app.world_mut().spawn((Camera::default(), Projection::Perspective(PerspectiveProjection::default()))).id();
    // 3 m above the cluster, looking away from it (up).
    place(&mut app, camera, centre + Vec3::Y * 3.0, centre + Vec3::Y * 10.0);
    assert!(
        pump(&mut app, |app| app.world().resource::<TextureStreamer>().handle(id).is_some()),
        "the image loads and is tracked"
    );
    for _ in 0..30 {
        app.update();
    }
    assert_eq!(app.world().resource::<SceneDemand>().images_of(texture_id("textures/chart")), [id], "matched by stem");
    assert_eq!(app.world().resource::<TextureStreamer>().resident_level(id), Some(2), "behind the camera: the floor");

    // Looking at it: level 0 (1024 texels over a 4 m tile, 1 m from the sphere).
    place(&mut app, camera, centre + Vec3::Y * 3.0, centre);
    assert!(
        pump(&mut app, |app| app.world().resource::<TextureStreamer>().resident_level(id) == Some(0)),
        "promoted to level 0"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
