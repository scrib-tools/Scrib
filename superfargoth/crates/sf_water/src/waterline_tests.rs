//! The waterline across the lens (`water-underwater.md` "U4a", slice U4a1): exact `s` on flat water,
//! a pitched and rolled camera against the analytic line, a sine wave's crossings, the choppy
//! inversion, all above / all below, and the grid's edges.
#![allow(clippy::float_cmp, clippy::cast_precision_loss)]

use glam::{EulerRot, Mat4, Quat, Vec2, Vec3};

use crate::waterline::{
    band, drive, grid_dims, grid_ndc, meniscus_weight, refract_offset, significant_height, soft_band_px, soft_mix, soft_shade, soft_wet, waterline_s, Drive, CREST_HS, FILM_STRENGTH, FILM_TINT,
    MARGIN_M, MENISCUS_PX, REFRACT_BAND_PX, REFRACT_PX, SOFT_BAND, SOFT_DARK, SOFT_MIN_PX, SOFT_REACH, SOFT_SKY, WATERLINE_GRID, WATERLINE_ITERATIONS,
};

const LEVEL: f32 = 2.5;
const NEAR: f32 = 0.1;
const FOV_Y: f32 = std::f32::consts::FRAC_PI_3; // 60 deg
const ASPECT: f32 = 16.0 / 9.0;

fn flat(x0: Vec2) -> Vec3 {
    let _ = x0;
    Vec3::new(0.0, LEVEL, 0.0)
}

/// A camera at `eye` with `rot`: its near-plane point at NDC `(x, y)` through the reverse-Z
/// infinite projection the renderer uses (`world_from_clip · (ndc, 1)`).
struct Camera {
    eye: Vec3,
    rot: Quat,
    world_from_clip: Mat4,
}

impl Camera {
    fn new(eye: Vec3, rot: Quat) -> Self {
        let clip_from_view = glam::camera::rh::proj::directx::perspective_infinite_reverse(FOV_Y, ASPECT, NEAR);
        let world_from_view = Mat4::from_rotation_translation(rot, eye);
        Self { eye, rot, world_from_clip: world_from_view * clip_from_view.inverse() }
    }

    fn near_point(&self, x: f32, y: f32) -> Vec3 {
        self.world_from_clip.project_point3(Vec3::new(x, y, 1.0))
    }

    /// The same point built by hand from the frustum (no matrices): the analytic reference.
    fn analytic(&self, x: f32, y: f32) -> Vec3 {
        let half_h = NEAR * (FOV_Y * 0.5).tan();
        let view = Vec3::new(x * half_h * ASPECT, y * half_h, -NEAR);
        self.eye + self.rot * view
    }
}

/// Every texel of a `w x h` grid: `(i, j, ndc x, ndc y)`.
fn texels(w: u32, h: u32) -> impl Iterator<Item = (f32, f32)> {
    (0..h).flat_map(move |j| (0..w).map(move |i| (grid_ndc(i, w), grid_ndc(j, h))))
}

#[test]
fn flat_water_is_height_over_the_level() {
    for p in [Vec3::new(0.0, 3.0, 0.0), Vec3::new(-12.5, 2.4, 7.0), Vec3::new(1e3, LEVEL, -1e3)] {
        for it in 0..=4 {
            assert_eq!(waterline_s(p, it, flat), p.y - LEVEL);
        }
    }
}

#[test]
fn pitched_rolled_camera_splits_the_lens_on_the_analytic_line() {
    // 30 deg down, rolled 20 deg, 3 cm over the water: the line crosses the lens at a slant.
    let rot = Quat::from_euler(EulerRot::YXZ, 0.4, -30_f32.to_radians(), 20_f32.to_radians());
    let cam = Camera::new(Vec3::new(4.0, LEVEL + 0.03, -2.0), rot);
    let (w, h) = grid_dims(64, ASPECT);
    let (mut above, mut below) = (0, 0);
    for (x, y) in texels(w, h) {
        let p0 = cam.near_point(x, y);
        let reference = cam.analytic(x, y);
        let s = waterline_s(p0, 3, flat);
        let expected = reference.y - LEVEL;
        assert!((s - expected).abs() < 1e-5, "ndc ({x}, {y}): s {s} vs analytic {expected}");
        if expected.abs() > 1e-4 {
            assert_eq!(s > 0.0, expected > 0.0, "ndc ({x}, {y}) on the wrong side");
        }
        if s > 0.0 {
            above += 1;
        } else {
            below += 1;
        }
    }
    assert!(above > 0 && below > 0, "the line must cross the lens: {above} above, {below} below");
    // Rolled: one row holds both sides (the line is not horizontal on the screen).
    let row = grid_ndc(h / 2, h);
    let signs: Vec<bool> = (0..w).map(|i| waterline_s(cam.near_point(grid_ndc(i, w), row), 3, flat) > 0.0).collect();
    assert!(signs.contains(&true) && signs.contains(&false), "the middle row should straddle the rolled line");
}

