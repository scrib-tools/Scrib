//! C1 (`shore-sim.md`): a level's land drawn through `sf_terrain` — tile heights are `Land::ground` to 1 mm, the layer
//! maps name the level's terrain layer records per region, a `land_draw: Terrain` level gets the terrain camera and no
//! greybox land or trimesh collider, and a `Mesh` level stays as before.

use std::sync::Arc;

use bevy::math::{DVec2, DVec3};
use bevy::prelude::*;
use sf_level::Level;
use sf_physics_bevy::Physics;
use sf_terrain_bevy::sf_terrain::{LAYER_SAMPLES, LayerId, TerrainTiles, TileCoord, layer_id, sample_meters};
use sf_terrain_bevy::{TerrainCamera, TerrainWorld};
use sf_world::WorldspaceId;
use sf_world_bevy::WorldspaceRegistry;

use super::terrain::{LevelTiles, provider};

const TERRAIN_LEVEL: &str = r#"
(
    name: "terrain-test",
    cameras: [(name: "c", eye: (0, 20, 40), target: (0, 0, 0))],
    land_draw: Terrain,
    land: (
        at: (0, 0), size: (180, 140), height: 3, rough: (0.1, 4), cell: 1.0,
        material: Yellow, rock_material: Grey,
        ground_layer: "ex_grass", rock_layer: "ex_rock",
        shapes: [
            Hollow(at: (-15, 0), radius: 8, floor: -2, bank: 0.5, layer: "ex_mud"),
            Course(points: [(at: (-15, 0), bed: 0, half: 2), (at: (25, 0), bed: -1, half: 3)], bank: 0.5, layer: "ex_sand"),
            Mound(at: (10, 0), radius: 2, top: 1, bank: 1, layer: "ex_gravel"),
        ],
        rocks: [(at: (20, 2), up: 0.8, half: (1.2, 0.7), yaw: 30)],
    ),
)
"#;

fn terrain_level() -> Arc<Level> {
    Arc::new(Level::parse(TERRAIN_LEVEL).expect("the terrain level parses"))
}

fn mesh_level() -> Arc<Level> {
    let text = TERRAIN_LEVEL.replace("land_draw: Terrain,", "land_draw: Mesh,");
    Arc::new(Level::parse(&text).expect("the mesh level parses"))
}

fn tiles(level: &Level) -> LevelTiles {
    LevelTiles::new(WorldspaceId::new("level/terrain-test"), Arc::new(level.land.clone().expect("a land")))
}

/// A headless app with the assets, registry and physics a level's systems read.
fn level_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<Image>()
        .init_resource::<WorldspaceRegistry>()
        .init_resource::<Physics>();
    app
}

/// Stub provider for the exterior when the level draws no terrain.
struct ExteriorTiles(WorldspaceId);

impl TerrainTiles for ExteriorTiles {
    fn worldspace(&self) -> &WorldspaceId {
        &self.0
    }
    fn has_tile(&self, _: TileCoord) -> bool {
        false
    }
    fn tile(&self, _: TileCoord) -> Option<Result<sf_terrain_bevy::sf_terrain::TileProduct, String>> {
        None
    }
    fn macro_albedo(&self, _: TileCoord) -> Option<Result<sf_terrain_bevy::sf_terrain::MacroProduct, String>> {
        None
    }
    fn layers_capped(
        &self,
        _: Option<u32>,
        _: &sf_terrain_bevy::sf_terrain::LayerCap,
    ) -> Option<Result<sf_terrain_bevy::sf_terrain::LayerArrays, String>> {
        None
    }
}

#[test]
fn the_level_tiles_are_the_lands_ground_to_a_millimetre() {
    let level = terrain_level();
    let land = level.land.as_ref().expect("a land").clone();
    let tiles = tiles(&level);
    let (plo, phi) = land.bounds();
    let mut checked = 0;
    let mut outside = 0;
    for level_index in [0_u8, 1] {
        let c = TileCoord::containing(sf_coords::WorldPos::from_f64(DVec3::ZERO), level_index);
        let tile = tiles.tile(c).expect("the plain's tile exists").expect("a tile");
        assert_eq!(tile.coord, c);
        let decoded = tile.height_tile();
        for j in 0..513 {
            for i in 0..513 {
                let (gx, gz) = c.global_sample(i, j);
                let p = DVec2::new(sample_meters(gx), sample_meters(gz));
                let inside = p.cmpge(plo).all() && p.cmple(phi).all();
                let want = if inside {
                    checked += 1;
                    land.ground(p).expect("inside the plain")
                } else {
                    outside += 1;
                    land.height(p)
                };
                let got = f64::from(decoded.get(i, j));
                assert!((got - want).abs() < 1e-3, "level {level_index} ({i}, {j}) at {p}: tile {got} vs land {want}");
            }
        }
        // Bounds cover every sample of their block (and every finer level under it).
        for bz in 0..32 {
            for bx in 0..32 {
                let (bmin, bmax) = tile.bounds.get(bx, bz);
                for j in bz * 16..=bz * 16 + 16 {
                    for i in bx * 16..=bx * 16 + 16 {
                        let h = decoded.get(i, j);
                        assert!(bmin <= h && h <= bmax, "block ({bx}, {bz}) bounds {bmin}..{bmax} cover sample {h}");
                    }
                }
            }
        }
    }
    assert!(checked > 100_000 && outside > 0, "checked {checked} plain and {outside} edge samples");
    // Far away there are no tiles: the terrain draws its fill height.
    let far = TileCoord::containing(sf_coords::WorldPos::from_f64(DVec3::new(9000.0, 0.0, 9000.0)), 0);
    assert!(!tiles.has_tile(far) && tiles.tile(far).is_none(), "no tile 9 km away");
}

