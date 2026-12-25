//! The storm at sea (scene `level-open-sea-storm`, check WA-52; storm-sea.md D0): the open-sea level under the thunderstorm, with a
//! panel of its own. Reach: the panel binds the game's catalog, the scene's command line turns the storm sea on, its cameras stand over
//! the waves. (Sun in a gap over its view: `mw_environment_bevy` `deck_gaps_tests`.)

use sf_scenekit_bevy::sf_scenekit::{Kit, Row};
use sf_tunables_bevy::overrides::{apply_overrides, parse_set};
use sf_tunables_bevy::{SetBy, Value};

const SCENE: &str = "level-open-sea-storm";
const KIT: &str = "open-sea-storm";

/// The switches the scene turns on and the game's base mod keeps off.
const SWITCHES: &[&str] = &["water.whitecaps", "water.sea_far_waves", "water.crest_light", "water.sea_long_swell"];

fn entry() -> String {
    let registry = mw_base::GAME.text("scenes.ron");
    let start = registry.find(&format!("name: \"{SCENE}\"")).expect("the scene");
    registry[start..start + registry[start..].find("\n        ),").expect("entry end")].to_owned()
}

/// The scene's flags, in order.
fn flags() -> Vec<String> {
    let entry = entry();
    let flags = &entry[entry.find("flags: [").expect("flags") + "flags: [".len()..];
    flags[..flags.find(']').expect("flags end")].split(',').map(|w| w.trim().trim_matches('"').to_owned()).filter(|w| !w.is_empty()).collect()
}

#[test]
fn the_storm_scene_opens_on_the_open_sea_under_a_thunderstorm() {
    let entry = entry();
    assert!(entry.contains("level: \"open-sea\"") && entry.contains(&format!("kit: \"{KIT}\"")) && entry.contains("hour: 15.0"));
    assert!(flags().windows(2).any(|w| w[0] == "--weather" && w[1] == "thunderstorm"));
    let level = crate::level::find("open-sea").expect("the level").1;
    for name in ["storm", "across"] {
        let eye = level.cameras.iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no camera {name}")).eye;
        // A sea of 5.5 m (16 m/s) throws single crests to about 5.5 m over its level.
        assert!(eye.y >= 8.0, "{name} stands over the crests");
    }
}

#[test]
fn the_storm_scenes_panel_binds_and_its_command_line_turns_the_storm_on() {
    let kit = Kit::parse(&mw_base::GAME.text(&format!("levels/{KIT}.kit.ron"))).expect("the kit parses");
    let mut store = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    for name in kit.tunables() {
        assert!(store.id(name).is_some(), "{name} is not in the game's catalog");
    }
    for name in SWITCHES.iter().chain(&["water.sea_wind_mps", "water.cascades"]) {
        assert!(kit.tunables().any(|n| n == *name), "{name} row");
    }
    assert!(kit.quick_keys().is_empty(), "panel only, no keys");
    let mut app = bevy::prelude::App::new();
    super::storm_light::rows(&mut app, &kit);
    let sky: Vec<_> = kit.rows().filter_map(|r| if let Row::Slider { action: Some(a), .. } = r { Some(a.clone()) } else { None }).collect();
    assert!(sky.iter().any(|a| a == "storm-gaps"), "the gap's slider");
    for action in &sky {
        assert!(super::storm_light::offers(action), "{action} is a slider of the storm's sky");
    }
    let sets: Vec<_> = flags().windows(2).filter(|w| w[0] == "--set").map(|w| parse_set(&w[1]).expect("a set")).collect();
    let refused = apply_overrides(&mut store, &sets, SetBy::CommandLine, Some("--set"));
    assert!(refused.is_empty(), "{refused:?}");
    let get = |name: &str| store.get(store.id(name).unwrap_or_else(|| panic!("{name}"))).clone();
    let records = mw_base::GAME.text("records/tunables.ron");
    for name in SWITCHES {
        assert_eq!(get(name), Value::Bool(true), "{name} on in the scene");
        let row = &records[records.find(&format!("id: \"{name}\"")).unwrap_or_else(|| panic!("{name}: the game's row"))..];
        assert!(row[..row.find(")),").expect("row end")].contains("value: \"false\""), "{name}: off in the game");
    }
    assert_eq!(get("water.sea_wind_mps"), Value::Float(16.0));
}
