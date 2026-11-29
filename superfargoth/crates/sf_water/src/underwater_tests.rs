//! The underwater medium's colour (water.md "Underwater", slice U3): exact extinction, in-scatter
//! by depth, channel order, and no NaN at infinite distance or depth.
#![allow(clippy::float_cmp)]

use glam::Vec3;

use crate::underwater::{
    below_source, fog_distance, sun_term, translucent_water_length, underwater_colour, BelowSource, UnderwaterLight,
    UnderwaterOptics, ViewMediumMode, EXIT_MIN_RISE, MIN_EXTINCTION,
};
use crate::WaterOptics;

/// Clear sea water (the optics record's default: red absorbed first) with `Kd` = its extinction.
fn clear() -> UnderwaterOptics {
    UnderwaterOptics::from_optics(&WaterOptics::default(), 1.0)
}

const LIGHT: UnderwaterLight = UnderwaterLight { sun: Vec3::new(3.0, 3.0, 3.0), ambient: Vec3::new(0.5, 0.6, 0.7) };
const SCENE: Vec3 = Vec3::new(0.8, 0.4, 0.2);

#[test]
fn nothing_between_the_lens_and_the_scene_is_the_scene() {
    let o = clear();
    assert_eq!(o.transmittance(0.0), Vec3::ONE);
    assert_eq!(underwater_colour(SCENE, 0.0, 3.0, &o, LIGHT), SCENE);
    // A negative or NaN distance (a bad depth read) is no path either.
    assert_eq!(o.transmittance(-1.0), Vec3::ONE);
    assert_eq!(o.transmittance(f32::NAN), Vec3::ONE);
}

#[test]
fn far_and_infinite_paths_are_the_medium_colour() {
    let o = clear();
    let medium = o.albedo() * (LIGHT.ambient + LIGHT.sun) * o.light_at_depth(3.0);
    for d in [1.0e5, f32::INFINITY, f32::MAX] {
        assert_eq!(o.transmittance(d), Vec3::ZERO, "d = {d}");
        let c = underwater_colour(SCENE, d, 3.0, &o, LIGHT);
        assert!(c.is_finite(), "d = {d}: {c}");
        assert_eq!(c, medium, "d = {d}");
    }
}

#[test]
fn red_dies_first_in_a_red_absorbing_body() {
    let o = clear();
    let t = o.transmittance(5.0);
    assert!(t.x < t.y && t.y < t.z, "{t}");
    // Exactly Beer-Lambert per channel.
    let sigma = Vec3::from(WaterOptics::default().absorption) + Vec3::from(WaterOptics::default().scattering);
    assert_eq!(t, (-sigma * 5.0).exp());
    // The light at depth dims the same way.
    let l = o.light_at_depth(5.0);
    assert!(l.x < l.y && l.y < l.z, "{l}");
}

#[test]
fn the_colour_is_the_formula() {
    let o = UnderwaterOptics { absorption: Vec3::new(0.3, 0.1, 0.05), scattering: Vec3::new(0.02, 0.03, 0.04), kd_scale: 0.5 };
    let (d, z) = (7.0, 4.0);
    // As the code sums it (0.3 + 0.02 need not be the literal 0.32 in f32).
    let sigma = Vec3::new(0.3, 0.1, 0.05) + Vec3::new(0.02, 0.03, 0.04);
    let t = (-sigma * d).exp();
    let inscatter = Vec3::new(0.02, 0.03, 0.04) / sigma * (LIGHT.ambient + LIGHT.sun) * (-sigma * 0.5 * z).exp();
    assert_eq!(underwater_colour(SCENE, d, z, &o, LIGHT), SCENE * t + inscatter * (Vec3::ONE - t));
}

