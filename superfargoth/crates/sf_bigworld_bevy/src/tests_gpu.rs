//! The far forest on a real device, through the whole app without a window: the ground's pipelines compile with the
//! canopy in the main pass and the prepass, nothing raises a render error, and the picture's numbers
//! (`TerrainDebug::probe_albedo`: the surface's albedo, unlit) are the trees' where trees stand and the ground's in a
//! clearing. The near trees' batches draw their trunks and crowns where trees stand, and nothing in a clearing. A block of
//! impostors covers what the near trees' meshes cover, in their colours, and nothing else. A cooked model is drawn at each of
//! its levels and pictured, the holes of its leaves open.
//!
//! `cargo test -p sf_bigworld_bevy --lib tests_gpu -- --ignored --nocapture`: needs a GPU adapter, opens no window.

use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::camera::{Hdr, RenderTarget};
use bevy::core_pipeline::prepass::{DepthPrepass, NormalPrepass};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::math::DVec2;
use bevy::prelude::*;
use bevy::render::batching::gpu_preprocessing::GpuPreprocessingSupport;
use bevy::render::error_handler::RenderErrorHandler;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{CachedPipelineState, Extent3d, PipelineCache, PipelineDescriptor, TextureDimension, TextureFormat, TextureUsages};
use bevy::render::view::Msaa;
use bevy::render::{RenderApp, RenderPlugin};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use sf_bigworld::{Instance, InstanceSource, TileKey, canopy_math};
use bevy::shader::Shader;
use sf_lod_bevy::DEPTH_EQUAL_MAIN_DEF;
use sf_model::{CookedLod, CookedModel, CookedSubmesh, Vertex};
use sf_terrain_bevy::{CanopyLayer, TerrainCamera, TerrainDebug, TerrainPlugin, TerrainStats, TerrainWorld};
use sf_tunables_bevy::sf_tunables::SetBy;
use sf_tunables_bevy::{SetTunable, TunablesPlugin};

use crate::impostor::TreeImpostors;
use crate::{CanopyForest, CanopyPlugin, CanopyStats, NearTreesPlugin, NearTreesSettings, NearTreesStats};
use crate::{TreeParts, TreeImpostorsStats, TreeImpostorsPlugin, TreeImpostorsSettings};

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
    app_with(land, density_per_ha, eye, at, |_| ())
}

