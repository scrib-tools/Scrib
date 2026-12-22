//! The far forest on a real device, through the whole app without a window: the ground's pipelines compile with the
//! canopy in the main pass and the prepass, nothing raises a render error, and the picture's numbers
//! (`TerrainDebug::probe_albedo`: the surface's albedo, unlit) are the trees' where trees stand and the ground's in a
//! clearing. The near trees' batches draw their trunks and crowns where trees stand, and nothing in a clearing.
//!
//! `cargo test -p sf_bigworld_bevy --lib tests_gpu -- --ignored --nocapture`: needs a GPU adapter, opens no window.

use std::sync::Arc;

use bevy::camera::{Hdr, RenderTarget};
use bevy::core_pipeline::prepass::{DepthPrepass, NormalPrepass};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::math::DVec2;
use bevy::prelude::*;
use bevy::render::batching::gpu_preprocessing::GpuPreprocessingSupport;
use bevy::render::error_handler::RenderErrorHandler;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{CachedPipelineState, PipelineCache, PipelineDescriptor, TextureFormat, TextureUsages};
use bevy::render::view::Msaa;
use bevy::render::{RenderApp, RenderPlugin};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use sf_terrain_bevy::{CanopyLayer, TerrainCamera, TerrainDebug, TerrainPlugin, TerrainStats, TerrainWorld};
use sf_tunables_bevy::sf_tunables::SetBy;
use sf_tunables_bevy::{SetTunable, TunablesPlugin};

use crate::{CanopyForest, CanopyPlugin, CanopyStats, NearTreesPlugin, NearTreesSettings, NearTreesStats};

#[path = "tests_land.rs"]
mod world;
use world::{GRASS, Land, MEADOW, Woods};

/// Pixels of a side of the picture (rows of 1024 bytes, without padding).
const SIDE: u32 = 128;

/// The camera's field of view, radians.
const FOV: f32 = 0.8;

type Picture = Vec<[f32; 4]>;

#[derive(Resource, Default)]
struct Pixels(Vec<u8>);

fn half(bits: u16) -> f32 {
    let sign = if bits & 0x8000 == 0 { 1.0 } else { -1.0 };
    let frac = f32::from(bits & 0x3ff);
    sign * match i32::from((bits >> 10) & 0x1f) {
        0 => frac * 2f32.powi(-24),
        31 => f32::NAN,
        e => (1.0 + frac / 1024.0) * 2f32.powi(e - 15),
    }
}

