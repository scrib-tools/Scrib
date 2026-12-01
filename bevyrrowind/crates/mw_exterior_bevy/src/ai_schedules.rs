//! Vanilla NPCs' day patterns in the game (slice `MA8d`, `bevyrrowind/docs/specs/ai-adapter.md`
//! "Schedules for vanilla NPCs").
//!
//! - **At load** ([`add`], with the walkers, beside `ai_ambient::add`): `mw_ai::schedules::ScheduleIndex::build`
//!   over the record db on the AI calendar ([`crate::ai_ambient::ai_calendar`]) gives
//!   `MorrowindSchedules`; its report goes to the log, one line per pattern, a warning per bad rule.
//! - **The switch** `mw.rules.ai.schedules` (`mw_ai::schedules::SCHEDULES`, on; the Classic preset turns it
//!   off) decides whether `sf_ai_bevy::AiSchedules` exists ([`sync_schedules`], `FixedUpdate` before the tier-0
//!   step, when the switch changes). Absent, nobody is scheduled (`NoSchedules`): the walkers seed and keep the
//!   record packages alone. Flipping it live is a rules change for `sf_ai_bevy`: removed, every `Schedule`
//!   directive is cancelled; inserted, every stack is reconciled at once.
//! - **Stagger** (AIX-1, ai-schedules.md "Stagger"): `ai.schedule.offset_max_s` (`sf_ai_bevy::schedule`,
//!   registered here) moves each NPC's hours by its own seeded offset ([`MorrowindSchedules::staggered`]);
//!   [`sync_stagger`] rebuilds the rules when it changes (before the switch's sync) and, with schedules on,
//!   replaces `AiSchedules`: a rules change, every stack reconciled at once.
//! - **Live reload** (AIX-3, dev builds): on `mw_boot_bevy::RecordsChanged` ([`reload_schedules`], first in
//!   the chain) the index is rebuilt from `LiveRecords` (schedule patterns and rules are records), the
//!   extenders ([`IndexExtender`]: the AI lab's own NPCs) re-run over it, the stagger kept, and with
//!   schedules on `AiSchedules` is replaced: a rules change, so each NPC's current window is re-picked and
//!   it walks there (nobody teleports). A reload that reported record errors keeps the old index (the
//!   broken file applied nothing) and logs them. The calendar is not reloaded.

use std::sync::Arc;

use bevy::prelude::*;
use mw_ai::schedules::{MorrowindSchedules, SCHEDULES, ScheduleIndex};
use mw_boot_bevy::hot_reload::{LiveRecords, RecordsChanged};
use sf_ai_bevy::schedule::{OFFSET_MAX_S, offset_max_min};
use sf_ai_bevy::{AiLogicalSystems, AiSchedules};
use sf_calendar::CalendarView;
use sf_records::RecordDb;
use sf_tunables_bevy::{Id, Tunables, TunablesAppExt, tunable_changed};

/// The stagger's tunable (`ai.schedule.offset_max_s`), registered by [`add`].
#[derive(Resource, Clone, Copy, Debug)]
pub struct ScheduleStagger(pub Id<f32>);

/// Adds NPCs placed outside the record db's cells to a freshly built index (the AI lab's actors), so a
/// live reload keeps them; returns its report lines.
#[derive(Clone)]
pub struct IndexExtender(pub Arc<ExtendIndex>);

/// An [`IndexExtender`]'s function: feeds `index` over `db` on the calendar, returns report lines.
pub type ExtendIndex = dyn Fn(&RecordDb, &CalendarView, &mut ScheduleIndex) -> Vec<String> + Send + Sync;

impl std::fmt::Debug for IndexExtender {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("IndexExtender")
    }
}

/// The built rules and the switch that decides whether they run.
#[derive(Resource, Clone, Debug)]
pub struct ScheduleSwitch {
    pub id: Id<bool>,
    pub rules: MorrowindSchedules,
    pub cal: CalendarView,
    /// Re-run over every rebuilt index ([`Self::rebuild`]).
    pub extenders: Vec<IndexExtender>,
}

impl ScheduleSwitch {
    /// The switch `id` over `rules` on `cal`, no extenders.
    #[must_use]
    pub fn new(id: Id<bool>, rules: MorrowindSchedules, cal: CalendarView) -> Self {
        Self { id, rules, cal, extenders: Vec::new() }
    }

    /// Rebuilds the index from `db`, re-runs the extenders over it and keeps the stagger (live reload);
    /// returns the extenders' report lines.
    pub fn rebuild(&mut self, db: &RecordDb) -> Vec<String> {
        let mut index = build(db, &self.cal).into_index();
        let lines = self.extenders.iter().flat_map(|e| (e.0)(db, &self.cal, &mut index)).collect();
        self.set_index(index);
        lines
    }

    /// The [`AiSchedules`] the switch asks for: the rules when `on`, none when off.
    #[must_use]
    pub fn wanted(&self, on: bool) -> Option<AiSchedules> {
        on.then(|| AiSchedules::new(self.rules.clone(), self.cal.clone()))
    }

