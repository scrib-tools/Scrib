//! Who leaves which print in snow and ash (superfargoth `foot-shapes.md`): a record ([`PrintRule`], kind [`KIND`]) names the shape
//! of what is worn on the feet, of a race or of a creature. The shapes are `sf.surface.print` records. Any mod adds, patches or
//! deletes either; `mw_actors::foot_prints` finds the rule of a character.

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError};

/// Record kind of a [`PrintRule`]; the record id says whose feet (`records/foot_rules.ron`).
// content: code (the id of a record format, not of a record)
pub const KIND: &str = "mw.foot.print";

/// The print of the feet a rule is about.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrintRule {
    /// The `sf.surface.print` record; empty: only the plain oval.
    pub shape: String,
    /// These feet against the shape's own size.
    #[serde(default = "one")]
    pub size: f32,
}

fn one() -> f32 {
    1.0
}

/// Registers [`KIND`] with `db`.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<PrintRule>(KIND)
}
