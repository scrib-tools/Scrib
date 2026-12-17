//! The raster pass and the pixel maths (map.md "Map bake"): Horn gradient hillshade with Lambert
//! against the style's light, the colour rules, water by depth, paper grain, and the linear-space
//! 2x2 box filter of the pyramid. Pure functions over slices: no I/O, deterministic.

use std::sync::OnceLock;

use crate::style::{ColorRule, PaperStyle, Rgb, WaterStyle};

/// sRGB byte to linear light.
fn srgb_to_linear_table() -> &'static [f32; 256] {
    static TABLE: OnceLock<[f32; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut t = [0.0; 256];
        for (i, v) in t.iter_mut().enumerate() {
            #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, reason = "0..=255")]
            let c = i as f64 / 255.0;
            *v = (if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }) as f32;
        }
        t
    })
}

pub(crate) fn linear_to_srgb(l: f32) -> u8 {
    let l = l.clamp(0.0, 1.0);
    let c = if l <= 0.003_130_8 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped to 0..=255")]
    {
        (c * 255.0 + 0.5) as u8
    }
}

/// Averages four RGBA8 texels in linear light (alpha linearly); the order is fixed.
pub(crate) fn box4(px: [[u8; 4]; 4]) -> [u8; 4] {
    let t = srgb_to_linear_table();
    let mut out = [0u8; 4];
    for c in 0..3 {
        let sum = ((t[px[0][c] as usize] + t[px[1][c] as usize]) + (t[px[2][c] as usize] + t[px[3][c] as usize])) * 0.25;
        out[c] = linear_to_srgb(sum);
    }
    let a = (u32::from(px[0][3]) + u32::from(px[1][3]) + u32::from(px[2][3]) + u32::from(px[3][3]) + 2) / 4;
    #[allow(clippy::cast_possible_truncation, reason = "an average of bytes")]
    {
        out[3] = a as u8;
    }
    out
}

/// Lambert illumination of a height field by Horn's gradient (Horn 1981), `1.0` on flat ground.
///
/// `heights` is `(w + 2) x (h + 2)` samples `step_m` apart (a one-sample border); the result is
/// `w x h`. Rows grow towards `+z`; north is `-z`, east `+x`. The light comes from `azimuth_deg`
/// (clockwise from north) at `altitude_deg`; `exaggeration` scales the slopes. The value is the
/// cosine of the angle between the surface normal and the light, divided by that of flat ground
/// (`sin altitude`), clamped to `0..=2`: above 1 faces the light, below 1 turns away.
pub fn hillshade(heights: &[f32], w: u32, h: u32, step_m: f32, exaggeration: f32, azimuth_deg: f32, altitude_deg: f32) -> Vec<f32> {
    let (w, h) = (w as usize, h as usize);
    let stride = w + 2;
    assert_eq!(heights.len(), stride * (h + 2), "heights carry a one-sample border");
    let (az, alt) = (azimuth_deg.to_radians(), altitude_deg.to_radians());
    // Unit vector towards the light in (east, up, south).
    let light = [alt.cos() * az.sin(), alt.sin(), -alt.cos() * az.cos()];
    let flat = alt.sin().max(1e-4);
    let mut out = Vec::with_capacity(w * h);
    for j in 0..h {
        for i in 0..w {
            let z = |di: usize, dj: usize| heights[(j + dj) * stride + i + di];
            // 3x3 window, a..i row-major (Horn): dz/dx and dz/dz (south) per metre.
            let (a, b, c) = (z(0, 0), z(1, 0), z(2, 0));
            let (d, f) = (z(0, 1), z(2, 1));
            let (g, hh, i9) = (z(0, 2), z(1, 2), z(2, 2));
            let dx = ((c + 2.0 * f + i9) - (a + 2.0 * d + g)) / (8.0 * step_m) * exaggeration;
            let dz = ((g + 2.0 * hh + i9) - (a + 2.0 * b + c)) / (8.0 * step_m) * exaggeration;
            // Normal of y = height(x, z): (-dx, 1, -dz).
            let n = [-dx, 1.0, -dz];
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            let lam = (n[0] * light[0] + n[1] * light[1] + n[2] * light[2]) / len;
            out.push((lam / flat).clamp(0.0, 2.0));
        }
    }
    out
}

