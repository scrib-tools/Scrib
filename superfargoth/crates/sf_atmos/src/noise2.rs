//! Cloud noise v2 (slice CL-1, `weather/clouds.md` "Port source: cloudscape"): the shape, detail
//! and curl textures of cloudscape, generated on the CPU.
//!
//! Ported from cloudscape, <https://github.com/Fishypants/cloudscape>, `index.html` at commit
//! `3bd765e12016e016c66c17efe46278ca639da3a3` (MIT, Copyright (c) 2026 Michael Cook; entry in
//! `superfargoth/THIRD_PARTY_NOTICES.md`): `pcg3d` / `hash33` (lines 254-261), `NOISE_LIB`
//! (`perlinP`, `worleyP`, `alligatorP`, `cellNoise`, 547-596), `FS_SHAPE` (597-610), `FS_DETAIL`
//! (612-621) and `FS_CURL` (637-653). Changes: Rust on the CPU instead of one fragment-shader pass
//! per slice (same formulas in `f32`, same texel centres, so seed-free and identical by
//! construction up to float rounding); the curl is stored RGBA8 snorm instead of RGBA16F; no
//! mipmaps yet (CL-3).

#![allow(clippy::many_single_char_names)] // noise math: p, f, u, r, c, o, w

use glam::{UVec3, Vec2, Vec3};
use rayon::prelude::*;

use crate::density::remap;

/// Shape volume edge (texels), cloudscape `SHAPE_RES`.
pub const SHAPE2_SIZE: u32 = 128; // tunables: const (texture format: cloudscape's size, its octave periods divide it)
/// Detail volume edge (texels), cloudscape `DETAIL_RES`.
pub const DETAIL2_SIZE: u32 = 64; // tunables: const (texture format: cloudscape's size, its octave periods divide it)
/// Weather field edge (texels), cloudscape `R.weather`.
pub const WEATHER2_SIZE: u32 = 512; // tunables: const (texture format: cloudscape's size, its octave periods divide it)
/// Curl map edge (texels), cloudscape `R.curl`.
pub const CURL_SIZE: u32 = 128; // tunables: const (texture format: cloudscape's size, its octave periods divide it)

/// The shape volume's cell noise (cloudscape "Cloud noise / Shape").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ShapeKind {
    /// Perlin dilated by Worley FBM (HZD 2015), cloudscape's default.
    #[default]
    PerlinWorley,
    /// Perlin dilated by Alligator FBM (Nubis 2017 round puffs).
    PerlinAlligator,
}

/// The detail volume's cell noise (cloudscape "Cloud noise / Detail").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DetailKind {
    /// Round puffs with soft creases, cloudscape's default.
    #[default]
    Alligator,
    /// Inverted Worley (HZD erosion).
    Worley,
    /// `|Perlin|` billows.
    Billow,
}

/// Which cell noise `cell_noise` evaluates (cloudscape `cellNoise`'s `type`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Alligator,
    Worley,
    Billow,
}

impl ShapeKind {
    /// Parses a tunable choice (`perlin_worley` | `perlin_alligator`).
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "perlin_worley" => Some(Self::PerlinWorley),
            "perlin_alligator" => Some(Self::PerlinAlligator),
            _ => None,
        }
    }

    fn cell(self) -> Cell {
        match self {
            Self::PerlinWorley => Cell::Worley,
            Self::PerlinAlligator => Cell::Alligator,
        }
    }
}

impl DetailKind {
    /// Parses a tunable choice (`alligator` | `worley` | `billow`).
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "alligator" => Some(Self::Alligator),
            "worley" => Some(Self::Worley),
            "billow" => Some(Self::Billow),
            _ => None,
        }
    }

    fn cell(self) -> Cell {
        match self {
            Self::Alligator => Cell::Alligator,
            Self::Worley => Cell::Worley,
            Self::Billow => Cell::Billow,
        }
    }
}

/// The three v2 textures, as raw texel bytes (x fastest, then y, then z).
#[derive(Clone, Debug)]
pub struct NoiseVolumes2 {
    /// `SHAPE2_SIZE³` × RGBA8: R Perlin-cell, G/B/A cell FBMs at 4-8-16, 8-16-32, 16-32-64.
    pub shape: Vec<u8>,
    /// `DETAIL2_SIZE³` × RGBA8: R/G/B cell FBMs at 4-8-16, 8-16-32, 16-32; A = 1.
    pub detail: Vec<u8>,
    /// `CURL_SIZE²` × RGBA8 snorm: R/B the curl's x/z, G a signed potential for y, A = 1.
    pub curl: Vec<u8>,
    /// `WEATHER2_SIZE²` × RGBA8: R the cloud field (where clouds form), G the type field; B 0, A 1.
    pub weather: Vec<u8>,
}

