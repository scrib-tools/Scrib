//! Hot air at places of a level (spec `docs/specs/test-levels.md`, "Part 2", `heat`): which of the host's records of hot air is
//! where. The records are the host's; their ids are opaque here.

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// Hot air of one kind at one place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeatPlace {
    /// The host's record id of the hot air: a plume over a fire, a layer over a hot surface.
    pub source: String,
    /// The foot of a plume, the middle of a layer's surface.
    pub at: Vec3,
    /// Degrees about +y: how a layer's surface lies.
    #[serde(default)]
    pub yaw: f32,
    /// Times the record's metres.
    #[serde(default = "size")]
    pub size: f32,
    /// Half the sides of a layer's surface along its own x and z, metres. A plume needs none.
    #[serde(default)]
    pub area: Vec2,
}

// tunables: const (format default; the level file sets its own)
fn size() -> f32 {
    1.0
}

impl HeatPlace {
    pub(crate) fn problem(&self) -> Option<String> {
        if self.source.trim().is_empty() {
            Some("heat: empty source".into())
        } else if !(self.at.is_finite() && self.yaw.is_finite()) {
            Some(format!("heat {:?}: position or yaw not finite", self.source))
        } else if !(self.size.is_finite() && self.size > 0.0) {
            Some(format!("heat {:?}: size must be > 0", self.source))
        } else if !(self.area.is_finite() && self.area.min_element() >= 0.0) {
            Some(format!("heat {:?}: area must be 0 or more", self.source))
        } else {
            None
        }
    }
}
