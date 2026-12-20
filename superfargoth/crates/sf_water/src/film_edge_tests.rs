//! The wet edge of a thin film, as the water draw finds it per pixel (owner look 2026-12-20: "the wave climbing up the
//! beach is jagged close to the camera, much more than in Swash"). A straight wet edge crosses a simulated square's cells
//! (4.7-7 cm, turned 9 deg against the world) at an angle; the edge is where the film's cover reaches one half. Swash
//! reads the depth per pixel through a cubic B-spline over its cells (`render/materials/water.wgsl:9,167`); we read the
//! water level map, which the shore composes from that same B-spline at 5 cm texels. Read bilinearly (the map's
//! `map_sample`), the edge is a polyline with a kink per texel; read through a second B-spline (`map_depth_smooth`,
//! twin [`MapGrid::depth_smooth`]), it is as smooth as Swash's. Measured: the largest step of the edge between pixel
//! rows 1 cm apart and the largest bend off the straight line (Swash's own staircase from its cells included).

#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss, clippy::cast_sign_loss, clippy::cast_possible_wrap, clippy::many_single_char_names, clippy::cast_lossless)]

use glam::DVec2;

use crate::level_map::{LevelMapLayout, MapGrid, bspline_weights, film_cover};

/// The simulated square: `cells` per side over 72 m, turned `turn` radians against the world, centred on the origin.
struct Solver {
    cells: usize,
    dx: f64,
    turn: f64,
    depth: Vec<f64>,
}

impl Solver {
    fn new(cells: usize, turn: f64, profile: impl Fn(DVec2) -> f64) -> Self {
        let dx = 72.0 / cells as f64;
        let mut s = Self { cells, dx, turn, depth: vec![0.0; cells * cells] };
        for j in 0..cells {
            for i in 0..cells {
                let local = DVec2::new((i as f64 + 0.5 - 0.5 * cells as f64) * dx, (j as f64 + 0.5 - 0.5 * cells as f64) * dx);
                s.depth[j * cells + i] = profile(DVec2::from_angle(turn).rotate(local));
            }
        }
        s
    }

    /// Swash's `sample_smooth` over the cells at world `p` (`render/common.wgsl:19-36`: a cubic B-spline).
    fn smooth(&self, p: DVec2) -> f64 {
        let local = DVec2::from_angle(-self.turn).rotate(p);
        let q = local / self.dx + DVec2::splat(0.5 * self.cells as f64 - 0.5);
        let i = q.floor();
        let (wx, wz) = (bspline_weights(q.x - i.x), bspline_weights(q.y - i.y));
        let mut d = 0.0;
        for (dz, wz) in wz.iter().enumerate() {
            for (dx, wx) in wx.iter().enumerate() {
                let x = (i.x as i64 + dx as i64 - 1).clamp(0, self.cells as i64 - 1) as usize;
                let z = (i.y as i64 + dz as i64 - 1).clamp(0, self.cells as i64 - 1) as usize;
                d += wz * wx * self.depth[z * self.cells + x];
            }
        }
        d
    }
}

/// Largest step between neighbouring rows and largest bend off the least-squares line of an edge `s(t)`, m.
fn edge_quality(edge: &[(f64, f64)]) -> (f64, f64) {
    let n = edge.len() as f64;
    let (mt, ms) = (edge.iter().map(|e| e.0).sum::<f64>() / n, edge.iter().map(|e| e.1).sum::<f64>() / n);
    let b = edge.iter().map(|e| (e.0 - mt) * (e.1 - ms)).sum::<f64>() / edge.iter().map(|e| (e.0 - mt).powi(2)).sum::<f64>();
    let bend = edge.iter().map(|e| (e.1 - ms - b * (e.0 - mt)).abs()).fold(0.0, f64::max);
    let step = edge.windows(2).map(|w| (w[1].1 - w[0].1).abs()).fold(0.0, f64::max);
    (step, bend)
}

/// The edge along rows 1 cm apart over 3 m: per row, where the cover first reaches 0.5 marching up the normal `n`.
fn edge_of(n: DVec2, depth: impl Fn(DVec2) -> f64) -> Vec<(f64, f64)> {
    let t_dir = n.perp();
    (0..300)
        .map(|k| {
            let t = f64::from(k) * 0.01;
            let cover = |s: f64| f64::from(film_cover(depth(n * s + t_dir * t) as f32)) - 0.5;
            let mut s = -0.25;
            while cover(s + 0.0005) < 0.0 && s < 0.25 {
                s += 0.0005;
            }
            let (c0, c1) = (cover(s), cover(s + 0.0005));
            (t, s + 0.0005 * (-c0 / (c1 - c0).max(1e-12)).clamp(0.0, 1.0))
        })
        .collect()
}

