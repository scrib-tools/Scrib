//! RayEngine's foam look (water-river-flow.md FO-3; owner 2026-12-18): bubble walls at two sizes and lace lines, the cover an amount
//! of foam makes of them (thin foam opens into lace), and whitewater, the thick roll where the amount passes the surface covered.
//! Twins of `sf_water_bevy` `water_foam.wesl` `re_*`.
//!
//! Ported from RayEngine (Apache-2.0) commit fee796c: `shaders/surface/Waves.hlsli:68-154` (`FoamPattern`, `FoamLace`,
//! `FoamCellPoint`, `FoamBubbleWalls`, `FoamDetail`), `shaders/water/Foam.h:93-121` (`FoamCover`, `FoamThickness`,
//! `WhitewaterCover`, `FOAM_MOST`), `shaders/surface/Ocean.hlsli:510-522` (`OceanWhitewaterSlope`).
//! Our changes: every lattice wraps at the water's noise period ([`PERIOD_M`]: the sizes snap to whole cells across it, the
//! lace's second octave doubles instead of RayEngine's 2.03), so the floating origin's wrap shows no seam; the lace's lattice
//! values come from `FoamCellPoint`'s integer hash instead of RayEngine's `sin` hash, so GPU and CPU agree at any distance;
//! the whitewater's height is one length (RayEngine: 0.6 x the swell's amplitude); [`amount`] maps our foam (a share that
//! settles at births / (births + losses)) to RayEngine's (an amount that settles at births x lifetime).

#![allow(clippy::doc_markdown)] // (the engine's name, RayEngine, is no code item)

/// The noise period every water pattern wraps at, in metres (`water_foam.wesl`, `sf_water_bevy::foam`).
pub const PERIOD_M: f32 = 1024.0; // tunables: const (maths: the water noise period, shared with the shader)

/// The most foam a place holds: 1 is the surface covered, past it whitewater (RayEngine `Foam.h` `FOAM_MOST`).
pub const FOAM_MOST: f32 = 4.0; // tunables: const (format: RayEngine's amount scale, 1 = covered)

/// How much light aerated water stops per metre (RayEngine `Foam.h` `WHITEWATER_EXTINCTION`: bubbles a millimetre or so).
pub const WHITEWATER_EXTINCTION: f32 = 60.0; // tunables: const (physics: extinction of aerated water, 1/m)

/// The small bubbles' size against the big ones', and the lace's (RayEngine `FoamDetail`).
const SMALL: f32 = 0.37; // tunables: const (the ported pattern's shape, RayEngine FoamDetail)
const LACE: f32 = 3.0; // tunables: const (the ported pattern's shape, RayEngine FoamDetail)