/// [`app`] with the plugins `more` adds.
fn app_with(land: Land, density_per_ha: f32, eye: Vec3, at: Vec3, more: impl FnOnce(&mut App)) -> App {
    let land = Arc::new(land);
    // Steady and from the left; the trees stand still in it unless a test asks.
    let wind = sf_wind_bevy::sf_wind::Wind { velocity: Vec2::new(10.0, 0.0), gustiness: 0.0, ..default() };
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
            .disable::<WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins((TunablesPlugin, TerrainPlugin::default(), CanopyPlugin, NearTreesPlugin, TreeImpostorsPlugin))
    .add_plugins(sf_wind_bevy::WindPlugin { wind, settings: sf_wind_bevy::sf_wind::WindSettings { swirl: 0.0, ..default() } })
    .insert_resource(RenderErrorHandler(|error, _, _| panic!("render error: {error:?}")))
    .insert_resource(TerrainWorld::new(land.clone()))
    .insert_resource(CanopyForest { source: Arc::new(Woods { land, density_per_ha }), species: Woods::species(), models: Vec::new() })
    .insert_resource(TerrainDebug { probe_albedo: true, ..default() })
    .init_resource::<Pixels>();
    more(&mut app);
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
            && (!world.resource::<TreeImpostorsSettings>().enabled || world.resource::<TreeImpostorsStats>().complete)
            && (!world.resource::<TreeImpostorsSettings>().enabled
                || !world.resource::<TreeImpostorsSettings>().crown_shade
                || world.resource::<TreeImpostors>().cards.as_ref().is_some_and(|c| c.shade))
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

const TILE_M: f32 = 256.0;

/// The trees of one tile only, in a strip of it that both tiers can reach.
struct OneTile(Woods, TileKey);

impl InstanceSource for OneTile {
    fn tile(&self, key: TileKey, tile_m: f32, out: &mut Vec<Instance>) {
        if key == self.1 {
            self.0.tile(key, tile_m, out);
            out.retain(|t| (140.0..240.0).contains(&t.pos[2]));
        }
    }
    fn max_scale(&self) -> f32 {
        1.3
    }
}

/// Every material without light, so the picture holds albedos.
fn unlit(app: &mut App) {
    app.update();
    app.update();
    for (_, m) in app.world_mut().resource_mut::<Assets<StandardMaterial>>().iter_mut() {
        m.unlit = true;
    }
}

/// The cards in the pictures' own colour.
fn cards_unlit(app: &mut App) {
    app.world_mut().resource_mut::<TreeImpostors>().cards.as_mut().expect("pictures").params.atlas.w = 1;
}

#[test]
#[ignore = "needs a GPU adapter"]
#[allow(clippy::cast_precision_loss, reason = "counts of pixels")]
#[allow(clippy::too_many_lines, reason = "one app, five pictures of the same block")]
fn a_block_of_impostors_covers_what_the_meshes_cover() {
    let fov = 0.4_f32;
    let (eye, at) = (Vec3::new(128.0, 60.0, 60.0), Vec3::new(128.0, 5.0, -66.0));
    let key = TileKey::new(0, -1);
    let land = || Land::new(0.0, (DVec2::new(9000.0, 9000.0), 10.0));
    let mut app = app(land(), 60.0, eye, at);
    let support = app.sub_app(RenderApp).world().resource::<GpuPreprocessingSupport>();
    assert!(support.is_culling_supported(), "instance batches draw nothing on this adapter");
    let source = OneTile(Woods { land: Arc::new(land()), density_per_ha: 60.0 }, key);
    let mut trees = Vec::new();
    source.tile(key, TILE_M, &mut trees);
    app.insert_resource(CanopyForest { source: Arc::new(source), species: Woods::species(), models: Vec::new() });
    for mut lens in app.world_mut().query_filtered::<&mut Projection, With<TerrainCamera>>().iter_mut(app.world_mut()) {
        if let Projection::Perspective(p) = &mut *lens {
            p.fov = fov;
        }
    }
    let look = |app: &mut App, eye: Vec3| {
        for mut place in app.world_mut().query_filtered::<&mut Transform, With<TerrainCamera>>().iter_mut(app.world_mut()) {
            *place = Transform::from_translation(eye).looking_at(at, Vec3::Y);
        }
    };
    // From farther back, for the trees that leave.
    let back = eye + Vec3::new(0.0, 0.0, 60.0);
    look(&mut app, back);
    let bare_back = picture(&mut app, false);
    look(&mut app, eye);
    let bare = picture(&mut app, false);
    // Every tree in the picture a mesh: the smallest reach 188 m at this lens, the strip's corners, 225 m away, are outside.
    set(&mut app, "bigworld.mesh.switch_px", "20");
    set(&mut app, "bigworld.mesh.enabled", "true");
    unlit(&mut app);
    let meshes = picture(&mut app, false);
    assert!(app.world().resource::<NearTreesStats>().drawn + 3 >= trees.len());
    // Every tree a card.
    set(&mut app, "bigworld.mesh.enabled", "false");
    set(&mut app, "bigworld.impostor.enabled", "true");
    picture(&mut app, false);
    cards_unlit(&mut app);
    assert_eq!(app.world().resource::<TreeImpostorsStats>().drawn, trees.len());
    let cards = picture(&mut app, false);

    let shader = app.world().resource::<AssetServer>().load::<Shader>("embedded://sf_bigworld_bevy/shaders/tree_impostor.wesl").id();
    let mut main = (0, 0);
    for p in app.sub_app(RenderApp).world().resource::<PipelineCache>().pipelines() {
        let PipelineDescriptor::RenderPipelineDescriptor(d) = &p.descriptor else { continue };
        if let Some(f) = d.fragment.as_ref().filter(|f| f.shader.id() == shader) {
            main.0 += 1;
            main.1 += u32::from(f.shader_defs.iter().any(|def| *def == DEPTH_EQUAL_MAIN_DEF.into()));
        }
    }
    assert!(main.0 > 0 && main.0 == main.1, "main-pass pipelines, and those that test depth-equal: {main:?}");

    let side = SIDE as usize;
    let tree = |p: &Picture, i: usize| (0..3).any(|c| (p[i][c] - bare[i][c]).abs() > 0.02);
    // A tree of `p` within one pixel of pixel `i`.
    let by = |p: &Picture, i: usize| {
        let (x, y) = (i % side, i / side);
        (y.saturating_sub(1)..(y + 2).min(side)).any(|y| (x.saturating_sub(1)..(x + 2).min(side)).any(|x| tree(p, y * side + x)))
    };
    let all = 0..side * side;
    let count = |p: &Picture| all.clone().filter(|i| tree(p, *i)).count();
    let stray = all.clone().filter(|i| tree(&cards, *i) && !by(&meshes, *i)).count();
    let missed = all.clone().filter(|i| tree(&meshes, *i) && !by(&cards, *i)).count();
    // The mean colour of the pixels nearest to each species' own.
    let colours: Vec<[f32; 3]> = Woods::species().iter().map(|s| s.albedo).collect();
    let mean = |p: &Picture, s: usize| {
        let off = |q: &[f32; 4], c: &[f32; 3]| q.iter().zip(c).map(|(a, b)| (a / b - 1.0).powi(2)).sum::<f32>();
        let of: Vec<_> = all.clone().filter(|i| tree(p, *i) && off(&p[*i], &colours[s]) < off(&p[*i], &colours[1 - s]).min(0.3)).collect();
        [0, 1, 2].map(|c| of.iter().map(|i| p[*i][c]).sum::<f32>() / of.len() as f32)
    };
    println!("pixels: meshes {}, cards {}; cards away from any mesh {stray}, meshes away from any card {missed}", count(&meshes), count(&cards));
    println!("means: meshes {:?} {:?}, cards {:?} {:?}, species {colours:?}", mean(&meshes, 0), mean(&meshes, 1), mean(&cards, 0), mean(&cards, 1));
    let share = count(&cards) as f32 / count(&meshes) as f32;
    // A card's outline is known to half a texel of its picture and half a pixel: on crowns some 15 pixels wide 10 %.
    assert!(count(&meshes) > 1000 && (share - 1.0).abs() < 0.1, "{share}");
    assert!(stray * 200 < count(&meshes) && missed * 50 < count(&meshes), "{stray} {missed}");
    for (s, c) in colours.iter().enumerate() {
        assert!(mean(&cards, s).iter().zip(c).all(|(a, b)| (a - b).abs() < 0.08 * b), "species {s}");
    }

    // Meshes up to the middle of the strip, cards under and past them: no pixel that was a tree's is empty.
    set(&mut app, "bigworld.mesh.switch_px", "40");
    set(&mut app, "bigworld.mesh.enabled", "true");
    unlit(&mut app);
    let both = picture(&mut app, false);
    let drawn = app.world().resource::<NearTreesStats>().drawn;
    let hole = all.clone().filter(|i| tree(&meshes, *i) && !by(&both, *i)).count();
    println!("{drawn} of {} trees are meshes; pixels {}, holes {hole}", trees.len(), count(&both));
    assert!(drawn > 10 && drawn + 10 < trees.len());
    assert!(hole * 50 < count(&meshes), "{hole}");
    set(&mut app, "bigworld.mesh.enabled", "false");

    // Trees leave: where one stays its middle is a tree, where one has left and no other is near there is ground.
    set(&mut app, "bigworld.aggregate.switch_px", "16");
    set(&mut app, "bigworld.aggregate.end_px", "14");
    look(&mut app, back);
    let thinned = picture(&mut app, false);
    let reach = app.world().resource::<TreeImpostors>().cards.as_ref().expect("kept").params.reach;
    let shapes = app.world().resource::<TreeImpostors>().cards.as_ref().expect("kept").species.clone();
    let view = Transform::from_translation(back).looking_at(at, Vec3::Y);
    let wide = Woods::species().iter().map(|s| s.dims.crown_m).collect::<Vec<_>>();
    // Middle of each tree's card, half the crown's width and the card's in pixels, and whether the tree stays.
    let seen: Vec<(Vec2, Vec2, bool)> = trees
        .iter()
        .map(|t| {
            let foot = Vec3::new(t.pos[0], t.pos[1], t.pos[2] - TILE_M);
            let card = shapes[usize::from(t.species)];
            let p = view.rotation.inverse() * (foot + Vec3::Y * card.middle_m * t.scale - back);
            let px = 0.5 * SIDE as f32 / (0.5 * fov).tan() / -p.z;
            let stays = canopy_math::rank(t.seed) < canopy_math::keep(foot.distance(back), reach.x, reach.y);
            (Vec2::new(p.x, -p.y) * px + 0.5 * SIDE as f32, Vec2::new(0.5 * wide[usize::from(t.species)], card.radius_m) * t.scale * px, stays)
        })
        .filter(|(p, ..)| p.cmpgt(Vec2::ONE).all() && p.cmplt(Vec2::splat(SIDE as f32 - 1.0)).all())
        .collect();
    let (mut kept, mut left) = (0, 0);
    for (middle, _, stays) in &seen {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "inside the picture")]
        let i = middle.y as usize * side + middle.x as usize;
        let there = (0..3).any(|c| (thinned[i][c] - bare_back[i][c]).abs() > 0.02);
        if *stays {
            kept += 1;
            assert!(there, "a tree that stays is missing at {middle}");
        } else if seen.iter().all(|(other, r, stays)| !stays || (*other - *middle).abs().cmpgt(*r + 1.0).any()) {
            left += 1;
            assert!(!there, "a tree that left is still at {middle}");
        }
    }
    println!("thinned: {kept} stay, {left} left with nothing near them");
    assert!(kept > 5 && left > 5);
}

