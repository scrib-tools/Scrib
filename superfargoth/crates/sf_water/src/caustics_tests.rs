//! Exact tests of the caustics twin (spec `water-caustics.md` U5 "Test").

use std::f32::consts::{FRAC_1_SQRT_2, TAU};

use glam::{Vec2, Vec3, Vec4};

use crate::caustics::{
    CausticsSettings, CausticsSurface, MIP_PLANE_M, MipBlend, PlaneMix, fade, flat_refracted, key_light, landing, landing_parts, lookup_uv, mip_max_lod,
    MAX_DISC_TEXELS, disc_weight, normal_from_slopes, plane_depths, soften, splat, sun_disc_radius, sun_share, view_fade,
};
use crate::underwater::WATER_IOR;

const TILE: f32 = 4.0;

fn flat(n: usize) -> CausticsSurface {
    CausticsSurface::from_fn(n, TILE, |_| (Vec3::ZERO, Vec4::ZERO))
}

fn mean(field: &[f32]) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let n = field.len() as f64;
    field.iter().map(|&v| f64::from(v)).sum::<f64>() / n
}

#[test]
fn flat_sea_is_one_everywhere_at_any_sun() {
    let depths = plane_depths(4, 0.5, 12.0);
    for to_sun in [Vec3::Y, Vec3::new(1.0, 1.0, 0.0).normalize(), Vec3::new(-0.3, 0.2, 0.7).normalize()] {
        for field in splat(&flat(16), to_sun, &depths) {
            for v in field {
                assert!((v - 1.0).abs() <= 1e-5, "flat texel {v} at sun {to_sun}");
            }
        }
    }
}

#[test]
fn periodic_waves_keep_each_planes_mean_at_one() {
    // λ 2 m along x and 4/3 m along z (periodic on the 4 m tile), a·k 0.06: foci 21 and 14 m.
    let (k1, k2) = (TAU / 2.0, TAU / (4.0 / 3.0));
    let (a1, a2) = (0.06 / k1, 0.06 / k2);
    let surface = CausticsSurface::from_fn(64, TILE, |p| {
        let eta = a1 * (k1 * p.x).sin() + a2 * (k2 * p.y).sin();
        let s = Vec4::new(a1 * k1 * (k1 * p.x).cos(), a2 * k2 * (k2 * p.y).cos(), 0.0, 0.0);
        (Vec3::new(0.0, eta, 0.0), s)
    });
    let to_sun = Vec3::new(0.4, 0.8, -0.3).normalize();
    let depths = plane_depths(4, 0.5, 12.0);
    let fields = splat(&surface, to_sun, &depths);
    for (z, field) in depths.iter().zip(&fields) {
        let m = mean(field);
        assert!((m - 1.0).abs() <= 1e-5, "plane {z} m mean {m}");
        // Not trivially flat: the waves move light around.
        assert!(field.iter().any(|&v| (v - 1.0).abs() > 1e-3), "plane {z} m shows no pattern");
    }
}

#[test]
fn first_fold_lies_at_the_paraxial_focus() {
    // η = a sin(kx), λ 0.25 m (16 per tile), a 3 mm, sun overhead. Phase-shifted by half a cell so
    // a cell's midpoint sits on the crest (the finite difference then folds at
    // (kh/2)/sin(kh/2) = 1.0065 × the focus, not 1.026 × with a grid point on the crest).
    let (n, k, a) = (256, TAU / 0.25, 0.003);
    #[allow(clippy::cast_precision_loss)]
    let phase = k * TILE / n as f32 / 2.0;
    let surface = CausticsSurface::from_fn(n, TILE, |p| {
        let w = k * p.x - phase;
        (Vec3::new(0.0, a * w.sin(), 0.0), Vec4::new(a * k * w.cos(), 0.0, 0.0, 0.0))
    });
    let focus = WATER_IOR / ((WATER_IOR - 1.0) * a * k * k);
    assert!((focus - 2.11).abs() < 0.01, "focus {focus}");
    let depths = plane_depths(64, 0.5, 12.0);
    let first = depths
        .iter()
        .position(|&z| surface.landed_areas(Vec3::Y, z).iter().any(|&area| area <= 0.0))
        .expect("the sine folds before 12 m");
    let step = depths[first] - depths[first - 1];
    assert!(
        (depths[first] - focus).abs() <= step,
        "first fold at {} m, focus {focus} m, step {step} m",
        depths[first]
    );
}