#[test]
fn sine_wave_changes_sign_where_the_sine_crosses() {
    let amp = 0.2_f32;
    let k = std::f32::consts::TAU / 2.0; // 2 m wavelength
    let wave = |x0: Vec2| Vec3::new(0.0, LEVEL + amp * (k * x0.x).sin(), 0.0);
    // A row of near-plane points 8 m long at the level: s = -amp sin(k x).
    let n = 801;
    let mut crossings = Vec::new();
    let mut last = None;
    for i in 0..n {
        let x = 0.013 + 8.0 * i as f32 / (n - 1) as f32;
        let s = waterline_s(Vec3::new(x, LEVEL, 0.5), 3, wave);
        assert!((s + amp * (k * x).sin()).abs() < 1e-5);
        if let Some((lx, ls)) = last
            && (ls > 0.0) != (s > 0.0)
        {
            crossings.push(f32::midpoint(lx, x));
        }
        last = Some((x, s));
    }
    // The sine crosses zero every half wavelength: at 1, 2, ..., 8 m (0 is before the row's start).
    assert_eq!(crossings.len(), 8, "crossings {crossings:?}");
    for (c, expected) in crossings.iter().zip(1..) {
        assert!((c - expected as f32).abs() < 0.02, "crossing {c} vs {expected}");
    }
}

#[test]
fn choppy_wave_inversion_finds_the_point_under_the_lens() {
    // A Gerstner wave: x0 moves by -amp sin(k x0) sideways, height amp cos(k x0); k amp = 0.4 < 1.
    let amp = 0.4_f32;
    let k = 1.0_f32;
    let gerstner = |x0: Vec2| Vec3::new(-amp * (k * x0.x).sin(), LEVEL + amp * (k * x0.x).cos(), 0.0);
    for x0 in [0.3_f32, 1.1, 2.0, 4.7] {
        // A point exactly on the displaced surface: s must go to 0 as the steps converge.
        let d = gerstner(Vec2::new(x0, 0.0));
        let p0 = Vec3::new(x0 + d.x, d.y, 0.0);
        let errors: Vec<f32> = (0..=4).map(|it| waterline_s(p0, it, gerstner).abs()).collect();
        assert!(errors[3] < 0.1 * amp * 0.4, "x0 {x0}: 3 steps leave {}", errors[3]);
        assert!(errors[4] <= errors[1] + 1e-6, "x0 {x0}: more steps must not be worse {errors:?}");
        assert!(errors[4] < 1e-2, "x0 {x0}: 4 steps leave {}", errors[4]);
    }
}

#[test]
fn camera_well_above_or_below_is_all_one_side() {
    let (w, h) = grid_dims(32, ASPECT);
    let level_look = Quat::from_euler(EulerRot::YXZ, 1.0, -0.2, 0.1);
    let high = Camera::new(Vec3::new(0.0, LEVEL + 10.0, 0.0), level_look);
    let deep = Camera::new(Vec3::new(0.0, LEVEL - 10.0, 0.0), level_look);
    for (x, y) in texels(w, h) {
        assert!(waterline_s(high.near_point(x, y), 3, flat) > 9.0);
        assert!(waterline_s(deep.near_point(x, y), 3, flat) < -9.0);
    }
}

#[test]
fn grid_edges_are_ndc_plus_minus_one() {
    for w in [2, 3, 16, 64, 256] {
        assert_eq!(grid_ndc(0, w), -1.0);
        assert_eq!(grid_ndc(w - 1, w), 1.0);
    }
    assert_eq!(grid_ndc(1, 3), 0.0);
    assert_eq!(grid_ndc(0, 0), -1.0); // a degenerate axis is taken as 2 texels
    assert_eq!(grid_ndc(1, 1), 1.0);
    assert_eq!(grid_dims(64, 16.0 / 9.0), (64, 36));
    assert_eq!(grid_dims(64, 1.0), (64, 64));
    assert_eq!(grid_dims(64, 0.0), (64, 64));
    assert_eq!(grid_dims(64, f32::NAN), (64, 64));
    assert_eq!(grid_dims(16, 100.0), (16, 2));
    assert_eq!(grid_dims(1, 1.0), (2, 2));
}

