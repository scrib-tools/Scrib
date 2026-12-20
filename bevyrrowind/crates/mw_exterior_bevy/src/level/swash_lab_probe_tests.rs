//! "Still no sand texture" on `level-swash` (owner look run 4, 2026-12-20): the swash lab's beach drawn by the real
//! terrain material on a GPU, over the real bake's layer arrays and the install's layer surfaces, with the ground window
//! framed on the shore square as `sf_shore_bevy` publishes it. Read back as numbers (`TerrainDebug::probe`: splat share
//! `near`, splat weight sum, sand layer share, Swash sand look weight) at two sand points inside the square and two on the
//! same beach outside it. Where the albedo comes from follows: the macro colour (1 - near), the sand layer's texture
//! (near x sand x (1 - look)) or Swash's procedural sand look (look). The look's maps are checked to be the baked ones
//! (the render world holds them at their baked size), not Bevy's fallback image.
//!
//! `cargo test -p mw_exterior_bevy --lib level::swash_lab_probe_tests -- --ignored --nocapture`: needs a GPU adapter,
//! the install and its bake; opens no window.
#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // level metres (f64) to render space (f32); texel counts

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
use bevy::render::RenderApp;
use bevy::render::render_asset::RenderAssets;
use bevy::render::texture::GpuImage;
use sf_terrain_bevy::{GroundWindow, GroundWindowFrame, LAYER_LEVELS, SandLook, SandMaps, TerrainCamera, TerrainDebug, TerrainLayerShading, TerrainMaterial, TerrainPlugin, TerrainSettings, TerrainStats, TerrainWorld};

