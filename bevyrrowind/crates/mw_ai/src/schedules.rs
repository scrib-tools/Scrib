//! `MA8a`: vanilla NPCs' day patterns as records (`docs/specs/ai-adapter.md` "Schedules for vanilla NPCs").
//!
//! - The patterns are framework `sf.ai.schedule` records ([`sf_ai::ScheduleDef`]) in the builtin mod
//!   (`mw_mods/data/records/schedules.ron`); their places are the anchors [`ANCHOR_POST`] and [`ANCHOR_BED`],
//!   resolved per NPC by the adapter (`MA8b`).
//! - Who gets which pattern is a Morrowind record kind, [`SCHEDULE_RULE_KIND`] ([`ScheduleRule`]): the first
//!   rule by [`ScheduleRule::order`] (ties by id) whose [`Who`] matches the NPC and whose anchors resolve.
//!   [`ordered_rules`] lists them in that order. Any mod may add, patch or delete rules and patterns.

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};

/// `sf_records` kind of [`ScheduleRule`].
pub const SCHEDULE_RULE_KIND: &str = "mw.ai.schedule_rule";

/// Anchor: the NPC's own placement (cell, position).
pub const ANCHOR_POST: &str = "post";
/// Anchor: a bed the NPC owns, in its own cell or an interior of its town.
pub const ANCHOR_BED: &str = "bed";

/// Which NPCs a rule picks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Who {
    /// Barter or any service flag but travel.
    Serves,
    /// The NPC's class record id (ASCII case-insensitive, as record ids compare).
    Class(String),
    /// Placed in an exterior cell with a wander package that has a distance.
    Wanderer,
}

/// A rule giving a schedule to the NPCs it picks (`mw.ai.schedule_rule`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduleRule {
    /// The `sf.ai.schedule` record.
    pub schedule: RecordId,
    pub who: Who,
    /// Lower first; ties by the rule's id.
    pub order: i32,
}

/// Registers [`SCHEDULE_RULE_KIND`] and the framework's `sf.ai.schedule` it points at. Call once before loading
/// mods (registering again is a no-op).
///
/// # Errors
/// A kind already registered with another type.
pub fn register_schedule_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    sf_ai::register_schedule_kinds(db)?;
    db.register_serde::<ScheduleRule>(SCHEDULE_RULE_KIND)
}

/// The rules in the order they are tried: [`ScheduleRule::order`], then id.
#[must_use]
pub fn ordered_rules(db: &RecordDb) -> Vec<(&RecordId, &ScheduleRule)> {
    let mut rules: Vec<_> = db.iter::<ScheduleRule>().collect();
    rules.sort_by(|(a_id, a), (b_id, b)| a.order.cmp(&b.order).then_with(|| a_id.cmp(b_id)));
    rules
}
