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
    assert_eq!(read(&app, "gi.sky.enabled"), "on");
    pressed(&mut app, "sky", Some(KitValue::Index(1)));
    assert_eq!(read(&app, "gi.sky.enabled"), "off");
    assert_eq!(pressed(&mut app, "eye", Some(KitValue::Index(1))), "Eye adaptation: on -> off");
}

// ---- EM-1: the emitter look scenes (emitters.md E1) ----

/// Both emitter scenes carry the emitters kit and start on `classic`; the Balmora one is at night.
#[test]
fn the_emitter_scenes_carry_the_kit_and_start_classic() {
    for (name, cell) in [("emitters-balmora-night", "cell: \"Balmora\""), ("emitters-census-fire", "cell: \"Seyda Neen, Census and Excise Office\"")] {
        let s = scene(name);
        for want in [cell, "kit: \"emitters\"", "render.emitters=classic", "\"EM-1\"", "camera:"] {
            assert!(s.contains(want), "{name} lacks {want}");
        }
    }
    assert!(scene("emitters-balmora-night").contains("hour: 21.5"));
}

fn start_on_classic(app: &mut App) {
    app.world_mut().write_message(sf_tunables_bevy::SetTunable::new("render.emitters", "classic", sf_tunables_bevy::SetBy::Console));
    app.update();
    app.update();
}

/// The kit's rows bind tunables (the catalog's, or the glow and flame classes' live ones), the switch is on Alt+5, and
/// pressing it flips `render.emitters`, a loaded glow material's emissive (classic -> the class's terms, and back) and an
/// emitting particle system's `emit` uniform (E2: the flame class lifts the "fully lit" cap; smoke keeps it).
#[test]
fn the_emitter_switch_changes_a_glow_material() {
    use bevy_asset::{AssetApp, AssetPlugin, Assets};
    use bevy_color::LinearRgba;
    use bevy_pbr::StandardMaterial;
    use mw_assets::emitters::{self, EmitterClasses, Tag};

    let kit = Kit::parse(&mw_base::GAME.text("levels/emitters.kit.ron")).expect("the emitters kit parses");
    let catalog = crate::perf::tunables::catalog_store().expect("the catalog");
    let live = ["render.emitter.glow.nits", "render.emitter.glow.floor", "render.emitter.flame.nits", "render.emitter.flame.floor"];
    for name in kit.tunables() {
        assert!(live.contains(&name) || catalog.id(name).is_some(), "{name} is neither in the catalog nor a class slider");
    }
    let keys: Vec<(String, &str)> = kit.quick_keys().iter().map(|(k, r)| (k.label(), r.id())).collect();
    assert_eq!(keys, [("Alt+5", "emitters"), ("Alt+7", "tonemap"), ("Alt+8", "bloom")].map(|(k, r)| (k.to_owned(), r)));
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["EM-1"]);

    let mut app = App::new();
    app.add_plugins((bevy_app::TaskPoolPlugin::default(), bevy_time::TimePlugin, AssetPlugin::default(), TunablesPlugin))
        .init_resource::<bevy_input::ButtonInput<bevy_input::keyboard::KeyCode>>()
        .init_asset::<StandardMaterial>()
        .init_asset::<mw_assets::ParticleMaterial>()
        .init_asset::<bevy_image::Image>();
    emitters::add(&mut app);
    // The base mod's own class file, as the game loads it.
    app.add_plugins(mw_environment_bevy::emitters::EmitterRecords(None));
    app.insert_resource(ActiveKit { scene: "emitters-balmora-night".into(), kit });
    app.add_plugins(ScenekitPlugin);
    app.update();
    let flame_class = app.world().resource::<EmitterClasses>().0.get("flame").cloned().expect("the base mod has the flame class");
    assert!(app.world().resource::<EmitterClasses>().0.get("glow").is_some(), "the base mod has the glow class");
    // The game's order: the kit checks its rows in `PostStartup`, before the first `PreUpdate`; the class sliders must
    // already exist then (owner run 2026-12-14: "kit error: row glow-nits: no tunable").
    // The kit names its first unbound row; this app has no Look tunables (the game's catalog has), so after the fix
    // that is a Look row, never one of the Emitters section above it.
    let toast = app.world().resource::<sf_scenekit_bevy::KitToast>().text.clone();
    assert!(!toast.contains("render.emitter."), "{toast}");

    // The classic arm first (the default is `classes`), so the press below shows the change.
    start_on_classic(&mut app);

    // A glow surface as the loaders make it: classic terms, tagged.
    let tag = Tag { source: emitters::SOURCE_GLOW_MAP, colour: LinearRgba::WHITE, texture: Some("textures/tx_made_up_glow.dds".into()), lit: None };
    let texture = app.world_mut().resource_mut::<Assets<bevy_image::Image>>().add(bevy_image::Image::default());
    let classic = emitters::terms(tag.source, None);
    let mut material = StandardMaterial { emissive_texture: Some(texture), ..Default::default() };
    emitters::apply(&mut material, &tag);
    emitters::note(&material, tag);
    let handle = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(material);
    app.update();
    let emissive = |app: &App| app.world().resource::<Assets<StandardMaterial>>().get(&handle).map(|m| (m.emissive.red, m.emissive_exposure_weight)).unwrap();
    let read = |app: &App, name: &str| {
        let t = app.world().resource::<Tunables>();
        t.get(t.id(name).unwrap()).to_string()
    };
    assert_eq!(read(&app, "render.emitters"), "classic");
    let before = emissive(&app);
    assert_eq!(before, (classic.scale, 1.0), "classic: fully lit at the interior exposure");

    // Particle systems as the particle path makes them (the fire's flame: a NIF emissive colour, so an emissive texture;
    // its ash: plain).
    let particles = |app: &mut App, emissive_texture| {
        let source = StandardMaterial { emissive_texture, ..Default::default() };
        let extension = mw_assets::ParticleExt::for_source(&source, Some("textures/tx_made_up_fire.dds".into()));
        app.world_mut().resource_mut::<Assets<mw_assets::ParticleMaterial>>().add(mw_assets::ParticleMaterial { base: source, extension })
    };
    let fire_texture = app.world_mut().resource_mut::<Assets<bevy_image::Image>>().add(bevy_image::Image::default());
    let flame = particles(&mut app, Some(fire_texture));
    let ash = particles(&mut app, None);
    let emit = |app: &App, h: &bevy_asset::Handle<mw_assets::ParticleMaterial>| {
        let e = app.world().resource::<Assets<mw_assets::ParticleMaterial>>().get(h).unwrap().extension.emit();
        [e.x, e.y, e.z]
    };
    let same = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5);
    assert!(same(emit(&app, &flame), [0.0; 3]) && same(emit(&app, &ash), [0.0; 3]), "classic: every particle system lit and capped");

    let out = press(app.world_mut(), "emitters", None).expect("Alt+5 presses");
    for _ in 0..2 {
        app.update();
    }
    assert_eq!(out, "Emitter classes: classic -> classes");
    assert_eq!(read(&app, "render.emitters"), "classes");
    let after = emissive(&app);
    assert_ne!(after, before, "the glow material's emissive follows the switch");
    assert!(after.1 < 1.0, "a class weights the exposure by nits/(nits+floor): {after:?}");
    let start = flame_class.terms_with(flame_class.nits, flame_class.min_on_screen);
    assert!(same(emit(&app, &flame), [start.scale, start.weight, 1.0]), "the flame takes the flame class: {:?}", emit(&app, &flame));
    assert!(same(emit(&app, &ash), [0.0; 3]), "ash keeps the cap");
    press(app.world_mut(), "flame-nits", Some(KitValue::Float(400.0))).expect("flame slider");
    for _ in 0..2 {
        app.update();
    }
    let hotter = emit(&app, &flame);
    assert!(hotter[0] > start.scale && hotter[2] > 0.0, "the flame slider moves the flame: {hotter:?}");

    // A class slider moves it live; the switch back restores classic exactly.
    press(app.world_mut(), "glow-nits", Some(KitValue::Float(500.0))).expect("slider");
    for _ in 0..2 {
        app.update();
    }
    let moved = emissive(&app);
    assert_ne!(moved, after, "the nits slider moves the class");
    press(app.world_mut(), "emitters", Some(KitValue::Index(0))).expect("back to classic");
    for _ in 0..2 {
        app.update();
    }
    assert_eq!(emissive(&app), before);
    assert!(same(emit(&app, &flame), [0.0; 3]), "classic again: the flame lit and capped as before");

    // A slider moved while classic is live changes nothing on screen, and applies on the switch to classes.
    press(app.world_mut(), "glow-nits", Some(KitValue::Float(900.0))).expect("slider");
    for _ in 0..2 {
        app.update();
    }
    assert_eq!(emissive(&app), before, "classic ignores the class sliders");
    press(app.world_mut(), "emitters", Some(KitValue::Index(1))).expect("to classes");
    for _ in 0..2 {
        app.update();
    }
    let at_900 = emissive(&app);
    assert!(at_900.0 > moved.0 && at_900.1 > moved.1, "the value set on classic is live: {at_900:?} vs 500 nits {moved:?}");
}

