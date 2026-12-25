//! J1 (`water-seams.md` "The test level `level-coast`"): the coast lab parses and validates, its land draws through
//! the terrain with sand, rock and grass layer records per region, it has a sea whose shore window sits at the river
//! mouth, and its river network rests from the lake at 5 m to the sea (discharge in = out) with the river wet where
//! the shore window's inland rim crosses it. Reach: the scene loads terrain, sea, network and kit rows that bind.

use std::sync::Arc;
use std::time::Duration;

use bevy::math::{DVec2, DVec3};
use bevy::prelude::*;
use mw_environment_bevy::water::Water;
use mw_environment_bevy::water_network::NetworkStatus;
use sf_coords::WorldPos;
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_terrain_bevy::sf_terrain::{TileCoord, layer_id};
use sf_world_bevy::WorldspaceRegistry;
use sf_water::{WaterQuery, WaterSample, WaterWorld};

const LEVEL: &str = "coast-lab";

fn level() -> Arc<sf_level::Level> {
    Arc::new(crate::level::find(LEVEL).expect("the coast lab parses and validates").1)
}

fn status(app: &App) -> &NetworkStatus {
    app.world().resource::<mw_environment_bevy::water_network::WaterNetworks>().iter().next().expect("a water").1
}

/// The level's land and water as the game adds them, run until the water rests; kept in `store`.
fn at_rest(level: &Arc<sf_level::Level>, store: &sf_bake::Store) -> App {
    let ws = crate::level::worldspace(LEVEL);
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), sf_tunables_bevy::TunablesPlugin))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<Image>()
        .init_resource::<WorldspaceRegistry>()
        .init_resource::<sf_water_bevy::RestBodies>()
        .insert_resource(Water { world: WaterWorld::new(), time: 0.0 });
    crate::level::land::add(&mut app, level, &ws, store);
    WorldspaceRegistry::ensure_in(app.world_mut(), &ws);
    app.update();
    let mut frames = 0;
    while status(&app).rest.is_none() {
        app.update();
        std::thread::sleep(Duration::from_millis(20));
        frames += 1;
        assert!(frames < 60_000 && status(&app).failed.is_none(), "{:?}", status(&app).failed);
    }
    app
}

#[test]
fn the_coast_lab_is_terrain_land_a_sea_a_lake_and_a_river() {
    let level = level();
    assert_eq!(level.land_draw, sf_level::LandDraw::Terrain, "the coast land draws through the terrain");
    let land = level.land.as_ref().expect("a land");
    assert_eq!(land.ground_layer.as_deref(), Some("ai_grass_02"));
    assert_eq!(land.rock_layer.as_deref(), Some("rock_coastal"));
    let at = |x: f64, z: f64| land.layer_name(DVec2::new(x, z));
    assert_eq!(at(60.0, -60.0), Some("sand"), "the dry beach is sand");
    assert_eq!(at(60.0, -190.0), Some("rock_coastal"), "the headland is rock");
    assert_eq!(at(260.0, 160.0), Some("ai_grass_02"), "the plain is grass");
    // The beach profile: 1:40 from -4 m at x -160 to the waterline at x 0 and 2 m at x 80.
    for (x, want) in [(-160.0, -4.0), (-80.0, -2.0), (0.0, 0.0), (80.0, 2.0)] {
        let h = land.ground(DVec2::new(x, -20.0)).expect("on the land");
        assert!((h - want).abs() < 0.05, "beach at x {x}: {h} vs {want}");
    }
    // The lake hollow on its hill (bed below the 5 m surface, hill around it above).
    let lake = land.ground(DVec2::new(195.0, 110.0)).expect("the lake bed");
    assert!((2.0..4.5).contains(&lake), "the lake bed at (195, 110): {lake}");
    assert!(land.ground(DVec2::new(175.0, 90.0)).is_some_and(|h| h > 3.0), "the hill carries the lake");
    // Sea in the west, swell from the west: wind toward +x.
    let sea = level.sea.expect("a sea");
    assert_eq!((sea.level, sea.wind, sea.toward), (0.0, 12.0, Vec2::X));
    let ws = crate::level::worldspace(LEVEL);
    let (input, mask) = crate::level::sea_of(&level, &ws).expect("the sea");
    assert_eq!((input.level, input.worldspace.as_str()), (0.0, ws.as_str()));
    assert!(mask.is_some_and(|m| m.width > 0 && m.height > 0), "the land gives the sea its shore");
    // The shore window on the beach at the river mouth, seaward to the west.
    let shore = level.shore.expect("a shore window");
    assert_eq!(shore.at, Vec2::new(-10.0, 110.0));
    let setup = crate::level::shore::setup_of(&level, 64).expect("the shore builds");
    assert!((setup.frame.size - 72.0).abs() < 1e-4);
    assert!((setup.frame.ez - Vec2::X).length() < 1e-4, "local +Z is inland (+x)");
    assert!(setup.placement.shelf > 0.2 && setup.placement.far > setup.placement.shelf, "{:?}", setup.placement);
    for name in ["mouth", "upstream", "along-beach", "headland", "under", "open-sea", "overview"] {
        assert!(level.cameras.iter().any(|c| c.name == name), "no camera {name}");
        assert_eq!(level.cameras[0].name, "mouth", "the scene opens at the mouth");
    }
    assert!(level.spawns.iter().any(|s| s.name == "start"));
    // The river's water: one spring in the lake, one drain at sea level at the mouth.
    let water = land.water.as_ref().expect("the network water");
    assert_eq!(water.springs.len(), 1);
    assert_eq!(water.drains.len(), 1);
    assert_eq!(water.drains[0].level, Some(0.0));
}

