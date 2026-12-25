//! A made-up world with one ridge, written as a world folder and read back as the game reads it.

use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_worldgen::climate::ClimateFile;
use sf_worldgen::climate_classes::ClassTable;

use super::*;

/// The game's weather records with the shipped climates of generated worlds.
fn db() -> RecordDb {
    let (mut db, source) = crate::weather::tests::db();
    let applied = apply_record_file(&mut db, source, &mw_base::GAME.text(mw_weather::WORLD_CLIMATES), RecordFormat::Ron).unwrap();
    assert!(applied.errors.is_empty(), "{:?}", applied.errors);
    db
}

const SIDE: usize = 160;
const STEP_M: f64 = 50.0;

/// 8 km of land with a ridge from north to south in the middle, 1500 m high, water along the west edge.
fn guide() -> Guide {
    let heights = (0..SIDE * SIDE).map(|i| {
        #[allow(clippy::cast_precision_loss)]
        let x = (i % SIDE) as f32;
        if x < 20.0 { -20.0 } else { 20.0 + 1500.0 * (1.0 - (x - 80.0).abs() / 25.0).max(0.0) }
    });
    Guide { w: SIDE, h: SIDE, spacing_m: STEP_M, sea_level_m: 0.0, fill_m: None, origin_m: [-4000.0, 4000.0], heights: heights.collect(), regions: None }
}

fn lay_in(dir: &Path, force: Option<&RecordId>) -> (WeatherSetup, Option<String>) {
    let db = db();
    let mut setup = WeatherSetup::build(&db, glam::DVec3::ZERO, 12.0, force, 0);
    let said = lay(&mut setup, dir, &guide(), &mw_base::GAME.text(mw_weather::WORLD_CLASSES), force, 12.0).unwrap();
    (setup, said)
}

#[test]
fn a_generated_world_brings_its_own_climates_and_heights() {
    let dir = tempfile::tempdir().unwrap();
    let file = ClimateFile::defaults();
    let map = sf_worldgen::climate_map::build(&guide(), &file, &ClassTable::whittaker()).unwrap();
    map.write(dir.path(), &file.declared).unwrap();
    let (setup, said) = lay_in(dir.path(), None);
    println!("{}", said.unwrap());
    let raster = setup.raster().unwrap();
    assert!(raster.climates().iter().all(|c| setup.book.climate_id(*c).as_str().starts_with("world/")), "no region of the game");
    assert!(raster.climates().len() > 1, "a ridge this high has more than one climate");
    let at = |x: f64| glam::DVec2::new(x, 0.0);
    assert!(raster.is_land(at(2000.0)) && !raster.is_land(at(-3600.0)));
    let (w, _) = raster.squares();
    let heights = raster.heights().unwrap();
    let highest = (0..heights.len()).max_by(|a, b| heights[*a].total_cmp(&heights[*b])).unwrap();
    let x = raster.square_min(u32::try_from(highest).unwrap()).x;
    assert!(x.abs() <= 300.0, "the ridge is at {x} of {w} squares");
    assert_eq!(setup.worldspace(), mw_world::ids::exterior().0);
    assert!(setup.towns().is_empty(), "the game's towns are not in this world");
}

/// `--weather clear` holds in a generated world too, and a folder without climates keeps the regions.
#[test]
fn a_forced_weather_holds_there_and_a_folder_without_climates_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let clear = RecordId::new("mw_weather/clear");
    assert!(lay_in(dir.path(), None).1.is_none());
    let file = ClimateFile::defaults();
    sf_worldgen::climate_map::build(&guide(), &file, &ClassTable::whittaker()).unwrap().write(dir.path(), &file.declared).unwrap();
    let (setup, _) = lay_in(dir.path(), Some(&clear));
    for &c in setup.raster().unwrap().climates() {
        for hours in [12.0, 300.0] {
            assert_eq!(setup.book.preset_id(setup.state.current(&setup.book, c, hours).unwrap()), &clear);
        }
    }
}

/// Every class the engine's table can give has a line, and every line a climate.
#[test]
fn every_class_of_the_shipped_table_has_a_climate() {
    let listed = ClassClimates::parse(&mw_base::GAME.text(mw_weather::WORLD_CLASSES)).unwrap();
    let book = sf_weather::WeatherBook::from_db(&db());
    for name in ClassTable::whittaker().names() {
        assert!(listed.climates.contains_key(name), "{name}");
    }
    for id in listed.climates.values().chain([&listed.other]) {
        assert!(book.climate(&RecordId::new(id)).is_some(), "{id}");
    }
}
