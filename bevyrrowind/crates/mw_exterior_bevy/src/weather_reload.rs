//! Weather records hot reload (dev builds, CL-7): saving a weather mod file (`weather/clouds.ron`,
//! `extra-presets.ron`, ...) rebuilds the [`WeatherBook`] from the live records, so a weather's
//! clouds and the cloud genera change while the game runs. The book is swapped only when its
//! presets and climates are the same ones in the same order (the state and the map index them);
//! a reload with record errors keeps the last book.

use std::sync::Arc;

use bevy::prelude::*;
use mw_boot_bevy::hot_reload::{LiveRecords, RecordsChanged};
use sf_weather_bevy::sf_weather::WeatherBook;
use sf_weather_bevy::WeatherRecords;

pub struct WeatherReload;

impl Plugin for WeatherReload {
    fn build(&self, app: &mut App) {
        app.add_message::<RecordsChanged>().add_systems(PreUpdate, reload.run_if(on_message::<RecordsChanged>));
    }
}

#[allow(clippy::needless_pass_by_value)]
fn reload(mut changed: MessageReader<RecordsChanged>, live: Option<Res<LiveRecords>>, records: Option<ResMut<WeatherRecords>>) {
    let Some(last) = changed.read().last() else { return };
    let (Some(live), Some(mut records)) = (live.filter(|_| last.errors.is_empty()), records) else { return };
    swap(&mut records, WeatherBook::from_db(&live.0));
}

/// Swaps in `book` when it has the records the old one had; returns whether it did.
pub fn swap(records: &mut WeatherRecords, book: WeatherBook) -> bool {
    if !records.0.same_records_as(&book) {
        warn!("weather: a preset or climate was added, removed or renamed: restart to apply (clouds.ron edits apply live)");
        return false;
    }
    for w in &book.warnings {
        warn!("weather: {w}");
    }
    records.0 = Arc::new(book);
    true
}
