//! Weather that travels over a level with climates of its own (`Level::climates`, `levels/<name>.climates.ron`; scene
//! `level-weather-lab`; superfargoth `weather/patches.md`). The weather is the game's: its records, its map, its switch
//! `weather.moving`. The level only lays the climates down and registers what the kit asks for:
//! - `weather-lab.next` (a choice, a button per kind of patch in the records): the clock goes on to when the next one begins to
//!   lie over the camera. One more kind in `weather/moving.ron` is one more button;
//! - `weather-lab.park` (the same choice): one of that kind comes to stand over the camera for a few hours, as a quest would ask;
//! - `weather-lab.speed` (a slider): how fast the clock runs;
//! - `weather-lab.now` (a readout): the main weather, and what lies over the camera.

use std::fmt::Write as _;

use bevy::math::DVec2;
use bevy::prelude::*;
use mw_environment_bevy::weather::WeatherSetup;
use sf_records::RecordId;
use sf_scenekit_bevy::KitAppExt;
use sf_scenekit_bevy::sf_scenekit::KitValue;
use sf_sky_bevy::GameClock;
use sf_sky_bevy::sf_ids::clock::MS_PER_HOUR;
use sf_weather_bevy::sf_weather::chart::plain_name;
use sf_weather_bevy::sf_weather::{ClimateDrawing, ClimateIx, ParkedPatch, WeatherBook};
use sf_weather_bevy::{WeatherRecords, WorldWeather, WorldWeatherMap};
use sf_world::WorldspaceId;

use super::ai_lab::{day_ms, skip};

const NEXT: &str = "weather-lab.next";
const PARK: &str = "weather-lab.park";
const KINDS: &str = "weather-lab.kinds";
const SPEED: &str = "weather-lab.speed";
const NOW: &str = "weather-lab.now";

/// How far ahead a patch is looked for, game hours.
const AHEAD_HOURS: f64 = 60.0 * 24.0; // tunables: const (a developer's button)

/// What the button parks: radius, how long it stays, and how long it takes to come and to go, game hours.
const PARK_RADIUS_M: f32 = 1200.0; // tunables: const (a developer's button)
const PARK_HOURS: f64 = 4.0; // tunables: const (a developer's button)
const PARK_GROW_HOURS: f32 = 0.5; // tunables: const (a developer's button)

/// Lays the drawing `levels/<name>.climates.ron` under the level `ws`; `force` and `hours` as [`WeatherSetup::build`] had them.
pub fn lay(weather: &mut WeatherSetup, name: &str, ws: &WorldspaceId, force: Option<&RecordId>, hours: f64) -> Result<(), String> {
    let file = format!("levels/{name}.climates.ron");
    let drawing = ClimateDrawing::parse(&mw_base::GAME.text(&file)).map_err(|e| format!("{file}: {e}"))?;
    weather.draw(&drawing, ws.0.clone(), force, hours).map_err(|e| format!("{file}: {e}"))
}

pub(super) fn add(app: &mut App) {
    app.kit_options(KINDS, |world| kinds(world).into_iter().map(|(_, name)| name).collect())
        .kit_action(NEXT, |world, value| match value {
            Some(KitValue::Index(i)) => go_to_next(world, i),
            _ => "pick a weather".to_owned(),
        })
        .kit_action(PARK, |world, value| match value {
            Some(KitValue::Index(i)) => park(world, i),
            _ => "pick a weather".to_owned(),
        })
        .kit_action(SPEED, |world, value| {
            let (Some(KitValue::Float(x)), Some(mut clock)) = (value, world.get_resource_mut::<GameClock>()) else { return "no clock in this run".to_owned() };
            #[allow(clippy::cast_possible_truncation)]
            {
                clock.time_scale = x.max(0.0) as f32;
            }
            clock.paused = false;
            format!("The day runs {x:.0} times as fast as real time")
        })
        .kit_value(SPEED, |world| Some(KitValue::Float(f64::from(world.get_resource::<GameClock>()?.time_scale))))
        .kit_value(NOW, |world| Some(KitValue::Text(now_text(world).unwrap_or_else(|| "weather stands still: switch it on".to_owned()))));
}

/// The kinds of patch while weather travels: their rows and names.
fn kinds(world: &World) -> Vec<(ClimateIx, String)> {
    let Some(records) = world.get_resource::<WeatherRecords>() else { return Vec::new() };
    records.0.patch_rows().map(|r| (r, name_of(&records.0, r))).collect()
}

/// The weather a patch row brings, for people.
fn name_of(book: &WeatherBook, row: ClimateIx) -> String {
    plain_name(book.patch_preset(row).map_or_else(|| book.climate_id(row), |p| book.preset_id(p)))
}

fn here(world: &World) -> Option<(DVec2, f64)> {
    Some((world.get_resource::<WorldWeatherMap>()?.camera?, world.get_resource::<GameClock>()?.now.hours()))
}

fn go_to_next(world: &mut World, i: usize) -> String {
    let Some((row, name)) = kinds(world).into_iter().nth(i) else { return "nothing travels: switch it on first".to_owned() };
    let (Some((at, now)), Some(day)) = (here(world), day_ms(world)) else { return "no clock or no camera yet".to_owned() };
    let next = world.resource::<WorldWeather>().0.next_over(&world.resource::<WeatherRecords>().0, row, at, now, AHEAD_HOURS);
    let Some(t) = next else { return format!("{name}: none comes over this place within {:.0} days", AHEAD_HOURS / 24.0) };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
    let ms = ((t - now) * MS_PER_HOUR as f64).ceil() as u64;
    skip(world, ms, day).map_or_else(|| "no clock in this run".to_owned(), |said| format!("{name} is coming: {said}"))
}

fn park(world: &mut World, i: usize) -> String {
    let Some((row, name)) = kinds(world).into_iter().nth(i) else { return "nothing travels: switch it on first".to_owned() };
    let Some((at, now)) = here(world) else { return "no clock or no camera yet".to_owned() };
    let kind = world.resource::<WeatherRecords>().0.climate_id(row).clone();
    let patch = ParkedPatch { kind, at: at.to_array(), radius_m: PARK_RADIUS_M, start: now, until: now + PARK_HOURS, grow_hours: PARK_GROW_HOURS };
    world.resource_mut::<WorldWeather>().0.park(patch);
    format!("{name} comes over this place and stays {PARK_HOURS:.0} hours")
}

fn now_text(world: &World) -> Option<String> {
    let (at, now) = here(world)?;
    let (book, state) = (&world.get_resource::<WeatherRecords>()?.0, &world.get_resource::<WorldWeather>()?.0);
    let (regime, _) = state.regime(book, now)?;
    let mut text = format!("{}; over you:", plain_name(&regime));
    let site = world.get_resource::<WorldWeatherMap>()?.site_at(at);
    let over = state.site_under_patches(book, &site, at, now);
    for (row, w) in &over[site.len()..] {
        let _ = write!(text, " {} {:.0} %", name_of(book, *row), w * 100.0);
    }
    if over.len() == site.len() {
        text.push_str(" nothing that travels");
    }
    Some(text)
}

#[cfg(test)]
#[path = "weather_lab_tests.rs"]
mod tests;
