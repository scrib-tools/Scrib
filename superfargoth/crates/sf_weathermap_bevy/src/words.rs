//! The lines under the picture.

use std::fmt::Write as _;

use sf_records::RecordId;
use sf_weather::{ClimateIx, WeatherBook, WeatherState};
use sf_weather_bevy::WorldWeatherMap;

/// Three lines: when the picture is and the main weather then; what drifts over the player at that moment; when the next of
/// each kind comes over them, counted from now, up to `next_h` ahead. `now` and `then` are game hours, `hour` the time of day
/// at `then`.
pub fn words(
    book: &WeatherBook,
    state: &WeatherState,
    map: &WorldWeatherMap,
    (now, then): (f64, f64),
    hour: f32,
    next_h: f32,
    name: fn(&RecordId) -> String,
) -> String {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let minutes = (hour * 60.0) as u32;
    let mut out = format!("{:02}:{:02}", minutes / 60, minutes % 60);
    if then > now {
        let _ = write!(out, " (in {:.0} h)", then - now);
    }
    let Some((main, _)) = state.regime(book, then) else {
        out.push_str("  each region has its own weather, nothing travels");
        return out;
    };
    let _ = write!(out, "  main weather: {}", name(&main));
    let Some(at) = map.camera else { return out };
    let brings = |row: ClimateIx| name(book.patch_preset(row).map_or_else(|| book.climate_id(row), |p| book.preset_id(p)));

    let site = map.site_at(at);
    let over = state.site_under_patches(book, &site, at, then);
    let over: Vec<String> = over[site.len()..].iter().map(|(row, w)| format!("{} {:.0} %", brings(*row), w * 100.0)).collect();
    let _ = write!(out, "\nover you: {}", if over.is_empty() { "nothing that travels".to_owned() } else { over.join(", ") });

    let mut coming: Vec<(f64, String)> =
        book.patch_rows().filter_map(|row| Some((state.next_over(book, row, at, now, f64::from(next_h))? - now, brings(row)))).collect();
    coming.sort_by(|a, b| a.0.total_cmp(&b.0));
    let coming: Vec<String> = coming.into_iter().map(|(h, what)| format!("{what} in {h:.1} h")).collect();
    if coming.is_empty() {
        let _ = write!(out, "\nnext: nothing within {next_h:.0} h");
    } else {
        let _ = write!(out, "\nnext: {}", coming.join(", "));
    }
    out
}