#[test]
#[allow(clippy::too_many_lines)] // one solve, everything asked of it
fn the_coast_labs_river_rests_from_the_lake_to_the_sea() {
    let level = level();
    let ws = crate::level::worldspace(LEVEL);
    let dir = tempfile::tempdir().expect("a folder");
    let store = sf_bake::Store::open(dir.path()).expect("a store");
    let app = at_rest(&level, &store);
    let solved = status(&app);
    let rest = solved.rest.clone().expect("at rest");
    let out: f64 = rest.outflow.iter().sum();
    println!(
        "COAST {:.2} s, {} cells, {} steps, settled {}, in {:.3} out {:.3}, worst {:?}",
        solved.seconds, solved.cells, rest.steps, rest.settled, rest.inflow, out, rest.worst.first()
    );
    assert!(rest.settled, "the network settles");
    assert!(rest.inflow > 0.0, "the spring feeds it: {}", rest.inflow);
    assert!((out - rest.inflow).abs() <= 0.05 * rest.inflow, "discharge in {:.3} = out {:.3} within 5 %", rest.inflow, out);
    let water = &app.world().resource::<Water>().world;
    let at = |x: f64, z: f64| -> Option<WaterSample> { water.sample(&ws, WorldPos::from_f64(DVec3::new(x, 0.0, z))) };
    let lake = at(195.0, 110.0).expect("the lake has water");
    let mid = at(110.0, 105.0).expect("the river on the plain has water");
    let low = at(50.0, 108.0).expect("the river on the beach has water");
    let mouth = at(9.0, 112.0).expect("the mouth has water");
    println!("  lake {:.2} m, mid river {:.2} m, lower river {:.2} m, mouth {:.2} m", lake.height, mid.height, low.height, mouth.height);
    assert!((lake.height - 5.0).abs() < 0.5, "the lake rests at 5 m: {:.2}", lake.height);
    assert!(lake.depth > 1.0, "the lake is deep: {:.2}", lake.depth);
    assert!(mid.height < lake.height && low.height < mid.height, "the river falls to the sea: {} > {} > {}", lake.height, mid.height, low.height);
    assert!(lake.height > 4.5 && mid.height > 1.0 && mid.height < 3.5 && mouth.height < 0.8, "a river down from the lake");
    let river_velocity = mid.velocity.length();
    assert!(river_velocity > 0.05, "the river runs: {river_velocity:.3} m/s");
    // J4 reach: the resting river reached the water level map's rest bodies, and its flattened rest field
    // samples the query's level and current at mid river.
    let rest_bodies = app.world().resource::<sf_water_bevy::RestBodies>();
    let rest = rest_bodies.bodies().iter().find_map(|b| match &b.source {
        sf_water_bevy::RestBodySource::Network(rest) => Some(rest),
        sf_water_bevy::RestBodySource::Shape(_) => None,
    });
    let rest = rest.expect("the resting river is in the map's rest bodies");
    let sampled = rest.sample(DVec2::new(110.0, 105.0)).expect("the rest field has the river at mid river");
    assert!((sampled.level - mid.height).abs() < 1e-3, "rest level {} vs query {}", sampled.level, mid.height);
    assert!((sampled.current.x - f64::from(mid.velocity.x)).abs() < 1e-3 && (sampled.current.y - f64::from(mid.velocity.z)).abs() < 1e-3, "rest current {:?} vs query {:?}", sampled.current, mid.velocity);
    // Dry ground beside the lake and the river.
    for (name, x, z) in [("hill east of the lake", 240.0, 105.0), ("plain north of the river", 110.0, 140.0), ("dry beach", 30.0, 60.0)] {
        assert!(at(x, z).is_none(), "{name} at ({x}, {z}) is dry");
    }
    // The river is wet where the shore window's inland rim crosses it (local +Z = world +x at the frame's centre).
    let shore_line = level.shore.expect("a shore window");
    let setup = crate::level::shore::setup_of(&level, 64).expect("the shore builds");
    let frame = setup.frame;
    let half = 0.5 * frame.size;
    let mut wet = Vec::new();
    for k in 0..144_u16 {
        let lx = -half + (f32::from(k) + 0.5) * (frame.size / 144.0);
        let w = frame.to_world(Vec2::new(lx, half - 0.05));
        if let Some(s) = at(f64::from(w.x), f64::from(w.y))
            && s.depth > 0.02
        {
            wet.push((w.x, w.y, s.depth));
        }
    }
    println!("  inland rim wet at: {wet:?}");
    assert!(!wet.is_empty(), "the river crosses the inland rim of the shore window at ({:.1}, {:.1})", shore_line.at.x + half, shore_line.at.y);
    let rim_x = shore_line.at.x + half;
    assert!(wet.iter().all(|(x, z, _)| (*x - rim_x).abs() < 1.0 && (*z - shore_line.at.y).abs() < 15.0), "wet only where the river crosses the rim");
    let width = wet.iter().map(|(_, z, _)| *z).fold(f32::MIN, f32::max) - wet.iter().map(|(_, z, _)| *z).fold(f32::MAX, f32::min);
    println!("  river wet band on the inland rim: {width:.1} m wide");
    assert!(width > 2.0, "the river crosses the rim as a channel: {width:.1} m");
}

