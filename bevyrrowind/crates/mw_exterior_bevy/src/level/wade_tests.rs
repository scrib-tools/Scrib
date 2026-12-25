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

/// A runner's foot is fast enough for the spray, a walker's is not, and where the spray takes over it is about as large as what it follows.
#[test]
fn a_runner_throws_spray_and_a_walker_does_not() {
    let library = super::effects::tests::library("");
    let db = mw_mods::base_record_db();
    let wade = sf_fx_bevy::sf_fx::WaterFx::of(&db).and_then(|fx| fx.wade.clone()).expect("legs do something");
    let speed = |id: &str| library.iter().find(|(e, _)| e.as_str() == id).unwrap_or_else(|| panic!("no {id}")).1.emitters[0].speed.1;
    for steps in [&wade.goes_in, &wade.pushes.steps] {
        let spray = steps.iter().find(|s| s.effect.as_str() == "wade_spray").expect("a step of its own");
        // A walker's swinging foot has about 3 m/s, a runner's 8 (`water_fx.ron`).
        assert!((3.5..8.0).contains(&spray.from_mps), "{spray:?}");
        for low in steps.iter().filter(|s| s.effect != spray.effect) {
            let before = speed(low.effect.as_str()) * (spray.from_mps / low.from_mps).min(wade.max_size);
            assert!((speed("wade_spray") / before - 1.0).abs() < 0.35, "{} m/s after {before}", speed("wade_spray"));
        }
    }
}

/// The river of `wade-river` rests; who stands in its fast stretch foams, who stands in the slow one does not, both can stand, and the
/// player walks in from the bank. The switch is on in the scene and off in the game.
#[test]
fn the_fast_stretch_foams_round_who_stands_there_and_the_slow_one_does_not() {
    use sf_water::WaterQuery;
    const LEVEL: &str = "wade-river";
    let level = std::sync::Arc::new(crate::level::find(LEVEL).expect("the level parses").1);
    let dir = tempfile::tempdir().expect("a folder");
    let app = super::land_tests::at_rest_of(LEVEL, &level, &sf_bake::Store::open(dir.path()).expect("a store"));
    let ws = crate::level::worldspace(LEVEL);
    let water = &app.world().resource::<mw_environment_bevy::water::Water>().world;
    let cover = water.get(&ws).expect("a water").cover();
    let kit = Kit::parse(&mw_base::GAME.text("levels/wade-river.kit.ron")).expect("the kit parses");
    let mut store = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    assert!(kit.tunables().all(|name| store.id(name).is_some()));
    let on = |store: &sf_tunables_bevy::sf_tunables::Tunables| store.get(store.id("water.reactive.foam_current").unwrap()).clone();
    assert_eq!(on(&store), Value::Float(0.0), "off in the game");
    let scenes = mw_base::GAME.text("scenes.ron");
    let entry = &scenes[scenes.find("name: \"level-wade-river\"").expect("the scene")..];
    let entry = &entry[..entry.find("\n        ),").expect("its end")];
    let sets: Vec<_> = entry.split('"').filter(|w| w.contains('=')).map(|w| parse_set(w).expect("a set")).collect();
    assert!(apply_overrides(&mut store, &sets, SetBy::CommandLine, Some("--set")).is_empty());
    let Value::Float(foam_current) = on(&store) else { panic!("a number") };
    #[allow(clippy::cast_possible_truncation)]
    let settings = sf_water_bevy::reactive::WaterReactiveSettings { foam_current: foam_current as f32, ..Default::default() };
    let rate = |name: &str| {
        let at = level.spawn(name).expect("a spawn").at.as_dvec3();
        let c = cover.at(bevy::math::DVec2::new(at.x, at.z)).expect("in the water");
        let s = water.sample(&ws, sf_coords::WorldPos::from_f64(at)).expect("in the water");
        println!("{name}: {:.2} m deep, {:.2} m/s", c.depth, c.current.length());
        assert!((0.25..1.0).contains(&c.depth) && (s.height - at.y) > 0.2, "{name} stands in it: {c:?}");
        settings.foam_rate(bevy::math::Vec3::ZERO, c.current)
    };
    let (fast, slow) = (rate("fast"), rate("slow"));
    assert!(fast > 0.5 && slow.abs() < 1e-6, "foam per second: {fast} and {slow}");
    let start = level.spawn("start").unwrap().at.as_dvec3();
    assert!(cover.at(bevy::math::DVec2::new(start.x, start.z)).is_none_or(|c| c.depth <= 0.0), "the player starts dry");
    // From the bank to the person in the fast stretch over ground one can climb, no deeper than to the hip.
    let land = level.land.as_ref().unwrap();
    let climb = f64::from(sf_controller::MoverParams::default().max_slope_deg).to_radians().tan();
    let (a, b) = (bevy::math::DVec2::new(start.x, start.z), bevy::math::DVec2::new(10.0, 0.0));
    let path: Vec<_> = (0..=20).map(|i| a.lerp(b, f64::from(i) / 20.0)).collect();
    for p in path.windows(2) {
        let (h0, h1) = (land.ground(p[0]).unwrap(), land.ground(p[1]).unwrap());
        assert!((h1 - h0).abs() <= climb * p[0].distance(p[1]) && cover.at(p[1]).is_none_or(|c| c.depth < 1.0), "{p:?}");
    }
}