/// A cooked tree 10 m tall: a trunk card, and three crossed 6 x 6 m leaf cards whose texture `leaves` is alpha-tested. The coarser
/// level has two of them and is far enough off to show in the test's picture.
fn leafy() -> CookedModel {
    let card = |turn: f32, (low, high): (f32, f32), wide: f32| {
        [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]].map(|[u, v]: [f32; 2]| {
            let (sin, cos) = turn.sin_cos();
            let x = (u - 0.5) * wide;
            Vertex { position: [x * cos, low + v * (high - low), x * sin], normal: [0.0, 1.0, 0.0], uv: [u, v], color: [255; 4] }
        })
    };
    let part = |material, cards: &[[Vertex; 4]]| {
        let index: Vec<u32> = (0_u32..).step_by(4).zip(cards).flat_map(|(b, _)| [0, 1, 2, 0, 2, 3].map(|i| b + i)).collect();
        CookedSubmesh::encode(material, cards.as_flattened(), &index).expect("encodes")
    };
    let leaves = |n: usize| -> Vec<_> { [0.0_f32, 60.0, 120.0].iter().take(n).map(|d| card(d.to_radians(), (4.0, 10.0), 6.0)).collect() };
    let trunk = [card(0.0, (0.0, 5.0), 0.6), card(1.5, (0.0, 5.0), 0.6)];
    let look = |name: &str, base_color, alpha, texture: Option<&str>| sf_model::Material {
        name: name.into(),
        base_color,
        alpha,
        base_color_texture: texture.map(Into::into),
        double_sided: true,
        ..sf_model::Material::default()
    };
    CookedModel {
        bounds: sf_model::Aabb { min: [-3.0, 0.0, -3.0], max: [3.0, 10.0, 3.0] },
        has_normals: true,
        has_uvs: true,
        has_colors: false,
        materials: vec![look("trunk", [0.3, 0.1, 0.05, 1.0], sf_model::AlphaMode::Opaque, None), look("leaves", [1.0; 4], sf_model::AlphaMode::Mask(0.5), Some("leaves"))],
        lods: vec![
            CookedLod { error: 0.0, submeshes: vec![part(0, &trunk), part(1, &leaves(3))] },
            CookedLod { error: 0.5, submeshes: vec![part(0, &trunk), part(1, &leaves(2))] },
        ],
    }
}