#[test]
fn plane_depths_are_geometric() {
    let d = plane_depths(4, 0.5, 12.0);
    assert_eq!(d.len(), 4);
    assert!((d[0] - 0.5).abs() < 1e-6 && (d[3] - 12.0).abs() < 1e-4);
    assert!((d[1] / d[0] - d[2] / d[1]).abs() < 1e-5 && (d[2] / d[1] - d[3] / d[2]).abs() < 1e-5);
    assert!((d[1] - 1.442).abs() < 1e-3 && (d[2] - 4.160).abs() < 1e-3, "{d:?}");
}

/// The one-plane mode (spec "Depth modes", HDRP's form): the coarsest mip from the grid (256² → 2,
/// 128² → 1, HDRP's 2/3/4 for 256/512/1024); at the surface the blurriest mip and no pattern, at and
/// past the blend depth the sharp plane in full, linear between.
#[test]
#[allow(clippy::float_cmp)] // exact: the blend's values are representable
fn mip_blend_reads_blurred_mips_near_the_surface() {
    assert_eq!([64, 128, 256, 512, 1024].map(mip_max_lod), [0, 1, 2, 3, 4]);
    assert_eq!(mip_max_lod(0), 0);
    assert_eq!(MipBlend::at(0.0, 1.0, 2), MipBlend { weight: 0.0, lod: 2.0 });
    assert_eq!(MipBlend::at(0.25, 1.0, 2), MipBlend { weight: 0.25, lod: 1.5 });
    assert_eq!(MipBlend::at(1.0, 1.0, 2), MipBlend { weight: 1.0, lod: 0.0 });
    assert_eq!(MipBlend::at(7.0, 1.0, 2), MipBlend { weight: 1.0, lod: 0.0 });
    assert_eq!(MipBlend::at(-1.0, 1.0, 2).weight, 0.0, "above the surface");
    let half = MipBlend::at(0.5, 1.0, 2);
    assert_eq!((half.apply(3.0), half.apply(1.0), MipBlend::at(0.0, 1.0, 2).apply(9.0)), (2.0, 1.0, 1.0));
}

#[test]
fn plane_mix_blends_from_the_surface_and_in_log_depth() {
    let d = plane_depths(4, 0.5, 12.0);
    let values = [2.0, 3.0, 4.0, 5.0];
    assert!((PlaneMix::at(0.0, &d).apply(&values) - 1.0).abs() < 1e-6);
    assert!((PlaneMix::at(0.25, &d).apply(&values) - 1.5).abs() < 1e-6);
    for (k, &z) in d.iter().enumerate() {
        assert!((PlaneMix::at(z, &d).apply(&values) - values[k]).abs() < 1e-4, "plane {k}");
    }
    let mid = (d[1] * d[2]).sqrt(); // geometric mid: halfway in log d
    assert!((PlaneMix::at(mid, &d).apply(&values) - 3.5).abs() < 1e-4);
    assert!((PlaneMix::at(30.0, &d).apply(&values) - 5.0).abs() < 1e-6);
}

#[test]
fn sun_share_limits() {
    assert!(sun_share(Vec3::ZERO, Vec3::splat(0.4)).abs() < f32::EPSILON);
    assert!((sun_share(Vec3::splat(2.0), Vec3::ZERO) - 1.0).abs() < f32::EPSILON);
    assert!((sun_share(Vec3::ONE, Vec3::ONE) - 0.5).abs() < 1e-6);
    assert!(sun_share(Vec3::ZERO, Vec3::ZERO).abs() < f32::EPSILON);
}

