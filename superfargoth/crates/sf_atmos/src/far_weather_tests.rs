//! The silhouette guard of BG-291: the far weather (rain curtains, fog by location) read across a far
//! ridge against the sky, per full-resolution pixel, by the cloud colour's path (`baked`: what the
//! composite read until 2026-12-15, the switch's off arm) and by the volume's, both against the march
//! at each pixel's own depth.

#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_possible_wrap, clippy::cast_sign_loss, clippy::manual_midpoint, clippy::trivially_copy_pass_by_ref, clippy::many_single_char_names, reason = "pixel counters; the shader's names")]

use glam::Vec3;

use crate::far_weather::{FarColumn, FarGrid, FarRay, in_fog, march, read};
use crate::fog::FogSegment;
use crate::froxel::FroxelSettings;

/// High at 1440p under DLSS Quality: rendered pixels, then the window cut out of it around the ridge.
const RENDER: (f32, f32) = (1707.0, 960.0); // tunables: const (fixture)
const X0: usize = 800; // tunables: const (fixture)
const Y0: usize = 420; // tunables: const (fixture)
const W: usize = 160; // tunables: const (fixture)
const H: usize = 80; // tunables: const (fixture)
/// Half the weather map (256 texels of 64 m).
const REACH: f32 = 8_192.0; // tunables: const (fixture)
const SKY: f32 = 1e30; // tunables: const (fixture)
/// The tangent of half the vertical field of view.
const TAN: f32 = 0.6; // tunables: const (fixture)

fn point(ray: (f32, f32), t: f32) -> (Vec3, f32) {
    // A fog region from 1.5 km on, 120 m high, and rain curtains between 2 and 6 km under cells.
    let (az, mu) = ray;
    let alt = 60.0 + mu * t;
    let smooth = |a: f32, b: f32, x: f32| { let x = ((x - a) / (b - a)).clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) };
    let fog = 4e-4 * smooth(1_500.0, 2_500.0, t) * (-alt / 120.0).min(2.0).exp();
    let rain = 3e-4 * smooth(2_000.0, 2_600.0, t) * (1.0 - smooth(5_000.0, 6_000.0, t)) * (0.6 + 0.4 * (az * t / 500.0).sin());
    let sigma = fog + rain;
    (Vec3::ONE * sigma, sigma)
}

fn column(grid: &FarGrid, ray: (f32, f32)) -> Vec<FarColumn> {
    march(grid, &FarRay { point: &|t| point(ray, t), haze: &|_| (Vec3::ZERO, Vec3::ONE, Vec3::ZERO) })
}

/// The ray through a rendered pixel position: (azimuth, vertical cosine).
fn ray(x: f32, y: f32) -> (f32, f32) {
    ((x / RENDER.0 * 2.0 - 1.0) * TAN * RENDER.0 / RENDER.1, (1.0 - y / RENDER.1 * 2.0) * TAN)
}

/// The scene: a ridge 4 km away with a gentle outline, the sky above it.
fn scene_t(x: i32, y: i32) -> f32 {
    let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
    let outline = 460.0 + 9.0 * ((x - 800.0) / 55.0).sin() + 0.12 * (x - 800.0);
    if y > outline { 4_000.0 } else { SKY }
}

/// The march straight to a distance, fine: the reference.
fn exact(ray: (f32, f32), d: f32) -> f32 {
    column(&FarGrid { slices: 128, reach: d.min(REACH) }, ray)[127].transmittance
}

