//! The guard of BG-16 and BG-293 on the shipped weathers: a blended surface (the Ghostfence, a sail, smoke)
//! gets the fog, banks, clouds and haze of the land beside it. The comparison is the framework's
//! (`sf_atmos::translucent::worst_difference`); this file feeds it every weather at several hours.
//!
//! With a rain curtain of the weather's own density across 1-6 km, so some distances lie inside it (BG-293).

use glam::Vec3;
use mw_weather::WeatherType;
use sf_sky_bevy::sf_sky::SkyClock;
use sf_atmos_bevy::sf_atmos::far_weather::{FarGrid, FarRay};
use sf_atmos_bevy::sf_atmos::fog::FogSegment;
use sf_atmos_bevy::sf_atmos::storm::STORM_SEGMENTS;
use sf_atmos_bevy::sf_atmos::translucent::{CloudTap, MediaRay, TranslucentGrid, worst_difference};
use sf_atmos_bevy::sf_atmos::valley_fog::FogMapTexel;
use sf_atmos_bevy::sf_atmos::{FogSettings, FroxelSettings};
use sf_atmos_bevy::VALLEY_FADE;

use crate::light_budget_tests::{DAY, frame, shipped_book, sky};

const HOURS: [f64; 6] = [0.0, 5.0, 7.0, 12.0, 18.0, 21.0];
/// (altitude, the ray's vertical cosine): on the shore, on a rise, on a hill and on a mountain looking down.
const CAMERAS: [(f32, f32); 5] = [(2.0, 0.0), (10.0, 0.02), (40.0, -0.004), (150.0, -0.03), (600.0, -0.06)];
const DISTANCES: [f32; 9] = [50.0, 150.0, 384.0, 700.0, 1_200.0, 1_900.0, 3_000.0, 5_000.0, 10_000.0];

/// The largest difference allowed (of 1: the whole light or transmittance).
// tunables: const (test limit)
const LIMIT: f32 = 0.05;

