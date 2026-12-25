//! A generated world's own climates under the weather (`view world:<folder>`): the folder's climate classes and heights
//! instead of the game's regions (`sf_weather::ClassClimates`; superfargoth `weather/patches.md` "Every world").

use std::path::Path;

use sf_records::RecordId;
use sf_weather::{ClassClimates, ClassGrid};
use sf_worldgen::climate_map::ClimateMap;
use sf_worldgen::guide::Guide;

use crate::weather::WeatherSetup;

/// Lays the climates of the world in `dir` under `weather`, `listed` ([`mw_weather::WORLD_CLASSES`]) naming each class's
/// climate. `Ok(None)`: the folder has no climates of its own. Else what was laid, for the console.
pub fn lay(weather: &mut WeatherSetup, dir: &Path, guide: &Guide, listed: &str, force: Option<&RecordId>, hours: f64) -> Result<Option<String>, String> {
    if !dir.join("climate").is_dir() {
        return Ok(None);
    }
    let classes = ClassClimates::parse(listed).map_err(|e| format!("{}: {e}", mw_weather::WORLD_CLASSES))?;
    let map = ClimateMap::read(dir).map_err(|e| e.to_string())?;
    if (map.w, map.h) != (guide.w, guide.h) {
        return Err(format!("climates of {} by {} samples on ground of {} by {}", map.w, map.h, guide.w, guide.h));
    }
    #[allow(clippy::cast_possible_truncation)]
    let sea_m = guide.sea_level_m as f32;
    // The guide's y runs north, the world's Z south.
    let origin = glam::DVec2::new(guide.origin_m[0], -guide.origin_m[1]);
    let grid = ClassGrid { origin, spacing_m: guide.spacing_m, width: map.w, classes: &map.classes, names: &map.class_names, heights: &guide.heights, sea_m };
    let (raster, unnamed) = classes.raster(&weather.book, &grid).map_err(|e| format!("{}: {e}", mw_weather::WORLD_CLASSES))?;
    let ids: Vec<_> = raster.climates().iter().map(|c| weather.book.climate_id(*c).as_str().to_owned()).collect();
    let (w, h) = raster.squares();
    let mut said = format!("{} on {w} by {h} squares of {:.0} m", ids.join(", "), raster.cell_m());
    if !unnamed.is_empty() {
        said = format!("{said}; not in {}, so {}: {}", mw_weather::WORLD_CLASSES, classes.other, unnamed.join(", "));
    }
    weather.lay(raster, mw_world::ids::exterior().0, force, hours);
    Ok(Some(said))
}

#[cfg(test)]
#[path = "world_climates_tests.rs"]
mod tests;
