//! A made-up barge on still water, headless.

use std::time::Duration;

use bevy_time::{TimePlugin, TimeUpdateStrategy};
use glam::{Quat, Vec3};
use sf_buoyancy_bevy::BuoyancyPlugin;
use sf_coords::WorldPos;
use sf_physics_bevy::PhysicsPlugin;
use sf_ship::{Anchor, Displaces, Glide, Part, Rudder, Sail, Trim};
use sf_water::{WaterBody, WaterKind, WaterQuery, WaterShape, WaterWorld, WaveTerms, WorldspaceWater};
use sf_world_bevy::ActiveWorldspace;

use super::*;

pub(crate) fn ws() -> WorldspaceId {
    WorldspaceId::new("made-up")
}

/// 4 m wide, 12 m long, 2.5 m high, open above, half as heavy as the water it can displace.
pub(crate) fn barge() -> ShipDef {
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
        glide: Glide { ahead: 0.05, across: 1.0 },
        sails: vec![Sail { at: Vec3::new(0.0, 4.0, -1.0), area_m2: 200.0, swing_deg: 60.0, yard: Vec3::ZERO, drawn_m2: 0.0 }],
        forgiving: 0.0,
        rudder: Some(Rudder { at: Vec3::new(0.0, 0.5, 6.0), area_m2: 8.0, swing_deg: 35.0 }),
        anchor: Some(Anchor { at: Vec3::new(0.0, 1.0, -6.0), chain_m: 40.0, slack_m: 4.0, holds_n: 200_000.0 }),
        stations: Vec::new(),
    }
}

pub(crate) fn afloat(def: &ShipDef, height: f32, rotation: Quat) -> (App, Entity) {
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

pub(crate) fn run(app: &mut App, seconds: u32) {
    (0..seconds * 60).for_each(|_| app.update());
}

pub(crate) fn pose(app: &App, ship: Entity) -> WorldTransform {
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

/// On still water with its anchor up, the sail set to `yard`, in a wind `off` radians from dead astern.
fn sailing(off: f32, yard: f32, set: f32) -> (App, Entity) {
    let (mut app, ship) = afloat(&barge(), -1.25, Quat::IDENTITY);
    app.insert_resource(ShipWind(Quat::from_rotation_y(off) * Vec3::NEG_Z * 10.0));
    app.world_mut().get_mut::<Helm>(ship).expect("its helm").controls = Controls { sails: vec![Trim { set, yard }], wheel: 0.0, anchor: 0.0 };
    (app, ship)
}

/// Its way ahead, m/s, its drift to the right, m/s, and how far it has turned to the right, radians.
fn way(app: &App, ship: Entity) -> (f32, f32, f32) {
    let body = app.world().get::<PhysicsBody>(ship).expect("its body").id;
    let (v, _) = app.world().resource::<Physics>().world(&ws()).and_then(|w| w.velocity(body)).expect("its velocity");
    let (bow, right) = (pose(app, ship).rotation * Vec3::NEG_Z, pose(app, ship).rotation * Vec3::X);
    (v.dot(bow), v.dot(right), bow.x.atan2(-bow.z))
}

#[test]
fn it_sails_with_the_wind_and_across_it_on_its_keel_and_lies_still_without() {
    let (mut calm, ship) = sailing(0.0, 0.0, 0.0);
    run(&mut calm, 20);
    assert!(way(&calm, ship).0.abs() < 0.05);
    let (mut with, ship) = sailing(0.0, 0.0, 1.0);
    run(&mut with, 40);
    let (ahead, _, turned) = way(&with, ship);
    println!("with the wind {ahead:.2} m/s");
    assert!(ahead > 2.0 && ahead < 10.0 && turned.abs() < 0.05, "{ahead} {turned}");
    let (mut beam, ship) = sailing(1.57, 0.75, 1.0);
    run(&mut beam, 15);
    let (ahead, drift, turned) = way(&beam, ship);
    let up = pose(&beam, ship).rotation * Vec3::Y;
    println!("wind on the beam {ahead:.2} m/s, drift {drift:.2}, turned {turned:.2}, leans {:.1} degrees", up.angle_between(Vec3::Y).to_degrees());
    assert!(ahead > 1.0 && drift.abs() < 0.4 * ahead, "{ahead} {drift}");
    assert!(up.y > 0.8, "it stays upright: {up}");
}

#[test]
fn the_wheel_turns_it_to_its_side_and_only_with_way_on() {
    let turned = |wheel: f32, set: f32| {
        let (mut app, ship) = sailing(0.0, 0.0, set);
        run(&mut app, 10);
        app.world_mut().get_mut::<Helm>(ship).expect("its helm").controls.wheel = wheel;
        run(&mut app, 10);
        way(&app, ship).2
    };
    let (right, left, still) = (turned(1.0, 1.0), turned(-1.0, 1.0), turned(1.0, 0.0));
    println!("in 10 s to the right {:.1}, to the left {:.1}, without way {:.1} degrees", right.to_degrees(), left.to_degrees(), still.to_degrees());
    assert!(right > 0.2 && (right + left).abs() < 0.05, "{right} {left}");
    assert!(still.abs() < 0.02);
}

#[test]
fn its_anchor_holds_it_against_the_wind_and_lets_go_when_up() {
    let (mut app, ship) = sailing(0.0, 0.0, 1.0);
    let bed = WorldTransform { pos: WorldPos::from_f64(glam::DVec3::new(0.0, -20.5, 0.0)), rotation: Quat::IDENTITY, scale: Vec3::ONE };
    let bed = BodyDesc::fixed(bed, ShapeRef::Box(Vec3::new(500.0, 0.5, 500.0)), Layer::STATIC);
    app.world_mut().resource_mut::<Physics>().insert(&ws(), &bed);
    run(&mut app, 10);
    app.world_mut().get_mut::<Helm>(ship).expect("its helm").controls.anchor = 1.0;
    let first = pose(&app, ship).pos;
    run(&mut app, 40);
    let helm = app.world().get::<Helm>(ship).expect("its helm");
    assert!(helm.holds().is_some_and(|p| (p.to_f64().y + 20.0).abs() < 0.1), "on the bed: {:?}", helm.holds());
    let gone = first.delta_f32(pose(&app, ship).pos).length();
    println!("the anchor stops it within {gone:.1} m, then {:.2} m/s", way(&app, ship).0);
    assert!(gone < 15.0 && way(&app, ship).0.abs() < 0.2, "{gone}");
    app.world_mut().get_mut::<Helm>(ship).expect("its helm").controls.anchor = 0.0;
    run(&mut app, 20);
    assert!(app.world().get::<Helm>(ship).is_some_and(|h| h.holds().is_none()) && way(&app, ship).0 > 1.0);
}
