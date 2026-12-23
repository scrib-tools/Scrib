//! Live reload of the concern data (`AI21b`, AIX-3 for world reactions): when records reload in a dev build
//! (`mw_boot_bevy::RecordsChanged` without errors), the concern kinds, feeds and rules
//! (`mw_walkers_bevy::reactions::load`: none while `mw.rules.ai.reactions` is off) and the notice drives (`sf_ai_bevy::load_drives`) are rebuilt from
//! [`LiveRecords`], as is who may make which move on a navmesh link (`mw_walkers_bevy::moves`), so a mod row edited on disk changes what NPCs notice and do without a restart. A reload
//! with record errors keeps the tables from before (as the schedules do, [`crate::ai_schedules`]). Concerns
//! already on the board keep their kind ids (a reload that renames kinds lets them expire).

use bevy::prelude::*;
use mw_boot_bevy::hot_reload::{LiveRecords, RecordsChanged};

/// Rebuilds the concern tables and drives from the reloaded records (module docs).
#[allow(clippy::needless_pass_by_value)]
pub fn reload_concerns(mut commands: Commands, mut changed: MessageReader<RecordsChanged>, live: Option<Res<LiveRecords>>) {
    let Some(last) = changed.read().last() else { return };
    if !last.errors.is_empty() {
        warn!("ai concerns: kept the concern rules and drives from before the reload ({} record errors)", last.errors.len());
        return;
    }
    let Some(live) = live else { return };
    let db = live.0.clone();
    let files = last.files.join(", ");
    commands.queue(move |world: &mut World| {
        let refused = mw_walkers_bevy::reactions::load(world, db.clone());
        let drives = sf_ai_bevy::load_drives(world, &db);
        mw_walkers_bevy::moves::load(world, &db);
        info!("ai concerns: rebuilt after {files} ({refused} rows refused, drives {})", if drives { "reloaded" } else { "kept" });
    });
}

/// Adds [`reload_concerns`] (with the walkers, beside [`crate::ai_schedules::add`]).
pub fn add(app: &mut App) {
    app.add_message::<RecordsChanged>().add_systems(FixedUpdate, reload_concerns.run_if(on_message::<RecordsChanged>));
}
