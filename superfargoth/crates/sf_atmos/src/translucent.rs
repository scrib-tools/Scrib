//! The medium a translucent sees (render-order.md rule 1, BG-16): the CPU twin of the translucent
//! media volume that `sf_atmos_bevy` writes and `sf_render_order_bevy::translucent_fog`'s
//! `froxel_fog_lookup` reads.
//!
//! Blended surfaces draw after Bevy's `render_sky` (the aerial perspective) and the fog composite
//! (froxels, then the analytic layers), so each one fogs itself from a camera-frustum volume. A
//! texel holds what an opaque pixel at the slice's far boundary gets from both passes: the fog
//! column in front (froxels to their far end, the analytic height layer past it: the composite's
//! `fog_to`) over the aerial perspective behind it, `L = L_fog + T_fog L_aerial`,
//! `T = T_fog mean(T_aerial)`. In-scatter in RGB, the mean transmittance in A: Hillaire 2020
//! ("A Scalable and Production Ready Sky and Atmosphere Rendering Technique", EGSR, section 5.4,
//! the aerial perspective volume UE's Sky Atmosphere applies to opaque and translucent meshes).
//!
//! The slices continue the froxels' exponential slicing past their far end to `reach`, so the near
//! slices coincide with the froxel slices (no resampling, no step at the froxels' far end) and one
//! mapping `(near, reach, slices)` serves the whole range.

use glam::Vec3;

use crate::fog::{FogSegment, FogSettings};
use crate::froxel::FroxelSettings;

/// The volume's slicing: the froxel grid's tiles and slices, continued past `froxels.far` with the
/// same ratio per slice until `reach`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TranslucentGrid {
    /// Tiles across, down, slices (the froxels' plus the far ones).
    pub size: [u32; 3],
    /// The first slice boundary, meters (the froxels' `near`).
    pub near: f32,
    /// The last slice boundary, meters (at least the reach asked for).
    pub reach: f32,
    /// How many of the slices are the froxels'.
    pub froxel_slices: u32,
}

impl TranslucentGrid {
    /// The grid for `froxels` reaching at least `reach_m` (never short of `froxels.far`).
    #[must_use]
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn new(froxels: &FroxelSettings, reach_m: f32) -> Self {
        let n = froxels.size[2].max(1);
        let step = (froxels.far / froxels.near).ln() / n as f32;
        let extra = if reach_m > froxels.far && step > 0.0 { ((reach_m / froxels.far).ln() / step - 1e-4).ceil().max(0.0) as u32 } else { 0 };
        let total = n + extra;
        Self { size: [froxels.size[0], froxels.size[1], total], near: froxels.near, reach: froxels.near * (step * total as f32).exp(), froxel_slices: n }
    }

    /// The lookup params the shaders take: (near, reach, slices, 1 when written this frame else 0).
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn params(&self, written: bool) -> [f32; 4] {
        [self.near, self.reach, self.size[2] as f32, f32::from(u8::from(written))]
    }

    /// Distance of slice coordinate `z` (0..1) along the view ray.
    #[must_use]
    pub fn slice_distance(&self, z: f32) -> f32 {
        self.near * (self.reach / self.near).powf(z)
    }

    /// The far boundary of slice `s`, meters: the distance texel `s` holds the medium to.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn boundary(&self, s: u32) -> f32 {
        self.slice_distance((s + 1) as f32 / self.size[2] as f32)
    }
}

/// The mean of an RGB transmittance (Bevy's `render_sky` without dual-source blending; Hillaire 2020 5.4).
#[must_use]
pub fn mean_transmittance(t: Vec3) -> f32 {
    (t.x + t.y + t.z) / 3.0
}

/// The fog column from the camera to `dist` (twin of `froxel_common.wesl` `fog_column`, the
/// composite's `fog_to`): `front` is the froxels' fog to `start = min(dist, far)` (clear and 0 while
/// they are off), then the analytic layers over the rest, the banks scaled by `bank_modulation`,
/// lit by `src` (albedo x lights x exposure). `h_cam` is the camera's altitude, `mu` the ray's
/// vertical cosine.
#[must_use]
#[allow(clippy::too_many_arguments)] // the shader function's inputs
pub fn fog_column(front: FogSegment, start: f32, settings: &FogSettings, h_cam: f32, mu: f32, bank_modulation: f32, src: Vec3, dist: f32) -> FogSegment {
    let d = (dist - start).max(0.0);
    let tau = settings.height_depth(h_cam, mu, start, d) + settings.banks.layer.optical_depth(h_cam + mu * start, mu, d) * bank_modulation;
    let t = (-tau).exp();
    let far_light = if t < 0.9999 { src * (1.0 - t) } else { Vec3::ZERO };
    FogSegment { light: front.light + front.transmittance * far_light, transmittance: front.transmittance * t }
}

/// The view medium in front of a translucent: the fog column `fog` over the aerial perspective
/// behind it (`render_sky` applies the aerial term first, the composite the fog over it).
#[must_use]
pub fn view_medium(fog: FogSegment, aerial_light: Vec3, aerial_transmittance: Vec3) -> FogSegment {
    FogSegment { light: fog.light + fog.transmittance * aerial_light, transmittance: fog.transmittance * mean_transmittance(aerial_transmittance) }
}