#[test]
fn key_light_is_the_brightest_term_above_the_horizon() {
    let sun = (Vec3::splat(100_000.0), Vec3::new(0.0, 0.2, 1.0).normalize());
    let moon = (Vec3::splat(0.3), Vec3::new(0.0, 1.0, 0.1).normalize());
    let set = (Vec3::splat(100_000.0), Vec3::new(0.0, -0.1, 1.0).normalize());
    assert_eq!(key_light(&[moon, sun]), Some(1));
    assert_eq!(key_light(&[set, moon]), Some(1));
    assert_eq!(key_light(&[set]), None);
    assert_eq!(key_light(&[]), None);
}

#[test]
fn fade_at_its_edges() {
    let s = CausticsSettings::default();
    assert!(fade(0.0, &s).abs() < f32::EPSILON);
    assert!((fade(s.fade_in_m, &s) - 1.0).abs() < f32::EPSILON);
    assert!((fade(s.fade_start_m, &s) - 1.0).abs() < f32::EPSILON);
    assert!(fade(s.depth_max_m, &s).abs() < f32::EPSILON);
    assert!((view_fade(s.view_fade_start_m, &s) - 1.0).abs() < f32::EPSILON);
    assert!(view_fade(s.view_fade_end_m, &s).abs() < f32::EPSILON);
    let none = CausticsSettings { fade_in_m: 0.0, ..s };
    assert!((fade(0.0, &none) - 1.0).abs() < f32::EPSILON, "a zero fade-in is a step at 0");
}

#[test]
fn lookup_uv_offsets_a_flat_sea_away_from_a_45_degree_sun() {
    let to_sun = Vec3::new(FRAC_1_SQRT_2, FRAC_1_SQRT_2, 0.0);
    let t0 = flat_refracted(to_sun);
    let sin_t = FRAC_1_SQRT_2 / WATER_IOR;
    let tan_t = sin_t / (1.0 - sin_t * sin_t).sqrt();
    let (xz, d, phase) = (Vec2::new(1.3, 2.1), 1.5, Vec2::new(0.25, 3.0));
    let uv = lookup_uv(xz, d, phase, TILE, t0, Vec2::ZERO);
    // Light from +x travels toward −x: the receiver reads the anchor d·tanθt toward the sun.
    let raw = (xz + phase + Vec2::new(d * tan_t, 0.0)) / TILE;
    let want = raw - raw.floor();
    assert!((uv - want).abs().max_element() < 1e-6, "{uv} vs {want}");
    // The flat sea lands every point on its anchor: the same point the lookup reads.
    let x0 = Vec2::new(0.7, 0.4);
    let u = landing(x0, Vec3::ZERO, Vec3::Y, to_sun, d);
    assert!((u - x0).length() < 1e-5);
}

#[test]
fn a_sloped_sea_lands_rays_uphill() {
    // η = s·x, sun overhead: the ray lands d(1 − 1/n_w)s uphill (+x), to first order in s.
    let (s, d) = (0.05, 4.0);
    let n = normal_from_slopes(Vec4::new(s, 0.0, 0.0, 0.0));
    let x0 = Vec2::new(1.0, 1.0);
    let off = landing(x0, Vec3::ZERO, n, Vec3::Y, d) - x0;
    let want = d * (1.0 - 1.0 / WATER_IOR) * s;
    assert!(off.x > 0.0 && off.y.abs() < 1e-6, "{off}");
    assert!((off.x - want).abs() < 0.01 * want, "landed {} m, paraxial {want} m", off.x);
    // The receiver reads the anchor it came from: d(1 − 1/n_w)s downhill.
    let xz = Vec2::new(2.0, 2.0);
    let uv = lookup_uv(xz, d, Vec2::ZERO, TILE, flat_refracted(Vec3::Y), Vec2::new(s, 0.0));
    let want_uv = (xz - Vec2::new(want, 0.0)) / TILE;
    assert!((uv - want_uv).abs().max_element() < 1e-6, "{uv} vs {want_uv}");
}