impl NoiseVolumes2 {
    /// Generates all three (parallel over slices).
    pub fn generate(shape: ShapeKind, detail: DetailKind) -> Self {
        Self { shape: shape_volume2(shape), detail: detail_volume2(detail), curl: curl_map(), weather: weather_map2() }
    }
}

/// cloudscape `pcg3d` (Jarzynski & Olano 2020), wrapping `u32` arithmetic.
pub fn pcg3d(v: UVec3) -> UVec3 {
    let lcg = |x: u32| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    let (mut x, mut y, mut z) = (lcg(v.x), lcg(v.y), lcg(v.z));
    for round in 0..2 {
        x = x.wrapping_add(y.wrapping_mul(z));
        y = y.wrapping_add(z.wrapping_mul(x));
        z = z.wrapping_add(x.wrapping_mul(y));
        if round == 0 {
            x ^= x >> 16;
            y ^= y >> 16;
            z ^= z >> 16;
        }
    }
    UVec3::new(x, y, z)
}

/// cloudscape `hash33` of an integer cell: three uniforms in 0..1.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
pub fn hash33(c: [i64; 3]) -> Vec3 {
    // `uvec3(ivec3(floor(p)) + 4096)`: two's-complement wrap, as the GLSL int -> uint cast.
    let u = |x: i64| (x + 4096) as i32 as u32;
    let h = pcg3d(UVec3::new(u(c[0]), u(c[1]), u(c[2])));
    Vec3::new(h.x as f32, h.y as f32, h.z as f32) * (1.0 / 4_294_967_295.0)
}

#[allow(clippy::cast_possible_truncation)]
fn floor_cell(p: Vec3) -> [i64; 3] {
    let f = p.floor();
    [f.x as i64, f.y as i64, f.z as i64]
}

fn wrap(id: [i64; 3], o: [i64; 3], per: i64) -> [i64; 3] {
    [(id[0] + o[0]).rem_euclid(per), (id[1] + o[1]).rem_euclid(per), (id[2] + o[2]).rem_euclid(per)]
}

#[allow(clippy::cast_precision_loss)]
fn offset(o: [i64; 3]) -> Vec3 {
    Vec3::new(o[0] as f32, o[1] as f32, o[2] as f32)
}

fn quintic(f: Vec3) -> Vec3 {
    f * f * f * (f * (f * 6.0 - 15.0) + 10.0)
}

/// The 27 neighbour offsets, z outermost (cloudscape's loop order).
fn neighbours() -> impl Iterator<Item = [i64; 3]> {
    (-1..=1).flat_map(|z| (-1..=1).flat_map(move |y| (-1..=1).map(move |x| [x, y, z])))
}

/// cloudscape `perlinP`: gradient noise with period `per` (cells), about -1..1.
pub fn perlin(p: Vec3, per: i64) -> f32 {
    let id = floor_cell(p);
    let f = p - p.floor();
    let u = quintic(f);
    let g = |o: [i64; 3]| (hash33(wrap(id, o, per)) * 2.0 - Vec3::ONE).dot(f - offset(o));
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let x00 = lerp(g([0, 0, 0]), g([1, 0, 0]), u.x);
    let x10 = lerp(g([0, 1, 0]), g([1, 1, 0]), u.x);
    let x01 = lerp(g([0, 0, 1]), g([1, 0, 1]), u.x);
    let x11 = lerp(g([0, 1, 1]), g([1, 1, 1]), u.x);
    lerp(lerp(x00, x10, u.y), lerp(x01, x11, u.y), u.z)
}

/// cloudscape `worleyP`: 1 - distance to the nearest feature point, period `per`.
pub fn worley(p: Vec3, per: i64) -> f32 {
    let id = floor_cell(p);
    let f = p - p.floor();
    let md = neighbours().fold(1.0_f32, |md, o| {
        let r = offset(o) + hash33(wrap(id, o, per)) - f;
        md.min(r.dot(r))
    });
    1.0 - md.sqrt()
}

/// cloudscape `alligatorP` (cf. Houdini / Nubis 2017): a rounded bump of random radius and
/// strength in every cell, combined by max: round puffs with soft creases, period `per`.
pub fn alligator(p: Vec3, per: i64) -> f32 {
    let id = floor_cell(p);
    let f = p - p.floor();
    neighbours().fold(0.0_f32, |v, o| {
        let c = wrap(id, o, per);
        let r = offset(o) + hash33(c) - f;
        let h2 = hash33([c[0] + 131, c[1] + 131, c[2] + 131]);
        let rad = 0.75 + (1.35 - 0.75) * h2.x;
        let amp = 0.45 + (1.0 - 0.45) * h2.y;
        let d = (r.dot(r) / (rad * rad)).clamp(0.0, 1.0);
        v.max(amp * (1.0 - d).sqrt() * (1.0 - d * 0.35))
    })
}

