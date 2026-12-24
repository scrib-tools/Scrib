//! What the owner's BW-far check asks is there to see (CONTRIBUTING "A check is proven reachable first"), in the shipped
//! `levels/forest-lab.ron`: its trees stand on its land, it plants the far forest and nothing else does, the scene turns the
//! switch on, each camera sees woods where the far forest draws them, and its species' models come from the bake.

#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // metres to f32, block indices

use std::path::Path;
use std::sync::Arc;

use bevy::asset::io::memory::{Dir, MemoryAssetReader};
use bevy::asset::io::AssetSourceBuilder;
use bevy::prelude::*;
use glam::DVec2;
use mw_assets::SharedVfs;
use sf_bigworld_bevy::sf_bigworld::{Instance, InstanceSource, TileKey, tunables};
use sf_bigworld_bevy::{CanopyForest, ForestDensity};
use sf_level::{Land, Level};
use sf_model::{Aabb, Cooked, CookedLod, CookedModel, CookedSubmesh, Material, Vertex};
use sf_records::{RecordDb, RecordId};
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_terrain_bevy::sf_terrain::{TerrainTiles, TileCoord};
use sf_vfs::{MemSource, Vfs};
use sf_world_bevy::ModelMaterials;
use tes3::esp::Static;

use super::scatter::{self, LevelTrees};

const TILE_M: f32 = 256.0;

fn level() -> Level {
    crate::level::find("forest-lab").expect("the forest lab parses").1
}

fn land() -> Arc<Land> {
    Arc::new(level().land.expect("a land"))
}

fn trees(land: &Arc<Land>, density: f32, at: DVec2) -> Vec<(DVec2, Instance)> {
    let key = TileKey::containing(at.x, at.y, TILE_M);
    let mut out = Vec::new();
    LevelTrees::new(land.clone(), ForestDensity(density)).expect("a scatter").tile(key, TILE_M, &mut out);
    let corner = DVec2::from(key.min_corner(TILE_M));
    out.into_iter().map(|t| (corner + DVec2::new(f64::from(t.pos[0]), f64::from(t.pos[2])), t)).collect()
}

fn wooded(land: &Land, p: DVec2) -> bool {
    land.scatter.as_ref().is_some_and(|s| s.grows(p, land.height(p)))
}

#[test]
fn trees_stand_on_the_ground_and_only_where_they_grow() {
    let land = land();
    let scatter = land.scatter.as_ref().expect("a scatter");
    let clearing = scatter.clearings[0];
    let mut seen = vec![0_usize; scatter.species.len()];
    for at in [DVec2::new(3000.0, 3000.0), clearing.at + DVec2::X * clearing.radius, DVec2::new(600.0, 1100.0), DVec2::new(15_990.0, 0.0)] {
        for (p, t) in trees(&land, 1.0, at) {
            assert!((f64::from(t.pos[1]) - land.height(p)).abs() < 1e-3 && p.x <= 16_000.0, "{p}: {t:?}");
            assert!(p.distance(clearing.at) > clearing.radius && t.pos[1] <= 425.0, "{p}: {t:?}");
            seen[usize::from(t.species)] += 1;
        }
    }
    assert!(seen[0] > seen[1] && seen[1] > 100, "both species by their shares: {seen:?}");
    assert!(trees(&land, 1.0, clearing.at).is_empty(), "the clearing is bare");
    assert!(trees(&land, 1.0, DVec2::new(600.0, 1600.0)).is_empty(), "the top is bare");
}

#[test]
fn the_density_changes_the_count_and_moves_no_tree() {
    let land = land();
    let at = DVec2::new(3000.0, 3000.0);
    let [none, half, one, two] = [0.0, 0.5, 1.0, 2.0].map(|d| trees(&land, d, at));
    assert!(none.is_empty());
    assert!(half.iter().all(|t| one.contains(t)) && one.iter().all(|t| two.contains(t)));
    let per_ha = |n: usize| f64::from(u32::try_from(n).expect("few")) / (256.0 * 256.0 / 1e4);
    for (set, want) in [(&half, 110.0), (&one, 220.0), (&two, 440.0)] {
        assert!((per_ha(set.len()) / want - 1.0).abs() < 0.12, "{} a hectare, {want} asked", per_ha(set.len()));
    }
}