#[test]
fn light_falls_off_with_depth_and_ends_black() {
    let o = clear();
    assert_eq!(o.light_at_depth(0.0), Vec3::ONE);
    // Above the surface (a split frame's eye, a bad depth) is the full surface light.
    assert_eq!(o.light_at_depth(-2.0), Vec3::ONE);
    let (a, b) = (o.light_at_depth(2.0), o.light_at_depth(10.0));
    assert!(b.cmplt(a).all(), "{a} {b}");
    assert_eq!(o.light_at_depth(f32::INFINITY), Vec3::ZERO);
    // Infinitely deep and nothing hit: black, not NaN.
    assert_eq!(underwater_colour(SCENE, f32::INFINITY, f32::INFINITY, &o, LIGHT), Vec3::ZERO);
    // No falloff at all (Kd scale 0) keeps the light at any depth, infinite included.
    let flat = UnderwaterOptics { kd_scale: 0.0, ..o };
    assert_eq!(flat.light_at_depth(f32::INFINITY), Vec3::ONE);
}

#[test]
fn empty_optics_stay_finite() {
    let none = UnderwaterOptics { absorption: Vec3::ZERO, scattering: Vec3::ZERO, kd_scale: 1.0 };
    assert_eq!(none.extinction(), Vec3::splat(MIN_EXTINCTION));
    assert_eq!(none.albedo(), Vec3::ZERO);
    for d in [0.0, 10.0, f32::INFINITY] {
        for z in [0.0, 10.0, f32::INFINITY] {
            assert!(underwater_colour(SCENE, d, z, &none, LIGHT).is_finite(), "d {d} z {z}");
        }
    }
    // A pure scatterer has albedo 1.
    let white = UnderwaterOptics { absorption: Vec3::ZERO, scattering: Vec3::ONE, kd_scale: 1.0 };
    assert_eq!(white.albedo(), Vec3::ONE);
}

#[test]
fn the_sun_lights_from_above_the_horizon_only() {
    let e = Vec3::new(1000.0, 900.0, 800.0);
    assert_eq!(sun_term(e, Vec3::Y), e / std::f32::consts::PI);
    assert_eq!(sun_term(e, Vec3::new(1.0, 0.0, 0.0)), Vec3::ZERO);
    assert_eq!(sun_term(e, Vec3::new(0.0, -1.0, 0.0)), Vec3::ZERO);
    let low = sun_term(e, Vec3::new(0.8, 0.6, 0.0));
    assert_eq!(low, e * (0.6 / std::f32::consts::PI));
}

// U4b (water-underwater.md "U4b: no double fog, plane exit distance"): the fog stops at the plane exit.

/// An eye 1 m under a surface at y = 0: the grid's `s` is −1, `h` is 0.
const P0: Vec3 = Vec3::new(3.0, -1.0, -2.0);
const S: f32 = -1.0;
const H: f32 = 0.0;

#[test]
fn an_upward_ray_from_a_metre_below_exits_at_one_over_its_rise() {
    let dir = Vec3::new(0.6, 0.8, 0.0);
    assert_eq!(fog_distance(50.0, S, H, P0, dir), 1.0 / 0.8);
    // Straight up: exactly one metre.
    assert_eq!(fog_distance(50.0, S, H, P0, Vec3::Y), 1.0);
    // Something hit before the surface: its own distance.
    assert_eq!(fog_distance(0.5, S, H, P0, dir), 0.5);
}

#[test]
fn a_downward_ray_fogs_to_the_scene() {
    let dir = Vec3::new(0.0, -0.6, 0.8);
    assert_eq!(fog_distance(7.5, S, H, P0, dir), 7.5);
    // Level ray: never reaches the plane.
    assert_eq!(fog_distance(7.5, S, H, P0, Vec3::X), 7.5);
}

#[test]
fn sky_looking_up_exits_and_sky_looking_down_is_the_medium() {
    let up = Vec3::new(0.0, 0.5, 0.75_f32.sqrt());
    assert_eq!(fog_distance(f32::INFINITY, S, H, P0, up), 2.0);
    let down = Vec3::new(0.0, -0.5, 0.75_f32.sqrt());
    assert_eq!(fog_distance(f32::INFINITY, S, H, P0, down), f32::INFINITY);
    // Infinite distance = the medium's own colour, no NaN.
    let c = underwater_colour(SCENE, f32::INFINITY, 1.0, &clear(), LIGHT);
    assert!(c.is_finite());
}

