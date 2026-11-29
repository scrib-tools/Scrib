//! CL-1 noise v2 (cloudscape port): golden texels, tiling, determinism, ranges.
//!
//! Golden values come from an independent Python (f64) port of cloudscape's GLSL at
//! `3bd765e1` (`pcg3d`, `perlinP`, `worleyP`, `alligatorP`, `FS_SHAPE`, `FS_DETAIL`, `FS_CURL`),
//! not from this crate's code.

use glam::{UVec3, Vec2, Vec3};

use crate::noise2::{
    alligator, curl_map, curl_texel, detail_texel, detail_volume2, pcg3d, perlin, shape_texel, snorm, worley, DetailKind, ShapeKind, CURL_SIZE,
    DETAIL2_SIZE,
};

const TOL: f32 = 2e-4;

fn close(got: [f32; 4], want: [f32; 4], what: &str) {
    for (k, (g, w)) in got.iter().zip(want).enumerate() {
        assert!((g - w).abs() < TOL, "{what} channel {k}: got {g}, want {w}");
    }
}

#[test]
fn pcg3d_matches_the_glsl_hash() {
    assert_eq!(pcg3d(UVec3::new(4096, 4097, 4098)), UVec3::new(3_958_879_340, 1_555_653_628, 2_976_443_167));
}

#[test]
fn shape_texels_match_cloudscape() {
    let p = Vec3::new(0.1, 0.2, 0.3);
    close(shape_texel(p, ShapeKind::PerlinWorley), [0.706_276, 0.377_196, 0.460_867, 0.208_688], "perlin-worley");
    close(shape_texel(p, ShapeKind::PerlinAlligator), [0.795_809, 0.567_039, 0.562_994, 0.460_941], "perlin-alligator");
}

#[test]
fn detail_texels_match_cloudscape() {
    let p = Vec3::new(0.7, 0.05, 0.9);
    close(detail_texel(p, DetailKind::Alligator), [0.720_681, 0.510_123, 0.603_116, 1.0], "alligator");
    close(detail_texel(p, DetailKind::Worley), [0.622_042, 0.441_918, 0.500_792, 1.0], "worley");
    close(detail_texel(p, DetailKind::Billow), [0.219_938, 0.281_733, 0.318_779, 1.0], "billow");
}

#[test]
fn curl_texel_matches_cloudscape() {
    close(curl_texel(Vec2::new(0.3, 0.6)), [0.280_572, -0.103_871, -0.515_210, 1.0], "curl");
}

#[test]
fn cell_noises_tile_with_their_period() {
    let p = Vec3::new(1.37, 2.81, 0.42);
    for per in [4_i64, 8, 16] {
        #[allow(clippy::cast_precision_loss)]
        let shift = per as f32;
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            let q = p + axis * shift;
            assert!((perlin(p, per) - perlin(q, per)).abs() < 1e-4, "perlin period {per}");
            assert!((worley(p, per) - worley(q, per)).abs() < 1e-4, "worley period {per}");
            assert!((alligator(p, per) - alligator(q, per)).abs() < 1e-4, "alligator period {per}");
        }
    }
}

#[test]
fn texels_stay_in_range() {
    for i in 0..64_u8 {
        let t = f32::from(i) / 64.0;
        let p = Vec3::new(t, (t * 7.3).fract(), (t * 3.1).fract());
        for v in shape_texel(p, ShapeKind::PerlinWorley).into_iter().chain(shape_texel(p, ShapeKind::PerlinAlligator)) {
            assert!((0.0..=1.0).contains(&v) && v.is_finite(), "shape {v} at {p}");
        }
        for v in detail_texel(p, DetailKind::Alligator).into_iter().chain(detail_texel(p, DetailKind::Billow)) {
            assert!((0.0..=1.0).contains(&v) && v.is_finite(), "detail {v} at {p}");
        }
        for v in curl_texel(p.truncate()) {
            assert!((-1.0..=1.0).contains(&v) && v.is_finite(), "curl {v} at {p}");
        }
    }
}

