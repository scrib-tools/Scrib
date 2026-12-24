//! The impostors without a GPU: their shaders link against the vendored `bevy_pbr` and validate for every def set (as
//! `sf_lod_bevy`'s `shader_tests.rs`), a species' pictures and blocks hold what the shaders expect, and every setting
//! reaches the material.

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::Arc;

use bevy_app::{App, TaskPoolPlugin};
use bevy_asset::{AssetApp, AssetPlugin, Assets};
use bevy_camera::primitives::MeshAabb;
use bevy_camera::{Camera, PerspectiveProjection, Projection, RenderTargetInfo};
use bevy_image::Image;
use bevy_math::{DVec3, UVec2, Vec3};
use bevy_mesh::Mesh;
use bevy_render::storage::ShaderBuffer;
use bevy_shader::Shader;
use bevy_transform::components::GlobalTransform;
use naga::ShaderStage::{Fragment, Vertex};
use sf_bigworld::{CanopySpecies, InstanceSource, SpeciesDims, StandInShape, SyntheticForest, TileKey, canopy_math, stand_in};
use sf_lod::ImpostorSettings;
use sf_lod_bevy::DEPTH_EQUAL_MAIN_DEF;
use sf_terrain_bevy::TerrainCamera;
use sf_tunables_bevy::sf_tunables::SetBy;
use sf_tunables_bevy::{SetTunable, TunablesPlugin};
use wesl::syntax::{ModulePath, PathOrigin};

use crate::blocks::TreeBlock;
use crate::impostor::{CLUSTER_CARDS, TreeImpostors, capture_species, cluster_mesh};
use crate::upload::SLOT_BYTES;
use crate::{CanopyForest, TreeImpostorMaterial, TreeImpostorsPlugin};

const CRATE: &str = env!("CARGO_MANIFEST_DIR");

/// Bevy's integer defs the shaders read through `constants::` (values as the 0.20 pipelines set
/// them on desktop; only their presence and type matter here).
const CONSTANTS: &str = "\
const MATERIAL_BIND_GROUP = 3;
const MAX_CASCADES_PER_LIGHT = 4;
const MAX_DIRECTIONAL_LIGHTS = 10;
const MAX_RECT_LIGHTS = 16;
const PER_OBJECT_BUFFER_BATCH_SIZE = 64;
const SAMPLES_PER_SLICE_SIDE = 3;
const SLICE_COUNT = 3;
const SORTED_FRAGMENT_MAX_COUNT = 8;
const SCREEN_SPACE_SPECULAR_TRANSMISSION_BLUR_TAPS = 8;
const TONEMAPPING_LUT_TEXTURE_BINDING_INDEX = 20;
const TONEMAPPING_LUT_SAMPLER_BINDING_INDEX = 21;
const SF_WIND_GROUP = 3;
const SF_WIND_BINDING = 101;
";

/// Module paths to files: the vendored Bevy crates, the atlas library and this crate.
struct Files;

impl wesl::Resolver for Files {
    fn resolve_source<'a>(&'a self, path: &ModulePath) -> Result<Cow<'a, str>, wesl::error::ResolveError> {
        let missing = |why: &str| wesl::error::ResolveError::ModuleNotFound(path.clone(), why.to_string());
        let PathOrigin::Package(package) = &path.origin else {
            return Err(missing("not a package path"));
        };
        // Imports from inside a package arrive as `importer/package` (bevy_shader canonical_path).
        let package = package.rsplit('/').next().unwrap_or(package);
        if package == "constants" && path.components.is_empty() {
            return Ok(Cow::Borrowed(CONSTANTS));
        }
        if package == "sf_wind" {
            return Ok(Cow::Borrowed(sf_wind_bevy::sf_wind::WESL));
        }
        let root = PathBuf::from(CRATE);
        let mut file = match package {
            "bevy_pbr" | "bevy_render" | "bevy_core_pipeline" => root.join("../../vendor").join(package).join("src"),
            "sf_bigworld_bevy" => root.join("src"),
            "sf_wind_bevy" => root.join("../sf_wind_bevy/src"),
            "sf_lod_bevy" => root.join("../sf_lod_bevy/src"),
            "sf_surface_bevy" => root.join("../sf_surface_bevy/src"),
            "sf_render_order_bevy" => root.join("../sf_render_order_bevy/src"),
            _ => return Err(missing("unknown package")),
        };
        for c in &path.components {
            file.push(c);
        }
        for ext in ["wesl", "wgsl"] {
            if let Ok(src) = std::fs::read_to_string(file.with_extension(ext)) {
                return Ok(Cow::Owned(src));
            }
        }
        Err(missing(&format!("no file {}", file.display())))
    }

    /// As `bevy_shader`'s resolver: `importer/package` is `package` (one module, one type).
    fn canonical_path(&self, path: &ModulePath) -> ModulePath {
        match &path.origin {
            PathOrigin::Package(p) if p.contains('/') => ModulePath {
                origin: PathOrigin::Package(p.rsplit('/').next().unwrap_or(p).to_string()),
                components: path.components.clone(),
            },
            _ => path.clone(),
        }
    }
}

