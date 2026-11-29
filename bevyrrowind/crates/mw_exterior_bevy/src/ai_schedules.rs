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

use bevy::prelude::*;
use mw_ai::schedules::{MorrowindSchedules, SCHEDULES, ScheduleIndex};
use sf_ai_bevy::{AiLogicalSystems, AiSchedules};
use sf_calendar::CalendarView;
use sf_records::RecordDb;
use sf_tunables_bevy::{Id, Tunables, TunablesAppExt, tunable_changed};

/// The built rules and the switch that decides whether they run.
#[derive(Resource, Clone, Debug)]
pub struct ScheduleSwitch {
    pub id: Id<bool>,
    pub rules: MorrowindSchedules,
    pub cal: CalendarView,
}

impl ScheduleSwitch {
    /// The [`AiSchedules`] the switch asks for: the rules when `on`, none when off.
    #[must_use]
    pub fn wanted(&self, on: bool) -> Option<AiSchedules> {
        on.then(|| AiSchedules::new(self.rules.clone(), self.cal.clone()))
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

/// The switch, the rules built from `db` and [`sync_schedules`] (module docs).
pub fn add(app: &mut App, db: &RecordDb) {
    let cal = match crate::ai_ambient::ai_calendar(db) {
        Ok(cal) => cal,
        Err(e) => {
            warn!("ai schedules: no valid calendar ({e}); NPCs keep no hours");
            return;
        }
    };
    let rules = build(db, &cal);
    let id = app.add_tunable(&SCHEDULES).id();
    app.insert_resource(ScheduleSwitch { id, rules, cal }).add_systems(
        FixedUpdate,
        sync_schedules.run_if(tunable_changed(id)).before(AiLogicalSystems::Step),
    );
}

#[cfg(test)]
#[path = "ai_schedules_tests.rs"]
mod tests;