    /// Takes the index out to extend it (the AI lab), leaving an empty one with the same stagger.
    pub fn take_index(&mut self) -> ScheduleIndex {
        let empty = MorrowindSchedules::staggered(ScheduleIndex::default(), self.rules.stagger_max_min(), &self.cal);
        std::mem::replace(&mut self.rules, empty).into_index()
    }

    /// Replaces the index (the AI lab's actors added), keeping the stagger.
    pub fn set_index(&mut self, index: ScheduleIndex) {
        self.rules = MorrowindSchedules::staggered(index, self.rules.stagger_max_min(), &self.cal);
    }

    /// Re-staggers the rules by `max_min` minutes either way; `false`: already so.
    pub fn set_stagger(&mut self, max_min: u32) -> bool {
        if self.rules.stagger_max_min() == max_min {
            return false;
        }
        let index = std::mem::take(&mut self.rules).into_index();
        self.rules = MorrowindSchedules::staggered(index, max_min, &self.cal);
        true
    }
}

/// Rebuilds the rules on a new stagger and, with schedules on, replaces [`AiSchedules`] (module docs).
#[allow(clippy::needless_pass_by_value)]
pub fn sync_stagger(
    mut commands: Commands,
    stagger: Res<ScheduleStagger>,
    mut switch: ResMut<ScheduleSwitch>,
    tunables: Res<Tunables>,
    have: Option<Res<AiSchedules>>,
) {
    let max = offset_max_min(tunables.read(stagger.0));
    if switch.set_stagger(max)
        && have.is_some()
        && let Some(schedules) = switch.wanted(true)
    {
        commands.insert_resource(schedules);
    }
}

/// Rebuilds the schedules from the reloaded records (module docs, "Live reload").
#[allow(clippy::needless_pass_by_value)]
pub fn reload_schedules(
    mut commands: Commands,
    mut changed: MessageReader<RecordsChanged>,
    live: Option<Res<LiveRecords>>,
    mut switch: ResMut<ScheduleSwitch>,
    have: Option<Res<AiSchedules>>,
) {
    let Some(last) = changed.read().last() else { return };
    if !last.errors.is_empty() {
        for e in &last.errors {
            warn!("ai schedules: record error {e}");
        }
        warn!("ai schedules: kept the schedules from before the reload ({} record errors)", last.errors.len());
        return;
    }
    let Some(live) = live else { return };
    for line in switch.rebuild(&live.0) {
        warn!("ai schedules: {line}");
    }
    info!("ai schedules: rebuilt after {}", last.files.join(", "));
    if have.is_some()
        && let Some(schedules) = switch.wanted(true)
    {
        commands.insert_resource(schedules);
    }
}

/// `MorrowindSchedules` over `db` on `cal`, its report logged (module docs).
pub fn build(db: &RecordDb, cal: &CalendarView) -> MorrowindSchedules {
    let index = ScheduleIndex::build(db, cal);
    for line in index.report_lines() {
        info!("ai schedules: {line}");
    }
    for (rule, why) in &index.bad_rules {
        warn!("ai schedules: rule {rule} left out ({why})");
    }
    MorrowindSchedules::new(index)
}

/// Inserts or removes [`AiSchedules`] to match the switch (module docs).
#[allow(clippy::needless_pass_by_value)]
pub fn sync_schedules(mut commands: Commands, switch: Res<ScheduleSwitch>, tunables: Res<Tunables>, have: Option<Res<AiSchedules>>) {
    let on = tunables.read(switch.id);
    match (on, have.is_some()) {
        (true, false) => {
            if let Some(schedules) = switch.wanted(true) {
                commands.insert_resource(schedules);
            }
        }
        (false, true) => commands.remove_resource::<AiSchedules>(),
        _ => {}
    }
}

/// The switch, the rules built from `db`, [`reload_schedules`] and [`sync_schedules`] (module docs).
pub fn add(app: &mut App, db: &RecordDb) {
    let cal = match crate::ai_ambient::ai_calendar(db) {
        Ok(cal) => cal,
        Err(e) => {
            warn!("ai schedules: no valid calendar ({e}); NPCs keep no hours");
            return;
        }
    };
    let id = app.add_tunable(&SCHEDULES).id();
    let stagger = app.add_tunable(&OFFSET_MAX_S).id();
    let max = offset_max_min(app.world().resource::<Tunables>().read(stagger));
    let rules = MorrowindSchedules::staggered(build(db, &cal).into_index(), max, &cal);
    app.add_message::<RecordsChanged>();
    app.insert_resource(ScheduleSwitch::new(id, rules, cal)).insert_resource(ScheduleStagger(stagger)).add_systems(
        FixedUpdate,
        (
            reload_schedules.run_if(on_message::<RecordsChanged>),
            sync_stagger.run_if(tunable_changed(stagger)),
            sync_schedules.run_if(tunable_changed(id)),
        )
            .chain()
            .before(AiLogicalSystems::Step),
    );
}

#[cfg(test)]
#[path = "ai_schedules_tests.rs"]
mod tests;