/// Links `module` with `defs` on and validates the result; the error names the defs.
fn compile(module: &str, defs: &[&str]) -> Result<naga::Module, String> {
    let mut parts = module.split("::");
    let path = ModulePath {
        origin: PathOrigin::Package(parts.next().unwrap_or_default().to_string()),
        components: parts.map(str::to_string).collect(),
    };
    let mut options = wesl::CompileOptions { imports: true, condcomp: true, visibility: false, strip: true, ..wesl::CompileOptions::default() };
    for d in defs {
        options.features.flags.insert((*d).to_string(), true.into());
    }
    let wgsl = wesl::compile(&path, &options, &Files)
        .map_err(|e| format!("{module} {defs:?}: link: {}", e.diagnostic().render_plain()))?
        .to_string();
    let parsed = naga::front::wgsl::parse_str(&wgsl).map_err(|e| format!("{module} {defs:?}: parse: {}", e.emit_to_string(&wgsl)))?;
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&parsed)
        .map_err(|e| format!("{module} {defs:?}: validate: {}", e.emit_to_string(&wgsl)))?;
    Ok(parsed)
}

const MAIN: &str = "sf_bigworld_bevy::shaders::tree_impostor";
const PREPASS: &str = "sf_bigworld_bevy::shaders::tree_impostor_prepass";

/// The main-pass pipeline of an alpha-masked material (Bevy 0.20 `mesh.rs`).
const BASE: &[&str] = &["MESH_PIPELINE", "MAY_DISCARD"];

/// The view features a game turns on.
const HIGH: &[&str] = &[
    "DEPTH_PREPASS",
    "NORMAL_PREPASS",
    "MOTION_VECTOR_PREPASS",
    "SCREEN_SPACE_AMBIENT_OCCLUSION",
    "CONTACT_SHADOWS",
    "ENVIRONMENT_MAP",
    "DISTANCE_FOG",
    "ATMOSPHERE",
    "SHADOW_FILTER_METHOD_TEMPORAL",
    "VIEW_PROJECTION_PERSPECTIVE",
    "TONEMAP_IN_SHADER",
];

const EQUAL: &[&str] = &[DEPTH_EQUAL_MAIN_DEF];

/// Camera prepasses: depth only, normals, motion vectors, both. No shadow view draws the cards.
const PASSES: &[&[&str]] = &[
    &["DEPTH_PREPASS"],
    &["DEPTH_PREPASS", "NORMAL_PREPASS", "PREPASS_FRAGMENT"],
    &["DEPTH_PREPASS", "MOTION_VECTOR_PREPASS", "PREPASS_FRAGMENT"],
    &["DEPTH_PREPASS", "NORMAL_PREPASS", "MOTION_VECTOR_PREPASS", "PREPASS_FRAGMENT"],
];

