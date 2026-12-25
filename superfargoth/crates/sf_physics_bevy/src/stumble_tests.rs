//! Shoved movers in a headless app on a made-up floor.

use std::time::Duration;

use bevy_app::{App, FixedUpdate};
use bevy_math::Vec3;
use bevy_time::Time;
use sf_controller::{GroundHit, GroundProbe, LocomotionIntent, ProbeQuery, SurfaceId};
use sf_controller_bevy::{MoveIntent, Mover, MoverParams, SfControllerPlugin};
use sf_coords::WorldPos;
use sf_tunables::{SetBy, Value};
use sf_tunables_bevy::Tunables;

use super::*;

/// A floor at height 0 without walls.
#[derive(Resource)]
struct Floor;

impl GroundProbe for Floor {
    #[allow(clippy::cast_possible_truncation)]
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        for (q, o) in queries.iter().zip(out) {
            let y = q.origin.to_f64().y as f32 - q.radius;
            *o = (q.is_down() && (0.0..=q.max).contains(&y)).then(|| GroundHit::new(q.origin.offset(Vec3::Y * -(y + q.radius)), Vec3::Y, y, SurfaceId::default()));
        }
    }
}

#[derive(Resource, Default)]
struct Lost(Vec<LostBalance>);

fn app(on: bool) -> (App, Entity) {
    let mut app = App::new();
    app.init_resource::<Tunables>().init_resource::<Time>().init_resource::<Lost>().insert_resource(Floor).add_plugins(SfControllerPlugin::<Floor>::default());
    add(&mut app);
    app.add_systems(FixedUpdate, (|mut r: MessageReader<LostBalance>, mut l: ResMut<Lost>| l.0.extend(r.read().copied())).after(ControllerSystems::Step));
    let mut t = app.world_mut().resource_mut::<Tunables>();
    let id = t.id_of(&balance::ENABLED).expect("registered").untyped();
    t.0.set_by(id, Value::Bool(on), SetBy::Console).expect("a switch");
    let body = app.world_mut().spawn((Mover::new(WorldPos::ORIGIN, 0.0, MoverParams::default(), WorldPos::ORIGIN), MoveIntent::default(), bevy_transform::components::Transform::default())).id();
    ticks(&mut app, 5);
    (app, body)
}

fn ticks(app: &mut App, n: u32) {
    for _ in 0..n {
        app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs_f64(1.0 / 60.0));
        app.world_mut().run_schedule(FixedUpdate);
    }
}

fn shoved(on: bool, ns: f32) -> (App, Entity) {
    let (mut app, body) = app(on);
    app.world_mut().write_message(Shove { entity: body, push: Vec3::X * ns, at: None });
    ticks(&mut app, 180);
    (app, body)
}

fn at(app: &App, body: Entity) -> Vec3 {
    WorldPos::ORIGIN.delta_f32(app.world().get::<Mover>(body).expect("a mover").loco.position)
}

#[test]
fn a_shoved_body_steps_aside_and_stands_again_facing_as_before() {
    let (app, body) = shoved(true, 80.0);
    let p = at(&app, body);
    println!("80 N·s: {:.2} m", p.x);
    assert!(p.x > 0.1 && p.z.abs() < 0.01, "{p}");
    assert!(app.world().get::<Stumbling>(body).is_none() && app.world().resource::<Lost>().0.is_empty());
    let m = app.world().get::<Mover>(body).expect("a mover");
    assert!(m.loco.motion.yaw.abs() < 0.05 && m.loco.motion.velocity.length() < 0.1);
}

#[test]
fn off_nothing_moves() {
    let (app, body) = shoved(false, 80.0);
    assert!(at(&app, body).length() < 1e-3 && app.world().get::<Stumbling>(body).is_none());
}

#[test]
fn a_push_too_strong_is_a_lost_balance_once() {
    let (app, body) = shoved(true, 400.0);
    let lost = &app.world().resource::<Lost>().0;
    assert!(lost.len() == 1 && lost[0].entity == body && lost[0].push.x > 0.0, "{lost:?}");
}

#[test]
fn the_driver_goes_on_with_its_own_intent_afterwards() {
    let (mut app, body) = app(true);
    let own = LocomotionIntent { desired_velocity: Vec3::Z, ..LocomotionIntent::IDLE };
    app.world_mut().get_mut::<MoveIntent>(body).expect("an intent").0 = own;
    app.world_mut().write_message(Shove { entity: body, push: Vec3::X * 80.0, at: None });
    ticks(&mut app, 2);
    assert!(app.world().get::<Stumbling>(body).is_some());
    assert_eq!(app.world().get::<MoveIntent>(body).expect("an intent").0, own);
    ticks(&mut app, 180);
    assert!(at(&app, body).z > 1.0, "{}", at(&app, body));
}

/// Who the game's physics layer took doesn't step here; the next push without it does.
#[test]
fn a_body_the_games_layer_caught_takes_no_computed_step() {
    let (mut app, body) = app(true);
    app.world_mut().resource_mut::<Caught>().0.insert(body);
    app.world_mut().write_message(Shove { entity: body, push: Vec3::X * 80.0, at: None });
    ticks(&mut app, 30);
    assert!(at(&app, body).x.abs() < 1e-3);
    assert!(app.world().resource::<Caught>().0.is_empty(), "for this tick's pushes only");
    app.world_mut().write_message(Shove { entity: body, push: Vec3::X * 80.0, at: None });
    ticks(&mut app, 30);
    assert!(at(&app, body).x > 0.1);
}