/// What the volume's lookup returns at distance `d` from a column of texels (twin of
/// `translucent_fog.wesl` `froxel_fog_lookup`: linear filtering in the slice coordinate, texel `s`
/// at the far boundary of slice `s`, fading from clear inside the first slice, the last texel past
/// `reach`).
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::many_single_char_names)] // the shader's names
pub fn lookup(column: &[FogSegment], grid: &TranslucentGrid, d: f32) -> FogSegment {
    if d <= 0.0 || column.is_empty() {
        return FogSegment::CLEAR;
    }
    let n = grid.size[2] as f32;
    let c = if d > grid.near { ((d / grid.near).ln() / (grid.reach / grid.near).ln()).clamp(0.0, 1.0) * n } else { 0.0 };
    // `textureSampleLevel` at (max(c − 0.5, 0.5) / n): texel centres at i + 0.5, clamped to the edge.
    let x = (c - 0.5).max(0.5) - 0.5;
    let last = column.len() - 1;
    let i = (x.floor() as usize).min(last);
    let f = if i == last { 0.0 } else { x - i as f32 };
    let (a, b) = (column[i], column[(i + 1).min(last)]);
    let v = FogSegment { light: a.light.lerp(b.light, f), transmittance: a.transmittance + (b.transmittance - a.transmittance) * f };
    let k = c.clamp(0.0, 1.0);
    FogSegment { light: v.light * k, transmittance: 1.0 + (v.transmittance - 1.0) * k }
}

/// The inputs of one tile's column of the volume (the compute pass's per-tile values).
pub struct MediaRay<'a> {
    /// The froxels' integrated fog to a distance (≤ their far end), `None` while they are off.
    pub froxels: Option<(&'a dyn Fn(f32) -> FogSegment, f32)>,
    pub fog: Option<&'a FogSettings>,
    pub h_cam: f32,
    pub mu: f32,
    pub src: Vec3,
    /// The aerial perspective to a distance: (in-scatter, pre-exposed; RGB transmittance).
    pub aerial: &'a dyn Fn(f32) -> (Vec3, Vec3),
    /// `sky.translucent_fog.far_media`: off, the froxels alone (the A/B arm).
    pub far_media: bool,
}

/// Texel `s` of a tile's column (twin of `translucent_media.wesl` `media`): the medium to the slice's
/// far boundary. Ground-fog banks are not in it (no bank march at this point of the frame: a
/// named limit), so the modulation is 0.
#[must_use]
pub fn media_texel(grid: &TranslucentGrid, ray: &MediaRay<'_>, s: u32) -> FogSegment {
    let d = grid.boundary(s);
    let (front, start) = match ray.froxels {
        Some((froxel, far)) => (froxel(d.min(far)), d.min(far)),
        None => (FogSegment::CLEAR, 0.0),
    };
    if !ray.far_media {
        return front;
    }
    let fog = ray.fog.map_or(front, |f| fog_column(front, start, f, ray.h_cam, ray.mu, 0.0, ray.src, d));
    let (light, t) = (ray.aerial)(d);
    view_medium(fog, light, t)
}

#[cfg(test)]
#[allow(clippy::float_cmp, clippy::cast_precision_loss, clippy::many_single_char_names)]
mod tests {
    use super::*;
    use crate::fog::FogLayer;

    fn close(a: FogSegment, b: FogSegment, tol: f32) -> bool {
        let rel = |x: f32, y: f32| (x - y).abs() <= tol * x.abs().max(y.abs()).max(1e-3);
        rel(a.transmittance, b.transmittance) && rel(a.light.x, b.light.x) && rel(a.light.y, b.light.y) && rel(a.light.z, b.light.z)
    }

    fn froxel_fog(d: f32) -> FogSegment {
        let t = (-d * 4e-4).exp();
        FogSegment { light: Vec3::new(0.8, 0.9, 1.0) * (1.0 - t), transmittance: t }
    }

    fn aerial(d: f32) -> (Vec3, Vec3) {
        let t = Vec3::new((-d * 2e-5).exp(), (-d * 3e-5).exp(), (-d * 5e-5).exp());
        (Vec3::new(0.3, 0.4, 0.6) * (Vec3::ONE - t), t)
    }

    fn fog() -> FogSettings {
        FogSettings { height: FogLayer { density: 2e-4, falloff: 300.0, base: 0.0 }, ..FogSettings::default() }
    }

    fn column(grid: &TranslucentGrid, ray: &MediaRay<'_>) -> Vec<FogSegment> {
        (0..grid.size[2]).map(|s| media_texel(grid, ray, s)).collect()
    }

