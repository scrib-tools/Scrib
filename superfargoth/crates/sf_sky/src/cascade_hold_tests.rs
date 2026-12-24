#![allow(clippy::cast_precision_loss, clippy::float_cmp)] // Small test counts, power-of-two map sizes, exact whole-meter values.

use super::*;

const MAP: u32 = 2048;

/// Bevy's perspective `get_frustum_corners` (fov 60 degrees, 16:9) for the
/// slice `near..far` meters in front of the camera.
fn slice(near: f32, far: f32, map_size: u32) -> SliceShape {
    let tan = (60f32.to_radians() / 2.0).tan();
    let aspect = 16.0 / 9.0;
    let plane = |d: f32| {
        let a = d * tan;
        let b = a * aspect;
        [Vec3A::new(b, -a, -d), Vec3A::new(b, a, -d), Vec3A::new(-b, a, -d), Vec3A::new(-b, -a, -d)]
    };
    let (n, f) = (plane(near), plane(far));
    SliceShape { corners: [n[0], n[1], n[2], n[3], f[0], f[1], f[2], f[3]], map_size }
}

fn sun() -> Quat {
    Quat::from_rotation_y(0.7) * Quat::from_rotation_x(-0.9)
}

fn view(position: Vec3, rotation: Quat, light: Quat) -> HoldView {
    HoldView { world_from_view: Mat4::from_rotation_translation(rotation, position), light_rotation: light, movers: false, extra_age: 0 }
}

fn start() -> HoldView {
    view(Vec3::new(1000.0, 30.0, -2000.0), Quat::from_rotation_y(0.3), sun())
}

/// Captures at `start()`, then returns the decision at `next`.
fn after_capture(config: &CascadeHoldConfig, next: &HoldView) -> HoldDecision {
    let s = slice(70.0, 205.0, MAP);
    let mut state = None;
    assert_eq!(step(config, &mut state, &start(), &s).1, HoldDecision::Redraw(Redraw::First));
    step(config, &mut state, next, &s).1
}

#[test]
fn first_capture_redraws_then_a_still_camera_holds() {
    let config = CascadeHoldConfig::default();
    let s = slice(70.0, 205.0, MAP);
    let mut state = None;
    let (drawn, first) = step(&config, &mut state, &start(), &s);
    assert_eq!(first, HoldDecision::Redraw(Redraw::First));
    let (held, second) = step(&config, &mut state, &start(), &s);
    assert_eq!(second, HoldDecision::Hold);
    assert_eq!(held, drawn, "a hold reuses the drawn fit");
    assert_eq!(state.map(|c| c.age), Some(1));
}

#[test]
fn moving_four_meters_releases() {
    let config = CascadeHoldConfig::default();
    let at = |d: f32| {
        let mut v = start();
        v.world_from_view.w_axis += Vec4::new(d, 0.0, 0.0, 0.0);
        v
    };
    assert_eq!(after_capture(&config, &at(3.9)), HoldDecision::Hold);
    assert_eq!(after_capture(&config, &at(4.1)), HoldDecision::Redraw(Redraw::Moved));
}

#[test]
fn turning_three_degrees_releases() {
    let config = CascadeHoldConfig::default();
    let turned = |deg: f32, axis: Vec3| {
        let rotation = Quat::from_axis_angle(axis, deg.to_radians()) * Quat::from_rotation_y(0.3);
        view(start().position(), rotation, sun())
    };
    for axis in [Vec3::Y, Vec3::X, Vec3::Z] {
        assert_eq!(after_capture(&config, &turned(2.9, axis)), HoldDecision::Hold, "{axis}");
        assert_eq!(after_capture(&config, &turned(3.1, axis)), HoldDecision::Redraw(Redraw::Turned), "{axis}");
    }
}

#[test]
fn sun_turning_releases() {
    let config = CascadeHoldConfig::default();
    let sun_by = |deg: f32| {
        let mut v = start();
        v.light_rotation = Quat::from_rotation_x(deg.to_radians()) * sun();
        v
    };
    assert_eq!(after_capture(&config, &sun_by(0.05)), HoldDecision::Hold);
    assert_eq!(after_capture(&config, &sun_by(0.2)), HoldDecision::Redraw(Redraw::SunMoved));
}