/// The trees of a cooked model drawn as meshes at both levels and as cards: the same trees, their leaves' holes open in both.
#[test]
#[ignore = "needs a GPU adapter"]
#[allow(clippy::cast_precision_loss, reason = "counts of pixels")]
fn a_cooked_tree_is_drawn_near_and_far_with_its_holes() {
    let (eye, at) = (Vec3::new(128.0, 40.0, 60.0), Vec3::new(128.0, 5.0, -66.0));
    let land = || Land::new(0.0, (DVec2::new(9000.0, 9000.0), 10.0));
    let mut app = app(land(), 60.0, eye, at);
    // Eight by eight squares, every other one open or, for comparison, all closed.
    let texture = |open: bool| {
        let texel = |i: u32| [40, 160, 30, if open && (i % 64 / 8 + i / 64 / 8).is_multiple_of(2) { 0 } else { 255 }];
        sf_lod::TextureImage { width: 64, height: 64, rgba: (0..64 * 64).flat_map(texel).collect() }
    };
    let tree = |app: &mut App, open: bool| {
        let parts = TreeParts::from_cooked("leafy", &leafy(), (0.0, None), |_| Some(texture(open))).expect("a tree");
        let measured = parts.measured;
        let size = Extent3d { width: 64, height: 64, depth_or_array_layers: 1 };
        let image = Image::new(size, TextureDimension::D2, texture(open).rgba, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
        let image = app.world_mut().resource_mut::<Assets<Image>>().add(image);
        let model = app.world_mut().resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
            let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
            parts.into_model(&mut meshes, |m| {
                let [r, g, b, a] = m.base_color;
                let leaves = m.base_color_texture.is_some();
                let made = materials.add(StandardMaterial {
                    base_color: Color::linear_rgba(r, g, b, a),
                    base_color_texture: leaves.then(|| image.clone()),
                    alpha_mode: if leaves { AlphaMode::Mask(0.5) } else { AlphaMode::Opaque },
                    cull_mode: None,
                    double_sided: true,
                    unlit: true,
                    ..default()
                });
                (made, leaves)
            })
        });
        let source = Arc::new(OneTile(Woods { land: Arc::new(land()), density_per_ha: 60.0 }, TileKey::new(0, -1)));
        app.insert_resource(CanopyForest { source, species: vec![measured; Woods::species().len()], models: vec![Some(Arc::new(model)); Woods::species().len()] });
    };
    // A long lens: meshes to 150 m and more.
    for mut lens in app.world_mut().query_filtered::<&mut Projection, With<TerrainCamera>>().iter_mut(app.world_mut()) {
        if let Projection::Perspective(p) = &mut *lens {
            p.fov = 0.4;
        }
    }
    let bare = picture(&mut app, false);
    let count = |p: &Picture| p.iter().zip(&bare).filter(|(a, b)| (0..3).any(|c| (a[c] - b[c]).abs() > 0.02)).count() as f32;
    set(&mut app, "bigworld.mesh.switch_px", "20");
    let of = |app: &mut App, open: bool| {
        tree(app, open);
        app.update();
        set(app, "bigworld.impostor.enabled", "false");
        set(app, "bigworld.mesh.enabled", "true");
        let covers = [f32::MAX, 1e-6].map(|pixel_error| {
            app.world_mut().resource_mut::<crate::TreeLodScreen>().0.pixel_error = pixel_error;
            let covers = count(&picture(app, false));
            let stats = *app.world().resource::<NearTreesStats>();
            println!("open {open}: {covers} pixels, {} trees, {} triangles", stats.drawn, stats.triangles);
            // Trunk 4, leaves 6 or 4.
            assert_eq!(stats.triangles, stats.drawn * if pixel_error < 1.0 { 10 } else { 8 });
            covers
        });
        set(app, "bigworld.mesh.enabled", "false");
        set(app, "bigworld.impostor.enabled", "true");
        picture(app, false);
        cards_unlit(app);
        let cards = count(&picture(app, false));
        println!("open {open}: cards {cards} pixels");
        (covers, cards)
    };
    let ([_, whole], _) = of(&mut app, false);
    let ([coarse, fine], cards) = of(&mut app, true);
    assert!(fine > 300.0 && coarse > 0.6 * fine && coarse < fine, "both levels: {coarse} {fine}");
    assert!(fine < 0.85 * whole, "holes: {fine} of {whole}");
    // Cards of thin parts are known to half a texel of their picture and half a pixel.
    assert!((cards / fine - 1.0).abs() < 0.25, "{cards} against {fine}");
}

/// A tree of 40 leaf cards 1.6 m wide in a ball around 7 m, over a trunk of four sides. `round`: the leaves' normals point away
/// from the ball's middle, as shipped foliage has them; else they are the cards' own.
fn bushy(round: bool) -> CookedModel {
    let middle = Vec3::Y * 7.0;
    let card = |at: Vec3, out: Vec3, half: Vec2, round: bool| {
        let right = out.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = right.cross(out);
        [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]].map(|[u, v]: [f32; 2]| {
            let p = at + right * (2.0 * u - 1.0) * half.x + up * (2.0 * v - 1.0) * half.y;
            let normal = if round { (p - middle).normalize() } else { right.cross(up) };
            Vertex { position: p.to_array(), normal: normal.to_array(), uv: [u, v], color: [255; 4] }
        })
    };
    let part = |material, cards: &[[Vertex; 4]]| {
        let index: Vec<u32> = (0_u32..).step_by(4).zip(cards).flat_map(|(b, _)| [0, 1, 2, 0, 2, 3].map(|i| b + i)).collect();
        CookedSubmesh::encode(material, cards.as_flattened(), &index).expect("encodes")
    };
    #[allow(clippy::cast_precision_loss, reason = "below 40")]
    let leaves: Vec<_> = (0..40)
        .map(|i| {
            // Evenly over a ball, each card turned its own way.
            let (y, turn) = (1.0 - (2.0 * i as f32 + 1.0) / 40.0, i as f32 * 2.4);
            let out = Vec3::new((1.0 - y * y).sqrt() * turn.cos(), y, (1.0 - y * y).sqrt() * turn.sin());
            let faces = Vec3::new((i as f32 * 1.7).sin(), 0.6 * (i as f32 * 0.9).cos(), (i as f32 * 1.7).cos()).normalize();
            card(middle + out * 2.2, if faces.dot(out) < 0.0 { -faces } else { faces }, Vec2::splat(0.8), round)
        })
        .collect();
    let trunk: Vec<_> = [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z].map(|out| card(out * 0.3 + Vec3::Y * 2.5, out, Vec2::new(0.3, 2.5), false)).into();
    let look = |name: &str, base_color, alpha, texture: Option<&str>| sf_model::Material {
        name: name.into(),
        base_color,
        alpha,
        base_color_texture: texture.map(Into::into),
        double_sided: texture.is_some(),
        ..sf_model::Material::default()
    };
    CookedModel {
        bounds: sf_model::Aabb { min: [-4.0, 0.0, -4.0], max: [4.0, 11.0, 4.0] },
        has_normals: true,
        has_uvs: true,
        has_colors: false,
        materials: vec![look("trunk", [0.3, 0.1, 0.05, 1.0], sf_model::AlphaMode::Opaque, None), look("leaves", [1.0; 4], sf_model::AlphaMode::Mask(0.5), Some("leaves"))],
        lods: vec![CookedLod { error: 0.0, submeshes: vec![part(0, &trunk), part(1, &leaves)] }],
    }
}

