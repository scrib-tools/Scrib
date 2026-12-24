//! What the owner's BW-far check asks is there to see (CONTRIBUTING "A check is proven reachable first"), in the shipped
//! `levels/forest-lab.ron`: its trees stand on its land, it plants the far forest and nothing else does, the scene turns the
//! switch on, and each camera sees woods where the far forest draws them.

#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // metres to f32, block indices

use std::sync::Arc;

use bevy::prelude::*;
use glam::DVec2;
use sf_bigworld_bevy::sf_bigworld::{Instance, InstanceSource, TileKey, tunables};
use sf_bigworld_bevy::{CanopyForest, ForestDensity};
use sf_level::{Land, Level};
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_terrain_bevy::sf_terrain::{TerrainTiles, TileCoord};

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
        assert_eq!(forest.species.len(), 2);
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
