//! "No texture whatsoever anywhere, a gray slab, beige maybe" (owner, `level-swash` and `level-coast`, 2026-12-20):
//! whether the terrain's albedo varies across the ground, as numbers. The real terrain material on a GPU, over the real
//! bake's layer arrays, writes its unlit surface albedo and the mip its dominant splat layer reads
//! (`TerrainDebug::probe_albedo`) into a 64² target whose pixels are as wide as a 1440p screen's at a 45° field of view;
//! the centre 16² patch's luminance mean and std-dev are compared with the layer texture's own contrast (its slice of
//! the baked array, decoded, at mip 0 and at the mip read). The same is measured on the real exterior near Seyda Neen
//! as the reference. No image is judged.
//!
//! `cargo test -p mw_exterior_bevy --lib level::ground_texture_probe_tests -- --ignored --nocapture --test-threads 1`:
//! needs a GPU adapter, the install and its bake; opens no window.
#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss, clippy::cast_sign_loss)] // metres to render space; texel counts

use std::sync::Arc;
use std::time::{Duration, Instant};

use bevy::camera::{Hdr, RenderTarget};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::math::{DVec2, DVec3};
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{TextureFormat, TextureUsages};
use bevy::render::view::Msaa;
use bevy::window::ExitCondition;
use sf_terrain_bevy::sf_terrain::bake::BakedTerrain;
use sf_terrain_bevy::sf_terrain::{LayerArrays, LayerCap, TerrainTiles};
use sf_terrain_bevy::{
    DEFAULT_LAYER_BUDGET, LAYER_LEVELS, TerrainCamera, TerrainDebug, TerrainHeightsMap, TerrainLayerShading, TerrainPlugin, TerrainStats,
    TerrainWorld,
};
use sf_texture_bevy::sf_texture::BlockFormat;
use sf_texture_bevy::sf_texture::rewrap::decode_level;

/// Pixels of a side of the probe picture (64 x 8 bytes: rows without padding).
const SIDE: u32 = 64;
/// Pixels of a side of the measured patch at the centre.
const PATCH: u32 = 16;
/// The owner's screen: 1440 rows over a 45° vertical field of view; the probe's pixels match its footprint.
const SCREEN_ROWS: f32 = 1440.0;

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

fn luma(rgb: [f64; 3]) -> f64 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

fn mean_std(v: &[f64]) -> (f64, f64) {
    let n = v.len().max(1) as f64;
    let mean = v.iter().sum::<f64>() / n;
    (mean, (v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n).sqrt())
}

/// The centre patch: (luminance mean, luminance std, mean mip) of the albedo probe, or the probe's 4 channels' means.
fn patch(data: &[u8]) -> Vec<[f32; 4]> {
    let lo = SIDE / 2 - PATCH / 2;
    let mut out = Vec::new();
    for y in lo..lo + PATCH {
        for x in lo..lo + PATCH {
            let i = ((y * SIDE + x) * 8) as usize;
            out.push(std::array::from_fn(|c| half(u16::from_le_bytes([data[i + 2 * c], data[i + 2 * c + 1]]))));
        }
    }
    out
}

/// Frames until the terrain's loads are through and a fresh readback came in (`min_frames` after that).
fn settle(app: &mut App, camera: Entity, min_frames: u32) -> Vec<[f32; 4]> {
    app.world_mut().get_mut::<Pixels>(camera).unwrap().0.clear();
    let start = Instant::now();
    let mut steady = 0;
    loop {
        app.update();
        std::thread::sleep(Duration::from_millis(2));
        let stats = app.world().resource::<TerrainStats>();
        let loaded = stats.loads_in_flight == 0 && stats.resident_tiles > 0 && usize::try_from(stats.layer_levels).is_ok_and(|l| l == LAYER_LEVELS);
        steady = if loaded { steady + 1 } else { 0 };
        if steady > min_frames && !app.world().get::<Pixels>(camera).unwrap().0.is_empty() {
            return patch(&app.world().get::<Pixels>(camera).unwrap().0);
        }
        assert!(start.elapsed() < Duration::from_secs(300), "the terrain never settled: {stats:?}");
    }
}