#[test]
fn an_eye_above_the_line_has_no_exit() {
    // s > 0: the pixel's near-plane point is in the air; the composite already fogs it.
    assert_eq!(fog_distance(9.0, 0.2, 0.0, Vec3::new(0.0, 0.2, 0.0), Vec3::Y), 9.0);
}

#[test]
fn equal_depths_fog_the_snapshot_water_in_front_fogs_live() {
    // Reverse-Z: nearer is larger.
    assert_eq!(below_source(0.25, Some(0.25)), BelowSource::Snapshot);
    assert_eq!(below_source(0.0, Some(0.0)), BelowSource::Snapshot); // sky in both
    assert_eq!(below_source(0.4, Some(0.25)), BelowSource::Live); // the surface seen from below
    assert_eq!(below_source(0.25, None), BelowSource::Live); // snapshot gate off
}

/// U2: the surface from below. Normal incidence reflects ((n-1)/(n+1))² and transmits straight up;
/// 48.5° still leaves the water, 48.7° is totally reflected; `R` rises continuously to 1 at the
/// critical angle.
#[test]
fn snell_window_and_total_internal_reflection() {
    use crate::underwater::{snell, WATER_IOR};
    let normal = snell(1.0);
    let r0 = ((WATER_IOR - 1.0) / (WATER_IOR + 1.0)).powi(2);
    assert!((normal.r - r0).abs() < 1e-6, "R(0) = {}", normal.r);
    assert!((normal.r - 0.0204).abs() < 5e-5, "R(0) = 0.0204, got {}", normal.r);
    assert!((normal.cos_t - 1.0).abs() < 1e-6, "transmitted straight up");
    let at = |deg: f32| snell(deg.to_radians().cos());
    let inside = at(48.5);
    assert!(inside.r < 1.0 && inside.cos_t > 0.0, "48.5 deg transmits: {inside:?}");
    assert_eq!(at(48.7), crate::underwater::Snell { r: 1.0, cos_t: 0.0 }, "48.7 deg is TIR");
    assert_eq!(at(80.0).r, 1.0);
    let critical = (1.0 / WATER_IOR).asin().to_degrees();
    assert!((critical - 48.6).abs() < 0.05, "critical angle {critical}");
    // Rising, and continuous up to the critical angle (R -> 1 as cos_t -> 0).
    let mut last = 0.0;
    let mut deg = 0.0;
    while deg < critical {
        let r = at(deg).r;
        assert!(r >= last - 1e-6, "R falls at {deg} deg: {r} < {last}");
        last = r;
        deg += 0.01;
    }
    let edge = snell((critical - 1e-4).to_radians().cos());
    assert!(edge.r > 0.95, "R just inside the critical angle {}", edge.r);
    // Out-of-range cosines are clamped, never NaN.
    assert!(snell(1.5).r.is_finite() && snell(-0.5).r == 1.0);
}

// Translucents (water-translucents.md "Rule" step 1, the CPU twin of `view_medium_length`).

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1e-5 * b.abs().max(1.0)
}

/// The near-plane point 10 cm along the ray from `eye` toward `pos`.
fn p0_of(eye: Vec3, pos: Vec3) -> Vec3 {
    eye + (pos - eye).normalize() * 0.1
}

#[test]
fn a_whole_under_view_fogs_the_whole_distance_and_none_fogs_nothing() {
    let (eye, pos) = (Vec3::new(1.0, -4.0, 2.0), Vec3::new(4.0, 0.0, 2.0));
    let p0 = p0_of(eye, pos);
    assert_eq!(translucent_water_length(ViewMediumMode::Whole, eye, pos, p0, 0.0), 5.0);
    assert_eq!(translucent_water_length(ViewMediumMode::None, eye, pos, p0, 0.0), 0.0);
    // A fragment at the eye: no path.
    assert_eq!(translucent_water_length(ViewMediumMode::Plane, eye, eye, p0, 0.0), 0.0);
}

