//! LOOKS-1 is reachable (scene `level-looks`): the real level and the shipped looks. No window, no renderer, no install.

use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_scenekit_bevy::{KitActions, ScenekitPlugin};
use sf_skin_bevy::{BodyMaterial, BodySettings, Looks, SkinPlugin};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world_bevy::big_space::plugin::BigSpaceMinimalPlugins;

use super::*;

const LEVEL: &str = "looks";

fn level() -> Level {
    crate::level::find(LEVEL).expect("the level loads").1
}

#[test]
fn every_piece_has_a_look_and_is_in_a_picture() {
    let (level, looks) = (level(), Looks::framework().expect("the looks load"));
    for piece in &level.body_parts {
        assert!(looks.0.contains_key(&piece.look), "no look {}", piece.look);
        // 70 degrees high, 16:9 (`exterior::setup`).
        let high = 35.0_f32.to_radians().tan();
        let seen = level.cameras.iter().any(|c| {
            let p = Transform::from_translation(c.eye).looking_at(c.target, Vec3::Y).compute_affine().inverse().transform_point3(piece.at);
            p.z < 0.0 && (p.y / p.z).abs() < high && (p.x / p.z).abs() < high * 16.0 / 9.0
        });
        assert!(seen, "{} at {} is in no camera's picture", piece.look, piece.at);
    }
    let kinds: std::collections::HashSet<_> = level.body_parts.iter().map(|p| std::mem::discriminant(&looks.0[&p.look])).collect();
    assert_eq!(kinds.len(), 3, "skin, eyes and hair");
}

#[test]
fn each_piece_is_drawn_with_its_look_while_the_switch_is_on() {
    let (level, ws) = (level(), crate::level::worldspace(LEVEL));
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), BigSpaceMinimalPlugins, TunablesPlugin))
        .init_asset::<Mesh>()
        .init_asset::<Image>()
        .init_asset::<StandardMaterial>()
        .add_plugins(SkinPlugin)
        .init_resource::<WorldspaceRegistry>()
        .insert_resource(Pieces(level.body_parts.clone(), ws));
    app.world_mut().run_system_cached(spawn).expect("it runs");
    app.update();
    let count = |app: &mut App| app.world_mut().query_filtered::<(), With<MeshMaterial3d<BodyMaterial>>>().iter(app.world()).count();
    assert_eq!(count(&mut app), 0, "off in the game");
    app.world_mut().write_message(SetTunable::new("character.looks.enabled", "true", SetBy::Console));
    app.update();
    app.update();
    assert!(app.world().resource::<BodySettings>().enabled);
    assert_eq!(count(&mut app), level.body_parts.len());
}

#[test]
fn the_scene_turns_the_looks_on_and_the_panel_binds() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-looks\"").expect("the scene")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    assert!(scene.contains("level: \"looks\"") && scene.contains("\"character.looks.enabled=true\"") && scene.contains("\"LOOKS-1\""));
    let kit: Kit = crate::level::kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TunablesPlugin, ScenekitPlugin));
    crate::level::kit::add(&mut app, Some(LEVEL));
    add(&mut app, &level(), &crate::level::worldspace(LEVEL));
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    let actions = app.world().resource::<KitActions>();
    kit.check_bindings(|t| catalog.id(t).is_some(), |a| actions.has(a)).expect("every row is bound");
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["LOOKS-1"]);
}