/// `cloud_trace.wesl` into `cloud_composite.wesl`, the far weather in the cloud colour: traced to the
/// furthest depth of its checkerboard block's 6×6 window (S1), one distance, four taps by population.
fn baked() -> Vec<f32> {
    let far = 30_000.0;
    let texel = |hx: i32, hy: i32| {
        let (bx, by) = (hx.div_euclid(2) * 4 + 2, hy.div_euclid(2) * 4 + 2);
        let depth = (-3..=2).flat_map(|j| (-3..=2).map(move |i| (i, j))).map(|(i, j)| scene_t(bx + i, by + j)).fold(0.0, f32::max);
        let ray = ray(hx as f32 * 2.0 + 1.0, hy as f32 * 2.0 + 1.0);
        let c = column(&FarGrid { slices: 16, reach: depth.min(REACH) }, ray)[15];
        let opacity = 1.0 - c.transmittance;
        (c.transmittance, if opacity > 1e-4 { c.distance / opacity } else { depth.min(far) }, if depth >= far { far } else { depth })
    };
    let (ox, oy) = (X0 as i32 / 2 - 2, Y0 as i32 / 2 - 2);
    let (tw, th) = (W as i32 / 2 + 4, H as i32 / 2 + 4);
    let texels: Vec<_> = (0..th).flat_map(|y| (0..tw).map(move |x| (x, y))).map(|(x, y)| texel(ox + x, oy + y)).collect();
    pixels(|x, y| {
        let t = scene_t(x, y);
        let (hx, hy) = ((x as f32 + 0.5) / 2.0 - 0.5, (y as f32 + 0.5) / 2.0 - 0.5);
        let (fx, fy) = (hx - hx.floor(), hy - hy.floor());
        let (mut sums, mut weights) = ([0.0; 3], [0.0; 3]);
        for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let (mut c, dist, cut) = texels[((hy.floor() as i32 + j - oy) * tw + hx.floor() as i32 + i - ox) as usize];
            if dist > t * 1.02 + 10.0 {
                c = 1.0;
            }
            let w = (if i == 1 { fx } else { 1.0 - fx }) * (if j == 1 { fy } else { 1.0 - fy });
            let open = cut >= far;
            let own = if t >= SKY { open } else { !open && (cut - t).abs() <= 0.1 * t + 5.0 };
            for (s, on) in [own, open, true].into_iter().enumerate() {
                let w = if on { w } else { 0.0 };
                sums[s] += c * w;
                weights[s] += w;
            }
        }
        let pick = if weights[0] > 1e-4 { 0 } else if weights[1] > 1e-4 { 1 } else { 2 };
        sums[pick] / weights[pick]
    })
}

/// The volume at High's fog tiles, read at each pixel's own depth.
fn volume(slices: u32) -> Vec<f32> {
    let [tx, ty, _] = FroxelSettings::high().size;
    let (sx, sy) = (RENDER.0 / tx as f32, RENDER.1 / ty as f32);
    let grid = FarGrid { slices, reach: REACH };
    let (ox, oy) = ((X0 as f32 / sx) as i32 - 1, (Y0 as f32 / sy) as i32 - 1);
    let (tw, th) = ((W as f32 / sx) as i32 + 4, (H as f32 / sy) as i32 + 4);
    let tiles: Vec<_> = (0..th).flat_map(|y| (0..tw).map(move |x| (x, y))).map(|(x, y)| column(&grid, ray(((ox + x) as f32 + 0.5) * sx, ((oy + y) as f32 + 0.5) * sy))).collect();
    pixels(|x, y| {
        let (u, v) = ((x as f32 + 0.5) / sx - 0.5, (y as f32 + 0.5) / sy - 0.5);
        let (fx, fy) = (u - u.floor(), v - v.floor());
        let at = |i: i32, j: i32| read(&tiles[((v.floor() as i32 + j - oy) * tw + u.floor() as i32 + i - ox) as usize], &grid, scene_t(x, y)).transmittance;
        (at(0, 0) * (1.0 - fx) + at(1, 0) * fx) * (1.0 - fy) + (at(0, 1) * (1.0 - fx) + at(1, 1) * fx) * fy
    })
}

fn pixels(f: impl Fn(i32, i32) -> f32) -> Vec<f32> {
    (0..H).flat_map(|y| (0..W).map(move |x| (x, y))).map(|(x, y)| f((X0 + x) as i32, (Y0 + y) as i32)).collect()
}

