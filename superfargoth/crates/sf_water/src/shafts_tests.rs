//! Exact tests of `sf_water::shafts` (spec `water-shafts.md` U6 "Tests", slice U6a).

#![allow(clippy::float_cmp)] // exact values are the point where the maths is exact
#![allow(clippy::many_single_char_names)] // the spec's notation

use glam::{Affine3A, Vec2, Vec3};
use sf_atmos::froxel::FroxelSettings;

use crate::WaterOptics;
use crate::caustics::flat_refracted;
use crate::shafts::{
    ShaftsLight, ShaftsRay, ShaftsRun, ShaftsSettings, column, cookie_uv, history_valid, phase_n, post_inscatter, rest, volume_at, water_or_air,
};
use crate::underwater::{UnderwaterLight, UnderwaterOptics, underwater_colour};

/// The default ocean (U3's medium), `Kd` = 1 × the extinction.
fn ocean() -> UnderwaterOptics {
    UnderwaterOptics::from_optics(&WaterOptics::default(), 1.0)
}

/// The High grid's column at the default distances.
fn froxels() -> FroxelSettings {
    ShaftsSettings::default().froxels([160, 90, 48], 0.8)
}

fn light(g: f32) -> ShaftsLight {
    let to_sun = Vec3::new(0.3, 0.9, 0.1).normalize();
    ShaftsLight { e_key: Vec3::new(8.0, 9.0, 10.0), t0: flat_refracted(to_sun), g }
}

/// A level ray 5 m under a still sea at level 0.
fn level_ray() -> ShaftsRay {
    ShaftsRay { eye: Vec3::new(0.0, -5.0, 0.0), dir: Vec3::X, level: 0.0 }
}

fn one(_: Vec3) -> f32 {
    1.0
}

fn close(a: Vec3, b: Vec3, rel: f32) -> bool {
    (a - b).abs().cmple(b.abs() * rel + Vec3::splat(1e-12)).all()
}

#[test]
fn phase_n_has_mean_one_and_is_one_at_g_zero() {
    for g in [0.0_f32, 0.5, 0.8] {
        // Mean over the sphere = half the integral over cos θ in -1..1 (midpoint rule, f64 sum).
        let steps = 200_000;
        let sum: f64 = (0..steps)
            .map(|i| {
                #[allow(clippy::cast_precision_loss)]
                let mu = -1.0 + (f64::from(i) + 0.5) * 2.0 / f64::from(steps);
                #[allow(clippy::cast_possible_truncation)]
                let p = phase_n(g, mu as f32);
                f64::from(p)
            })
            .sum();
        let mean = sum / f64::from(steps);
        assert!((mean - 1.0).abs() < 1e-3, "g {g}: mean {mean}");
    }
    for c in [-1.0, -0.3, 0.0, 0.7, 1.0] {
        assert_eq!(phase_n(0.0, c), 1.0);
    }
}

#[test]
fn level_ray_slice_ends_match_the_analytic_single_scatter() {
    let (f, o, l, ray) = (froxels(), ocean(), light(0.0), level_ray());
    let col = column(&f, &o, &l, ray, one, one);
    assert_eq!(col.len(), 48);
    let j = o.albedo() * l.e_key * o.light_at_depth(5.0);
    for (s, texel) in col.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let t = f.slice_distance((s + 1) as f32 / 48.0);
        let want = j * (Vec3::ONE - o.transmittance(t));
        assert!(close(Vec3::from(*texel), want, 1e-5), "slice {s}: {texel:?} vs {want}");
    }
}

#[test]
fn down_ray_matches_the_closed_form_at_far() {
    let (f, o, l) = (froxels(), ocean(), light(0.0));
    let z0 = 2.0;
    let ray = ShaftsRay { eye: Vec3::new(0.0, -z0, 0.0), dir: Vec3::NEG_Y, level: 0.0 };
    let col = column(&f, &o, &l, ray, one, one);
    let got = Vec3::from(*col.last().expect("48 slices"));
    let (sigma_t, sigma_s, kd) = (o.extinction(), o.scattering, o.kd_scale);
    let k = sigma_t * (1.0 + kd);
    let want = sigma_s * l.e_key * (-sigma_t * kd * z0).exp() * (Vec3::ONE - (-k * 64.0).exp()) / k;
    assert!(close(got, want, 0.02), "{got} vs {want}");
}

#[test]
fn water_or_air_follows_the_band_then_the_surface() {
    let flat = |_: Vec2| Vec3::ZERO;
    let crest = |_: Vec2| Vec3::new(0.0, 0.3, 0.0);
    assert_eq!(water_or_air(Vec3::new(0.0, 1.0, 0.0), 0.0, 0.5, 3, crest), 0.0, "above the band: air, whatever the waves");
    assert_eq!(water_or_air(Vec3::new(0.0, -1.0, 0.0), 0.0, 0.5, 3, flat), 1.0, "below the band: water");
    assert_eq!(water_or_air(Vec3::new(0.0, 0.2, 0.0), 0.0, 0.5, 3, flat), 0.0, "in the band over a flat sea");
    assert_eq!(water_or_air(Vec3::new(0.0, -0.2, 0.0), 0.0, 0.5, 3, flat), 1.0, "in the band under a flat sea");
    assert_eq!(water_or_air(Vec3::new(0.0, 0.2, 0.0), 0.0, 0.5, 3, crest), 1.0, "in the band under a crest");
}