/// The worst difference over every weather, hour, camera and distance, and where it is; `banks` and
/// `clouds`: whether the blended surface gets them (the two old bugs when not); `valley`: the valley fog.
fn worst(banks: bool, clouds: bool, valley: bool) -> (f32, String) {
    let (mut book, sky) = (shipped_book(), sky());
    // Foggy with its valley fog (`sky.fog.valley`), which the shipped `clouds.ron` gives it.
    book.valley_fog = true;
    let froxels = FroxelSettings::high();
    let grid = TranslucentGrid::new(&froxels, 32_000.0);
    let mut worst = (0.0_f32, String::new());
    for ty in WeatherType::ALL {
        let mut worst_here = 0.0_f32;
        for hour in HOURS {
            let mut fog = sf_weather_bevy::fog_settings(&frame(&book, ty, SkyClock::at(DAY, hour, &sky.calendar)).fog, 1.0, &FogSettings::default());
            fog.local.reach = sf_weather_bevy::FOG_PRECIP_REACH.default_value();
            let cover = book.preset_record(book.preset(&ty.preset_id()).expect("shipped")).clouds.coverage;
            // A cloud in front of the far land, as thick as the weather's cover.
            let taps = [CloudTap { light: Vec3::splat(0.6 * cover), transmittance: 1.0 - cover, distance: 2_300.0, cut: 3e4 }];
            let mask = |d: f32| fog.banks.mask(0.5 + 0.2 * (d / 170.0).sin(), 0.5 + 0.2 * (d / 45.0).cos());
            let aerial = |d: f32| {
                let t = Vec3::new((-d * 2e-5).exp(), (-d * 3e-5).exp(), (-d * 5e-5).exp());
                (Vec3::new(0.3, 0.4, 0.6) * (Vec3::ONE - t), t)
            };
            // The weather's rain share of its fog, standing as a curtain (at least a light one).
            let rain = (fog.height.density * fog.local.share).max(2e-4);
            let point = |t: f32| {
                let sigma = rain * ((t - 1_000.0) / 800.0).clamp(0.0, 1.0) * ((6_000.0 - t) / 800.0).clamp(0.0, 1.0);
                (Vec3::splat(sigma), sigma)
            };
            let curtain = FarRay { point: &point, haze: &|d| { let (l, t) = aerial(d); (l, t, Vec3::ZERO) } };
            // Low ground at sea level, its fog thickening over the fade distance from 300 m on.
            let low = |t: f32| {
                let place = fog.valley.over(0.0);
                FogMapTexel { density: place.density * ((t - 300.0) / VALLEY_FADE.default_value()).clamp(0.0, 1.0), ..place }
            };
            for (h_cam, mu) in CAMERAS {
                let froxel = |d: f32| {
                    let steps = |i: u16| d * (f32::from(i) + 0.5) / 64.0;
                    let valley: f32 = (0..64).map(|i| low(steps(i)).density_at(h_cam + mu * steps(i)) * d / 64.0).sum();
                    let t = (-valley - fog.height_depth(h_cam, mu, 0.0, d) - 0.5 * fog.banks.layer.optical_depth(h_cam, mu, d)).exp();
                    FogSegment { light: Vec3::splat(1.0 - t), transmittance: t }
                };
                let ray = MediaRay { froxels: Some((&froxel, froxels.far)), fog: Some(&fog), h_cam, mu, src: Vec3::ONE, aerial: &aerial, far_media: true, bank: &mask, clouds: &taps, clouds_far: 3e4, far: Some((FarGrid { slices: STORM_SEGMENTS, reach: 8_192.0 }, &curtain)), valley: Some(&low) };
                let blended = MediaRay { bank: if banks { &mask } else { &|_| 0.0 }, clouds: if clouds { &taps } else { &[] }, valley: if valley { Some(&low) } else { None }, ..ray };
                let seen: Vec<f32> = DISTANCES.into_iter().filter(|d| h_cam + mu * d > -20.0).collect();
                let (e, d) = worst_difference(&grid, &blended, (&ray, &fog), &seen);
                worst_here = worst_here.max(e);
                if e > worst.0 {
                    worst = (e, format!("{} at {hour} h, camera {h_cam} m, slope {mu}, {d} m away", ty.name()));
                }
            }
        }
        if banks && clouds && valley {
            println!("{:<13} {worst_here:.4}", ty.name());
        }
    }
    worst
}

#[test]
fn every_weather_fogs_blended_and_solid_surfaces_alike() {
    let (e, at) = worst(true, true, true);
    let ((no_banks, banks_at), (no_clouds, clouds_at)) = (worst(false, true, true), worst(true, false, true));
    let (no_valley, valley_at) = worst(true, true, false);
    println!("worst {e:.4}: {at}; without banks {no_banks:.3} ({banks_at}), without clouds {no_clouds:.3} ({clouds_at}), without valley fog {no_valley:.3} ({valley_at})");
    assert!(e < LIMIT, "{e}: {at}");
    assert!(no_banks > 3.0 * LIMIT, "the guard misses a medium without banks: {no_banks}");
    assert!(no_clouds > 3.0 * LIMIT, "the guard misses a medium without clouds: {no_clouds}");
    assert!(no_valley > 3.0 * LIMIT, "the guard misses a medium without valley fog: {no_valley}");
}

/// Foggy's sky under the two values of `sky.fog.valley`: the light that reaches the ground stays.
#[test]
fn valley_fog_keeps_foggys_daylight() {
    let (old, mut new) = (shipped_book(), shipped_book());
    new.valley_fog = true;
    assert!(!old.valley_fog);
    for hour in HOURS {
        let clock = SkyClock::at(DAY, hour, &sky().calendar);
        let (a, b) = (frame(&old, WeatherType::Foggy, clock), frame(&new, WeatherType::Foggy, clock));
        assert!(b.fog.valley.density > 0.0 && a.fog.valley.density <= 0.0);
        assert_eq!(format!("{:?}", a.sky), format!("{:?}", b.sky), "{hour} h");
    }
}
