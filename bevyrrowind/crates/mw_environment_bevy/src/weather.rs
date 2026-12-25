//! `bevyrrowind weather ...`: inspect the weather records (`mw_weather`,
//! loaded through the `morrowind-weather` mod) without running the game.

use clap::Subcommand;
use mw_install::MorrowindInstall;
use mw_weather::{climate_id, preset_name_of};
use sf_records::RecordId;
use bevy_ecs::world::World;
use sf_sky_bevy::GameClock;
use sf_weather::{WeatherBook, WeatherState};
use sf_weather_bevy::{WeatherRecords, WorldWeather, WorldWeatherMap};

use mw_boot_bevy::Result;

#[derive(Subcommand)]
pub enum WeatherCommand {
    /// The weather changes a region will go through (`WeatherState::forecast`), one row per change slot.
    Forecast {
        /// `REGN` id, e.g. "Bitter Coast Region".
        region: String,
        /// Game days to list.
        #[arg(long, default_value_t = 3.0)]
        days: f64,
        /// World weather seed (the save's `WeatherState::seed`).
        #[arg(long, default_value_t = 0)]
        seed: u64,
        /// Start, in game hours since the weather clock's zero.
        #[arg(long, default_value_t = 0.0)]
        from: f64,
    },
    /// The weather map: writes one HTML file with rain, storms and fog travelling over the island.
    Map {
        #[arg(long, default_value = "weather-map.html")]
        out: std::path::PathBuf,
        /// Game days to draw.
        #[arg(long, default_value_t = 10.0)]
        days: f64,
        /// World weather seed (the save's `WeatherState::seed`).
        #[arg(long, default_value_t = 0)]
        seed: u64,
        /// Start, in game hours since the weather clock's zero.
        #[arg(long, default_value_t = 0.0)]
        from: f64,
    },
}

pub fn run(install: &MorrowindInstall, command: WeatherCommand) -> Result {
    match command {
        WeatherCommand::Forecast {
            region,
            days,
            seed,
            from,
        } => forecast(install, &region, days, seed, from),
        WeatherCommand::Map { out, days, seed, from } => {
            let (_, content) = mw_boot_bevy::load(install, false)?;
            let html = map_page(&content.db, days, seed, from)?;
            std::fs::write(&out, &html)?;
            println!("{}: {} KB", out.display(), html.len() / 1024);
            Ok(())
        }
    }
}

/// The weather map of the exterior with its travelling weather on (`sf_weather::chart`).
fn map_page(db: &sf_records::RecordDb, days: f64, seed: u64, from: f64) -> std::result::Result<String, String> {
    let setup = WeatherSetup::build(db, glam::DVec3::ZERO, from, None, seed);
    let raster = setup.raster().ok_or("no region in the exterior")?;
    let mut book = (*setup.book).clone();
    if !book.set_moving(Some(&raster)) {
        return Err(format!("no travelling weather in the records ({})", mw_weather::MOVING_RECORDS));
    }
    for w in &book.warnings {
        eprintln!("warning: {w}");
    }
    let name = |id: &RecordId| {
        let region = db.iter::<tes3::esp::Region>().find(|(_, r)| climate_id(&r.id) == *id).map(|(_, r)| r.name.clone()).filter(|n| !n.is_empty());
        region.unwrap_or_else(|| name_for_people(id))
    };
    Ok(sf_weather::chart::page(&sf_weather::chart::ChartInput {
        title: "The weather over the island",
        note: "Rain, thunderstorms and fog are pieces that drift with the wind; the clouds, ash and snow under them belong to each region. Press Play, or drag the time. The game does not use this yet.",
        book: &book,
        state: &setup.state,
        raster: &raster,
        places: &towns(db),
        name: &name,
        from,
        days,
        step_hours: 0.5,
        table_days: 100.0,
    }))
}

/// A weather's or main weather's name for people.
pub fn name_for_people(id: &RecordId) -> String {
    preset_name_of(id).map_or_else(|| sf_weather::chart::plain_name(id), str::to_owned)
}

/// Interiors a place needs to count as a town on the weather map.
const TOWN_INTERIORS: usize = 6; // tunables: const (which names a developer's page shows)

