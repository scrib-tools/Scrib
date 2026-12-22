//! The aiming camera ([`PlayerCamera::aim`]) on the level of `tests`: over the shoulder and closer, out of every wall, over a
//! lock, and back to exactly the camera it was.

use std::f32::consts::FRAC_PI_2;

use bevy_math::Vec3;

use super::tests::{at, app, camera, camera_mut, eye_radius, pose, root, run, spawn_at, spawn_target};
use crate::*;

/// Eye in the look's own frame: right of the pivot's axis, and behind it.
fn beside_and_behind(app: &App, player: Entity, cam: Entity) -> (f32, f32) {
    let (p, root) = (pose(app, cam), root(app, player));
    let from = at(p.eye) - root;
    (from.dot(p.look.right()), -from.dot(p.look.forward() * Vec3::new(1.0, 0.0, 1.0)))
}

#[test]
fn drawing_goes_over_the_shoulder_aiming_closer_and_back_is_the_same_camera() {
    let mut app = app(60);
    let (player, cam) = spawn_at(&mut app, "open");
    run(&mut app, 60);
    let (before, normal) = (pose(&app, cam), OrbitParams::default().distance.normal);
    let p = AimParams::default();
    for (stage, arm) in [(AimStage::Draw, p.draw_arm), (AimStage::Aim, p.aim_arm)] {
        camera_mut(&mut app, cam).aim = stage;
        run(&mut app, 120);
        let (side, behind) = beside_and_behind(&app, player, cam);
        assert!((side - p.shoulder).abs() < 1e-3 && (behind - normal * arm).abs() < 1e-3, "{stage:?}: {side} {behind}");
        // The other shoulder: the same on the other side.
        camera_mut(&mut app, cam).swap_shoulder();
        run(&mut app, 120);
        assert!((beside_and_behind(&app, player, cam).0 + p.shoulder).abs() < 1e-3);
        camera_mut(&mut app, cam).swap_shoulder();
    }
    camera_mut(&mut app, cam).aim = AimStage::Off;
    run(&mut app, 1);
    assert!(pose(&app, cam) != before && pose(&app, cam).arm_length < normal, "blended, not cut");
    run(&mut app, 240);
    assert_eq!(pose(&app, cam), before);
}

/// The west wall behind the body, then on the shoulder's side.
#[test]
fn over_the_shoulder_the_eye_stays_out_of_the_walls() {
    let mut app = app(60);
    let (_, cam) = spawn_at(&mut app, "corridor");
    camera_mut(&mut app, cam).params.aim = AimParams { shoulder: 1.2, ..AimParams::default() };
    for yaw in [FRAC_PI_2, 0.0] {
        camera_mut(&mut app, cam).set_look(Look::new(yaw, 0.0));
        for stage in [AimStage::Draw, AimStage::Aim, AimStage::Off, AimStage::Aim] {
            camera_mut(&mut app, cam).aim = stage;
            for frame in 0..40 {
                app.update();
                let eye = at(pose(&app, cam).eye);
                assert!(eye.x - eye_radius() >= -1.0 - 1e-3, "yaw {yaw}, {stage:?}, frame {frame}: eye {eye} in the wall");
            }
        }
        assert!(pose(&app, cam).blocked, "yaw {yaw}: the wall is in the way");
    }
}

/// While the player aims the look is theirs; let go, the lock (which stayed) frames its target again. Drawing alone keeps it.
#[test]
fn aiming_frees_the_look_from_a_lock_and_letting_go_gives_it_back() {
    let mut app = app(60);
    let (player, cam) = spawn_at(&mut app, "open");
    let target = spawn_target(&mut app, Vec3::new(-10.0, 0.0, 0.0));
    app.world_mut().entity_mut(player).insert(LockOn(target));
    run(&mut app, 120);
    let framed = camera(&app, cam).look();
    camera_mut(&mut app, cam).aim = AimStage::Draw;
    run(&mut app, 10);
    assert_eq!(pose(&app, cam).locked, Some(target));
    camera_mut(&mut app, cam).aim = AimStage::Aim;
    run(&mut app, 1);
    let own = Look::new(framed.yaw + 0.6, 0.1);
    camera_mut(&mut app, cam).set_look(own);
    run(&mut app, 60);
    assert_eq!((camera(&app, cam).look(), pose(&app, cam).locked), (own, None));
    camera_mut(&mut app, cam).aim = AimStage::Off;
    run(&mut app, 240);
    assert_eq!(pose(&app, cam).locked, Some(target));
    assert!(sf_camera::wrap_angle(camera(&app, cam).look().yaw - framed.yaw).abs() < 0.01);
}

/// First person: the view narrows for the aim alone, the eye stays; the view's switch starts from the plain camera.
#[test]
fn first_person_aiming_only_narrows_the_view() {
    let mut app = app(60);
    let (_, cam) = spawn_at(&mut app, "open");
    camera_mut(&mut app, cam).set_view(ViewChoice::FirstPerson);
    run(&mut app, 30);
    let before = pose(&app, cam);
    for (stage, want) in [(AimStage::Draw, 0.0), (AimStage::Aim, -AimParams::default().narrow), (AimStage::Off, 0.0)] {
        camera_mut(&mut app, cam).aim = stage;
        run(&mut app, 120);
        assert!((camera(&app, cam).fov_widening() - want).abs() < 1e-6, "{stage:?}");
        assert_eq!(pose(&app, cam), before);
    }
    assert_eq!(camera(&app, cam).fov_widening().to_bits(), 0.0_f32.to_bits());
    camera_mut(&mut app, cam).aim = AimStage::Aim;
    run(&mut app, 60);
    camera_mut(&mut app, cam).set_view(ViewChoice::ThirdPerson);
    assert!(camera(&app, cam).fov_widening().abs() < 1e-6, "cut with the view");
}

/// On the lens: narrower than the player's own field of view while aiming, and exactly that one again after.
#[cfg(feature = "projection")]
#[test]
fn first_person_aiming_narrows_the_players_own_field_of_view_and_gives_it_back() {
    use bevy_camera::{PerspectiveProjection, Projection};
    let mut app = app(60);
    let (_, cam) = spawn_at(&mut app, "open");
    app.world_mut().entity_mut(cam).insert(Projection::Perspective(PerspectiveProjection::default()));
    camera_mut(&mut app, cam).set_view(ViewChoice::FirstPerson);
    camera_mut(&mut app, cam).settings.fov_world = 85.0;
    let own = 85f32.to_radians();
    for (stage, share) in [(AimStage::Off, 0.0), (AimStage::Aim, -AimParams::default().narrow), (AimStage::Off, 0.0)] {
        camera_mut(&mut app, cam).aim = stage;
        run(&mut app, 120);
        let Some(Projection::Perspective(p)) = app.world().get::<Projection>(cam) else { panic!("a perspective") };
        assert!((p.fov - sf_camera::feel::widened(own, share)).abs() < 1e-6, "{stage:?}: {}", p.fov);
        if stage == AimStage::Off {
            assert_eq!(p.fov.to_bits(), own.to_bits());
        }
    }
}
