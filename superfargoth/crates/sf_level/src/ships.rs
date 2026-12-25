//! Ships in a level (`docs/specs/ships.md`): where each floats at the start, and what it is.

use glam::Vec3;
use serde::{Deserialize, Serialize};
use sf_ship::ShipDef;

/// One ship.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelShip {
    /// Unique among the level's ships.
    pub name: String,
    /// Where its keel's middle is at the start; it falls or rises to where it floats.
    pub at: Vec3,
    /// Degrees about +y; 0: the bow points to -z.
    #[serde(default)]
    pub yaw: f32,
    pub ship: ShipDef,
}

impl LevelShip {
    pub(crate) fn problem(&self) -> Option<&'static str> {
        if self.name.trim().is_empty() {
            Some("needs a name")
        } else if !(self.at.is_finite() && self.yaw.is_finite()) {
            Some("place and turn must be finite")
        } else {
            self.ship.problem()
        }
    }
}
