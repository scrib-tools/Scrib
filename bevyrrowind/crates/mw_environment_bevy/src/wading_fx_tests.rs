//! Made-up people of the fixture's walk go through a made-up pool: when their feet ask for effects, headless. Nothing is drawn.

use std::time::Duration;

use bevy_app::Last;
use bevy_time::{Fixed, TimePlugin, TimeUpdateStrategy};
use glam::DVec3;
use sf_anim_bevy::{AnimLod, AnimTier, SfAnimPlugin};
use sf_controller_bevy::{ControllerSystems, LocomotionIntent, MoveIntent, SfControllerPlugin};
use sf_coords::{WorldPos, WorldTransform};
use sf_fx::{FX_ENABLED, FxPlace, FxRequest, PlayFx};
use sf_physics_bevy::Physics;
use sf_physics_bevy::sf_physics::{BodyDesc, Layer, ShapeRef};
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_tunables_bevy::{SetBy, TunablesPlugin};
use sf_water_fx_bevy::Wading;

use super::*;
use crate::shadow_tunables::set_layer;
use crate::water_fx::WaterFxPlugin;

pub(crate) const HZ: f64 = 60.0;
pub(crate) const LEVEL: f64 = 2.0;
const WADE: &str = r#", wade: Some((reach_m: 30.0, goes_in: [(from_mps: 0.2, effect: "in")],
    pushes: (every_m: 0.2, to_depth_m: 1.0, up: 1.0, steps: [(from_mps: 0.5, effect: "push")]),
    comes_out: [(from_mps: 0.2, effect: "out")], drips: Some((effect: "drip", every_s: 0.05, for_s: 0.5)), max_size: 9.0))"#;

#[derive(Resource, Default)]
pub(crate) struct Seen(pub(crate) Vec<PlayFx>);

fn records(wade: &str) -> Arc<RecordDb> {
    let mut db = RecordDb::new();
    sf_fx::register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    let text = format!(r#"[define(kind: "sf.fx.water", id: "default", value: (splash: [], max_size: 1.0{wade}))]"#);
    assert_eq!(apply_record_file(&mut db, source, &text, RecordFormat::Ron).unwrap().errors, []);
    Arc::new(db)
}

/// A pool at [`LEVEL`] whose floor lies `depth` under it, both switches on, an eye 5 m off.
pub(crate) fn pool(depth: f64, wade: &str) -> App {
    #[allow(clippy::cast_possible_truncation)]
    let (room, world) = crate::water::flooded_interior("a pool", LEVEL as f32);
    let frame = Duration::from_secs_f64(1.0 / HZ);
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin, SfAnimPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(frame))
        .insert_resource(bevy_time::Time::<Fixed>::from_duration(frame))
        .add_plugins(SfControllerPlugin::<Physics>::default())
        .init_resource::<Physics>()
        .insert_resource(ActiveWorldspace(Some(room.clone())))
        .insert_resource(Water { world, time: 0.0 })
        .add_plugins(WaterFxPlugin(Some(records(wade))))
        .init_resource::<Seen>()
        .add_systems(Last, |mut asked: MessageReader<FxRequest>, mut seen: ResMut<Seen>| {
            seen.0.extend(asked.read().map(|r| if let FxRequest::Play(p) = r { p.clone() } else { panic!("what a leg does ends by itself") }));
        });
    let _on = app.add_tunable(&FX_ENABLED);
    switch(&mut app, true);
    set_layer(&mut app.world_mut().resource_mut::<Tunables>(), &FX_ENABLED, true, SetBy::User, "test");
    let mut physics = app.world_mut().resource_mut::<Physics>();
    let at = WorldTransform::from_pos(WorldPos::from_f64(DVec3::new(0.0, LEVEL - depth - 0.5, 0.0)));
    physics.insert(&room, &BodyDesc::fixed(at, ShapeRef::Box(Vec3::new(50.0, 0.5, 50.0)), Layer::STATIC));
    physics.worlds.set_active(Some(room.clone()));
    physics.world_mut(&room).unwrap().refresh_queries();
    let (cell, transform) = sf_world_bevy::to_grid(WorldPos::from_f64(DVec3::new(5.0, LEVEL + 2.0, 0.0)));
    app.world_mut().spawn((cell, transform, FloatingOrigin));
    app
}

fn switch(app: &mut App, on: bool) {
    set_layer(&mut app.world_mut().resource_mut::<Tunables>(), &FX_WADING, on, SetBy::User, "test");
}

/// Somebody `x` m east whose feet stand on a floor `depth` m under the water and who walks along +Z.
pub(crate) fn walker(app: &mut App, x: f64, depth: f64) -> Entity {
    let body = app.world_mut().spawn((Transform::IDENTITY, Animator::new(crate::float::tests::walk_asset()), AnimLod::forced(AnimTier::A0))).id();
    let mut mover = Mover::new(WorldPos::from_f64(DVec3::new(x, LEVEL - depth, 0.0)), 0.0, MoverParams::default(), WorldPos::ORIGIN);
    mover.animator = Some(body);
    let intent = MoveIntent(LocomotionIntent { desired_velocity: Vec3::Z * 1.4, ..LocomotionIntent::IDLE });
    app.world_mut().spawn((mover, intent)).add_child(body).id()
}

