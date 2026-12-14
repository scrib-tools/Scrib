//! The street (`view level:street-life`, scene `level-street-life`; `docs/specs/test-levels.md` "Street life", owner check
//! IN-LIFE): six NPCs who stand about, run by their own AI, and the everyday gestures they make (`mw_walkers_bevy::mannerism`).
//! The level is the game's own placement, AI and weather; the lab only makes its worldspace count as outdoors (shelter, the
//! weather's gestures, the drawn rain) and registers the kit's actions (`levels/street-life.kit.ron`):
//! - `weather` (Alt+5): forces the next of [`WEATHERS`] on every climate at once, no transition;
//! - `hour` (Alt+6): skips the clock forward to the next of [`HOURS`], as the AI lab does;
//! - the gestures' switch (Alt+7) is the tunable `mw.rules.ai.mannerisms` itself.

use bevy::prelude::*;
use mw_environment_bevy::weather::force_everywhere;
use mw_walkers_bevy::ambient::AmbientShelters;
use mw_weather::WeatherType;
use sf_scenekit_bevy::KitAppExt;
use sf_scenekit_bevy::sf_scenekit::KitValue;
use sf_world::WorldspaceId;

use super::ai_lab::skip_to_hour;

/// The level's name.
pub const LEVEL: &str = "street-life";

/// The weathers of the kit's `weather` row, in its options' order.
pub const WEATHERS: [(&str, WeatherType); 3] = [("Dry", WeatherType::Clear), ("Rain", WeatherType::Rain), ("Snow", WeatherType::Snow)];

/// The hours of the kit's `hour` row, in its options' order.
// tunables: const (the kit's options state these hours)
pub const HOURS: [(&str, u64); 3] = [("Morning 07:00", 7), ("Noon 12:00", 12), ("Late 23:00", 23)];

/// What the keys last set: indices into [`WEATHERS`] and [`HOURS`] (the scene starts dry, at noon).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreetLife {
    pub weather: usize,
    pub hour: usize,
}

impl Default for StreetLife {
    fn default() -> Self {
        Self { weather: 0, hour: 1 }
    }
}

/// Adds the street's outdoors and kit actions; after `ai_ambient::add`.
pub fn add(app: &mut App, worldspace: &WorldspaceId) {
    if let Some(mut shelters) = app.world_mut().get_resource_mut::<AmbientShelters>() {
        shelters.also_outdoors.insert(worldspace.clone());
    }
    app.insert_resource(crate::exterior::RainyLevel(worldspace.clone())).init_resource::<StreetLife>();
    app.kit_action("weather", |world, value| set_weather(world, value.as_ref()));
    app.kit_value("weather", |world| world.get_resource::<StreetLife>().map(|s| KitValue::Index(s.weather)));
    app.kit_action("hour", |world, value| set_hour(world, value.as_ref()));
    app.kit_value("hour", |world| world.get_resource::<StreetLife>().map(|s| KitValue::Index(s.hour)));
}

fn index(value: Option<&KitValue>, len: usize) -> Option<usize> {
    match value {
        Some(KitValue::Index(i)) if *i < len => Some(*i),
        _ => None,
    }
}

fn set_weather(world: &mut World, value: Option<&KitValue>) -> String {
    let Some(i) = index(value, WEATHERS.len()) else { return "no such weather".to_owned() };
    let (name, ty) = WEATHERS[i];
    match force_everywhere(world, &ty.preset_id(), Some(0.0)) {
        Ok(()) => {
            world.resource_mut::<StreetLife>().weather = i;
            format!("Weather: {name}")
        }
        Err(why) => why.to_owned(),
    }
}

fn set_hour(world: &mut World, value: Option<&KitValue>) -> String {
    let Some(i) = index(value, HOURS.len()) else { return "no such hour".to_owned() };
    let (name, hour) = HOURS[i];
    let skipped = skip_to_hour(world, hour);
    world.resource_mut::<StreetLife>().hour = i;
    format!("Hour: {name} ({skipped})")
}

#[cfg(test)]
#[path = "street_life_tests.rs"]
mod tests;
