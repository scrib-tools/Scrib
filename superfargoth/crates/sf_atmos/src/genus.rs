//! Cloud genera as a table over the type axis (CL-7, `weather/clouds.md` Design 7 "Per-weather
//! shapes"): RDR2's cloud height LUT, as data. A genus is a position on the 0 stratiform .. 1
//! cumuliform axis, four height-profile knots and multipliers on the global look; the records are
//! resampled into [`GENUS_STEPS`] + 1 entries that the v2 density reads at each sample's type
//! (`kind`, map layer A.y plus the field jitter).
//!
//! CPU twin of `genus_at` in `sf_atmos_bevy/src/shaders/cloud_common.wesl`: change both together.
//! The default table is cloudscape's three anchors (stratus, stratocumulus, cumulus) with every
//! multiplier 1, so an empty genus book renders exactly as before CL-7.

use crate::density2::cloud_profile;
use crate::forms::FormSet;

/// The table has `GENUS_STEPS + 1` entries, entry `i` at type `i / GENUS_STEPS`: 32 steps put
/// cloudscape's stratocumulus kink (0.5) on an entry, so the default table is exact.
// tunables: const (table resolution: a layout, entry 16 is the 0.5 kink)
pub const GENUS_STEPS: usize = 32;

/// One genus at a point of the type axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GenusEntry {
    /// Height-profile knots (bottom in/out, top in/out, height fractions).
    pub profile: [f32; 4],
    /// Multiplier on the global edge sharpness (the product is clamped to 0..1 where used).
    pub sharpness: f32,
    /// Multiplier on the curl displacement (wispiness).
    pub wispiness: f32,
    /// Multiplier on the detail erosion.
    pub erosion: f32,
    /// Multiplier on the global top narrowing.
    pub top_narrow: f32,
    /// Multiplier on the type jitter of the weather field (cell variety).
    pub variety: f32,
    /// How far the top spreads into an anvil, 0..1 (Nubis anvil bias, [`crate::density2::anvil_exponent`]): 0 none.
    pub anvil: f32,
    /// The sculpted forms of this genus ([`crate::forms`]); none keeps the height profile.
    pub forms: FormSet,
    /// How much of the density the forms give, 0..1 (1 for a genus with forms; between genera, their blend).
    pub form_share: f32,
}

impl GenusEntry {
    /// The cloudscape profile at `kind`, every multiplier 1.
    #[must_use]
    pub fn cloudscape(kind: f32) -> Self {
        Self { profile: cloud_profile(kind), sharpness: 1.0, wispiness: 1.0, erosion: 1.0, top_narrow: 1.0, variety: 1.0, anvil: 0.0, forms: FormSet::default(), form_share: 0.0 }
    }

    fn lerp(a: &Self, b: &Self, t: f32) -> Self {
        let m = |x: f32, y: f32| x + (y - x) * t;
        Self {
            profile: std::array::from_fn(|i| m(a.profile[i], b.profile[i])),
            sharpness: m(a.sharpness, b.sharpness),
            wispiness: m(a.wispiness, b.wispiness),
            erosion: m(a.erosion, b.erosion),
            top_narrow: m(a.top_narrow, b.top_narrow),
            variety: m(a.variety, b.variety),
            anvil: m(a.anvil, b.anvil),
            // Slots can't blend: the nearer genus's forms, or the only ones there are.
            forms: if t <= 0.0 || b.forms.count == 0 || (t < 0.5 && a.forms.count > 0) { a.forms } else { b.forms },
            form_share: m(a.form_share, b.form_share),
        }
    }
}

/// The resampled genus table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GenusTable {
    pub entries: [GenusEntry; GENUS_STEPS + 1],
}

impl Default for GenusTable {
    fn default() -> Self {
        #[allow(clippy::cast_precision_loss)]
        Self { entries: std::array::from_fn(|i| GenusEntry::cloudscape(i as f32 / GENUS_STEPS as f32)) }
    }
}

impl GenusTable {
    /// The table of genera given as `(position, entry)`, in any order: piecewise linear between
    /// them, constant beyond the first and last. No genera: the default table.
    #[must_use]
    pub fn resample(genera: &[(f32, GenusEntry)]) -> Self {
        if genera.is_empty() {
            return Self::default();
        }
        let mut sorted: Vec<(f32, GenusEntry)> = genera.iter().map(|(p, e)| (p.clamp(0.0, 1.0), *e)).collect();
        sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
        #[allow(clippy::cast_precision_loss)]
        let entries = std::array::from_fn(|i| {
            let x = i as f32 / GENUS_STEPS as f32;
            let above = sorted.partition_point(|(p, _)| *p <= x);
            if above == 0 {
                return sorted[0].1;
            }
            if above == sorted.len() {
                return sorted[above - 1].1;
            }
            let ((p0, a), (p1, b)) = (&sorted[above - 1], &sorted[above]);
            GenusEntry::lerp(a, b, (x - p0) / (p1 - p0).max(1e-6))
        });
        Self { entries }
    }

    /// The genus at type `kind` (0..1): the two nearest entries blended.
    #[must_use]
    pub fn at(&self, kind: f32) -> GenusEntry {
        #[allow(clippy::cast_precision_loss)]
        let x = kind.clamp(0.0, 1.0) * GENUS_STEPS as f32;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let i = (x.floor() as usize).min(GENUS_STEPS - 1);
        #[allow(clippy::cast_precision_loss)]
        GenusEntry::lerp(&self.entries[i], &self.entries[i + 1], x - i as f32)
    }
}
