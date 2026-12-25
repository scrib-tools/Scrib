//! LEAF-1 is reachable (scene `level-fall-leaves`): its trees are listed as crowns that shed, near its cameras; the records they name are
//! there and work; the panel binds.


use glam::DVec2;
use sf_bigworld_bevy::{CanopyForest, ForestSheds};
use sf_coords::WorldPos;
use sf_fx_bevy::sf_fx::{self, FX_LEAVES, SheddingCrowns, Sheds};
use sf_records::{RecordDb, RecordFormat, SourceId, apply_record_file};
use sf_scenekit_bevy::sf_scenekit::{Kit, KitValue};
use sf_scenekit_bevy::{KitActions, ScenekitPlugin};
use sf_weather_bevy::SeasonPin;

use super::*;

const LEVEL: &str = "fall-leaves";

fn shipped() -> Sheds {
    let mut db = RecordDb::new();
    sf_fx::register_kinds(&mut db).unwrap();
    for (i, file) in ["fx/leaf_fall", "fx/needle_fall", "falling_leaves"].into_iter().enumerate() {
        let text = mw_base::GAME.text(&format!("records/{file}.ron"));
        apply_record_file(&mut db, SourceId(i.try_into().unwrap()), &text, RecordFormat::Ron).unwrap_or_else(|e| panic!("{file}: {e}"));
    }
    for (id, effect) in db.iter::<sf_fx::EffectDef>() {
        assert_eq!(effect.check(), Ok(()), "{}", id.as_str());
    }
    let mut sheds = Sheds::default();
    assert_eq!(sheds.refill(&db), Vec::<String>::new());
    sheds
}

#[test]
fn trees_that_shed_stand_round_every_camera_of_the_scene() {
    let level = find(LEVEL).expect("the level loads").1;
    let land = level.land.clone().expect("a land");
    let sheds = shipped();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default())).init_asset::<Image>().init_asset::<Shader>().init_asset::<Mesh>().init_asset::<StandardMaterial>();
    app.add_plugins((sf_bigworld_bevy::CanopyPlugin, sf_bigworld_bevy::NearTreesPlugin)).init_resource::<SheddingCrowns>();
    let mut store = app.world_mut().resource_mut::<sf_tunables_bevy::Tunables>();
    let id = store.0.id_of(&sf_bigworld_bevy::sf_bigworld::tunables::MESH_ENABLED).expect("registered by the plugin");
    store.0.write(id, true, sf_tunables_bevy::SetBy::Console).expect("a switch");
    scatter::add(&mut app, &level);
    for camera in &level.cameras {
        let over = f64::from(camera.eye.y) - land.ground(DVec2::new(camera.eye.x.into(), camera.eye.z.into())).expect("on the land");
        assert!((0.4..6.0).contains(&over), "{}: {over:.1} m over the ground", camera.name);
        app.world_mut().resource_mut::<SheddingCrowns>().wanted = Some((WorldPos::from_f64(camera.eye.as_dvec3()), 40.0));
        for _ in 0..300 {
            app.update();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let crowns = app.world().resource::<SheddingCrowns>();
        let of = |kind: &str| crowns.iter().filter(|(_, c)| c.sheds.as_str() == kind).count();
        eprintln!("{}: {} broad, {} conifers", camera.name, of("broad_leaf"), of("conifer"));
        assert!(of("broad_leaf") >= 5 && of("conifer") >= 3, "{}", camera.name);
        assert!(crowns.iter().all(|(_, c)| sheds.get(&c.sheds).is_some()));
        // Lively: some always in the air round the camera, several times as many in a gust, and the ceiling is not reached in still air.
        let births = |wind: f32| crowns.iter().take(16).map(|(_, c)| sheds.get(&c.sheds).unwrap().shed.births_per_s(std::f32::consts::PI * c.half.x * c.half.z, wind, None, 0.0)).sum::<f32>();
        eprintln!("  {:.1} a second in still air, {:.1} at 8 m/s, {:.1} at 15 m/s", births(0.0), births(8.0), births(15.0));
        assert!(births(0.0) > 0.5 && births(8.0) > 3.0 * births(0.0));
    }
    assert!(app.world().contains_resource::<CanopyForest>() && app.world().contains_resource::<ForestSheds>());
}

#[test]
fn the_scene_turns_them_on_and_every_row_of_the_panel_binds() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-fall-leaves\"").expect("the scene")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    for word in ["level: \"fall-leaves\"", "\"fx.enabled=true\"", "\"fx.leaves.enabled=true\"", "\"fx.leaves.seasons=true\"", "\"bigworld.mesh.enabled=true\"", "\"LEAF-1\""] {
        assert!(scene.contains(word), "{word}");
    }
    assert!(!FX_LEAVES.default_value(), "off in the game");

    let kit: Kit = kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), ScenekitPlugin));
    kit::add(&mut app, Some(LEVEL));
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    kit.check_bindings(|t| catalog.id(t).is_some(), |a| app.world().resource::<KitActions>().has(a)).expect("every row is bound");
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["LEAF-1"]);

    // The season's names are the records' own.
    sf_scenekit_bevy::press(app.world_mut(), "season", Some(KitValue::Index(3))).expect("autumn");
    let pinned = app.world().resource::<SeasonPin>().0.clone().expect("pinned");
    assert!(shipped().iter().all(|(_, k)| k.shed.seasons.iter().any(|(name, _)| *name == pinned)), "{pinned}");
    sf_scenekit_bevy::press(app.world_mut(), "season", Some(KitValue::Index(0))).expect("the calendar's");
    assert_eq!(app.world().resource::<SeasonPin>().0, None);
}
