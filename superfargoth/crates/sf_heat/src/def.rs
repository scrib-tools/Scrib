//! What is hot: record kind [`KIND`].

use std::collections::HashMap;

use serde::{Deserialize, Deserializer, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};

/// Record kind of the sources of hot air.
pub const KIND: &str = "sf.heat.source";

/// Registers [`KIND`] with `db`.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<HeatDef>(KIND)
}

/// The shape of hot air and how strongly it bends what is behind it (record [`KIND`]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum HeatDef {
    /// Hot air that rises from one place: a fire, a vent. Straight up, whatever way its owner is turned.
    Plume {
        /// How wide the hot air is, metres from its middle.
        #[serde(deserialize_with = "above_0")]
        radius_m: f32,
        /// Where the haze begins above the foot: the flame's tip. The flame itself is never bent.
        #[serde(default, deserialize_with = "from_0")]
        from_m: f32,
        /// How high the haze goes from there.
        #[serde(deserialize_with = "above_0")]
        height_m: f32,
        /// How far the picture moves where it moves most, as a share of `radius_m` as it looks from the eye.
        #[serde(deserialize_with = "from_0")]
        strength: f32,
    },
    /// Hot air that lies on a surface: lava, embers, asphalt.
    Layer {
        /// The height over the surface at which the heat has fallen to 1/e.
        #[serde(deserialize_with = "above_0")]
        depth_m: f32,
        /// The most a long look through it is bent, thousandths of a radian.
        #[serde(deserialize_with = "from_0")]
        bend_mrad: f32,
        /// So many metres in full heat bend 63 % of that.
        #[serde(deserialize_with = "above_0")]
        path_m: f32,
    },
}

/// A wrong number is an error at its line, not haze that never shows.
fn above_0<'de, D: Deserializer<'de>>(from: D) -> Result<f32, D::Error> {
    let v = f32::deserialize(from)?;
    if v.is_finite() && v > 0.0 { Ok(v) } else { Err(serde::de::Error::custom(format!("{v} must be above 0"))) }
}

fn from_0<'de, D: Deserializer<'de>>(from: D) -> Result<f32, D::Error> {
    let v = f32::deserialize(from)?;
    if v.is_finite() && v >= 0.0 { Ok(v) } else { Err(serde::de::Error::custom(format!("{v} must not be below 0"))) }
}

/// The sources of the loaded records, by id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library(HashMap<RecordId, HeatDef>);

impl Library {
    #[must_use]
    pub fn of(db: &RecordDb) -> Self {
        Self(db.iter::<HeatDef>().map(|(id, def)| (id.clone(), *def)).collect())
    }

    #[must_use]
    pub fn get(&self, id: &RecordId) -> Option<&HeatDef> {
        self.0.get(id)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }
}
