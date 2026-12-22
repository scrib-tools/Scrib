//! The far forest's crown texture (spec `superfargoth/docs/specs/big-world-rendering.md` "T2 in the terrain", rule 2):
//! a stand from above, made in code. The ground's shader compares its heights with the cover, `h > 1 - C`, so they are
//! ranks and not metres: on every mip each value is as common as any other, and exactly `C` of the texels pass.

use crate::hash::Stream;

/// Crowns along the texture's edge.
// tunables: const (layout: the period the pattern repeats with, against 1.4 MB with mips)
pub const CROWNS: u32 = 32;
/// Texels across the mean crown on the finest mip, a power of two.
// tunables: const (layout: past the impostors a crown is a few pixels wide)
pub const TEXELS_PER_CROWN: u32 = 16;

/// The crown texture, `Rgba8Unorm`, periodic: height rank, normal x and z as `0.5 + 0.5 n`, tint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrownTexture {
    /// Texels along the edge of the finest mip.
    pub size: u32,
    /// Finest first, down to one texel; each row by row.
    pub mips: Vec<Vec<[u8; 4]>>,
}

/// One texel before its height becomes a rank.
#[derive(Clone, Copy, Default)]
struct Raw {
    height: f32,
    normal: [f32; 2],
    tint: f32,
}

#[derive(Clone, Copy)]
struct Crown {
    /// Centre in its cell and radius, in cells.
    at: [f32; 2],
    radius: f32,
    top: f32,
    tint: f32,
}

impl CrownTexture {
    /// The stand of `seed`: one crown a grid cell, off its middle, of its own size, height and tint.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut rng = Stream::new(seed);
        let crowns: Vec<Crown> = (0..CROWNS * CROWNS)
            .map(|_| Crown {
                at: [0.15 + 0.7 * rng.unit(), 0.15 + 0.7 * rng.unit()],
                radius: 0.5 + 0.25 * rng.unit(),
                top: 0.6 + 0.4 * rng.unit(),
                tint: rng.unit(),
            })
            .collect();
        let size = CROWNS * TEXELS_PER_CROWN;
        let mut raw: Vec<Raw> = (0..size * size).map(|i| texel(&crowns, i % size, i / size)).collect();
        let mut mips = vec![ranked(&raw)];
        let mut n = size as usize;
        while n > 1 {
            let half = n / 2;
            raw = (0..half * half)
                .map(|i| {
                    let at = 2 * (i / half) * n + 2 * (i % half);
                    mean(&[raw[at], raw[at + 1], raw[at + n], raw[at + n + 1]])
                })
                .collect();
            mips.push(ranked(&raw));
            n = half;
        }
        Self { size, mips }
    }
}

/// The highest crown over texel `(x, z)`; between the crowns the least low one, so that ranks go on down there.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_wrap, reason = "a few hundred texels")]
fn texel(crowns: &[Crown], x: u32, z: u32) -> Raw {
    let (cx, cz) = (x / TEXELS_PER_CROWN, z / TEXELS_PER_CROWN);
    let within = |v: u32| ((v % TEXELS_PER_CROWN) as f32 + 0.5) / TEXELS_PER_CROWN as f32;
    let mut best = Raw { height: f32::NEG_INFINITY, ..Raw::default() };
    for (dz, dx) in (-1..=1).flat_map(|dz| (-1..=1).map(move |dx| (dz, dx))) {
        let cell = |c: u32, d: i32| (c as i32 + d).rem_euclid(CROWNS as i32).cast_unsigned();
        let c = crowns[(cell(cz, dz) * CROWNS + cell(cx, dx)) as usize];
        let away = [within(x) - c.at[0] - dx as f32, within(z) - c.at[1] - dz as f32].map(|v| v / c.radius);
        let r2 = away[0] * away[0] + away[1] * away[1];
        let height = c.top * (1.0 - r2);
        if height > best.height {
            // The normal of a dome; its rim never turns fully sideways.
            let steep = 0.95 / r2.sqrt().max(0.95);
            best = Raw { height, normal: away.map(|v| v * steep), tint: c.tint };
        }
    }
    best
}

