//! What LOOK-1 and GI-sky-1 ask is reachable (CONTRIBUTING "A check is proven reachable first"): both scenes carry the sky
//! light kit, every row binds a tunable of the game's catalog, its quick keys are the ones the checks name, and pressing the
//! rows changes the view (tonemapper, grade, bloom) and flips `gi.sky.enabled`, `exposure.mode` and the compensation. No
//! window, no GPU, no install: the kit and scenes are read from the base folder.

use bevy_app::App;
use bevy_post_process::bloom::Bloom;
use bevy_render::view::{ColorGrading, Tonemapping};
use sf_scenekit_bevy::sf_scenekit::{Kit, KitValue};
use sf_scenekit_bevy::{ActiveKit, ScenekitPlugin, press};
use sf_sky_bevy::ViewQualityCamera;
use sf_tunables_bevy::{Tunables, TunablesAppExt, TunablesPlugin};

fn kit() -> Kit {
    Kit::parse(&mw_base::GAME.text("levels/sky-light.kit.ron")).expect("the sky light kit parses")
}

/// The `scenes.ron` entry of `name`, as text.
fn scene(name: &str) -> String {
    let text = mw_base::GAME.text("scenes.ron");
    let at = text.find(&format!("name: \"{name}\"")).unwrap_or_else(|| panic!("scene {name} is registered"));
    text[at..text[at..].find("        ),").map_or(text.len(), |e| at + e)].to_owned()
}

/// Both scenes hold the sky light's conditions and serve both checks; the Balmora one is a cell scene naming the kit.
#[test]
fn both_scenes_carry_the_kit_and_its_conditions() {
    for (name, place) in [("level-sky-light", "level: \"sky-light\""), ("balmora-sky-light", "cell: \"Balmora\"")] {
        let s = scene(name);
        for want in [place, "hour: 12.0", "\"--weather\"", "exposure.mode=auto", "gi.sky.enabled=true", "\"GI-sky-1\", \"LOOK-1\""] {
            assert!(s.contains(want), "{name} lacks {want}");
        }
    }
    let balmora = scene("balmora-sky-light");
    assert!(balmora.contains("kit: \"sky-light\"") && balmora.contains("\"cloudy\"") && balmora.contains("camera:"));
    let kit = kit();
    let checks: Vec<&str> = kit.checks.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(checks, ["GI-sky-1", "LOOK-1"]);
}

/// Every row binds a tunable of the game's catalog (a typo would show a dead row), and the quick keys are Alt+5..8.
#[test]
fn every_row_binds_a_catalog_tunable_and_the_keys_are_the_briefs() {
    let kit = kit();
    let catalog = crate::perf::tunables::catalog_store().expect("the catalog");
    for name in kit.tunables() {
        assert!(catalog.id(name).is_some(), "{name} is not in the game's catalog");
    }
    let keys: Vec<(String, &str)> = kit.quick_keys().iter().map(|(k, r)| (k.label(), r.id())).collect();
    let want = [("Alt+5", "sky"), ("Alt+6", "eye"), ("Alt+7", "tonemap"), ("Alt+8", "bloom")];
    assert_eq!(keys, want.map(|(k, r)| (k.to_owned(), r)));
}

/// Pressing the rows as the keys and the panel do: the view's tonemapper, grade and bloom follow, and the toast names the
/// live tonemapper.
#[test]
fn the_look_rows_change_the_view() {
    let mut app = App::new();
    app.add_plugins((TunablesPlugin, bevy_time::TimePlugin)).init_resource::<bevy_input::ButtonInput<bevy_input::keyboard::KeyCode>>();
    app.register_tunables(sf_surface_bevy::TUNABLES);
    app.register_tunables(sf_sky_bevy::sf_sky::exposure::TUNABLES);
    app.add_plugins((mw_environment_bevy::quality_tunables::BloomPlugin, mw_environment_bevy::look::LookPlugin));
    app.insert_resource(ActiveKit { scene: "balmora-sky-light".into(), kit: kit() });
    app.add_plugins(ScenekitPlugin);
    let view = app.world_mut().spawn(ViewQualityCamera).id();
    app.update();
    let read = |app: &App, name: &str| {
        let t = app.world().resource::<Tunables>();
        t.get(t.id(name).unwrap()).to_string()
    };
    let pressed = |app: &mut App, row: &str, value: Option<KitValue>| {
        let out = press(app.world_mut(), row, value).unwrap_or_else(|e| panic!("{row}: {e}"));
        app.update();
        out
    };
    assert_eq!(app.world().get::<Tonemapping>(view), Some(&Tonemapping::TonyMcMapface));
    assert_eq!(pressed(&mut app, "tonemap", None), "Tonemapper: tony_mcmapface -> aces_fitted");
    assert_eq!(app.world().get::<Tonemapping>(view), Some(&Tonemapping::AcesFitted));
    pressed(&mut app, "tonemap", None);
    assert_eq!(app.world().get::<Tonemapping>(view), Some(&Tonemapping::AgX));
    assert!(app.world().get::<Bloom>(view).is_none());
    pressed(&mut app, "bloom", None);
    assert!(app.world().get::<Bloom>(view).is_some(), "Alt+8 turns bloom on");
    for (row, value) in [("contrast-bright", 1.5), ("contrast-shade", 1.25), ("saturation", 1.3), ("warmth", 0.02), ("gain", 1.1), ("lift", -0.03)] {
        pressed(&mut app, row, Some(KitValue::Float(value)));
    }
    let g = app.world().get::<ColorGrading>(view).expect("graded").clone();
    assert!((g.highlights.contrast - 1.5).abs() < 1e-6 && (g.shadows.contrast - 1.25).abs() < 1e-6 && (g.midtones.saturation - 1.3).abs() < 1e-6);
    assert!((g.global.temperature - 0.02).abs() < 1e-6 && (g.midtones.gain - 1.1).abs() < 1e-6 && (g.midtones.lift + 0.03).abs() < 1e-6);
    pressed(&mut app, "exposure", Some(KitValue::Float(1.5)));
    pressed(&mut app, "sharpen", Some(KitValue::Float(0.4)));
    assert_eq!((read(&app, "exposure.compensation_stops"), read(&app, "render.sharpen")), ("1.5".to_owned(), "0.4".to_owned()));
    assert_eq!(read(&app, "gi.sky.enabled"), "off");
    pressed(&mut app, "sky", Some(KitValue::Index(0)));
    assert_eq!(read(&app, "gi.sky.enabled"), "on");
    assert_eq!(pressed(&mut app, "eye", Some(KitValue::Index(1))), "Eye adaptation: on -> off");
}
