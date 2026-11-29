//! `light2` (CL-4/CL-5): the cloudscape lighting terms' bounds and identities.
#![allow(clippy::float_cmp, reason = "exact identities of the formulas")]

use glam::Vec3;

use crate::light2::{
    ambient_in_scatter, ambient_v2, beer3, henyey_greenstein, in_scatter, irradiance_over_pi, light_reach, light_sample, phase_v2, powder_v2, Light2,
    IRRADIANCE_DIRECTIONS,
};

fn strong() -> Light2 {
    Light2 {
        steps: 6,
        step0_m: 80.0,
        eroded_samples: 2,
        crease: 0.8,
        ambient_scale: 2.0,
        ambient_bottom: 0.55,
        powder_depth_m: 150.0,
        strong_silver: true,
        g_fwd: 0.82,
        g_back: -0.25,
        fwd_weight: 0.72,
        sun_scale: 2.0,
        march_steps: 120,
        light_lod: false,
    }
}

#[test]
fn light_march_reaches_hzds_far_sample() {
    // 6 steps of 80 m x 1.8 reach ~3.3 km (clouds.md Design 4).
    let r = light_reach(80.0, 6);
    assert!((r - 3_301.2).abs() < 1.0, "{r}");
    assert_eq!(light_sample(0, 2, 0.5, || 0.3), 0.3, "first samples eroded");
    assert_eq!(light_sample(2, 2, 0.5, || 0.3), 0.4, "then base x 0.8");
    assert_eq!(light_sample(0, 2, 0.0, || 0.3), 0.0, "no base, nothing");
}

#[test]
fn in_scatter_stays_in_bounds_and_the_ambient_floor_holds() {
    for c in [0.0f32, 0.5, 0.8, 1.0] {
        for i in 0..=20u8 {
            for j in 0..=20u8 {
                let (d0, h) = (f32::from(i) / 20.0, f32::from(j) / 20.0);
                let v = in_scatter(d0, h, c);
                assert!((0.0..=1.0).contains(&v) && v.is_finite(), "in({d0}, {h}, {c}) = {v}");
                assert!(ambient_in_scatter(v) >= 0.4 - 1e-6, "ambient floor 0.4 at crease {c}");
                if c == 0.0 {
                    assert_eq!(v, 1.0, "crease 0 is off");
                }
            }
        }
    }
    // Dark creases: thin, low density reads darker than the dense core above the base.
    assert!(in_scatter(0.05, 0.5, 1.0) < in_scatter(0.8, 0.5, 1.0));
    assert!(in_scatter(0.8, 0.05, 1.0) < in_scatter(0.8, 0.5, 1.0), "the base receives less");
}

#[test]
fn powder_darkens_thin_cloud_toward_the_sun_less() {
    let away = powder_v2(0.002, 150.0, -1.0);
    let toward = powder_v2(0.002, 150.0, 1.0);
    assert!(away < toward && (0.0..=1.0).contains(&away) && toward < 1.0);
    assert!((powder_v2(1.0, 150.0, 0.0) - 1.0).abs() < 1e-6, "dense: no powder");
}

#[test]
fn irradiance_of_a_uniform_sky_is_its_radiance() {
    let l = Vec3::new(0.3, 0.5, 1.2);
    let e = irradiance_over_pi(|_| l, IRRADIANCE_DIRECTIONS);
    assert!(((e - l).abs() / l).max_element() < 0.02, "{e} vs {l}");
    // A sky bright only near the zenith gives less than its peak.
    let z = irradiance_over_pi(|d| l * d.y.powi(8), IRRADIANCE_DIRECTIONS);
    assert!(z.max_element() < l.max_element());
    let amb = ambient_v2([Vec3::ONE, Vec3::splat(2.0)], 0.0, &strong());
    assert!((amb - Vec3::splat(1.1)).abs().max_element() < 1e-6, "bottom: 0.55 x E0 x 2");
    let top = ambient_v2([Vec3::ONE, Vec3::splat(2.0)], 1.0, &strong());
    assert!((top - Vec3::splat(4.0)).abs().max_element() < 1e-6, "top: E1 x 2");
}

#[test]
fn phase_integrates_to_one_and_peaks_forward() {
    let l = strong();
    for k in [1.0f32, 0.5, 0.25] {
        // ∫ p dΩ = 2π ∫ p(μ) dμ, midpoint rule.
        let n = 20_000u32;
        #[allow(clippy::cast_precision_loss)]
        let sum: f64 = (0..n).map(|i| f64::from(phase_v2(-1.0 + 2.0 * (i as f32 + 0.5) / n as f32, k, &l))).sum::<f64>() * 2.0 / f64::from(n);
        let total = 2.0 * std::f64::consts::PI * sum;
        assert!((total - 1.0).abs() < 2e-3, "k {k}: {total}");
    }
    assert!(phase_v2(1.0, 1.0, &l) > phase_v2(-1.0, 1.0, &l) * 5.0, "silver lining: forward peak");
    assert!((henyey_greenstein(0.0, 0.3) - 1.0 / (4.0 * std::f32::consts::PI)).abs() < 1e-7, "isotropic");
    assert!(beer3(0.0, 1.0, &l) > beer3(4.0, 1.0, &l), "Beer falls with depth");
}

#[test]
fn march_steps_follow_cloudscape() {
    use crate::light2::march_steps;
    assert!((march_steps(0.0, 120) - 48.0).abs() < 1e-4);
    assert!((march_steps(6_000.0, 120) - 84.0).abs() < 1e-4);
    assert!((march_steps(50_000.0, 120) - 120.0).abs() < 1e-4);
}
