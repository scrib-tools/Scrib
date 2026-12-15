//! Low clouds in front of far terrain (BG-291): the CPU twin of the cloud tap rule of `sf_atmos_bevy`'s
//! `cloud_composite.wesl` and of `cut_encode` in `bank_edges.wesl` (change both together).
//!
//! A cloud trace texel marches to the FURTHEST surface of its window. Over a ridge and the sky behind it that is the
//! sky: its clouds lie mostly behind the ridge, so the ridge's pixels dropped them and, with no other texel of their
//! own depth in reach, showed no cloud at all: a low cloud in front of a ridge stopped short of its outline in steps of
//! a texel block. The standard of low-resolution clouds (UE5's volumetric clouds and Nubis: min and max depth per
//! low-resolution texel, depth-aware upsample; Hillaire 2020), which [`crate::bank_edges`] gave the ground fog: the
//! trace also keeps the clouds up to the window's NEAREST surface, and a pixel takes the value that stops at its own.

use crate::temporal::same_population;

/// The clouds one resolved texel holds for one ray length: what they let through, and their mean distance (m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clouds {
    pub transmittance: f32,
    pub distance: f32,
}

/// One texel of the resolved clouds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Texel {
    /// The furthest surface's distance, `far` or more for the sky.
    pub cut: f32,
    /// The clouds up to it.
    pub clouds: Clouds,
    /// The nearest surface's distance, and the clouds up to it.
    pub near: f32,
    pub near_clouds: Clouds,
}

/// The cut depth (whole meters, rounded up) with the near clouds' distance as a share of the nearest surface's.
#[must_use]
pub fn cut_encode(cut: f32, near_share: f32) -> f32 {
    cut.ceil() + near_share.clamp(0.0, 0.99)
}

/// [`cut_encode`]'s share.
#[must_use]
pub fn cut_near_share(v: f32) -> f32 {
    v.fract()
}

/// The clouds' transmittance at a pixel whose surface is `scene` m away (`None`: sky), over its four `(bilinear weight,
/// texel)` taps. `near_edges` off: the old rule.
#[must_use]
pub fn upsample(scene: Option<f32>, taps: &[(f32, Texel)], far: f32, near_edges: bool) -> f32 {
    let (mut sums, mut weights) = ([0.0f32; 3], [0.0f32; 3]);
    for &(w, t) in taps {
        let open = t.cut >= far;
        let mut own = scene.is_none() && open;
        let mut value = t.clouds.transmittance;
        if let Some(d) = scene {
            if t.clouds.distance > d * 1.02 + 10.0 {
                value = 1.0;
            }
            own = !open && same_population(t.cut, d, far);
            if near_edges && !own && same_population(t.near, d, far) {
                (own, value) = (true, t.near_clouds.transmittance);
            }
        }
        for (i, on) in [own, open, true].into_iter().enumerate() {
            let w = if on { w } else { 0.0 };
            sums[i] += value * w;
            weights[i] += w;
        }
    }
    let i = weights.iter().position(|w| *w > 1e-4).unwrap_or(2);
    sums[i] / weights[i]
}

#[cfg(test)]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]
mod tests {
    use super::*;
    use crate::temporal::depth_window;

    const FAR: f32 = 50_000.0;
    const FULL: [u32; 2] = [96, 64];
    const HALF: [u32; 2] = [48, 32];

    /// The first sighting in small: a sloping ridge 1.4 km away in front of the sky, a hill at 600 m below it.
    fn scene(x: i32, y: i32) -> Option<f32> {
        let (x, y) = (x.clamp(0, FULL[0] as i32 - 1) as f32, y.clamp(0, FULL[1] as i32 - 1) as f32);
        if y > 46.0 + 0.2 * x {
            Some(600.0)
        } else if y > 12.0 + 0.35 * x {
            Some(1_400.0)
        } else {
            None
        }
    }

    /// A low cloud from 800 m on, the overcast deck far above behind it.
    fn clouds(surface: Option<f32>) -> Clouds {
        match surface {
            Some(d) => Clouds { transmittance: (-(d - 800.0).max(0.0) * 0.002).exp(), distance: if d > 800.0 { d.midpoint(800.0) } else { d } },
            None => Clouds { transmittance: 0.02, distance: 8_000.0 },
        }
    }

    /// The largest error of the clouds over the ridge's, the hill's and the sky's pixels.
    fn worst(near_edges: bool) -> [f32; 3] {
        let distance = |s: Option<f32>| s.unwrap_or(FAR);
        let texel = |hx: i32, hy: i32| {
            let block = [(hx.clamp(0, HALF[0] as i32 - 1) / 2) as u32, (hy.clamp(0, HALF[1] as i32 - 1) / 2) as u32];
            let w = depth_window(block, 0, HALF, FULL, true, true);
            let mut seen: Vec<Option<f32>> = (w.min[1]..=w.max[1]).flat_map(|y| (w.min[0]..=w.max[0]).map(move |x| scene(x, y))).collect();
            seen.sort_by(|a, b| distance(*a).total_cmp(&distance(*b)));
            let (near, cut) = (seen[0], seen[seen.len() - 1]);
            Texel { cut: distance(cut), clouds: clouds(cut), near: distance(near), near_clouds: clouds(near) }
        };
        let mut out = [0.0f32; 3];
        for y in 4..FULL[1] as i32 - 4 {
            for x in 4..FULL[0] as i32 - 4 {
                let h = [x as f32 * 0.5 - 0.25, y as f32 * 0.5 - 0.25]; // pixel centre in half-res texels
                let (b, f) = (h.map(|v| v.floor() as i32), h.map(|v| v - v.floor()));
                let taps: Vec<(f32, Texel)> = [(0, 0), (1, 0), (0, 1), (1, 1)]
                    .map(|(i, j)| {
                        let w = (if i == 0 { 1.0 - f[0] } else { f[0] }) * (if j == 0 { 1.0 - f[1] } else { f[1] });
                        (w, texel(b[0] + i, b[1] + j))
                    })
                    .to_vec();
                let s = scene(x, y);
                let kind = s.map_or(2, |d| usize::from(d < 1_000.0));
                out[kind] = out[kind].max((upsample(s, &taps, FAR, near_edges) - clouds(s).transmittance).abs());
            }
        }
        out
    }

    #[test]
    fn a_low_cloud_reaches_the_outline_of_the_ridge_behind_it() {
        let [ridge, hill, sky] = worst(true);
        assert!(ridge < 0.01 && hill < 0.01 && sky < 0.01, "ridge {ridge}, hill {hill}, sky {sky}");
        let [ridge, ..] = worst(false);
        assert!(ridge > 0.5, "the old rule left ridge pixels without the cloud ({ridge}): else this guards nothing");
    }

    #[test]
    fn the_packed_share_keeps_the_cut_s_class() {
        for (cut, share) in [(FAR, 0.0), (FAR, 1.0), (1_400.3, 0.62), (3.0, 0.5)] {
            let v = cut_encode(cut, share);
            assert_eq!(v >= FAR, cut >= FAR, "{cut}");
            assert!(same_population(v, cut, FAR));
            assert!((cut_near_share(v) - share.min(0.99)).abs() < 0.005, "{cut} {share}: {}", cut_near_share(v));
        }
    }
}