pub(crate) fn run(app: &mut App, seconds: f64) -> Vec<PlayFx> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    for _ in 0..(seconds * HZ) as u32 {
        app.update();
    }
    std::mem::take(&mut app.world_mut().resource_mut::<Seen>().0)
}

pub(crate) fn of(seen: &[PlayFx], effect: &str) -> usize {
    seen.iter().filter(|p| p.effect.as_str() == effect).count()
}

/// Through water to the ankle both feet come out: in, out, dripping, and all of it at the surface. The fixture's legs are stiff pendulums, so in
/// its cycle of 1 s each foot is lowest twice, as it stands and as it swings through.
#[test]
fn a_walk_through_the_shallows_splashes_at_every_step() {
    let mut app = pool(0.05, WADE);
    let _somebody = walker(&mut app, 0.0, 0.05);
    let seen = run(&mut app, 5.0);
    println!("in {}, push {}, out {}, drip {}", of(&seen, "in"), of(&seen, "push"), of(&seen, "out"), of(&seen, "drip"));
    // Two feet, twice a second, 5 s.
    assert!((18..=22).contains(&of(&seen, "in")) && (18..=22).contains(&of(&seen, "out")), "{seen:?}");
    assert!(of(&seen, "drip") > 5);
    for p in seen.iter().filter(|p| p.effect.as_str() != "drip") {
        let FxPlace::World(at) = p.at else { panic!("a splash is at a place") };
        assert!((at.to_f64().y - LEVEL).abs() < 1e-3, "{p:?}");
    }
}

/// To the knee no foot comes out: each is pushed through, and throws water the way it goes. The hard pushes are the swings, ahead; a stiff leg
/// that stands also slides back a little, slowly.
#[test]
fn deeper_the_legs_push() {
    let mut app = pool(0.5, WADE);
    let _somebody = walker(&mut app, 0.0, 0.5);
    let seen = run(&mut app, 5.0);
    assert!(of(&seen, "push") > 8 && of(&seen, "in") == 0 && of(&seen, "out") == 0, "{seen:?}");
    assert!(seen.iter().all(|p| p.dir.y > 0.5), "up: {seen:?}");
    // From 2.5 m/s on (`from_mps` 0.5), after the first second, in which the body sets off.
    let hard: Vec<_> = seen.iter().filter(|p| p.size > 5.0).skip(2).collect();
    assert!(hard.len() > 8 && hard.iter().all(|p| p.dir.z > 0.5), "ahead: {hard:?}");
}

/// Dry ground, a floor of water under the feet, too far away, no rules, switched off: nothing, and nobody is followed.
#[test]
fn who_does_not_wade_asks_for_nothing() {
    let quiet = |app: &mut App| {
        let seen = run(app, 2.0);
        assert!(seen.is_empty(), "{seen:?}");
    };
    let mut app = pool(-0.5, WADE);
    let _dry = walker(&mut app, 0.0, -0.5);
    quiet(&mut app);

    let mut app = pool(0.05, WADE);
    let _far = walker(&mut app, 45.0, 0.05);
    quiet(&mut app);
    assert!(app.world().resource::<Wading>().is_empty());
    let on_top = walker(&mut app, 0.0, 0.05);
    let floor = |mut m: Query<&mut Mover>| m.iter_mut().for_each(|mut m| m.loco.water_floor = Some(sf_controller_bevy::WaterFloor { height: LEVEL, normal: Vec3::Y, surface: sf_controller_bevy::SurfaceId::default() }));
    app.add_systems(bevy_app::FixedUpdate, floor.after(ControllerSystems::Step));
    quiet(&mut app);
    app.world_mut().despawn(on_top);

    let mut app = pool(0.05, "");
    let _no_rules = walker(&mut app, 0.0, 0.05);
    quiet(&mut app);

    let mut app = pool(0.05, WADE);
    let _somebody = walker(&mut app, 0.0, 0.05);
    assert!(!run(&mut app, 2.0).is_empty());
    switch(&mut app, false);
    let _last = run(&mut app, 0.1);
    quiet(&mut app);
    assert!(app.world().resource::<Wading>().is_empty());
}

/// The girth of a body twice as wide and high.
#[test]
fn a_larger_body_counts_as_larger() {
    let p = MoverParams::default();
    assert!((girth(&p) - 1.0).abs() < 1e-6);
    assert!((girth(&MoverParams { radius: 2.0 * p.radius, height: 2.0 * p.height, ..p }) - 2.0).abs() < 1e-5);
}
