//! TR-BL1's panel is reachable (CONTRIBUTING "A check is proven reachable first"): the scene `terrain-blend` names the kit, the
//! kit parses, and every row binds a tunable of the game's catalog (a typo would show a dead row): the one switch and the five
//! sliders, nothing else. No window, no GPU, no install: the kit and the scene are read from the base folder.

use sf_scenekit_bevy::sf_scenekit::Kit;

fn kit() -> Kit {
    Kit::parse(&mw_base::GAME.text("levels/terrain-blend.kit.ron")).expect("the terrain blend kit parses")
}

#[test]
fn the_scene_names_the_kit_and_every_row_binds_a_catalog_tunable() {
    let text = mw_base::GAME.text("scenes.ron");
    let at = text.find("name: \"terrain-blend\"").expect("scene terrain-blend is registered");
    let scene = &text[at..text[at..].find("        ),").map_or(text.len(), |e| at + e)];
    for want in ["kit: \"terrain-blend\"", "\"--weather\", \"clear\"", "hour: 12.0", "\"TR-BL1\"", "camera: \""] {
        assert!(scene.contains(want), "the scene lacks {want}");
    }
    let kit = kit();
    let catalog = crate::perf::tunables::catalog_store().expect("the catalog");
    let names: Vec<&str> = kit.tunables().collect();
    for name in &names {
        assert!(catalog.id(name).is_some(), "{name} is not in the game's catalog");
    }
    let want = [
        "terrain.blend.enabled",
        "terrain.blend.band_m",
        "terrain.blend.normal_band_m",
        "terrain.blend.noise_m",
        "terrain.blend.min_height_m",
        "terrain.blend.max_distance_m",
    ];
    assert_eq!(names, want, "the switch and the five sliders, in order");
    let checks: Vec<&str> = kit.checks.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(checks, ["TR-BL1"]);
    assert_eq!(kit.checks[0].questions.len(), 4);
}
