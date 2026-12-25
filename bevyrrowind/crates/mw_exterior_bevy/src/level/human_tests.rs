//! HUM-1 is reachable (scene `level-human`): the real level and its own panel, with the game's own plugin. No window, no renderer, no
//! install, so nothing here says how it looks.

use std::sync::Arc;
use std::time::Duration;

use bevy::mesh::morph::MeshMorphWeights;
use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
use mw_fx_bevy::GameHumanPlugin;
use sf_human_bevy::sf_human::HUMAN_ENABLED;
use sf_human_bevy::{HumanBody, HumanStats};
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_scenekit_bevy::{KitActions, ScenekitPlugin, current, press};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world_bevy::big_space::plugin::BigSpaceMinimalPlugins;
use sf_world_bevy::big_space::prelude::{CellCoord, FloatingOrigin};

use super::*;

const LEVEL: &str = "human";

fn level() -> Level {
    crate::level::find(LEVEL).expect("the level loads").1
}

/// The framework's own files, as the game's VFS has them.
fn vfs() -> Arc<sf_vfs::Vfs> {
    let base = mw_base::GAME.dir().unwrap().join("../../superfargoth/base");
    Arc::new(sf_vfs::Vfs::builder().mount(sf_vfs::DirSource::scan("framework", base).unwrap()).build())
}

/// The scene's people and panel as `level::add` puts them in.
fn show(on: bool) -> App {
    let (level, ws) = (level(), crate::level::worldspace(LEVEL));
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), BigSpaceMinimalPlugins, TunablesPlugin))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<SkinnedMeshInverseBindposes>()
        .add_plugins((GameHumanPlugin(vfs()), ScenekitPlugin))
        .init_resource::<WorldspaceRegistry>();
    crate::level::kit::add(&mut app, Some(LEVEL));
    add(&mut app, &level, &ws);
    app.world_mut().run_system_cached(spawn).expect("it runs");
    let entry = WorldspaceRegistry::ensure_in(app.world_mut(), &ws);
    app.world_mut().spawn((FloatingOrigin, to_grid(WorldPos::from_f64(level.cameras[0].eye.as_dvec3())), ChildOf(entry.root)));
    if on {
        app.world_mut().write_message(SetTunable::new("character.human.enabled", "true", SetBy::Console));
    }
    app.update();
    app
}