// ---- GF-4: the Ghostfence scene (emitters.md E1b, BG-292, BG-294) ----

/// Scene `ghostfence-far` forces the froxel fog on (the fence's blue lights only light fog through it) and the kit has the
/// switch beside the class's three tint sliders; the flag is the command-line layer, so it beats the saved option that has
/// the volume off (the owner's `sky.froxels.enabled off`).
#[test]
fn the_ghostfence_scene_forces_the_froxel_fog_on_over_a_saved_off() {
    use sf_tunables_bevy::sf_tunables::{SetBy, Value};
    let s = scene("ghostfence-far");
    for want in ["\"--set\", \"sky.froxels.enabled=true\"", "\"--set\", \"render.emitters=classes\"", "\"GF-4\""] {
        assert!(s.contains(want), "ghostfence-far lacks {want}");
    }
    let kit = Kit::parse(&mw_base::GAME.text("levels/ghostfence.kit.ron")).expect("the ghostfence kit parses");
    let rows: Vec<&str> = kit.tunables().collect();
    for want in ["sky.froxels.enabled", "render.emitter.forcefield.tint_r", "render.emitter.forcefield.tint_g", "render.emitter.forcefield.tint_b"] {
        assert!(rows.contains(&want), "the kit has no row for {want}: {rows:?}");
    }
    let mut store = crate::perf::tunables::catalog_store().expect("the catalog");
    let id = store.id("sky.froxels.enabled").expect("in the game's catalog");
    store.set_by(id, Value::Bool(false), SetBy::User).unwrap();
    assert_eq!(store.get(id), &Value::Bool(false), "the saved option is off");
    store.set_by(id, Value::Bool(true), SetBy::CommandLine).unwrap();
    assert_eq!((store.get(id), store.var(id).set_by()), (&Value::Bool(true), SetBy::CommandLine), "the scene's --set beats it");
}