/// [`bushy`] with its materials as assets of `app`, and what it measures.
fn bushy_model(app: &mut App, round: bool) -> (sf_bigworld::CanopySpecies, crate::TreeModel) {
    let texture = sf_lod::TextureImage {
        width: 64,
        height: 64,
        rgba: (0..64 * 64_u32).flat_map(|i| [60, 130, 40, if (i % 64 / 8 + i / 64 / 8) % 3 == 0 { 0 } else { 255 }]).collect(),
    };
    let parts = TreeParts::from_cooked("bushy", &bushy(round), (0.0, None), |_| Some(texture.clone())).expect("a tree");
    let measured = parts.measured;
    let size = Extent3d { width: 64, height: 64, depth_or_array_layers: 1 };
    let image = Image::new(size, TextureDimension::D2, texture.rgba.clone(), TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    let image = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    let model = app.world_mut().resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        parts.into_model(&mut meshes, |m| {
            let [r, g, b, a] = m.base_color;
            let leaves = m.base_color_texture.is_some();
            let made = materials.add(StandardMaterial {
                base_color: Color::linear_rgba(r, g, b, a),
                base_color_texture: leaves.then(|| image.clone()),
                alpha_mode: if leaves { AlphaMode::Mask(0.5) } else { AlphaMode::Opaque },
                cull_mode: if m.double_sided { None } else { Some(bevy::render::render_resource::Face::Back) },
                double_sided: m.double_sided,
                perceptual_roughness: if leaves { 0.7 } else { 0.9 },
                reflectance: 0.3,
                diffuse_transmission: if leaves { 0.5 } else { 0.0 },
                thickness: if leaves { 0.05 } else { 0.0 },
                ..default()
            });
            (made, leaves)
        })
    });
    (measured, model)
}

/// The light of the same made-up trees as meshes and as cards, for suns all around: with `bigworld.impostor.mesh_light` the cards are
/// as bright as the meshes, and with `crown_shade` still so once the sun casts shadows.
#[test]
#[ignore = "needs a GPU adapter"]
#[allow(clippy::cast_precision_loss, reason = "counts of pixels")]
fn cards_answer_the_sun_as_the_meshes_do() {
    let (eye, at) = (Vec3::new(128.0, 40.0, 60.0), Vec3::new(128.0, 5.0, -66.0));
    let land = || Land::new(0.0, (DVec2::new(9000.0, 9000.0), 10.0));
    // Where the light comes from; the camera looks along -Z.
    let suns = [
        ("behind the eye", Vec3::new(0.0, 0.5, 1.0)),
        ("against the eye", Vec3::new(0.0, 0.5, -1.0)),
        ("low against it", Vec3::new(0.2, 0.15, -1.0)),
        ("from the right", Vec3::new(1.0, 0.4, 0.0)),
        ("from the left", Vec3::new(-1.0, 0.4, 0.0)),
        ("from above", Vec3::new(0.1, 1.0, 0.0)),
    ];
    let mut off = Vec::new();
    // The wood stands thick, then so thin that a tree has only its own shade.
    for (round, shadows, density) in [(false, false, 60.0), (true, false, 60.0), (false, true, 60.0), (true, true, 60.0), (false, true, 6.0), (true, true, 6.0)] {
        let mut app = app(land(), density, eye, at);
        for mut lens in app.world_mut().query_filtered::<&mut Projection, With<TerrainCamera>>().iter_mut(app.world_mut()) {
            if let Projection::Perspective(p) = &mut *lens {
                p.fov = 0.4;
            }
        }
        for mut sun in app.world_mut().query::<&mut DirectionalLight>().iter_mut(app.world_mut()) {
            sun.shadow_maps_enabled = shadows;
        }
        let (measured, model) = bushy_model(&mut app, round);
        let kinds = Woods::species().len();
        let source = Arc::new(OneTile(Woods { land: Arc::new(land()), density_per_ha: density }, TileKey::new(0, -1)));
        app.insert_resource(CanopyForest { source, species: vec![measured; kinds], models: vec![Some(Arc::new(model)); kinds] });
        set(&mut app, "bigworld.mesh.switch_px", "20");
        let bare = picture(&mut app, false);
        let every = |app: &mut App, unlit: bool| {
            for (_, m) in app.world_mut().resource_mut::<Assets<StandardMaterial>>().iter_mut() {
                m.unlit = unlit;
            }
            if let Some(cards) = app.world_mut().resource_mut::<TreeImpostors>().cards.as_mut() {
                cards.params.atlas.w = u32::from(unlit);
            }
        };
        // Mean luminance over the pixels that are the trees' without light, for every sun.
        let mut arm = |mesh: bool, mesh_light: bool, shade: bool| -> Vec<f32> {
            set(&mut app, "bigworld.mesh.enabled", if mesh { "true" } else { "false" });
            set(&mut app, "bigworld.impostor.enabled", if mesh { "false" } else { "true" });
            set(&mut app, "bigworld.impostor.mesh_light", if mesh_light { "true" } else { "false" });
            set(&mut app, "bigworld.impostor.crown_shade", if shade { "true" } else { "false" });
            picture(&mut app, false);
            every(&mut app, true);
            let shown = picture(&mut app, false);
            let trees: Vec<usize> = (0..shown.len()).filter(|i| (0..3).any(|c| (shown[*i][c] - bare[*i][c]).abs() > 0.02)).collect();
            assert!(trees.len() > 60, "{} pixels", trees.len());
            every(&mut app, false);
            let light = |from: Vec3| {
                for mut at in app.world_mut().query_filtered::<&mut Transform, With<DirectionalLight>>().iter_mut(app.world_mut()) {
                    *at = Transform::from_translation(from).looking_at(Vec3::ZERO, Vec3::Y);
                }
                let lit = picture(&mut app, false);
                trees.iter().map(|i| Vec3::new(0.2126, 0.7152, 0.0722).dot(Vec3::from_slice(&lit[*i][..3]))).sum::<f32>() / trees.len() as f32
            };
            suns.map(|(_, from)| from).map(light).to_vec()
        };
        let (meshes, plain, cards) = (arm(true, false, false), arm(false, false, false), arm(false, true, false));
        let shaded = arm(false, true, true);
        for (i, (name, _)) in suns.iter().enumerate() {
            let [m, p, c, s] = [&meshes, &plain, &cards, &shaded].map(|a| a[i]);
            println!("LIGHT {density}/ha round {round}, shadows {shadows}, sun {name}: meshes {m:.4}, cards {:.2}, with crown_shade {:.2}, without mesh_light {:.2}", c / m, s / m, p / m);
        }
        for ((name, _), (m, c)) in suns.iter().zip(meshes.iter().zip(&shaded)) {
            // A cone of the right mean is not the leaves' own spread: cards that stand upright are off most, by 0.2, under a high sun.
            if (c / m - 1.0).abs() > 0.25 {
                off.push(format!("{density}/ha, round {round}, shadows {shadows}, sun {name}: {c} against {m}"));
            }
        }
    }
    assert!(off.is_empty(), "{off:#?}");
}