/// The exterior's named places that several interiors are named after ("Balmora, ..."), at the middle of their cells.
#[allow(clippy::cast_precision_loss)]
fn towns(db: &sf_records::RecordDb) -> Vec<(String, glam::DVec2)> {
    let mut interiors = std::collections::HashMap::<&str, usize>::new();
    let mut cells = std::collections::BTreeMap::<&str, Vec<glam::DVec2>>::new();
    let size = mw_world::convert::CELL_UNITS * mw_world::convert::UNIT_METERS_F64;
    for (_, c) in db.iter::<tes3::esp::Cell>() {
        if c.is_interior() {
            if let Some((town, _)) = c.name.split_once(',') {
                *interiors.entry(town).or_default() += 1;
            }
        } else if !c.name.is_empty() {
            let (x, y) = c.data.grid;
            cells.entry(&c.name).or_default().push(glam::DVec2::new(f64::from(x) + 0.5, -f64::from(y) - 0.5) * size);
        }
    }
    let known = cells.into_iter().filter(|(n, _)| interiors.get(n).is_some_and(|i| *i >= TOWN_INTERIORS));
    known.map(|(n, at)| (n.to_owned(), at.iter().sum::<glam::DVec2>() / at.len() as f64)).collect()
}

fn forecast(install: &MorrowindInstall, region: &str, days: f64, seed: u64, from: f64) -> Result {
    let (_, content) = mw_boot_bevy::load(install, false)?;
    let book = WeatherBook::from_db(&content.db);
    let Some(climate) = book.climate(&climate_id(region)) else {
        let known: Vec<String> = content
            .db
            .iter::<tes3::esp::Region>()
            .map(|(_, r)| r.id.clone())
            .collect();
        return Err(format!(
            "no climate for region {region:?}; regions: {}",
            known.join(", ")
        )
        .into());
    };
    let record = book.climate_record(climate);
    let until = from + days.max(0.0) * 24.0;
    // Enough entries to reach `until` at the shortest change interval.
    let shortest = f64::from(record.change_interval_hours.0.max(0.1));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "small positive count"
    )]
    let count = ((until - from) / shortest).ceil() as usize + 2;
    let entries = WeatherState::new(seed).forecast(&book, climate, from, count);

    let weights: Vec<String> = record
        .weights
        .iter()
        .map(|(id, w)| format!("{} {w}", preset_name(id)))
        .collect();
    println!(
        "{} (seed {seed}): {}",
        book.climate_id(climate).as_str(),
        weights.join(", ")
    );
    println!(
        "changes every {:.1}-{:.1} h, transitions {:.2} h\n",
        record.change_interval_hours.0, record.change_interval_hours.1, record.transition_hours
    );
    println!("{:<12} {:<14} {:>12}", "starts", "weather", "transition");
    let mut counts = std::collections::BTreeMap::<String, usize>::new();
    for e in entries.iter().take_while(|e| e.start < until) {
        let name = preset_name(book.preset_id(e.preset));
        // The first entry is the weather already running at `from`.
        let start = e.start.max(from);
        println!(
            "{:<12} {:<14} {:>10.2} h{}",
            clock(start),
            name,
            e.transition_hours,
            if e.forced { "  (forced)" } else { "" }
        );
        *counts.entry(name).or_default() += 1;
    }
    let summary: Vec<String> = counts.iter().map(|(n, c)| format!("{n} {c}")).collect();
    println!("\n{}", summary.join(", "));
    Ok(())
}

/// The preset's name (`Thunderstorm`, `Windy`), else its id (mod-added presets).
fn preset_name(id: &RecordId) -> String {
    preset_name_of(id).map_or_else(|| id.as_str().to_owned(), str::to_owned)
}

/// `day N hh:mm` from game hours.
fn clock(hours: f64) -> String {
    #[expect(clippy::cast_possible_truncation, reason = "game hours fit an i64")]
    let minutes = (hours * 60.0).round() as i64;
    let (day, rem) = (minutes.div_euclid(24 * 60), minutes.rem_euclid(24 * 60));
    format!("day {day} {:02}:{:02}", rem / 60, rem % 60)
}