const LEVEL: &str = "swash-lab";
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
fn the_swash_labs_sand_draws_the_look_in_the_square_and_its_texture_outside() {
    let (Some(bake), Some(vanilla)) = (mw_testkit::bake(), mw_testkit::vanilla()) else { return };
    let level = std::sync::Arc::new(crate::level::find(LEVEL).expect("the swash lab").1);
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
    .insert_resource(TerrainLayerShading(mw_environment_bevy::terrain_shading::layer_shadings(&vanilla.db)))
    .insert_resource(TerrainDebug { probe: true, ..default() });
    app.finish();
    app.cleanup();
    println!("sand look: {:?}", app.world().resource::<TerrainSettings>().sand_look);

    let mut image = Image::new_target_texture(SIDE, SIDE, TextureFormat::Rgba16Float, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let image = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    app.world_mut().spawn((DirectionalLight::default(), Transform::from_xyz(1.0, 2.0, 1.0).looking_at(Vec3::ZERO, Vec3::Y)));
    let view = (Camera3d::default(), RenderTarget::Image(image.clone().into()), Hdr, Msaa::Off, Tonemapping::None, DebandDither::Disabled);
    let camera = app.world_mut().spawn((view, TerrainCamera, Transform::default(), Pixels::default())).id();
    let keep = |read: On<ReadbackComplete>, mut pixels: Query<&mut Pixels>| pixels.get_mut(read.entity).unwrap().0.clone_from(&read.data);
    app.world_mut().entity_mut(camera).insert(Readback::texture(image)).observe(keep);

    // The shore square framed as `sf_shore_bevy` publishes it (the zero sand state).
    let shore = level.shore.expect("the shore window");
    {
        let mut window = app.world_mut().resource_mut::<GroundWindow>();
        window.frame = Some(GroundWindowFrame { at: shore.at, size: shore.size, ex: Vec2::X, ez: Vec2::Y });
        window.fade = 1.0;
    }
    let ground = |x: f64, z: f64| land.ground(DVec2::new(x, z)).expect("on the land") as f32;
    let mut seen = Vec::new();
    // Both arms of `terrain.sand_look.style` that draw: `swash` on the whole beach, `texture` in the square only.
    for arm in [SandLook::Texture, SandLook::Swash] {
        app.world_mut().resource_mut::<TerrainSettings>().sand_look = arm;
        for (what, x, z, inside) in [("square, dry (8, 0)", 8.0, 0.0, true), ("square, swash (2, 0)", 2.0, 0.0, true), ("beach (5, 100)", 5.0, 100.0, false), ("beach (5, -60)", 5.0, -60.0, false)] {
            let at = Vec3::new(x as f32, ground(x, z), z as f32);
            let layer = land.layer_name(DVec2::new(x, z));
            *app.world_mut().get_mut::<Transform>(camera).unwrap() = Transform::from_translation(at + Vec3::new(6.0, 5.0, 6.0)).looking_at(at, Vec3::Y);
            let [near, weights, sand, look] = settle(&mut app, camera);
            let (macro_share, texture, procedural) = (1.0 - near, near * sand * (1.0 - look), look);
            println!(
                "{arm:?}, {what:>22} ({layer:?}): near {near:.3}, splat weights {weights:.3}, sand layer {sand:.3}, look {look:.3} => albedo: macro {macro_share:.3}, sand texture {texture:.3}, Swash look {procedural:.3}"
            );
            seen.push((arm, what, layer, inside, near, weights, sand, look));
        }
    }

    // The look's maps: made, baked, bound to every terrain material and uploaded at their baked size.
    let maps = app.world().resource::<SandMaps>().clone();
    let ready = maps.ready.load(std::sync::atomic::Ordering::Relaxed);
    println!("sand maps: created {}, ready {ready}, bake {:.1} ms", maps.created, maps.bake_ms);
    let bound = app.world().resource::<Assets<TerrainMaterial>>().iter().all(|(_, m)| m.sand_grain_color == maps.handles.grain_color && m.sand_ripple == maps.handles.ripple);
    let render = app.sub_app(RenderApp).world();
    let gpu = render.resource::<RenderAssets<GpuImage>>();
    let sizes: Vec<(&str, Option<(u32, u32)>)> = [
        ("grain colour", &maps.handles.grain_color),
        ("grain shape", &maps.handles.grain_shape),
        ("detail colour", &maps.handles.detail_color),
        ("detail shape", &maps.handles.detail_shape),
        ("noise", &maps.handles.noise),
        ("ripple", &maps.handles.ripple),
    ]
    .into_iter()
    .map(|(name, h)| (name, gpu.get(h).map(|g| (g.texture.width(), g.texture.mip_level_count()))))
    .collect();
    println!("material binds the baked maps: {bound}; on the GPU (size, mips): {sizes:?}");
    assert!(maps.created && ready && bound, "the look samples the baked maps (created {}, ready {ready}, bound {bound})", maps.created);
    for (name, size) in &sizes {
        assert!(size.is_some_and(|(w, _)| w >= 256), "{name}: the baked map on the GPU, not a fallback ({size:?})");
    }
    // The baked grain colour (Swash's sand grains, 0.5 m tile) is a picture, not a flat colour: its mip 0 read back.
    let grain = app.world_mut().spawn((Readback::texture(maps.handles.grain_color.clone()), Pixels::default())).observe(keep).id();
    let begin = Instant::now();
    while app.world().get::<Pixels>(grain).unwrap().0.is_empty() {
        app.update();
        assert!(begin.elapsed() < Duration::from_secs(30), "the grain map never came back");
    }
    let texels = &app.world().get::<Pixels>(grain).unwrap().0;
    let n = (texels.len() / 4) as f64;
    let lum: Vec<f64> = texels.as_chunks::<4>().0.iter().map(|t| (0.2126 * f64::from(t[0]) + 0.7152 * f64::from(t[1]) + 0.0722 * f64::from(t[2])) / 255.0).collect();
    let mean = lum.iter().sum::<f64>() / n;
    let std = (lum.iter().map(|l| (l - mean).powi(2)).sum::<f64>() / n).sqrt();
    println!("grain colour map: {} texels, luminance mean {mean:.3}, std {std:.3}", lum.len());
    assert!(std > 0.02 && mean > 0.05, "the baked grain map is a picture of grains, not a flat colour (mean {mean}, std {std})");
    for (arm, what, layer, inside, near, weights, sand, look) in seen {
        assert_eq!(layer, Some("sand"), "{what}: the beach is sand");
        assert!(near > 0.9 && (weights - 1.0).abs() < 0.02 && sand > 0.5, "{what}: the sand layer draws (near {near}, weights {weights}, sand {sand})");
        if arm == SandLook::Swash {
            assert!((look - sand).abs() < 0.01, "{what}: swash draws on the whole beach, in and out of the square (look {look})");
        } else if inside {
            assert!(look > 0.99 * sand, "{what}: texture draws the waves' wetting in the square (look {look})");
        } else {
            assert!(look < 0.01, "{what}: the sand layer's texture outside the square (look {look})");
        }
    }
}
