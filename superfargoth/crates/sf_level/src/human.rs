//! Adjustable people of a level (spec `docs/specs/test-levels.md`, "Part 2", `humans`): who stands where. The models and the names of
//! their shapes are the host's; opaque here.

use glam::Vec3;
use serde::{Deserialize, Serialize};

/// One person at one place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HumanPlace {
    /// The host's name of the model.
    pub model: String,
    /// Between the feet, on the ground.
    pub at: Vec3,
    /// Degrees about +y; at 0 the person faces +z.
    #[serde(default)]
    pub yaw: f32,
    /// What it does, by the host's name. None: it stands as the model was made.
    #[serde(default)]
    pub does: Option<String>,
    /// Whose face it has, by the host's name of a face found for this model. `shape` comes on top.
    #[serde(default)]
    pub head: Option<String>,
    /// Who it is: weights of the model's shapes by name. Empty: the model as it is.
    #[serde(default)]
    pub shape: Vec<(String, f32)>,
    /// What the face does when the level opens: weights of expressions by name.
    #[serde(default)]
    pub face: Vec<(String, f32)>,
    /// The host's names of what is worn. Empty: nothing.
    #[serde(default)]
    pub worn: Vec<String>,
    /// Someone of a people, by the host's name; `shape` comes on top. None: the model as it is.
    #[serde(default)]
    pub race: Option<String>,
    /// Who of `race`: the same number is the same person.
    #[serde(default)]
    pub person: u64,
}

impl HumanPlace {
    pub(crate) fn problem(&self) -> Option<String> {
        let mut weights = self.shape.iter().chain(&self.face);
        if self.model.trim().is_empty() {
            Some("human: empty model".into())
        } else if self.does.as_ref().is_some_and(|d| d.trim().is_empty()) {
            Some(format!("human {:?}: does has no name", self.model))
        } else if self.race.as_ref().is_some_and(|r| r.trim().is_empty()) {
            Some(format!("human {:?}: race has no name", self.model))
        } else if self.head.as_ref().is_some_and(|h| h.trim().is_empty()) {
            Some(format!("human {:?}: head has no name", self.model))
        } else if !(self.at.is_finite() && self.yaw.is_finite()) {
            Some(format!("human {:?}: position or yaw not finite", self.model))
        } else if self.worn.iter().any(|w| w.trim().is_empty()) {
            Some(format!("human {:?}: a garment without a name", self.model))
        } else {
            weights.find(|(name, w)| name.trim().is_empty() || !w.is_finite()).map(|(name, w)| format!("human {:?}: weight {name:?} {w}: needs a name and a finite number", self.model))
        }
    }
}
