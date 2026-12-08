//! U6b1: the shafts volume's size per tier, the frame's gating, the history rule per view and the
//! uniform (spec `water-shafts.md` "U6: froxel shafts", "Tests").

#![allow(clippy::float_cmp)] // the uniform carries the twin's values exactly

use bevy_math::{IVec3, Mat4, Vec3, Vec4};
use sf_water::caustics::flat_refracted;
use sf_water::underwater::sun_term;

use crate::{CausticsBody, ShaftsFrame, ShaftsHistory, ShaftsUniform, UnderwaterCaustics, UnderwaterUniform, WaterQuality, WaterShaftsSettings, ULTRA_SLICES};

/// A noon sun (bright, high) and a dim moon below the horizon.
fn lights() -> Vec<(Vec3, Vec3)> {
    vec![(Vec3::splat(100_000.0), Vec3::new(0.3, 0.9, 0.2).normalize()), (Vec3::splat(0.5), Vec3::new(0.0, -0.5, 1.0).normalize())]
}

/// Low and Medium none (U3's analytic term), High 160 × 90 × 48 at the default, Ultra 160 × 90 × 64;
/// the tunable's range bounds what is asked, Ultra never goes under 64.
#[test]
fn shafts_volume_follows_quality() {
    let slices = WaterShaftsSettings::default().slices;
    assert_eq!(WaterQuality::Low.shafts(slices), None);
    assert_eq!(WaterQuality::Medium.shafts(slices), None);
    assert_eq!(WaterQuality::High.shafts(slices), Some([160, 90, 48]));
    assert_eq!(WaterQuality::Ultra.shafts(slices), Some([160, 90, ULTRA_SLICES]));
    assert_eq!(WaterQuality::Ultra.shafts(100), Some([160, 90, 100]));
    assert_eq!(WaterQuality::High.shafts(500), Some([160, 90, 128]));
    assert_eq!(WaterQuality::High.shafts(1), Some([160, 90, 16]));
}

/// The frame runs only with the switch on, on High or Ultra and with the key light above the
/// horizon; it carries the key light alone (the brighter one), its flat refraction and the settings'
/// froxel layout (clamped history, per-froxel jitter, no lights).
#[test]
fn frame_is_off_without_switch_tier_or_sun() {
    let on = WaterShaftsSettings::default();
    let off = WaterShaftsSettings { enabled: false, ..on };
    let l = lights();
    assert_eq!(ShaftsFrame::of(&off, WaterQuality::High, &l, 1, IVec3::ZERO), None);
    assert_eq!(ShaftsFrame::of(&on, WaterQuality::Medium, &l, 1, IVec3::ZERO), None);
    assert_eq!(ShaftsFrame::of(&on, WaterQuality::High, &l[1..], 1, IVec3::ZERO), None, "the only light is below the horizon");
    assert_eq!(ShaftsFrame::of(&on, WaterQuality::High, &[], 1, IVec3::ZERO), None);
    let f = ShaftsFrame::of(&on, WaterQuality::High, &l, 7, IVec3::new(1, 0, -2)).expect("a sunny frame");
    assert_eq!(f.to_light, l[0].1);
    assert_eq!(f.e_key, sun_term(l[0].0, l[0].1), "the key light alone, not the sum");
    assert_eq!(f.t0, flat_refracted(l[0].1));
    assert_eq!(f.froxels, on.core.froxels([160, 90, 48], on.history));
    assert!(f.froxels.clamp && f.froxels.max_lights == 0);
    assert_eq!((f.frame, f.origin_cell), (7, IVec3::new(1, 0, -2)));
}

/// The history is read only after a run on the previous render frame at the same grid: a first run,
/// a run after an `Above` frame (nothing ran) and a run at a new grid start fresh. The inject
/// textures swap each run; the origin's shift is the cell delta in metres.
#[test]
fn history_invalid_after_an_above_frame() {
    let grid = [160, 90, 48];
    let (a, b) = (Mat4::from_scale(Vec3::splat(2.0)), Mat4::from_scale(Vec3::splat(3.0)));
    let mut h = ShaftsHistory::default();
    let s1 = h.step(10, grid, a, Vec3::X, IVec3::ZERO, 0.5);
    assert!(!s1.valid && s1.write_a);
    assert_eq!((s1.prev_clip_from_world, s1.origin_shift), (a, Vec3::ZERO), "a fresh run reprojects onto itself");
    let s2 = h.step(11, grid, b, Vec3::Y, IVec3::new(1, 0, 0), 0.125);
    assert!(s2.valid && !s2.write_a);
    assert_eq!((s2.prev_clip_from_world, s2.prev_camera), (a, Vec3::X));
    assert_eq!(s2.origin_shift, Vec3::new(sf_coords::GRID_CELL, 0.0, 0.0));
    assert_eq!((s1.history_exposure, s2.history_exposure), (1.0, 0.25), "exposure now / exposure when stored");
    // Frame 12 is above the water: nothing runs, so frame 13's history is two frames old.
    let s3 = h.step(13, grid, a, Vec3::Z, IVec3::new(1, 0, 0), 0.5);
    assert!(!s3.valid, "a history from before an Above frame");
    assert_eq!(s3.history_exposure, 1.0);
    let s4 = h.step(14, [160, 90, 64], a, Vec3::Z, IVec3::new(1, 0, 0), 0.5);
    assert!(!s4.valid, "a new grid");
    assert!(h.step(15, [160, 90, 64], a, Vec3::Z, IVec3::new(1, 0, 0), 0.5).valid);
    assert_eq!(h.runs, 5);
}

