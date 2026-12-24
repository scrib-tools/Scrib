//! Writes the weather map of a made-up world as one HTML file (weather/patches.md "The weather map"):
//! `cargo run -p sf_weather --example weather_page -- <out.html> [world.ron] [records.ron]`.
//! The world is a drawing: one letter per square, a legend from letters to climates. A new one needs
//! two text files, no code.

use std::collections::BTreeMap;

use glam::DVec2;
use serde::Deserialize;
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_weather::chart::{ChartInput, page};
use sf_weather::{BORDER_BAND_M, ClimateRaster, WeatherBook, WeatherState};

#[derive(Deserialize)]
struct World {
    title: String,
    note: String,
    seed: u64,
    days: f64,
    table_days: f64,
    cell_m: f64,
    legend: BTreeMap<char, String>,
    /// North to south, west to east; any letter not in the legend is sea.
    squares: Vec<String>,
    /// Column and row.
    places: Vec<(String, (f64, f64))>,
}

type Failed = Box<dyn std::error::Error>;

fn main() -> Result<(), Failed> {
    let mut args = std::env::args().skip(1);
    let out = args.next().ok_or("usage: weather_page <out.html> [world.ron] [records.ron]")?;
    let here = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/weather_page/");
    let mut read = |default: &str| std::fs::read_to_string(args.next().unwrap_or_else(|| format!("{here}{default}")));
    let world: World = ron::from_str(&read("island.ron")?)?;
    let records = read("records.ron")?;

    let mut db = RecordDb::new();
    sf_weather::register_kinds(&mut db)?;
    let source = db.add_source("world", &[]);
    let applied = apply_record_file(&mut db, source, &records, RecordFormat::Ron).map_err(|e| format!("{e:?}"))?;
    if !applied.errors.is_empty() {
        return Err(format!("{:?}", applied.errors).into());
    }
    let mut book = WeatherBook::from_db(&db);

    let width = world.squares.iter().map(|r| r.chars().count()).max().unwrap_or(0);
    let mut cells = Vec::new();
    for r in &world.squares {
        let row = r.chars().chain(std::iter::repeat(' ')).take(width);
        cells.extend(row.map(|c| world.legend.get(&c).and_then(|id| book.climate(&RecordId::new(id)))));
    }
    let raster = ClimateRaster::new(DVec2::ZERO, world.cell_m, u32::try_from(width)?, u32::try_from(world.squares.len())?, &cells, BORDER_BAND_M).ok_or("the world has no land")?;
    if !book.set_moving(Some(&raster)) {
        return Err("the records have no weather.main".into());
    }
    for w in &book.warnings {
        eprintln!("warning: {w}");
    }
    let places: Vec<_> = world.places.iter().map(|(n, (x, z))| (n.clone(), DVec2::new(*x, *z) * world.cell_m)).collect();
    let html = page(&ChartInput {
        title: &world.title,
        note: &world.note,
        book: &book,
        state: &WeatherState::new(world.seed),
        raster: &raster,
        places: &places,
        name: &|id| sf_weather::chart::plain_name(id),
        from: 0.0,
        days: world.days,
        step_hours: 0.5,
        table_days: world.table_days,
    });
    std::fs::write(&out, &html)?;
    println!("{out}: {} KB", html.len() / 1024);
    Ok(())
}
