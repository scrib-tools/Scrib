//! What the owner's WE-24 check asks is there (CONTRIBUTING "A check is proven reachable first"): land near and far in the
//! scene's view (its sun and shade: `mw_environment_bevy` `deck_gaps_tests`), and a panel whose rows work.

use std::sync::Arc;

use bevy::math::{DVec3, EulerRot, Quat, Vec3};
use bevy::prelude::*;
use mw_weather::WeatherType;
use sf_coords::WorldPos;
use sf_scenekit_bevy::sf_scenekit::{Kit, KitValue};
use sf_scenekit_bevy::{ActiveKit, KitActions, current, press};
use sf_terrain_bevy::sf_terrain::bake::BakedTerrain;
use sf_terrain_bevy::sf_terrain::{ResidentTile, TerrainHeights, WorldRay};
use sf_weather_bevy::WeatherRecords;
use sf_weather_bevy::sf_weather::WeatherBook;

use super::storm_light::{KIT, add};

/// The panel's rows are the switch and four sliders, no key; each slider shows the Thunderstorm's value and changes it, and
/// no other weather's.
#[test]
fn the_sliders_are_the_thunderstorms_own_values() {
    let kit = Kit::parse(&mw_base::GAME.text(&format!("levels/{KIT}.kit.ron"))).expect("the kit parses");
    assert_eq!(kit.tunables().collect::<Vec<_>>(), ["sky.breaks.enabled"]);
    assert!(kit.quick_keys().is_empty());
    let mut db = sf_records::RecordDb::new();
    let esm = db.add_source("Test.esm", &[]);
    let source = mw_weather::MwWeather::build(&db, None).define_into(&mut db, &[esm]).expect("weather records");
    for file in [mw_weather::EXTRA_PRESET_RECORDS, mw_weather::CLOUD_RECORDS] {
        sf_records::apply_record_file(&mut db, source, &mw_base::GAME.text(file), sf_records::RecordFormat::Ron).expect("the shipped weather");
    }
    let mut app = App::new();
    app.init_resource::<KitActions>().init_resource::<sf_scenekit_bevy::KitToast>().insert_resource(WeatherRecords(Arc::new(WeatherBook::from_db(&db)))).insert_resource(ActiveKit { scene: KIT.to_owned(), kit: kit.clone() });
    add(&mut app);
    let record = |app: &App, ty: WeatherType| {
        let book = &app.world().resource::<WeatherRecords>().0;
        book.preset_record(book.preset(&ty.preset_id()).expect("the weather")).clone()
    };
    let others: Vec<_> = WeatherType::ALL.into_iter().filter(|t| *t != WeatherType::Thunderstorm).map(|t| (t, record(&app, t))).collect();
    for (id, start, to) in [("clouds", 0.2, 2.0), ("shadow", 1.0, 0.8), ("gaps", 0.59, 0.5), ("eye", 0.35, 0.9), ("base", 250.0, 200.0), ("thickness", 2_000.0, 3_000.0), ("speed", 30.0, 0.0)] {
        let row = kit.row(id).cloned().expect("the row");
        let shown = |app: &App| if let Some(KitValue::Float(v)) = current(app.world(), &row) { v } else { panic!("{id} shows no value") };
        assert!((shown(&app) - start).abs() < 1e-5, "{id} opens on {}", shown(&app));
        press(app.world_mut(), id, Some(KitValue::Float(to))).expect("the slider works");
        assert!((shown(&app) - to).abs() < 1e-5, "{id} moves to {}", shown(&app));
    }
    let storm = record(&app, WeatherType::Thunderstorm);
    assert_eq!((storm.sky.deck_sun, storm.sky.deck_shadow, storm.clouds.coverage, storm.sky.eye_dark, storm.clouds.speed), (2.0, 0.8, 0.5, 0.9, 0.0));
    for (ty, was) in others {
        assert!(record(&app, ty) == was, "{ty:?} is untouched");
    }
}

/// From the scene's camera the land shows near and far: rays over the view meet it at every distance the gaps test covers.
#[test]
fn the_scene_looks_over_land_near_and_far() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"storm-light\"").expect("the scene is registered")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    assert!(scene.contains("camera: \"290,220,760,1490,20,620\"") && scene.contains("hour: 14.0") && scene.contains("\"--weather\", \"thunderstorm\""));
    let Some(bake) = mw_testkit::bake() else { return };
    let baked = BakedTerrain::new(bake.store.clone(), &bake.manifest, mw_bake::world::exterior());
    let mut heights = TerrainHeights::default();
    for c in baked.tiles().into_iter().filter(|c| c.level >= 2) {
        let product = baked.tile(c).expect("listed").expect("decodes");
        heights.insert(Arc::new(ResidentTile { tile: product.height_tile(), bounds: product.bounds }));
    }
    let (eye, ahead) = (DVec3::new(290.0, 220.0, 760.0), Vec3::new(1_200.0, -200.0, -140.0).normalize());
    let look = Transform::default().looking_to(ahead, Vec3::Y).rotation;
    let mut bands = [0_u32; 3];
    for (x, y) in (-30_i8..=30).flat_map(|x| (-15_i8..=15).map(move |y| (x, y))) {
        let dir = look * Quat::from_euler(EulerRot::YXZ, f32::from(x).to_radians(), f32::from(y).to_radians(), 0.0) * Vec3::NEG_Z;
        if let Some(hit) = heights.raycast(WorldRay { origin: WorldPos::from_f64(eye), dir }, 6_000.0) {
            bands[if hit.distance < 600.0 { 0 } else if hit.distance < 1_500.0 { 1 } else { 2 }] += 1;
        }
    }
    println!("rays on land under 600 m, 600-1500 m, 1.5-6 km: {bands:?}");
    assert!(bands.iter().all(|n| *n > 40), "{bands:?}");
}