/// The level names its models by record: the ids the towns' gardens plant too (`worldgen/town-gardens.toml`).
#[test]
fn the_species_list_models_that_their_records_lead_to() {
    let mut level = level();
    let listed = |level: &Level| -> Vec<Vec<String>> {
        let scatter = level.land.as_ref().and_then(|l| l.scatter.as_ref()).expect("a scatter");
        scatter.species.iter().map(|s| s.models.iter().map(|m| m.model.clone()).collect()).collect()
    };
    let ids = listed(&level);
    assert!(ids.iter().all(|s| !s.is_empty()), "{ids:?}");
    let gardens = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../worldgen/town-gardens.toml")).expect("in the repo");
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).expect("registers");
    let src = db.add_source("base", &[]);
    for id in ids.iter().flatten() {
        assert!(gardens.contains(&format!("id = \"{id}\"")), "{id}");
        if id != "flora_tree_ai_04" {
            db.define(src, RecordId::new(id), Static { id: id.clone(), mesh: format!("F\\{id}.NIF"), ..Static::default() }).expect("defines");
        }
    }
    scatter::resolve_models(&mut level, &db);
    // A record the content lacks keeps its id; its trees are stand-ins.
    assert_eq!(listed(&level), [vec!["meshes/f/flora_tree_ai_01.nif", "meshes/f/flora_tree_ai_02.nif"], vec!["flora_tree_ai_04"]]);
}

/// A trunk and an alpha-tested leaf quad 8 m up, both from both sides; the coarser level has the leaves one side less.
fn made_up_tree() -> CookedModel {
    let quad = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let vertex = |position, uv| Vertex { position, normal: [0.0, 1.0, 0.0], uv, color: [255; 4] };
    let leaf = quad.map(|[u, v]| vertex([4.0 * u - 2.0, 8.0, 4.0 * v - 2.0], [u, v]));
    let trunk = quad.map(|[u, v]| vertex([0.4 * u - 0.2, 8.0 * v, 0.0], [u, v]));
    let (one, both) = ([0, 2, 1, 0, 3, 2], [0, 2, 1, 0, 3, 2, 0, 1, 2, 0, 2, 3]);
    let part = |material, at: &[Vertex], index: &[u32]| CookedSubmesh::encode(material, at, index).expect("encodes");
    let leaves = Material { base_color_texture: Some("leaf.tga".into()), alpha: sf_model::AlphaMode::Mask(0.5), ..Material::default() };
    CookedModel {
        bounds: Aabb { min: [-2.0, 0.0, -2.0], max: [2.0, 8.0, 2.0] },
        has_normals: true,
        has_uvs: true,
        has_colors: false,
        materials: vec![Material::default(), leaves],
        lods: vec![
            CookedLod { error: 0.0, submeshes: vec![part(0, &trunk, &both), part(1, &leaf, &both)] },
            CookedLod { error: 0.1, submeshes: vec![part(0, &trunk, &both), part(1, &leaf, &one)] },
        ],
    }
}

