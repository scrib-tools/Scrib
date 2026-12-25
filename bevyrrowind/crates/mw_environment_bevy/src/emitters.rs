//! The content's emitter classes (`sf.render.emitter_class` records, emitters.md E1) for `mw_assets::emitters`: from
//! the loaded records (the builtin mod's when the app has none), again after a records reload (dev builds), so saving
//! the class file moves every glowing surface of the class. The same for the effects that stand in for the models' own flames and smoke
//! (`sf.fx.stand_in`, [`Modern`]).

use std::sync::Arc;

use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::prelude::*;
use bevy_log::warn;
use mw_assets::emitters::EmitterClasses;
use mw_assets::gpu_particles::Modern;
use mw_boot_bevy::hot_reload::{LiveRecords, RecordsChanged};
use sf_emitters::Classes;
use sf_fx::StandIns;
use sf_records::RecordDb;

/// Sets [`EmitterClasses`] from these records (`None`: the builtin mod's) and keeps it after a records reload.
/// After `mw_assets::MwAssetsPlugin`.
pub struct EmitterRecords(pub Option<Arc<RecordDb>>);

impl Plugin for EmitterRecords {
    fn build(&self, app: &mut App) {
        let db = self.0.as_deref().unwrap_or_else(|| crate::shadow_tunables::base_records());
        app.insert_resource(EmitterClasses(classes(db)))
            .insert_resource(modern(&Modern::default(), db))
            .add_message::<RecordsChanged>()
            .add_systems(PreUpdate, reload.run_if(on_message::<RecordsChanged>));
    }
}

/// Registers the live tunables of `db`'s classes in `tunables`, as a start with `db` does, without an app.
pub fn register_classes(tunables: &mut sf_tunables_bevy::Tunables, db: &RecordDb) {
    mw_assets::emitters::register_classes(tunables, &Classes::from_db(db).0);
}

/// The stand-ins of `db`; an effect that is refused stays as it was `before`. Who fills the effects' own library says why.
fn modern(before: &Modern, db: &RecordDb) -> Modern {
    let mut effects = before.effects.clone();
    let _said_by_the_library = effects.refill(db);
    Modern { stand_ins: StandIns::of(db), effects }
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
fn reload(mut changed: MessageReader<RecordsChanged>, live: Option<Res<LiveRecords>>, mut current: ResMut<EmitterClasses>, mut stands: ResMut<Modern>) {
    let Some(last) = changed.read().last() else { return };
    if let Some(live) = live.filter(|_| last.errors.is_empty()) {
        current.set_if_neq(EmitterClasses(classes(&live.0)));
        let next = modern(&stands, &live.0);
        stands.set_if_neq(next);
    }
}
