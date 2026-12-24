//! Species with several models (spec `superfargoth/docs/specs/big-world-rendering.md` "Species and assets"): every model of
//! every species is a **kind** of its own, and an [`Instance::species`](crate::Instance::species) of a forest names the
//! kind. So all tiers show one tree as the same variant without knowing of variants.

use crate::hash::Stream;
use crate::{Instance, InstanceSource, TileKey};

/// The kinds of a list of species.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Variants {
    /// Per species: its first kind and its models' weights.
    species: Vec<(u16, Vec<f32>)>,
    /// Per kind: its species and which of its models; `None` for a species without models.
    kinds: Vec<(usize, Option<usize>)>,
}

impl Variants {
    /// Per species the weights of its models, none for a species without; `None` when they are more than 65535 kinds.
    #[must_use]
    pub fn new(weights: impl IntoIterator<Item = Vec<f32>>) -> Option<Self> {
        let mut out = Self::default();
        for (s, weights) in weights.into_iter().enumerate() {
            let first = u16::try_from(out.kinds.len()).ok()?;
            if weights.is_empty() {
                out.kinds.push((s, None));
            }
            out.kinds.extend((0..weights.len()).map(|m| (s, Some(m))));
            out.species.push((first, weights));
        }
        (out.kinds.len() <= usize::from(u16::MAX)).then_some(out)
    }

    /// By kind: its species and which of its models.
    #[must_use]
    pub fn kinds(&self) -> &[(usize, Option<usize>)] {
        &self.kinds
    }

    /// The kind of a tree of `species` with the seed `seed`: always the same for the same tree, by the models' weights, and
    /// independent of the order trees leave in ([`crate::canopy_math::rank`]), which comes from the seed too. An unknown
    /// species stays unknown.
    #[must_use]
    pub fn kind(&self, species: u16, seed: u16) -> u16 {
        // tunables: const (hash domain: a draw of its own)
        const VARIANT: u64 = 0x7661_7269_616e_7400; // "variant"
        let Some((first, weights)) = self.species.get(usize::from(species)) else { return u16::MAX };
        if weights.len() < 2 {
            return *first;
        }
        let mut left = Stream::new(VARIANT ^ u64::from(seed)).unit() * weights.iter().sum::<f32>();
        let hit = weights.iter().position(|w| {
            left -= w;
            left < 0.0
        });
        #[allow(clippy::cast_possible_truncation, reason = "`new` checked the count")]
        let hit = hit.unwrap_or(weights.len() - 1) as u16;
        first + hit
    }
}

/// `source`, whose instances name their species, with instances that name their kind.
#[derive(Clone, Debug)]
pub struct Varied<S> {
    pub source: S,
    pub variants: Variants,
}

impl<S: InstanceSource> InstanceSource for Varied<S> {
    fn tile(&self, key: TileKey, tile_m: f32, out: &mut Vec<Instance>) {
        let first = out.len();
        self.source.tile(key, tile_m, out);
        for t in &mut out[first..] {
            t.species = self.variants.kind(t.species, t.seed);
        }
    }

    fn max_scale(&self) -> f32 {
        self.source.max_scale()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SyntheticForest;
    use crate::canopy_math::rank;

    #[test]
    fn a_tree_keeps_its_variant_and_the_weights_hold_near_and_far() {
        let v = Variants::new([vec![], vec![3.0, 1.0], vec![2.0]]).expect("few");
        assert_eq!(v.kinds(), [(0, None), (1, Some(0)), (1, Some(1)), (2, Some(0))]);
        assert!((0..=u16::MAX).all(|seed| v.kind(0, seed) == 0 && v.kind(2, seed) == 3));
        for keep in [1.0, 0.25] {
            let left: Vec<u16> = (0..=u16::MAX).filter(|s| rank(*s) < keep).map(|s| v.kind(1, s)).collect();
            #[allow(clippy::cast_precision_loss)]
            let share = left.iter().filter(|k| **k == 1).count() as f64 / left.len() as f64;
            assert!(left.iter().all(|k| [1, 2].contains(k)) && (share - 0.75).abs() < 0.02, "{share} of {keep}");
        }
        assert_eq!(v.kind(9, 1), u16::MAX);
    }

    #[test]
    fn only_the_species_change_and_none_without_models() {
        let source = SyntheticForest { seed: 5, density_per_ha: 90.0, species_count: 2, scale: [0.7, 1.3], relief_m: 9.0, relief_wavelength_m: 300.0 };
        let trees = |weights: [Vec<f32>; 2]| {
            let mut out = Vec::new();
            Varied { source, variants: Variants::new(weights).expect("few") }.tile(TileKey::new(3, -4), 256.0, &mut out);
            out
        };
        let mut plain = Vec::new();
        source.tile(TileKey::new(3, -4), 256.0, &mut plain);
        assert_eq!(trees([vec![], vec![]]), plain);
        let varied = trees([vec![1.0, 1.0], vec![]]);
        assert!([0, 1, 2].iter().all(|k| varied.iter().any(|t| t.species == *k)));
        for (v, p) in varied.iter().zip(&plain) {
            assert_eq!((Instance { species: p.species, ..*v }, v.species == 2), (*p, p.species == 1));
        }
    }
}
