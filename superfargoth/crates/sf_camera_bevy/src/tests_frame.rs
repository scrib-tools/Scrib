//! A page before the camera ([`CameraFrame`]): from both views onto it and back.

use bevy_math::{Quat, Vec3};
use sf_camera::ViewChoice;

use crate::tests::{app, camera_mut, pose, root, run, spawn_at};
use crate::*;

const FPS: u32 = 60;

fn page(at: Vec3) -> CameraFrame {
    let rect = FrameRect { at: WorldPos::ORIGIN.offset(at), rotation: Quat::from_rotation_y(0.4), width: 0.6, height: 0.42 };
    CameraFrame { rect, fill: 0.85, ease_s: [0.4, 0.3], near: 0.5, aspect: 16.0 / 9.0 }
}

#[test]
fn a_page_is_looked_at_from_either_view_and_let_go_again() {
    for view in [ViewChoice::ThirdPerson, ViewChoice::FirstPerson] {
        let mut app = app(FPS);
        let (player, camera) = spawn_at(&mut app, "open");
        camera_mut(&mut app, camera).set_view(view);
        run(&mut app, 120);
        let (before, look) = (pose(&app, camera), camera_mut(&mut app, camera).look());
        assert_eq!(before.framed.to_bits(), 0.0_f32.to_bits());

        let held = root(&app, player) + Vec3::new(0.0, 1.3, 0.4);
        app.world_mut().entity_mut(camera).insert(page(held));
        run(&mut app, 60);
        let reading = pose(&app, camera);
        assert_eq!((reading.framed.to_bits(), reading.view), (1.0_f32.to_bits(), ViewChoice::FirstPerson), "{view:?}: at the page the eyes are the character's");
        let to = reading.eye.delta_f32(WorldPos::ORIGIN.offset(held)).normalize();
        assert!(to.dot(reading.rotation * Vec3::NEG_Z) > 0.9999, "{view:?}: not at the middle");

        // The page moves with the hands, the camera with it.
        let moved = held + Vec3::X * 0.2;
        app.world_mut().get_mut::<CameraFrame>(camera).unwrap().rect.at = WorldPos::ORIGIN.offset(moved);
        run(&mut app, 1);
        assert!((reading.eye.delta_f32(pose(&app, camera).eye) - Vec3::X * 0.2).length() < 1e-3);

        app.world_mut().entity_mut(camera).remove::<CameraFrame>();
        run(&mut app, 60);
        let after = pose(&app, camera);
        assert_eq!((after.view, after.framed.to_bits()), (view, 0.0_f32.to_bits()));
        assert!(before.eye.delta_f32(after.eye).length() < 1e-3 && before.rotation.angle_between(after.rotation) < 1e-3, "{view:?}: not back");
        assert_eq!(camera_mut(&mut app, camera).look(), look, "{view:?}: the look is where it was");
    }
}
