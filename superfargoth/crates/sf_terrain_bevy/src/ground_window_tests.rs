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
    set_ground_window(&mut p, Some((f, 0.6)), Some((f, 0.4)), origin, (0.5, 12.5, Some(crate::SandLook::Swash)));
    assert_eq!(slot(&p, params::P_GROUND), [96.0, 194.0, 72.0, 0.6], "centre in render space, side, fade");
    assert_eq!(slot(&p, params::P_GROUND_AXES), [0.0, 1.0, -1.0, 0.0]);
    assert_eq!(slot(&p, params::P_GROUND_PREV), [96.0, 194.0, 72.0, 0.4], "last frame for motion vectors");
    assert_eq!(slot(&p, params::P_GROUND_PREV_AXES), [0.0, 1.0, -1.0, 0.0]);
    assert_eq!(slot(&p, params::P_GROUND_SAND), [0.5, 12.5, 1.0, 0.0], "C4: sea level, film time, the swash arm");
    // No frame: zeros for the frame; the sand env stays its own.
    set_ground_window(&mut p, None, None, origin, (0.5, 12.5, None));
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
    assert_eq!(TerrainSettings::default().sand_look, crate::SandLook::Swash, "owner 2026-12-20: swash is the default");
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
    // The look's code is compiled in only for a material that uses it.
    for sand_look in [false, true] {
        let m = crate::TerrainMaterial { sand_look, ..Default::default() };
        assert_eq!(crate::material::TerrainKey::from(&m).sand_look, sand_look);
    }
    // C4: the sand look's arm reaches the params (P_GROUND_SAND.z: 1 swash, 2 texture, 0 off) and decides whether
    // the sand maps are made without a ground window (swash: on any terrain with a sand layer).
    let id = store.id_of(&crate::TERRAIN_SAND_LOOK).expect("registered");
    assert_eq!(store.read(id), "swash");
    for (name, code, maps_without_window) in [("swash", 1.0, true), ("texture", 2.0, false), ("off", 0.0, false)] {
        store.write(id, name, SetBy::User).expect("a declared choice");
        let s = TerrainSettings { sand_look: crate::SandLook::from_choice(store.read(id)), ..TerrainSettings::default() };
        let arm = (s.sand_look != crate::SandLook::Off).then_some(s.sand_look);
        set_ground_window(&mut p, None, None, origin, (0.0, 0.0, arm));
        assert_eq!(slot(&p, params::P_GROUND_SAND)[2], code, "override {name}: the shader's arm");
        assert_eq!(s.sand_look.needs_maps(false, true), maps_without_window, "override {name}: sand maps with no window");
        assert!(!s.sand_look.needs_maps(true, false), "override {name}: no sand layer, no sand maps");
    }
    assert!(crate::SandLook::Texture.needs_maps(true, true), "texture: its film reads the noise map in the window");
    assert!((GROUND_WINDOW_TEXELS as f32 - 2048.0).abs() < 1e-6, "the window textures cover the largest sand grid");
}

/// `surface.wesl` leaves the cliff rock unread where the ground's height wins the blend whole: never where the rock shows.
#[test]
fn the_unread_cliff_rock_has_no_share_in_the_blend() {
    let steps = |n: u8| (0..=n).map(move |i| f32::from(i) / f32::from(n));
    let mut skipped = 0;
    for depth in [0.05, 0.2, 0.5] {
        for ((near_h, cliff_w), rock_h) in steps(50).flat_map(|a| steps(50).map(move |b| (a, b))).flat_map(|p| steps(20).map(move |r| (p, r))) {
            if near_h < 2.0 * cliff_w + depth {
                continue;
            }
            skipped += 1;
            let (hg, hr) = (near_h + (1.0 - cliff_w), rock_h + cliff_w);
            let br = (hr - (hg.max(hr) - depth)).max(0.0);
            assert!(br < 1e-6, "ground {near_h}, cliff {cliff_w}, rock {rock_h}: {br}");
        }
    }
    assert!(skipped > 1000, "{skipped}");
}