// -- live weather (M6 WE3, weather-adapter.md "App") --------------------------------

/// Climate when the camera's cell has none (synthetic levels, cells
/// without a region): Seyda Neen's.
const FALLBACK_REGION: &str = "Bitter Coast Region";

/// `--weather` values (and the level file's, BRP `set weather`'s) as a preset record id: a
/// Morrowind weather type or an extra preset (`mw_weather::preset_names`), any case, or any
/// preset record id with a `/` (a mod's own preset; [`WeatherSetup::build`] checks it exists).
pub fn parse_weather(s: &str) -> std::result::Result<RecordId, String> {
    let s = s.trim();
    if s.contains('/') {
        return Ok(RecordId::new(s));
    }
    mw_weather::preset_names().find(|(name, _)| name.eq_ignore_ascii_case(s)).map(|(_, id)| id).ok_or_else(|| {
        let names: Vec<_> = mw_weather::preset_names().map(|(name, _)| name.to_ascii_lowercase()).collect();
        format!("unknown weather {s:?}: {} (or a preset record id, e.g. mw_weather/windy)", names.join(", "))
    })
}

/// What an exterior run needs for `sf_weather_bevy::WeatherPlugin`: the
/// records, the state (seed, `--weather` force), and the exterior grid's
/// climates (`mw_region/<CELL region>`).
pub struct WeatherSetup {
    pub book: std::sync::Arc<WeatherBook>,
    pub state: WeatherState,
    pub cells: std::collections::HashMap<(i32, i32), sf_weather::ClimateIx>,
    pub fallback: Option<sf_weather::ClimateIx>,
    /// The weather at the start (forced, or the start cell's forecast), printed: its name.
    pub start: Option<String>,
    /// `SOUN` id -> VFS sound file for `sf_audio_bevy` (filled by `load_sounds`).
    pub sounds: sf_audio::SoundBank,
    /// The exterior's snow and ash cover looks (surface weather W5a: `mw_weather::cover`'s
    /// pick, resolved; the host decodes their textures for `sf_surface_bevy::CoverLayers`).
    pub cover: [Option<mw_weather::sf_surface::cover::SurfaceLayer>; mw_weather::sf_surface::cover::CoverChannel::COUNT],
    /// The exterior's towns, world X, Z: names on the weather map.
    towns: Vec<(String, glam::DVec2)>,
    /// Climates of a level or a generated world and the worldspace they lie in, instead of the exterior's ([`WeatherSetup::draw`]).
    drawn: Option<(sf_weather::ClimateRaster, RecordId)>,
}

/// Holds `preset` on `climates` for good, from long before `hours`.
fn hold_from_the_start(book: &WeatherBook, state: &mut WeatherState, climates: &[sf_weather::ClimateIx], preset: &RecordId, hours: f64) {
    for &c in climates {
        state.force(book.climate_id(c), preset, hours - 1.0e4, Some(0.0), Some(1.0e7));
    }
}

impl WeatherSetup {
    /// `eye`: start camera (engine meters); `hours`: the clock in game hours.
    pub fn build(db: &sf_records::RecordDb, eye: glam::DVec3, hours: f64, force: Option<&RecordId>, seed: u64) -> Self {
        let book = WeatherBook::from_db(db);
        let cells: std::collections::HashMap<(i32, i32), sf_weather::ClimateIx> = db
            .iter::<tes3::esp::Cell>()
            .filter(|(_, c)| !c.is_interior())
            .filter_map(|(_, c)| Some((c.data.grid, book.climate(&climate_id(c.region.as_deref()?))?)))
            .collect();
        let fallback = book.climate(&climate_id(FALLBACK_REGION));
        let mut state = WeatherState::new(seed);
        let force = force.filter(|id| {
            let known = book.preset(id).is_some();
            if !known {
                let ids: Vec<_> = db.iter::<sf_weather::WeatherPreset>().map(|(id, _)| id.as_str().to_owned()).collect();
                eprintln!("warning: --weather {id}: no such preset (known: {}); using the forecast", ids.join(", "));
            }
            known
        });
        if let Some(t) = force {
            // Every climate, from long before the start, held for good: a
            // debug flag, not a scripted change (no transition).
            let mut climates: Vec<_> = cells.values().copied().chain(fallback).collect();
            climates.sort_unstable();
            climates.dedup();
            hold_from_the_start(&book, &mut state, &climates, t, hours);
        }
        let start_climate = cells.get(&grid_at(eye)).copied().or(fallback);
        let start = force.cloned().or_else(|| start_climate.and_then(|c| state.current(&book, c, hours)).map(|p| book.preset_id(p).clone())).map(|id| preset_name(&id));
        let cover = mw_weather::cover::active_layers().resolve(db, &mw_world::ids::exterior().0).map(Option::<&mw_weather::sf_surface::cover::SurfaceLayer>::cloned);
        Self { book: std::sync::Arc::new(book), state, cells, fallback, start, sounds: sf_audio::SoundBank::default(), cover, towns: towns(db), drawn: None }
    }