/// Of three listed models the bake has one, skipped one and never heard of one: the forest comes once all are settled, with
/// the one model at its own size and the others' trees as the file's stand-ins, and every tree is still there.
#[test]
fn the_forest_shows_the_models_the_bake_has() {
    let (files, model) = (Dir::default(), "mesh.cook/meshes/f");
    files.insert_asset(Path::new(&format!("{model}/one.nif.sfmesh")), Cooked::Static(made_up_tree()).to_bytes());
    files.insert_asset(Path::new(&format!("{model}/two.nif.sfmesh")), Cooked::Skipped { reason: "it dances".into() }.to_bytes());
    // 2 x 1 texels: one green leaf (BGRA), one hole.
    let leaf = [&[0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 1, 0, 32, 0x28][..], &[0, 200, 0, 255, 0, 200, 0, 0]].concat();
    let vfs = Vfs::builder().mount(MemSource::new("made up").with("textures/leaf.tga", leaf)).build();

    let mut app = App::new();
    app.register_asset_source(sf_model_bevy::BAKED_SOURCE, AssetSourceBuilder::new(move || Box::new(MemoryAssetReader { root: files.clone() })));
    app.add_plugins((MinimalPlugins, AssetPlugin::default())).init_asset::<Image>().init_asset::<Shader>().init_asset::<Mesh>().init_asset::<StandardMaterial>();
    let mapped = |m: &Material, _: &AssetServer| StandardMaterial { perceptual_roughness: if m.base_color_texture.is_some() { 0.3 } else { 0.6 }, ..default() };
    app.add_plugins(sf_bigworld_bevy::CanopyPlugin).insert_resource(SharedVfs(Arc::new(vfs))).insert_resource(ModelMaterials(Arc::new(mapped)));
    let mut level = level();
    let species = &mut level.land.as_mut().and_then(|l| l.scatter.as_mut()).expect("a scatter").species;
    let paths = ["meshes/f/one.nif", "Meshes\\F\\Two.nif", "flora_unknown"];
    for (m, path) in species.iter_mut().flat_map(|s| &mut s.models).zip(paths) {
        path.clone_into(&mut m.model);
    }
    scatter::add(&mut app, &level);
    let forest = (0..5000).find_map(|_| {
        app.update();
        std::thread::sleep(std::time::Duration::from_millis(1));
        app.world().get_resource::<CanopyForest>().cloned()
    });
    let forest = forest.expect("planted");
    assert_eq!(forest.models.iter().map(Option::is_some).collect::<Vec<_>>(), [true, false, false]);
    let height = |i: usize| forest.species[i].dims.height_m;
    assert!((height(0) - 8.0).abs() < 0.2 && (height(1) - 17.0).abs() < 1e-3 && (height(2) - 24.0).abs() < 1e-3, "{:?}", forest.species);
    let half_open = std::f32::consts::PI * (0.5 * forest.species[0].dims.crown_m).powi(2);
    assert!((half_open - 8.0).abs() < 1.0, "the texture's hole is seen through: {half_open} m2");

    let tree = forest.models[0].as_ref().expect("loaded");
    assert_eq!(tree.lods.iter().map(|l| (l.triangles, l.parts.len())).collect::<Vec<_>>(), [(8, 2), (6, 2)]);
    let materials = app.world().resource::<Assets<StandardMaterial>>();
    assert_eq!(materials.len(), 2, "both levels share them");
    let roughness = |part: usize| materials.get(&tree.lods[1].parts[part].1).expect("kept").perceptual_roughness;
    assert_eq!((roughness(0), roughness(1)), (0.6, 0.3), "each part its own");

    // The same trees as without models; the broad ones are half of each kind.
    let land = Arc::new(level.land.expect("a land"));
    let plain = trees(&land, 1.0, DVec2::new(3000.0, 3000.0));
    let mut drawn = Vec::new();
    forest.source.tile(TileKey::containing(3000.0, 3000.0, TILE_M), TILE_M, &mut drawn);
    let mut count = [0_usize; 3];
    assert_eq!(drawn.len(), plain.len());
    for (d, (_, p)) in drawn.iter().zip(&plain) {
        assert_eq!((Instance { species: p.species, ..*d }, d.species == 2), (*p, p.species == 1));
        count[usize::from(d.species)] += 1;
    }
    assert!(count[0].abs_diff(count[1]) * 5 < count[0] + count[1], "{count:?}");
}

