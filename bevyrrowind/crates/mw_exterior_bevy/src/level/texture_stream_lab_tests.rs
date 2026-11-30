//! TX-3 is reachable (CONTRIBUTING "A check is proven reachable first"): the level parses, the charts
//! mount as a VFS layer and load through the VFS asset source at their floor into the `StreamCatalog`,
//! the streamer runs and promotes the nearest panel while the farthest stays at its floor, and the
//! lab's keys reach the panels (N) and the budget tunable (B). Headless (no GPU): small charts, the
//! game's loader, rebind and streamer plugins on the game's VFS asset source.

use std::sync::Arc;
use std::time::{Duration, Instant};

use bevy::app::TaskPoolPlugin;
use bevy::asset::io::AssetSourceId;
use bevy::image::{CompressedImageFormatSupport, CompressedImageFormats};
use bevy::time::TimePlugin;
use sf_texture_bevy::{ImageRebindPlugin, StreamCatalog, TextureCapPlugin, TextureStreamPlugin};
use sf_vfs::VfsPath;

use super::*;

/// Test charts: 1024² with the game's 256 floor (floor = level 2, 9 levels resident).
const TEST_SIDE: u32 = 1024;
const FLOOR_PX: u32 = 256;

fn app(vfs: Vfs) -> App {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), TimePlugin));
    // The game's default source (`exterior.rs`): the VFS.
    let source = mw_boot_bevy::hot_reload::asset_source(&mut app, Arc::new(vfs));
    app.register_asset_source(AssetSourceId::Default, source);
    app.add_plugins((AssetPlugin::default(), TransformPlugin));
    app.init_asset::<Image>().init_asset::<Mesh>().init_asset::<StandardMaterial>();
    app.insert_resource(CompressedImageFormatSupport(CompressedImageFormats::BC));
    app.add_plugins((
        TextureCapPlugin { cap: None, stream_floor_px: Some(FLOOR_PX) },
        ImageRebindPlugin::<StandardMaterial>::default(),
        TextureStreamPlugin::<StandardMaterial>::default(),
    ));
    app.init_resource::<Lab>().init_resource::<ButtonInput<KeyCode>>().add_message::<SetTunable>().add_systems(Update, keys);
    app.finish();
    app.cleanup();
    app
}

/// The row at the level origin (plain transform: no floating origin here), panels under it.
fn spawn_row(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    server: Res<AssetServer>,
    mut lab: ResMut<Lab>,
) {
    let row = commands.spawn(Transform::default()).id();
    spawn_panels(&mut commands, &mut meshes, &mut materials, &server, &mut lab, row, None);
}

fn pump(app: &mut App, until: impl Fn(&mut App) -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(30) {
        app.update();
        if until(app) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    false
}

fn press(app: &mut App, key: KeyCode) {
    let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    input.release_all();
    input.clear();
    input.press(key);
    app.update();
}

fn resident(app: &App, image: &Handle<Image>) -> Option<u32> {
    app.world().resource::<TextureStreamer>().resident_level(image.id())
}

#[test]
fn the_lab_loads_its_charts_at_the_floor_and_streams_the_nearest_panel_in() {
    let (_, level) = crate::level::find(NAME).expect("the level parses");
    let start = level.cameras.first().expect("a start camera");
    assert!(panel_distance(0) >= 3.0 - 1e-3 && panel_distance(PANELS - 1) <= 200.0 + 1e-3);

    let dir = tempfile::tempdir().unwrap();
    let vfs = mount_side(&Vfs::builder().build(), dir.path(), TEST_SIDE).unwrap();
    assert!(vfs.contains(&VfsPath::new(&chart_path(PANELS - 1, false)).unwrap()), "the charts are a VFS layer");
    let mut app = app(vfs);
    app.world_mut().run_system_cached(spawn_row).unwrap();
    app.world_mut().spawn((
        Camera::default(),
        Projection::Perspective(PerspectiveProjection::default()),
        Transform::from_translation(start.eye).looking_at(start.target, Vec3::Y),
    ));

    // Every chart (both variants) loads at its floor and is tracked.
    let images: Vec<(Handle<Image>, Handle<Image>)> = app.world().resource::<Lab>().images.clone();
    assert_eq!(images.len(), PANELS);
    assert!(
        pump(&mut app, |app| images.iter().all(|(t, n)| resident(app, t).is_some() && resident(app, n).is_some())),
        "all {} charts load and stream",
        2 * PANELS
    );
    assert_eq!(app.world().resource::<StreamCatalog>().len(), 2 * PANELS);
    for (_, neutral) in &images {
        let img = app.world().resource::<Assets<Image>>().get(neutral).unwrap();
        assert_eq!((img.texture_descriptor.size.width, img.texture_descriptor.mip_level_count), (FLOOR_PX, 9), "an undrawn chart stays at its floor");
    }

    // The nearest panel (3 m) streams in to level 0; the farthest (200 m) keeps its floor (level 2).
    let (near, far) = (&images[0].0, &images[PANELS - 1].0);
    assert!(pump(&mut app, |app| resident(app, near) == Some(0)), "the nearest panel promotes");
    assert_eq!(resident(&app, far), Some(2), "the farthest panel stays at its floor");
    assert!(app.world().resource::<TextureStreamer>().registry.counters().promotions >= 1);

    // N shows the neutral charts on every panel.
    press(&mut app, KeyCode::KeyN);
    let neutral: Vec<AssetId<StandardMaterial>> = app.world().resource::<Lab>().neutral.iter().map(Handle::id).collect();
    let mut shown = app.world_mut().query::<(&Panel, &MeshMaterial3d<StandardMaterial>)>();
    assert!(shown.iter(app.world()).all(|(p, m)| m.id() == neutral[p.0]), "N swaps to the neutral charts");

    // B asks for a smaller budget (the levels above the floors get half their room), never under the floors.
    press(&mut app, KeyCode::KeyB);
    let sent: Vec<SetTunable> = app.world_mut().resource_mut::<Messages<SetTunable>>().drain().collect();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].name, texture_stream::BUDGET_MIB.name());
    let mib: u64 = sent[0].value.parse().unwrap();
    let r = &app.world().resource::<TextureStreamer>().registry;
    assert!(mib << 20 >= r.whole_bytes() + r.floor_bytes(), "{mib} MiB keeps the floors");
    assert!(mib << 20 < r.resident_bytes() + (1 << 20), "{mib} MiB is below what is resident");
}