    /// Lays the climates of `drawing` under the level in `worldspace` instead of the exterior's; `force` and `hours` as in
    /// [`WeatherSetup::build`].
    pub fn draw(&mut self, drawing: &sf_weather::ClimateDrawing, worldspace: RecordId, force: Option<&RecordId>, hours: f64) -> std::result::Result<(), String> {
        self.lay(drawing.raster(&self.book)?, worldspace, force, hours);
        Ok(())
    }

    /// Lays `raster` under `worldspace` instead of the exterior's regions; `force` and `hours` as in [`WeatherSetup::build`].
    pub fn lay(&mut self, raster: sf_weather::ClimateRaster, worldspace: RecordId, force: Option<&RecordId>, hours: f64) {
        if let Some(t) = force.filter(|t| self.book.preset(t).is_some()) {
            hold_from_the_start(&self.book, &mut self.state, raster.climates(), t, hours);
        }
        self.drawn = Some((raster, worldspace));
    }

    /// The worldspace the weather map covers: the exterior, or the level or generated world with climates of its own.
    pub fn worldspace(&self) -> RecordId {
        self.drawn.as_ref().map_or_else(|| mw_world::ids::exterior().0, |d| d.1.clone())
    }

    /// The towns of the world the weather map covers: none on a level or a generated world.
    pub fn towns(&self) -> &[(String, glam::DVec2)] {
        if self.drawn.is_some() { &[] } else { &self.towns }
    }

    /// The exterior's region raster for the world weather map (WE4c): the
    /// grid's climates over their bounding box plus [`RASTER_MARGIN`]
    /// squares of sea; squares without a region (sea) take the nearest
    /// region's climate (`ClimateRaster` dilation, owner decision WE4 1).
    /// Without any region cell: one square of the fallback climate.
    pub fn raster(&self) -> Option<sf_weather::ClimateRaster> {
        if let Some((raster, _)) = &self.drawn {
            return Some(raster.clone());
        }
        let cell = mw_world::convert::CELL_UNITS * mw_world::convert::UNIT_METERS_F64;
        let band = sf_weather::BORDER_BAND_M;
        if self.cells.is_empty() {
            let origin = glam::DVec2::new(0.0, -cell);
            return sf_weather::ClimateRaster::new(origin, cell, 1, 1, &[self.fallback], band);
        }
        let (mut lo, mut hi) = ((i32::MAX, i32::MAX), (i32::MIN, i32::MIN));
        for &(x, y) in self.cells.keys() {
            (lo, hi) = ((lo.0.min(x), lo.1.min(y)), (hi.0.max(x), hi.1.max(y)));
        }
        let (lo, hi) = ((lo.0 - RASTER_MARGIN, lo.1 - RASTER_MARGIN), (hi.0 + RASTER_MARGIN, hi.1 + RASTER_MARGIN));
        #[expect(clippy::cast_sign_loss, reason = "hi >= lo")]
        let (w, h) = ((hi.0 - lo.0 + 1) as u32, (hi.1 - lo.1 + 1) as u32);
        // Raster rows run along world +Z (south), so row 0 is the northmost grid row.
        let mut cells = vec![None; (w as usize) * (h as usize)];
        for (&(x, y), &c) in &self.cells {
            #[expect(clippy::cast_sign_loss, reason = "inside the box")]
            let i = (x - lo.0) as usize + (hi.1 - y) as usize * w as usize;
            cells[i] = Some(c);
        }
        let origin = glam::DVec2::new(f64::from(lo.0) * cell, -f64::from(hi.1 + 1) * cell);
        sf_weather::ClimateRaster::new(origin, cell, w, h, &cells, band)
    }
}

