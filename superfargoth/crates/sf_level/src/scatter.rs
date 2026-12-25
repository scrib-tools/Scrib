//! Trees scattered over a level's land (`scatter:` of [`crate::Land`]): how dense, which species in what shares, and where
//! none grow. This crate carries the rules; the host turns them into trees.

use glam::DVec2;
use serde::{Deserialize, Serialize};

/// Trees per hectare a level may ask for: one on each square metre, far past any forest. The host lays a grid of them.
const MOST_PER_HA: f32 = 10_000.0; // tunables: const (safety capacity of the format)

/// Trees over the whole land.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scatter {
    #[serde(default)]
    pub seed: u64,
    /// Trees per hectare where they grow.
    pub per_ha: f32,
    /// Smallest and largest size of a tree, times its species' own.
    pub scale: (f32, f32),
    pub species: Vec<ScatterSpecies>,
    #[serde(default)]
    pub clearings: Vec<Clearing>,
    /// No tree on ground above this, world Y; none: they grow at any height.
    #[serde(default)]
    pub highest: Option<f64>,
}

/// One kind of tree, at scale 1. With `models` its trees are those, each at its own size, and the numbers here only stand in
/// for one that is missing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScatterSpecies {
    pub name: String,
    /// Metres.
    pub height: f32,
    /// Crown width, metres.
    pub crown: f32,
    /// Mean crown colour, linear RGB.
    pub albedo: [f32; 3],
    /// Crown area seen from the side over that seen from above: 1 a ball, 3 a tall narrow crown.
    pub side_to_top: f32,
    /// How common it is, against the other species' shares.
    pub share: f32,
    /// The models it comes in; which one a tree is stays the same from near and from far.
    #[serde(default)]
    pub models: Vec<ScatterModel>,
    /// Metres every one of its models is made to stand high at scale 1; none: a model keeps its own size.
    #[serde(default)]
    pub fit_height: Option<f32>,
    /// What comes loose from its crown in the wind: the id of a `sf.fx.shed` record; none: nothing.
    #[serde(default)]
    pub sheds: Option<String>,
}

/// One of a species' models.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScatterModel {
    /// What the host finds it by: a model file, or a record of the game that has one.
    pub model: String,
    /// How common it is, against the species' other models.
    #[serde(default = "one")]
    pub weight: f32,
    /// Metres its origin stands above the ground (below: negative), at the model's own size.
    #[serde(default)]
    pub lift: f32,
}

fn one() -> f32 {
    1.0
}

/// A round place without trees.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clearing {
    pub at: DVec2,
    pub radius: f64,
}

impl Scatter {
    /// Whether trees grow at `p` on ground `ground` high.
    #[must_use]
    pub fn grows(&self, p: DVec2, ground: f64) -> bool {
        self.highest.is_none_or(|h| ground <= h) && self.clearings.iter().all(|c| p.distance(c.at) > c.radius)
    }

    /// The species (index) a draw in `0..1` falls on, by the shares.
    #[must_use]
    pub fn pick(&self, draw: f32) -> usize {
        let mut left = draw * self.species.iter().map(|s| s.share).sum::<f32>();
        let hit = self.species.iter().position(|s| {
            left -= s.share;
            left < 0.0
        });
        hit.unwrap_or(self.species.len().saturating_sub(1))
    }

    pub(crate) fn problems(&self) -> Vec<String> {
        let positive = |v: f32| v.is_finite() && v > 0.0;
        let mut out = Vec::new();
        if !positive(self.per_ha) {
            out.push("scatter: per_ha must be > 0".to_owned());
        } else if self.per_ha > MOST_PER_HA {
            out.push(format!("scatter: per_ha {} is too many trees ({MOST_PER_HA} at most)", self.per_ha));
        }
        if !(positive(self.scale.0) && self.scale.1.is_finite() && self.scale.0 <= self.scale.1) {
            out.push("scatter: scale needs 0 < smallest <= largest".to_owned());
        }
        if self.species.is_empty() || self.species.len() > usize::from(u16::MAX) {
            out.push("scatter: needs at least one species (65535 at most)".to_owned());
        }
        for (i, s) in self.species.iter().enumerate() {
            if s.name.trim().is_empty() || self.species[..i].iter().any(|o| o.name.eq_ignore_ascii_case(&s.name)) {
                out.push(format!("scatter: species #{i} {:?}: needs a name of its own", s.name));
            }
            if ![s.height, s.crown, s.side_to_top, s.share].into_iter().all(positive) || !s.albedo.iter().all(|c| (0.0..=1.0).contains(c)) {
                out.push(format!("scatter: species {:?}: sizes and share must be > 0, albedo within 0..1", s.name));
            }
            if s.fit_height.is_some_and(|h| !positive(h)) {
                out.push(format!("scatter: species {:?}: fit_height must be > 0", s.name));
            }
            for m in s.models.iter().filter(|m| m.model.trim().is_empty() || !positive(m.weight) || !m.lift.is_finite()) {
                out.push(format!("scatter: species {:?}: {m:?}: needs a model, a weight > 0 and a finite lift", s.name));
            }
        }
        out.extend(self.clearings.iter().filter(|c| !(c.at.is_finite() && c.radius.is_finite() && c.radius > 0.0)).map(|c| format!("scatter: {c:?}: needs a finite place and a radius > 0")));
        if self.highest.is_some_and(|h| !h.is_finite()) {
            out.push("scatter: highest not finite".to_owned());
        }
        out
    }
}
