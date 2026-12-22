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

use crate::valley_fog::{self, FogMapTexel};
use crate::far_weather::{self, FarGrid, FarRay};
use crate::fog::{FogSegment, FogSettings, compose_fog_split};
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

impl TranslucentGrid {
    /// How many slices the media pass writes for a tile whose furthest solid pixel is `end` meters away
    /// (`translucent_media.wesl`: it stops once a slice reached `end`): enough for every [`lookup`] up to `end`.
    #[must_use]
    pub fn slices_to(&self, end: f32) -> u32 {
        (0..self.size[2]).find(|s| self.boundary(*s) >= end).map_or(self.size[2], |s| s + 1)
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
/// vertical cosine, `valley` the valley fog's optical depth between `start` and `dist`.
#[must_use]
#[allow(clippy::too_many_arguments)] // the shader function's inputs
pub fn fog_column(front: FogSegment, start: f32, settings: &FogSettings, h_cam: f32, mu: f32, bank_modulation: f32, src: Vec3, valley: f32, dist: f32) -> FogSegment {
    let d = (dist - start).max(0.0);
    let tau = settings.height_depth(h_cam, mu, start, d) + settings.banks.layer.optical_depth(h_cam + mu * start, mu, d) * bank_modulation + valley;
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
    /// The ground-fog bank mask (0..1) at a distance along the ray ([`crate::FogBanks::mask`]).
    pub bank: &'a dyn Fn(f32) -> f32,
    /// The resolved clouds across the tile and their reach.
    pub clouds: &'a [CloudTap],
    pub clouds_far: f32,
    /// The far weather along the ray (rain curtains, fog by location): its volume's slices and medium.
    pub far: Option<(FarGrid, &'a FarRay<'a>)>,
    /// The fog map under the ray at a distance along it ([`crate::valley_fog`]).
    pub valley: Option<&'a dyn Fn(f32) -> FogMapTexel>,
}

/// The valley fog volume of the twins: the shader's slices and segments, half the fog map's extent.
const VALLEY: (usize, usize, f32) = (64, 2, 8_192.0); // tunables: const (twin of `sf_atmos_bevy::fog_map`)

impl MediaRay<'_> {
    /// The valley fog's optical depths as the volume holds them.
    #[must_use]
    pub fn valley_volume(&self) -> Vec<f32> {
        let (slices, steps, reach) = VALLEY;
        self.valley.map_or_else(Vec::new, |at| valley_fog::column(self.h_cam, self.mu, reach, slices, steps, at))
    }

    /// Its optical depth to `d`, read from the volume (`valley_fog.wesl` `valley_read`).
    #[must_use]
    pub fn valley_read(volume: &[f32], d: f32) -> f32 {
        if volume.is_empty() { 0.0 } else { valley_fog::read(volume, VALLEY.2, d) }
    }
}

/// A resolved cloud texel: premultiplied light, transmittance, mean distance, and the depth that cut
/// its ray (`clouds_far`: open).
#[derive(Clone, Copy, Debug)]
pub struct CloudTap {
    pub light: Vec3,
    pub transmittance: f32,
    pub distance: f32,
    pub cut: f32,
}

/// The clouds nearer than `d`: (light, transmittance, distance ≤ `d`). Twin of
/// `translucent_media.wesl` `clouds_before`.
#[must_use]
pub fn clouds_before(taps: &[CloudTap], clouds_far: f32, d: f32) -> (Vec3, f32, f32) {
    let (mut light, mut tr, mut total, mut dist, mut seen) = (Vec3::ZERO, 0.0, 0.0, 0.0, 0.0);
    for t in taps {
        let w = if t.cut * 1.1 + 5.0 >= d.min(clouds_far) { 1.0 } else { 1e-4 };
        let (l, a) = if t.distance > d * 1.02 + 10.0 { (Vec3::ZERO, 1.0) } else { (t.light, t.transmittance) };
        light += l * w;
        tr += a * w;
        total += w;
        dist += t.distance * w * (1.0 - a);
        seen += w * (1.0 - a);
    }
    if total <= 0.0 {
        return (Vec3::ZERO, 1.0, d);
    }
    (light / total, tr / total, if seen / total > 1e-4 { (dist / seen).min(d) } else { d })
}

/// What every slice of a column shares of [`clouds_before`] (twin of `translucent_media.wesl` `CloudColumn`).
#[derive(Clone, Copy, Debug)]
pub struct CloudColumn {
    nearest: f32,
    farthest: f32,
    cut: f32,
    light: Vec3,
    transmittance: f32,
    dist: f32,
    opacity: f32,
}

impl CloudColumn {
    /// The sums of `taps` (at least one).
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn new(taps: &[CloudTap]) -> Self {
        let n = taps.len().max(1) as f32;
        // A clear tap adds the same whatever its distance.
        let clouds = || taps.iter().filter(|t| t.transmittance < 1.0 || t.light != Vec3::ZERO).map(|t| t.distance);
        let seen: f32 = taps.iter().map(|t| 1.0 - t.transmittance).sum();
        Self {
            nearest: clouds().fold(1e30, f32::min),
            farthest: clouds().fold(0.0, f32::max),
            cut: taps.iter().map(|t| t.cut).fold(1e30, f32::min),
            light: taps.iter().map(|t| t.light).sum::<Vec3>() / n,
            transmittance: taps.iter().map(|t| t.transmittance).sum::<f32>() / n,
            dist: taps.iter().map(|t| t.distance * (1.0 - t.transmittance)).sum::<f32>() / seen.max(1e-12),
            opacity: seen / n,
        }
    }