/// The app over `land` with its trees, seen from `eye`; the far forest is still off.
fn app(land: Land, density_per_ha: f32, eye: Vec3, at: Vec3) -> App {
    let land = Arc::new(land);
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
            .disable::<WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins((TunablesPlugin, TerrainPlugin::default(), CanopyPlugin, NearTreesPlugin))
    .insert_resource(RenderErrorHandler(|error, _, _| panic!("render error: {error:?}")))
    .insert_resource(TerrainWorld::new(land.clone()))
    .insert_resource(CanopyForest { source: Arc::new(Woods { land, density_per_ha }), species: Woods::species() })
    .insert_resource(TerrainDebug { probe_albedo: true, ..default() })
    .init_resource::<Pixels>();
    app.finish();
    app.cleanup();
    let mut image = Image::new_target_texture(SIDE, SIDE, TextureFormat::Rgba16Float, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let image = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    let sun = DirectionalLight { shadow_maps_enabled: true, ..default() };
    app.world_mut().spawn((sun, Transform::from_xyz(1.0, 2.0, 1.0).looking_at(Vec3::ZERO, Vec3::Y)));
    app.world_mut().spawn((
        (Camera3d::default(), RenderTarget::Image(image.clone().into()), Hdr, Msaa::Off, Tonemapping::None, DebandDither::Disabled),
        (DepthPrepass, NormalPrepass, TerrainCamera),
        Projection::Perspective(PerspectiveProjection { fov: FOV, near: 0.1, far: 60_000.0, ..default() }),
        Transform::from_translation(eye).looking_at(at, Vec3::Y),
        Camera { clear_color: ClearColorConfig::Custom(Color::linear_rgb(9.0, 9.0, 9.0)), ..default() },
    ));
    app.world_mut()
        .spawn(Readback::texture(image))
        .observe(|read: On<ReadbackComplete>, mut pixels: ResMut<Pixels>| pixels.0.clone_from(&read.data));
    // No darkening and no tint: the drawn albedo is then exactly the measured one.
    for (name, value) in [("bigworld.canopy.shade", "0"), ("bigworld.canopy.tint", "0")] {
        set(&mut app, name, value);
    }
    // A whole clipmap of tiles must not take a thousand frames of a software device.
    set(&mut app, "bigworld.canopy.tiles_per_frame", "256");
    set(&mut app, "bigworld.canopy.tiles_in_flight", "512");
    app
}

fn set(app: &mut App, name: &str, value: &str) {
    app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
}

/// Runs until the ground and the forest are loaded, no pipeline waits and the picture is of that; every pipeline must
/// have compiled.
fn picture(app: &mut App, canopy: bool) -> Picture {
    set(app, "bigworld.canopy.enabled", if canopy { "true" } else { "false" });
    let mut still = 0;
    for frame in 0..4000 {
        app.update();
        let world = app.world();
        let ground = world.resource::<TerrainStats>();
        let ready = frame > 5
            && ground.height_levels > 0
            && ground.loads_in_flight == 0
            && ground.upload_bytes == 0
            && world.resource::<CanopyLayer>().enabled == canopy
            && (!canopy || world.resource::<CanopyStats>().complete)
            && (!world.resource::<NearTreesSettings>().enabled || world.resource::<NearTreesStats>().complete)
            && app.sub_app(RenderApp).world().resource::<PipelineCache>().waiting_pipelines().next().is_none();
        still = if ready { still + 1 } else { 0 };
        if still > 6 {
            for p in app.sub_app(RenderApp).world().resource::<PipelineCache>().pipelines() {
                assert!(!matches!(p.state, CachedPipelineState::Err(_)), "a pipeline failed: {:?}", p.state);
            }
            println!("canopy {canopy}: {} frames, {:?}, {:?}", frame + 1, ground_line(app), app.world().resource::<CanopyStats>());
            let bytes = &app.world().resource::<Pixels>().0;
            assert_eq!(bytes.len(), (SIDE * SIDE * 8) as usize);
            return bytes
                .as_chunks::<8>()
                .0
                .iter()
                .map(|t| [0, 2, 4, 6].map(|i| half(u16::from_le_bytes([t[i], t[i + 1]]))))
                .collect();
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("never settled: {} {:?}", ground_line(app), app.world().resource::<CanopyStats>());
}

fn ground_line(app: &App) -> String {
    let s = app.world().resource::<TerrainStats>();
    format!("{} patches, {} tiles, {} loading, {} height levels", s.patches, s.resident_tiles, s.loads_in_flight, s.height_levels)
}

/// The ground's render pipelines that have the canopy compiled in: (main pass, prepass).
fn canopy_pipelines(app: &App) -> (usize, usize) {
    let (mut main, mut pre) = (0, 0);
    for p in app.sub_app(RenderApp).world().resource::<PipelineCache>().pipelines() {
        let PipelineDescriptor::RenderPipelineDescriptor(d) = &p.descriptor else { continue };
        let has = |name: &'static str| d.vertex.shader_defs.iter().any(|def| *def == name.into());
        if has("CANOPY") {
            if has("PREPASS_PIPELINE") { pre += 1 } else { main += 1 }
        }
    }
    (main, pre)
}

/// The ground's own colour: within the terrain's large-scale variation of it.
fn near(a: [f32; 4], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 0.25 * b)
}

/// Where the pixel's ray meets the level ground `y`.
fn hit(eye: Vec3, at: Vec3, x: u32, y: u32, level: f32) -> Option<DVec2> {
    let view = Transform::from_translation(eye).looking_at(at, Vec3::Y);
    #[allow(clippy::cast_precision_loss)]
    let [right, down] = [x, y].map(|p| ((p as f32 + 0.5) / SIDE as f32 * 2.0 - 1.0) * (0.5 * FOV).tan());
    let ray = view.rotation * Vec3::new(right, -down, -1.0);
    let far = (level - eye.y) / ray.y;
    (far > 0.0).then(|| (eye + ray * far).xz().as_dvec2())
}

#[test]
#[ignore = "needs a GPU adapter"]
fn the_ground_shows_the_trees_colour_where_they_stand_and_its_own_in_a_clearing() {
    // Level ground, so a pixel's place is known; the change-over ends at 1150 m for this picture's height.
    let (eye, at) = (Vec3::new(0.0, 900.0, 0.0), Vec3::new(0.0, 0.0, -3600.0));
    let clearing = (DVec2::new(300.0, -3000.0), 700.0);
    let mut app = app(Land::new(0.0, clearing), 400.0, eye, at);
    let bare = picture(&mut app, false);
    assert_eq!(canopy_pipelines(&app), (0, 0), "off: no canopy code");
    let wooded = picture(&mut app, true);
    let (main, pre) = canopy_pipelines(&app);
    println!("canopy pipelines: {main} main, {pre} prepass; layer {:?}", app.world().resource::<CanopyLayer>().slots);
    assert!(main > 0 && pre > 0);

    let (mut trees, mut open, mut lifted) = (0, 0, 0);
    let mut mean = [0.0_f32; 3];
    for (i, (bare, wooded)) in (0..).zip(bare.iter().zip(&wooded)) {
        let (x, y) = (i % SIDE, i / SIDE);
        // The ray meets the forest somewhere between the ground and the tallest tree.
        let (Some(low), Some(high)) = (hit(eye, at, x, y, 0.0), hit(eye, at, x, y, 40.0)) else { continue };
        let away = low.distance(DVec2::ZERO);
        // Out here a pixel is 100 m long and cells are 128 m wide: the edge of the clearing is that soft.
        let from_clearing = |p: DVec2| p.distance(clearing.0) - clearing.1;
        if !(1600.0..9000.0).contains(&away) {
            continue;
        }
        assert!(bare[0] < 1.0 && wooded[0] < 1.0, "a hole in the ground at ({x}, {y}): {bare:?} {wooded:?}");
        if from_clearing(low).max(from_clearing(high)) < -300.0 {
            open += 1;
            assert!(near(*bare, MEADOW), "the meadow at ({x}, {y}) {low}: {bare:?}");
            let same = bare.iter().zip(wooded).all(|(a, b)| (a - b).abs() < 1e-3);
            assert!(same, "the clearing keeps its colour at ({x}, {y}) {low}: {wooded:?}");
        } else if from_clearing(low).min(from_clearing(high)) > 300.0 {
            trees += 1;
            assert!(near(*bare, GRASS), "the grass at ({x}, {y}) {low}: {bare:?}");
            assert!(wooded[1] < 0.5 * GRASS[1], "no forest at ({x}, {y}) {low}: {wooded:?}");
            for (m, v) in mean.iter_mut().zip(wooded) {
                *m += v;
            }
        } else {
            lifted += 1;
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let mean = mean.map(|m| m / trees as f32);
    // The two species in equal numbers: their colours weighted by crown area (9 m against 7 m wide).
    let share = 81.0 / (81.0 + 49.0);
    let s = Woods::species();
    let want: Vec<f32> = s[0].albedo.iter().zip(s[1].albedo).map(|(a, b)| a * share + b * (1.0 - share)).collect();
    println!("{trees} pixels of forest: mean {mean:?}, trees {want:?}; {open} of clearing, {lifted} at its edge");
    assert!(trees > 2000 && open > 100);
    assert!(mean.iter().zip(&want).all(|(a, b)| (a - b).abs() < 0.08 * b), "{mean:?} is not {want:?}");
}

#[test]
#[ignore = "needs a GPU adapter"]
fn near_trees_show_trunks_and_crowns_where_they_stand_and_nothing_in_a_clearing() {
    // Eye level, looking along the straight edge of a wide clearing: open on the left, trees on the right.
    let clearing = (DVec2::new(-1990.0, 0.0), 2000.0);
    let mut app = app(Land::new(0.0, clearing), 200.0, Vec3::new(0.0, 3.0, 0.0), Vec3::new(0.0, 3.0, -100.0));
    let support = app.sub_app(RenderApp).world().resource::<GpuPreprocessingSupport>();
    assert!(support.is_culling_supported(), "instance batches draw nothing on this adapter");
    let bare = picture(&mut app, false);
    // This small picture's trees then reach 90 to 240 m.
    set(&mut app, "bigworld.mesh.switch_px", "20");
    set(&mut app, "bigworld.mesh.enabled", "true");
    app.update();
    app.update();
    for (_, m) in app.world_mut().resource_mut::<Assets<StandardMaterial>>().iter_mut() {
        m.unlit = true;
    }
    let wooded = picture(&mut app, false);
    let stats = *app.world().resource::<NearTreesStats>();

    let crowns: Vec<[f32; 3]> = Woods::species().iter().map(|s| s.albedo).collect();
    let trunk = app.world().resource::<NearTreesSettings>().trunk_albedo;
    let is = |p: &[f32; 4], c: &[f32; 3]| p.iter().zip(c).all(|(a, b)| (a - b).abs() <= 0.03 * b);
    // [trunks, broad crowns, narrow crowns] left and right of the edge.
    let count = |picture: &Picture| {
        let mut seen = [[0; 3]; 2];
        for (i, p) in (0..).zip(picture) {
            let x = i % SIDE;
            if (50..70).contains(&x) {
                continue;
            }
            for (n, c) in seen[usize::from(x >= 70)].iter_mut().zip([&trunk, &crowns[0], &crowns[1]]) {
                *n += u32::from(is(p, c));
            }
        }
        seen
    };
    println!("{stats:?}; off {:?}, on {:?}", count(&bare), count(&wooded));
    assert!(stats.drawn > 100 && stats.overflow == 0);
    assert_eq!(count(&bare), [[0; 3]; 2], "off: no tree");
    let [open, trees] = count(&wooded);
    assert_eq!(open, [0; 3], "a tree in the clearing");
    assert!(trees[0] > 30 && trees[1] > 300 && trees[2] > 300, "{trees:?}");
}
