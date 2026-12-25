//! The Swash lab (`levels/swash-lab.ron`, scene `level-swash`, check WA-43; audit 2026-12-20 W4) meets Swash's scene
//! contract (`superfargoth/docs/research/swash-contract-and-golden-2026-12-20.md`): the 72 m square 33 m seaward of the
//! waterline, 2.2 m deep along its seaward rim as the host measures it, Swash's profile under and above the waterline,
//! land through the terrain with the bake's layer records. Reach: the panel binds the game, the camera row is there,
//! and the scene's start values win over a Medium options menu: shore and sand on, the High grid, Swash's foam.
//! That the layer names are in the real bake's table: `coast_lab_tests::every_levels_layer_names_are_in_the_real_layer_table`
//! (every level, this one included).

use bevy::math::{DVec2, DVec3};
use sf_coords::WorldPos;
use sf_scenekit_bevy::sf_scenekit::{Kit, Row};
use sf_terrain_bevy::sf_terrain::{TileCoord, layer_id};
use sf_tunables_bevy::overrides::{apply_overrides, parse_set};
use sf_tunables_bevy::{SetBy, Value};

const LEVEL: &str = "swash-lab";
const SCENE: &str = "level-swash";

fn level() -> sf_level::Level {
    crate::level::find(LEVEL).expect("the Swash lab parses and validates").1
}

/// The `--set` arguments of the scene's entry in `scenes.ron`, in order.
fn scene_sets() -> Vec<String> {
    let registry = mw_base::GAME.text("scenes.ron");
    let start = registry.find(&format!("name: \"{SCENE}\"")).expect("scene level-swash");
    let entry = &registry[start..start + registry[start..].find("\n        ),").expect("entry end")];
    assert!(entry.contains(&format!("level: \"{LEVEL}\"")), "the scene opens the Swash lab");
    let flags = &entry[entry.find("flags: [").expect("flags") + "flags: [".len()..];
    let flags = &flags[..flags.find(']').expect("flags end")];
    let words: Vec<String> = flags.split(',').map(|w| w.trim().trim_matches('"').to_owned()).filter(|w| !w.is_empty()).collect();
    words.windows(2).filter(|w| w[0] == "--set").map(|w| w[1].clone()).collect()
}

#[test]
fn the_swash_lab_meets_swashs_scene_contract() {
    let level = level();
    assert_eq!(level.land_draw, sf_level::LandDraw::Terrain, "the land draws through the terrain");
    let shore = level.shore.expect("a shore square");
    let sea = level.sea.expect("a sea");
    assert!((shore.size - 72.0).abs() < 1e-6, "Swash's DOMAIN, 72 m");
    let land = level.land.as_ref().expect("a land");
    let bed = |x: f64| land.ground(DVec2::new(x, 0.0)).expect("ground on the profile");
    // The waterline at x 0, the seaward rim 33 m out.
    let seaward = shore.seaward_of(&sea);
    let rim_x = f64::from(shore.at.x) + f64::from(seaward.x) * 36.0;
    assert!((rim_x + 33.0).abs() < 1e-6, "seaward rim at x {rim_x}");
    assert!(bed(-0.5) < sea.level && bed(0.5) > sea.level, "waterline at x 0: {:.2} {:.2}", bed(-0.5), bed(0.5));
    // Swash's profile (`island.wgsl:26-49`), within the level's roughness.
    for (x, want) in [(-30.0, -2.17), (-18.0, -1.66), (-10.0, -1.03), (-6.0, -0.62), (-2.0, -0.22), (2.0, 0.21), (6.0, 0.52), (12.0, 0.78)] {
        let got = bed(x);
        assert!((got - want).abs() < 0.06, "bed at x {x}: {got:.3} m, Swash {want} m");
    }
    // The host's measure, as the game logs it at start ("rim .. m deep, far .. m").
    let setup = crate::level::shore::setup_of(&level, 128).expect("the level's shore builds");
    println!("  swash-lab: rim {:.3} m deep, far {:.2} m", setup.placement.shelf, setup.placement.far);
    assert!((setup.placement.shelf - 2.2).abs() <= 0.1, "rim depth {:.3} m, Swash SHELF_DEPTH 2.2", setup.placement.shelf);
    assert!((setup.placement.far - 11.2).abs() <= 0.5, "far depth {:.2} m, Swash FAR_DEPTH 11.2", setup.placement.far);
    // The swell's default heading: Swash's PI / 2 - 9 deg in the square's frame (S6 checked: no double offset).
    let mut defaults = sf_tunables_bevy::sf_tunables::Tunables::default();
    let settings = sf_shore::ShoreSettings::read(&mut defaults).expect("registers");
    let swell = sf_shore::swell_for(&settings, &setup.frame, setup.toward);
    let heading = std::f64::consts::FRAC_PI_2 - 9f64.to_radians();
    assert!((swell.direction - heading).abs() < 1e-5, "swell heading {} vs Swash {heading}", swell.direction);
    for camera in ["surf", "swash", "above", "sea"] {
        assert!(level.cameras.iter().any(|c| c.name == camera), "no camera {camera}");
    }
}