#[test]
fn tunables_match_the_spec_table() {
    assert_eq!(WATERLINE_GRID.default_value(), 64);
    assert_eq!(WATERLINE_GRID.bounds(), Some((16, 256)));
    assert_eq!(WATERLINE_ITERATIONS.default_value(), 3);
    assert_eq!(WATERLINE_ITERATIONS.bounds(), Some((1, 4)));
    assert_eq!(WATERLINE_GRID.name(), "water.waterline.grid");
    assert_eq!(WATERLINE_ITERATIONS.name(), "water.waterline.iterations");
}

/// U4c "Test": the film's weight is `strength` on the line, half of it at ±w/2, 0 at ±w and beyond;
/// no film at w = 0.
#[test]
fn meniscus_weight_exact_at_the_band() {
    let (w, k) = (3.0, 0.5);
    for side in [1.0, -1.0] {
        assert_eq!(meniscus_weight(0.0 * side, w, k), 0.5, "on the line");
        assert_eq!(meniscus_weight(1.5 * side, w, k), 0.25, "at w/2");
        assert_eq!(meniscus_weight(3.0 * side, w, k), 0.0, "at w");
        assert_eq!(meniscus_weight(10.0 * side, w, k), 0.0, "beyond");
    }
    assert!(meniscus_weight(0.5, w, k) > meniscus_weight(1.0, w, k), "falls away from the line");
    assert_eq!(meniscus_weight(0.0, 0.0, k), 0.0, "w = 0: no film");
    assert_eq!(meniscus_weight(f32::NAN, w, k), 0.0, "no line in view");
}

/// U4c "Test": the refraction offset is 0 below the line and from the band's top on, `px` just
/// above the line, `px (1 - d/band)²` between, and keeps the source above the line.
#[test]
fn refract_offset_exact_at_the_band() {
    let (band, px) = (8.0, 2.0);
    assert_eq!(refract_offset(-1.0, band, px), 0.0, "below the line");
    assert_eq!(refract_offset(0.0, band, px), 0.0, "on the line (the film covers it)");
    assert!((refract_offset(1e-4, band, px) - px).abs() < 1e-4, "px at 0+");
    assert_eq!(refract_offset(4.0, band, px), 0.5, "px / 4 halfway");
    assert_eq!(refract_offset(8.0, band, px), 0.0, "at the band");
    assert_eq!(refract_offset(20.0, band, px), 0.0, "beyond");
    assert_eq!(refract_offset(2.0, 0.0, px), 0.0, "no band");
    let mut last = 0.0;
    for i in 1..80 {
        let d = i as f32 * 0.1;
        let src = d + refract_offset(d, band, px);
        assert!(src > last && src >= px, "the strip reads above the line, in order ({d} -> {src})");
        last = src;
    }
}

#[test]
fn meniscus_tunables_match_the_spec_table() {
    for (def, name, default, lo, hi) in [
        (&MENISCUS_PX, "water.waterline.meniscus_px", 3.0, 0.0, 8.0),
        (&FILM_STRENGTH, "water.waterline.film_strength", 0.5, 0.0, 1.0),
        (&FILM_TINT, "water.waterline.film_tint", 0.3, 0.0, 1.0),
        (&REFRACT_PX, "water.waterline.refract_px", 2.0, 0.0, 6.0),
        (&REFRACT_BAND_PX, "water.waterline.refract_band_px", 8.0, 0.0, 24.0),
    ] {
        assert_eq!((def.name(), def.default_value(), def.bounds()), (name, default, Some((lo, hi))));
    }
}

/// U4d "Drive": above the band off, below it deep, anything touching it the waterline; both edges
/// belong to the waterline (strict comparisons), no water (`+inf` gaps) is off.
#[test]
fn drive_exact_at_both_band_edges() {
    let b = 0.6;
    assert_eq!(drive(0.61, 2.0, b), Drive::Off, "whole lens above the band");
    assert_eq!(drive(-2.0, -0.61, b), Drive::Deep, "whole lens below the band");
    assert_eq!(drive(-0.2, 0.3, b), Drive::Waterline, "the CPU line crosses the lens");
    assert_eq!(drive(0.3, 0.5, b), Drive::Waterline, "CPU above, a crest may reach the lens");
    assert_eq!(drive(-0.5, -0.3, b), Drive::Waterline, "CPU under, a trough may open the lens");
    assert_eq!(drive(0.6, 1.0, b), Drive::Waterline, "upper edge: gap_lo = band");
    assert_eq!(drive(-1.0, -0.6, b), Drive::Waterline, "lower edge: gap_hi = -band");
    assert_eq!(drive(f32::INFINITY, f32::INFINITY, b), Drive::Off, "no water");
    assert_eq!(drive(-0.1, f32::INFINITY, b), Drive::Waterline, "water under part of the lens only");
    assert_eq!([Drive::Off, Drive::Waterline, Drive::Deep].map(Drive::as_u32), [0, 1, 2], "MediumState's codes");
}