/// cloudscape `cellNoise`.
pub fn cell_noise(p: Vec3, per: i64, cell: Cell) -> f32 {
    match cell {
        Cell::Alligator => alligator(p, per),
        Cell::Worley => worley(p, per),
        Cell::Billow => (perlin(p, per).abs() * 1.8).clamp(0.0, 1.0),
    }
}

#[allow(clippy::cast_precision_loss)]
fn scaled(p: Vec3, k: i64) -> Vec3 {
    p * k as f32
}

/// cloudscape `FS_SHAPE` at the volume point `p` (0..1 per axis).
pub fn shape_texel(p: Vec3, kind: ShapeKind) -> [f32; 4] {
    let pf = perlin(scaled(p, 4), 4) + 0.5 * perlin(scaled(p, 8), 8) + 0.25 * perlin(scaled(p, 16), 16);
    let pf = (pf / 1.75 * 1.4 + 0.5).clamp(0.0, 1.0);
    let c = kind.cell();
    let w = |k: i64| cell_noise(scaled(p, k), k, c);
    let (w4, w8, w16, w32, w64) = (w(4), w(8), w(16), w(32), w(64));
    let wf = w4 * 0.625 + w8 * 0.25 + w16 * 0.125;
    let pw = remap(pf, 0.0, 1.0, wf, 1.0);
    [pw, wf, w8 * 0.625 + w16 * 0.25 + w32 * 0.125, w16 * 0.625 + w32 * 0.25 + w64 * 0.125]
}

/// cloudscape `FS_DETAIL` at the volume point `p` (0..1 per axis).
pub fn detail_texel(p: Vec3, kind: DetailKind) -> [f32; 4] {
    let c = kind.cell();
    let w = |k: i64| cell_noise(scaled(p, k), k, c);
    let (w4, w8, w16, w32) = (w(4), w(8), w(16), w(32));
    [w4 * 0.625 + w8 * 0.25 + w16 * 0.125, w8 * 0.625 + w16 * 0.25 + w32 * 0.125, w16 * 0.75 + w32 * 0.25, 1.0]
}

/// cloudscape `FS_CURL`'s potential at the map point `q`.
fn potential(q: Vec2) -> f32 {
    let a = Vec3::new(q.x, q.y, 0.37);
    perlin(scaled(a, 4), 4) + 0.5 * perlin(scaled(a, 8), 8) + 0.25 * perlin(scaled(a, 16), 16)
}

