//! Bodies that touch, in a headless app on a made-up floor.

use std::time::Duration;

use bevy_time::Time;
use sf_controller::{GroundHit, GroundProbe, LocomotionIntent, ProbeQuery, SurfaceId};
use sf_controller_bevy::{Locomotion, MoveIntent, MoverParams, SfControllerPlugin};
use sf_tunables::{SetBy, Value};

use super::*;
use crate::stumble::LostBalance;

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
struct Seen {
    brushed: Vec<Brushed>,
    lost: Vec<LostBalance>,
}

fn set(app: &mut App, def: &Def<bool>, value: bool) {
    let mut t = app.world_mut().resource_mut::<Tunables>();
    let id = t.id_of(def).expect("registered").untyped();
    t.0.set_by(id, Value::Bool(value), SetBy::Console).expect("a switch");
}

fn app(on: bool) -> App {
    let mut app = App::new();
    app.init_resource::<Tunables>().init_resource::<Time>().init_resource::<Seen>().insert_resource(Floor).add_plugins(SfControllerPlugin::<Floor>::default());
    crate::stumble::add(&mut app);
    add(&mut app);
    let see = |mut b: MessageReader<Brushed>, mut l: MessageReader<LostBalance>, mut seen: ResMut<Seen>| {
        seen.brushed.extend(b.read().copied());
        seen.lost.extend(l.read().copied());
    };
    app.add_systems(FixedUpdate, see.after(meet));
    set(&mut app, &brush::ENABLED, on);
    set(&mut app, &balance::ENABLED, true);
    app
}

fn person(app: &mut App, x: f32, speed: f32) -> Entity {
    let at = WorldPos::ORIGIN.offset(Vec3::X * x);
    let intent = LocomotionIntent { desired_velocity: Vec3::X * speed, ..LocomotionIntent::IDLE };
    app.world_mut().spawn((Mover::new(at, 0.0, MoverParams::default(), WorldPos::ORIGIN), MoveIntent(intent), bevy_transform::components::Transform::default())).id()
}

fn ticks(app: &mut App, n: u32) {
    for _ in 0..n {
        app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs_f64(1.0 / 60.0));
        app.world_mut().run_schedule(FixedUpdate);
    }
}

fn x_of(app: &App, e: Entity) -> f32 {
    WorldPos::ORIGIN.delta_f32(app.world().get::<Mover>(e).expect("a mover").loco.position).x
}

#[test]
fn a_walker_moves_who_stands_in_the_way_a_step_and_is_told_once_each() {
    let mut app = app(true);
    let stands = person(&mut app, 0.0, 0.0);
    let walks = person(&mut app, -2.0, 1.4);
    ticks(&mut app, 110);
    let seen = app.world().resource::<Seen>();
    println!("stands at {:.2}, {:?}", x_of(&app, stands), seen.brushed);
    assert_eq!(seen.brushed.len(), 2);
    let on = |e: Entity| seen.brushed.iter().find(|b| b.entity == e).expect("told");
    assert!(on(stands).push.x > 0.0 && on(stands).by == walks && on(walks).push.x < 0.0);
    assert!(x_of(&app, stands) > 0.05 && seen.lost.is_empty());
}

#[test]
fn a_sprint_into_somebody_costs_them_their_balance() {
    let mut app = app(true);
    let stands = person(&mut app, 0.0, 0.0);
    let runs = person(&mut app, -8.0, 7.0);
    ticks(&mut app, 120);
    let lost = &app.world().resource::<Seen>().lost;
    assert!(lost.iter().any(|l| l.entity == stands) && lost.iter().all(|l| l.entity != runs), "{lost:?}");
}

#[test]
fn off_nothing_is_told_and_nobody_moves() {
    let mut app = app(false);
    let stands = person(&mut app, 0.0, 0.0);
    person(&mut app, -2.0, 1.4);
    ticks(&mut app, 110);
    assert!(app.world().resource::<Seen>().brushed.is_empty() && x_of(&app, stands).abs() < 1e-3);
}

#[test]
fn a_rooted_body_keeps_its_feet_and_a_fighter_pushes() {
    let mut app = app(true);
    let sits = person(&mut app, 0.0, 0.0);
    app.world_mut().entity_mut(sits).insert(Rooted);
    person(&mut app, -2.0, 1.4);
    let stands = person(&mut app, 20.0, 0.0);
    let mut fighter = ActionBody::new(Locomotion::new(WorldPos::ORIGIN.offset(Vec3::X * 19.42), 0.0), MoverParams::default(), WorldPos::ORIGIN);
    fighter.loco.motion.velocity = Vec3::X * 2.0;
    let fighter = app.world_mut().spawn(fighter).id();
    ticks(&mut app, 110);
    let seen = app.world().resource::<Seen>();
    assert!(seen.brushed.iter().any(|b| b.entity == sits) && x_of(&app, sits).abs() < 1e-3);
    assert!(seen.brushed.iter().any(|b| b.entity == fighter) && x_of(&app, stands) > 20.05, "{}", x_of(&app, stands));
}

/// How fast an action body goes after somebody ran into it at 4 m/s, `steered` of the touch taken.
fn run_into(steered: f32, set_up: impl Fn(&mut ActionBody)) -> Vec3 {
    let mut app = app(true);
    let mut t = app.world_mut().resource_mut::<Tunables>();
    let id = t.id_of(&brush::STEERED).expect("registered").untyped();
    t.0.set_by(id, Value::Float(f64::from(steered)), SetBy::Console).expect("a share");
    let mut body = ActionBody::new(Locomotion::new(WorldPos::ORIGIN, 0.0), MoverParams::default(), WorldPos::ORIGIN);
    body.loco.grounded = Some(GroundHit::new(WorldPos::ORIGIN, Vec3::Y, 0.0, SurfaceId::default()));
    set_up(&mut body);
    let body = app.world_mut().spawn(body).id();
    person(&mut app, -3.0, 4.0);
    ticks(&mut app, 60);
    assert!(app.world().resource::<Seen>().brushed.iter().any(|b| b.entity == body), "they met");
    app.world().get::<ActionBody>(body).expect("a body").loco.motion.velocity
}

#[test]
fn who_is_steered_takes_a_share_of_a_touch_as_speed_once() {
    let (half, all) = (run_into(0.5, |_| ()), run_into(1.0, |_| ()));
    println!("half {half}, all {all}");
    // Never faster than who came.
    assert!(half.x > 0.1 && (all.x - 2.0 * half.x).abs() < 1e-3 && all.x < 4.0, "{half} {all}");
    assert!(run_into(0.0, |_| ()).x.abs() < 1e-6, "off: they push and are not pushed");
}

#[test]
fn a_body_off_its_feet_or_in_a_climb_is_not_pushed() {
    assert!(run_into(1.0, |b| b.loco.grounded = None).x.abs() < 1e-6);
    assert!(run_into(1.0, |b| b.loco.traversing = true).x.abs() < 1e-6);
}
