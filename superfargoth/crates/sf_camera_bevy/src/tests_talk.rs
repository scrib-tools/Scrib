//! Someone talked to ([`CameraTalk`]): in the middle of either view, the player's body never in between, and back again.

use bevy_math::{EulerRot, Vec3};
use sf_camera::ViewChoice;

use crate::tests::{app, camera_mut, pose, root, run, spawn_at};
use crate::*;

const EYES: Vec3 = Vec3::new(0.0, 1.6, 0.0);

/// The talk of a player whose feet are at `me` with someone `apart` metres before them, `turn` radians off the look.
fn talk(me: Vec3, look: Look, apart: f32, turn: f32) -> CameraTalk {
    let to = Look::new(look.yaw + turn, 0.0).forward() * apart;
    CameraTalk { mine: WorldPos::ORIGIN.offset(me + EYES), theirs: WorldPos::ORIGIN.offset(me + to + EYES), facing: None, at: 0.0 }
}

/// How far off the picture's middle they are, radians.
fn off(pose: &CameraPose, t: &CameraTalk) -> f32 {
    let to = pose.eye.delta_f32(look_point(t.theirs, &TalkParams::default())).normalize();
    to.angle_between(pose.rotation * Vec3::NEG_Z)
}

#[test]
fn third_person_shows_them_and_comes_back() {
    let mut app = app(60);
    let (player, camera) = spawn_at(&mut app, "open");
    run(&mut app, 120);
    let (before, look) = (pose(&app, camera), camera_mut(&mut app, camera).look());
    let t = talk(root(&app, player), look, 1.5, 0.5);
    app.world_mut().entity_mut(camera).insert(t);
    run(&mut app, 1);
    assert!(before.eye.delta_f32(pose(&app, camera).eye).length() < 0.2, "eased, no jump");
    run(&mut app, 90);
    let talking = pose(&app, camera);
    assert!(off(&talking, &t) < 1e-3);
    assert_eq!((talking.view, talking.framed.to_bits(), talking.fade.to_bits()), (ViewChoice::ThirdPerson, 0, 0), "the body is drawn whole, and no page is held");
    app.world_mut().entity_mut(camera).remove::<CameraTalk>();
    run(&mut app, 60);
    let after = pose(&app, camera);
    assert!(before.eye.delta_f32(after.eye).length() < 1e-3 && before.rotation.angle_between(after.rotation) < 1e-3, "not back");
    assert_eq!(camera_mut(&mut app, camera).look(), look, "the look is where it was");
}

#[test]
fn first_person_stays_in_the_eyes_and_turns_the_look() {
    let mut app = app(60);
    let (player, camera) = spawn_at(&mut app, "open");
    camera_mut(&mut app, camera).set_view(ViewChoice::FirstPerson);
    run(&mut app, 120);
    let look = camera_mut(&mut app, camera).look();
    let t = talk(root(&app, player), look, 1.5, 0.5);
    app.world_mut().entity_mut(camera).insert(t);
    run(&mut app, 120);
    let talking = pose(&app, camera);
    let own = root(&app, player) + Vec3::Y * FirstPersonParams::default().eye_height;
    assert!(WorldPos::ORIGIN.offset(own).delta_f32(talking.eye).length() < 0.2, "left the eyes");
    assert!(off(&talking, &t) < 0.02 && talking.view == ViewChoice::FirstPerson, "{}", off(&talking, &t));
    let turned = camera_mut(&mut app, camera).look();
    assert!((sf_camera::wrap_angle(turned.yaw - look.yaw) - 0.5).abs() < 0.05, "the player's own look turned");
    app.world_mut().entity_mut(camera).remove::<CameraTalk>();
    run(&mut app, 30);
    assert_eq!(camera_mut(&mut app, camera).look(), turned, "and is theirs again from there");
}

#[test]
fn switched_off_or_too_far_away_nothing_moves() {
    for (on, apart) in [(false, 1.5), (true, 9.0)] {
        let mut app = app(60);
        let (player, camera) = spawn_at(&mut app, "open");
        camera_mut(&mut app, camera).params.talk.on = on;
        run(&mut app, 120);
        let before = pose(&app, camera);
        let t = talk(root(&app, player), camera_mut(&mut app, camera).look(), apart, 0.5);
        app.world_mut().entity_mut(camera).insert(t);
        run(&mut app, 60);
        assert_eq!((before.eye, before.rotation.to_euler(EulerRot::YXZ)), (pose(&app, camera).eye, pose(&app, camera).rotation.to_euler(EulerRot::YXZ)), "on {on}, {apart} m");
    }
}

/// `at` of the picture's width, in either view: left of the middle is left on the screen.
#[test]
fn they_stand_where_the_talk_wants_them() {
    for view in [ViewChoice::ThirdPerson, ViewChoice::FirstPerson] {
        for at in [-0.4_f32, 0.0, 0.4] {
            let mut app = app(60);
            let (player, camera) = spawn_at(&mut app, "open");
            camera_mut(&mut app, camera).set_view(view);
            run(&mut app, 120);
            let look = camera_mut(&mut app, camera).look();
            let t = CameraTalk { at, ..talk(root(&app, player), look, 1.5, 0.5) };
            app.world_mut().entity_mut(camera).insert(t);
            run(&mut app, 120);
            let (seen, cam) = (pose(&app, camera), camera_mut(&mut app, camera));
            let half = (0.5 * cam.settings.fov_world.to_radians()).tan() * cam.aspect;
            let to = seen.rotation.inverse() * seen.eye.delta_f32(look_point(t.theirs, &TalkParams::default()));
            assert!((to.x / -to.z / half - at).abs() < 0.03, "{view:?} {at}: {}", to.x / -to.z / half);
        }
    }
}
