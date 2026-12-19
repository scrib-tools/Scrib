//! C3 tests: the ground window's CPU twin (`sample_delta` vs the shader's `ground_window_at` rule), the parameter
//! slots (`P_GROUND*`, render space across the floating origin) and the tunable overrides.

#![allow(clippy::float_cmp, clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::many_single_char_names)]

use bevy_math::Vec2;
use sf_coords::WorldPos;
use sf_tunables::{SetBy, Tunables};

use crate::ground_window::{GroundWindowFrame, sample_delta};
use crate::{GROUND_WINDOW_TEXELS, TERRAIN_GROUND_WINDOW, TERRAIN_GROUND_WINDOW_MARGIN_M, TUNABLES, TerrainSettings, params, set_ground_window};

fn frame(at: Vec2, size: f32) -> GroundWindowFrame {
    GroundWindowFrame { at, size, ex: Vec2::X, ez: Vec2::Y }
}

fn slot(p: &params::Params, i: usize) -> [f32; 4] {
    p.0[i].map(f32::from_bits)
}

/// The twin: delta 0 outside the square, at its faded edge and with fade 0; equal to the field inside; bilinear and
/// rotated frames follow the shader's `domain_mask` (`0.1..3.0 m` inside the rim) times the fade.
#[test]
fn the_twin_is_zero_outside_at_the_faded_edge_and_the_sim_inside() {
    let f = frame(Vec2::new(10.0, 20.0), 72.0);
    let n = 8u32;
    let delta = vec![0.12f32; (n * n) as usize];
    // Inside: full weight, the field's value.
    let (d, w) = sample_delta(&f, 1.0, n, &delta, Vec2::new(10.0, 20.0));
    assert!((w - 1.0).abs() < 1e-6 && (d - 0.12).abs() < 1e-6, "centre: delta {d} weight {w}");
    // 10 m from the centre (26 m inside the rim): full weight and the sim value.
    let (d, w) = sample_delta(&f, 1.0, n, &delta, Vec2::new(10.0 + 10.0, 20.0 - 5.0));
    assert!((w - 1.0).abs() < 1e-6 && (d - 0.12).abs() < 1e-6, "inside: delta {d} weight {w}");
    // Outside the square (40 m from the centre, past the 36 m rim): 0.
    assert_eq!(sample_delta(&f, 1.0, n, &delta, Vec2::new(50.0, 20.0)), (0.0, 0.0));
    // The faded edge: at the rim (e = 0) and just inside it (< 0.1 m) the mask is 0.
    assert_eq!(sample_delta(&f, 1.0, n, &delta, Vec2::new(10.0 + 36.0, 20.0)), (0.0, 0.0));
    assert_eq!(sample_delta(&f, 1.0, n, &delta, Vec2::new(10.0 + 35.95, 20.0)), (0.0, 0.0));
    // In the edge band (1 m inside the rim) the weight is between 0 and 1 and the weighted displacement smaller.
    let (d, w) = sample_delta(&f, 1.0, n, &delta, Vec2::new(10.0 + 35.0, 20.0));
    let expected = {
        let t = (1.0 - 0.1) / (3.0 - 0.1);
        t * t * (3.0 - 2.0 * t)
    };
    assert!((w - expected).abs() < 1e-5 && w > 0.0 && w < 1.0, "faded edge: weight {w} vs {expected}");
    assert!((d - 0.12).abs() < 1e-6 && d * w < d, "delta {d}, weighted {}", d * w);
    // Fade 0 (window off / warm-up) and negative fade: nothing.
    assert_eq!(sample_delta(&f, 0.0, n, &delta, Vec2::new(10.0, 20.0)), (0.0, 0.0));
    assert_eq!(sample_delta(&f, -1.0, n, &delta, Vec2::new(10.0, 20.0)), (0.0, 0.0));
    // A partial fade scales the weight.
    let (_, w) = sample_delta(&f, 0.5, n, &delta, Vec2::new(10.0, 20.0));
    assert!((w - 0.5).abs() < 1e-6, "fade scales the weight: {w}");

    // Bilinear read: two texels across the square, 0 on the west, 1 on the east.
    let bilinear = [0.0f32, 1.0, 0.0, 1.0];
    let g = frame(Vec2::ZERO, 72.0);
    let at = |x: f32| sample_delta(&g, 1.0, 2, &bilinear, Vec2::new(x, 0.0)).0;
    assert!(at(-18.0).abs() < 1e-6, "west texel centre: {}", at(-18.0));
    assert!((at(0.0) - 0.5).abs() < 1e-6, "midway: {}", at(0.0));
    assert!((at(18.0) - 1.0).abs() < 1e-6, "east texel centre: {}", at(18.0));

    // A rotated frame: local +X points along world +Z, local +Z along world -X.
    let r = GroundWindowFrame { at: Vec2::new(0.0, 0.0), size: 72.0, ex: Vec2::new(0.0, 1.0), ez: Vec2::new(-1.0, 0.0) };
    let (d, w) = sample_delta(&r, 1.0, n, &delta, Vec2::new(0.0, 10.0));
    assert!((w - 1.0).abs() < 1e-6 && (d - 0.12).abs() < 1e-6, "rotated inside: {d} {w}");
    assert_eq!(sample_delta(&r, 1.0, n, &delta, Vec2::new(40.0, 0.0)), (0.0, 0.0), "past the rotated rim");
    let local = r.to_local(Vec2::new(3.0, 4.0));
    assert!((local - Vec2::new(4.0, -3.0)).length() < 1e-6, "{local:?}");
}