    /// The near slices are the froxel slices, the far ones continue their ratio to at least the reach.
    #[test]
    fn grid_continues_the_froxel_slices() {
        for f in [FroxelSettings::medium(), FroxelSettings::high(), FroxelSettings::ultra()] {
            let g = TranslucentGrid::new(&f, 32_000.0);
            assert_eq!(g.froxel_slices, f.size[2]);
            for k in 1..=f.size[2] {
                let (a, b) = (g.boundary(k - 1), f.slice_distance(k as f32 / f.size[2] as f32));
                assert!((a - b).abs() <= 1e-4 * b, "{k}: {a} vs {b}");
            }
            assert!(g.reach >= 32_000.0 * 0.9999 && g.boundary(g.size[2] - 2) < 32_000.0, "{g:?}");
            assert_eq!(g.params(true), [f.near, g.reach, g.size[2] as f32, 1.0]);
            let short = TranslucentGrid::new(&f, f.far * 0.5);
            assert_eq!((short.size[2], (short.reach - f.far).abs() < 1e-2 * f.far), (f.size[2], true));
        }
        assert_eq!(TranslucentGrid::new(&FroxelSettings::high(), 32_000.0).size, [160, 90, 107]);
    }

    /// Past the froxels a texel is the froxels' far fog, then the analytic layer to its distance, over
    /// the aerial term; the lookup returns it at the slice boundary.
    #[test]
    fn far_range_is_froxel_far_then_layers_then_aerial() {
        let f = FroxelSettings::high();
        let grid = TranslucentGrid::new(&f, 32_000.0);
        let settings = fog();
        let src = Vec3::new(2.0, 2.1, 2.3);
        let ray = MediaRay { froxels: Some((&froxel_fog, f.far)), fog: Some(&settings), h_cam: 120.0, mu: 0.02, src, aerial: &aerial, far_media: true };
        let col = column(&grid, &ray);
        for s in [grid.froxel_slices, grid.froxel_slices + 10, grid.size[2] - 1] {
            let d = grid.boundary(s);
            let layers = fog_column(froxel_fog(f.far), f.far, &settings, 120.0, 0.02, 0.0, src, d);
            let (l, t) = aerial(d);
            let want = view_medium(layers, l, t);
            assert!(close(col[s as usize], want, 1e-5), "texel {s}");
            assert!(close(lookup(&col, &grid, d), want, 2e-3), "lookup at {d}");
        }
        // Inside the froxels: their fog over the aerial term.
        let d = grid.boundary(20);
        let (l, t) = aerial(d);
        assert!(close(lookup(&col, &grid, d), view_medium(froxel_fog(d), l, t), 2e-3));
    }

    /// The froxels' far end is a slice boundary like any other: no step there.
    #[test]
    fn no_step_at_the_froxel_far() {
        let f = FroxelSettings::high();
        let grid = TranslucentGrid::new(&f, 32_000.0);
        let settings = fog();
        let ray = MediaRay { froxels: Some((&froxel_fog, f.far)), fog: Some(&settings), h_cam: 50.0, mu: 0.0, src: Vec3::splat(2.0), aerial: &aerial, far_media: true };
        let col = column(&grid, &ray);
        let (a, b) = (lookup(&col, &grid, f.far * 0.999), lookup(&col, &grid, f.far * 1.001));
        assert!(close(a, b, 2e-3), "{a:?} vs {b:?}");
    }

    /// With the froxels off the volume still holds the analytic layers and the aerial term; with no
    /// fog at all, the aerial term alone.
    #[test]
    fn froxels_off_still_fogs() {
        let f = FroxelSettings::high();
        let grid = TranslucentGrid::new(&f, 32_000.0);
        let settings = fog();
        let mut ray = MediaRay { froxels: None, fog: Some(&settings), h_cam: 50.0, mu: 0.0, src: Vec3::splat(2.0), aerial: &aerial, far_media: true };
        let v = lookup(&column(&grid, &ray), &grid, 2_000.0);
        // σ ≈ 2e-4 e^(−50/300) ≈ 1.7e-4 /m over 2 km: T_fog ≈ 0.71, × the aerial mean ≈ 0.95.
        assert!(v.transmittance < 0.75 && v.light.x > 0.1, "{v:?}");
        ray.fog = None;
        let col = column(&grid, &ray);
        let d = grid.boundary(60);
        let (l, t) = aerial(d);
        assert!(close(col[60], FogSegment { light: l, transmittance: mean_transmittance(t) }, 1e-6));
    }

    /// The A/B arm (`far_media` off) holds the froxels alone, clamped at their far end; past `reach`
    /// the lookup holds the last slice.
    #[test]
    fn far_media_off_is_the_froxels_alone() {
        let f = FroxelSettings::high();
        let grid = TranslucentGrid::new(&f, 32_000.0);
        let ray = MediaRay { froxels: Some((&froxel_fog, f.far)), fog: None, h_cam: 50.0, mu: 0.0, src: Vec3::ZERO, aerial: &aerial, far_media: false };
        let col = column(&grid, &ray);
        assert!(close(lookup(&col, &grid, 5_000.0), froxel_fog(f.far), 1e-4));
        assert_eq!(lookup(&col, &grid, 1e6), col[col.len() - 1]);
        assert_eq!(lookup(&col, &grid, 0.0), FogSegment::CLEAR);
    }
}
