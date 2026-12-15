//! What the owner's FG-14 check asks is there to see (CONTRIBUTING "A check is proven reachable first"): in `scene
//! ridge-patch` the regions' own weather lays Foggy's low cloud deck over the east, and the panel binds the game.

use bevy::math::{DVec2, DVec3};
use mw_environment_bevy::weather::WeatherSetup;
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_weather_bevy::sf_weather::WeatherMap;

/// `view`'s default `--day`, and the scene's hour.
const HOURS: f64 = 172.0 * 24.0 + 10.0;

#[test]
fn a_foggy_region_lies_to_the_east() {
    let Some(game) = mw_testkit::game() else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"ridge-patch\"").expect("the scene is registered")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    assert!(scene.contains("camera: \"-120,+70,80,293,250,-878\"") && scene.contains("hour: 10.0"));
    assert!(!scene.contains("\"--weather\"") && !scene.contains("\"--day\""), "one weather everywhere has no far deck of its own");
    let eye = DVec2::new(-120.0, 80.0);
    let setup = WeatherSetup::build(&game.db, DVec3::new(eye.x, 0.0, eye.y), HOURS, None, 0);
    // The scene keeps Foggy the low deck it was when the check was made (`sky.fog.valley` off).
    assert!(scene.contains("\"--set\", \"sky.fog.valley=false\""));
    let mut book = (*setup.book).clone();
    book.valley_fog = false;
    let mut map = WeatherMap::new(setup.raster().expect("regions"), sf_weather_bevy::sf_weather::MAP_SIZE, 64.0);
    assert!(!map.update(&book, &setup.state, HOURS, 10.0, eye).uniform, "regions differ");
    for d in [1_000.0, 1_250.0, 1_500.0] {
        let t = map.texel_at(eye + DVec2::X * d).expect("in the window");
        println!("{d} m: cover {:.2}, deck {:.0} m + {:.0} m", t.a[0], t.b[0], t.b[1]);
        assert!(t.a[0] > 0.5 && t.b[0] < 100.0, "{d} m: no low deck (cover {}, base {})", t.a[0], t.b[0]);
    }
}

/// The panel's rows bind the game's tunables, with no key, and the fix is what the scene opens on.
#[test]
fn the_panel_binds_the_game() {
    let kit = Kit::parse(&mw_base::GAME.text("levels/ridge-patch.kit.ron")).expect("the kit parses");
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    for name in kit.tunables() {
        assert!(catalog.id(name).is_some(), "{name} is not in the game's catalog");
    }
    assert!(kit.tunables().any(|t| t == sf_atmos_bevy::CLOUD_NEAR_EDGES.name()));
    assert!(sf_atmos_bevy::CLOUD_NEAR_EDGES.default_value());
    assert!(kit.quick_keys().is_empty());
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["FG-14"]);
}