/// Sea squares around the exterior's region cells in the weather raster
/// (the map clamps to the edge squares past it).
const RASTER_MARGIN: i32 = 4;

/// The exterior grid square under an engine position (meters, +Z south).
#[allow(clippy::cast_possible_truncation)]
pub fn grid_at(p: glam::DVec3) -> (i32, i32) {
    let cell = mw_world::convert::CELL_UNITS * mw_world::convert::UNIT_METERS_F64;
    ((p.x / cell).floor() as i32, (-p.z / cell).floor() as i32)
}

// -- live control (BRP `bevyrrowind/set weather`, the C key) ------------------------

/// How long a live forced weather holds, game hours (until `auto`).
const LIVE_HOLD_HOURS: f32 = 1.0e6;

/// Forces the preset `ty` on every climate from `now` over `transition_hours` (`None`:
/// the climate's own; 0 skips), held until the next call; `None` returns to
/// the forecast: each climate glides to the weather its forecast has at
/// `now` (a force of that weather, released at the climate's next natural
/// change). Overrides are the save state, so the change replays.
///
/// The call supersedes every force on those climates that starts after `now`: after the
/// clock was set back (an hour slider, a key), an earlier live force can lie in the future,
/// and it would take the weather back when the clock reaches it.
pub fn force_live(
    book: &WeatherBook,
    state: &mut WeatherState,
    climates: &[sf_weather::ClimateIx],
    ty: Option<&RecordId>,
    now: f64,
    transition_hours: Option<f32>,
) {
    let ids: Vec<&RecordId> = climates.iter().map(|&c| book.climate_id(c)).collect();
    state.overrides.retain(|o| !matches!(o, sf_weather::Override::Force { climate, start, .. } if *start > now && ids.contains(&climate)));
    let natural = WeatherState {
        seed: state.seed,
        overrides: state.overrides.iter().filter(|o| !matches!(o, sf_weather::Override::Force { .. })).cloned().collect(),
    };
    for &c in climates {
        let climate = book.climate_id(c).clone();
        match ty {
            Some(t) => state.force(&climate, t, now, transition_hours, Some(LIVE_HOLD_HOURS)),
            None => {
                if let Some(p) = natural.current(book, c, now) {
                    state.force(&climate, &book.preset_id(p).clone(), now, transition_hours, None);
                }
            }
        }
    }
}

/// [`force_live`] of `ty` on every climate of the world's map at the clock's now: a level's weather pick (the cloud lab,
/// the AI lab's storm). `Err` names what this run lacks.
pub fn force_everywhere(world: &mut World, ty: &RecordId, transition_hours: Option<f32>) -> std::result::Result<(), &'static str> {
    let now = world.get_resource::<GameClock>().ok_or("no clock in this run")?.now.hours();
    let (Some(records), Some(climates)) = (
        world.get_resource::<WeatherRecords>().map(|r| r.0.clone()),
        world.get_resource::<WorldWeatherMap>().map(|m| m.climates().to_vec()),
    ) else {
        return Err("no weather in this run");
    };
    let mut weather = world.get_resource_mut::<WorldWeather>().ok_or("no weather in this run")?;
    force_live(&records, &mut weather.0, &climates, Some(ty), now, transition_hours);
    Ok(())
}