/// L1 reach: every terrain layer record a level names (plain, rock, shapes) is in the real bake's layer table, so the
/// level draws its own layers and not the table's default. Needs an install and its bake (`mw_testkit`, loaded once);
/// skips without.
#[test]
fn every_levels_layer_names_are_in_the_real_layer_table() {
    let Some(bake) = mw_testkit::bake() else { return };
    let baked = sf_terrain_bevy::sf_terrain::bake::BakedTerrain::new(bake.store.clone(), &bake.manifest, mw_bake::world::exterior());
    let table = baked.layer_table().expect("the bake has a layer table").expect("it decodes");
    let known: std::collections::HashSet<String> = table.layers.iter().map(|l| l.record.to_ascii_lowercase()).collect();
    let mut checked = 0;
    for name in crate::level::names() {
        let (_, level) = crate::level::find(&name).expect("the level parses");
        let Some(land) = level.land.as_ref() else { continue };
        checked += land.layer_names().count();
        let missing = crate::level::terrain::missing_layers(land, |n| known.contains(n));
        assert!(missing.is_empty(), "level {name}: layers {missing:?} are not in the bake's layer table ({} records)", known.len());
    }
    println!("  {checked} layer names over every level resolve in a table of {} records", known.len());
    assert!(checked >= 3, "the coast lab names its grass, sand and rock layers");
}

