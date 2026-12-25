//! A kit's season row (`Choice`, action `season`): puts a season in place of the calendar's ([`SeasonPin`]) for what follows it, as falling
//! leaves do. The first option is the calendar's own, each other one a season's name in any case; one more is a word in the kit's file.

use bevy::prelude::*;
use sf_scenekit_bevy::KitAppExt;
use sf_scenekit_bevy::sf_scenekit::{Kit, KitValue, Row};
use sf_weather_bevy::SeasonPin;

const ACTION: &str = "season";

pub(super) fn rows(app: &mut App, kit: &Kit) {
    let Some(options) = kit.rows().find_map(|row| match row {
        Row::Choice { action: Some(action), options, .. } if action == ACTION => Some(options.clone()),
        _ => None,
    }) else {
        return;
    };
    let names: Vec<_> = options.iter().map(|o| o.to_lowercase()).collect();
    app.init_resource::<SeasonPin>().kit_value(ACTION, move |world| {
        let pin = world.get_resource::<SeasonPin>()?.0.as_ref();
        Some(KitValue::Index(pin.map_or(0, |pin| names.iter().position(|n| n == pin).unwrap_or(0))))
    });
    app.kit_action(ACTION, move |world, value| {
        let Some((i, label)) = value.and_then(|v| if let KitValue::Index(i) = v { Some((i, options.get(i)?)) } else { None }) else {
            return "no such season".to_owned();
        };
        world.insert_resource(SeasonPin((i > 0).then(|| label.to_lowercase())));
        format!("Season: {label}")
    });
}
