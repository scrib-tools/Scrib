//! The shade a model throws on itself, pictured from the same directions as its impostor (big-world-rendering.md "Shade of a
//! crown on itself"): how much of the sun reaches what a texel shows, for any direction of the sun.
//!
//! Every pixel of a picture has a place on the model. The model is drawn once more from [`SUNS`] directions of the upper half
//! sphere, and the place is lit from there if nothing lies nearer: a shadow map per direction, cut-outs open. What a texel's places
//! saw is kept as the closest `a + b · (x, y - 1/2, z)` over those directions, so four numbers answer for every sun. That is smooth,
//! so a texel is [`TEXEL_PX`] texels of the impostor wide.

use glam::{Mat4, Vec3, Vec4};

use crate::impostor::{CaptureMesh, ImpostorSettings, Sample, Shade, Skin, raster_frame, unorm8};
use crate::octa::{frame_basis, frame_dir};

/// Texels of the impostor per texel of its shade.
// tunables: const (layout of the picture)
pub const TEXEL_PX: u32 = 4;
/// Directions the light is tried from.
// tunables: const (how it is measured: eight times the four numbers they are fitted by)
const SUNS: u32 = 32;
/// The steepest change with the sun's direction a texel can hold.
// tunables: const (packing; `tree_impostor.wesl` `crown_opening` has it too)
const STEEPEST: f32 = 2.0;

/// The shade of one model: RGBA8 of `frames`² frames, a full mip chain, finest first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShadeAtlas {
    /// Edge of the finest level.
    pub px: u32,
    /// The changes with x, y and z ([`opening`]), then the mean over the half sphere.
    pub data: Vec<u8>,
    pub mip_levels: u32,
}

/// The share of light from `sun` (towards it, model space) a texel lets through, as the shader has it.
#[must_use]
pub fn opening(texel: [u8; 4], sun: Vec3) -> f32 {
    let [x, y, z, mean] = texel.map(|v| f32::from(v) / 255.0);
    let change = (Vec3::new(x, y, z) * 2.0 - 1.0) * STEEPEST;
    (mean + change.dot(sun - Vec3::Y * 0.5)).clamp(0.0, 1.0)
}

/// Evenly over the upper half sphere (a Fibonacci spiral).
#[allow(clippy::cast_precision_loss, reason = "below 64")]
fn suns() -> impl Iterator<Item = Vec3> {
    // tunables: const (the golden angle)
    const TURN: f32 = 2.399_963_2;
    (0..SUNS).map(|k| {
        let (y, turn) = ((k as f32 + 0.5) / SUNS as f32, k as f32 * TURN);
        let flat = (1.0 - y * y).sqrt();
        Vec3::new(flat * turn.cos(), y, flat * turn.sin())
    })
}