/// What an image of the far weather gets wrong: the largest error (of 1), the largest jump of the error
/// between two pixels on the ridge side by side (a visible block edge; 0 where the reference has its
/// own edge too), and the median height and mean length in rendered pixels of the steps of the wrong band.
fn faults(image: &[f32], reference: &[f32]) -> (f32, f32, usize, f32) {
    let error = |x: usize, y: usize| image[y * W + x] - reference[y * W + x];
    let land = |x: usize, y: usize| scene_t((X0 + x) as i32, (Y0 + y) as i32) < SKY;
    let (mut worst, mut jump) = (0.0_f32, 0.0_f32);
    for y in 0..H {
        for x in 0..W {
            worst = worst.max(error(x, y).abs());
            for (nx, ny) in [(x + 1, y), (x, y + 1)] {
                if nx < W && ny < H && land(x, y) && land(nx, ny) {
                    jump = jump.max((error(x, y) - error(nx, ny)).abs());
                }
            }
        }
    }
    // The wrong band's lower edge per pixel column, and where it steps (columns without a band: none).
    let edge: Vec<Option<usize>> = (0..W).map(|x| (0..H).rev().find(|&y| land(x, y) && error(x, y).abs() > 0.05)).collect();
    let mut steps: Vec<usize> = edge.windows(2).filter_map(|e| Some(e[0]?.abs_diff(e[1]?))).filter(|&s| s > 0).collect();
    steps.sort_unstable();
    (worst, jump, steps.get(steps.len() / 2).copied().unwrap_or(0), W as f32 / (steps.len() + 1) as f32)
}

/// BG-291's guard: no step of the far weather along a silhouette. The baked path must fail it, or it
/// guards nothing.
#[test]
fn far_weather_has_no_blocks_along_a_ridge() {
    let reference = pixels(|x, y| exact(ray(x as f32 + 0.5, y as f32 + 0.5), scene_t(x, y)));
    let old = faults(&baked(), &reference);
    println!("cloud colour: worst {:.3}, jump {:.3}, steps {} px high, {:.1} px long (rendered; x1.5 on screen)", old.0, old.1, old.2, old.3);
    for slices in [16, 32] {
        let new = faults(&volume(slices), &reference);
        println!("volume, {slices} slices: worst {:.4}, jump {:.4}", new.0, new.1);
        if slices == crate::storm::STORM_SEGMENTS {
            assert!(new.0 < 0.03 && new.1 < 0.005, "{new:?}");
        }
    }
    assert!(old.1 > 0.1 && old.2 >= 4 && old.3 >= 4.0, "the guard misses the blocks of the cloud colour: {old:?}");
}

/// A column's slice ends are the march to them; past the reach it holds; inside the first slice it fades in.
#[test]
fn read_is_the_march_to_the_distance() {
    let grid = FarGrid { slices: 32, reach: REACH };
    let c = column(&grid, (0.1, 0.0));
    for s in [5, 20, 31] {
        let (a, b) = (read(&c, &grid, grid.boundary(s)), c[s as usize]);
        assert!((a.transmittance - b.transmittance).abs() < 1e-3 && (a.distance - b.distance).abs() < 5.0, "{s}");
    }
    assert_eq!(read(&c, &grid, 1e30), c[31]);
    assert_eq!(read(&c, &grid, 10.0), FarColumn::CLEAR);
}

/// The sun visibility takes the key light's haze in front of the curtain, and no fog leaves the far column.
#[test]
fn in_fog_masks_the_key_haze_and_keeps_the_column() {
    let far = FarColumn { light: Vec3::splat(0.5), transmittance: 0.4, key_haze: Vec3::splat(0.2), distance: 0.6 * 3_000.0 };
    let clear = |_: f32| FogSegment::CLEAR;
    let lit = in_fog(&far, &clear, 5_000.0, 1.0, true);
    assert_eq!((lit.light, lit.transmittance), (far.light, far.transmittance));
    assert!((in_fog(&far, &clear, 5_000.0, 0.0, true).light.x - 0.3).abs() < 1e-6);
    // Fog behind the curtain is dimmed by it, fog in front is not.
    let fog = |d: f32| FogSegment { light: Vec3::splat(d / 10_000.0), transmittance: 1.0 };
    assert!((in_fog(&far, &fog, 5_000.0, 1.0, true).light.x - (0.3 + 0.5 + 0.4 * 0.2)).abs() < 1e-6);
}