/// Rain wets the near trees and, with `bigworld.impostor.wet`, their pictures: what is left of the dry light is the same share in both.
/// Without the switch the pictures stay as they were.
#[test]
#[ignore = "needs a GPU adapter"]
#[allow(clippy::cast_precision_loss, reason = "counts of pixels")]
fn rain_darkens_a_mesh_and_its_card_alike() {
    use sf_surface_bevy::{SurfaceWeatherCamera, SurfaceWeatherPlugin};
    use sf_weather_bevy::{WeatherSite, WorldSurface};
    let climate = sf_weather::ClimateIx(0);
    let (eye, at) = (Vec3::new(128.0, 40.0, 60.0), Vec3::new(128.0, 5.0, -66.0));
    let land = || Land::new(0.0, (DVec2::new(9000.0, 9000.0), 10.0));
    let mut app = app_with(land(), 60.0, eye, at, |app| {
        app.add_plugins(SurfaceWeatherPlugin).init_resource::<WorldSurface>();
    });
    app.insert_resource(WeatherSite { climates: [(climate, 1.0)].into_iter().collect(), altitude: 0.0 });
    let camera = app.world_mut().query_filtered::<Entity, With<TerrainCamera>>().single(app.world()).expect("one");
    app.world_mut().entity_mut(camera).insert(SurfaceWeatherCamera);
    for mut lens in app.world_mut().query_filtered::<&mut Projection, With<TerrainCamera>>().iter_mut(app.world_mut()) {
        if let Projection::Perspective(p) = &mut *lens {
            p.fov = 0.4;
        }
    }
    for mut sun in app.world_mut().query::<&mut DirectionalLight>().iter_mut(app.world_mut()) {
        sun.shadow_maps_enabled = false;
    }
    let (measured, model) = bushy_model(&mut app, true);
    let kinds = Woods::species().len();
    let source = Arc::new(OneTile(Woods { land: Arc::new(land()), density_per_ha: 60.0 }, TileKey::new(0, -1)));
    app.insert_resource(CanopyForest { source, species: vec![measured; kinds], models: vec![Some(Arc::new(model)); kinds] });
    set(&mut app, "bigworld.mesh.switch_px", "20");
    set(&mut app, "bigworld.impostor.mesh_light", "true");
    let rain = |app: &mut App, wet: f32| {
        let mut surface = app.world_mut().resource_mut::<WorldSurface>();
        surface.state.set_climate(climate, sf_surface::Channel::Wet, wet);
        surface.touch();
        picture(app, false)
    };
    let bare = [0.0, 0.5, 1.0].map(|w| rain(&mut app, w));
    // Mean luminance of the trees' pixels: dry, damp, soaked.
    let mut arm = |mesh: bool, wet: bool| -> [f32; 3] {
        set(&mut app, "bigworld.mesh.enabled", if mesh { "true" } else { "false" });
        set(&mut app, "bigworld.impostor.enabled", if mesh { "false" } else { "true" });
        set(&mut app, "bigworld.impostor.wet", if wet { "true" } else { "false" });
        let lit = [0.0, 0.5, 1.0].map(|w| rain(&mut app, w));
        // What differs from the bare ground in every state is a tree.
        let tree = |i: usize| (0..3).all(|w| (0..3).any(|c| (lit[w][i][c] - bare[w][i][c]).abs() > 0.02 * bare[w][i][c]));
        let trees: Vec<usize> = (0..bare[0].len()).filter(|i| tree(*i)).collect();
        assert!(trees.len() > 60, "{} pixels", trees.len());
        lit.map(|p| trees.iter().map(|i| Vec3::new(0.2126, 0.7152, 0.0722).dot(Vec3::from_slice(&p[*i][..3]))).sum::<f32>() / trees.len() as f32)
    };
    let (mesh, dry, wet) = (arm(true, false), arm(false, false), arm(false, true));
    println!("RAIN dry, damp, soaked: meshes {mesh:?}, cards {wet:?}, cards without the switch {dry:?}");
    for i in 1..3 {
        let [m, w, d] = [mesh, wet, dry].map(|a| a[i] / a[0]);
        println!("RAIN left of the dry light: meshes {m:.3}, cards {w:.3}, without the switch {d:.3}");
        assert!(m < 0.97, "rain wets the meshes: {m}");
        assert!((d - 1.0).abs() < 0.01, "off, the pictures stay dry: {d}");
        assert!((w - m).abs() < 0.1, "cards {w} against meshes {m}");
    }
}

