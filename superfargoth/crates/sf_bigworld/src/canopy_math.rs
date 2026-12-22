//! CPU twin of `sf_bigworld_bevy/src/shaders/canopy_math.wesl` (spec
//! `superfargoth/docs/specs/big-world-rendering.md` "T2 in the terrain", rules 1-5): the numbers the far forest is
//! drawn with, function for function. `sf_bigworld_bevy/tests/canopy_twin.rs` holds the two together on a device.

/// Share of the trees that the instanced tiers still draw at `d` metres: 1 up to `start`, 0 from `end` on (rule 5).
#[must_use]
pub fn keep(d: f32, start: f32, end: f32) -> f32 {
    let t = saturate((d - start) / (end - start).max(1e-3));
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// A tree's place in the order trees leave in, inside (0, 1), from its [`crate::Instance::seed`]: it is drawn by the
/// instanced tiers while `rank(seed) < keep(d, start, end)`, and by the ground after that. The far forest draws the share
/// `1 - keep` of a stand without knowing its trees, so ranks must be spread evenly whatever the size, species or place of
/// a tree: the mix is one-to-one, every seed has a rank of its own at an even step.
#[must_use]
pub fn rank(seed: u16) -> f32 {
    // tunables: const (a hash: these numbers and shifts are as good as many others; changing one reorders every forest)
    const MIX: [u16; 2] = [0x88b5, 0xdb2d];
    let mut h = seed;
    h = (h ^ (h >> 8)).wrapping_mul(MIX[0]);
    h = (h ^ (h >> 7)).wrapping_mul(MIX[1]);
    h ^= h >> 9;
    (f32::from(h) + 0.5) / 65_536.0
}

/// How far a tree's impostor has come in under its mesh at `d` metres, in sixteenths of its pixels less than all: -16 not at
/// all, 0 whole. The mesh stands up to `mesh_end` and may lag the camera by `lag` metres, so the impostor is whole from
/// `lag` before that end; it comes in over the last `band` (a share) before. `mesh_end` 0: no mesh, always whole.
#[must_use]
pub fn fade_in_level(d: f32, mesh_end: f32, band: f32, lag: f32) -> i32 {
    let whole = (mesh_end - lag).max(0.0);
    if d >= whole {
        return 0;
    }
    let start = whole * (1.0 - band);
    if d < start {
        return -16;
    }
    #[allow(clippy::cast_possible_truncation, reason = "0..=16")]
    let missing = (16.0 * (1.0 - saturate((d - start) / (whole - start).max(1e-3)))).round_ties_even() as i32;
    -missing
}

/// How much of clipmap level `level` a sample `spacing` metres wide wants: a level whose cells are finer than the
/// sample would shimmer, so it fades out as the sample grows from its cell to twice that. The coarsest always counts.
#[must_use]
pub fn footprint_weight(level: u32, levels: u32, spacing: f32, finest_texel: f32) -> f32 {
    if level + 1 >= levels {
        return 1.0;
    }
    #[allow(clippy::cast_precision_loss, reason = "a few levels")]
    let l = level as f32;
    saturate(l + 1.0 - (spacing / finest_texel).max(1e-6).log2())
}

/// 1 inside a level's window, down to 0 over `band` metres at its `reach` (`away`: the longer of the camera's
/// distances along x and z).
#[must_use]
pub fn edge_weight(away: f32, reach: f32, band: f32) -> f32 {
    saturate((reach - away) / band.max(1e-3))
}

/// Optical depth of the crowns over a point of `cover`: `-ln(1 - cover)`.
#[must_use]
pub fn tau(cover: f32) -> f32 {
    -(1.0 - cover.clamp(0.0, 0.9999)).ln()
}

/// Cover drawn for a view `cos_view` off the ground's normal (rule 1): a slanted ray meets the crowns' sides too
/// (`rho`: their side over their top area). `keep`: the share other tiers draw.
#[must_use]
pub fn view_cover(tau: f32, rho: f32, cos_view: f32, keep: f32) -> f32 {
    let c = cos_view.clamp(0.02, 1.0);
    let tan2 = (1.0 - c * c) / (c * c);
    1.0 - (-tau * (1.0 + rho * rho * tan2).sqrt() * (1.0 - keep)).exp()
}

/// Crown share of a pixel (rule 2): `height`, uniform over 0..1, against `cover`. The soft edge is symmetric and never
/// wider than the cover allows, so the mean over a stand stays the cover. A crown of 1 pixel and less is the cover.
#[must_use]
pub fn mask(height: f32, cover: f32, crown_px: f32) -> f32 {
    let width = (2.0 / crown_px.max(1e-3)).min(2.0 * cover.min(1.0 - cover));
    let edge = saturate((height - (1.0 - cover)) / width.max(1e-4) + 0.5);
    cover + (edge - cover) * crown_weight(crown_px)
}

/// 0 for a crown of 1 pixel and less, 1 from 2 pixels on.
#[must_use]
pub const fn crown_weight(crown_px: f32) -> f32 {
    saturate(crown_px - 1.0)
}

/// Light left by the crowns' own shadows (rule 3): `sun_up` the sun's height as a sine, `cos_sun_view` between the
/// directions to the sun and to the eye. With the sun behind the eye every shadow hides behind its crown (the
/// hotspot, `hotspot` radians wide).
#[must_use]
pub fn light(tau: f32, sun_up: f32, cos_sun_view: f32, strength: f32, dark_floor: f32, hotspot: f32) -> f32 {
    let hidden = (-cos_sun_view.clamp(-1.0, 1.0).acos() / hotspot.max(1e-3)).exp();
    let lit = (-strength * tau / sun_up.max(0.05) * (1.0 - hidden)).exp();
    dark_floor + (1.0 - dark_floor) * lit
}

/// Metres the ground rises by (rule 4): `cover_height` the cover times the stand's height.
#[must_use]
pub fn raise(cover_height: f32, keep: f32, scale: f32) -> f32 {
    cover_height.max(0.0) * (1.0 - keep) * scale
}

/// WGSL's `saturate`; NaN gives 0.
const fn saturate(v: f32) -> f32 {
    v.max(0.0).min(1.0)
}

#[cfg(test)]
#[allow(clippy::float_cmp, reason = "0 and 1 come out exactly")]
mod tests {
    use super::*;

    /// Straight down through all trees the drawn cover is the measured one; it only grows with the slant and with
    /// `rho`, and nothing is drawn while the other tiers draw every tree.
    #[test]
    fn view_cover_starts_at_the_measured_cover_and_closes_with_the_slant() {
        for cover in [0.05, 0.3, 0.7, 0.95] {
            let t = tau(cover);
            assert!((view_cover(t, 2.0, 1.0, 0.0) - cover).abs() < 1e-5);
            assert_eq!(view_cover(t, 2.0, 0.3, 1.0), 0.0);
            let mut last = 0.0;
            for cos in [1.0, 0.8, 0.5, 0.2, 0.05, 0.0, -1.0] {
                let c = view_cover(t, 1.0, cos, 0.0);
                assert!(c >= last && c <= 1.0 && c <= view_cover(t, 3.0, cos, 0.0) + 1e-6, "{cover} {cos}: {c}");
                last = c;
            }
        }
    }

    /// The trees another tier draws and the ones drawn here add up to the whole stand at every step of the change-over.
    #[test]
    fn the_change_over_neither_loses_nor_doubles_trees() {
        for i in 0..=20_u8 {
            let k = keep(1000.0 + 50.0 * f32::from(i), 1000.0, 2000.0);
            let (near, far) = (tau(0.6) * k, tau(view_cover(tau(0.6), 1.0, 1.0, k)));
            assert!((near + far - tau(0.6)).abs() < 1e-4, "keep {k}");
        }
        assert_eq!((keep(10.0, 1000.0, 2000.0), keep(9000.0, 1000.0, 2000.0)), (1.0, 0.0));
    }

    /// The impostor is whole before any mesh can be missing, only ever comes in with distance, and needs no mesh.
    #[test]
    fn an_impostor_is_whole_before_its_mesh_ends() {
        for (end, band, lag) in [(120.0, 0.1, 1.0), (120.0, 0.0, 0.0), (10.0, 0.5, 16.0), (300.0, 0.5, 4.0)] {
            let mut last = -16;
            for d in 0..1200_u16 {
                let d = 0.25 * f32::from(d);
                let level = fade_in_level(d, end, band, lag);
                assert!((last..=0).contains(&level) && (d < end - lag || level == 0), "{end} {band} {lag} at {d}: {level}");
                assert!(d >= (end - lag) * (1.0 - band) || level == -16, "{end} {band} {lag} at {d}: {level}");
                last = level;
            }
            assert_eq!(last, 0);
        }
        assert_eq!(fade_in_level(0.0, 0.0, 0.1, 1.0), 0);
    }

    /// Every seed has its own rank at an even step inside (0, 1), and seeds that are close, regular or share their low
    /// or high bits thin out as evenly as random ones.
    #[test]
    fn ranks_are_even_for_any_family_of_seeds() {
        let mut all: Vec<f32> = (0..=u16::MAX).map(rank).collect();
        all.sort_by(f32::total_cmp);
        assert!(all.iter().zip(0..=u16::MAX).all(|(r, i)| *r == (f32::from(i) + 0.5) / 65_536.0));
        assert!(all[0] > keep(9000.0, 1000.0, 2000.0) && all[65_535] < keep(10.0, 1000.0, 2000.0));
        for (step, first) in [(1_u16, 0_u16), (1, 40_000), (2, 1), (16, 3), (64, 0), (255, 9), (256, 77)] {
            let count = 256_u16;
            for share in [0.1, 0.25, 0.5, 0.75, 0.9] {
                let kept = (0..count).filter(|i| rank(first.wrapping_add(i.wrapping_mul(step))) < share).count();
                #[allow(clippy::cast_precision_loss, reason = "a few hundred")]
                let off = kept as f32 / f32::from(count) - share;
                // Four standard deviations of 256 random trees.
                assert!(off.abs() < 4.0 * (share * (1.0 - share) / f32::from(count)).sqrt(), "step {step}: {share} {off}");
            }
        }
    }

    /// The trees with `rank < keep` are the share of the crown area the far forest leaves out, in a real stand and for
    /// each species on its own; a tree that has left does not come back farther out.
    #[test]
    fn the_trees_that_stay_and_the_ground_add_up() {
        use crate::{InstanceSource, SyntheticForest, TileKey};
        let wood = SyntheticForest { seed: 5, density_per_ha: 400.0, species_count: 2, scale: [0.7, 1.3], relief_m: 0.0, relief_wavelength_m: 0.0 };
        let mut trees = Vec::new();
        for x in 0..8 {
            wood.tile(TileKey::new(x, -3), 256.0, &mut trees);
        }
        for species in 0..2 {
            let area = |share: f32| -> f32 {
                trees.iter().filter(|t| t.species == species && rank(t.seed) < share).map(|t| t.scale * t.scale).sum()
            };
            let mut last = 1.0;
            for d in [1000.0, 1200.0, 1400.0, 1500.0, 1700.0, 1900.0, 2000.0] {
                let k = keep(d, 1000.0, 2000.0);
                assert!((area(k) / area(1.0) - k).abs() < 0.02 && k <= last, "species {species} at {d} m: {k}");
                last = k;
            }
        }
    }

    /// Shadows only darken, not below the floor, less with the sun behind the eye.
    #[test]
    fn light_stays_between_the_floor_and_one() {
        for sun_up in [-0.2, 0.0, 0.1, 0.5, 1.0] {
            for cos in [-1.0, 0.0, 0.7, 1.0] {
                let l = light(tau(0.8), sun_up, cos, 0.5, 0.35, 0.2);
                assert!((0.35..=1.0).contains(&l), "{sun_up} {cos}: {l}");
            }
            assert!((light(tau(0.8), sun_up, 1.0, 0.5, 0.35, 0.2) - 1.0).abs() < 1e-6, "no shadow is seen from the sun");
        }
    }
}
