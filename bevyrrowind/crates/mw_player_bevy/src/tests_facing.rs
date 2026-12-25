//! BG-38 ("the run goes sideways", owner 2026-11-15): does the player's own controller draw the body off its travel?
//! The game's player (bindings, rules, [`feel::mover_params`], third-person camera, avatar feed) on flat ground, at
//! every gait and after a 90 degree change of direction, from a camera looking at an odd angle: the drawn facing, what
//! the graph is fed and the camera against the capsule's drawn travel. The clips and the graph are `mw_bake`'s
//! `gait_heading`.

use bevy_time::TimeUpdateStrategy;
use sf_anim_bevy::Animator;
use sf_camera_bevy::SfCameraPlugin;
use sf_controller::{Gait, wrap_angle};
use std::time::Duration;

use super::*;
use crate::avatar::PlayerFeed;
use crate::tests::{Statics, action, app_setup, mock};
use crate::tests_avatar::asset;

/// Frames per second of the drawn frames (the tick is 60 Hz: the drawn pose is interpolated).
const FPS: f32 = 144.0;
/// The camera's yaw, degrees: no axis of the world or of the level.
const LOOK_DEG: f32 = 37.0;

fn frames(secs: f32) -> usize {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a few hundred frames")]
    let n = (secs * FPS).round() as usize;
    n
}

/// Degrees over one settled second, each the largest of any frame.
#[derive(Debug, Default)]
struct Offsets {
    /// The gait and the drawn speed, m/s.
    gait: Option<Gait>,
    speed: f32,
    /// The drawn body's facing against its drawn travel.
    facing: f32,
    /// The mover's facing against its velocity.
    capsule: f32,
    /// The velocity the graph is fed against straight ahead.
    fed: f32,
    /// The travel against where the stick points through the camera (W: where the camera looks).
    camera: f32,
}

/// Runs `app` for a second and measures it; `stick_deg`: the stick's direction from forward, + to the right.
fn settled(app: &mut App, player: Entity, cam: Entity, animator: Entity, stick_deg: f32) -> Offsets {
    let mut o = Offsets::default();
    let root = |app: &App| {
        let t = app.world().get::<Transform>(player).unwrap();
        (app.world().get::<ActionBody>(player).unwrap().frame_origin.offset(t.translation), Mover::yaw_of(t.rotation))
    };
    let mut last = root(app).0;
    let yaw = |v: Vec3| v.x.atan2(v.z);
    let off = |a: f32, b: f32| wrap_angle(a - b).abs().to_degrees();
    for _ in 0..frames(1.0) {
        app.update();
        let (pos, facing) = root(app);
        let travel = last.delta_f32(pos).with_y(0.0);
        last = pos;
        let motion = app.world().get::<ActionBody>(player).unwrap().loco.motion;
        let fed = app.world().get::<Animator>(animator).unwrap().drive.velocity;
        let look = app.world().get::<PlayerCamera>(cam).unwrap().look().yaw;
        o.speed = o.speed.max(travel.length() * FPS);
        o.facing = o.facing.max(off(facing, yaw(travel)));
        o.capsule = o.capsule.max(off(motion.yaw, yaw(motion.velocity)));
        o.fed = o.fed.max(off(yaw(fed), 0.0));
        // Yaw turns toward the left (+X from +Z), the stick's x points right.
        o.camera = o.camera.max(off(yaw(travel), look - stick_deg.to_radians()));
    }
    let intent = &app.world().get::<ActionCharacter>(player).unwrap().output.intent;
    assert!(intent.desired_facing.is_none(), "not locked on: no held facing, no strafe loops");
    o.gait = Some(intent.gait);
    o
}

/// Straight ahead, then settled after a 90 degree change of direction, at walk, run and sprint: the body faces where
/// the capsule goes and the graph is fed straight ahead.
#[test]
fn the_drawn_body_faces_its_travel_at_every_gait() {
    for (gait, stick, sprint) in [(Gait::Walk, 0.59, false), (Gait::Run, 1.0, false), (Gait::Sprint, 1.0, true)] {
        let (mut app, player) = app_setup(60, &mw_controls_bevy::keymap(), |app| {
            app.add_plugins(SfCameraPlugin::<Statics>::default()).add_systems(PostUpdate, avatar::feed::<Statics>);
        });
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(1.0 / FPS)));
        let animator = app.world_mut().spawn((Animator::new(asset()), Transform::default())).id();
        let mut feed = PlayerFeed::default();
        feed.animator = Some(animator);
        // As `spawn_body`: the game's mover; on the clear south-west of the floor, facing the camera's way.
        let look = Look::new(LOOK_DEG.to_radians(), 0.0);
        let start = WorldPos::from_f64(Vec3::new(-25.0, 0.0, 12.0).as_dvec3());
        let body = ActionBody::new(Locomotion::new(start, look.yaw), feel::mover_params(), WorldPos::ORIGIN);
        app.world_mut().entity_mut(player).insert((PlayerBody, feed, body));
        let mut camera = PlayerCamera::new(player);
        camera.set_look(look);
        let cam = app.world_mut().spawn((camera, Transform::default())).id();
        let stick_action = action(&mut app, PlayerAction::Stick);
        if sprint {
            let shared = action(&mut app, PlayerAction::DodgeSprint);
            mock(&mut app, shared, true);
        }
        for (what, dir, deg) in [("ahead", Vec2::Y, 0.0), ("after 90 deg right", Vec2::X, 90.0)] {
            mock(&mut app, stick_action, dir * stick);
            for _ in 0..frames(1.0) {
                app.update();
            }
            let o = settled(&mut app, player, cam, animator, deg);
            println!("{gait:?} {what}: {o:.3?}");
            assert_eq!(o.gait, Some(gait), "{what}");
            for (name, off) in [("drawn facing", o.facing), ("capsule facing", o.capsule), ("fed velocity", o.fed), ("camera", o.camera)] {
                assert!(off < 0.5, "{gait:?} {what}: {name} is {off:.2} deg off the travel");
            }
        }
    }
}
