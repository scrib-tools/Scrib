//! The open-sea level (`levels/open-sea.ron`, scene `level-open-sea`, check WA-47; storm sea slice 1, BG-325): a sea with
//! no land and no shore, deep water under both cameras. Reach: the panel binds the game's catalog and has the camera row,
//! the scene turns whitecaps on at its start, and the game's own row leaves them off.

use sf_scenekit_bevy::sf_scenekit::{Kit, Row};
use sf_tunables_bevy::overrides::{apply_overrides, parse_set};
use sf_tunables_bevy::{SetBy, Value};

const LEVEL: &str = "open-sea";
const SCENE: &str = "level-open-sea";

fn level() -> sf_level::Level {
    crate::level::find(LEVEL).expect("the open-sea level parses and validates").1
}

/// The `--set` arguments of the scene's entry in `scenes.ron`, in order.
fn scene_sets() -> Vec<String> {
    let registry = mw_base::GAME.text("scenes.ron");
    let start = registry.find(&format!("name: \"{SCENE}\"")).expect("scene level-open-sea");
    let entry = &registry[start..start + registry[start..].find("\n        ),").expect("entry end")];
    assert!(entry.contains(&format!("level: \"{LEVEL}\"")), "the scene opens the open-sea level");
    let flags = &entry[entry.find("flags: [").expect("flags") + "flags: [".len()..];
    let flags = &flags[..flags.find(']').expect("flags end")];
    let words: Vec<String> = flags.split(',').map(|w| w.trim().trim_matches('"').to_owned()).filter(|w| !w.is_empty()).collect();
    words.windows(2).filter(|w| w[0] == "--set").map(|w| w[1].clone()).collect()
}

#[test]
fn the_open_sea_is_deep_water_with_no_land_and_no_shore() {
    let level = level();
    let sea = level.sea.expect("a sea");
    assert!(level.shore.is_none() && level.land.is_none(), "no shore square, no land: open sea everywhere");
    assert!(sea.level.abs() < 1e-9 && (sea.wind - 12.0).abs() < 1e-6, "level 0, wind 12");
    assert_eq!(level.weather.as_deref(), Some("clear"));
    assert_eq!(level.hour, Some(10.0));
    // The sea is open everywhere (no wet mask), and the only solid thing is a seabed at least 60 m down.
    let (input, mask) = crate::level::sea_of(&level, &crate::level::worldspace(LEVEL)).expect("the sea is read");
    assert!(mask.is_none(), "no wet mask: open sea everywhere");
    assert!(input.level.abs() < 1e-6);
    let bed = level.objects.iter().map(|o| f64::from(o.at.y)).fold(f64::NEG_INFINITY, f64::max);
    assert!(bed <= -60.0, "the seabed's top is {bed} m");
    // Cameras 3 m and 12 m over the water.
    for (name, height) in [("low", 3.0_f32), ("high", 12.0)] {
        let camera = level.cameras.iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no camera {name}"));
        assert!((camera.eye.y - height).abs() < 1e-6, "{name} eye at {}", camera.eye.y);
        assert!(f64::from(camera.eye.y) - bed >= 60.0, "{name}: deep water under the camera");
    }
}

#[test]
fn the_open_seas_panel_binds_and_whitecaps_are_on_by_the_scene_only() {
    let kit = Kit::parse(&mw_base::GAME.text("levels/open-sea.kit.ron")).expect("the kit parses");
    let mut store = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    for name in kit.tunables() {
        assert!(store.id(name).is_some(), "{name} is not in the game's catalog");
    }
    for name in ["water.whitecaps", "water.whitecaps.threshold", "water.choppiness", "water.sea_wind_mps", "water.sea_fetch_m", "water.sea_far_waves", "water.crest_light", "water.sea_long_swell"] {
        assert!(kit.tunables().any(|n| n == name), "{name} row");
    }
    let camera_row = kit.sections.iter().flat_map(|s| &s.rows).any(|r| {
        matches!(r, Row::Choice { action: Some(a), options_from: Some(o), .. } if a == "camera-go" && o == crate::level::kit::CAMERAS)
    });
    assert!(camera_row, "the Go to camera row");
    assert!(kit.quick_keys().is_empty(), "panel only, no keys");
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["WA-47"]);
    // The game's value: off. The scene's command line turns them on.
    let get = |store: &sf_tunables_bevy::sf_tunables::Tunables, name: &str| store.get(store.id(name).unwrap_or_else(|| panic!("{name}"))).clone();
    let records = mw_base::GAME.text("records/tunables.ron");
    for name in ["water.whitecaps", "water.sea_far_waves", "water.crest_light", "water.sea_long_swell"] {
        let row = &records[records.find(&format!("id: \"{name}\"")).expect("the game's row")..];
        assert!(row[..row.find(")),").expect("row end")].contains("value: \"false\""), "{name}: off in the game: the base mod's row");
    }
    let sets: Vec<_> = scene_sets().iter().map(|a| parse_set(a).expect("a set")).collect();
    let refused = apply_overrides(&mut store, &sets, SetBy::CommandLine, Some("--set"));
    assert!(refused.is_empty(), "{refused:?}");
    for name in ["water.whitecaps", "water.sea_far_waves", "water.crest_light", "water.sea_long_swell"] {
        assert_eq!(get(&store, name), Value::Bool(true), "{name} on in the scene");
    }
}