/// The tunable reaches the trees, and a change replaces the forest, which measures the far forest again.
#[test]
fn the_level_plants_a_far_forest_that_follows_the_density_tunable() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default())).init_asset::<Image>().init_asset::<Shader>();
    app.add_plugins(sf_bigworld_bevy::CanopyPlugin);
    scatter::add(&mut app, &crate::level::find("coast-lab").expect("a level without trees").1);
    app.update();
    assert!(!app.world().contains_resource::<CanopyForest>(), "no scatter, no forest");
    scatter::add(&mut app, &level());
    let count = |app: &App| {
        let forest = app.world().resource::<CanopyForest>();
        // A broad tree is one of two models: here, without a bake, two stand-ins alike.
        assert_eq!((forest.species.len(), forest.models.iter().flatten().count()), (3, 0));
        assert_eq!(forest.species[0], forest.species[1]);
        assert!((forest.source.max_scale() - 1.3).abs() < 1e-6, "the level's own largest tree");
        let mut out = Vec::new();
        forest.source.tile(TileKey::containing(3000.0, 3000.0, TILE_M), TILE_M, &mut out);
        out.len()
    };
    app.update();
    let (before, source) = (count(&app), app.world().resource::<CanopyForest>().source.clone());
    app.update();
    assert!(Arc::ptr_eq(&source, &app.world().resource::<CanopyForest>().source), "planted once");
    let mut store = app.world_mut().resource_mut::<sf_tunables_bevy::Tunables>();
    let id = store.0.id_of(&tunables::DENSITY_SCALE).expect("registered by the plugin");
    store.0.write(id, 0.5, sf_tunables_bevy::SetBy::Console).expect("in range");
    app.update();
    app.update();
    let after = count(&app);
    assert!(after * 10 < before * 6 && after * 10 > before * 4, "{before} trees, then {after}");
}

#[test]
fn the_scene_turns_the_forest_on_and_the_panel_binds() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-forest\"").expect("the scene")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    assert!(scene.contains("level: \"forest-lab\"") && scene.contains("\"bigworld.canopy.enabled=true\"") && scene.contains("\"bigworld.mesh.enabled=true\"") && scene.contains("\"bigworld.impostor.enabled=true\"") && scene.contains("\"BW-far\""));
    for off in [tunables::CANOPY_ENABLED, tunables::MESH_ENABLED, tunables::IMPOSTOR_ENABLED] {
        assert!(!off.default_value(), "off in the game");
    }
    let kit = Kit::parse(&mw_base::GAME.text("levels/forest-lab.kit.ron")).expect("the kit parses");
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    for switch in ["bigworld.mesh.enabled", "bigworld.impostor.enabled", "bigworld.canopy.enabled"] {
        assert!(kit.tunables().any(|name| name == switch), "{switch} has no switch on the panel");
    }
    for name in ["bigworld.leaf.light_enabled", "bigworld.leaf.light"] {
        assert!(kit.tunables().any(|row| row == name), "{name} has no row on the panel");
    }
    // The forest's leaves start as those of every other plant of the game.
    assert!((tunables::LEAF_LIGHT.default_value() - mw_assets::LEAF_DIFFUSE_TRANSMISSION).abs() < f32::EPSILON);
    for name in kit.tunables() {
        assert!(catalog.id(name).is_some(), "{name} is not in the game's catalog");
    }
    assert!(kit.quick_keys().is_empty());
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["BW-far"]);
}

/// A whole view from every camera of the level fits the impostors' pool, at the resolution of High and at 1440 lines.
#[test]
fn the_cards_of_every_camera_fit_the_pool() {
    let (level, land) = (level(), land());
    let species = &land.scatter.as_ref().expect("a scatter").species;
    #[allow(clippy::cast_precision_loss, reason = "two species")]
    let crown = species.iter().map(|s| s.crown).sum::<f32>() / species.len() as f32;
    for lines in [960.0, 1440.0] {
        let view = sf_bigworld_bevy::sf_bigworld::ViewScale::new(lines, std::f32::consts::FRAC_PI_3);
        let [start, end] = [tunables::AGGREGATE_SWITCH_PX, tunables::AGGREGATE_END_PX].map(|px| view.distance(crown, px.default_value()));
        // Every tile with all 220 trees a hectare, clearings and tops too: more than there can be.
        let per_tile = 1.12 * 220.0 * TILE_M * TILE_M / 1e4;
        let n = (end / TILE_M).ceil() as i32 + 1;
        for c in &level.cameras {
            let middle = TileKey::containing(f64::from(c.eye.x), f64::from(c.eye.z), TILE_M);
            let clusters: u32 = (-n..=n)
                .flat_map(|x| (-n..=n).map(move |z| TileKey::new(middle.x + x, middle.z + z)))
                .map(|key| key.distance_to(f64::from(c.eye.x), f64::from(c.eye.z), TILE_M) as f32)
                .map(|away| (per_tile * sf_bigworld_bevy::sf_bigworld::canopy_math::keep(away, start, end) / 128.0).ceil() as u32)
                .sum();
            assert!(clusters < tunables::IMPOSTOR_MAX_CLUSTERS.default_value(), "{} at {lines} lines: {clusters}", c.name);
        }
    }
}

