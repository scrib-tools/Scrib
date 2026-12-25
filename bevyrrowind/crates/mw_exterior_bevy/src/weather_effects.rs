//! What answers in a talk ask of the weather (`DialogueEffect::Weather` in a rule file) goes to the engine's weather.

use bevy::prelude::*;
use mw_rpg_bevy::dialogue::checks::WorldEffect;
use sf_rpg::rules::DialogueEffect;
use sf_weather_bevy::WeatherRequest;

/// The weather a talk's answer asks for, over the player.
pub(crate) fn ask_weather(mut effects: MessageReader<WorldEffect>, mut ask: MessageWriter<WeatherRequest>) {
    for WorldEffect(effect) in effects.read() {
        match effect {
            DialogueEffect::Weather { kind, radius_m, minutes, grow_minutes } => {
                #[expect(clippy::cast_precision_loss, reason = "meters and minutes")]
                let (radius_m, grow_hours) = (*radius_m as f32, *grow_minutes as f32 / 60.0);
                ask.write(WeatherRequest::Park { kind: kind.clone(), at: None, radius_m, hours: f64::from(*minutes) / 60.0, grow_hours });
            }
            DialogueEffect::WeatherEnds(kind) => {
                ask.write(WeatherRequest::LetGo { kind: kind.clone() });
            }
            _ => {}
        }
    }
}
