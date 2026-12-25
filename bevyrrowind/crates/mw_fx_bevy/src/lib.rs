//! Particle effects in the game (superfargoth `docs/specs/particles.md`): [`FxPlugin`] with its library filled from the loaded
//! records (`sf.fx.effect`, by custom one file each in `records/fx/`), again after a records reload, so saving a file shows on what
//! runs. Off until `fx.enabled` is on. The eye is the game's camera (`sf_view_bevy::GameView`), the wind the game's field.
//! Heat haze the same way: [`GameHeatPlugin`], and over the fires of the world: [`FireLight`].

use std::sync::Arc;

use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::prelude::*;
use bevy_log::error;
use mw_boot_bevy::hot_reload::{LiveRecords, RecordsChanged};
use sf_fx_bevy::{FxLibrary, FxPlugin};
use sf_records::RecordDb;

mod heat;
#[cfg(test)]
mod tests;

pub use heat::{FireLight, GameHeatPlugin};

/// Plays the effects of these records (`None`: the builtin mod's). After the renderer's plugins.
pub struct GameFxPlugin(pub Option<Arc<RecordDb>>);

impl Plugin for GameFxPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FxPlugin).add_message::<RecordsChanged>().add_systems(PreUpdate, reload.run_if(on_message::<RecordsChanged>));
        let mut library = app.world_mut().resource_mut::<FxLibrary>();
        match &self.0 {
            Some(db) => refill(&mut library, db),
            None => refill(&mut library, &mw_mods::base_record_db()),
        }
    }
}

/// A refused effect keeps its last good one. Unchanged effects do not mark the library as changed.
fn refill(library: &mut Mut<FxLibrary>, db: &RecordDb) {
    let mut next = library.0.clone();
    for why in next.refill(db) {
        error!("particle effects: {why}");
    }
    library.set_if_neq(FxLibrary(next));
}

/// After a records reload; one with errors (a file that does not parse) keeps everything as it was.
#[allow(clippy::needless_pass_by_value)]
fn reload(mut changed: MessageReader<RecordsChanged>, live: Option<Res<LiveRecords>>, mut library: ResMut<FxLibrary>) {
    let Some(last) = changed.read().last() else { return };
    if let Some(live) = live.filter(|_| last.errors.is_empty()) {
        refill(&mut library.reborrow(), &live.0);
    }
}
