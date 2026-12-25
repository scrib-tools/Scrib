//! The level `ship`: one stands on a ship that rides the swell.

use bevy::prelude::*;
use sf_physics_bevy::{Physics, PhysicsBody};
use sf_ship_bevy::{Helm, Ship};
use sf_water::WaterQuery;
use sf_water_host_bevy::Water;

use crate::Run;
use sf_sample::Content;

#[test]
fn one_stays_on_the_deck_of_a_ship_under_sail_on_the_swell_with_a_dry_hold() {
    let content = Content::load("ship").expect("it loads");
    let ws = sf_world::WorldspaceId::new(&content.level.name);
    let mut run = Run::new(content);
    run.frames(300);
    let (mut lo, mut hi, mut tilt, mut away, mut aground) = (f64::MAX, f64::MIN, 0.0_f32, 0.0_f32, 0);
    let mut went = Vec::new();
    for _ in 0..60 {
        run.frames(10);
        let world = run.app.world_mut();
        let body = world.query_filtered::<&PhysicsBody, With<Ship>>().single(world).expect("one ship").id;
        let pose = world.resource::<Physics>().world(&ws).and_then(|w| w.pose(body)).expect("its pose");
        let y = pose.pos.to_f64().y;
        (lo, hi, tilt) = (lo.min(y), hi.max(y), tilt.max((pose.rotation * Vec3::Y).angle_between(Vec3::Y)));
        let hold = pose.pos.offset(pose.rotation * Vec3::Y);
        assert!(world.resource::<Water>().world.sample(&ws, hold).is_none(), "the hold is dry");
        let aboard = pose.rotation.inverse() * pose.pos.delta_f32(run.body().loco.position);
        went.push((pose.pos, aboard));
        away = away.max((aboard.y - 3.4).abs());
        aground += u32::from(run.grounded());
    }
    println!("keel {lo:.2} .. {hi:.2} m, most tilt {:.1} degrees, feet off the deck by {away:.3} m, on the ground {aground} of 60", tilt.to_degrees());
    let (first, last) = (went[0], went[went.len() - 1]);
    let (sailed, slid) = (first.0.delta_f32(last.0).with_y(0.0).length(), (last.1 - first.1).with_y(0.0).length());
    let bow = |run: &mut Run| {
        let world = run.app.world_mut();
        let body = world.query_filtered::<&PhysicsBody, With<Ship>>().single(world).expect("one ship").id;
        let pose = world.resource::<Physics>().world(&ws).and_then(|w| w.pose(body)).expect("its pose");
        (pose.rotation * Vec3::NEG_Z).with_y(0.0)
    };
    let before = bow(&mut run);
    let world = run.app.world_mut();
    world.query::<&mut Helm>().single_mut(world).expect("one helm").controls.wheel = 1.0;
    run.frames(600);
    let turned = before.cross(bow(&mut run)).y.atan2(before.dot(bow(&mut run)));
    println!("the wheel turned it by {:.1} degrees in 10 s", turned.to_degrees());
    assert!(turned < -0.1, "to the right: {turned}");
    println!("sailed {sailed:.1} m in 10 s, slid {slid:.2} m on the deck");
    assert!(sailed > 10.0, "it makes way: {sailed} m");
    assert!(slid < 1.0, "one stands where one stood on the deck: {slid} m");
    assert!(lo > -3.0 && hi < 0.0, "afloat: {lo} .. {hi}");
    assert!(hi - lo > 0.02, "it rides the swell: {lo} .. {hi}");
    assert!(tilt < 0.5, "it does not turn over: {tilt}");
    assert!(away < 0.4 && aground > 45, "on the deck: {away} m, {aground} of 60");
}