#[test]
fn max_age_redraws_every_n_frames() {
    let config = CascadeHoldConfig::default();
    let s = slice(70.0, 205.0, MAP);
    let mut state = None;
    let decisions: Vec<bool> = (0..9).map(|_| step(&config, &mut state, &start(), &s).1 == HoldDecision::Hold).collect();
    assert_eq!(decisions, [false, true, true, true, false, true, true, true, false]);
    let mut state = None;
    let s4 = step(&config, &mut state, &start(), &s);
    assert_eq!(s4.1, HoldDecision::Redraw(Redraw::First));
    for _ in 0..3 {
        step(&config, &mut state, &start(), &s);
    }
    assert_eq!(step(&config, &mut state, &start(), &s).1, HoldDecision::Redraw(Redraw::MaxAge));

    for max_age in [0, 1] {
        let config = CascadeHoldConfig { max_age, ..CascadeHoldConfig::default() };
        let mut state = None;
        assert!((0..4).all(|_| step(&config, &mut state, &start(), &s).1 != HoldDecision::Hold), "{max_age} never holds");
    }
}

#[test]
fn slice_shape_or_map_size_change_redraws() {
    let config = CascadeHoldConfig::default();
    let mut state = None;
    step(&config, &mut state, &start(), &slice(70.0, 205.0, MAP));
    assert_eq!(step(&config, &mut state, &start(), &slice(70.0, 210.0, MAP)).1, HoldDecision::Redraw(Redraw::Changed));
    assert_eq!(step(&config, &mut state, &start(), &slice(70.0, 210.0, 4096)).1, HoldDecision::Redraw(Redraw::Changed));
    assert_eq!(step(&config, &mut state, &start(), &slice(70.0, 210.0, 4096)).1, HoldDecision::Hold);
}

/// The padded fit holds the slice anywhere within the thresholds: every move
/// under 4 m combined with every turn under 3 degrees stays covered.
#[test]
fn padded_fit_covers_the_slice_within_the_thresholds() {
    let config = CascadeHoldConfig { max_age: u32::MAX, ..CascadeHoldConfig::default() };
    for (near, far) in [(0.1, 30.0), (24.0, 80.0), (70.0, 205.0), (180.0, 280.0)] {
        let s = slice(near, far, MAP);
        let mut captured = None;
        step(&config, &mut captured, &start(), &s);
        let fit = captured.expect("captured").fit;
        for i in 0..64 {
            let a = i as f32 * 0.7;
            let dir = Vec3::new(a.cos(), (a * 1.3).sin() * 0.5, a.sin()).normalize();
            let axis = Vec3::new((a * 0.5).sin(), (a * 0.9).cos(), (a * 1.7).sin()).normalize();
            let rotation = Quat::from_axis_angle(axis, 2.95f32.to_radians()) * Quat::from_rotation_y(0.3);
            let v = view(start().position() + dir * 3.95, rotation, sun());
            assert!(fit.covers(&world_corners(v.world_from_view, &s.corners)), "slice {near}..{far}, sample {i}");
            let mut state = captured;
            assert_eq!(step(&config, &mut state, &v, &s).1, HoldDecision::Hold, "slice {near}..{far}, sample {i}");
        }
    }
}

/// The pad comes from the thresholds at the draw: loosened live, the coverage
/// check is the safety net (a 60 m jump leaves a box padded for 1 m).
#[test]
fn leaving_the_held_box_redraws() {
    let tight = CascadeHoldConfig { move_threshold: 1.0, turn_threshold_deg: 0.0, max_age: u32::MAX, ..CascadeHoldConfig::default() };
    let loose = CascadeHoldConfig { move_threshold: 100.0, turn_threshold_deg: 3.0, ..tight };
    let s = slice(70.0, 205.0, MAP);
    let mut state = None;
    step(&tight, &mut state, &start(), &s);
    let mut v = start();
    v.world_from_view.w_axis += Vec4::new(60.0, 0.0, 0.0, 0.0);
    assert_eq!(step(&loose, &mut state, &v, &s).1, HoldDecision::Redraw(Redraw::Uncovered));
}