#[test]
fn the_coast_labs_scene_loads_terrain_sea_network_and_panel() {
    let level = level();
    let ws = crate::level::worldspace(LEVEL);
    let dir = tempfile::tempdir().expect("a folder");
    let store = sf_bake::Store::open(dir.path()).expect("a store");
    let manifest = sf_bake::Manifest::default();
    // Terrain: the level's provider serves its worldspace and its layer maps name the three layer records
    // (grass and sand on the beach's tile, rock on the headland's); that the bake holds those records is
    // `every_levels_layer_names_are_in_the_real_layer_table`.
    let tiles = crate::level::terrain::provider(&level, &ws, &store, &manifest).expect("a Terrain level has tiles");
    assert_eq!(tiles.worldspace(), &ws);
    let palette_at = |p: DVec3| {
        let c = TileCoord::containing(WorldPos::from_f64(p), 0);
        tiles.layer_map(c).expect("a layer map for the coast tile").expect("layer map built").palette
    };
    let coast = palette_at(DVec3::ZERO);
    for name in ["ai_grass_02", "sand"] {
        assert!(coast.contains(&layer_id(name)), "layer {name} is in the beach tile's palette: {coast:?}");
    }
    let headland = palette_at(DVec3::new(60.0, 0.0, -190.0));
    assert!(headland.contains(&layer_id("rock_coastal")), "the rock layer is in the headland tile: {headland:?}");
    // Sea.
    assert!(crate::level::sea_of(&level, &ws).is_some(), "the level has a sea");
    // Network.
    let waters = crate::level::land::waters(&level, &ws, &store).expect("the level has a water network");
    assert_eq!((waters.inflows.len(), waters.outlets.len()), (1, 1));
    // Kit: every row binds a tunable the game's catalog has; the shore, sea and river switches are there.
    let kit = Kit::parse(&mw_base::GAME.text("levels/coast-lab.kit.ron")).expect("the kit parses");
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    for name in kit.tunables() {
        assert!(catalog.id(name).is_some(), "{name} is not in the game's catalog");
    }
    for name in ["shore.enabled", "water.sea_wind_mps", "water.network.show", "water.network.draw", "water.join.look", "terrain.ground_window.enabled", "terrain.sand_look.style", "water.foam.style"] {
        assert!(kit.tunables().any(|n| n == name), "{name} row");
    }
    assert!(kit.quick_keys().is_empty(), "panel only, no keys");
    // C4 reach: the layer under the shore window is sand, its surface type asks for the Swash sand look, and the
    // game's layer shading carries that look for the terrain material (the def and bindings are the shader tests).
    let window = level.shore.expect("a shore window").at;
    let under = level.land.as_ref().expect("a land").layer_name(DVec2::new(f64::from(window.x + 20.0), f64::from(window.y)));
    let layer = under.expect("the beach under the window has a layer");
    assert_eq!(layer, "sand", "the layer under the shore window");
    let look = mw_environment_bevy::terrain_shading::surface_look(mw_world::terrain::surface_for(layer, "").id.as_str());
    assert_eq!(look, sf_terrain_bevy::sf_terrain::SurfaceLook::Sand, "the layer's surface type is sand");
    let mut shadings = sf_terrain_bevy::sf_terrain::LayerShadings::default();
    shadings.with_surfaces([(layer.to_owned(), look)]);
    assert_eq!(shadings.of(layer).surface, Some(sf_terrain_bevy::sf_terrain::SurfaceLook::Sand), "the terrain material sees sand");
    // Scene entry.
    let scenes = mw_base::GAME.text("scenes.ron");
    assert!(scenes.contains("name: \"level-coast\""), "scene level-coast");
    assert!(scenes.contains("level: \"coast-lab\""), "scene points at coast-lab");
    assert!(scenes.contains("camera: \"mouth\""), "scene opens at the mouth camera");
}