/// The shade of what `capture_lit` pictures with the same arguments.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::many_single_char_names)]
#[must_use]
pub fn capture_shade(mesh: &CaptureMesh, center: Vec3, radius: f32, settings: &ImpostorSettings, shade: Shade<'_>, skin: &dyn Fn(u32) -> Skin) -> ShadeAtlas {
    let radius = radius.max(1e-3);
    // The shadow maps are as fine as the impostor's own samples, the places are one per texel of it.
    let map_px = settings.frame_px * settings.supersample.max(1);
    let at_sun = |v: Vec3, axis: Vec3, sign: f32| (v.dot(axis) / radius * 0.5 * sign + 0.5) * map_px as f32;
    // A nearer surface is another one from here on: a texel of the map, and how far a face rises within one.
    let texel_m = 2.0 * radius / map_px as f32;
    // One edge-on to the light takes none, so it does not matter that nothing shades it then.
    // tunables: const (no division by zero)
    let gap = |face: Vec3, sun: Vec3| {
        let facing = face.dot(sun).abs();
        texel_m * (1.0 + (1.0 - facing * facing).max(0.0).sqrt() / facing.max(1e-3))
    };
    let maps: Vec<([Vec3; 3], Vec<f32>)> = suns()
        .map(|sun| {
            let mut samples = vec![Sample::default(); (map_px * map_px) as usize];
            raster_frame(mesh, center, radius, sun, map_px, shade, Some(skin), &mut samples);
            let (right, up, toward) = frame_basis(sun);
            ([right, up, toward], samples.iter().map(|s| if s.covered { s.depth } else { f32::NEG_INFINITY }).collect())
        })
        .collect();
    // Least squares: what a lit direction adds to the four numbers.
    let basis = |sun: Vec3| (sun - Vec3::Y * 0.5).extend(1.0);
    let normal = suns().map(basis).fold(Mat4::ZERO, |m, b| m + Mat4::from_cols(b * b.x, b * b.y, b * b.z, b * b.w));
    let adds: Vec<Vec4> = suns().map(|s| normal.inverse() * basis(s)).collect();

    let (n, s) = (settings.frames, settings.frame_px);
    let f = (s / TEXEL_PX).max(1);
    let px = n * f;
    let mut data = vec![0_u8; (px * px * 4) as usize];
    let mut samples = vec![Sample::default(); (s * s) as usize];
    for i in 0..n {
        for j in 0..n {
            let dir = frame_dir(settings.mode, n, i, j);
            samples.fill(Sample::default());
            raster_frame(mesh, center, radius, dir, s, shade, Some(skin), &mut samples);
            let (right, up, toward) = frame_basis(dir);
            let mut texels = vec![(Vec4::ZERO, 0.0_f32); (f * f) as usize];
            for (k, sample) in (0..).zip(&samples).filter(|(_, p)| p.covered) {
                let (x, y): (u32, u32) = (k % s, k / s);
                let across = |v: u32| ((v as f32 + 0.5) / s as f32 * 2.0 - 1.0) * radius;
                let place = right * across(x) - up * across(y) + toward * sample.depth;
                let texel = &mut texels[(y * f / s * f + x * f / s) as usize];
                texel.1 += 1.0;
                for (([right, up, toward], map), add) in maps.iter().zip(&adds) {
                    let (u, v) = (at_sun(place, *right, 1.0), at_sun(place, *up, -1.0));
                    let last = map_px - 1;
                    let over = map[((v.max(0.0) as u32).min(last) * map_px + (u.max(0.0) as u32).min(last)) as usize];
                    if over <= place.dot(*toward) + gap(sample.face, *toward) {
                        texel.0 += *add;
                    }
                }
            }
            let filled = fill(texels, f);
            for (k, v) in (0_u32..).zip(filled) {
                let at = (((j * f + k / f) * px + i * f + k % f) * 4) as usize;
                let change = v.truncate() / STEEPEST * 0.5 + 0.5;
                data[at..at + 4].copy_from_slice(&[unorm8(change.x), unorm8(change.y), unorm8(change.z), unorm8(v.w)]);
            }
        }
    }
    let mut out = ShadeAtlas { px, data, mip_levels: 1 };
    out.mips();
    out
}

/// The means of `texels` (sum, count), and into the empty ones what lies next to them, then the frame's mean: a filter at the
/// outline must not read an empty texel.
#[allow(clippy::cast_precision_loss, reason = "a few texels")]
fn fill(texels: Vec<(Vec4, f32)>, side: u32) -> Vec<Vec4> {
    let (sum, count) = texels.iter().fold((Vec4::ZERO, 0.0), |(s, n), t| (s + t.0, n + t.1));
    // Nothing there: open.
    let mean = if count > 0.0 { sum / count } else { Vec4::W };
    let known: Vec<Option<Vec4>> = texels.iter().map(|(s, n)| (*n > 0.0).then(|| *s / *n)).collect();
    (0..side * side)
        .map(|k| {
            let (x, y) = (k % side, k / side);
            known[k as usize].unwrap_or_else(|| {
                let near = |v: u32| v.saturating_sub(1)..(v + 2).min(side);
                let around: Vec<Vec4> = near(y).flat_map(|v| near(x).map(move |u| v * side + u)).filter_map(|i| known[i as usize]).collect();
                if around.is_empty() { mean } else { around.iter().sum::<Vec4>() / around.len() as f32 }
            })
        })
        .collect()
}