/// The parameter slots carry the frame in render space (world minus the floating origin), current and previous;
/// `terrain.ground_window.enabled` off zeroes the fade (and an override of the store reaches it).
#[test]
fn ground_window_params_follow_the_origin_and_the_tunables() {
    let f = GroundWindowFrame { at: Vec2::new(100.0, 200.0), size: 72.0, ex: Vec2::new(0.0, 1.0), ez: Vec2::new(-1.0, 0.0) };
    let origin = WorldPos::new(bevy_math::IVec3::new(0, 0, 0), bevy_math::Vec3::new(4.0, 0.0, 6.0));
    let settings = TerrainSettings::default();
    let mut p = params::Params::default();
    set_ground_window(&mut p, Some((f, 0.6)), Some((f, 0.4)), origin, (0.5, 12.5, true));
    assert_eq!(slot(&p, params::P_GROUND), [96.0, 194.0, 72.0, 0.6], "centre in render space, side, fade");
    assert_eq!(slot(&p, params::P_GROUND_AXES), [0.0, 1.0, -1.0, 0.0]);
    assert_eq!(slot(&p, params::P_GROUND_PREV), [96.0, 194.0, 72.0, 0.4], "last frame for motion vectors");
    assert_eq!(slot(&p, params::P_GROUND_PREV_AXES), [0.0, 1.0, -1.0, 0.0]);
    assert_eq!(slot(&p, params::P_GROUND_SAND), [0.5, 12.5, 1.0, 0.0], "C4: sea level, film time, look on");
    // No frame: zeros for the frame; the sand env stays its own.
    set_ground_window(&mut p, None, None, origin, (0.5, 12.5, false));
    assert_eq!(slot(&p, params::P_GROUND), [0.0; 4]);
    assert_eq!(slot(&p, params::P_GROUND_PREV), [0.0; 4]);
    assert_eq!(slot(&p, params::P_GROUND_SAND), [0.5, 12.5, 0.0, 0.0], "look off");

    // Tunables: declared, catalogued, defaults, and an override changes the fade the layer draws.
    for d in [
        &TERRAIN_GROUND_WINDOW as &dyn sf_tunables::AnyDef,
        &TERRAIN_GROUND_WINDOW_MARGIN_M,
        &crate::TERRAIN_SAND_LOOK,
    ] {
        assert!(TUNABLES.iter().any(|x| x.name() == d.name()), "catalogued: {}", d.name());
    }
    assert!(TerrainSettings::default().ground_window_enabled);
    assert!(TerrainSettings::default().sand_look_enabled);
    assert!((TerrainSettings::default().ground_window_margin_m - 0.25).abs() < 1e-6);
    assert!((settings.ground_window_fade(0.6) - 0.6).abs() < 1e-6);
    assert!((settings.ground_window_fade(2.0) - 1.0).abs() < 1e-6, "clamped");
    let mut store = Tunables::default();
    for d in [
        &TERRAIN_GROUND_WINDOW as &dyn sf_tunables::AnyDef,
        &TERRAIN_GROUND_WINDOW_MARGIN_M,
        &crate::TERRAIN_SAND_LOOK,
    ] {
        store.register_any(d).expect("registers");
    }
    let id = store.id_of(&TERRAIN_GROUND_WINDOW).expect("registered");
    assert!(store.read(id));
    store.write(id, false, SetBy::User).expect("in range");
    let s = TerrainSettings { ground_window_enabled: store.read(id), ..TerrainSettings::default() };
    assert_eq!(s.ground_window_fade(0.6), 0.0, "override off: layer 3 draws nothing");
    // C4: the sand look switch reaches the params (an override off writes 0 in P_GROUND_SAND.z).
    let id = store.id_of(&crate::TERRAIN_SAND_LOOK).expect("registered");
    assert!(store.read(id));
    store.write(id, false, SetBy::User).expect("in range");
    let s = TerrainSettings { sand_look_enabled: store.read(id), ..TerrainSettings::default() };
    set_ground_window(&mut p, None, None, origin, (0.0, 0.0, s.sand_look_enabled));
    assert_eq!(slot(&p, params::P_GROUND_SAND)[2], 0.0, "override off: sand layers draw their layer textures");
    assert!((GROUND_WINDOW_TEXELS as f32 - 2048.0).abs() < 1e-6, "the window textures cover the largest sand grid");
}