/// The thin film's wet edge read through a B-spline of the map is as smooth as Swash's per-pixel B-spline over its cells;
/// the bilinear map read bends it by up to a texel's kink. Prints every arm.
#[test]
fn the_film_edge_read_through_the_maps_b_spline_is_as_smooth_as_swashs() {
    let layout = LevelMapLayout { levels: 2, texels: 512, finest: 0.05 };
    let eye = DVec2::ZERO;
    for cells in [1024_usize, 1536] {
        for (name, tip) in [("ramp", 0.0), ("bore tip 4 mm", 0.004)] {
            // The edge runs 25 deg off the world's axes; the water deepens 12 cm per metre inland of it.
            let n = DVec2::from_angle(25f64.to_radians());
            let profile = move |p: DVec2| {
                let s = n.dot(p);
                if s > 0.0 { tip + 0.12 * s } else { 0.0 }
            };
            let solver = Solver::new(cells, (-9f64).to_radians(), profile);
            // The shore's compose: the B-spline at each level-0 texel centre (`shore_level_map.wesl` `water_level_at`).
            let mut map = MapGrid::new(layout, 0.0);
            let n_tex = layout.texels as i64;
            for z in 0..n_tex {
                for x in 0..n_tex {
                    let cell = [x, z];
                    let c = layout.texel_centre(0, eye, cell);
                    if c.length() > 4.0 {
                        continue;
                    }
                    let d = solver.smooth(c) as f32;
                    map.write(0, layout.toroidal(cell), [d, 0.0, 1.0, -1.0], [0.0, 0.0, 0.0, 1.0]);
                }
            }
            let swash = edge_quality(&edge_of(n, |p| solver.smooth(p)));
            let bilinear = edge_quality(&edge_of(n, |p| {
                let s = map.sample(eye, p, 0.0);
                f64::from(s.level - s.ground)
            }));
            let smooth = edge_quality(&edge_of(n, |p| f64::from(map.depth_smooth(eye, p).expect("held"))));
            println!(
                "{cells}² cells, {name}: max step between 1 cm rows / max bend, mm: Swash {:.2} / {:.2}, map bilinear {:.2} / {:.2}, map B-spline {:.2} / {:.2}",
                swash.0 * 1e3,
                swash.1 * 1e3,
                bilinear.0 * 1e3,
                bilinear.1 * 1e3,
                smooth.0 * 1e3,
                smooth.1 * 1e3
            );
            assert!(smooth.0 <= swash.0.max(0.5e-3) * 1.5, "{cells} {name}: the map's B-spline edge steps {:.2} mm per row, Swash {:.2}", smooth.0 * 1e3, swash.0 * 1e3);
            assert!(smooth.1 <= swash.1.max(0.5e-3) * 1.5, "{cells} {name}: the map's B-spline edge bends {:.2} mm, Swash {:.2}", smooth.1 * 1e3, swash.1 * 1e3);
        }
    }
}

/// Swash's share of the sideways chop at `depth` (`water.wgsl:148`, `smoothstep(0.35, 1.0, depth)`).
fn swash_shift(depth: f64) -> f64 {
    let t = ((depth - 0.35) / 0.65).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `water_local_swell.wesl` `ocean_attenuation` for one cascade of typical wavenumber `k`, no foam, open water (Swash
/// `ocean_attenuation`).
fn attenuation(depth: f64, k: f64) -> f64 {
    let kd = (k * depth.max(0.0)).min(20.0);
    let w = (kd * kd.tanh()).sqrt();
    let energy = if w < 1.0 { 0.5 * w * w } else { 1.0 - 0.5 * (2.0 - w) * (2.0 - w) };
    let grown = if w >= 2.0 { 1.0 } else { energy.sqrt() };
    let settled = 1.0 - (-depth.max(0.0) / 0.08).exp();
    settled * grown
}

/// The sideways chop the clipmap's vertices carry near the wet edge on `level-swash`'s sea (5 m/s): per depth, the rms
/// horizontal displacement summed over the cascades at their `ocean_attenuation`, before (all of it) and after Swash's
/// `smoothstep(0.35, 1.0, depth)` (`water.wgsl:148`). Ruled out as the jagged edge's cause: under 0.2 mm at 1 cm deep.
#[test]
#[ignore = "measurement: the sideways chop at the wet edge"]
fn measure_the_sideways_chop_at_the_wet_edge() {
    use crate::spectrum::{Cascades, SpectrumParams, WindInput};
    use crate::twin::WaveTwin;
    use glam::Vec2;
    let cascades = Cascades::default();
    let params = SpectrumParams { wind: WindInput { speed: 5.0, toward: Vec2::new(1.0, 0.0) }, ..SpectrumParams::default() };
    let count = cascades.len().min(4);
    let mut twin = WaveTwin::new(&params, &cascades, 42, count, 64);
    twin.evaluate(10.0);
    let rms: Vec<(f64, f64)> = twin
        .cascades
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let size = f64::from(cascades.size(i));
            let (lo, hi) = cascades.band(i);
            let lo = if lo > 0.0 { lo } else { std::f64::consts::TAU / size };
            let hi = if hi.is_finite() { hi } else { std::f64::consts::TAU / (size / 32.0) };
            let mut sum = 0.0;
            for j in 0..64 {
                for i in 0..64 {
                    let d = c.displacement(Vec2::new(i as f32 / 64.0, j as f32 / 64.0));
                    sum += f64::from(d.length_squared());
                }
            }
            ((lo * hi).sqrt(), (sum / 4096.0).sqrt())
        })
        .collect();
    for (k, r) in &rms {
        println!("cascade k {k:.2} rad/m: rms sideways {:.1} mm", r * 1e3);
    }
    for depth in [0.002, 0.005, 0.01, 0.02, 0.05, 0.1, 0.3, 0.6] {
        let ours = rms.iter().map(|(k, r)| (attenuation(depth, *k) * r).powi(2)).sum::<f64>().sqrt();
        let swash = ours * swash_shift(depth);
        println!("depth {:>5.0} mm: sideways rms ours {:.2} mm, Swash {:.2} mm", depth * 1e3, ours * 1e3, swash * 1e3);
    }
}
