//! Headless streamer test: a real KTX2 on disk loads at its floor, a near draw promotes it (the
//! image is replaced by the full chain and one GPU job copies the floor levels and uploads the two
//! new ones), and moving away demotes it after the hysteresis window. No GPU: the render-world half
//! is absent, so the jobs stay in the main world for inspection.

use std::time::{Duration, Instant};

use bevy_app::{App, TaskPoolPlugin};
use bevy_asset::{AssetApp, AssetPlugin, AssetServer, Assets, Handle};
use bevy_camera::visibility::ViewVisibility;
use bevy_camera::{Camera, PerspectiveProjection, Projection};
use bevy_image::{CompressedImageFormatSupport, CompressedImageFormats, Image};
use bevy_mesh::{Indices, Mesh, Mesh3d, PrimitiveTopology};
use bevy_pbr::{MeshMaterial3d, StandardMaterial};
use bevy_time::TimePlugin;
use bevy_transform::components::{GlobalTransform, Transform};

use super::*;
use crate::{ImageRebindPlugin, TextureCapPlugin};

const SIDE: u32 = 1024;

/// A `side` m square in the XZ plane mapped to the whole UV square.
fn quad(side: f32) -> Mesh {
    let h = side / 2.0;
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[-h, 0.0, -h], [h, 0.0, -h], [h, 0.0, h], [-h, 0.0, h]])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]])
        .with_inserted_indices(Indices::U32(vec![0, 2, 1, 0, 3, 2]))
}

