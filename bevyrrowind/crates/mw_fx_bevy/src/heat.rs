//! Heat haze in the game (superfargoth `docs/specs/heat-haze.md`): [`HeatPlugin`] with its library filled from the loaded records
//! (`sf.heat.source`), again after a records reload, so saving `records/heat.ron` shows on what is hot. Off until `heat.enabled` is on.

use std::sync::Arc;

use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::prelude::*;
use mw_boot_bevy::hot_reload::{LiveRecords, RecordsChanged};
use sf_heat_bevy::sf_heat::Library;
use sf_heat_bevy::{HeatLibrary, HeatPlugin};
use sf_records::RecordDb;

#[cfg(test)]
#[path = "heat_tests.rs"]
mod tests;

/// Draws the hot air of these records (`None`: the builtin mod's). After the renderer's plugins.
pub struct GameHeatPlugin(pub Option<Arc<RecordDb>>);

impl Plugin for GameHeatPlugin {
    fn build(&self, app: &mut App) {
        let library = match &self.0 {
            Some(db) => Library::of(db),
            None => Library::of(&mw_mods::base_record_db()),
        };
        app.insert_resource(HeatLibrary(library)).add_plugins(HeatPlugin).add_message::<RecordsChanged>().add_systems(PreUpdate, reload.run_if(on_message::<RecordsChanged>));
    }
}

/// After a records reload; one with errors (a file that does not parse) keeps everything as it was.
#[allow(clippy::needless_pass_by_value)]
fn reload(mut changed: MessageReader<RecordsChanged>, live: Option<Res<LiveRecords>>, mut library: ResMut<HeatLibrary>) {
    let Some(last) = changed.read().last() else { return };
    if let Some(live) = live.filter(|_| last.errors.is_empty()) {
        library.set_if_neq(HeatLibrary(Library::of(&live.0)));
    }
}
