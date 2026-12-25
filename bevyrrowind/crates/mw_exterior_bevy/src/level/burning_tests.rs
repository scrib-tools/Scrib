//! FX-2 is reachable (scene `level-fire`): the real level and its made-up emitters, on both paths. No window, no renderer, no install.

use bevy::time::TimeUpdateStrategy;
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_scenekit_bevy::{KitActions, ScenekitPlugin};
use sf_world_bevy::big_space::plugin::BigSpaceMinimalPlugins;

use super::*;

const LEVEL: &str = "fire-lab";

fn level() -> Level {
    crate::level::find(LEVEL).expect("the level loads").1
}

fn show(level: &Level) -> App {
    let ws = crate::level::worldspace(LEVEL);
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), BigSpaceMinimalPlugins))
        .insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(16)))
        .init_asset::<Image>()
        .init_asset::<StandardMaterial>()
        .init_asset::<NifAnimation>()
        .init_resource::<WorldspaceRegistry>()
        .insert_resource(mw_assets::LightCalibration::default());
    add(&mut app, level, &ws);
    app.update();
    assert_eq!(app.world_mut().query::<&Burning>().iter(app.world()).count(), 0, "no world yet");
    WorldspaceRegistry::ensure_in(app.world_mut(), &ws);
    app.update();
    app.update();
    app
}

/// Each stands once, where the level says, as a model's emitter whose picture and effect the graphics card's path takes too.
#[test]
fn everything_the_level_names_stands_and_can_go_either_way() {
    let level = level();
    let mut app = show(&level);
    let places: usize = level.standing.iter().map(|s| s.places().count()).sum();
    assert_eq!(places, 110, "what FX-2 says the log says");
    let world = app.world_mut();
    let emitters: Vec<ParticleEmitter> = world.query::<&ParticleEmitter>().iter(world).cloned().collect();
    let by_name = world.query::<&StandingFx>().iter(world).filter(|s| matches!(s.effect, FxSource::Record(_))).count();
    assert_eq!(by_name, level.standing.iter().filter(|s| !s.as_model).map(|s| s.places().count()).sum::<usize>());
    assert_eq!(emitters.len() + by_name, places);
    let lamps = level.standing.iter().filter(|s| s.lamp_m > 0.0).count();
    assert_eq!(world.query_filtered::<(), (With<PointLight>, With<Burning>)>().iter(world).count(), lamps);
    assert!(!world.contains_resource::<Waiting>(), "once");
    let (animations, materials, server) = (world.resource::<Assets<NifAnimation>>(), world.resource::<Assets<StandardMaterial>>(), world.resource::<AssetServer>());
    for emitter in &emitters {
        let model = animations.get(&emitter.animation).expect("made");
        assert!(!emitter.systems.is_empty());
        for &i in &emitter.systems {
            let system = &model.particles[i as usize];
            let material = materials.get(&model.materials[system.material]).expect("made");
            let picture = server.get_path(material.base_color_texture.as_ref().expect("a card").id()).map(|p| p.to_string());
            assert_eq!(picture.as_deref(), Some(CARD));
            mw_assets::gpu_particles::convert(system, material, picture, None, 200.0).expect("the graphics card takes it");
        }
    }
}

/// The new flames stand beside the old ones, and all the level names by record is a shipped effect that can burn on.
#[test]
fn the_new_fires_are_shipped_effects_that_burn_on() {
    let db = mw_mods::base_record_db();
    let level = level();
    let named: Vec<&str> = level.standing.iter().filter(|s| !s.as_model).map(|s| s.effect.as_str()).collect();
    assert!(named.contains(&"torch_flame") && named.contains(&"campfire"), "{named:?}");
    for name in named {
        let effect = db.get::<EffectDef>(&RecordId::new(name)).unwrap_or_else(|| panic!("no effect {name}"));
        assert_eq!(effect.check(), Ok(()), "{name}");
        assert!(effect.emitters.iter().all(|e| matches!(e.spawn, sf_fx_bevy::sf_fx::Spawn::Rate(_))), "{name}: only streams burn on");
    }
}

/// One more emitter is one more entry in the file, and a loaded effect needs none.
#[test]
fn a_loaded_effect_stands_by_its_name() {
    let mut level = level();
    level.standing.truncate(1);
    (level.standing[0].as_model, level.standing[0].effect, level.standing[0].lamp_m) = (false, "made_up_flame".to_owned(), 0.0);
    let mut app = show(&level);
    let world = app.world_mut();
    let stands: Vec<_> = world.query::<&StandingFx>().iter(world).map(|s| s.effect.clone()).collect();
    assert_eq!(stands, [FxSource::Record(RecordId::new("made_up_flame"))]);
    let mut none = App::new();
    add(&mut none, &crate::level::find("spell-range").expect("another level").1, &crate::level::worldspace("spell-range"));
    assert!(!none.world().contains_resource::<Waiting>());
}

#[test]
fn the_scene_is_there_and_the_panel_binds() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-fire\"").expect("the scene")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    assert!(scene.contains("level: \"fire-lab\"") && scene.contains("\"mw.particles.gpu=true\"") && scene.contains("\"FX-2\""));
    assert!(!mw_assets::gpu_particles::GPU.default_value(), "off in the game");
    let kit: Kit = crate::level::kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    let mut app = show(&level());
    app.add_plugins(ScenekitPlugin);
    crate::level::kit::add(&mut app, Some(LEVEL));
    crate::level::weather_pick::add(&mut app, &crate::level::worldspace(LEVEL), crate::level::weather_pick::of_kit(&kit).expect("a weather row"));
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    let actions = app.world().resource::<KitActions>();
    kit.check_bindings(|t| catalog.id(t).is_some(), |a| actions.has(a)).expect("every row is bound");
    assert!(kit.quick_keys().is_empty());
}

/// With the records as shipped each made-up model has its new effect: one that is there, checked, that burns on, about as large as its file says.
#[test]
fn the_new_fires_stand_in_for_the_old() {
    use sf_fx_bevy::sf_fx::{NOTHING, StandIn, StandInFx, StandIns};
    let db = mw_mods::base_record_db();
    let of = StandIns::of(&db);
    let picture = CARD.strip_prefix("embedded://").expect("embedded");
    for (model, new) in [("old_torch", "torch_flame"), ("old_fire", "campfire"), ("old_smoke", "smoke_column")] {
        let old = models(LEVEL).expect("the file")[model].emitters[0].clone();
        let high = mw_assets::gpu_particles::height_m(&mw_assets::gpu_particles::as_model(&old).expect("a model's"));
        let StandIn::Effect(id, size) = of.pick(picture, high) else { panic!("{model}: {high} m") };
        assert_eq!(id.as_str(), new, "{model}: {high} m");
        assert!((0.5..2.0).contains(&size), "{model}: {size}");
    }
    for (id, record) in db.iter::<StandInFx>() {
        for step in record.play.iter().filter(|s| s.effect.as_str() != NOTHING) {
            let effect = db.get::<EffectDef>(&step.effect).unwrap_or_else(|| panic!("{}: no effect {}", id.as_str(), step.effect.as_str()));
            assert!(effect.emitters.iter().all(|e| matches!(e.spawn, sf_fx_bevy::sf_fx::Spawn::Rate(_))), "{}: only streams burn on", step.effect.as_str());
        }
    }
}