/// U4d "Band": `crest_hs × Hs + shore_amp + margin`; a flat body gets the margin alone; Hs of a
/// single-mode spectrum is `4·√m0` with `m0` the realized variance (2|h0|²), summed over cascades.
#[test]
fn band_and_significant_height_exact() {
    assert_eq!(band(0.0, 0.0, 1.0, 0.1), 0.1, "flat body = margin");
    assert_eq!(band(2.0, 0.25, 1.5, 0.125), 3.375);
    assert_eq!(band(-1.0, -1.0, 1.0, 0.1), 0.1, "negative terms count as 0");
    let mode = |c: f32| crate::H0 {
        n: 4,
        size: 16,
        cascade: 0,
        h0: (0..16).map(|i| if i == 5 { rustfft::num_complex::Complex32::new(c, 0.0) } else { rustfft::num_complex::Complex32::new(0.0, 0.0) }).collect(),
        variance: 0.0,
    };
    let one = mode(0.5);
    let m0 = one.realized_variance();
    assert_eq!(m0, 0.5, "2|h0|^2");
    assert!((significant_height(m0) - 4.0 * 0.5_f32.sqrt()).abs() < 1e-6, "4 sqrt(m0)");
    let two = mode(1.5).realized_variance();
    assert!((significant_height(m0 + two) - 4.0 * 5.0_f32.sqrt()).abs() < 1e-5, "variances add across cascades");
    assert_eq!(significant_height(0.0), 0.0);
    assert_eq!(significant_height(f64::NAN), 0.0);
}

#[test]
fn drive_tunables_match_the_spec_table() {
    for (def, name, default, lo, hi) in [(&CREST_HS, "water.waterline.crest_hs", 1.0, 0.5, 2.0), (&MARGIN_M, "water.waterline.margin_m", 0.1, 0.0, 0.5)] {
        assert_eq!((def.name(), def.default_value(), def.bounds()), (name, default, Some((lo, hi))));
    }
}

/// U4e "Test": half wet on the line, dry and fully wet from the band's edges on; the mix is 1 on the line
/// and leaves the frame untouched at the edges and beyond; the band never gets thinner than its floor.
#[test]
fn soft_line_exact_at_the_band() {
    let band = soft_band_px(1440.0, 0.015);
    assert!((band - 21.6).abs() < 1e-4);
    assert_eq!(soft_band_px(100.0, 0.015), SOFT_MIN_PX, "floor");
    let edge = SOFT_REACH * band;
    assert_eq!(soft_wet(0.0, band), 0.5, "on the line");
    assert_eq!(soft_mix(soft_wet(0.0, band)), 1.0, "on the line");
    for d in [edge * 1.001, edge * 4.0, 1.0e9] {
        assert_eq!((soft_wet(d, band), soft_wet(-d, band)), (0.0, 1.0), "{d} px");
        assert_eq!((soft_mix(soft_wet(d, band)), soft_mix(soft_wet(-d, band))), (0.0, 0.0), "untouched {d} px off");
    }
    let mut last = 1.0;
    for i in 1..=20 {
        let m = soft_mix(soft_wet(edge * i as f32 / 20.0, band));
        assert!(m <= last, "fades away from the line");
        last = m;
    }
}

/// U4e: the dark stripe peaks under the line, the rim above it, and neither reaches the band's ends.
#[test]
fn soft_line_shades_the_water_side_and_rims_the_air_side() {
    assert_eq!(soft_shade(0.64), (1.0, 0.0), "stripe's peak, under the line");
    assert_eq!(soft_shade(0.245).1, 1.0, "rim's peak, above the line");
    assert!(soft_shade(0.245).0 < 0.05);
    assert_eq!((soft_shade(0.0), soft_shade(1.0)), ((0.0, 0.0), (0.0, 0.0)));
}

#[test]
fn soft_line_tunables_match_the_spec_table() {
    for (def, name, default, lo, hi) in [
        (&SOFT_BAND, "water.waterline.soft_band", 0.019, 0.002, 0.05),
        (&SOFT_DARK, "water.waterline.soft_dark", 0.35, 0.0, 1.0),
        (&SOFT_SKY, "water.waterline.soft_sky", 0.22, 0.0, 1.0),
    ] {
        assert_eq!((def.name(), def.default_value(), def.bounds()), (name, default, Some((lo, hi))));
    }
}