#[test]
fn pad_grows_the_texel_and_keeps_snapping() {
    let s = slice(70.0, 205.0, MAP);
    let light = Mat4::from_quat(sun());
    let camera = start().world_from_view;
    let bare = fit_cascade(&s.corners, MAP as f32, light, camera, 0.0, Vec2::ZERO);
    let pad = hold_pad(&CascadeHoldConfig::default(), &s.corners);
    let padded = fit_cascade(&s.corners, MAP as f32, light, camera, pad, Vec2::ZERO);
    let diameter = |f: &CascadeFit| f.texel_size * MAP as f32;
    assert_eq!(diameter(&bare), diameter(&bare).round(), "whole-meter diameter");
    assert_eq!(diameter(&padded), diameter(&padded).round(), "whole-meter diameter");
    assert!((diameter(&padded) - diameter(&bare) - 2.0 * pad).abs() <= 1.0);
    assert!(padded.texel_size > bare.texel_size);
    // The box centre sits on whole texels in light space.
    let centre = light.transpose().transform_point3(padded.world_from_cascade.w_axis.truncate());
    for c in [centre.x, centre.y] {
        let texels = c / padded.texel_size;
        assert!((texels - texels.round()).abs() < 1e-2, "{texels}");
    }
}

#[test]
fn rotation_angle_is_precise_for_small_angles() {
    let a = sun();
    let b = Quat::from_rotation_z(0.01f32.to_radians()) * a;
    assert!((rotation_angle(a, b).to_degrees() - 0.01).abs() < 1e-3);
    assert!(rotation_angle(a, a).abs() < 1e-7);
    assert!(rotation_angle(a, -a) < 1e-6, "q and -q are the same rotation");
}

/// F7 (BG-78): a mover that can shadow a held slice redraws it every frame it is there, then
/// the hold resumes; off, or a cascade coarser than the texel limit, keeps holding.
#[test]
fn a_mover_redraws_its_held_cascade_every_frame() {
    let s = slice(10.9, 48.0, MAP);
    let moving = HoldView { movers: true, ..start() };
    let mut state = None;
    // On is the F7 arm (off by default since SH-42).
    let config = CascadeHoldConfig { movers: true, ..CascadeHoldConfig::default() };
    step(&config, &mut state, &start(), &s);
    assert_eq!(step(&config, &mut state, &start(), &s).1, HoldDecision::Hold, "still: held");
    for frame in 0..6 {
        assert_eq!(step(&config, &mut state, &moving, &s).1, HoldDecision::Redraw(Redraw::Mover), "frame {frame}: redrawn");
    }
    assert_eq!(step(&config, &mut state, &start(), &s).1, HoldDecision::Hold, "the mover left: held again");

    for (label, config) in [
        ("movers off", CascadeHoldConfig { movers: false, ..CascadeHoldConfig::default() }),
        ("coarser than the limit", CascadeHoldConfig { mover_max_texel_m: 0.01, ..CascadeHoldConfig::default() }),
    ] {
        let mut state = None;
        step(&config, &mut state, &start(), &s);
        assert_eq!(step(&config, &mut state, &moving, &s).1, HoldDecision::Hold, "{label}");
    }
    let texel = fit_cascade(&s.corners, MAP as f32, Mat4::from_quat(sun()), start().world_from_view, hold_pad(&config, &s.corners), Vec2::ZERO).texel_size;
    assert!(texel <= config.mover_max_texel_m, "High's cascade 1 is under the default limit: {texel}");
}

/// F7: the footprint test, overhead sun, camera level at the origin looking down -Z, slice
/// 10.9..48 m: a mover 20 m ahead shadows it, the player 3 m ahead does not, nor does a mover
/// far below the slice; a mover high above the slice does (its shadow falls into it).
#[test]
fn movers_shadow_the_slice_only_from_its_light_footprint() {
    let s = slice(10.9, 48.0, MAP);
    let overhead = Quat::from_rotation_x(-core::f32::consts::FRAC_PI_2);
    let at = |center: Vec3| movers_shadow_slice(Mat4::IDENTITY, overhead, &s.corners, &[MoverSphere { center, radius: 1.0 }]);
    assert!(at(Vec3::new(2.0, 1.0, -20.0)), "an NPC 20 m ahead");
    assert!(!at(Vec3::new(0.0, 0.9, -3.0)), "the player 3 m ahead");
    assert!(!at(Vec3::new(0.0, -100.0, -20.0)), "below the whole slice");
    assert!(at(Vec3::new(0.0, 60.0, -30.0)), "a bird above the slice");
    assert!(!movers_shadow_slice(Mat4::IDENTITY, overhead, &s.corners, &[]), "no movers");
}

