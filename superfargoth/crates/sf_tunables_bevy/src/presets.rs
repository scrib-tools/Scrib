//! Presets as data in a Bevy app (spec "Presets are bundles of tunables", slice T5b; the core is
//! [`sf_tunables::presets`]).
//!
//! - [`PresetsPlugin`] registers the drivers (`sf.graphics_preset`, `sg.*`) and runs
//!   [`drive_presets`] between [`TunableSystems::Apply`] and [`TunableSystems::Bind`]: a driver set
//!   above the `Preset` layer (console `set sg.shadows low`, BRP `sf.tunables/set`, `--set`, a key) is
//!   a level request: its level is written at the `Preset` layer, the request's layer is cleared, and
//!   every driver then shows the level its members match (or `custom`). Bindings run after it, so a
//!   switch reaches the bound resources the same frame. Each request goes out as [`PresetApplied`]
//!   (also logged: what applies on restart, to new spawns, what stays above the preset).
//! - The host inserts [`Presets`] (a [`PresetBook`] built from its records: [`preset_records`],
//!   [`mod_values`] read them from a [`RecordDb`]); without it the drivers are plain tunables.
//! - [`reload_mod_values`], [`reload_presets`]: the records again after one of their files was saved.

use std::fmt::Write as _;

use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use sf_records::RecordDb;
use sf_tunables::presets::{LEVELS, Owner, PresetBook, PresetRecord, Reloaded, TunableRecord};

use crate::{SetBy, TunableSystems, Tunables, TunablesAppExt};

/// The checked presets the drivers apply.
#[derive(Resource, Clone, Debug, Default)]
pub struct Presets(pub PresetBook);

/// A level request that ran: the driver, the level, the layer it came on, and its summary
/// ([`sf_tunables::presets::Applied::summary`]) or why it was refused.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct PresetApplied {
    pub driver: String,
    pub level: String,
    pub by: SetBy,
    pub summary: Result<String, String>,
}

/// Registers the drivers and runs [`drive_presets`].
pub struct PresetsPlugin;

impl Plugin for PresetsPlugin {
    fn build(&self, app: &mut App) {
        app.register_tunables(sf_tunables::presets::TUNABLES)
            .add_message::<PresetApplied>()
            .add_systems(
                PreUpdate,
                drive_presets
                    .after(TunableSystems::Apply)
                    .before(TunableSystems::Bind),
            );
    }
}

/// Applies level requests and keeps the drivers showing their derived level; runs only when a
/// value changed since its last run (or the book did).
pub fn drive_presets(
    presets: Option<Res<Presets>>,
    mut tunables: ResMut<Tunables>,
    mut seen: Local<Option<u64>>,
    mut applied: MessageWriter<PresetApplied>,
) {
    let Some(presets) = presets else { return };
    if *seen == Some(tunables.revision()) && !presets.is_changed() {
        return;
    }
    let book = &presets.0;
    let requests = book.requests(&tunables);
    if !requests.is_empty() {
        let done = book.take_requests(&mut tunables);
        for ((driver, level, result), (_, _, by)) in done.into_iter().zip(requests) {
            let summary = result.map(|a| a.summary(&tunables));
            match &summary {
                Ok(s) => info!("preset {driver} {level}: {s}"),
                Err(e) => warn!("preset {driver} {level}: {e}"),
            }
            applied.write(PresetApplied { driver, level, by, summary });
        }
    } else if book.out_of_sync(&tunables) {
        book.sync(&mut tunables);
    }
    *seen = Some(tunables.revision());
}

/// The mod that last wrote record `id` of kind `T`, with its place in the load order.
fn writer<T: Send + Sync + 'static>(db: &RecordDb, id: &sf_records::RecordId) -> Owner {
    let source = db.entry::<T>(id).and_then(|e| e.history.last()).map(|t| t.source);
    source.map_or_else(Owner::default, |s| Owner { name: db.source(s).name.clone(), order: Some(s.0) })
}

