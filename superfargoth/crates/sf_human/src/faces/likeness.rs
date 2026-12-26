//! What was found for one head, as a text file.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{FittedHead, Fitter, Marks, OldHead, PaintedMarks};
use crate::HumanShape;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Likeness {
    /// Names the head, its points, the model and the rule.
    pub(super) source: String,
    /// The face's numbers as found, in standard deviations.
    pub numbers: Vec<(String, f32)>,
    /// Linear red, green, blue, by the names of the rule.
    pub colours: BTreeMap<String, [f32; 3]>,
    /// Brows, lips, scars, tattoos on the skin. None: no picture, or a file from before they were read.
    #[serde(default)]
    pub marks: Option<PaintedMarks>,
    /// Metres on the new head for one unit of the old one.
    pub size: f32,
    /// The share of how faces differ that the old head pins down, 0 to 1.
    pub sure: f32,
    /// How far the old corners lie from the new skin as [`Self::person`] shows it (no number past the rule's farthest), in metres: the middle one, and the one that a twentieth lies beyond.
    pub error: (f32, f32),
    /// Whether the model can make such a head.
    pub fits: bool,
    /// The rule's farthest: no number is shown past it.
    #[serde(default = "farthest")]
    pub farthest: f32,
    /// How far the shown face lies from the head another program had fitted ([`super::FittedHead`]), the middle place of the skin in metres.
    #[serde(default)]
    pub gap: Option<f32>,
    pub notes: Vec<String>,
}

/// Of a file from before it was written down.
fn farthest() -> f32 {
    // tunables: const (what the framework's record said then)
    3.0
}

impl Likeness {
    /// The person's face as found, for whoever has no rule at hand.
    #[must_use]
    pub fn shown(&self) -> HumanShape {
        self.person(1.0, self.farthest)
    }

    /// The person's face. `exaggerate`: 0 the average face, 1 as found, more for stronger features; no number goes past `farthest`.
    #[must_use]
    pub fn person(&self, exaggerate: f32, farthest: f32) -> HumanShape {
        let farthest = farthest.max(0.0);
        HumanShape(self.numbers.iter().map(|(n, w)| (n.clone(), (w * exaggerate).clamp(-farthest, farthest))).collect())
    }

    /// Whether it was made from this head, these points, this model and this rule: [`Fitter::source`].
    #[must_use]
    pub fn is_for(&self, source: &str) -> bool {
        self.source == source
    }

    /// # Errors
    /// Never for what [`Fitter::fit`] made.
    pub fn to_text(&self) -> Result<String, ron::Error> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default().depth_limit(2))
    }

    /// # Errors
    /// The text is not one of [`Self::to_text`].
    pub fn from_text(text: &str) -> Result<Self, ron::error::SpannedError> {
        ron::from_str(text)
    }
}

pub(super) fn source(fitter: &Fitter, old: &OldHead, marks: &Marks, by_others: Option<&FittedHead>) -> String {
    let mut hash = blake3::Hasher::new();
    let numbers = old.positions.iter().flatten().chain(old.uvs.iter().flatten());
    for n in numbers.chain(fitter.model.positions.iter().flatten()) {
        hash.update(&n.to_le_bytes());
    }
    for n in old.triangles.iter().flatten() {
        hash.update(&n.to_le_bytes());
    }
    for n in by_others.iter().flat_map(|f| f.0.iter().flatten()) {
        hash.update(&n.to_le_bytes());
    }
    hash.update(old.picture.as_ref().map_or(&[], |p| &p.rgba));
    hash.update(format!("{marks:?}").as_bytes());
    hash.update(fitter.model.name.as_bytes());
    hash.update(format!("{:?}{:?}{:?}", fitter.names(), fitter.rule, fitter.points).as_bytes());
    hash.finalize().to_hex().as_str()[..16].to_owned()
}
