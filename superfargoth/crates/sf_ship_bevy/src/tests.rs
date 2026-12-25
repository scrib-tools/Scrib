//! A made-up barge on still water, headless.

use std::time::Duration;

use bevy_time::{TimePlugin, TimeUpdateStrategy};
use glam::{Quat, Vec3};
use sf_buoyancy_bevy::BuoyancyPlugin;
use sf_coords::WorldPos;
use sf_physics_bevy::PhysicsPlugin;
use sf_ship::{Displaces, Part};
use sf_water::{WaterBody, WaterKind, WaterQuery, WaterShape, WaterWorld, WaveTerms, WorldspaceWater};
use sf_world_bevy::ActiveWorldspace;

use super::*;

fn ws() -> WorldspaceId {
    WorldspaceId::new("made-up")
}

/// 4 m wide, 12 m long, 2.5 m high, open above, half as heavy as the water it can displace.
fn barge() -> ShipDef {
    let part = |size: [f32; 3], at: [f32; 3]| Part { size: size.into(), at: at.into() };
    ShipDef {
        mass_kg: 60_000.0,
        parts: vec![
            part([4.0, 0.3, 12.0], [0.0, 0.0, 0.0]),
            part([0.2, 2.2, 12.0], [-1.9, 0.3, 0.0]),
            part([0.2, 2.2, 12.0], [1.9, 0.3, 0.0]),
            part([3.6, 2.2, 0.2], [0.0, 0.3, -5.9]),
            part([3.6, 2.2, 0.2], [0.0, 0.3, 5.9]),
        ],
        displaces: Displaces { size: Vec3::new(4.0, 2.5, 12.0), at: Vec3::ZERO, cells: [2, 2, 4] },
        dry: vec![part([3.6, 2.2, 11.6], [0.0, 0.3, 0.0])],
    }
}

fn afloat(def: &ShipDef, height: f32, rotation: Quat) -> (App, Entity) {
    let mut world = WaterWorld::new();
    let lake = WaterBody { id: RecordId::new("lake"), worldspace: ws(), kind: WaterKind::Lake, shape: WaterShape::Bounds, level: 0.0, priority: 0, optics: None, waves: WaveTerms::FLAT, flow: None };
    world.insert(ws(), WorldspaceWater::new(vec![lake]));
    let mut app = App::new();
    app.add_plugins((TimePlugin, PhysicsPlugin::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(ActiveWorldspace(Some(ws())))
        .insert_resource(Water { world, time: 0.0 })
        .add_plugins((BuoyancyPlugin::<Water>::default(), ShipPlugin));
    let pose = WorldTransform { pos: WorldPos::from_f64(glam::DVec3::new(0.0, f64::from(height), 0.0)), rotation, scale: Vec3::ONE };
    let ship = launch(&mut app.world_mut().resource_mut::<Physics>(), &ws(), def, pose).expect("a sound barge");
    let ship = app.world_mut().spawn(ship).id();
    app.update();
    (app, ship)
}

fn run(app: &mut App, seconds: u32) {
    (0..seconds * 60).for_each(|_| app.update());
}

fn pose(app: &App, ship: Entity) -> WorldTransform {
    let body = app.world().get::<PhysicsBody>(ship).expect("its body");
    app.world().resource::<Physics>().world(&ws()).and_then(|w| w.pose(body.id)).expect("a pose")
}

fn wet(app: &App, at: WorldPos) -> bool {
    app.world().resource::<Water>().world.sample(&ws(), at).is_some()
}

#[test]
fn it_keeps_its_weight_and_comes_to_rest_upright_at_half_its_height() {
    let (mut app, ship) = afloat(&barge(), 0.5, Quat::from_rotation_z(0.25) * Quat::from_rotation_x(0.05));
    let body = app.world().get::<PhysicsBody>(ship).expect("its body").id;
    let mass = app.world().resource::<Physics>().world(&ws()).and_then(|w| w.mass(body));
    assert!(mass.is_some_and(|m| (m - 60_000.0).abs() < 1.0), "{mass:?}");
    run(&mut app, 40);
    let rest = pose(&app, ship);
    let (up, y) = (rest.rotation * Vec3::Y, rest.pos.to_f64().y);
    assert!(up.y > 0.999, "upright: {up}");
    assert!((y + 1.25).abs() < 0.1, "keel at {y}");
    run(&mut app, 5);
    assert!((pose(&app, ship).pos.to_f64().y - y).abs() < 0.01, "at rest");
}

#[test]
fn its_room_is_dry_wherever_it_goes_and_the_water_closes_behind_it() {
    let (mut app, ship) = afloat(&barge(), -1.25, Quat::IDENTITY);
    run(&mut app, 2);
    let hold = |app: &App| {
        let p = pose(app, ship);
        p.pos.offset(p.rotation * Vec3::new(0.0, 0.6, 0.0))
    };
    let first = hold(&app);
    assert!(first.to_f64().y < -0.3, "the hold's floor lies under the water: {first:?}");
    assert!(!wet(&app, first));
    let body = app.world().get::<PhysicsBody>(ship).expect("its body").id;
    let mut physics = app.world_mut().resource_mut::<Physics>();
    physics.world_mut(&ws()).expect("the world").set_velocity(body, Vec3::NEG_Z * 20.0, Vec3::ZERO);
    drop(physics);
    run(&mut app, 4);
    let now = hold(&app);
    assert!(first.delta_f32(now).length() > 8.0, "it left its first place, the room is 11.6 m long: {:?}", first.delta_f32(now));
    let y = pose(&app, ship).pos.to_f64().y;
    assert!((y + 1.25).abs() < 0.4, "still afloat, keel at {y}");
    assert!(!wet(&app, now) && wet(&app, first));
    app.world_mut().despawn(ship);
    app.update();
    assert!(wet(&app, now), "a ship that is gone keeps no water out");
}

#[test]
fn too_heavy_it_sinks() {
    let (mut app, ship) = afloat(&ShipDef { mass_kg: 200_000.0, ..barge() }, -1.0, Quat::IDENTITY);
    run(&mut app, 10);
    assert!(pose(&app, ship).pos.to_f64().y < -5.0);
}
