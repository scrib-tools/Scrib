//! The wading level (`levels/wade.ron`, scene `level-wade`, check WA-48): the player can walk from the dry deck into every depth, the panel
//! binds, the scene switches it on and the game leaves it off, and what the shipped record asks for exists and ends by itself.

use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_tunables_bevy::Value;
use sf_tunables_bevy::overrides::{apply_overrides, parse_set};
use sf_tunables_bevy::SetBy;

fn level() -> sf_level::Level {
    crate::level::find("wade").expect("the wading level parses and validates").1
}

/// The tops from west to east: each lower than the one before, by no more than one walks up again, down to where one still stands.
#[test]
fn one_walks_from_the_deck_into_every_depth() {
    let level = level();
    let surface = level.water.expect("a pool").level;
    let depths: Vec<f64> = ["deck", "ankle", "shin", "knee", "hip", "chest"]
        .iter()
        .map(|name| {
            let o = level.objects.iter().find(|o| o.name.as_deref() == Some(*name)).unwrap_or_else(|| panic!("no {name}"));
            let sf_level::Shape::Box { size } = o.shape else { panic!("{name} is a box") };
            f64::from(surface) - f64::from(o.at.y + size.y)
        })
        .collect();
    let step = f64::from(sf_controller::MoverParams::default().step_up);
    assert!(depths[0] < 0.0 && depths[1] > 0.0, "{depths:?}");
    assert!(depths.windows(2).all(|d| d[1] > d[0] && d[1] - d[0] <= step), "{depths:?}, steps of {step}");
    assert!((1.2..1.5).contains(&depths[5]), "to the chest, not yet swimming: {depths:?}");
    assert_eq!(level.actors.len(), 2);
}

#[test]
fn the_panel_binds_and_only_the_scene_switches_it_on() {
    let kit = Kit::parse(&mw_base::GAME.text("levels/wade.kit.ron")).expect("the kit parses");
    let mut store = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    for name in kit.tunables() {
        assert!(store.id(name).is_some(), "{name} is not in the game's catalog");
    }
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["WA-48"]);
    let scenes = mw_base::GAME.text("scenes.ron");
    let entry = &scenes[scenes.find("name: \"level-wade\"").expect("the scene")..];
    let entry = &entry[..entry.find("\n        ),").expect("its end")];
    let sets: Vec<_> = entry.split('"').filter(|w| w.contains('=')).map(|w| parse_set(w).expect("a set")).collect();
    let on = |store: &sf_tunables_bevy::sf_tunables::Tunables| store.get(store.id("fx.wading.enabled").unwrap()).clone();
    assert_eq!(on(&store), Value::Bool(false), "off in the game");
    let refused = apply_overrides(&mut store, &sets, SetBy::CommandLine, Some("--set"));
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(on(&store), Value::Bool(true));
}

#[test]
fn the_shipped_effects_of_a_leg_exist_and_end() {
    let library = super::effects::tests::library("");
    let db = mw_mods::base_record_db();
    let wade = sf_fx_bevy::sf_fx::WaterFx::of(&db).and_then(|fx| fx.wade.clone()).expect("legs do something");
    let steps = wade.goes_in.iter().chain(&wade.pushes.steps).chain(&wade.comes_out).map(|s| &s.effect);
    for id in steps.chain(wade.drips.as_ref().map(|d| &d.effect)) {
        let effect = library.get(id).unwrap_or_else(|| panic!("no effect {id:?}"));
        assert!(effect.emitters.iter().all(|e| matches!(e.spawn, sf_fx_bevy::sf_fx::Spawn::Burst(_))), "{id:?} ends by itself");
    }
}