    /// [`clouds_before`] where every tap agrees (`d` in front of every cloud, or behind every one with no
    /// tap cut short of it); `None`: the sum over the taps is needed.
    #[must_use]
    pub fn at(&self, clouds_far: f32, d: f32) -> Option<(Vec3, f32, f32)> {
        let edge = d * 1.02 + 10.0;
        if self.nearest > edge {
            return Some((Vec3::ZERO, 1.0, d));
        }
        (self.farthest <= edge && self.cut * 1.1 + 5.0 >= d.min(clouds_far)).then(|| (self.light, self.transmittance, if self.opacity > 1e-4 { self.dist.min(d) } else { d }))
    }
}

/// The bank march one slice further over `[a, b]`: (plain, noisy, optical depth). Twin of
/// `translucent_media.wesl` `bank_step`.
#[must_use]
pub fn bank_step(sums: Vec3, fog: &FogSettings, mask: &dyn Fn(f32) -> f32, (h_cam, mu): (f32, f32), (a, b): (f32, f32)) -> Vec3 {
    let tau = fog.banks.layer.optical_depth(h_cam + mu * a, mu, b - a);
    if tau <= 1e-7 {
        return sums;
    }
    let (m, w) = (mask(f32::midpoint(a, b)), tau * (-sums.z).exp());
    sums + Vec3::new(w, w * m, tau * m)
}

/// The share of the bank layer the noise lets through, from [`bank_step`]'s sums.
#[must_use]
pub fn bank_ratio(sums: Vec3) -> f32 {
    if sums.x > 1e-7 { sums.y / sums.x } else { 1.0 }
}

/// Texel `s` of a tile's column (twin of `translucent_media.wesl` `media`): the medium to the slice's
/// far boundary, with the banks marched to it and the clouds nearer than it.
#[must_use]
pub fn media_texel(grid: &TranslucentGrid, ray: &MediaRay<'_>, s: u32) -> FogSegment {
    let d = grid.boundary(s);
    if !ray.far_media {
        return ray.froxels.map_or(FogSegment::CLEAR, |(froxel, far)| froxel(d.min(far)));
    }
    let (cloud, cloud_t, tc) = clouds_before(ray.clouds, ray.clouds_far, d);
    let mut ratio = 1.0;
    if let Some(f) = ray.fog {
        let ends = |s: u32| (if s == 0 { 0.0 } else { grid.boundary(s - 1).min(f.far) }, grid.boundary(s).min(f.far));
        ratio = bank_ratio((0..=s).fold(Vec3::ZERO, |sums, s| bank_step(sums, f, ray.bank, (ray.h_cam, ray.mu), ends(s))));
    }
    let low = ray.valley_volume();
    let to = |d: f32| {
        let (front, start) = ray.froxels.map_or((FogSegment::CLEAR, 0.0), |(froxel, far)| (froxel(d.min(far)), d.min(far)));
        let valley = (MediaRay::valley_read(&low, d) - MediaRay::valley_read(&low, start)).max(0.0);
        ray.fog.map_or(front, |f| fog_column(front, start, f, ray.h_cam, ray.mu, ratio, ray.src, valley, d))
    };
    // `medium_to`: the far weather read at the texel's own distance, and at the cloud's.
    let column = ray.far.map(|(g, r)| (g, far_weather::march(&g, r)));
    let medium = |d: f32| column.as_ref().map_or_else(|| to(d), |(g, c)| far_weather::in_fog(&far_weather::read(c, g, d), &to, d, 1.0, true));
    let (light, transmittance) = compose_fog_split(cloud, cloud_t, medium(d), medium(tc));
    let fog = FogSegment { light, transmittance };
    let (light, t) = (ray.aerial)(d);
    view_medium(fog, light, t)
}

/// What the composite gives an opaque pixel at `d` along `ray`: the reference the blended surfaces are
/// held to (`blended_and_solid_get_the_same_medium` here, and a game's own weathers). The trace's bank
/// ratio to that depth (16 quadratic steps, its jitter averaged as the history does), the clouds in
/// front, the haze behind.
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::many_single_char_names)] // small counters; the shader's names
pub fn solid_medium(ray: &MediaRay<'_>, f: &FogSettings, d: f32) -> FogSegment {
    let end = d.min(f.far);
    let ratio = (0..32).map(|j| {
        let mut sums = Vec3::ZERO;
        for i in 0..16 {
            let (i, jitter) = (i as f32, (j as f32 + 0.5) / 32.0);
            let t = end * ((i + jitter) / 16.0).powi(2);
            let tau = f.banks.layer.density_at(ray.h_cam + ray.mu * t) * end * (2.0 * i + 1.0) / 256.0;
            let (w, mask) = (tau * (-sums.z).exp(), (ray.bank)(t));
            sums += Vec3::new(w, w * mask, tau * mask);
        }
        bank_ratio(sums)
    }).sum::<f32>() / 32.0;
    let to = |d: f32| {
        let (front, start) = ray.froxels.map_or((FogSegment::CLEAR, 0.0), |(froxel, far)| (froxel(d.min(far)), d.min(far)));
        // The valley fog marched finely over the rest, not read from the volume.
        let valley = ray.valley.map_or(0.0, |at| {
            let step = (d.min(VALLEY.2) - start).max(0.0) / 512.0;
            (0..512).map(|i| {
                let t = start + step * (i as f32 + 0.5);
                at(t).density_at(ray.h_cam + ray.mu * t) * step
            }).sum()
        });
        fog_column(front, start, f, ray.h_cam, ray.mu, ratio, ray.src, valley, d)
    };
    let (cloud, cloud_t, tc) = clouds_before(ray.clouds, ray.clouds_far, d);
    // The far weather marched finely straight to the distance, not read from the volume.
    let medium = |d: f32| {
        let Some((g, r)) = ray.far else { return to(d) };
        let exact = FarGrid { slices: 128, reach: d.clamp(crate::storm::STORM_T0 + 1.0, g.reach) };
        far_weather::in_fog(&far_weather::march(&exact, r)[127], &to, d, 1.0, true)
    };
    let (light, transmittance) = compose_fog_split(cloud, cloud_t, medium(d), medium(tc));
    let (l, t) = (ray.aerial)(d);
    view_medium(FogSegment { light, transmittance }, l, t)
}