/// Where a look from `eye` meets the land: the place and how far.
fn meets(land: &Land, eye: Vec3, way: Vec3) -> Option<(DVec2, f32)> {
    let mut t = 5.0;
    while t < 15_000.0 {
        let at = eye + way * t;
        let over = at.y - land.height(at.xz().as_dvec2()) as f32;
        if over <= 0.0 {
            return Some((at.xz().as_dvec2(), t));
        }
        t += (over * 2.0).clamp(4.0, 60.0);
    }
    None
}

#[test]
fn the_cameras_stand_over_the_ground_and_see_far_woods() {
    let (level, land) = (level(), land());
    for c in &level.cameras {
        let over = f64::from(c.eye.y) - land.height(c.eye.xz().as_dvec2());
        assert!(over > 1.5, "{}: {over} m over the ground", c.name);
        // A 60 by 34 degree view: where its looks past 3 km end.
        let view = Transform::from_translation(c.eye).looking_at(c.target, Vec3::Y);
        let (mut woods, mut open, mut skyline) = (0, 0, 0);
        for x in -15_i16..=15 {
            let mut top = None;
            for y in -17_i16..=17 {
                let way = view.rotation * Vec3::new((2.0 * f32::from(x)).to_radians().tan(), f32::from(y).to_radians().tan(), -1.0).normalize();
                let end = meets(&land, c.eye, way);
                top = end.or(top);
                if let Some((p, _)) = end.filter(|(_, t)| *t > 3000.0) {
                    if wooded(&land, p) { woods += 1 } else { open += 1 }
                }
            }
            skyline += usize::from(top.is_some_and(|(p, t)| t > 3000.0 && wooded(&land, p)));
        }
        println!("{}: {over:.1} m up, {woods} looks end in far woods, {open} on open ground, skyline wooded in {skyline} of 31", c.name);
        match c.name.as_str() {
            "glade" | "ridge" | "overview" => assert!(woods > 100 && woods > 2 * open, "{}", c.name),
            "clearing" => assert!(woods > 50 && open > 10),
            "skyline" => assert!(woods > 50 && skyline > 15),
            _ => {}
        }
    }
}

/// `wood` stands among trees tall enough to be meshes, with some of both species right in front.
#[test]
fn the_wood_camera_stands_among_near_trees() {
    let (level, land) = (level(), land());
    let camera = level.cameras.iter().find(|c| c.name == "wood").expect("the camera");
    let ahead = (camera.target - camera.eye).xz().normalize().as_dvec2();
    let mut seen = [0; 2];
    for (p, t) in trees(&land, 1.0, camera.eye.xz().as_dvec2()) {
        let to = p - camera.eye.xz().as_dvec2();
        if to.length() < 80.0 && to.normalize().dot(ahead) > 0.87 {
            seen[usize::from(t.species)] += 1;
        }
    }
    assert!(seen.iter().all(|n| *n > 5), "{seen:?}");
}