#[test]
fn volumes_are_deterministic_and_sized() {
    let a = detail_volume2(DetailKind::Alligator);
    assert_eq!(a.len(), (DETAIL2_SIZE as usize).pow(3) * 4);
    assert_eq!(a, detail_volume2(DetailKind::Alligator));
    assert_ne!(a, detail_volume2(DetailKind::Worley));
    let c = curl_map();
    assert_eq!(c.len(), (CURL_SIZE as usize).pow(2) * 4);
    assert_eq!(c, curl_map());
    assert_eq!(c[3], snorm(1.0), "curl alpha");
}

#[test]
fn snorm_rounds_to_the_signed_byte() {
    assert_eq!(snorm(1.0), 127);
    assert_eq!(snorm(-1.0).cast_signed(), -127);
    assert_eq!(snorm(0.0), 0);
    assert_eq!(snorm(-0.5).cast_signed(), -64);
}

/// Prints the generation time and channel means of both shape kinds (cloudscape bakes on the GPU
/// at start; ours runs off-thread on the CPU).
#[test]
#[ignore = "measurement: CL-1 generation time and channel means"]
fn measure_generation() {
    for kind in [ShapeKind::PerlinWorley, ShapeKind::PerlinAlligator] {
        let t = std::time::Instant::now();
        let v = crate::noise2::shape_volume2(kind);
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        let mut sum = [0.0_f64; 4];
        for px in v.as_chunks::<4>().0 {
            for k in 0..4 {
                sum[k] += f64::from(px[k]) / 255.0;
            }
        }
        #[allow(clippy::cast_precision_loss)]
        let n = (v.len() / 4) as f64;
        println!("shape {kind:?}: {ms:.0} ms, means {:.3} {:.3} {:.3} {:.3}", sum[0] / n, sum[1] / n, sum[2] / n, sum[3] / n);
    }
    let t = std::time::Instant::now();
    let _ = detail_volume2(DetailKind::Alligator);
    println!("detail alligator: {:.0} ms", t.elapsed().as_secs_f64() * 1000.0);
}

/// CL-3: the mip chain is the box filter of each level, down to 1³, level after level.
#[test]
fn mips_box_filter_down_to_one_texel() {
    use crate::noise2::{mip_levels, with_mips};
    assert_eq!((mip_levels(128), mip_levels(64), mip_levels(1)), (8, 7, 1));
    let n = 4usize;
    let base: Vec<u8> = (0..n * n * n * 4).map(|i| u8::try_from((i * 37) % 251).unwrap_or(0)).collect();
    let all = with_mips(base.clone(), 4);
    assert_eq!(all.len(), (64 + 8 + 1) * 4, "4³ + 2³ + 1³ texels");
    assert_eq!(&all[..base.len()], &base[..], "level 0 untouched");
    // Level 1 texel (1, 0, 1), channel 2: the rounded mean of its 8 children.
    let child = |x: usize, y: usize, z: usize| u32::from(base[((z * n + y) * n + x) * 4 + 2]);
    let mut sum = 4;
    for (dx, dy, dz) in (0..8).map(|k| (k & 1, (k >> 1) & 1, k >> 2)) {
        sum += child(2 + dx, dy, 2 + dz);
    }
    // Its index in level 1 (m = 2): (z 1 · m + y 0) · m + x 1 = 5.
    assert_eq!(u32::from(all[base.len() + 5 * 4 + 2]), sum / 8);
    let flat = with_mips(vec![200u8; 8 * 8 * 8 * 4], 8);
    assert!(flat.iter().all(|&v| v == 200), "a constant volume stays constant");
}

#[test]
fn weather_field_matches_cloudscape() {
    use crate::noise2::weather_texel;
    close(weather_texel(Vec2::new(0.3, 0.6)), [0.373_931, 0.368_498, 0.0, 1.0], "weather a");
    close(weather_texel(Vec2::new(0.81, 0.07)), [0.361_501, 0.330_089, 0.0, 1.0], "weather b");
    let w = crate::noise2::weather_map2();
    assert_eq!(w.len(), (crate::noise2::WEATHER2_SIZE as usize).pow(2) * 4);
}