/// `sf.tunable` records (`db` must have the kind registered), in load order of their last
/// writer: `(tunable name, record, mod)` for [`sf_tunables::presets::apply_mod_values`].
pub fn mod_values(db: &RecordDb) -> Vec<(String, TunableRecord, Owner)> {
    let mut out: Vec<(String, TunableRecord, Owner)> = db
        .iter::<TunableRecord>()
        .map(|(id, r)| (id.as_str().to_owned(), r.clone(), writer::<TunableRecord>(db, id)))
        .collect();
    out.sort_by_key(|(.., owner)| owner.order);
    out
}

/// The `Mod` layer brought up to date with `db` after a record file changed
/// ([`sf_tunables::presets::reload_mod_values`], also for `broken`: the mods with a file that could not
/// be read), and logged: each changed value and when it applies, what a stronger layer holds back, what
/// was refused. Run it before [`TunableSystems::Apply`], so bindings follow the same frame.
pub fn reload_mod_values(tunables: &mut Tunables, db: &RecordDb, broken: &[&str]) -> Reloaded {
    let values = mod_values(db);
    let records = values.iter().map(|(name, record, owner)| (name.as_str(), record, owner));
    let done = sf_tunables::presets::reload_mod_values(tunables, records, broken);
    for line in done.lines(tunables) {
        info!("tunables reload: {line}");
    }
    for refused in &done.refused {
        warn!("tunables reload: {refused}");
    }
    done
}

/// Warns about each mod's record that is not in effect ([`sf_tunables::Tunables::refused_records`]: an unknown
/// name, a refused value). For `PostStartup`: every plugin has registered its tunables by then.
pub fn warn_refused_records(tunables: Res<Tunables>) {
    for refused in tunables.refused_records() {
        warn!("{refused}");
    }
}

/// `next`, built from the records after an edit, in place of the presets the app runs ([`PresetBook::replace`]):
/// the levels in use are written again. Logs what changed and `issues` ([`PresetBook::build`]'s).
pub fn reload_presets(tunables: &mut Tunables, presets: &mut Presets, next: PresetBook, issues: &[String]) {
    for issue in issues {
        warn!("presets reload: {issue}");
    }
    let done = next.replace(tunables, &presets.0);
    info!("presets reload: {}", done.summary(tunables));
    presets.0 = next;
}

/// `sf.tunable_preset` records, in load order of their last writer: `(record, mod)` for
/// [`sf_tunables::presets::MergedPresets::merge`].
pub fn preset_records(db: &RecordDb) -> Vec<(PresetRecord, Owner)> {
    let mut out: Vec<(PresetRecord, Owner)> =
        db.iter::<PresetRecord>().map(|(id, r)| (r.clone(), writer::<PresetRecord>(db, id))).collect();
    out.sort_by_key(|(_, owner)| owner.order);
    out
}

/// The value each level writes, per driver, as a markdown table; drivers that only set other drivers are left out.
pub fn levels_markdown(book: &PresetBook) -> String {
    let mut out = format!("| group | tunable | {} |\n|---|---|{}\n", LEVELS.join(" | "), "---|".repeat(LEVELS.len()));
    for driver in book.drivers.iter().filter(|d| d.levels.iter().all(|l| l.values.iter().all(|m| !m.driver))) {
        let mut names: Vec<&str> = driver.levels.iter().flat_map(|l| l.values.iter().map(|m| m.name.as_str())).collect();
        names.sort_unstable();
        names.dedup();
        for name in names {
            let cells: Vec<String> = LEVELS
                .iter()
                .map(|level| {
                    let value = driver.level(level).and_then(|l| l.values.iter().find(|m| m.name == name));
                    value.map_or_else(|| "-".to_owned(), |m| m.value.to_string())
                })
                .collect();
            let _ = writeln!(out, "| `{}` | `{name}` | {} |", driver.name, cells.join(" | "));
        }
    }
    out
}

/// Registers the two record kinds (`sf.tunable`, `sf.tunable_preset`) in `db`.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), sf_records::RecordError> {
    db.register_serde::<TunableRecord>(sf_tunables::presets::TUNABLE_KIND)?;
    db.register_serde::<PresetRecord>(sf_tunables::presets::PRESET_KIND)
}