/// The real terrain material over `tiles`, a probe camera with the owner's pixel footprint.
fn probe_app(tiles: Arc<dyn TerrainTiles>, shading: TerrainLayerShading) -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins(TerrainPlugin::default())
    .insert_resource(TerrainWorld::new(tiles))
    .insert_resource(shading)
    .insert_resource(TerrainDebug { probe: true, ..default() });
    app.finish();
    app.cleanup();
    let mut image = Image::new_target_texture(SIDE, SIDE, TextureFormat::Rgba16Float, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let image = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    app.world_mut().spawn((DirectionalLight::default(), Transform::from_xyz(1.0, 2.0, 1.0).looking_at(Vec3::ZERO, Vec3::Y)));
    let fov = std::f32::consts::FRAC_PI_4 * SIDE as f32 / SCREEN_ROWS;
    let projection = Projection::Perspective(PerspectiveProjection { fov, near: 0.05, ..default() });
    let view = (Camera3d::default(), projection, RenderTarget::Image(image.clone().into()), Hdr, Msaa::Off, Tonemapping::None, DebandDither::Disabled);
    let camera = app.world_mut().spawn((view, TerrainCamera, Transform::default(), Pixels::default())).id();
    let keep = |read: On<ReadbackComplete>, mut pixels: Query<&mut Pixels>| pixels.get_mut(read.entity).unwrap().0.clone_from(&read.data);
    app.world_mut().entity_mut(camera).insert(Readback::texture(image)).observe(keep);
    (app, camera)
}