fn lerp3(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let m = |x: u8, y: u8| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "between two bytes")]
        {
            (f32::from(x) + (f32::from(y) - f32::from(x)) * t + 0.5) as u8
        }
    };
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

/// The colour of a height under a [`ColorRule::Height`] gradient.
pub(crate) fn height_color(stops: &[(f32, Rgb)], height: f32, fallback: Rgb) -> Rgb {
    let (Some(first), Some(last)) = (stops.first(), stops.last()) else { return fallback };
    if height <= first.0 {
        return first.1;
    }
    if height >= last.0 {
        return last.1;
    }
    let at = stops.partition_point(|s| s.0 <= height);
    let (lo, hi) = (stops[at - 1], stops[at]);
    lerp3(lo.1, hi.1, (height - lo.0) / (hi.0 - lo.0).max(f32::EPSILON))
}

/// A colour for one pixel from the style's rule and what the source supplied.
pub(crate) struct Samples<'a> {
    pub height: f32,
    pub albedo: Option<Rgb>,
    pub layer: Option<u8>,
    pub region: u16,
    pub rule: &'a ColorRule,
    pub background: Rgb,
}

pub(crate) fn terrain_color(s: &Samples) -> Rgb {
    const GREY: Rgb = [128, 128, 128]; // tunables: const (the no-data colour of an incomplete source)
    match s.rule {
        ColorRule::Height(stops) => height_color(stops, s.height, s.background),
        ColorRule::Macro => s.albedo.unwrap_or(GREY),
        ColorRule::Layers(palette) => match (s.layer, palette.is_empty()) {
            (Some(l), false) => palette[usize::from(l) % palette.len()],
            _ => s.albedo.unwrap_or(GREY),
        },
        ColorRule::Regions(palette) => {
            if s.region == 0 || palette.is_empty() {
                s.background
            } else {
                palette[(usize::from(s.region) - 1) % palette.len()]
            }
        }
    }
}

/// Shade multiplies the colour: `1 + strength * (illumination - 1)`.
pub(crate) fn shaded(color: Rgb, illumination: f32, strength: f32) -> Rgb {
    let k = (1.0 + strength * (illumination - 1.0)).clamp(0.0, 2.0);
    let m = |c: u8| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped")]
        {
            (f32::from(c) * k + 0.5).clamp(0.0, 255.0) as u8
        }
    };
    [m(color[0]), m(color[1]), m(color[2])]
}

/// Water colour by depth.
pub(crate) fn water_color(w: &WaterStyle, depth_m: f32) -> Rgb {
    lerp3(w.shallow, w.deep, (depth_m / w.depth_m.max(f32::EPSILON)).clamp(0.0, 1.0))
}

fn hash2(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    #[allow(clippy::cast_precision_loss, reason = "24 bits of a hash")]
    {
        (h >> 8) as f32 / 16_777_216.0
    }
}

/// Paper grain at a world position in pixels of the finest level: bilinear value noise in `0..1`.
pub(crate) fn paper_noise(p: &PaperStyle, world_px: (f32, f32)) -> f32 {
    let (x, y) = (world_px.0 / p.grain_px.max(1e-3), world_px.1 / p.grain_px.max(1e-3));
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    #[allow(clippy::cast_possible_truncation, reason = "grid coordinates of a bounded map")]
    let (ix, iy) = (x0 as i32, y0 as i32);
    let top = hash2(ix, iy, p.seed) * (1.0 - fx) + hash2(ix + 1, iy, p.seed) * fx;
    let bot = hash2(ix, iy + 1, p.seed) * (1.0 - fx) + hash2(ix + 1, iy + 1, p.seed) * fx;
    top * (1.0 - fy) + bot * fy
}

/// Multiplies an RGBA8 pixel by the grain (`1 - strength * noise`).
pub(crate) fn paper_multiply(p: &PaperStyle, px: &mut [u8], world_px: (f32, f32)) {
    let k = 1.0 - p.strength * paper_noise(p, world_px);
    for c in &mut px[..3] {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped")]
        {
            *c = (f32::from(*c) * k + 0.5).clamp(0.0, 255.0) as u8;
        }
    }
}
