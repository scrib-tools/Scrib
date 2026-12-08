//! The `sf.interact.activity` record (interaction-activities.md; activity model 2, `docs/roadmaps/life.md` section 3):
//! roles, the bases it rides on, start quantities, a goal and weighted moves. Compiled and run by [`crate::life`]; the
//! host finds the roles (a role's `all`, `near` and `within_m` are its search hints).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError};

/// Record kind of an activity ([`ActivityData`]).
pub const ACTIVITY_KIND: &str = "sf.interact.activity";

/// Registers the kind (called by [`crate::data::register_kinds`]).
///
/// # Errors
/// The kind name is already registered with another type.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<ActivityData>(ACTIVITY_KIND)
}

/// An activity in a file ([`crate::life`] compiles it).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ActivityData {
    pub roles: BTreeMap<String, RoleData>,
    /// The bases (pose families, or their kinds) it rides on; empty: any, or none.
    pub bases: Vec<String>,
    /// Where the body stands while a base `at: spot` has it; left out: where it is.
    pub spot: Option<crate::life::SpotData>,
    /// Role -> quantity -> the value a thing bound to it starts with when it has none.
    pub start: BTreeMap<String, BTreeMap<String, f32>>,
    /// Done when these criteria hold (all of them); empty: until the brain withdraws it.
    pub goal: Vec<String>,
    /// What it does, one at a time, by weight.
    pub moves: Vec<crate::life::MoveEntryData>,
}

/// What fills a role.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoleData {
    /// A slot with all these tags.
    Slot { all: Vec<String> },
    /// A resting thing of the world of one of these classes, within `within_m` of the thing of role `near` (left
    /// out: of the actor); the host's search hint.
    Prop {
        any: Vec<String>,
        #[serde(default)]
        near: String,
        within_m: f32,
    },
    /// A thing of one of these classes the actor carries.
    Own { any: Vec<String> },
    /// The nearest object that is `is` (a `fire`: the objects' `sf.interact.landmark` records) within `within_m` of the
    /// actor. It only says where: several may have the same.
    Landmark { is: String, within_m: f32 },
}