impl ShadeAtlas {
    /// Appends the box-filtered levels down to one texel.
    fn mips(&mut self) {
        let (mut from, mut side) = (0_usize, self.px as usize);
        while side > 1 {
            let half = side / 2;
            for y in 0..half {
                for x in 0..half {
                    for c in 0..4 {
                        let of = |dx: usize, dy: usize| u16::from(self.data[from + ((2 * y + dy) * side + 2 * x + dx) * 4 + c]);
                        let mean = (of(0, 0) + of(1, 0) + of(0, 1) + of(1, 1) + 2) / 4;
                        self.data.push(u8::try_from(mean).unwrap_or(u8::MAX));
                    }
                }
            }
            from += side * side * 4;
            side = half;
            self.mip_levels += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec2;

    use super::*;
    use crate::octa::OctaMode;

    /// Level squares of half edge `half` at the given heights, wound to face up.
    fn plates(plates: &[(f32, Vec3)]) -> CaptureMesh {
        let mut m = CaptureMesh::default();
        for (base, (half, at)) in (0_u32..).step_by(4).zip(plates) {
            for (x, z) in [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                m.positions.push(*at + Vec3::new(x, 0.0, z) * *half);
                m.normals.push(Vec3::Y);
            }
            m.indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
            m.triangle_material.extend([base / 4; 2]);
        }
        m
    }

    fn take(mesh: &CaptureMesh, hole: Option<u32>) -> ShadeAtlas {
        // The middle one of three frames a side of the half sphere looks straight down.
        let s = ImpostorSettings { mode: OctaMode::Hemi, frames: 3, frame_px: 64, supersample: 2 };
        let shade = |m: u32, _: Vec2, _: Vec4| (Some(m) != hole).then_some(Vec4::ONE);
        capture_shade(mesh, Vec3::ZERO, 2.0, &s, &shade, &|_| Skin { double_sided: true, leaf: 0.0 })
    }

    /// The texel of the picture from straight above over (x, z).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
    #[allow(clippy::many_single_char_names, reason = "a place and its texel")]
    fn from_above(a: &ShadeAtlas, x: f32, z: f32) -> [u8; 4] {
        let f = a.px / 3;
        let (right, up, _) = frame_basis(frame_dir(OctaMode::Hemi, 3, 1, 1));
        let p = Vec3::new(x, 0.0, z) / 2.0;
        let of = |v: f32| ((v * 0.5 + 0.5) * f as f32) as u32;
        let at = (((f + of(-p.dot(up))) * a.px + f + of(p.dot(right))) * 4) as usize;
        std::array::from_fn(|c| a.data[at + c])
    }

    #[test]
    fn a_wall_beside_a_floor_takes_the_light_of_its_side_only() {
        let mut mesh = plates(&[(1.2, Vec3::ZERO)]);
        // A wall at x = 0.6, both sides of it there.
        for (y, z) in [(0.0, -1.2), (0.0, 1.2), (1.4, 1.2), (1.4, -1.2)] {
            mesh.positions.push(Vec3::new(0.6, y, z));
            mesh.normals.push(Vec3::NEG_X);
        }
        mesh.indices.extend([4, 5, 6, 4, 6, 7]);
        mesh.triangle_material.extend([1, 1]);
        let lit = |a: &ShadeAtlas, x: f32| [1.0, -1.0].map(|side| opening(from_above(a, x, 0.0), Vec3::new(side, 0.5, 0.0).normalize()));
        let [behind, before] = lit(&take(&mesh, None), 0.2);
        assert!(behind < 0.25 && before > 0.85, "{behind}, {before}");
        // The same wall with its cut-out open everywhere shades nothing.
        let [behind, before] = lit(&take(&mesh, Some(1)), 0.2);
        assert!(behind > 0.97 && before > 0.97, "{behind}, {before}");
    }

    #[test]
    fn what_lies_under_a_roof_is_dark_from_above_and_the_roof_is_not() {
        // The roof covers the half with x < 0.
        let a = take(&plates(&[(1.2, Vec3::ZERO), (0.6, Vec3::new(-0.6, 0.8, 0.0))]), None);
        let up = |x: f32| opening(from_above(&a, x, 0.0), Vec3::Y);
        assert!(up(-0.6) > 0.95 && up(0.9) > 0.8, "{} {}", up(-0.6), up(0.9));
        assert_eq!(a, take(&plates(&[(1.2, Vec3::ZERO), (0.6, Vec3::new(-0.6, 0.8, 0.0))]), None), "the same again");
        let whole: usize = std::iter::successors(Some(a.px as usize), |s| (*s > 1).then_some(s / 2)).map(|s| s * s * 4).sum();
        assert_eq!(a.data.len(), whole);
    }
}