#[test]
fn post_inscatter_is_continuous_across_far() {
    let (f, o, l) = (froxels(), ocean(), light(0.8));
    let ray = ShaftsRay { eye: Vec3::new(0.0, -3.0, 0.0), dir: Vec3::new(1.0, -0.35, 0.2).normalize(), level: 0.0 };
    let under = UnderwaterLight { sun: l.e_key, ambient: Vec3::new(0.2, 0.3, 0.4) };
    let col = column(&f, &o, &l, ray, one, one);
    let a = post_inscatter(&col, &f, &o, under, &l, ray, 64.0 - 1e-3);
    let b = post_inscatter(&col, &f, &o, under, &l, ray, 64.0 + 1e-3);
    assert!(close(a, b, 1e-4), "{a} vs {b}");
}

#[test]
fn post_inscatter_equals_u3_on_a_level_ray() {
    let (f, o, l, ray) = (froxels(), ocean(), light(0.0), level_ray());
    let under = UnderwaterLight { sun: l.e_key, ambient: Vec3::new(0.2, 0.3, 0.4) };
    let col = column(&f, &o, &l, ray, one, one);
    let u3 = |d: f32| underwater_colour(Vec3::ZERO, d, 5.0, &o, under);
    #[allow(clippy::cast_precision_loss)]
    let ends = (1..=48).map(|s| f.slice_distance(s as f32 / 48.0));
    for d in ends.chain([64.0, 200.0, f32::INFINITY]) {
        let got = post_inscatter(&col, &f, &o, under, &l, ray, d);
        assert!(close(got, u3(d), 1e-4), "d {d}: {got} vs {}", u3(d));
    }
    let got = post_inscatter(&col, &f, &o, under, &l, ray, 10.0);
    assert!(close(got, u3(10.0), 0.005), "d 10: {got} vs {}", u3(10.0));
}

#[test]
fn no_remainder_once_the_ray_has_left_the_water() {
    let (f, o, l) = (froxels(), ocean(), light(0.8));
    let up = ShaftsRay { eye: Vec3::new(0.0, -5.0, 0.0), dir: Vec3::new(1.0, 0.3, 0.0).normalize(), level: 0.0 };
    assert_eq!(rest(&f, &o, &l, up, 200.0), Vec3::ZERO);
    let down = ShaftsRay { dir: Vec3::new(1.0, -0.3, 0.0).normalize(), ..up };
    assert!(rest(&f, &o, &l, down, 200.0).max_element() > 0.0);
    assert_eq!(rest(&f, &o, &l, down, 64.0), Vec3::ZERO, "nothing up to far");
}

#[test]
fn slice_zero_ramps_linearly_from_the_eye() {
    let (f, o, l, ray) = (froxels(), ocean(), light(0.0), level_ray());
    let col = column(&f, &o, &l, ray, one, one);
    let d_1 = f.slice_distance(1.0 / 48.0);
    assert_eq!(volume_at(&col, &f, 0.0), Vec3::ZERO);
    assert!(close(volume_at(&col, &f, d_1 / 2.0), Vec3::from(col[0]) / 2.0, 1e-6));
    assert!(close(volume_at(&col, &f, d_1), Vec3::from(col[0]), 1e-4));
}

#[test]
fn cookie_uv_follows_bevys_rule() {
    let id = Affine3A::IDENTITY;
    assert_eq!(cookie_uv(id, Vec3::ZERO, false), Some(Vec2::splat(0.5)));
    assert_eq!(cookie_uv(id, Vec3::new(-0.5, 0.0, 7.0), false), Some(Vec2::new(0.75, 0.5)), "z is ignored");
    assert_eq!(cookie_uv(id, Vec3::new(3.0, 0.0, 0.0), false), None, "untiled outside: no cookie (0)");
    assert_eq!(cookie_uv(id, Vec3::new(3.0, 0.0, 0.0), true), Some(Vec2::new(0.0, 0.5)), "tiled wraps");
    assert_eq!(cookie_uv(id, Vec3::new(1.5, 0.0, 0.0), true), Some(Vec2::new(0.75, 0.5)));
    let moved = Affine3A::from_translation(Vec3::new(-2.0, 0.0, 0.0));
    assert_eq!(cookie_uv(moved, Vec3::new(2.0, 0.0, 0.0), false), Some(Vec2::splat(0.5)));
}

#[test]
fn history_is_valid_only_right_after_a_run_at_the_same_grid() {
    let grid = [160, 90, 48];
    let run = |frame| Some(ShaftsRun { frame, grid });
    assert!(!history_valid(None, 10, grid));
    assert!(history_valid(run(9), 10, grid));
    assert!(!history_valid(run(9), 11, grid), "an Above frame in between: stale");
    assert!(!history_valid(run(9), 10, [160, 90, 64]), "the grid changed");
    assert!(history_valid(run(u32::MAX), 0, grid), "frame counter wraps");
}

#[test]
fn default_settings_give_the_specs_grid() {
    let f = froxels();
    assert_eq!((f.near, f.far, f.size, f.max_lights), (0.25, 64.0, [160, 90, 48], 0));
    // 48 slices to 64 m: each about 12 % of its distance.
    let ratio = f.slice_distance(2.0 / 48.0) / f.slice_distance(1.0 / 48.0);
    assert!((ratio - 1.122).abs() < 1e-3, "{ratio}");
}
