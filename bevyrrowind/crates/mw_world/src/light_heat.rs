//! Which placed fires have hot air over them, by a record ([`LightHeat`], kind [`KIND`]): the content files say only that a light is
//! a fire, which a candle is too. A light without a row has none; any mod adds, patches or deletes one.

use serde::{Deserialize, Deserializer, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};

/// Record kind of a [`LightHeat`]; the record id is the light's own id.
// content: code (the id of a record format, not of a record)
pub const KIND: &str = "mw.light.heat";

/// The hot air over every placed light of this id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LightHeat {
    /// The id of a `sf.heat.source` record that is a plume.
    pub source: RecordId,
    /// Times that record's metres, and times the scale the light is placed at.
    #[serde(default = "as_it_is", deserialize_with = "above_0")]
    pub size: f32,
}

fn as_it_is() -> f32 {
    1.0
}

/// A wrong number is an error at its line, not a fire that never shimmers.
fn above_0<'de, D: Deserializer<'de>>(from: D) -> Result<f32, D::Error> {
    let v = f32::deserialize(from)?;
    if v.is_finite() && v > 0.0 { Ok(v) } else { Err(serde::de::Error::custom(format!("{v} must be above 0"))) }
}

/// Registers [`KIND`] with `db`.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<LightHeat>(KIND)
}