fn app(dir: &std::path::Path) -> App {
    let mut app = App::new();
    app.add_plugins((
        TaskPoolPlugin::default(),
        TimePlugin,
        AssetPlugin { file_path: dir.to_string_lossy().into_owned(), ..AssetPlugin::default() },
    ));
    app.init_asset::<Image>().init_asset::<Mesh>().init_asset::<StandardMaterial>();
    app.insert_resource(CompressedImageFormatSupport(CompressedImageFormats::BC));
    app.add_plugins((
        TextureCapPlugin { cap: None, stream_floor_px: Some(256) },
        ImageRebindPlugin::<StandardMaterial>::default(),
        TextureStreamPlugin::<StandardMaterial>::default(),
    ));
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

#[test]
fn a_near_draw_promotes_from_the_floor_and_moving_away_demotes() {
    let dir = std::env::temp_dir().join(format!("sf_texture_stream_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("chart.ktx2"), stream::chart::level_chart(SIDE, true, [128, 128, 128])).unwrap();
    let mut app = app(&dir);

    let image: Handle<Image> = app.world().resource::<AssetServer>().load("chart.ktx2");
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(quad(4.0));
    let material = app
        .world_mut()
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial { base_color_texture: Some(image.clone()), ..StandardMaterial::default() });
    app.world_mut().spawn((Mesh3d(mesh), MeshMaterial3d(material), GlobalTransform::from(Transform::from_xyz(0.0, 0.0, 0.0))));
    let camera = app
        .world_mut()
        .spawn((
            Camera::default(),
            Projection::Perspective(PerspectiveProjection::default()),
            GlobalTransform::from(Transform::from_xyz(0.0, 3.0, 0.0).looking_at(bevy_math::Vec3::ZERO, bevy_math::Vec3::Z)),
        ))
        .id();

    // Floor first: 1024² with a 256 floor loads levels 2.. (9 levels of 256²).
    let id = image.id();
    assert!(
        pump(&mut app, |app| app.world().resource::<TextureStreamer>().handle(id).is_some()),
        "the image loads and is tracked"
    );
    {
        let img = app.world().resource::<Assets<Image>>().get(id).unwrap();
        assert_eq!((img.texture_descriptor.size.width, img.texture_descriptor.mip_level_count), (256, 9), "floor load");
        assert!(img.texture_descriptor.usage.contains(TextureUsages::COPY_SRC));
        assert_eq!(app.world().resource::<StreamCatalog>().len(), 1);
    }

    // The camera 3 m above a 4 m plane (bound radius 2.83 m) wants level 0: one read, one change.
    assert!(
        pump(&mut app, |app| app.world().resource::<TextureStreamer>().resident_level(id) == Some(0)),
        "promoted to level 0"
    );
    let img = app.world().resource::<Assets<Image>>().get(id).unwrap();
    assert_eq!((img.texture_descriptor.size.width, img.texture_descriptor.mip_level_count), (SIDE, 11));
    assert!(img.data.is_none(), "the replacement carries no CPU copy");
    let jobs = std::mem::take(&mut app.world_mut().resource_mut::<StreamGpuJobs>().0);
    assert_eq!(jobs.len(), 1);
    let job = &jobs[0];
    assert_eq!((job.change.old_first, job.change.new_first), (2, 0));
    assert_eq!(job.upload.iter().map(|l| l.level).collect::<Vec<_>>(), vec![0, 1], "only the new levels upload");
    assert_eq!(job.change.level_copies(SIDE, SIDE).len(), 9, "the floor's 9 levels are copied on the GPU");
    let c = app.world().resource::<TextureStreamer>().registry.counters();
    assert_eq!((c.promotions, c.uploaded_bytes), (1, (256 * 256 + 128 * 128) * 8));

    // Far away it wants its floor; it drops back only after the hysteresis window.
    *app.world_mut().get_mut::<GlobalTransform>(camera).unwrap() = GlobalTransform::from(Transform::from_xyz(0.0, 3000.0, 0.0));
    for _ in 0..60 {
        app.update();
    }
    assert_eq!(app.world().resource::<TextureStreamer>().resident_level(id), Some(0), "inside the window");
    assert!(
        pump(&mut app, |app| app.world().resource::<TextureStreamer>().resident_level(id) == Some(2)),
        "demoted to the floor"
    );
    let img = app.world().resource::<Assets<Image>>().get(id).unwrap();
    assert_eq!((img.texture_descriptor.size.width, img.texture_descriptor.mip_level_count), (256, 9));
    let jobs = &app.world().resource::<StreamGpuJobs>().0;
    assert_eq!(jobs.len(), 1);
    assert!(jobs[0].upload.is_empty(), "a demotion uploads nothing");
    let line = app.world().resource::<TextureStreamer>().line(0.0);
    assert!(line.contains("promotions=1 demotions=1"), "{line}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// With Bevy's camera and visibility plugins running (as in the game), a drawn mesh's
/// `ViewVisibility` is reset and set again every frame: the wanted pass must read it after
/// `CheckVisibility`, or every draw looks hidden and nothing ever promotes (TX-3, 2026-11-30: the
/// lab's panels stayed at their floor).
#[test]
fn a_near_draw_promotes_with_bevy_visibility_running() {
    let dir = std::env::temp_dir().join(format!("sf_texture_stream_vis_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("chart.ktx2"), stream::chart::level_chart(SIDE, true, [128, 128, 128])).unwrap();
    let mut app = App::new();
    app.add_plugins((
        TaskPoolPlugin::default(),
        TimePlugin,
        AssetPlugin { file_path: dir.to_string_lossy().into_owned(), ..AssetPlugin::default() },
        bevy_transform::TransformPlugin,
    ));
    app.init_asset::<Image>().init_asset::<Mesh>().init_asset::<StandardMaterial>();
    app.init_asset::<bevy_mesh::skinning::SkinnedMeshInverseBindposes>();
    app.add_plugins(bevy_camera::CameraPlugin);
    app.insert_resource(CompressedImageFormatSupport(CompressedImageFormats::BC));
    app.add_plugins((
        TextureCapPlugin { cap: None, stream_floor_px: Some(256) },
        ImageRebindPlugin::<StandardMaterial>::default(),
        TextureStreamPlugin::<StandardMaterial>::default(),
    ));
    app.finish();
    app.cleanup();

    let image: Handle<Image> = app.world().resource::<AssetServer>().load("chart.ktx2");
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(quad(4.0));
    let material = app
        .world_mut()
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial { base_color_texture: Some(image.clone()), ..StandardMaterial::default() });
    let panel = app.world_mut().spawn((Mesh3d(mesh), MeshMaterial3d(material), Transform::default())).id();
    app.world_mut().spawn((
        Camera::default(),
        Projection::Perspective(PerspectiveProjection::default()),
        Transform::from_xyz(0.0, 3.0, 0.0).looking_at(bevy_math::Vec3::ZERO, bevy_math::Vec3::Z),
    ));

    let id = image.id();
    let promoted = pump(&mut app, |app| app.world().resource::<TextureStreamer>().resident_level(id) == Some(0));
    let seen = app.world().get::<ViewVisibility>(panel).is_some_and(|v| v.get());
    assert!(seen, "the panel is in the camera's view (visibility ran)");
    assert!(promoted, "a visible near draw promotes to level 0 with Bevy's visibility running");
    let _ = std::fs::remove_dir_all(&dir);
}