/// Frames until `done`.
fn until(app: &mut App, what: &str, done: impl Fn(&mut World) -> bool) {
    for _ in 0..1000 {
        app.update();
        if done(app.world_mut()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("{what}");
}

fn first(world: &mut World) -> &HumanBody {
    world.query_filtered::<&HumanBody, With<Adjusted>>().single(world).expect("one person the panel changes")
}

/// Every person stands there in a figure with the weights and on the layer the level gives it.
#[test]
fn every_person_of_the_level_is_shown_as_the_file_says() {
    let mut app = show(true);
    let level = level();
    assert!(level.humans.len() >= 3);
    until(&mut app, "not all are shown", |w| w.query::<&HumanBody>().iter(w).filter(|b| b.shape().is_some()).count() == level.humans.len());
    let layer = RenderLayers::layer(app.world().resource::<WorldspaceRegistry>().get(&crate::level::worldspace(LEVEL)).unwrap().layer);
    let world = app.world_mut();
    let all: Vec<_> = world.query::<(&HumanBody, &Transform)>().iter(world).map(|(b, t)| (b.shape().unwrap().0.clone(), t.translation, b.meshes().collect::<Vec<_>>())).collect();
    for place in &level.humans {
        let (cell, at) = to_grid(WorldPos::from_f64(place.at.as_dvec3()));
        assert_eq!(cell, CellCoord::default(), "near the middle: the places compare as they are");
        let found = all.iter().filter(|(shape, there, _)| *shape == place.shape && there.distance(at.translation) < 1e-4).count();
        assert_eq!(found, 1, "{place:?}");
    }
    for mesh in all.iter().flat_map(|(_, _, meshes)| meshes) {
        assert_eq!(world.get::<RenderLayers>(*mesh), Some(&layer));
    }
}

#[test]
fn the_first_camera_has_everyone_whole_and_another_the_first_ones_head() {
    let level = level();
    // 70 degrees high, 16:9 (`exterior::setup`).
    let (high, wide) = (35.0_f32.to_radians().tan(), 35.0_f32.to_radians().tan() * 16.0 / 9.0);
    let sees = |c: &sf_level::CameraDef, at: Vec3| {
        let p = Transform::from_translation(c.eye).looking_at(c.target, Vec3::Y).compute_affine().inverse().transform_point3(at);
        p.z < 0.0 && (p.y / p.z).abs() < high && (p.x / p.z).abs() < wide
    };
    // The made-up body is 1.74 m high, its hands 0.7 m out; long legs add 0.2 m for each weight.
    for place in &level.humans {
        let top = 1.74 + 0.2 * place.shape.iter().find(|(n, _)| n == "legs").map_or(0.0, |(_, w)| *w);
        for corner in [Vec3::new(-0.7, 0.0, 0.0), Vec3::new(0.7, 0.0, 0.0), Vec3::new(-0.7, top, 0.0), Vec3::new(0.7, top, 0.0)] {
            assert!(sees(&level.cameras[0], place.at + corner), "{place:?}: {corner}");
        }
    }
    let head = level.humans[0].at + Vec3::Y * 1.6;
    let near = level.cameras.iter().find(|c| c.eye.distance(head) < 1.2).expect("a camera near the head");
    assert!(sees(near, head));
    assert!(near.eye.z > head.z, "from the front: the person faces +z");
}

/// Each slider of the panel, moved to its end: the first person's figure is shown with that weight, and its face moves.
#[test]
fn every_slider_reaches_the_person_who_is_shown() {
    let mut app = show(true);
    until(&mut app, "nobody is shown", |w| first(w).shape().is_some());
    let kit = app.world().resource::<ActiveKit>().kit.clone();
    let mut moved = (0, 0);
    for row in kit.rows() {
        let (Row::Slider { max, .. }, Ok(Bind::Action(action))) = (row, row.bind()) else { continue };
        #[expect(clippy::cast_possible_truncation, reason = "a slider's number")]
        let weight = *max as f32;
        press(app.world_mut(), row.id(), Some(KitValue::Float(*max))).expect("it is bound");
        assert_eq!(current(app.world(), row), Some(KitValue::Float(f64::from(weight))), "the panel shows it");
        if let Some(name) = action.strip_prefix("human.shape.") {
            moved.0 += 1;
            until(&mut app, action, |w| first(w).shape().is_some_and(|s| s.get(name) == Some(weight)));
            // Known to the model: a name it lacks would change nothing and only be told in the log.
            let model = Arc::clone(first(app.world_mut()).model().unwrap());
            assert!(model.shape(name).is_some() || model.mixes.iter().any(|m| m.name == name), "{name}");
        } else if let Some(name) = action.strip_prefix("human.face.") {
            moved.1 += 1;
            assert!(first(app.world_mut()).live().any(|l| l == name), "{name} can move");
            until(&mut app, action, |w| {
                let meshes: Vec<Entity> = first(w).meshes().collect();
                meshes.iter().any(|m| matches!(w.get::<MeshMorphWeights>(*m), Some(MeshMorphWeights::Value { weights }) if weights.contains(&weight)))
            });
        }
    }
    assert_eq!(moved, (3, 1), "legs, weight and jaw; the mouth");
    // The others stay as the file has them.
    let world = app.world_mut();
    let others: Vec<_> = world.query_filtered::<&Human, Without<Adjusted>>().iter(world).map(|h| h.shape.0.clone()).collect();
    assert_eq!(others, level().humans[1..].iter().map(|h| h.shape.clone()).collect::<Vec<_>>());
}

#[test]
fn the_scene_turns_it_on_and_every_row_is_bound_and_the_game_has_it_off() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-human\"").expect("the scene")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    assert!(scene.contains("level: \"human\"") && scene.contains("\"character.human.enabled=true\"") && scene.contains("\"HUM-1\""));
    assert!(!HUMAN_ENABLED.default_value(), "off in the game");
    let kit: Kit = crate::level::kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    let mut app = show(false);
    for _ in 0..30 {
        app.update();
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(app.world().resource::<HumanStats>().made, 0, "off: nobody is built");
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    let actions = app.world().resource::<KitActions>();
    kit.check_bindings(|t| catalog.id(t).is_some(), |a| actions.has(a)).expect("every row is bound");
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["HUM-2", "HUM-1"]);
}

/// HUM-2: each switch puts its garment on the first person or takes it off, and all three wear what the file says without a complaint.
#[test]
fn every_switch_of_the_clothes_reaches_the_figure() {
    let mut app = show(true);
    until(&mut app, "nobody is shown", |w| first(w).shape().is_some());
    let kit = app.world().resource::<ActiveKit>().kit.clone();
    let wardrobe = Arc::clone(app.world().resource::<sf_human_bevy::HumanLibrary>().wardrobe());
    for worn in level().humans.iter().flat_map(|h| &h.worn) {
        assert!(wardrobe.garments.iter().any(|g| g.name == *worn), "{worn}");
    }
    let mut switches = 0;
    for row in kit.rows() {
        let Ok(Bind::Action(action)) = row.bind() else { continue };
        let Some(name) = action.strip_prefix(WEAR) else { continue };
        switches += 1;
        assert!(wardrobe.garments.iter().any(|g| g.name == name), "{name}");
        let Some(KitValue::Bool(before)) = current(app.world(), row) else { panic!("{name}: the panel shows it") };
        assert_eq!(before, level().humans[0].worn.iter().any(|w| w == name));
        let meshes = first(app.world_mut()).meshes().count();
        press(app.world_mut(), row.id(), None).expect("it is bound");
        assert_eq!(current(app.world(), row), Some(KitValue::Bool(!before)));
        let now = if before { meshes - 1 } else { meshes + 1 };
        until(&mut app, action, |w| first(w).meshes().count() == now);
    }
    assert_eq!(switches, 5);
}

#[test]
fn a_level_without_the_word_has_none() {
    let mut app = App::new();
    add(&mut app, &crate::level::find("spell-range").expect("another level").1, &crate::level::worldspace("spell-range"));
    assert!(!app.world().contains_resource::<People>());
}