/// The uniform carries the view's unjittered matrices, the body's optics, level, caustics share,
/// cookie and swell, the band and the waterline's steps, the frame's key light and layout.
#[test]
#[allow(clippy::cast_precision_loss)]
fn uniform_follows_the_view_medium_and_body() {
    let settings = WaterShaftsSettings::default();
    let frame = ShaftsFrame::of(&settings, WaterQuality::High, &lights(), 3, IVec3::ZERO).expect("a sunny frame");
    let under = UnderwaterUniform {
        absorption: Vec4::new(0.3, 0.05, 0.02, 0.0),
        scattering: Vec4::new(0.01, 0.02, 0.03, 0.0),
        params: Vec4::new(2.0, 1.2, 0.6, 0.0),
        line: Vec4::new(1.0, 0.0, 3.0, 64.0),
        ..UnderwaterUniform::default()
    };
    let body = UnderwaterCaustics::new(CausticsBody { caustics: 0.5, level: -1.5, swell: 0.7, chop: 2.0 }, None);
    let mut h = ShaftsHistory::default();
    let _ = h.step(2, frame.froxels.size, Mat4::IDENTITY, Vec3::ZERO, IVec3::ZERO, 0.125);
    let step = h.step(3, frame.froxels.size, Mat4::IDENTITY, Vec3::ZERO, IVec3::ZERO, 0.25);
    let world_from_view = Mat4::from_translation(Vec3::new(1.0, -4.0, 2.0));
    let clip_from_view = Mat4::from_diagonal(Vec4::new(1.0, 1.8, 0.5, 1.0));
    let u = ShaftsUniform::new(&frame, &step, (world_from_view, clip_from_view, 0.25), &under, &body, 0.6);
    let optics = under.optics();
    assert_eq!(u.world_from_clip, world_from_view * clip_from_view.inverse());
    assert_eq!((u.camera, u.forward, u.exposure), (Vec3::new(1.0, -4.0, 2.0), Vec3::NEG_Z, 0.25));
    assert_eq!((u.near, u.far, u.size), (settings.core.near_m, settings.core.far_m, Vec3::new(160.0, 90.0, 48.0)));
    assert_eq!((u.history, u.history_valid, u.flags), (settings.history, 1, 3));
    assert_eq!((u.sigma_t, u.sigma_s, u.kd), (optics.extinction(), optics.scattering, optics.extinction() * 1.2));
    assert_eq!((u.level, u.band, u.iterations), (-1.5, 0.6, 3));
    assert_eq!(u.caustics_k, settings.core.strength * 0.5 * 2.0, "strength × the body's caustics × its chop, no s_dir");
    assert_eq!((u.cookie, u.misc.x, u.misc.z), (0, 0.7, 2.0));
    assert!((u.misc.y - 2.0 / (clip_from_view.y_axis.y * 90.0)).abs() < 1e-7, "one froxel's width per metre");
    assert_eq!((u.e_key, u.t0, u.to_light), (frame.e_key, frame.t0, frame.to_light));
    assert_eq!(u.g, 0.6, "U6c: the camera body's phase_g (the post's params.z)");
    assert!(u.jitter.cmpge(Vec3::ZERO).all() && u.jitter.cmplt(Vec3::ONE).all());
}

/// U3-T: the shafts' key light takes the atmosphere's share per channel (`light_pairs`): `e_key` is
/// today's times it; a share of 1 leaves it as today.
#[test]
fn e_key_takes_the_atmosphere_share() {
    use crate::caustics::light_pairs;
    use crate::WaterLightTransmittance;
    let at = bevy_transform::components::GlobalTransform::from_rotation(bevy_math::Quat::from_rotation_x(-60f32.to_radians()));
    let light = bevy_light::DirectionalLight { illuminance: 1000.0, color: bevy::color::Color::WHITE, ..bevy_light::DirectionalLight::default() };
    let settings = WaterShaftsSettings::default();
    let frame = |t: Option<&WaterLightTransmittance>| ShaftsFrame::of(&settings, WaterQuality::High, &light_pairs([(&light, &at, t)].into_iter()), 1, IVec3::ZERO).expect("sun up");
    let today = frame(None);
    assert_eq!(frame(Some(&WaterLightTransmittance::default())), today);
    let through = Vec3::new(0.3, 0.2, 0.1);
    let low = frame(Some(&WaterLightTransmittance(through)));
    assert!((low.e_key - today.e_key * through).abs().max_element() < 1e-4, "{:?} vs {:?}", low.e_key, today.e_key * through);
    assert_eq!((low.to_light, low.t0), (today.to_light, today.t0), "same light, same direction");
}