/// Holds a test scene's pick (owner 2026-12-14): when a climate shows another weather than `ty` at the clock's now (the
/// clock set back before the pick by a slider or a key, a schedule), `ty` is forced again there at once. Forces only on a
/// difference, so a running clock adds nothing to the save state. `Ok(false)`: it held already, or the run has no weather.
pub fn hold_everywhere(world: &mut World, ty: &RecordId) -> std::result::Result<bool, &'static str> {
    let (Some(records), Some(clock), Some(map), Some(weather)) =
        (world.get_resource::<WeatherRecords>(), world.get_resource::<GameClock>(), world.get_resource::<WorldWeatherMap>(), world.get_resource::<WorldWeather>())
    else {
        return Ok(false);
    };
    let (book, now) = (&records.0, clock.now.hours());
    if map.climates().iter().all(|&c| weather.0.current(book, c, now).is_none_or(|p| book.preset_id(p) == ty)) {
        return Ok(false);
    }
    force_everywhere(world, ty, Some(0.0)).map(|()| true)
}

/// The weather at a climate for `bevyrrowind/status` and the C key's note.
#[cfg(feature = "remote")]
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[cfg_attr(feature = "remote", derive(schemars::JsonSchema))]
pub struct LiveWeather {
    /// The weather in force or being turned into.
    pub current: String,
    /// How far the current weather has come in, per channel (1: done):
    /// clouds lead, fog follows.
    pub clouds: f32,
    pub fog: f32,
    /// A forced weather (`--weather`, a live force or a script).
    pub forced: bool,
    /// The next change: weather and game hours until it starts.
    pub next: Option<(String, f64)>,
}

#[cfg(feature = "remote")]
pub fn live_weather(book: &WeatherBook, state: &WeatherState, climate: sf_weather::ClimateIx, now: f64) -> Option<LiveWeather> {
    let name = |p: sf_weather::PresetIx| {
        let id = book.preset_id(p);
        preset_name_of(id).map_or_else(|| id.as_str().to_owned(), str::to_ascii_lowercase)
    };
    let current = state.current(book, climate, now)?;
    let blend = state.blend(book, climate, now);
    let w = blend.iter().find(|(p, _)| *p == current).map_or([1.0; sf_weather::CHANNELS], |(_, w)| *w);
    let forecast = state.forecast(book, climate, now, 3);
    let forced = forecast.iter().take_while(|e| e.start <= now).last().is_some_and(|e| e.forced);
    let next = forecast.iter().find(|e| e.start > now).map(|e| (name(e.preset), e.start - now));
    Some(LiveWeather { current: name(current), clouds: w[sf_weather::CLOUDS], fog: w[sf_weather::FOG], forced, next })
}

