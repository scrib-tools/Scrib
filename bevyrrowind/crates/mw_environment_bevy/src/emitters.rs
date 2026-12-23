//! The content's emitter classes (`sf.render.emitter_class` records, emitters.md E1) for `mw_assets::emitters`: from
//! the loaded records (the builtin mod's when the app has none), again after a records reload (dev builds), so saving
//! the class file moves every glowing surface of the class.

use std::sync::Arc;

use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::prelude::*;
use bevy_log::warn;
use mw_assets::emitters::EmitterClasses;
use mw_boot_bevy::hot_reload::{LiveRecords, RecordsChanged};
use sf_emitters::Classes;
use sf_records::RecordDb;

/// Sets [`EmitterClasses`] from these records (`None`: the builtin mod's) and keeps it after a records reload.
/// After `mw_assets::MwAssetsPlugin`.
pub struct EmitterRecords(pub Option<Arc<RecordDb>>);

impl Plugin for EmitterRecords {
    fn build(&self, app: &mut App) {
        let start = match self.0.as_deref() {
            Some(db) => classes(db),
            None => classes(crate::shadow_tunables::base_records()),
        };
        app.insert_resource(EmitterClasses(start))
            .add_message::<RecordsChanged>()
            .add_systems(PreUpdate, reload.run_if(on_message::<RecordsChanged>));
    }
}

/// Registers the live tunables of `db`'s classes in `tunables`, as a start with `db` does, without an app.
pub fn register_classes(tunables: &mut sf_tunables_bevy::Tunables, db: &RecordDb) {
    mw_assets::emitters::register_classes(tunables, &Classes::from_db(db).0);
}

fn classes(db: &RecordDb) -> Classes {
    let (classes, refused) = Classes::from_db(db);
    for r in refused {
        warn!("emitters: {r}");
    }
    classes
}

/// The classes after a records reload; a reload with errors keeps the last ones.
#[allow(clippy::needless_pass_by_value)]
fn reload(mut changed: MessageReader<RecordsChanged>, live: Option<Res<LiveRecords>>, mut current: ResMut<EmitterClasses>) {
    let Some(last) = changed.read().last() else { return };
    if let Some(live) = live.filter(|_| last.errors.is_empty()) {
        current.set_if_neq(EmitterClasses(classes(&live.0)));
    }
}