#[test]
fn the_level_tiles_layers_name_the_records_of_each_region() {
    let level = terrain_level();
    let tiles = tiles(&level);
    let c = TileCoord::containing(sf_coords::WorldPos::from_f64(DVec3::ZERO), 0);
    let names = ["ex_grass", "ex_rock", "ex_mud", "ex_sand", "ex_gravel"];
    let ids: Vec<LayerId> = names.iter().map(|n| layer_id(n)).collect();
    let map = tiles.layer_map(c).expect("a layer map").expect("layers");
    for (name, id) in names.iter().zip(&ids) {
        assert!(map.palette.contains(id), "layer {name} is in the palette: {:?}", map.palette);
    }
    // Each sample is one layer at full weight.
    let mut seen = std::collections::BTreeSet::new();
    for j in 0..LAYER_SAMPLES {
        for i in 0..LAYER_SAMPLES {
            let [(id, w), (_, w1), (_, w2), (_, w3)] = map.sample(i, j);
            assert_eq!((w, w1 + w2 + w3), (255, 0), "one layer per sample");
            seen.insert(id);
        }
    }
    for id in &ids {
        assert!(seen.contains(id), "layer {id:?} appears in the tile");
    }
    // Macro albedo without a bake falls back to the greybox material's colours: yellow ground, grey rock.
    let macro_map = tiles.macro_albedo(c).expect("a macro map").expect("macro");
    assert_eq!(macro_map.rgba.len(), 257 * 257);
    let ground = [224_u8, 194, 46, 255];
    assert!(macro_map.rgba.iter().any(|px| px[..3] == ground[..3]), "the ground's colour is in the macro map");
    assert!(macro_map.rgba.iter().any(|px| px[..3] == [107, 107, 112]), "the rock's colour is in the macro map");
}

#[test]
fn a_terrain_level_registers_the_terrain_camera_and_a_mesh_level_does_not() {
    let ext = mw_world::ids::exterior();
    let ws = crate::level::worldspace("terrain-test");
    let dir = tempfile::tempdir().expect("a folder");
    let store = sf_bake::Store::open(dir.path()).expect("a store");
    let manifest = sf_bake::Manifest::default();
    for (level, want_terrain) in [(terrain_level(), true), (mesh_level(), false)] {
        let mut app = level_app();
        // The game's `exterior::build` gives the app the exterior's bake unless the level has its own terrain tiles.
        let chosen = provider(&level, &ws, &store, &manifest);
        assert_eq!(chosen.is_some(), want_terrain);
        let terrain = chosen.unwrap_or_else(|| Arc::new(ExteriorTiles(ext.clone())));
        assert_eq!(terrain.worldspace() == &ws, want_terrain, "the terrain serves the level's worldspace only when it draws the land");
        app.insert_resource(TerrainWorld::new(terrain));
        crate::exterior::test_world_setup_in(&mut app, ws.clone());
        crate::exterior::run_setup_once(app.world_mut());
        let cams: Vec<(Entity, bool)> = {
            let mut q = app.world_mut().query_filtered::<(Entity, Has<TerrainCamera>), With<mw_game_core::exterior::ExteriorCamera>>();
            q.iter(app.world()).collect()
        };
        assert_eq!(cams.len(), 1, "one world camera");
        assert_eq!(cams[0].1, want_terrain, "TerrainCamera on a Terrain level's camera only");
    }
}

#[test]
fn a_terrain_level_spawns_no_greybox_land_and_no_trimesh_collider() {
    let ws = WorldspaceId::new("level/terrain-test");
    let dir = tempfile::tempdir().expect("a folder");
    let store = sf_bake::Store::open(dir.path()).expect("a store");
    for (level, meshes, bodies_expected) in [(terrain_level(), 0_usize, 0_usize), (mesh_level(), 2, 2)] {
        let mut app = level_app();
        crate::level::land::add(&mut app, &level, &ws, &store);
        crate::level::land::run_spawn_once(app.world_mut());
        let spawned = {
            let mut q = app.world_mut().query::<&Mesh3d>();
            q.iter(app.world()).count()
        };
        assert_eq!(spawned, meshes, "Mesh3d entities (ground + rock on a Mesh level, none on Terrain)");
        let bodies = app.world().resource::<Physics>().world(&ws).map_or(0, sf_physics::PhysicsWorld::len);
        assert_eq!(bodies, bodies_expected, "trimesh colliders (the terrain chunks cover a Terrain level)");
    }
}