/// Two cascades first drawn together: with `spread` they never redraw in one frame again and each still redraws every
/// `max_age` frames; without it they stay in step.
#[test]
fn held_cascades_take_turns_at_the_age_limit() {
    let s = [slice(20.0, 70.0, MAP), slice(70.0, 205.0, MAP)];
    for spread in [true, false] {
        let config = CascadeHoldConfig { spread, ..CascadeHoldConfig::default() };
        let mut states = [None, None];
        let mut drawn = [Vec::new(), Vec::new()];
        for frame in 0..24 {
            let mut redrawn = false;
            for i in 0..2 {
                let v = HoldView { extra_age: postponed(&config, i + config.hold_from, redrawn), ..start() };
                if step(&config, &mut states[i], &v, &s[i]).1 != HoldDecision::Hold {
                    redrawn = true;
                    drawn[i].push(frame);
                }
            }
        }
        assert_eq!(drawn[0], [0, 4, 8, 12, 16, 20]);
        assert_eq!(drawn[1], if spread { vec![0, 5, 9, 13, 17, 21] } else { drawn[0].clone() });
    }
}

/// A postponed cascade whose slice left its box is redrawn all the same.
#[test]
fn a_postponed_cascade_still_follows_the_view() {
    let config = CascadeHoldConfig { max_age: 1, ..CascadeHoldConfig::default() };
    let mut next = HoldView { extra_age: 1, ..start() };
    assert_eq!(after_capture(&config, &next), HoldDecision::Hold);
    next.world_from_view.w_axis += Vec4::new(5.0, 0.0, 0.0, 0.0);
    assert_eq!(after_capture(&config, &next), HoldDecision::Redraw(Redraw::Moved));
}

/// BG-522: 200 m from the origin the sun turns for a second (0.125 degrees). How far a point beside the camera slides through the
/// texels of the nearest cascade, in all, over 60 turns of the light.
#[test]
fn a_turning_light_leaves_the_texels_beside_the_camera_where_they_are() {
    let s = slice(0.1, 10.0, MAP);
    let camera = Vec3::new(120.0, 4.0, -160.0);
    let slid = |anchor: bool| {
        let config = CascadeHoldConfig { anchor, ..CascadeHoldConfig::default() };
        let (mut state, mut last, mut sum) = (None, None::<Vec2>, 0.0);
        for i in 0..=60u8 {
            let light = Quat::from_rotation_y(0.7) * Quat::from_rotation_x(-0.9 - 0.125f32.to_radians() * f32::from(i) / 60.0);
            let fit = refit(&config, &mut state, &view(camera, Quat::from_rotation_y(0.3), light), &s, 0.0);
            let at = (fit.clip_from_world.project_point3(camera + Vec3::new(1.0, -2.0, 1.0)).xy() * 0.5 + 0.5) * MAP as f32;
            let within = at - at.floor();
            if let Some(last) = last.replace(within) {
                let d = within - last;
                sum += (d - d.round()).length();
            }
        }
        sum
    };
    let (free, held) = (slid(false), slid(true));
    println!("texels in a second: {free:.2} about the origin, {held:.2} about the camera");
    assert!(held < 1.0 && free > 5.0 * held, "{free} {held}");
}

/// A light that stands: the anchored grid snaps as Bevy's does, by whole texels as the camera walks, and stays the same grid.
#[test]
fn a_walk_under_a_still_light_moves_the_anchored_maps_by_whole_texels() {
    let config = CascadeHoldConfig { anchor: true, ..CascadeHoldConfig::default() };
    let s = slice(0.1, 10.0, MAP);
    let mut state = None;
    let turned = sun() * Quat::from_rotation_x(0.01);
    refit(&config, &mut state, &start(), &s, 0.0);
    refit(&config, &mut state, &HoldView { light_rotation: turned, ..start() }, &s, 0.0);
    let grid = state.as_ref().unwrap().grid;
    assert_ne!(grid, Vec2::ZERO, "the turn moved it");
    let point = start().position() + Vec3::NEG_Y;
    let mut first = None;
    for i in 0..50u8 {
        let walked = view(start().position() + Vec3::new(0.013, 0.0, 0.021) * f32::from(i), Quat::from_rotation_y(0.3), turned);
        let fit = refit(&config, &mut state, &walked, &s, 0.0);
        let at = fit.clip_from_world.project_point3(point).xy() * 0.5 * MAP as f32;
        let moved = at - *first.get_or_insert(at);
        assert!((moved - moved.round()).abs().max_element() < 0.05, "{moved}");
        assert_eq!(state.as_ref().unwrap().grid, grid);
    }
}