/// The land-once split (`water.caustics.land_once`) is the same landing on every plane: one
/// refraction per grid point, then `x0 + offset + z · per_metre`.
#[test]
fn landing_parts_rebuild_the_landing_on_every_plane() {
    let suns = [Vec3::Y, Vec3::new(0.0, FRAC_1_SQRT_2, FRAC_1_SQRT_2), Vec3::new(0.6, 0.3, -0.2).normalize()];
    let slopes = [Vec4::ZERO, Vec4::new(0.3, -0.2, 0.1, -0.05), Vec4::new(-0.8, 0.6, -0.5, 0.4)];
    for to_sun in suns {
        for (k, s) in slopes.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let disp = Vec3::new(0.05 * k as f32, -0.2 + 0.1 * k as f32, -0.03);
            let normal = normal_from_slopes(*s);
            let x0 = Vec2::new(3.75, 0.125);
            let (offset, per_metre) = landing_parts(disp, normal, to_sun);
            for z in plane_depths(8, 0.5, 12.0) {
                let whole = landing(x0, disp, normal, to_sun, z);
                let split = x0 + offset + z * per_metre;
                assert!((whole - split).abs().max_element() < 1e-5, "sun {to_sun} slopes {s} z {z}: {whole} vs {split}");
            }
        }
    }
    // Flat water: no offset, no drift with depth (the pattern stays fixed to the surface).
    let (offset, per_metre) = landing_parts(Vec3::ZERO, Vec3::Y, Vec3::new(0.0, FRAC_1_SQRT_2, FRAC_1_SQRT_2));
    assert_eq!((offset, per_metre), (Vec2::ZERO, Vec2::ZERO));
}

/// The raster's fill on a real sea (perf 2026-12-14): per tier and plane, the triangles, the
/// covered area in target texels (≈ the fragments the raster blends: `Σ|A| / h²`), its share
/// from triangles whose ratio is under 1/8 and 1/32 (thin light spread wide) and the landings past
/// the margin. High: the 4 m cascade at 256², 4 planes; Medium: the 16 m cascade at 128², 2; the
/// last line of each tier is the one-plane mode at its default plane (`water.caustics.mip.plane_m`).
#[test]
#[ignore = "measurement: caustics raster fill per tier and plane"]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::many_single_char_names)]
fn measure_raster_fill_per_plane() {
    use crate::{CascadeTwin, Cascades, H0, SpectrumParams};
    let params = SpectrumParams::default();
    let cascades = Cascades::default();
    let to_sun = Vec3::new(0.5, 0.75, 0.3).normalize();
    for (tier, cascade, n, planes) in [("high", 3_usize, 256_usize, 4_usize), ("medium", 2, 128, 2)] {
        let h0 = H0::generate(&params, &cascades, cascade, n, 7);
        let mut twin = CascadeTwin::new(&h0, &params);
        twin.evaluate(37.0);
        let g = twin.grids();
        let size = cascades.size(cascade) as f32;
        let h = size / n as f32;
        // Grids are x-major (`x·n + z`); the surface is row-major (`j·n + i`, i along x).
        let at = |i: usize, j: usize| (i % n) * n + j % n;
        let surface = CausticsSurface::from_fn(n, size, |p| {
            let (i, j) = ((p.x / h).round() as usize, (p.y / h).round() as usize);
            let k = at(i, j);
            let jx = (g.dx[at(i + 1, j)] - g.dx[at(i + n - 1, j)]) / (2.0 * h);
            let jz = (g.dz[at(i, j + 1)] - g.dz[at(i, j + n - 1)]) / (2.0 * h);
            (Vec3::new(g.dx[k], g.height[k], g.dz[k]), Vec4::new(g.slope_x[k], g.slope_z[k], jx, jz))
        });
        let margin = 1.5_f32.min(size);
        let mut depths = plane_depths(planes, 0.5, 12.0);
        depths.push(MIP_PLANE_M.default_value());
        for z in depths {
            let areas = surface.landed_areas(to_sun, z);
            let a0 = 0.5 * h * h;
            let texels = |f: &dyn Fn(f32) -> bool| areas.iter().filter(|a| f(a.abs())).map(|a| f64::from(a.abs() / (h * h))).sum::<f64>();
            let covered = texels(&|_| true);
            let thin8 = texels(&|a| a0 / a < 1.0 / 8.0);
            let thin32 = texels(&|a| a0 / a < 1.0 / 32.0);
            let far = (0..n * n)
                .filter(|&k| {
                    let (off, per) = landing_parts(surface.displacement[k], normal_from_slopes(surface.slopes[k]), to_sun);
                    (off + z * per).abs().max_element() > margin
                })
                .count();
            // Triangles (= equal shares of the light) landing under k² texels, k = 2, 4, 8: what a
            // raster k times coarser point-samples instead of covering.
            let small = |k: f32| 100.0 * areas.iter().filter(|a| a.abs() < k * k * h * h).count() as f64 / areas.len() as f64;
            let peak = areas.iter().map(|a| a0 / a.abs().max(1e-12)).fold(0.0_f32, f32::max);
            println!("{tier} z {z:5.2} m: tris under 4 / 16 / 64 texels {:.1} / {:.1} / {:.1} %, peak ratio {peak:.1}", small(2.0), small(4.0), small(8.0));
            println!(
                "{tier} z {z:5.2} m: {} tris, covered {:.2} M texels ({:.1} x N^2), ratio<1/8 {:.0} %, <1/32 {:.0} %, landings past margin {:.1} %",
                areas.len(),
                covered / 1e6,
                covered / (n * n) as f64,
                100.0 * thin8 / covered,
                100.0 * thin32 / covered,
                100.0 * far as f64 / (n * n) as f64,
            );
        }
    }
}