#[test]
fn a_split_view_fragment_below_the_surface_fogs_its_distance() {
    let (eye, pos) = (Vec3::new(0.0, -2.0, 0.0), Vec3::new(0.0, -5.0, 4.0));
    let w = translucent_water_length(ViewMediumMode::Plane, eye, pos, p0_of(eye, pos), 0.0);
    assert!(near(w, 5.0), "{w}");
}

#[test]
fn a_split_view_fragment_above_the_surface_fogs_to_the_plane_exit() {
    // Eye a metre under, climbing at 0.6: the ray leaves the water 1 / 0.6 m from the eye.
    let eye = Vec3::new(0.0, -1.0, 0.0);
    let pos = eye + Vec3::new(0.0, 0.6, 0.8) * 10.0;
    let w = translucent_water_length(ViewMediumMode::Plane, eye, pos, p0_of(eye, pos), 0.0);
    assert!(near(w, 1.0 / 0.6), "{w}");
    // The same at another level: only the depth below it counts.
    let lifted = translucent_water_length(ViewMediumMode::Plane, eye + Vec3::Y * 3.0, pos + Vec3::Y * 3.0, p0_of(eye, pos) + Vec3::Y * 3.0, 3.0);
    assert!(near(lifted, 1.0 / 0.6), "{lifted}");
}

#[test]
fn a_near_plane_point_at_or_above_the_plane_is_unfogged_even_with_the_eye_under() {
    // Eye 1 cm under, climbing at 0.6: its near-plane point is 5 cm above the plane.
    let eye = Vec3::new(0.0, -0.01, 0.0);
    let pos = eye + Vec3::new(0.0, 0.6, 0.8) * 10.0;
    let p0 = p0_of(eye, pos);
    assert!(p0.y > 0.0);
    assert_eq!(translucent_water_length(ViewMediumMode::Plane, eye, pos, p0, 0.0), 0.0);
    // Exactly on the plane.
    assert_eq!(translucent_water_length(ViewMediumMode::Plane, eye, pos, p0, p0.y), 0.0);
}

#[test]
fn a_level_ray_under_a_split_view_fogs_its_distance() {
    let eye = Vec3::new(0.0, -1.0, 0.0);
    for rise in [0.0, EXIT_MIN_RISE * 0.5] {
        let pos = eye + Vec3::new(0.0, rise, 1.0).normalize() * 12.0;
        let w = translucent_water_length(ViewMediumMode::Plane, eye, pos, p0_of(eye, pos), 0.0);
        assert!(near(w, 12.0), "rise {rise}: {w}");
    }
}

#[test]
fn the_packed_texels_give_the_posts_colour_over_that_length() {
    // Step 2 + 4 (blend, alpha 1) from the packed values: sigma_t (texel 0), L_inf (texel 1), exposure 1.
    let o = clear();
    let depth = 2.5;
    let sigma_t = o.extinction();
    let l_inf = o.albedo() * (LIGHT.ambient + LIGHT.sun) * o.light_at_depth(depth);
    let eye = Vec3::new(0.0, -depth, 0.0);
    for pos in [Vec3::new(0.0, -6.0, 9.0), eye + Vec3::new(0.0, 0.6, 0.8) * 10.0] {
        let w = translucent_water_length(ViewMediumMode::Plane, eye, pos, p0_of(eye, pos), 0.0);
        let t = (-sigma_t * w).exp();
        let shader = SCENE * t + l_inf * (Vec3::ONE - t);
        let post = underwater_colour(SCENE, w, depth, &o, LIGHT);
        assert!((shader - post).abs().max_element() <= 1e-6, "{pos}: {shader} vs {post}");
    }
}
