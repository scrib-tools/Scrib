//! "No texture anywhere" on `level-coast` (owner look 2026-12-20): the coast lab's land drawn by the real terrain
//! material on a GPU, over the real bake's layer arrays and the install's layer surfaces, read back as numbers
//! (`TerrainDebug::probe`: splat share `near`, splat weight sum, sand layer share, Swash sand look weight) at a
//! grass, a beach and a rock point, and at the `mouth` camera's view centre. No image is judged: each probe is one
//! pixel of debug numbers the fragment writes instead of its colour.
//!
//! `cargo test -p mw_exterior_bevy --lib level::coast_lab_probe_tests -- --ignored --nocapture`: needs a GPU adapter,
//! the install and its bake; opens no window.
#![allow(clippy::cast_possible_truncation)] // level metres (f64) to render space (f32)

use std::time::{Duration, Instant};

use bevy::camera::{Hdr, RenderTarget};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::math::DVec2;
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{TextureFormat, TextureUsages};
use bevy::render::view::Msaa;
use bevy::window::ExitCondition;
use sf_terrain_bevy::{GroundWindow, GroundWindowFrame, LAYER_LEVELS, TerrainCamera, TerrainDebug, TerrainLayerShading, TerrainPlugin, TerrainSettings, TerrainStats, TerrainWorld};

const LEVEL: &str = "coast-lab";
/// Pixels of a side of the probe picture (64 x 8 bytes: rows without padding).
const SIDE: u32 = 64;

#[derive(Component, Default)]
struct Pixels(Vec<u8>);

/// Half float to f32 (the probe target is `Rgba16Float`).
fn half(bits: u16) -> f32 {
    let sign = if bits & 0x8000 == 0 { 1.0 } else { -1.0 };
    let exp = i32::from((bits >> 10) & 0x1f);
    let frac = f32::from(bits & 0x3ff);
    sign * match exp {
        0 => frac * 2f32.powi(-24),
        31 => f32::NAN,
        e => (1.0 + frac / 1024.0) * 2f32.powi(e - 15),
    }
}

/// The mean of the 4x4 centre pixels: (near, splat weight sum, sand layer share, sand look weight).
fn centre(data: &[u8]) -> [f32; 4] {
    let mut sum = [0.0f32; 4];
    for y in SIDE / 2 - 2..SIDE / 2 + 2 {
        for x in SIDE / 2 - 2..SIDE / 2 + 2 {
            let i = ((y * SIDE + x) * 8) as usize;
            for (c, s) in sum.iter_mut().enumerate() {
                *s += half(u16::from_le_bytes([data[i + 2 * c], data[i + 2 * c + 1]])) / 16.0;
            }
        }
    }
    sum
}

/// Frames until the terrain's loads are through and the readback holds a picture of the place.
fn settle(app: &mut App, camera: Entity) -> [f32; 4] {
    app.world_mut().get_mut::<Pixels>(camera).unwrap().0.clear();
    let start = Instant::now();
    // Frames since every load was through and every layer level resident.
    let mut steady = 0;
    loop {
        app.update();
        std::thread::sleep(Duration::from_millis(2));
        let stats = app.world().resource::<TerrainStats>();
        let loaded = stats.loads_in_flight == 0 && stats.resident_tiles > 0 && usize::try_from(stats.layer_levels).is_ok_and(|l| l == LAYER_LEVELS);
        steady = if loaded { steady + 1 } else { 0 };
        if steady > 120 && start.elapsed() > Duration::from_secs(3) && !app.world().get::<Pixels>(camera).unwrap().0.is_empty() {
            return centre(&app.world().get::<Pixels>(camera).unwrap().0);
        }
        assert!(start.elapsed() < Duration::from_secs(300), "the terrain never settled: {stats:?}");
    }
}