/// The largest difference (transmittance, or light with `src` at 1) between a blended surface, which
/// reads the volume filled from `blended`, and a solid one on `solid`'s ray, over `distances`: (error,
/// the distance it is at).
#[must_use]
pub fn worst_difference(grid: &TranslucentGrid, blended: &MediaRay<'_>, solid: (&MediaRay<'_>, &FogSettings), distances: &[f32]) -> (f32, f32) {
    let column: Vec<FogSegment> = (0..grid.size[2]).map(|s| media_texel(grid, blended, s)).collect();
    distances.iter().fold((0.0, 0.0), |worst, &d| {
        let (a, b) = (lookup(&column, grid, d), solid_medium(solid.0, solid.1, d));
        let e = (a.transmittance - b.transmittance).abs().max((a.light - b.light).abs().max_element());
        if e > worst.0 { (e, d) } else { worst }
    })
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

    /// The column's shortcut is the sum over the taps wherever it answers, and it answers in front of and
    /// behind the clouds (BG-357).
    #[test]
    fn a_cloud_column_answers_as_the_sum_over_its_taps() {
        let tap = |cover: f32, distance: f32, cut: f32| CloudTap { light: Vec3::new(0.5, 0.6, 0.7) * cover, transmittance: 1.0 - cover, distance, cut };
        let columns = [
            vec![tap(0.8, 2_000.0, 3e4), tap(0.3, 2_600.0, 3e4), tap(0.0, 3e4, 3e4)],
            vec![tap(0.8, 2_000.0, 900.0), tap(0.3, 2_600.0, 3e4)],
            vec![tap(0.0, 3e4, 3e4); 4],
        ];
        for (n, taps) in columns.iter().enumerate() {
            let column = CloudColumn::new(taps);
            let mut answered = [false; 2];
            for i in 0..100 {
                let d = 0.5 * 1.12_f32.powi(i);
                let Some((l, t, z)) = column.at(3e4, d) else { continue };
                let (l1, t1, z1) = clouds_before(taps, 3e4, d);
                assert!((l - l1).abs().max_element() < 1e-5 && (t - t1).abs() < 1e-5 && (z - z1).abs() <= 1e-3 * z1.max(1.0), "column {n} at {d} m: {l} {t} {z}, the sum {l1} {t1} {z1}");
                answered[usize::from(d > 5_000.0)] = true;
            }
            assert_eq!(answered, [true, n != 1], "column {n} answers near and far (a cut tap needs the sum)");
        }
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
    /// BG-357 (`sky.translucent_fog.depth_cut`): the slices past the furthest solid pixel hold anything, and no
    /// lookup in front of it sees them.
    #[test]
    fn a_column_cut_at_the_scene_depth_answers_every_lookup_before_it() {
        let grid = TranslucentGrid::new(&FroxelSettings::high(), 32_000.0);
        let whole: Vec<FogSegment> = (0..grid.size[2]).map(|s| froxel_fog(grid.boundary(s).min(300.0))).collect();
        for end in [0.2, 1.0, 7.3, 60.0, 384.0, 5_000.0, 31_999.0, 1e30] {
            let kept = grid.slices_to(end) as usize;
            let mut cut = whole.clone();
            cut[kept..].fill(FogSegment { light: Vec3::splat(1e9), transmittance: 0.0 });
            for i in 0..=200_u8 {
                let d = end.min(40_000.0) * f32::from(i) / 200.0;
                assert!(close(lookup(&cut, &grid, d), lookup(&whole, &grid, d), 0.0), "end {end}, d {d}, kept {kept}");
            }
        }
        assert!(grid.slices_to(100.0) < grid.size[2] / 2, "a street needs under half the slices");
    }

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
        let ray = MediaRay { froxels: Some((&froxel_fog, f.far)), fog: Some(&settings), h_cam: 120.0, mu: 0.02, src, aerial: &aerial, far_media: true, bank: &|_| 1.0, clouds: &[], clouds_far: 3e4, far: None, valley: None };
        let col = column(&grid, &ray);
        for s in [grid.froxel_slices, grid.froxel_slices + 10, grid.size[2] - 1] {
            let d = grid.boundary(s);
            let layers = fog_column(froxel_fog(f.far), f.far, &settings, 120.0, 0.02, 0.0, src, 0.0, d);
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
        let ray = MediaRay { froxels: Some((&froxel_fog, f.far)), fog: Some(&settings), h_cam: 50.0, mu: 0.0, src: Vec3::splat(2.0), aerial: &aerial, far_media: true, bank: &|_| 1.0, clouds: &[], clouds_far: 3e4, far: None, valley: None };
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
        let mut ray = MediaRay { froxels: None, fog: Some(&settings), h_cam: 50.0, mu: 0.0, src: Vec3::splat(2.0), aerial: &aerial, far_media: true, bank: &|_| 1.0, clouds: &[], clouds_far: 3e4, far: None, valley: None };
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
        let ray = MediaRay { froxels: Some((&froxel_fog, f.far)), fog: None, h_cam: 50.0, mu: 0.0, src: Vec3::ZERO, aerial: &aerial, far_media: false, bank: &|_| 1.0, clouds: &[], clouds_far: 3e4, far: None, valley: None };
        let col = column(&grid, &ray);
        assert!(close(lookup(&col, &grid, 5_000.0), froxel_fog(f.far), 1e-4));
        assert_eq!(lookup(&col, &grid, 1e6), col[col.len() - 1]);
        assert_eq!(lookup(&col, &grid, 0.0), FogSegment::CLEAR);
    }

    /// The largest difference (transmittance, or light over the source's) between a blended surface
    /// and a solid one at the same place, over bank densities, cameras, rays, distances and clouds.
    fn worst_mismatch(blended_bank: Option<&dyn Fn(f32) -> f32>, blended_clouds: bool) -> (f32, String) {
        let froxels = FroxelSettings::high();
        let grid = TranslucentGrid::new(&froxels, 32_000.0);
        let mask = |d: f32| (0.5 + 0.8 * (d / 160.0).sin()).clamp(0.0, 1.0);
        let cloud = [CloudTap { light: Vec3::splat(0.6), transmittance: 0.3, distance: 1_200.0, cut: 3e4 }];
        let mut worst = (0.0_f32, String::new());
        for density in [0.0, 1e-3, 0.0105, 0.03] {
            for (h_cam, mu) in [(2.0, 0.0), (20.0, 0.005), (60.0, -0.02), (200.0, -0.08)] {
                for clouds in [&[][..], &cloud[..]] {
                    let mut f = fog();
                    f.banks.layer = FogLayer { density, falloff: 12.0, base: 0.0 };
                    let ray = MediaRay { froxels: Some((&froxel_fog, froxels.far)), fog: Some(&f), h_cam, mu, src: Vec3::ONE, aerial: &aerial, far_media: true, bank: &mask, clouds, clouds_far: 3e4, far: None, valley: None };
                    let seen = MediaRay { bank: blended_bank.unwrap_or(&mask), clouds: if blended_clouds { clouds } else { &[] }, ..ray };
                    let reach: Vec<f32> = [50.0, 200.0, 600.0, 1_000.0, 1_900.0, 4_000.0, 10_000.0].into_iter().filter(|d| h_cam + mu * d > -50.0).collect();
                    let (e, d) = worst_difference(&grid, &seen, (&ray, &f), &reach);
                    if e > worst.0 {
                        worst = (e, format!("density {density} h {h_cam} mu {mu} clouds {} d {d}", clouds.len()));
                    }
                }
            }
        }
        worst
    }

    /// The guard of BG-16 and BG-293: a blended surface gets the fog and clouds of a solid one at the
    /// same place. The same comparison catches both old bugs: no banks (ratio 0) and no clouds.
    #[test]
    fn blended_and_solid_get_the_same_medium() {
        let (e, at) = worst_mismatch(None, true);
        let (no_banks, no_clouds) = (worst_mismatch(Some(&|_| 0.0), true).0, worst_mismatch(None, false).0);
        println!("worst difference {e:.4} ({at}); without banks {no_banks:.3}, without clouds {no_clouds:.3}");
        assert!(e < 0.05, "{e} at {at}");
        assert!(no_banks > 0.3, "the guard misses a medium without banks: {no_banks}");
        assert!(no_clouds > 0.3, "the guard misses a medium without clouds: {no_clouds}");
    }

    /// BG-293: a blended surface in front of, inside and behind a rain curtain gets what a solid one gets
    /// there. A curtain that counts whole from its mean distance on (the old path) fails it.
    #[test]
    fn blended_and_solid_get_the_same_medium_inside_a_curtain() {
        let froxels = FroxelSettings::high();
        let grid = TranslucentGrid::new(&froxels, 32_000.0);
        let f = fog();
        let point = |t: f32| {
            let sigma = 1e-3 * ((t - 1_500.0) / 500.0).clamp(0.0, 1.0) * ((5_000.0 - t) / 800.0).clamp(0.0, 1.0);
            (Vec3::splat(0.8 * sigma), sigma)
        };
        let curtain = FarRay { point: &point, haze: &|d| { let (l, t) = aerial(d); (l, t, Vec3::ZERO) } };
        let far = FarGrid { slices: crate::storm::STORM_SEGMENTS, reach: 8_192.0 };
        let ray = MediaRay { froxels: Some((&froxel_fog, froxels.far)), fog: Some(&f), h_cam: 20.0, mu: 0.0, src: Vec3::ONE, aerial: &aerial, far_media: true, bank: &|_| 1.0, clouds: &[], clouds_far: 3e4, far: Some((far, &curtain)), valley: None };
        let distances = [500.0, 1_500.0, 2_000.0, 2_500.0, 3_000.0, 3_500.0, 4_500.0, 6_000.0, 12_000.0];
        let (e, at) = worst_difference(&grid, &ray, (&ray, &f), &distances);
        let whole = far_weather::march(&far, &curtain)[far.slices as usize - 1];
        let tap = [CloudTap { light: whole.light, transmittance: whole.transmittance, distance: whole.distance / (1.0 - whole.transmittance), cut: 3e4 }];
        let (old, old_at) = worst_difference(&grid, &MediaRay { clouds: &tap, far: None, ..ray }, (&ray, &f), &distances);
        println!("worst {e:.4} at {at} m; all or none {old:.3} at {old_at} m");
        assert!(e < 0.05, "{e} at {at}");
        assert!(old > 0.15, "the guard misses a curtain taken whole: {old}");
    }
}