impl WeatherSetup {
    /// Resolves the `SOUN` records to sound files in the VFS (mods' replacements win; a `.wav`
    /// may be replaced by an `.mp3` of the same name).
    pub fn load_sounds(&mut self, db: &sf_records::RecordDb, vfs: &sf_vfs::Vfs) {
        self.sounds = mw_weather::sound_bank(db, |raw| {
            let path = sf_vfs::VfsPath::new(raw).ok()?;
            vfs.resolve_preferring(&path, &["mp3", "wav"]).map(|(p, _)| p.as_str().to_owned())
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::parse_weather;
    use sf_records::RecordId;

    /// The game's weather records over one test region (no mod files applied), and their source.
    pub(crate) fn db() -> (sf_records::RecordDb, sf_records::SourceId) {
        let mut db = sf_records::RecordDb::new();
        db.register::<tes3::esp::Region>("REGN").unwrap();
        db.register::<tes3::esp::Cell>("CELL").unwrap();
        mw_weather::register_kinds(&mut db).unwrap();
        let esm = db.add_source("Test.esm", &[]);
        db.define(esm, RecordId::new("Test Region"), tes3::esp::Region { id: "Test Region".into(), name: "Test Region".into(), ..Default::default() }).unwrap();
        let cell = tes3::esp::Cell { region: Some("Test Region".into()), data: tes3::esp::CellData { grid: (0, 0), ..Default::default() }, ..Default::default() };
        db.define(esm, RecordId::new("Test Cell"), cell).unwrap();
        let source = mw_weather::MwWeather::build(&db, None).define_into(&mut db, &[esm]).unwrap();
        (db, source)
    }

    /// The shipped travelling weather over a region that rains: no unknown names, the regimes keep the regions'
    /// chances, and the map page is written with its rain.
    #[test]
    fn the_shipped_travelling_weather_makes_a_map() {
        let (mut db, source) = db();
        let text = mw_base::GAME.text(mw_weather::MOVING_RECORDS);
        let applied = sf_records::apply_record_file(&mut db, source, &text, sf_records::RecordFormat::Ron).unwrap();
        assert!(applied.errors.is_empty(), "{:?}", applied.errors);
        let regimes: Vec<_> = db.iter::<sf_weather::Regime>().map(|(_, r)| r.clone()).collect();
        assert!(!regimes.is_empty());
        for ty in mw_weather::WeatherType::ALL {
            let of = |r: &sf_weather::Regime| r.presets.iter().find(|p| p.0 == ty.preset_id()).map_or(1.0, |p| p.1);
            let sum: f32 = regimes.iter().map(|r| r.weight * of(r)).sum();
            assert!((sum - 1.0).abs() < 1e-3, "{}: the factors times the weights add up to {sum}", ty.name());
        }
        let owner = db.add_source("owner", &[]);
        let wet = "[patch(kind: \"weather.climate\", id: \"mw_region/test region\", set: { \"weights\": [(\"mw_weather/clear\", 50.0), (\"mw_weather/rain\", 50.0)] })]";
        let applied = sf_records::apply_record_file(&mut db, owner, wet, sf_records::RecordFormat::Ron).unwrap();
        assert!(applied.errors.is_empty(), "{:?}", applied.errors);
        let mut book = sf_weather::WeatherBook::from_db(&db);
        let setup = super::WeatherSetup::build(&db, glam::DVec3::ZERO, 0.0, None, 1);
        assert!(!setup.book.is_moving(), "off in the game");
        assert!(book.set_moving(setup.raster().as_ref()));
        assert!(book.warnings.iter().all(|w| !w.contains("patch") && !w.contains("regime")), "{:?}", book.warnings);
        let html = super::map_page(&db, 3.0, 1, 0.0).unwrap();
        assert!(html.contains("Test Region") && html.contains("\"key\":\"rain\""));
    }

    #[test]
    fn weather_names_and_preset_ids_parse() {
        assert_eq!(parse_weather("Thunderstorm"), Ok(RecordId::new("mw_weather/thunderstorm")));
        assert_eq!(parse_weather(" windy "), Ok(RecordId::new("mw_weather/windy")));
        assert_eq!(parse_weather("My_Mod/Heatwave"), Ok(RecordId::new("my_mod/heatwave")));
        let err = parse_weather("gale").unwrap_err();
        assert!(err.contains("windy") && err.contains("blizzard"), "{err}");
    }

    /// A live force supersedes the forces a set-back clock left in the future: Cloudy forced at
    /// 20:00, the clock set back to 06:00 and Foggy forced there, every climate shows Foggy past
    /// 20:00 too (owner 2026-12-14: the cloud lab's pick reverted to Cloudy after a few seconds).
    #[test]
    fn a_live_force_supersedes_forces_left_in_the_future() {
        let (db, _) = db();
        let setup = super::WeatherSetup::build(&db, glam::DVec3::ZERO, 12.0, None, 7);
        let (book, mut state) = (setup.book.clone(), setup.state.clone());
        #[allow(clippy::cast_possible_truncation)]
        let climates: Vec<_> = (0..book.climate_count()).map(|i| sf_weather::ClimateIx(i as u32)).collect();
        assert!(!climates.is_empty());
        let (cloudy, foggy) = (RecordId::new("mw_weather/cloudy"), RecordId::new("mw_weather/foggy"));
        super::force_live(&book, &mut state, &climates, Some(&cloudy), 20.0, Some(0.0));
        super::force_live(&book, &mut state, &climates, Some(&foggy), 6.0, Some(0.0));
        for t in [6.0, 19.9, 20.0, 20.1, 40.0, 500.0] {
            for &c in &climates {
                assert_eq!(book.preset_id(state.current(&book, c, t).unwrap()), &foggy, "climate {c:?} at {t} h");
            }
        }
    }
}