/// The scene starts where trees stand around the eye, and the near trees' own plugin draws those as meshes from there.
#[test]
fn the_scene_starts_among_trees_that_are_drawn_as_meshes() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-forest\"").expect("the scene")..];
    let name = scene.split_once("camera: \"").and_then(|(_, rest)| rest.split_once('"')).expect("a start camera").0;
    let (level, land) = (level(), land());
    let camera = level.cameras.iter().find(|c| c.name == name).expect("one of the level's");
    let eye = camera.eye.xz().as_dvec2();
    // The tiles the 30 m round the eye reach into, each once.
    let mut tiles: Vec<DVec2> = Vec::new();
    for to in [DVec2::new(-30.0, -30.0), DVec2::new(30.0, -30.0), DVec2::new(-30.0, 30.0), DVec2::new(30.0, 30.0)] {
        let at = eye + to;
        if tiles.iter().all(|t| TileKey::containing(t.x, t.y, TILE_M) != TileKey::containing(at.x, at.y, TILE_M)) {
            tiles.push(at);
        }
    }
    let near: Vec<DVec2> = tiles.iter().flat_map(|at| trees(&land, 1.0, *at)).map(|(p, _)| p - eye).filter(|to| to.length() < 30.0).collect();
    println!("{name}: {} trees within 30 m", near.len());
    for side in [DVec2::X, DVec2::Y, DVec2::NEG_X, DVec2::NEG_Y] {
        assert!(near.iter().any(|to| to.normalize().dot(side) > 0.7), "{name}: no tree within 30 m towards {side}");
    }

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), sf_tunables_bevy::TunablesPlugin)).init_asset::<Mesh>().init_asset::<StandardMaterial>().init_asset::<Shader>();
    app.add_plugins(sf_bigworld_bevy::NearTreesPlugin);
    app.world_mut().write_message(sf_tunables_bevy::SetTunable::new("bigworld.mesh.enabled", "true", sf_tunables_bevy::SetBy::Console));
    let mut view = Camera::default();
    view.computed.target_info = Some(bevy::camera::RenderTargetInfo { physical_size: UVec2::new(1707, 960), scale_factor: 1.0 });
    let lens = Projection::Perspective(PerspectiveProjection { fov: std::f32::consts::FRAC_PI_3, ..default() });
    let place = Transform::from_translation(camera.eye).looking_at(camera.target, Vec3::Y);
    app.world_mut().spawn((view, lens, sf_terrain_bevy::TerrainCamera, place, GlobalTransform::from(place)));
    scatter::add(&mut app, &level);
    app.finish();
    app.cleanup();
    let stats = |app: &App| *app.world().resource::<sf_bigworld_bevy::NearTreesStats>();
    for _ in 0..5000 {
        app.update();
        if stats(&app).complete && stats(&app).drawn > 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_micros(200));
    }
    let stats = stats(&app);
    println!("{stats:?}");
    assert!(stats.complete && stats.overflow == 0 && stats.drawn >= near.len(), "{stats:?} for {} trees within 30 m", near.len());
}

/// A coarse tile's bounds hold the hills between its samples.
#[test]
fn coarse_tiles_hold_the_hills_between_their_samples() {
    let land = land();
    let tiles = super::terrain::LevelTiles::new(crate::level::worldspace("forest-lab"), land.clone());
    let c = TileCoord::containing(sf_coords::WorldPos::from_f64(glam::DVec3::new(100.0, 0.0, 100.0)), 6);
    let tile = tiles.tile(c).expect("on the land").expect("a tile");
    let (x0, z0) = c.first_sample();
    let block = f64::from(c.spacing()) * 16.0;
    let corner = DVec2::new(sf_terrain_bevy::sf_terrain::sample_meters(x0), sf_terrain_bevy::sf_terrain::sample_meters(z0));
    for k in 0..4000_u32 {
        let q = DVec2::new(f64::from(k % 61) * 0.523, f64::from(k % 67) * 0.477);
        let (lo, hi) = tile.bounds.get(q.x as usize, q.y as usize);
        let h = land.height(corner + q * block) as f32;
        assert!(lo <= h && h <= hi, "{q}: {h} outside {lo}..{hi}");
    }
}
