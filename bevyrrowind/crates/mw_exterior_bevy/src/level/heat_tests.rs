//! HAZE-1 is reachable (scene `level-heat-haze`): the real level and the shipped records, with the game's own plugin. No window, no
//! renderer, no install.

use std::sync::Arc;

use mw_fx_bevy::GameHeatPlugin;
use mw_mods::base_record_db;
use sf_heat_bevy::HeatStats;
use sf_heat_bevy::sf_heat::{HEAT_ENABLED, HeatDef, Library};
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_scenekit_bevy::{KitActions, ScenekitPlugin};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world_bevy::WorldPosOf;
use sf_world_bevy::big_space::plugin::BigSpaceMinimalPlugins;
use sf_world_bevy::big_space::prelude::FloatingOrigin;

use super::*;

const LEVEL: &str = "heat-haze";

fn level() -> Level {
    crate::level::find(LEVEL).expect("the level loads").1
}

/// `level`'s hot places under the game's haze, switched on.
fn show(level: &Level) -> App {
    let ws = crate::level::worldspace(LEVEL);
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), BigSpaceMinimalPlugins, TunablesPlugin, GameHeatPlugin(Some(Arc::new(base_record_db())))))
        .init_resource::<WorldspaceRegistry>()
        .insert_resource(HotPlaces(level.heat.clone(), ws.clone()));
    app.world_mut().run_system_cached(spawn).expect("it runs");
    let entry = WorldspaceRegistry::ensure_in(app.world_mut(), &ws);
    app.world_mut().spawn((FloatingOrigin, to_grid(WorldPos::from_f64(level.cameras[0].eye.as_dvec3())), ChildOf(entry.root)));
    app.world_mut().write_message(SetTunable::new("heat.enabled", "true", SetBy::Console));
    app.update();
    app.update();
    app
}

#[test]
fn every_hot_place_of_the_scene_is_a_record_and_in_a_picture() {
    let (level, library) = (level(), Library::of(&base_record_db()));
    let (mut plumes, mut layers) = (0, 0);
    for place in &level.heat {
        let middle = match library.get(&RecordId::new(&place.source)).unwrap_or_else(|| panic!("no record {}", place.source)) {
            HeatDef::Plume { from_m, height_m, .. } => {
                plumes += 1;
                place.at + Vec3::Y * place.size * (from_m + 0.5 * height_m)
            }
            HeatDef::Layer { .. } => {
                layers += 1;
                assert!(place.area.min_element() > 0.0, "{} has an area", place.source);
                place.at
            }
        };
        // 70 degrees high, 16:9 (`exterior::setup`).
        let (high, wide) = (35.0_f32.to_radians().tan(), 35.0_f32.to_radians().tan() * 16.0 / 9.0);
        let seen = level.cameras.iter().any(|c| {
            let p = Transform::from_translation(c.eye).looking_at(c.target, Vec3::Y).compute_affine().inverse().transform_point3(middle);
            p.z < 0.0 && (p.y / p.z).abs() < high && (p.x / p.z).abs() < wide
        });
        assert!(seen, "{} is in no camera's picture", place.source);
    }
    assert!(plumes >= 3 && layers == 1, "{plumes} {layers}");
}

/// The haze finds each of them, where the level says, in the level's own render layer.
#[test]
fn each_place_becomes_hot_where_the_level_says() {
    let mut level = level();
    level.heat[0].yaw = 90.0;
    let mut app = show(&level);
    assert_eq!(app.world().resource::<HeatStats>().hot, level.heat.len(), "all have a record");
    let layer = app.world().resource::<WorldspaceRegistry>().get(&crate::level::worldspace(LEVEL)).unwrap().layer;
    let all: Vec<(Entity, HeatSource, Transform, RenderLayers)> =
        app.world_mut().query::<(Entity, &HeatSource, &Transform, &RenderLayers)>().iter(app.world()).map(|(e, s, t, l)| (e, s.clone(), *t, l.clone())).collect();
    assert_eq!(all.len(), level.heat.len());
    for ((entity, source, transform, layers), place) in all.iter().zip(&level.heat) {
        assert_eq!((source.source.as_str(), source.size, source.area), (place.source.as_str(), place.size, place.area));
        assert_eq!(*layers, RenderLayers::layer(layer));
        assert!(transform.rotation.angle_between(Quat::from_rotation_y(place.yaw.to_radians())) < 1e-3);
        let at = app.world_mut().run_system_cached_with(|In(e): In<Entity>, at: WorldPosOf| at.get(e), *entity).unwrap().expect("it has a place");
        assert!(WorldPos::from_f64(place.at.as_dvec3()).delta_f32(at).length() < 1e-3);
    }
}

#[test]
fn a_level_without_the_word_has_none() {
    let mut app = App::new();
    add(&mut app, &crate::level::find("spell-range").expect("another level").1, &crate::level::worldspace("spell-range"));
    assert!(!app.world().contains_resource::<HotPlaces>());
}

#[test]
fn the_scene_turns_the_haze_on_and_the_panel_binds() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-heat-haze\"").expect("the scene")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    assert!(scene.contains("level: \"heat-haze\"") && scene.contains("\"heat.enabled=true\"") && scene.contains("\"HAZE-1\""));
    assert!(!HEAT_ENABLED.default_value(), "off in the game");
    let kit: Kit = crate::level::kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    let mut app = show(&level());
    app.add_plugins(ScenekitPlugin);
    crate::level::kit::add(&mut app, Some(LEVEL));
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    let actions = app.world().resource::<KitActions>();
    kit.check_bindings(|t| catalog.id(t).is_some(), |a| actions.has(a)).expect("every row is bound");
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["HAZE-1"]);
}
