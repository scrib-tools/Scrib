use glam::{Quat, Vec3};
use sf_coords::WorldPos;

use crate::frame::{FrameRect, FrameRig, frame_distance, frame_pose};

fn page(width: f32, height: f32) -> FrameRect {
    let at = WorldPos::ORIGIN.offset(Vec3::new(900.0, 3.0, -1200.0));
    FrameRect { at, rotation: Quat::from_euler(glam::EulerRot::YXZ, 0.7, -0.8, 0.0), width, height }
}

/// The page's corners on the screen, as shares of half its width and height.
fn corners(rect: &FrameRect, fill: f32, fov: f32, aspect: f32) -> Vec<(f32, f32)> {
    let (eye, rotation) = frame_pose(rect, frame_distance(rect, fill, fov, aspect));
    let tan = (0.5 * fov).tan();
    [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)]
        .map(|(x, y)| {
            let corner = rect.at.offset(rect.rotation * Vec3::new(x * rect.width, y * rect.height, 0.0));
            let seen = rotation.inverse() * eye.delta_f32(corner);
            (seen.x / (-seen.z * tan * aspect), seen.y / (-seen.z * tan))
        })
        .to_vec()
}

#[test]
fn every_corner_is_on_the_screen_and_one_side_fills_its_share() {
    for aspect in [4.0 / 3.0, 16.0 / 9.0, 21.0 / 9.0] {
        for (width, height) in [(0.6, 0.42), (0.21, 0.3), (1.5, 0.2)] {
            let seen = corners(&page(width, height), 0.85, 1.1, aspect);
            let widest = seen.iter().fold((0.0_f32, 0.0_f32), |m, c| (m.0.max(c.0.abs()), m.1.max(c.1.abs())));
            assert!(widest.0 < 0.851 && widest.1 < 0.851, "{aspect} {width}x{height}: {widest:?}");
            assert!((widest.0.max(widest.1) - 0.85).abs() < 1e-2, "{aspect} {width}x{height}: {widest:?}");
        }
    }
}

#[test]
fn it_eases_in_and_out_and_ends_exactly_on_the_rig() {
    let rig = (WorldPos::ORIGIN, Quat::from_rotation_y(0.3));
    let (eye, turned) = (WorldPos::ORIGIN.offset(Vec3::X * 2.0), Quat::from_rotation_y(1.3));
    let mut frame = FrameRig::default();
    assert_eq!(frame.update(rig, None, 0.1), rig, "unused: the rig's own");
    let mut last = 0.0;
    for _ in 0..4 {
        let x = rig.0.delta_f32(frame.update(rig, Some((eye, turned, [0.4, 0.2])), 0.1).0).x;
        assert!(x > last, "{x} after {last}");
        last = x;
    }
    assert_eq!(frame.update(rig, Some((eye, turned, [0.4, 0.2])), 0.1), (eye, turned));
    let back = rig.0.delta_f32(frame.update(rig, None, 0.1).0).x;
    assert!(back > 0.0 && back < 2.0, "{back}");
    frame.update(rig, None, 0.1);
    assert_eq!(frame.update(rig, None, 0.1), rig);
    assert_eq!(frame, FrameRig::default(), "nothing of it is left");
}
