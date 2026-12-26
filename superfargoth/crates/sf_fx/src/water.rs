//! Which splash a fall into water plays: record kind [`WATER_KIND`], id [`DEFAULT`](crate::DEFAULT).
//!
//! **How large.** What falls in pays for the hollow it opens. A half ball of radius `R` out of water of density `rho` lifts the mass
//! `rho 2/3 pi R^3` by the `3/8 R` its middle lay deep: `pi/4 rho g R^4` joules. So the hollow, and the crown at its rim, grow with
//! the fourth root of the energy: sixteen times the energy is a splash twice as large. The size a step asks for is therefore
//! `(energy / from_j)^(1/4)`: 1 at the energy its file was drawn for.

use serde::{Deserialize, Deserializer, Serialize};
use sf_records::{RecordDb, RecordId};

use crate::{Below, DEFAULT, NOTHING, Wade};

/// Record kind of the splashes.
pub const WATER_KIND: &str = "sf.fx.water";

/// What falling into water shows (record [`WATER_KIND`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaterFx {
    /// In any order: the one with the highest `from_j` the fall reaches plays.
    pub splash: Vec<SplashStep>,
    /// No splash is larger than so many times what its file says.
    #[serde(deserialize_with = "above_0")]
    pub max_size: f32,
    /// What legs do that walk through it. None: nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wade: Option<Wade>,
    /// What floats and rises under the surface. None: nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<Below>,
}

/// One effect and the fall it takes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SplashStep {
    /// From this energy on ([`fall_energy_j`]), joules; at it the effect is as large as its file says.
    #[serde(deserialize_with = "above_0")]
    pub from_j: f32,
    /// The id of a `sf.fx.effect` record, or [`NOTHING`].
    pub effect: RecordId,
}

/// A wrong number is an error at its line, not a splash that never shows.
pub(crate) fn above_0<'de, D: Deserializer<'de>>(from: D) -> Result<f32, D::Error> {
    let v = f32::deserialize(from)?;
    if v.is_finite() && v > 0.0 { Ok(v) } else { Err(serde::de::Error::custom(format!("{v} must be above 0"))) }
}

/// What `mass_kg` brings into the water at `down_mps` (downward, against the surface): `m v^2 / 2`, joules. Upward: 0.
#[must_use]
pub fn fall_energy_j(mass_kg: f32, down_mps: f32) -> f32 {
    0.5 * mass_kg * down_mps.max(0.0).powi(2)
}

impl WaterFx {
    /// The splashes of these records.
    #[must_use]
    pub fn of(db: &RecordDb) -> Option<&Self> {
        db.get(&RecordId::new(DEFAULT))
    }

    /// The effect a fall of `energy_j` plays, and its size (module docs). `None`: nothing, as for any number that is none.
    #[must_use]
    pub fn splash(&self, energy_j: f32) -> Option<(&RecordId, f32)> {
        let usable = |v: f32| v.is_finite() && v > 0.0;
        if !usable(energy_j) || !usable(self.max_size) {
            return None;
        }
        let reached = self.splash.iter().filter(|s| usable(s.from_j) && s.from_j <= energy_j);
        // Of two steps at one energy the effect's name decides, not their place in the file.
        let step = reached.max_by(|a, b| a.from_j.total_cmp(&b.from_j).then_with(|| a.effect.cmp(&b.effect)))?;
        (step.effect.as_str() != NOTHING).then(|| (&step.effect, (energy_j / step.from_j).powf(0.25).min(self.max_size)))
    }
}