fn srgb_to_linear(c: u8) -> f64 {
    let c = f64::from(c) / 255.0;
    if c <= 0.040_45 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// The luminance (mean, std) of slice `slice` of the baked albedo array at `mip`, decoded from its BC7 blocks.
fn slice_contrast(arrays: &LayerArrays, slice: usize, mip: u32) -> (f64, f64) {
    let per_slice = LayerArrays::slice_len(arrays.size, arrays.mips);
    let start = slice * per_slice + (0..mip).map(|m| LayerArrays::level_len(arrays.size, m)).sum::<usize>();
    let edge = (arrays.size >> mip).max(1);
    let blocks = &arrays.albedo_height[start..start + LayerArrays::level_len(arrays.size, mip)];
    let rgba = decode_level(BlockFormat::Bc7Srgb, blocks, edge, edge);
    let lum: Vec<f64> = rgba.as_chunks::<4>().0.iter().map(|t| luma([t[0], t[1], t[2]].map(srgb_to_linear))).collect();
    mean_std(&lum)
}

/// One view's numbers.
struct View {
    what: String,
    near: f32,
    mean: f64,
    std: f64,
    /// The patch's metres per pixel (at its centre).
    m_per_px: f32,
}

/// Probe (splat share, sand share), then the albedo (tinted and raw) at `at` seen from `eye`.
#[allow(clippy::many_single_char_names)] // p(robe), a(lbedo), r(aw), l(it) pictures
fn measure(app: &mut App, camera: Entity, what: &str, eye: Vec3, at: Vec3) -> View {
    *app.world_mut().get_mut::<Transform>(camera).unwrap() = Transform::from_translation(eye).looking_at(at, Vec3::Y);
    let set = |app: &mut App, probe: bool, albedo: bool, raw: bool| {
        *app.world_mut().resource_mut::<TerrainDebug>() = TerrainDebug { probe, probe_albedo: albedo, raw_layers: raw, ..default() };
    };
    set(app, true, false, false);
    let p = settle(app, camera, 120);
    let n = p.len() as f32;
    let near = p.iter().map(|v| v[0]).sum::<f32>() / n;
    let sand = p.iter().map(|v| v[2]).sum::<f32>() / n;
    set(app, false, true, false);
    let a = settle(app, camera, 8);
    set(app, false, true, true);
    let r = settle(app, camera, 8);
    set(app, false, false, false);
    let l = settle(app, camera, 8);
    let lum = |px: &[[f32; 4]]| px.iter().map(|v| luma([v[0], v[1], v[2]].map(f64::from))).collect::<Vec<_>>();
    let (mean, std) = mean_std(&lum(&a));
    let (_, raw_std) = mean_std(&lum(&r));
    let (lit_mean, lit_std) = mean_std(&lum(&l));
    let mip = a.iter().map(|v| f64::from(v[3])).sum::<f64>() / a.len() as f64;
    let m_per_px = eye.distance(at) * std::f32::consts::FRAC_PI_4 / SCREEN_ROWS;
    let v = View { what: what.to_owned(), near, mean, std, m_per_px };
    println!(
        "{:>34}: near {near:.2}, sand {sand:.2} | albedo luma mean {mean:.4}, std {std:.4} (raw layers {raw_std:.4}) | mip {mip:.2}, {:.1} mm/px | std/mean albedo {:.2}, lit {:.2}",
        v.what,
        v.m_per_px * 1000.0,
        std / mean.max(1e-6),
        lit_std / lit_mean.max(1e-6)
    );
    v
}

/// The two views of a ground point: close (5 m, 35° down) and grazing (the `surf` camera's 17.6 m, 2 m up).
fn views(app: &mut App, camera: Entity, name: &str, at: Vec3) -> Vec<View> {
    vec![
        measure(app, camera, &format!("{name}, close"), at + Vec3::new(2.9, 2.9, 2.9), at),
        measure(app, camera, &format!("{name}, grazing"), at + Vec3::new(15.0, 2.0, 9.0), at),
    ]
}

/// The luminance std of the source file's albedo at each 2x box-downsampled level (level 0 = the file), linear.
fn source_contrast(vanilla: &mw_testkit::Vanilla, name: &str) -> Option<(String, Vec<f64>)> {
    let (_, def) = mw_world::terrain::terrain_layers(&vanilla.db, Some(&vanilla.vfs)).into_iter().find(|(id, _)| id.as_str().eq_ignore_ascii_case(name))?;
    let bytes = vanilla.vfs.read(&def.albedo_height).ok()?;
    let img = mw_bake::textures::decode_rgba(def.albedo_height.as_str(), &bytes).ok()?;
    let (mut w, mut h) = (img.width as usize, img.height as usize);
    let mut lum: Vec<f64> = img.rgba.as_chunks::<4>().0.iter().map(|t| luma([t[0], t[1], t[2]].map(srgb_to_linear))).collect();
    let mut stds = Vec::new();
    while w >= 4 && h >= 4 && stds.len() < 9 {
        stds.push(mean_std(&lum).1);
        let (nw, nh) = (w / 2, h / 2);
        lum = (0..nh * nw).map(|k| {
            let (x, y) = (2 * (k % nw), 2 * (k / nw));
            (lum[y * w + x] + lum[y * w + x + 1] + lum[(y + 1) * w + x] + lum[(y + 1) * w + x + 1]) / 4.0
        }).collect();
        (w, h) = (nw, nh);
    }
    Some((format!("{} {}x{}", def.albedo_height.as_str(), img.width, img.height), stds))
}

fn print_slices(arrays: &LayerArrays, names: &[&str], vanilla: &mw_testkit::Vanilla) {
    println!("layer arrays: {} slices of {}², {} mips", arrays.table.layers.len(), arrays.size, arrays.mips);
    for name in names {
        let Some((slice, info)) = arrays.table.layers.iter().enumerate().find(|(_, l)| l.record.eq_ignore_ascii_case(name)) else {
            println!("  {name}: not in the layer table");
            continue;
        };
        let levels: Vec<String> = (0..arrays.mips.min(8))
            .map(|m| {
                let (mean, std) = slice_contrast(arrays, slice, m);
                format!("mip {m}: {mean:.3}/{std:.4}")
            })
            .collect();
        println!(
            "  {name} (slice {slice}, tiling {:.2} m, source {} px, {:.0} texels/m at mip 0): luma mean/std {}",
            info.tiling_m,
            info.source_edge,
            arrays.size as f32 / info.tiling_m,
            levels.join(", ")
        );
        if let Some((file, stds)) = source_contrast(vanilla, name) {
            let stds: Vec<String> = stds.iter().enumerate().map(|(k, v)| format!("{k}: {v:.4}")).collect();
            println!("    source {file}: luma std by 2x level {}", stds.join(", "));
        }
    }
}

#[test]
#[ignore = "measurement: needs a GPU adapter, the install and its bake"]
fn ground_albedo_varies_on_the_swash_lab() {
    let (Some(bake), Some(vanilla)) = (mw_testkit::bake(), mw_testkit::vanilla()) else { return };
    let name = "swash-lab";
    let level = Arc::new(crate::level::find(name).expect("the swash lab").1);
    let land = level.land.clone().expect("a land");
    let ws = crate::level::worldspace(name);
    let tiles = crate::level::terrain::provider(&level, &ws, &bake.store, &bake.manifest).expect("a Terrain level has tiles");
    let arrays = tiles.layers_capped(None, &LayerCap { max_edge: None, budget: Some(DEFAULT_LAYER_BUDGET) }).expect("arrays").expect("arrays");
    print_slices(&arrays, &["sand", "ai_grass_02", "rock_coastal"], vanilla);
    let (mut app, camera) = probe_app(tiles, TerrainLayerShading(mw_environment_bevy::terrain_shading::layer_shadings(&vanilla.db)));
    let ground = |x: f64, z: f64| Vec3::new(x as f32, land.ground(DVec2::new(x, z)).expect("on the land") as f32, z as f32);
    let mut all = Vec::new();
    for (what, x, z) in [("beach (5, 100)", 5.0, 100.0), ("beach (5, -60)", 5.0, -60.0), ("inland (80, 0)", 80.0, 0.0)] {
        println!("{what}: layer {:?}", land.layer_name(DVec2::new(x, z)));
        all.extend(views(&mut app, camera, what, ground(x, z)));
    }
    for v in &all {
        assert!(v.near > 0.9, "{}: the splat layers draw (near {})", v.what, v.near);
        assert!(v.std.is_finite() && v.mean > 0.0, "{}: an albedo (mean {}, std {})", v.what, v.mean, v.std);
    }
}

#[test]
#[ignore = "measurement: needs a GPU adapter, the install and its bake"]
fn ground_albedo_varies_near_seyda_neen() {
    let (Some(bake), Some(vanilla)) = (mw_testkit::bake(), mw_testkit::vanilla()) else { return };
    let ws = mw_world::ids::exterior();
    let tiles: Arc<dyn TerrainTiles> = Arc::new(BakedTerrain::new(bake.store.clone(), &bake.manifest, ws.clone()));
    let arrays = tiles.layers_capped(None, &LayerCap { max_edge: None, budget: Some(DEFAULT_LAYER_BUDGET) }).expect("arrays").expect("arrays");
    print_slices(&arrays, &["sand", "ai_grass_02", "rock_coastal"], vanilla);
    let (mut app, camera) = probe_app(tiles, TerrainLayerShading(mw_environment_bevy::terrain_shading::layer_shadings(&vanilla.db)));
    // Cell (-2, -9)'s corner, then stream the place in from above.
    let corner = mw_world::convert::grid_corner(-2, -9);
    let centre = corner + DVec3::new(58.5, 0.0, -58.5);
    *app.world_mut().get_mut::<Transform>(camera).unwrap() =
        Transform::from_xyz(centre.x as f32, 150.0, centre.z as f32 + 1.0).looking_at(Vec3::new(centre.x as f32, 0.0, centre.z as f32), Vec3::Y);
    settle(&mut app, camera, 120);
    let height = |app: &App, x: f64, z: f64| {
        app.world().resource::<TerrainHeightsMap>().0.get(&ws).and_then(|h| h.height(sf_coords::WorldPos::from_f64(DVec3::new(x, 0.0, z))))
    };
    let mut all = Vec::new();
    let mut picked = 0;
    'grid: for dz in [-60.0, -30.0, 0.0, 30.0, 60.0] {
        for dx in [-60.0, -30.0, 0.0, 30.0, 60.0] {
            let (x, z) = (centre.x + dx, centre.z + dz);
            let Some(h0) = height(&app, x, z) else { continue };
            if h0 < 0.5 {
                continue;
            }
            // Over the point first, so the finest height level is resident where the views look.
            *app.world_mut().get_mut::<Transform>(camera).unwrap() =
                Transform::from_xyz(x as f32, h0 + 20.0, z as f32 + 0.1).looking_at(Vec3::new(x as f32, h0, z as f32), Vec3::Y);
            settle(&mut app, camera, 60);
            let Some(h) = height(&app, x, z) else { continue };
            let at = Vec3::new(x as f32, h, z as f32);
            let seen = views(&mut app, camera, &format!("cell (-2,-9) +({dx}, {dz}) h {h:.1}"), at);
            if seen.iter().any(|v| v.near < 0.9) {
                continue;
            }
            all.extend(seen);
            picked += 1;
            if picked == 4 {
                break 'grid;
            }
        }
    }
    assert!(picked > 0, "no dry ground point resident near Seyda Neen");
    for v in &all {
        assert!(v.std.is_finite() && v.mean > 0.0, "{}: an albedo (mean {}, std {})", v.what, v.mean, v.std);
    }
}