/// "No texture anywhere" (owner look 2026-12-20): every layer id of the coast lab's tiles, as the game's terrain
/// provider gives them, resolves to its own slice of the real bake's layer arrays (the table the terrain material
/// draws with, `sf_terrain_bevy` `slots`), never the fallback slot 0 nor the fill layer.
#[test]
fn the_coast_labs_layer_ids_resolve_to_their_slices_of_the_real_layer_arrays() {
    let Some(bake) = mw_testkit::bake() else { return };
    let level = level();
    let ws = crate::level::worldspace(LEVEL);
    let tiles = crate::level::terrain::provider(&level, &ws, &bake.store, &bake.manifest).expect("a Terrain level has tiles");
    let cap = sf_terrain_bevy::sf_terrain::LayerCap { max_edge: Some(sf_terrain_bevy::sf_terrain::LayerCap::MIN_EDGE), budget: None };
    let arrays = tiles.layers_capped(None, &cap).expect("the level's provider gives the bake's layer arrays").expect("they decode");
    let table = &arrays.table;
    let fill = table.fill_layer.and_then(|id| table.slice_of(id));
    let mut seen = std::collections::BTreeSet::new();
    for p in [DVec3::ZERO, DVec3::new(60.0, 0.0, -190.0), DVec3::new(200.0, 0.0, 105.0), DVec3::new(-150.0, 0.0, 0.0)] {
        let c = TileCoord::containing(WorldPos::from_f64(p), 0);
        let map = tiles.layer_map(c).expect("a layer map").expect("built");
        for id in &map.palette {
            let slice = table.slice_of(*id);
            let record = table.layers.iter().find(|l| l.id == *id).map(|l| l.record.clone());
            println!("  tile {c:?}: layer {id:?} -> slice {slice:?} ({record:?}), fill {fill:?}");
            let slice = slice.unwrap_or_else(|| panic!("layer {id:?} of tile {c:?} is not in the arrays' table"));
            assert_ne!(Some(slice), fill, "tile {c:?} draws the fill layer");
            seen.insert(record.expect("a record"));
        }
    }
    for name in ["ai_grass_02", "sand", "rock_coastal"] {
        assert!(seen.contains(name), "{name} is drawn somewhere: {seen:?}");
    }
}

/// The panel's "Go to camera" row: it offers the level's own camera names, and pressing one moves the free camera to that
/// camera's eye, facing its target (the same placement the BRP `set` camera does).
#[test]
fn the_camera_row_offers_the_levels_cameras_and_moves_the_view() {
    use bevy_camera_controller::free_camera::{FreeCamera, FreeCameraState};
    use sf_scenekit_bevy::sf_scenekit::KitValue;
    use sf_scenekit_bevy::{ActiveKit, KitActions};

    let level = level();
    let mut app = App::new();
    app.add_plugins(sf_tunables_bevy::TunablesPlugin).init_resource::<sf_scenekit_bevy::KitToast>();
    crate::level::kit::add(&mut app, Some(LEVEL));
    let kit = app.world().resource::<ActiveKit>().kit.clone();
    let row = kit.rows().find(|r| matches!(r, sf_scenekit_bevy::sf_scenekit::Row::Choice { options_from: Some(f), .. } if f == crate::level::kit::CAMERAS)).expect("a camera row").clone();
    assert_eq!(kit.rows().next().map(sf_scenekit_bevy::sf_scenekit::Row::id), Some(row.id()), "the camera row is the panel's first");
    assert!(app.world().resource::<KitActions>().has_options(crate::level::kit::CAMERAS));
    let offered = sf_scenekit_bevy::resolved(app.world(), &row);
    let sf_scenekit_bevy::sf_scenekit::Row::Choice { options, .. } = offered else { unreachable!() };
    let names: Vec<_> = level.cameras.iter().map(|c| c.name.clone()).collect();
    assert!(names.len() >= 2 && options == names, "the options are the level's cameras: {options:?}");

    let cam = app.world_mut().spawn((Transform::default(), GlobalTransform::default(), FreeCamera::default(), FreeCameraState::default())).id();
    let want = &level.cameras[1];
    let msg = sf_scenekit_bevy::press(app.world_mut(), row.id(), Some(KitValue::Index(1))).expect("the row presses");
    assert!(msg.contains(&want.name), "the toast names the camera: {msg}");
    let t = app.world().get::<Transform>(cam).unwrap();
    assert!((t.translation - want.eye).length() < 1e-3, "{:?} vs {:?}", t.translation, want.eye);
    let facing = t.rotation * Vec3::NEG_Z;
    assert!(facing.dot((want.target - want.eye).normalize()) > 0.999, "faces the target: {facing:?}");
}
