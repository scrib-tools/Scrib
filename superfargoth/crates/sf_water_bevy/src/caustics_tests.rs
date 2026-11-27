//! U5b1: the caustics array's size per tier, the frame's gating, the margin, the uniform and the
//! once-per-frame guard (spec `water-caustics.md` "U5: caustics", "Test").

#![allow(clippy::float_cmp)] // the uniform carries the twin's values exactly

use bevy_math::{UVec4, Vec3};
use sf_water::caustics::{flat_refracted, plane_depths};

use crate::caustics::margin_texels;
use crate::{CausticsDims, CausticsFrame, CausticsGuard, CausticsUniform, WaterCausticsSettings, WaterQuality, MAX_CAUSTICS_PLANES};

#[allow(clippy::unnecessary_wraps)] // compared with `WaterQuality::caustics`
const fn dims(planes: u32, grid: u32) -> Option<CausticsDims> {
    Some(CausticsDims { planes, grid })
}

/// Low none, Medium 2 × 128², High and Ultra 4 × 256² at the default planes; the tier caps what the
/// tunable asks (Medium 2, High 8) and never goes under 2.
#[test]
fn caustics_array_follows_quality() {
    let planes = WaterCausticsSettings::default().planes;
    assert_eq!(WaterQuality::Low.caustics(planes), None);
    assert_eq!(WaterQuality::Medium.caustics(planes), dims(2, 128));
    assert_eq!(WaterQuality::High.caustics(planes), dims(4, 256));
    assert_eq!(WaterQuality::Ultra.caustics(planes), dims(4, 256));
    assert_eq!(WaterQuality::Medium.caustics(8), dims(2, 128));
    assert_eq!(WaterQuality::High.caustics(8), dims(8, 256));
    assert_eq!(WaterQuality::High.caustics(20), dims(u32::try_from(MAX_CAUSTICS_PLANES).expect("small"), 256));
    assert_eq!(WaterQuality::High.caustics(1), dims(2, 256));
    for q in [WaterQuality::Medium, WaterQuality::High, WaterQuality::Ultra] {
        assert_eq!(q.caustics(planes).map(|d| d.grid as usize), Some(q.resolution()), "{q:?}: one texel per FFT texel");
    }
}

/// Two water views in one frame: one raster; the next frame rasters again.
#[test]
fn caustics_raster_once_per_frame() {
    let guard = CausticsGuard::default();
    assert!(guard.claim(1), "first view of frame 1");
    assert!(!guard.claim(1), "second view of frame 1");
    assert!(guard.claim(2), "first view of frame 2");
    assert!(!guard.claim(2));
}

/// Noon sun (white, 100 klx) and a full moon (0.3 lx), toward each.
fn sky(sun_y: f32) -> Vec<(Vec3, Vec3)> {
    vec![(Vec3::splat(0.3), Vec3::new(0.0, 0.8, 0.6)), (Vec3::splat(100_000.0), Vec3::new(0.6, sun_y, 0.0).normalize())]
}

/// The frame is off with the switch off, on Low, with no light or every light below the horizon;
/// on, it keys on the brightest light (by day the sun), with the tier's planes at the geometric depths.
#[test]
fn caustics_frame_gates_and_keys_on_the_sun() {
    let s = WaterCausticsSettings::default();
    let off = WaterCausticsSettings { enabled: false, ..s };
    assert_eq!(CausticsFrame::of(&off, WaterQuality::High, &sky(0.8), 1), None, "switch off");
    assert_eq!(CausticsFrame::of(&s, WaterQuality::Low, &sky(0.8), 1), None, "Low");
    assert_eq!(CausticsFrame::of(&s, WaterQuality::High, &[], 1), None, "no light");
    let night = [(Vec3::splat(100_000.0), Vec3::new(0.0, -0.5, 0.8).normalize())];
    assert_eq!(CausticsFrame::of(&s, WaterQuality::High, &night, 1), None, "sun below the horizon");

    let f = CausticsFrame::of(&s, WaterQuality::High, &sky(0.8), 7).expect("sun up");
    assert_eq!(f.key, 1, "the sun outshines the moon");
    assert!((f.to_sun - Vec3::new(0.6, 0.8, 0.0)).length() < 1e-6, "unit toward the sun");
    assert_eq!(f.dims, CausticsDims { planes: 4, grid: 256 });
    assert_eq!(f.tick, 7);
    let want = plane_depths(4, s.look.depth_min_m, s.look.depth_max_m);
    assert_eq!(&f.depths[..4], want.as_slice());
    assert!(f.depths[4..].iter().all(|&d| d == 0.0));
    // The moon alone above the horizon keys the frame at night.
    let moon = CausticsFrame::of(&s, WaterQuality::Medium, &sky(-0.5), 1).expect("moon up");
    assert_eq!((moon.key, moon.dims.planes), (0, 2));
}

/// The margin is `ceil(min(margin_m, L)·N/L)` texels: 1.5 m on the 4 m tile at 256² is 96, on the
/// 16 m tile at 128² 12; a margin past the tile is clamped to it (one tile, ≤ 9 aliases).
#[test]
fn margin_is_clamped_to_one_tile() {
    assert_eq!(margin_texels(1.5, 4.0, 256), 96);
    assert_eq!(margin_texels(1.5, 16.0, 128), 12);
    assert_eq!(margin_texels(1.51, 4.0, 256), 97, "rounds up");
    assert_eq!(margin_texels(6.0, 4.0, 256), 256, "clamped to the tile");
    assert_eq!(margin_texels(1.5, 0.0, 256), 0);
}

/// The uniform carries the twin's quantities: `1/n_w`, the flat refraction and its floor, the grid,
/// margin, target side and layer, the tile, texel and rest area, the clamp and the depths.
#[test]
fn caustics_uniform_carries_the_twins_quantities() {
    let s = WaterCausticsSettings::default();
    let f = CausticsFrame::of(&s, WaterQuality::High, &sky(0.8), 1).expect("sun up");
    let u = CausticsUniform::new(&f, 3, 4.0);
    assert_eq!(u.grid, UVec4::new(256, 96, 448, 3));
    let h = 4.0 / 256.0;
    assert_eq!((u.tile.x, u.tile.y, u.tile.z, u.tile.w), (4.0, h, 0.5 * h * h, s.max_ratio));
    assert!((u.to_sun.w - 1.0 / sf_water::underwater::WATER_IOR).abs() < 1e-7);
    assert_eq!(u.flat.truncate(), flat_refracted(f.to_sun));
    assert_eq!(u.flat.w, sf_water::caustics::MIN_DESCENT);
    assert_eq!([u.depths[0].x, u.depths[0].y, u.depths[0].z, u.depths[0].w], [f.depths[0], f.depths[1], f.depths[2], f.depths[3]]);
}