/// A wood on level ground from a hill, through all three tiers: neither change-over shows more ground than the tiers beside it.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_wood_has_no_bare_ring_where_its_tiers_change() {
    // Low, where the meshes end; high, where the far forest takes over: a flat look there would end in crowns before it.
    for (high, at_z) in [(45.0, -150.0), (150.0, -420.0)] {
        wood_from(Vec3::new(0.0, high, 0.0), Vec3::new(0.0, 0.0, at_z), high > 100.0);
    }
}

#[allow(clippy::cast_precision_loss, reason = "counts of pixels")]
fn wood_from(eye: Vec3, at: Vec3, far: bool) {
    let mut app = app(Land::new(0.0, (DVec2::new(9000.0, 9000.0), 10.0)), 60.0, eye, at);
    // At 128 lines and this lens a pixel is 1/151 rad: meshes of the smaller species to 130 m, of the taller farther, the far forest from 400 to 700 m.
    let ppr = 0.5 * SIDE as f32 / (0.5 * FOV).tan();
    let crown = Woods::species().iter().map(|s| s.dims.crown_m).sum::<f32>() / Woods::species().len() as f32;
    let tall = Woods::species()[0].dims.height_m;
    for (name, value) in [
        ("bigworld.mesh.switch_px", 20.0_f32),
        ("bigworld.aggregate.switch_px", (ppr * crown / 400.0).max(1.0)),
        ("bigworld.aggregate.end_px", (ppr * crown / 700.0).max(0.25)),
    ] {
        set(&mut app, name, &value.to_string());
    }
    let bare = picture(&mut app, false);
    let side = SIDE as usize;
    // Share of each row of the picture that is not the ground's colour; none where the row is sky.
    let cover = |p: &Picture| -> Vec<f32> {
        let tree = |i: usize| (0..3).any(|c| (p[i][c] - bare[i][c]).abs() > 0.1 * bare[i][c].max(0.02));
        (0..side).map(|y| (0..side).filter(|x| tree(y * side + x)).count() as f32 / side as f32).collect()
    };
    set(&mut app, "bigworld.mesh.enabled", "true");
    unlit(&mut app);
    let meshes = cover(&picture(&mut app, false));
    set(&mut app, "bigworld.impostor.enabled", "true");
    picture(&mut app, false);
    cards_unlit(&mut app);
    let single = cover(&picture(&mut app, false));
    let all = cover(&picture(&mut app, true));
    let reach = app.world().resource::<TreeImpostors>().cards.as_ref().expect("kept").params.reach;
    let away = |y: usize| hit(eye, at, SIDE / 2, u32::try_from(y).expect("a row"), 0.0).map(|p| p.as_vec2().distance(Vec2::new(eye.x, eye.z)).hypot(eye.y));
    let rows: Vec<(f32, usize)> = (0..side).filter_map(|y| away(y).filter(|d| *d < 1.3 * reach.y).map(|d| (d, y))).collect();
    let mean = |c: &[f32], from: f32, to: f32| {
        let of: Vec<f32> = rows.iter().filter(|(d, _)| (from..to).contains(d)).map(|(_, y)| c[*y]).collect();
        (of.iter().sum::<f32>() / of.len() as f32, of.iter().copied().fold(1.0, f32::min), of.len())
    };
    let mesh_end = reach.z * tall;
    println!("reach {reach:?}, meshes of species 0 end at {mesh_end} m");
    for (d, y) in rows.iter().step_by(4) {
        println!("{d:.0} m: meshes {:.2}, with cards {:.2}, all {:.2}", meshes[*y], single[*y], all[*y]);
    }
    // One row of 128 pixels crosses some twenty crowns: its cover scatters by about a tenth, two of those are allowed. Cover only
    // grows with the slant of the view, so rows past a change-over cover at least what those before it do.
    let (before, past, alone) = if far {
        (mean(&all, 0.0, reach.x), mean(&all, reach.x, 1.3 * reach.y), mean(&single, 1.05 * reach.y, 1.3 * reach.y))
    } else {
        (mean(&all, 0.0, 0.9 * mesh_end), mean(&all, 0.9 * mesh_end, reach.x), mean(&meshes, reach.x, reach.y))
    };
    println!("cover: before {before:.2?}, past {past:.2?}, there without the next tier {alone:.2?} (mean, least row, rows)");
    assert!(before.2 > 20 && past.2 > 10 && before.0 > 0.2 && past.1 > before.0 - 0.2, "{before:?} {past:?}");
    assert!(alone.0 < 0.3, "the next tier is what covers the ground there: {alone:?}");
    if far {
        return;
    }
    // Trees and cards that leave and come in over half the meshes' reach: together they cover what they did, the meshes alone thin
    // out to nothing at the end.
    set(&mut app, "bigworld.fade_band", "0.5");
    let under = cover(&picture(&mut app, false));
    set(&mut app, "bigworld.mesh.fade_out", "true");
    // The new batches' pipelines first; the cards' colours without light once more.
    picture(&mut app, false);
    let crossed = cover(&picture(&mut app, false));
    set(&mut app, "bigworld.impostor.enabled", "false");
    let thinned = cover(&picture(&mut app, false));
    for (d, y) in rows.iter().step_by(4) {
        println!("{d:.0} m: meshes {:.2}, on their way out {:.2}, card under mesh {:.2}, both dithered {:.2}", meshes[*y], thinned[*y], under[*y], crossed[*y]);
    }
    // A crown hides the ground far behind its foot, so the rows that show the band lie beyond it.
    let near = |c: &[f32]| mean(c, 0.0, 0.65 * mesh_end).0;
    let band = |c: &[f32]| mean(c, 1.3 * mesh_end, 2.7 * mesh_end).0;
    let (before, under, both, thin, alone) = (near(&under), band(&under), band(&crossed), band(&thinned), band(&meshes));
    println!("in the band: card under mesh {under:.3}, both dithered {both:.3}, meshes alone {alone:.3}, dithered alone {thin:.3}; before it {before:.3} and {:.3}", near(&crossed));
    assert!((near(&crossed) - before).abs() < 0.02, "before the band nothing changes");
    assert!(both > 0.97 * under, "no holes: {both} against {under}");
    assert!(thin < 0.7 * alone && thin > 0.2 * alone, "the meshes thin out: {thin} of {alone}");
}

