//! M4 (`water-seams.md` "2. The draw"): the CPU twin of the clipmap drawing the water level map.
//! Lines across the 72 m shore window's rim, with the sea's analytic surface on both sides of
//! the blend, calm and at 22 m/s wind, with a 2 m/s current in the sim's flow channel: the drawn
//! height (the map's sim surface inside the window, the sea's function where the weight is 0,
//! blended by weight with the map's two-level LOD blend) has no step above 5 mm.

#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss, clippy::cast_sign_loss, clippy::cast_possible_wrap, clippy::float_cmp)]

use glam::{DVec2, Vec2};
use sf_coords::WorldPos;

use crate::level_map::{LevelMapLayout, MapGrid, surface_height};
use crate::spectrum::{Cascades, SpectrumParams, WindInput};
use crate::twin::WaveTwin;

/// The clipmap's vertex spacing at render-space `p` for a camera at `camera` (High: 10 rings of
/// 128 quads from 0.03125 m, `water_common.wesl` `ring_spacing` / `clipmap_xz`).
fn clipmap_spacing(p: DVec2, camera: DVec2) -> f32 {
    let (base, quads, rings) = (0.03125_f64, 128.0_f64, 10_u32);
    let d = (p - camera).abs();
    let half = 0.5 * quads * base;
    let r = ((d.x.max(d.y) / half).max(1.0).log2().ceil()).clamp(0.0, f64::from(rings - 1)) as u32;
    (base * 2f64.powi(r as i32)) as f32
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn sea(wind: f32) -> WaveTwin {
    let params = SpectrumParams { wind: WindInput { speed: wind, toward: Vec2::new(0.8, 0.6) }, ..SpectrumParams::default() };
    let mut twin = WaveTwin::new(&params, &Cascades::default(), 42, 1, 32);
    twin.evaluate(0.0);
    twin
}

const DOMAIN: f64 = 72.0;
const SEA_LEVEL: f32 = 0.0;

/// The sim's surface inside the window: the sea's surface plus a 0.08 m set-up bump that folds to
/// zero at the window rim (the rim matches the sea; J2-J3 relax it there), with a 2 m/s current.
fn sim_setup(p: DVec2) -> f32 {
    let e = (0.5 * DOMAIN - p.x.abs().max(p.y.abs())) as f32;
    if e <= 0.0 { return 0.0; }
    let r = (p.x.abs().max(p.y.abs()) / (0.5 * DOMAIN)) as f32;
    0.08 * (1.0 - r * r)
}

/// The map as M3's shore input writes it: per level and texel inside the window's mask
/// (`domain_mask` x fade, weight 0 texels left at the sea default), the sim surface in A, the
/// current in B.
fn build_map(layout: LevelMapLayout, eye: DVec2, ocean: &WaveTwin) -> MapGrid {
    let mut map = MapGrid::new(layout, SEA_LEVEL);
    for level in 0..layout.levels {
        let n = layout.texels;
        for z in 0..n {
            for x in 0..n {
                let centre = layout.texel_centre(level, eye, [i64::from(x), i64::from(z)]);
                let local = centre - eye;
                let e = (0.5 * DOMAIN - local.x.abs().max(local.y.abs())) as f32;
                let weight = smoothstep(0.1, 3.0, e);
                if weight <= 0.0 {
                    continue;
                }
                let at = WorldPos::from_f64(glam::DVec3::new(centre.x, 0.0, centre.y));
                let o = ocean.sample(at).height;
                let level_y = o + sim_setup(local);
                map.write(level, [x, z], [level_y - SEA_LEVEL, -2.0 - SEA_LEVEL, weight, -1.0], [2.0, 0.0, 0.0, 1.0]);
            }
        }
    }
    map
}

/// The drawn height at `p` (the vertical part of `water_common.wesl` `surface_at`'s mix; the map
/// side's `K x chop` is the sim surface already in the map).
fn drawn(map: &MapGrid, ocean: &WaveTwin, eye: DVec2, p: DVec2) -> (f32, f32, f32) {
    let footprint = clipmap_spacing(p, eye);
    let m = map.sample(eye, p, footprint);
    let at = WorldPos::from_f64(glam::DVec3::new(p.x, 0.0, p.y));
    let o = ocean.sample(at).height;
    (surface_height(o, m.level, m.weight), o, m.weight)
}

/// Lines across the window rim (x from -42 to 42 at several z, and z likewise): in calm and at
/// 22 m/s wind, the drawn height changes by less than 5 mm between 1 cm samples, the window's
/// surface really is drawn inside (the 0.08 m set-up shows), the sea's function alone outside
/// (weight 0), and the map's flow channel carries the 2 m/s current.
#[test]
fn lines_across_the_window_rim_have_no_step_above_5_mm() {
    let layout = LevelMapLayout { levels: 6, texels: 256, finest: 0.05 };
    let eye = DVec2::ZERO;
    for (name, wind) in [("calm", 0.0_f32), ("22 m/s", 22.0_f32)] {
        let ocean = sea(wind);
        let map = build_map(layout, eye, &ocean);
        let step = 0.01;
        let (mut worst, mut inside_seen, mut outside_seen, mut max_deviation) = (0.0_f32, 0, 0, 0.0_f32);
        let mut lines: Vec<(DVec2, DVec2)> = Vec::new();
        for z in [-30.0_f64, -12.0, 0.0, 12.0, 30.0] {
            lines.push((DVec2::new(-42.0, z), DVec2::new(42.0, z)));
            lines.push((DVec2::new(z, -42.0), DVec2::new(z, 42.0)));
        }
        for (a, b) in lines {
            let len = (b - a).length();
            let count = (len / step).round() as i64;
            let mut prev: Option<f32> = None;
            for k in 0..=count {
                let p = a + (b - a) * (k as f64 / count as f64);
                let (h, o, w) = drawn(&map, &ocean, eye, p);
                if let Some(last) = prev {
                    worst = worst.max((h - last).abs());
                }
                prev = Some(h);
                if w > 0.99 {
                    inside_seen += 1;
                    max_deviation = max_deviation.max(h - o);
                }
                if w == 0.0 {
                    outside_seen += 1;
                    assert_eq!(h, o, "{name}: outside the window the sea's own function must answer at {p:?}");
                }
            }
        }
        assert!(inside_seen > 0 && outside_seen > 0, "{name}: the lines never crossed the rim");
        assert!(max_deviation > 0.07, "{name}: the window's sim surface is not drawn inside (max deviation {max_deviation} m)");
        assert!(worst < 0.005, "{name}: height step {worst} m across the rim exceeds 5 mm");
        // The flow channel reads back the sim's 2 m/s current where the window owns the water.
        let m = map.sample(eye, DVec2::new(0.0, 0.0), 0.05);
        assert_eq!(m.flow, [2.0, 0.0], "{name}: the map's flow channel");
        assert_eq!(m.weight, 1.0, "{name}: the window centre's weight");
    }
}

/// The two-level LOD blend (`water_common.wesl` `map_sample`): as a vertex footprint grows across
/// the map's levels, the sampled surface stays continuous (no step when the chosen level changes).
#[test]
fn the_map_lod_blend_stays_continuous_as_the_footprint_grows() {
    let layout = LevelMapLayout { levels: 6, texels: 256, finest: 0.05 };
    let eye = DVec2::ZERO;
    let ocean = sea(22.0);
    let map = build_map(layout, eye, &ocean);
    let p = DVec2::new(0.0, 0.0);
    let mut prev: Option<f32> = None;
    let mut footprint = 0.05_f32;
    while footprint < 1.6 {
        let h = map.sample(eye, p, footprint).level;
        if let Some(last) = prev {
            assert!((h - last).abs() < 0.005, "LOD step {} m at footprint {footprint}", (h - last).abs());
        }
        prev = Some(h);
        footprint *= 1.05;
    }
}

/// M2: a point outside a level's window never reads that level's toroidal copy of another place: a window written into
/// level 0 alone is not seen one level-0 side away, and past the coarsest level's window the map is the sea default
/// even where the coarsest level's texels hold water.
#[test]
fn the_map_never_reads_a_wrapped_copy_of_another_place() {
    let layout = LevelMapLayout::default();
    let eye = DVec2::ZERO;
    let mut map = MapGrid::new(layout, SEA_LEVEL);
    let n = layout.texels;
    let water = [0.5, -1.0, 1.0, 0.0];
    // Level 0: water on every texel within 1 m of the eye.
    for z in 0..n {
        for x in 0..n {
            let local = DVec2::new(f64::from(x) + 0.5, f64::from(z) + 0.5);
            let at = (local + corner(&layout, 0, eye)) * layout.texel_size(0);
            if at.length() < 1.0 {
                map.write(0, layout.toroidal([i64::from(x), i64::from(z)]), water, [0.0, 0.0, 0.0, 0.0]);
            }
        }
    }
    assert_eq!(map.sample(eye, DVec2::ZERO, 0.05).weight, 1.0, "the window reads at the eye");
    let copy = DVec2::new(layout.side(0), 0.0);
    assert_eq!(map.sample(eye, copy, 0.05).weight, 0.0, "one level-0 side away there is no copy of it");
    // The coarsest level full of water: the map ends at its window.
    let last = layout.levels - 1;
    for z in 0..n {
        for x in 0..n {
            map.write(last, [x, z], water, [0.0, 0.0, 0.0, 0.0]);
        }
    }
    assert_eq!(map.sample(eye, DVec2::new(0.4 * layout.side(last), 0.0), 0.05).weight, 1.0, "inside the coarsest window");
    assert_eq!(map.sample(eye, DVec2::new(0.6 * layout.side(last), 0.0), 0.05).weight, 0.0, "past the coarsest window: the sea");
}

/// World XZ / texel size of level `level`'s local texel (0, 0) low corner for `eye`.
fn corner(layout: &LevelMapLayout, level: u32, eye: DVec2) -> DVec2 {
    let o = layout.origin(level, eye);
    DVec2::new(o[0] as f64, o[1] as f64)
}