fn mean(of: &[Raw; 4]) -> Raw {
    let sum = |f: fn(&Raw) -> f32| of.iter().map(f).sum::<f32>() / 4.0;
    Raw { height: sum(|r| r.height), normal: [sum(|r| r.normal[0]), sum(|r| r.normal[1])], tint: sum(|r| r.tint) }
}

/// Texels with their height as a rank over the whole mip: 256 steps, each equally common.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped to a byte")]
fn ranked(raw: &[Raw]) -> Vec<[u8; 4]> {
    let mut order: Vec<usize> = (0..raw.len()).collect();
    order.sort_unstable_by(|a, b| raw[*a].height.total_cmp(&raw[*b].height).then(a.cmp(b)));
    let mut out = vec![[0; 4]; raw.len()];
    let byte = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    for (rank, i) in order.into_iter().enumerate() {
        let r = raw[i];
        out[i] = [
            ((2 * rank + 1) * 128 / raw.len()) as u8,
            byte(0.5 + 0.5 * r.normal[0]),
            byte(0.5 + 0.5 * r.normal[1]),
            byte(r.tint),
        ];
    }
    out
}

#[cfg(test)]
#[allow(clippy::cast_precision_loss, reason = "at most 512² texels")]
mod tests {
    use super::*;
    use crate::canopy_math;

    /// Mips a crown is still thresholded on: one of 1 pixel and less is drawn as plain cover.
    fn thresholded(t: &CrownTexture) -> impl Iterator<Item = (u32, &Vec<[u8; 4]>)> {
        (0..=TEXELS_PER_CROWN.ilog2()).zip(&t.mips)
    }

    /// Rule 2: `h > 1 - C` covers `C`, on each mip that is thresholded; a mip that averaged the heights would not.
    #[test]
    fn a_threshold_covers_exactly_the_cover_on_every_mip() {
        let t = CrownTexture::new(3);
        assert_eq!(t.mips.len(), 10, "512 texels down to one");
        for (mip, texels) in thresholded(&t) {
            assert_eq!(texels.len(), (t.size as usize >> mip).pow(2));
            for cover in [0.02, 0.1, 0.25, 0.5, 0.75, 0.9, 0.98] {
                let over = texels.iter().filter(|p| f32::from(p[0]) / 255.0 > 1.0 - cover).count();
                let share = over as f32 / texels.len() as f32;
                assert!((share - cover).abs() < 0.006, "mip {mip}: {share} of the ground under crowns, cover {cover}");
            }
        }
    }

    /// The soft edge and the change to plain cover keep the mean too, for crowns of any size on screen.
    #[test]
    fn the_soft_edge_keeps_the_mean_cover() {
        let t = CrownTexture::new(4);
        for (mip, texels) in thresholded(&t) {
            for crown_px in [0.5, 1.0, 1.4, 2.0, 3.0, 8.0] {
                for cover in [0.0, 0.02, 0.2, 0.5, 0.8, 0.98, 1.0] {
                    let sum: f64 = texels.iter().map(|p| f64::from(canopy_math::mask(f32::from(p[0]) / 255.0, cover, crown_px))).sum();
                    let mean = sum / texels.len() as f64;
                    assert!((mean - f64::from(cover)).abs() < 0.006, "mip {mip}, {crown_px} px, cover {cover}: {mean}");
                }
            }
        }
    }

    /// The pattern repeats without a seam: across the edge neighbours differ no more than inside.
    #[test]
    fn the_texture_is_periodic() {
        let t = CrownTexture::new(5);
        let n = t.size as usize;
        let h = |x: usize, z: usize| f64::from(t.mips[0][z * n + x][0]);
        let step = |a: usize, b: usize| (0..n).map(|z| (h(a, z) - h(b, z)).abs()).sum::<f64>() / n as f64;
        let inside: f64 = (1..n).map(|x| step(x - 1, x)).fold(0.0, f64::max);
        assert!(step(n - 1, 0) <= inside, "{} across the edge, at most {inside} inside", step(n - 1, 0));
    }
}