#[test]
fn the_swash_labs_layers_draw_sand_grass_and_rock() {
    let level = level();
    let land = level.land.as_ref().expect("a land");
    assert_eq!((land.ground_layer.as_deref(), land.rock_layer.as_deref()), (Some("ai_grass_02"), Some("rock_coastal")));
    let at = |x: f64, z: f64| land.layer_name(DVec2::new(x, z));
    for (x, z) in [(-20.0, 0.0), (0.0, 30.0), (30.0, -30.0)] {
        assert_eq!(at(x, z), Some("sand"), "sand in the square at ({x}, {z})");
    }
    assert_eq!(at(90.0, 0.0), Some("ai_grass_02"), "grass behind the beach");
    assert_eq!(at(14.0, -100.0), Some("rock_coastal"), "rock on the outcrop");
    // The game's terrain provider gives those ids to its tiles.
    let ws = crate::level::worldspace(LEVEL);
    let dir = tempfile::tempdir().expect("a folder");
    let store = sf_bake::Store::open(dir.path()).expect("a store");
    let tiles = crate::level::terrain::provider(&level, &ws, &store, &sf_bake::Manifest::default()).expect("a Terrain level has tiles");
    let palette_at = |p: DVec3| tiles.layer_map(TileCoord::containing(WorldPos::from_f64(p), 0)).expect("a layer map").expect("built").palette;
    let beach = palette_at(DVec3::ZERO);
    assert!(beach.contains(&layer_id("sand")), "sand in the beach tile: {beach:?}");
    let outcrop = palette_at(DVec3::new(14.0, 0.0, -100.0));
    assert!(outcrop.contains(&layer_id("rock_coastal")), "rock in the outcrop's tile: {outcrop:?}");
}

#[test]
fn the_swash_labs_panel_binds_and_everything_is_on_at_start() {
    let kit = Kit::parse(&mw_base::GAME.text("levels/swash-lab.kit.ron")).expect("the kit parses");
    let mut store = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    for name in kit.tunables() {
        assert!(store.id(name).is_some(), "{name} is not in the game's catalog");
    }
    for name in ["shore.enabled", "shore.sand", "terrain.ground_window.enabled", "terrain.sand_look.style", "terrain.sand_look.water_depth", "shore.swell.height", "shore.swell.period", "shore.swell.angle", "water.foam.style", "water.sea_wind_mps", "water.sea_even_join", "water.sea_outer_surf"] {
        assert!(kit.tunables().any(|n| n == name), "{name} row");
    }
    let camera_row = kit.sections.iter().flat_map(|s| &s.rows).any(|r| {
        matches!(r, Row::Choice { action: Some(a), options_from: Some(o), .. } if a == "camera-go" && o == crate::level::kit::CAMERAS)
    });
    assert!(camera_row, "the Go to camera row");
    assert!(kit.quick_keys().is_empty(), "panel only, no keys");
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["WA-43"]);
    // The owner's options menu on Medium (run 2026-12-20: 1024 cells) and the foam's default style, then the scene's
    // command line, as the game layers them at start.
    let user: Vec<_> = ["shore.cells=1024", "water.foam.style=cut", "shore.sand=false"].iter().map(|a| parse_set(a).expect("a set")).collect();
    assert!(apply_overrides(&mut store, &user, SetBy::User, None).is_empty());
    let sets: Vec<_> = scene_sets().iter().map(|a| parse_set(a).expect("a set")).collect();
    let refused = apply_overrides(&mut store, &sets, SetBy::CommandLine, Some("--set"));
    assert!(refused.is_empty(), "{refused:?}");
    let settings = sf_shore::ShoreSettings::read(&mut store).expect("the shore's settings");
    assert!(settings.enabled, "shore on");
    assert!(settings.sand.enabled, "sand on");
    assert_eq!(settings.cells, 1536, "the High grid");
    let get = |name: &str| store.get(store.id(name).unwrap_or_else(|| panic!("{name}"))).clone();
    assert_eq!(get("water.foam.style"), Value::Str("swash".to_owned()), "Swash's foam");
    assert_eq!(get("terrain.ground_window.enabled"), Value::Bool(true));
    assert_eq!(get("terrain.sand_look.style"), Value::Str("swash".to_owned()));
}