fn set(parts: &[&[&'static str]]) -> Vec<&'static str> {
    parts.iter().flat_map(|p| p.iter().copied()).collect()
}

/// Whether any function of the linked module (unused ones are stripped) can discard.
fn discards(module: &naga::Module) -> bool {
    fn block(b: &naga::Block) -> bool {
        b.iter().any(|s| match s {
            naga::Statement::Kill => true,
            naga::Statement::Block(b) => block(b),
            naga::Statement::If { accept, reject, .. } => block(accept) || block(reject),
            naga::Statement::Switch { cases, .. } => cases.iter().any(|c| block(&c.body)),
            naga::Statement::Loop { body, continuing, .. } => block(body) || block(continuing),
            _ => false,
        })
    }
    module.functions.iter().any(|(_, f)| block(&f.body)) || module.entry_points.iter().any(|e| block(&e.function.body))
}

/// Both passes link and validate for every def set. The cut-out is decided in the prepass, and in the main pass only where
/// that does not test depth-equal (fill rule 5).
#[test]
fn the_shaders_validate_and_cut_out_once() {
    let mut sets: Vec<(&str, Vec<&str>, bool)> =
        vec![(MAIN, set(&[BASE]), true), (MAIN, set(&[BASE, HIGH]), true), (MAIN, set(&[BASE, HIGH, EQUAL]), false)];
    for more in HIGH {
        sets.push((MAIN, set(&[BASE, &["DEPTH_PREPASS"], EQUAL, &[*more]]), false));
    }
    sets.extend(PASSES.iter().map(|p| (PREPASS, set(&[&["PREPASS_PIPELINE", "MAY_DISCARD"], p]), true)));
    let windy: Vec<_> = sets.iter().map(|(module, defs, cuts)| (*module, set(&[defs, &["TREE_WIND"]]), *cuts)).collect();
    sets.extend(windy);
    // Rain, in views with surface weather and without.
    for light in [&[][..], HIGH] {
        for weather in [&["TREE_WET"][..], &["SURFACE_WEATHER"], &["TREE_WET", "SURFACE_WEATHER"]] {
            sets.push((MAIN, set(&[BASE, light, weather]), true));
        }
    }
    let mut failures = Vec::new();
    for (module, defs, cuts) in &sets {
        match compile(module, defs) {
            Ok(m) => {
                for (name, stage) in [("vertex", Vertex), ("fragment", Fragment)] {
                    if !m.entry_points.iter().any(|e| e.name == name && e.stage == stage) {
                        failures.push(format!("{module} {defs:?}: no `{name}` entry point"));
                    }
                }
                if discards(&m) != *cuts {
                    failures.push(format!("{module} {defs:?}: discards {}", !cuts));
                }
            }
            Err(e) => failures.push(e),
        }
    }
    assert!(failures.is_empty(), "{} of {} failed:\n{}", failures.len(), sets.len(), failures.join("\n\n"));
}

/// The near trees' vertex stages in the wind, for the layouts a cooked model, a stand-in and a compressed mesh have.
#[test]
fn the_near_trees_shaders_validate_in_the_wind() {
    const MODEL: &[&str] = &["VERTEX_POSITIONS", "VERTEX_NORMALS", "VERTEX_UVS", "VERTEX_UVS_A", "VERTEX_TANGENTS", "TREE_WIND_PAINT"];
    const PACKED: &[&str] = &["VERTEX_POSITIONS_COMPRESSED", "VERTEX_NORMALS_COMPRESSED", "VERTEX_UVS_A_COMPRESSED", "VERTEX_TANGENTS_COMPRESSED"];
    const PLAIN: &[&str] = &["VERTEX_POSITIONS", "VERTEX_NORMALS", "VERTEX_COLORS"];
    const FADES: &[&str] = &["VISIBILITY_RANGE_DITHER"];
    let mut failures = Vec::new();
    for mesh in [set(&[MODEL]), set(&[MODEL, PACKED]), set(&[PLAIN]), set(&[MODEL, FADES])] {
        let mut check = |module: &str, defs: Vec<&str>| match compile(module, &defs) {
            Ok(m) if m.entry_points.iter().any(|e| e.name == "vertex" && e.stage == Vertex) => {}
            Ok(_) => failures.push(format!("{module} {defs:?}: no vertex stage")),
            Err(e) => failures.push(e),
        };
        for view in [&[][..], HIGH] {
            check("sf_bigworld_bevy::shaders::near_tree", set(&[BASE, &["VERTEX_OUTPUT_INSTANCE_INDEX"], &mesh, view]));
        }
        for pass in PASSES.iter().copied().chain([&["DEPTH_PREPASS", "UNCLIPPED_DEPTH_ORTHO_EMULATION", "PREPASS_FRAGMENT"][..]]) {
            let normals: &[&str] = if pass.contains(&"NORMAL_PREPASS") { &["NORMAL_PREPASS_OR_DEFERRED_PREPASS"] } else { &[] };
            check("sf_bigworld_bevy::shaders::near_tree_prepass", set(&[&["PREPASS_PIPELINE", "VERTEX_OUTPUT_INSTANCE_INDEX"], &mesh, pass, normals]));
        }
    }
    assert!(failures.is_empty(), "{} failed:\n{}", failures.len(), failures.iter().take(3).cloned().collect::<Vec<_>>().join("\n\n"));
}

fn species() -> Vec<CanopySpecies> {
    [(12.0, 8.0), (24.0, 6.0)]
        .map(|(height_m, crown_m)| CanopySpecies { dims: SpeciesDims { height_m, crown_m }, albedo: [0.05, 0.1, 0.02], rho: 1.5 })
        .into()
}

const SMALL: ImpostorSettings = ImpostorSettings { mode: sf_lod::OctaMode::Hemi, frames: 4, frame_px: 32, supersample: 2 };

/// The pictured sphere holds the whole stand-in, and every picture shows a tree whose edge stays inside its frame.
#[test]
fn a_species_is_pictured_whole_from_every_side() {
    for s in species() {
        let shape = StandInShape::default();
        let (atlas, card) = capture_species(&s, &shape, &SMALL);
        let middle = Vec3::Y * card.middle_m;
        assert!(stand_in(&s, &shape).positions.iter().all(|p| Vec3::from(*p).distance(middle) <= card.radius_m));
        assert_eq!(card.height_m.to_bits(), s.dims.height_m.to_bits());
        let side = SMALL.atlas_px();
        let covered = |x: u32, y: u32| atlas.albedo[((y * side + x) * 4 + 3) as usize] > 127;
        // No side is smaller than the crown from above, a circle; half of it, for a ten-sided crown on 32 texels.
        let least = 0.5 * std::f32::consts::FRAC_PI_4 * (32.0 * s.dims.crown_m / (2.0 * card.radius_m)).powi(2);
        for frame in 0..16_u32 {
            let count = (0..32 * 32).filter(|i| covered(frame % 4 * 32 + i % 32, frame / 4 * 32 + i / 32)).count();
            #[allow(clippy::cast_precision_loss, reason = "a thousand texels")]
            let count = count as f32;
            assert!(count > least && count < 900.0, "frame {frame} of a {} m tree: {count} texels, at least {least}", s.dims.height_m);
        }
    }
    let none = CanopySpecies { dims: SpeciesDims { height_m: 5.0, crown_m: 0.0 }, ..species()[0] };
    assert!(capture_species(&none, &StandInShape::default(), &SMALL).1.radius_m <= 0.0, "a species without a crown is no tree");
}

/// The mesh's bounds are the cube a slot's matrix makes into the block's box, and its cards are numbered.
#[test]
fn a_cluster_is_numbered_cards_in_a_cube() {
    let mesh = cluster_mesh();
    let bounds = mesh.get_aabb().expect("positions");
    assert_eq!((bounds.center, bounds.half_extents), (Vec3::ZERO.into(), Vec3::ONE.into()));
    assert_eq!((mesh.count_vertices(), mesh.indices().map(bevy_mesh::Indices::len)), (4 * CLUSTER_CARDS as usize, Some(6 * CLUSTER_CARDS as usize)));
}

/// A block holds every tree of its tile, in the order they leave in; every card lies in its box; its slots name its clusters.
#[test]
#[allow(clippy::cast_possible_truncation, reason = "a small tile")]
#[allow(clippy::float_cmp, reason = "copied, not computed")]
fn a_block_holds_its_tile() {
    let wood = SyntheticForest { seed: 3, density_per_ha: 60.0, species_count: 2, scale: [0.7, 1.3], relief_m: 40.0, relief_wavelength_m: 500.0 };
    let cards: Vec<_> = species().iter().map(|s| capture_species(s, &StandInShape::default(), &SMALL).1).collect();
    let (key, tile_m) = (TileKey::new(-3, 7), 256.0);
    let mut trees = Vec::new();
    wood.tile(key, tile_m, &mut trees);
    let placed = trees.clone();
    let block = TreeBlock::pack(key, tile_m, &mut trees, &cards);
    let clusters = block.clusters_active(1.0);
    assert_eq!((block.count as usize, clusters), (placed.len(), block.count.div_ceil(CLUSTER_CARDS)));
    assert!(clusters > 2);

    // As the vertex shader reads the clusters: a header each, then its trees.
    let mut words: Vec<[u32; 4]> = Vec::new();
    let (mut low, mut high) = (0.0, 0.0);
    for i in 0..clusters {
        let cluster: Vec<u32> = block.cluster(i as usize).as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect();
        (low, high) = (f32::from_bits(cluster[0]), f32::from_bits(cluster[1]));
        let count = block.trees_in(i + 1) - block.trees_in(i);
        assert_eq!((cluster[2], cluster[3], cluster.len()), (count, 0, 4 * (1 + count as usize)));
        words.extend(cluster[4..].as_chunks::<4>().0);
    }
    assert_eq!(words.len(), placed.len());
    // The clusters that are active hold every tree that stays, and none does without one.
    for keep in [0.0, 0.01, 0.3, 0.77, 1.0] {
        let stay = placed.iter().filter(|t| canopy_math::rank(t.seed) < keep).count();
        assert_eq!(block.clusters_active(keep) as usize, stay.div_ceil(CLUSTER_CARDS as usize), "{keep}");
    }
    assert!(block.nearest(block.middle) <= 0.0 && (block.nearest(block.middle + DVec3::X * 200.0) - 72.0).abs() < 1e-9);

    let mut last = 0.0;
    let mut feet = Vec::new();
    for w in &words {
        let rank = canopy_math::rank((w[2] >> 16) as u16);
        assert!(rank >= last, "sorted by rank");
        last = rank;
        // As the vertex shader places it: from the slot's place, the tile's middle.
        #[allow(clippy::cast_precision_loss, reason = "16 bits")]
        let q = [w[0] & 0xffff, w[1] & 0xffff, w[0] >> 16].map(|v| v as f32 / 65_535.0);
        let foot = Vec3::new((q[0] - 0.5) * tile_m, low + q[1] * (high - low), (q[2] - 0.5) * tile_m);
        feet.push(block.middle + foot.as_dvec3());
    }
    let [x, z] = key.min_corner(tile_m);
    for t in &placed {
        let at = DVec3::new(x, 0.0, z) + Vec3::from(t.pos).as_dvec3();
        assert!(feet.iter().any(|f| f.distance(at) < 0.005), "{at}");
        let c = cards[usize::from(t.species)];
        let far = (at - block.middle).as_vec3() + Vec3::Y * c.middle_m * t.scale;
        assert!((far.abs() + c.radius_m * t.scale).cmple(block.half + 1e-3).all(), "a card outside the box");
    }

    let mut slots = Vec::new();
    block.push_slot(&mut slots, 5, block.middle - DVec3::new(1.0, 2.0, 3.0));
    let slot: Vec<u32> = slots.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect();
    assert_eq!(slots.len(), SLOT_BYTES);
    assert_eq!([slot[3], slot[7], slot[11]].map(f32::from_bits), [1.0, 2.0, 3.0]);
    assert_eq!([slot[0], slot[5], slot[10]].map(f32::from_bits), block.half.to_array());
    assert_eq!((slot[12], slot[13]), (1, 5));
}

pub(crate) fn app() -> App {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default(), TunablesPlugin))
        .init_asset::<Mesh>()
        .init_asset::<Image>()
        .init_asset::<Shader>()
        .init_asset::<ShaderBuffer>()
        .add_plugins((crate::NearTreesPlugin, crate::CanopyPlugin, TreeImpostorsPlugin));
    let wood = SyntheticForest { seed: 3, density_per_ha: 60.0, species_count: 2, scale: [0.7, 1.3], relief_m: 0.0, relief_wavelength_m: 0.0 };
    app.insert_resource(CanopyForest { source: Arc::new(wood), species: species(), models: Vec::new() });
    let mut camera = Camera::default();
    camera.computed.target_info = Some(RenderTargetInfo { physical_size: UVec2::new(1600, 1000), scale_factor: 1.0 });
    let lens = Projection::Perspective(PerspectiveProjection { fov: 1.0, ..PerspectiveProjection::default() });
    app.world_mut().spawn((camera, lens, TerrainCamera, GlobalTransform::default()));
    app.finish();
    app.cleanup();
    app
}

pub(crate) fn change(app: &mut App, name: &str, value: &str) {
    app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    app.update();
}

/// The material once the pictures are there.
pub(crate) fn shown(app: &mut App) -> TreeImpostorMaterial {
    for _ in 0..5000 {
        app.update();
        if let Some(cards) = &app.world().resource::<TreeImpostors>().cards {
            return app.world().resource::<Assets<TreeImpostorMaterial>>().get(&cards.material).expect("kept").clone();
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("no pictures");
}

/// Off there is nothing; on, every setting changes the material, and only those of the pictures take new ones.
#[test]
fn every_setting_reaches_the_cards() {
    let mut app = app();
    app.update();
    let idle = |app: &App| app.world().resource::<TreeImpostors>().cards.is_none() && app.world().resource::<Assets<TreeImpostorMaterial>>().is_empty();
    assert!(idle(&app), "off by default");
    // Small pictures: this test takes them several times.
    change(&mut app, "bigworld.impostor.frames", "4");
    change(&mut app, "bigworld.impostor.frame_px", "17");
    change(&mut app, "bigworld.impostor.enabled", "true");
    let mut old = shown(&mut app);
    assert_eq!((old.params.atlas.x, old.params.atlas.z, old.depth_equal), (4, 32, true));
    assert!(old.params.reach.z <= 0.0, "no meshes to come in under");
    for (name, value, pictures) in [
        ("bigworld.mesh.enabled", "true", false),
        ("bigworld.mesh.switch_px", "50", false),
        ("bigworld.mesh.update_m", "3", false),
        ("bigworld.fade_band", "0.3", false),
        ("bigworld.aggregate.switch_px", "6", false),
        ("bigworld.aggregate.end_px", "2", false),
        ("bigworld.canopy.roughness", "0.7", false),
        ("bigworld.impostor.alpha_cutoff", "0.3", false),
        ("bigworld.impostor.depth_equal", "false", false),
        ("bigworld.impostor.frames", "5", true),
        ("bigworld.impostor.frame_px", "16", true),
        ("bigworld.stand_in.trunk_width", "0.2", true),
        ("bigworld.stand_in.trunk_albedo", "0.5,0.5,0.5", true),
    ] {
        change(&mut app, name, value);
        let new = shown(&mut app);
        assert!(new.params != old.params || new.species != old.species || new.depth_equal != old.depth_equal || pictures, "{name}: the material is the same");
        assert_eq!(new.albedo != old.albedo, pictures, "{name}: new pictures");
        old = new;
    }
    assert!(!old.wet, "dry by default");
    change(&mut app, "bigworld.impostor.wet", "true");
    assert!(shown(&mut app).wet, "the switch reaches the pipeline's key");
    change(&mut app, "bigworld.impostor.enabled", "false");
    app.update();
    app.update();
    assert!(idle(&app), "off again: nothing is kept");
}

/// `cargo test -p sf_bigworld_bevy --lib picture_time -- --ignored --nocapture`
#[test]
#[ignore = "measurement: time to picture one species at the default settings, one thread"]
fn picture_time() {
    let settings = crate::TreeImpostorsSettings::default().capture();
    for s in species() {
        let start = std::time::Instant::now();
        let (atlas, _) = capture_species(&s, &StandInShape::default(), &settings);
        println!("{settings:?}: {:.0} ms, {} bytes", start.elapsed().as_secs_f64() * 1e3, atlas.albedo.len() + atlas.normal_depth.len());
    }
}