#[test]
#[ignore = "needs a GPU adapter, the install and its bake"]
fn the_coast_labs_ground_draws_its_layers_and_the_sand_look_only_where_asked() {
    let (Some(bake), Some(vanilla)) = (mw_testkit::bake(), mw_testkit::vanilla()) else { return };
    let level = std::sync::Arc::new(crate::level::find(LEVEL).expect("the coast lab").1);
    let land = level.land.clone().expect("a land");
    let ws = crate::level::worldspace(LEVEL);
    let tiles = crate::level::terrain::provider(&level, &ws, &bake.store, &bake.manifest).expect("a Terrain level has tiles");

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins(TerrainPlugin::default())
    .insert_resource(TerrainWorld::new(tiles))
    // The install's layer surfaces, as the game's `TerrainShadingRecords` gives them.
    .insert_resource(TerrainLayerShading(mw_environment_bevy::terrain_shading::layer_shadings(&vanilla.db)))
    .insert_resource(TerrainDebug { probe: true, ..default() });
    app.finish();
    app.cleanup();
    let sand_look = app.world().resource::<TerrainSettings>().sand_look_enabled;

    let mut image = Image::new_target_texture(SIDE, SIDE, TextureFormat::Rgba16Float, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let image = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    app.world_mut().spawn((DirectionalLight::default(), Transform::from_xyz(1.0, 2.0, 1.0).looking_at(Vec3::ZERO, Vec3::Y)));
    let view = (Camera3d::default(), RenderTarget::Image(image.clone().into()), Hdr, Msaa::Off, Tonemapping::None, DebandDither::Disabled);
    let camera = app.world_mut().spawn((view, TerrainCamera, Transform::default(), Pixels::default())).id();
    let keep = |read: On<ReadbackComplete>, mut pixels: Query<&mut Pixels>| pixels.get_mut(read.entity).unwrap().0.clone_from(&read.data);
    app.world_mut().entity_mut(camera).insert(Readback::texture(image)).observe(keep);

    let ground = |x: f64, z: f64| land.ground(DVec2::new(x, z)).expect("on the land") as f32;
    // (what, layer at the point, eye, target).
    let probes: Vec<(&str, Option<&str>, Vec3, Vec3)> = [("grass", 260.0, 160.0), ("dry beach", 60.0, -60.0), ("rock", 60.0, -190.0)]
        .into_iter()
        .map(|(what, x, z)| {
            let at = Vec3::new(x as f32, ground(x, z), z as f32);
            (what, land.layer_name(DVec2::new(x, z)), at + Vec3::new(6.0, 5.0, 6.0), at)
        })
        .chain(["mouth", "upstream", "headland"].map(|name| {
            let c = level.cameras.iter().find(|c| c.name == name).expect("the level's camera");
            (name, land.layer_name(DVec2::new(f64::from(c.target.x), f64::from(c.target.z))), c.eye, c.target)
        }))
        .collect();
    println!("sand look enabled: {sand_look}");
    let mut seen = Vec::new();
    for (what, layer, eye, target) in probes {
        *app.world_mut().get_mut::<Transform>(camera).unwrap() = Transform::from_translation(eye).looking_at(target, Vec3::Y);
        let [near, weights, sand, look] = settle(&mut app, camera);
        let stats = app.world().resource::<TerrainStats>();
        println!(
            "{what:>13} ({layer:?}): near {near:.3}, splat weights {weights:.3}, sand layer {sand:.3}, sand look {look:.3}; layer levels {}, height levels {}, tiles {}",
            stats.layer_levels, stats.height_levels, stats.resident_tiles
        );
        seen.push((what, layer, eye.distance(target), near, weights, sand, look));
    }
    for (what, layer, dist, near, weights, sand, look) in seen {
        // Within the splat range (a camera tens of metres off may see the far macro look there).
        if dist < 30.0 {
            assert!(near > 0.9 && (weights - 1.0).abs() < 0.02, "{what}: the splat layers draw here (near {near}, weights {weights})");
            assert_eq!(sand > 0.5, layer == Some("sand"), "{what}: the sand layer share ({sand}) follows the layer {layer:?}");
        }
        // Swash's sand look belongs to the shore window: no window runs here, so every layer keeps its own texture
        // (before the fix: weight 1.0 on every sand point, `TERRAIN_SAND_LOOK` alone gated it).
        assert!(look < 0.01, "{what}: the sand look replaces the layer texture without a shore window (weight {look})");
    }

    // With a window framed over the mouth (the shore's square, as `sf_shore_bevy` publishes it, here with the zero
    // sand state), the sand inside takes the look and the dry beach 170 m off keeps its texture.
    let shore = level.shore.expect("the shore window");
    let frame = GroundWindowFrame { at: shore.at, size: shore.size, ex: Vec2::X, ez: Vec2::Y };
    {
        let mut window = app.world_mut().resource_mut::<GroundWindow>();
        window.frame = Some(frame);
        window.fade = 1.0;
    }
    let mouth = level.cameras.iter().find(|c| c.name == "mouth").expect("the mouth camera");
    for (what, eye, target, inside) in [("mouth, window on", mouth.eye, mouth.target, true), ("dry beach, window on", Vec3::new(66.0, 7.0, -54.0), Vec3::new(60.0, ground(60.0, -60.0), -60.0), false)] {
        *app.world_mut().get_mut::<Transform>(camera).unwrap() = Transform::from_translation(eye).looking_at(target, Vec3::Y);
        let [near, weights, sand, look] = settle(&mut app, camera);
        println!("{what:>20}: near {near:.3}, splat weights {weights:.3}, sand layer {sand:.3}, sand look {look:.3}");
        if inside {
            assert!(look > 0.99 * sand && sand > 0.5, "{what}: the sand look draws inside the window (look {look}, sand {sand})");
        } else {
            assert!(look < 0.01, "{what}: the sand look stays in the window (look {look})");
        }
    }
}
