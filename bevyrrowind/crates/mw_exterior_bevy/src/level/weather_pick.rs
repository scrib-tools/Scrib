//! A level it rains in, and its panel's weather row: the kit action and value `weather` (`Choice`), which forces the picked one on
//! every climate at once, no transition. The level counts as outdoors for the falling rain ([`RainyLevel`]).
//!
//! A level gets it by a row with that action in its kit file: each option is a weather, by its name (`mw_weather/<name>`, any case) or
//! by the id of its preset (with a `/`). Nothing to write here for another level or another weather. The street has labels of its own
//! and hands its list in (`street_life.rs`).

use bevy::prelude::*;
use mw_environment_bevy::weather::force_everywhere;
use sf_records::RecordId;
use sf_scenekit_bevy::KitAppExt;
use sf_scenekit_bevy::sf_scenekit::{Kit, KitValue, Row};
use sf_weather_bevy::WeatherRecords;
use sf_world::WorldspaceId;

use crate::exterior::RainyLevel;

/// The kit's action.
const ACTION: &str = "weather";

/// The row's options, (label, preset), and the one picked last: the first until somebody picks.
#[derive(Resource, Clone, Debug)]
pub struct WeatherPick {
    pub options: Vec<(String, RecordId)>,
    pub now: usize,
}

/// What `kit`'s weather row offers; none without such a row.
pub fn of_kit(kit: &Kit) -> Option<Vec<(String, RecordId)>> {
    kit.rows().find_map(|row| match row {
        Row::Choice { action: Some(action), options, .. } if action == ACTION => Some(options.iter().map(|o| (o.clone(), preset(o))).collect()),
        _ => None,
    })
}

fn preset(name: &str) -> RecordId {
    if name.contains('/') { RecordId::new(name) } else { RecordId::new(&format!("mw_weather/{}", name.to_lowercase())) }
}

/// Lets it rain in `worldspace` and binds the row to `options`.
pub fn add(app: &mut App, worldspace: &WorldspaceId, options: Vec<(String, RecordId)>) {
    app.insert_resource(RainyLevel(worldspace.clone())).insert_resource(WeatherPick { options, now: 0 });
    app.kit_action(ACTION, |world, value| pick(world, value.as_ref()));
    app.kit_value(ACTION, |world| world.get_resource::<WeatherPick>().map(|p| KitValue::Index(p.now)));
}

fn pick(world: &mut World, value: Option<&KitValue>) -> String {
    let picked = match value {
        Some(KitValue::Index(i)) => world.get_resource::<WeatherPick>().and_then(|p| p.options.get(*i).cloned().map(|o| (*i, o))),
        _ => None,
    };
    let Some((i, (label, preset))) = picked else { return "no such weather".to_owned() };
    if world.get_resource::<WeatherRecords>().is_some_and(|r| r.0.preset(&preset).is_none()) {
        return format!("there is no weather {}", preset.as_str());
    }
    match force_everywhere(world, &preset, Some(0.0)) {
        Ok(()) => {
            world.resource_mut::<WeatherPick>().now = i;
            format!("Weather: {label}")
        }
        Err(why) => why.to_owned(),
    }
}

#[cfg(test)]
#[path = "weather_pick_tests.rs"]
mod tests;