fn sat(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Whole cells of `size_m` across the noise period (at least one).
#[must_use]
pub fn cells(size_m: f32) -> f32 {
    (PERIOD_M / size_m.max(0.01) + 0.5).floor().max(1.0)
}

/// A cell's point in it, 0-1 each way, from an integer hash (RayEngine `FoamCellPoint`).
#[must_use]
#[allow(clippy::cast_sign_loss, clippy::cast_precision_loss)] // (the bits of the hash; 16-bit values)
pub fn cell_point(c: [i32; 2]) -> [f32; 2] {
    let mut h = (c[0] as u32).wrapping_mul(1_597_334_677) ^ (c[1] as u32).wrapping_mul(3_812_015_801);
    h = (h ^ (h >> 16)).wrapping_mul(2_246_822_519);
    h ^= h >> 13;
    let g = h.wrapping_mul(3_266_489_917);
    [(h & 0xFFFF) as f32 * (1.0 / 65535.0), ((g >> 16) & 0xFFFF) as f32 * (1.0 / 65535.0)]
}

#[allow(clippy::cast_possible_truncation)]
fn wrap(c: [f32; 2], n: f32) -> [i32; 2] {
    let n = n as i32;
    [(c[0] as i32).rem_euclid(n), (c[1] as i32).rem_euclid(n)]
}

/// Bubble walls at `q` (cells), `n` cells across the period: 1 along the walls, 0 at the cells' points (RayEngine
/// `FoamBubbleWalls`).
#[must_use]
#[allow(clippy::many_single_char_names, clippy::cast_precision_loss)] // RayEngine's names; -1..=1
pub fn bubble_walls(q: [f32; 2], n: f32) -> f32 {
    let cell = [q[0].floor(), q[1].floor()];
    let f = [q[0] - cell[0], q[1] - cell[1]];
    let (mut nearest, mut second) = (8.0_f32, 8.0_f32);
    for y in -1..=1 {
        for x in -1..=1 {
            let g = [x as f32, y as f32];
            let o = cell_point(wrap([cell[0] + g[0], cell[1] + g[1]], n));
            let r = [g[0] + o[0] - f[0], g[1] + o[1] - f[1]];
            let d = r[0] * r[0] + r[1] * r[1];
            if d < nearest {
                second = nearest;
                nearest = d;
            } else if d < second {
                second = d;
            }
        }
    }
    1.0 - sat((second.sqrt() - nearest.sqrt()) * 2.5)
}

/// Smooth blotches 0-1 at `q` (lattice units), `n` across the period: two octaves of value noise (RayEngine `FoamPattern`).
#[must_use]
#[allow(clippy::many_single_char_names)] // RayEngine's names
pub fn pattern(q: [f32; 2], n: f32) -> f32 {
    let (mut value, mut weight, mut q, mut n) = (0.0, 0.5, q, n);
    for _ in 0..2 {
        let i = [q[0].floor(), q[1].floor()];
        let f = [q[0] - i[0], q[1] - i[1]];
        let u = [f[0] * f[0] * (3.0 - 2.0 * f[0]), f[1] * f[1] * (3.0 - 2.0 * f[1])];
        let at = |dx: f32, dy: f32| cell_point(wrap([i[0] + dx, i[1] + dy], n))[0];
        value += weight * lerp(lerp(at(0.0, 0.0), at(1.0, 0.0), u[0]), lerp(at(0.0, 1.0), at(1.0, 1.0), u[0]), u[1]);
        weight *= 0.5;
        q = [q[0] * 2.0 + 17.3, q[1] * 2.0 + 5.1];
        n *= 2.0;
    }
    sat(value / 0.75)
}

/// Lace 0-1 at `p` (metres in the period), `n` lattice cells across it: 0 along winding lines, 1 between (RayEngine `FoamLace`).
#[must_use]
pub fn lace(p: [f32; 2], n: f32) -> f32 {
    let s = n / PERIOD_M;
    let v = pattern([(p[0] + 31.7) * s, (p[1] - 12.3) * s], n);
    sat((v - 0.5).abs() * 4.0)
}

/// The foam's pattern 0-1 at `p` (metres in the period), bubbles about `size` metres across, a pixel covering `footprint` metres:
/// high on the bubbles' walls and the lace's lines, each part easing to its average where it is too small for the pixel
/// (RayEngine `FoamDetail`).
#[must_use]
pub fn detail(p: [f32; 2], size: f32, footprint: f32) -> f32 {
    let (nb, ns, nl) = (cells(size), cells(SMALL * size), cells(LACE * size));
    let s = PERIOD_M / nb;
    let mut big = bubble_walls([p[0] * nb / PERIOD_M, p[1] * nb / PERIOD_M], nb);
    let mut small = bubble_walls([p[0] * ns / PERIOD_M + 19.1, p[1] * ns / PERIOD_M + 7.3], ns);
    let mut l = 1.0 - lace(p, nl);
    big = lerp(big, 0.45, sat(footprint / (0.15 * s) - 1.0));
    small = lerp(small, 0.45, sat(footprint / (0.05 * s) - 1.0));
    l = lerp(l, 0.5, sat(footprint / (0.4 * s) - 1.0));
    sat(0.5 * big + 0.3 * small + 0.35 * l)
}

/// The share of the surface `foam` (RayEngine's amount) covers where the pattern is `detail`: 1 or more nearly all of it, less
/// only the pattern's highest parts, so thinning foam turns to lace (RayEngine `FoamCover`).
#[must_use]
pub fn cover(foam: f32, detail: f32) -> f32 {
    sat((foam * 1.2 + detail - 1.0) * 4.0)
}

/// RayEngine's amount for our foam `share` (0-1): ours settles at b / (b + l), theirs at b / l, so the same births and losses
/// give share / (1 - share); half is the surface covered, four fifths [`FOAM_MOST`].
#[must_use]
pub fn amount(share: f32) -> f32 {
    let s = share.clamp(0.0, 0.999);
    (s / (1.0 - s)).min(FOAM_MOST)
}

/// The whitewater's thickness in metres where the amount is `foam`: none up to 1, `height` at [`FOAM_MOST`], smooth between
/// (RayEngine `FoamThickness`).
#[must_use]
pub fn thickness(foam: f32, height: f32) -> f32 {
    let over = sat((foam - 1.0) / (FOAM_MOST - 1.0));
    height * over * over * (3.0 - 2.0 * over)
}

/// The share of light a roll `thickness` metres thick stops, the share it covers (RayEngine `WhitewaterCover`).
#[must_use]
pub fn whitewater_cover(thickness: f32) -> f32 {
    if thickness > 0.0 {
        1.0 - (-WHITEWATER_EXTINCTION * thickness).exp()
    } else {
        0.0
    }
}

/// The roll's slope over XZ from its change across the pixel (`tx`, `ty`) and the place's (`dx`, `dy`, metres): RayEngine's
/// `OceanWhitewaterSlope` differences the roll around the point; ours is made per pixel, so the pixel's neighbours stand in.
#[must_use]
pub fn roll_slope(tx: f32, ty: f32, dx: [f32; 2], dy: [f32; 2]) -> [f32; 2] {
    let det = dx[0] * dy[1] - dx[1] * dy[0];
    if det.abs() < 1e-12 {
        return [0.0; 2];
    }
    [((tx * dy[1] - ty * dx[1]) / det).clamp(-1.0, 1.0), ((ty * dx[0] - tx * dy[0]) / det).clamp(-1.0, 1.0)]
}