/// cloudscape `FS_CURL` at the map point `q` (0..1 per axis): (curl x, potential for y, curl z, 1),
/// each in -1..1.
#[allow(clippy::cast_precision_loss)]
pub fn curl_texel(q: Vec2) -> [f32; 4] {
    let e = 0.5 / CURL_SIZE as f32;
    let dx = (potential(q + Vec2::new(e, 0.0)) - potential(q - Vec2::new(e, 0.0))) / (2.0 * e);
    let dy = (potential(q + Vec2::new(0.0, e)) - potential(q - Vec2::new(0.0, e))) / (2.0 * e);
    let c = Vec2::new(dy, -dx) / 8.0;
    [c.x.clamp(-1.0, 1.0), (potential(q) * 1.4).clamp(-1.0, 1.0) * 0.5, c.y.clamp(-1.0, 1.0), 1.0]
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn unorm(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// The `Rgba8Snorm` byte of `v` (-1..1), round to nearest.
#[allow(clippy::cast_possible_truncation)]
pub fn snorm(v: f32) -> u8 {
    ((v.clamp(-1.0, 1.0) * 127.0).round() as i8).cast_unsigned()
}

#[allow(clippy::cast_precision_loss)]
fn centre(i: usize, size: u32) -> f32 {
    (i as f32 + 0.5) / size as f32
}

fn volume(size: u32, texel: impl Fn(Vec3) -> [f32; 4] + Sync) -> Vec<u8> {
    let n = size as usize;
    let mut out = vec![0u8; n * n * n * 4];
    out.par_chunks_mut(n * n * 4).enumerate().for_each(|(iz, slice)| {
        for iy in 0..n {
            for ix in 0..n {
                let t = texel(Vec3::new(centre(ix, size), centre(iy, size), centre(iz, size)));
                let i = (iy * n + ix) * 4;
                for (k, v) in t.iter().enumerate() {
                    slice[i + k] = unorm(*v);
                }
            }
        }
    });
    out
}

/// The shape volume, `SHAPE2_SIZE³` RGBA8.
pub fn shape_volume2(kind: ShapeKind) -> Vec<u8> {
    volume(SHAPE2_SIZE, |p| shape_texel(p, kind))
}

/// The detail volume, `DETAIL2_SIZE³` RGBA8.
pub fn detail_volume2(kind: DetailKind) -> Vec<u8> {
    volume(DETAIL2_SIZE, |p| detail_texel(p, kind))
}

/// The curl map, `CURL_SIZE²` RGBA8 snorm.
pub fn curl_map() -> Vec<u8> {
    let n = CURL_SIZE as usize;
    let mut out = vec![0u8; n * n * 4];
    out.par_chunks_mut(n * 4).enumerate().for_each(|(iy, row)| {
        for ix in 0..n {
            let t = curl_texel(Vec2::new(centre(ix, CURL_SIZE), centre(iy, CURL_SIZE)));
            for (k, v) in t.iter().enumerate() {
                row[ix * 4 + k] = snorm(*v);
            }
        }
    });
    out
}

/// Mip levels of a `size³` cube down to 1³ (CL-3; cloudscape `generateMipmap`).
#[must_use]
pub fn mip_levels(size: u32) -> u32 {
    size.max(1).ilog2() + 1
}

/// `base` (a `size³` RGBA8 cube, x fastest) followed by its box-filtered mips down to 1³, level
/// after level (the layout a 3-D `Image` with `mip_level_count = mip_levels(size)` uploads). The
/// footprint LOD (CL-3) reads them: far clouds stop shimmering and cost fewer cache misses.
#[must_use]
pub fn with_mips(base: Vec<u8>, size: u32) -> Vec<u8> {
    let mut out = base;
    let (mut start, mut n) = (0usize, size as usize);
    while n > 1 {
        let m = n / 2;
        let mut level = vec![0u8; m * m * m * 4];
        for z in 0..m {
            for y in 0..m {
                for x in 0..m {
                    for c in 0..4 {
                        let mut sum = 4u32;
                        for (dx, dy, dz) in (0..8).map(|k| (k & 1, (k >> 1) & 1, k >> 2)) {
                            let i = (((2 * z + dz) * n + 2 * y + dy) * n + 2 * x + dx) * 4 + c;
                            sum += u32::from(out[start + i]);
                        }
                        #[allow(clippy::cast_possible_truncation)]
                        let v = (sum / 8) as u8;
                        level[((z * m + y) * m + x) * 4 + c] = v;
                    }
                }
            }
        }
        start = out.len();
        out.extend_from_slice(&level);
        n = m;
    }
    out
}

/// cloudscape `FS_WEATHER` (index.html 623-636) at the map point `q` (0..1 per axis): (cloud field, type
/// field, 0, 1). Five Perlin octaves at periods 3-48 plus Worley at 12 and 24: broad areas of a few km
/// over a 45 km tile, inside which the 3-D shape noise carves the clouds.
pub fn weather_texel(q: Vec2) -> [f32; 4] {
    let p = Vec3::new(q.x, q.y, 0.21);
    let n = perlin(scaled(p, 3), 3)
        + 0.5 * perlin(scaled(p, 6), 6)
        + 0.25 * perlin(scaled(p, 12), 12)
        + 0.125 * perlin(scaled(p, 24), 24)
        + 0.0625 * perlin(scaled(p, 48), 48);
    let n = (n / 1.94 * 1.3 + 0.5).clamp(0.0, 1.0);
    let wl = worley(scaled(p, 12), 12);
    let wh = worley(scaled(p, 24), 24);
    let r = (n * 0.6 + (wl * 0.55 + wh * 0.45) * 0.7 - 0.15).clamp(0.0, 1.0);
    let t = (0.5 + perlin(scaled(p, 2) + Vec3::splat(0.37), 2) * 0.9).clamp(0.0, 1.0);
    [r, t, 0.0, 1.0]
}

/// The weather field, `WEATHER2_SIZE²` RGBA8.
pub fn weather_map2() -> Vec<u8> {
    let n = WEATHER2_SIZE as usize;
    let mut out = vec![0u8; n * n * 4];
    out.par_chunks_mut(n * 4).enumerate().for_each(|(iy, row)| {
        for ix in 0..n {
            let t = weather_texel(Vec2::new(centre(ix, WEATHER2_SIZE), centre(iy, WEATHER2_SIZE)));
            for (k, v) in t.iter().enumerate() {
                row[ix * 4 + k] = unorm(*v);
            }
        }
    });
    out
}