/// The sun disc's radius is Snell's small-angle law: half of 0.53 degrees over `n_w`, times the way down; a slanted sun
/// has the longer way; a point sun or the surface itself has none.
#[test]
fn the_sun_disc_widens_with_depth() {
    let down = flat_refracted(Vec3::Y);
    let r = sun_disc_radius(0.53, 5.0, down);
    assert!((r - 5.0 * 0.265_f32.to_radians() / WATER_IOR).abs() < 1e-6, "{r}");
    assert!((sun_disc_radius(0.53, 10.0, down) - 2.0 * r).abs() < 1e-6);
    assert!(sun_disc_radius(0.53, 5.0, flat_refracted(Vec3::new(1.0, 1.0, 0.0).normalize())) > r);
    assert!(sun_disc_radius(0.0, 5.0, down).abs() < f32::EPSILON && sun_disc_radius(0.53, 0.0, down).abs() < f32::EPSILON);
}

/// Softening moves light, never makes or loses it: one bright texel at the tile's corner spreads round the wrap with the
/// weights of `disc_weight` and keeps its sum; a flat plane stays flat; half a texel or less, and a point sun, change nothing.
#[test]
fn softening_keeps_the_light() {
    const N: usize = 32;
    let mut spot = vec![0.0; N * N];
    spot[0] = 1.0;
    for radius in [0.0, 0.5] {
        assert_eq!(soften(&spot, N, radius), spot, "radius {radius}: unchanged");
    }
    for radius in [0.8, 1.16, 2.78, MAX_DISC_TEXELS] {
        let soft = soften(&spot, N, radius);
        assert!((soft.iter().sum::<f32>() - 1.0).abs() < 1e-4, "radius {radius}: the light stays");
        let ratio = soft[N - 1] / soft[0];
        assert!((ratio - disc_weight(Vec2::X, radius)).abs() < 1e-4, "radius {radius}: over the tile's edge");
        assert!(soften(&vec![1.0; N * N], N, radius).iter().all(|v| (v - 1.0).abs() < 1e-5), "radius {radius}: flat stays flat");
    }
}
