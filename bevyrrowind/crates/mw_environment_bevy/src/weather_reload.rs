//! Weather records hot reload (dev builds, CL-7): saving a weather mod file (`weather/clouds.ron`,
//! `extra-presets.ron`, ...) rebuilds the [`WeatherBook`] from the live records, so a weather's
//! clouds and the cloud genera change while the game runs. The book is swapped only when its
//! presets and climates are the same ones in the same order (the state and the map index them);
//! a reload with record errors keeps the last book.

use std::sync::Arc;

use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::prelude::*;
use bevy_log::warn;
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sf_atmos_bevy::sf_atmos::GenusTable;
    use sf_records::{apply_record_file, RecordFormat};
    use sf_weather::WeatherBook;
    use sf_weather_bevy::WeatherRecords;

    /// The shipped genera shape the table, and a changed genus record reaches it through a reload.
    #[test]
    fn genus_records_reach_the_table_and_a_reload_swaps_the_book() {
        let (mut db, source) = crate::weather::tests::db();
        for name in [mw_weather::EXTRA_PRESET_RECORDS, mw_weather::CLOUD_RECORDS] {
            let applied = apply_record_file(&mut db, source, &mw_base::GAME.text(name), RecordFormat::Ron).unwrap();
            assert!(applied.errors.is_empty(), "{name}: {:?}", applied.errors);
        }
        let book = WeatherBook::from_db(&db);
        assert!(book.warnings.iter().all(|w| !w.contains("genus")), "{:?}", book.warnings);
        assert_ne!(*book.genus_table(), GenusTable::default(), "the shipped genera shape the table");
        let source = db.add_source("owner", &[]);
        let file = "[patch(kind: \"weather.cloud_genus\", id: \"mw_weather/cumulus\", set: { \"erosion\": 2.0 })]";
        let applied = apply_record_file(&mut db, source, file, RecordFormat::Ron).unwrap();
        assert!(applied.errors.is_empty(), "{:?}", applied.errors);
        let changed = WeatherBook::from_db(&db);
        assert_ne!(changed.genus_table(), book.genus_table());
        assert!((changed.genus_table().at(0.75).erosion - 2.0).abs() < 1e-6);
        let mut live = WeatherRecords(Arc::new(book));
        assert!(super::swap(&mut live, changed));
        assert!((live.0.genus_table().at(0.75).erosion - 2.0).abs() < 1e-6);
    }
}
