//! The storm light panel (`levels/storm-light.kit.ron`, `scene storm-light`; weather/clouds.md "Storm light", BG-288): its
//! sliders are the Thunderstorm record's own values in the live weather book, as the cloud lab's are: no override, nothing
//! saved, gone with the run.

use std::sync::Arc;

use bevy::prelude::*;
use mw_weather::WeatherType;
use sf_scenekit_bevy::KitAppExt;
use sf_scenekit_bevy::sf_scenekit::{Kit, KitValue, Row as KitRow};
use sf_weather_bevy::WeatherRecords;
use sf_weather_bevy::sf_weather::WeatherPreset;

/// The kit's name.
#[cfg(test)]
pub const KIT: &str = "storm-light";

/// One slider: its action, the record's key (what to write into the weather file to keep a value) and the value itself.
struct Row {
    action: &'static str,
    key: &'static str,
    value: fn(&mut WeatherPreset) -> &mut f32,
}

const ROWS: [Row; 7] = [
    Row { action: "storm-clouds", key: "sky.deck_sun", value: |p| &mut p.sky.deck_sun },
    Row { action: "storm-shadow", key: "sky.deck_shadow", value: |p| &mut p.sky.deck_shadow },
    Row { action: "storm-gaps", key: "clouds.coverage", value: |p| &mut p.clouds.coverage },
    Row { action: "storm-eye", key: "sky.eye_dark", value: |p| &mut p.sky.eye_dark },
    Row { action: "storm-speed", key: "clouds.speed", value: |p| &mut p.clouds.speed },
    Row { action: "storm-base", key: "clouds.base", value: |p| &mut p.clouds.base },
    Row { action: "storm-thickness", key: "clouds.thickness", value: |p| &mut p.clouds.thickness },
];

/// Registers the sliders for any kit that has one of them.
pub(crate) fn rows(app: &mut App, kit: &Kit) {
    if kit.rows().any(|r| matches!(r, KitRow::Slider { action: Some(a), .. } if offers(a))) {
        add(app);
    }
}

/// `action` is one of the sliders here.
pub(crate) fn offers(action: &str) -> bool {
    ROWS.iter().any(|row| row.action == action)
}

/// Registers the panel's sliders.
pub fn add(app: &mut App) {
    for row in ROWS {
        app.kit_value(row.action, move |world| {
            let book = &world.get_resource::<WeatherRecords>()?.0;
            let mut record = book.preset_record(book.preset(&WeatherType::Thunderstorm.preset_id())?).clone();
            Some(KitValue::Float(f64::from(*(row.value)(&mut record))))
        })
        .kit_action(row.action, move |world, value| {
            let Some(KitValue::Float(v)) = value else { return String::new() };
            let Some(mut records) = world.get_resource_mut::<WeatherRecords>() else { return "no weather in this run".to_owned() };
            let book = Arc::make_mut(&mut records.0);
            let Some(p) = book.preset(&WeatherType::Thunderstorm.preset_id()) else { return "no thunderstorm in this game".to_owned() };
            let mut record = book.preset_record(p).clone();
            #[expect(clippy::cast_possible_truncation, reason = "a slider's value")]
            let v = v as f32;
            *(row.value)(&mut record) = v;
            book.set_sky(p, record.sky);
            book.set_clouds(p, record.clouds);
            format!("Thunderstorm {} = {v:.3}", row.key)
        });
    }
}