/// One tree upright in the middle of its tile.
struct OneTree;

impl InstanceSource for OneTree {
    fn tile(&self, key: TileKey, tile_m: f32, out: &mut Vec<Instance>) {
        if key == TileKey::new(0, -1) {
            out.push(Instance { pos: [0.5 * tile_m, 0.0, 0.5 * tile_m], yaw: 1.0, up: [0.0, 1.0, 0.0], scale: 1.0, species: 0, seed: 1, flags: 0 });
        }
    }
    fn max_scale(&self) -> f32 {
        1.0
    }
}

/// A steady strong wind from the left: the tree leans to the right as a mesh and as a card, its top by the same pixels, and its
/// foot stays. The passes with motion vectors and the sun's shadow maps draw it (a pipeline or a binding that fails panics).
#[test]
#[ignore = "needs a GPU adapter"]
#[allow(clippy::cast_precision_loss, reason = "counts of pixels")]
fn the_wind_leans_a_mesh_and_its_card_alike() {
    let (eye, at) = (Vec3::new(128.0, 6.0, -90.0), Vec3::new(128.0, 6.0, -128.0));
    let mut app = app(Land::new(0.0, (DVec2::new(9000.0, 9000.0), 10.0)), 0.0, eye, at);
    let camera = app.world_mut().query_filtered::<Entity, With<TerrainCamera>>().single(app.world()).expect("one");
    let lens = Projection::Perspective(PerspectiveProjection { fov: 0.4, near: 0.1, far: 60_000.0, ..default() });
    app.world_mut().entity_mut(camera).insert((lens, bevy::core_pipeline::prepass::MotionVectorPrepass));
    let (measured, model) = bushy_model(&mut app, true);
    let kinds = Woods::species().len();
    app.insert_resource(CanopyForest { source: Arc::new(OneTree), species: vec![measured; kinds], models: vec![Some(Arc::new(model)); kinds] });
    let bare = picture(&mut app, false);
    // Only the lean stands still.
    for name in ["sway", "branch", "leaf"] {
        set(&mut app, &format!("bigworld.wind.{name}"), "0");
    }
    set(&mut app, "bigworld.wind.lean", "0.01");
    // Of the tree's highest and lowest five rows, the middle of their pixels.
    let mut ends = |mesh: bool, wind: bool| -> [f32; 2] {
        set(&mut app, "bigworld.mesh.enabled", if mesh { "true" } else { "false" });
        set(&mut app, "bigworld.impostor.enabled", if mesh { "false" } else { "true" });
        set(&mut app, "bigworld.wind.enabled", if wind { "true" } else { "false" });
        picture(&mut app, false);
        let shown = picture(&mut app, false);
        let side = SIDE as usize;
        let row = |y: usize| (0..side).filter(|x| (0..3).any(|c| (shown[y * side + x][c] / bare[y * side + x][c] - 1.0).abs() > 0.1)).map(|x| x as f32).collect::<Vec<f32>>();
        // Above the horizon's line of the ground's own shade: the camera looks level, so the lower half has the tree's shadow.
        let rows: Vec<Vec<f32>> = (0..side).map(row).filter(|r| !r.is_empty()).collect();
        assert!(rows.len() > 60, "mesh {mesh}, wind {wind}: {} rows", rows.len());
        let mean = |rows: &[Vec<f32>]| rows.concat().iter().sum::<f32>() / rows.concat().len() as f32;
        let from = |share: usize| mean(&rows[rows.len() * share / 100..][..5]);
        println!("WIND mesh {mesh}, wind {wind}: {} rows, top {:.1}, low {:.1}", rows.len(), from(0), from(80));
        [from(0), from(80)]
    };
    let [mesh, card] = [true, false].map(|m| {
        let (calm, blown) = (ends(m, false), ends(m, true));
        [blown[0] - calm[0], blown[1] - calm[1]]
    });
    assert!(mesh[0] > 4.0 && (mesh[0] - card[0]).abs() < 2.0, "{mesh:?} {card:?}");
    assert!(mesh[1].abs() < 0.3 * mesh[0] && card[1].abs() < 0.3 * mesh[0], "{mesh:?} {card:?}");
}
