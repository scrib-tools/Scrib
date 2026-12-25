//! The level `ship`: one stands on a ship that rides the swell, and works it.

use bevy::prelude::*;
use sf_action_bevy::ActionBody;
use sf_physics_bevy::{Physics, PhysicsBody};
use sf_ship_bevy::sf_ship::{Controls, Trim};
use sf_ship_bevy::{Helm, Ship};
use sf_water::WaterQuery;
use sf_water_host_bevy::Water;

use crate::Run;
use sf_sample::{Content, Player};

#[test]
fn one_stays_on_the_deck_of_a_ship_under_sail_on_the_swell_with_a_dry_hold() {
    let content = Content::load("ship").expect("it loads");
    let ws = sf_world::WorldspaceId::new(&content.level.name);
    let mut run = Run::new(content);
    // Under sail, as its crew would set it (that they can: the test below).
    run.frames(2);
    let world = run.app.world_mut();
    world.query::<&mut Helm>().single_mut(world).expect("one helm").controls = Controls { sails: vec![Trim { set: 1.0, yard: -0.9 }], wheel: 0.0, anchor: 0.0 };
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

impl Run {
    fn helm(&mut self) -> Controls {
        let world = self.app.world_mut();
        world.query::<&Helm>().single(world).expect("one helm").controls.clone()
    }

    /// The player is put down here on the deck, facing `yaw` as the ship sees it.
    fn aboard(&mut self, at: Vec3, yaw: f32) {
        let world = self.app.world_mut();
        let body = world.query_filtered::<&PhysicsBody, With<Ship>>().single(world).expect("one ship").clone();
        let pose = world.resource::<Physics>().world(&body.worldspace).and_then(|w| w.pose(body.id)).expect("its pose");
        let mut players = world.query_filtered::<&mut ActionBody, With<Player>>();
        players.single_mut(world).expect("one player").teleport(pose.pos.offset(pose.rotation * at), yaw);
        self.frames(20);
    }
}

/// Every place on deck is found by its prompt and does with the keys what it says. The camera looks over the bow throughout.
#[test]
fn one_raises_the_anchor_lets_the_sail_down_turns_it_and_steers_by_hand() {
    let mut run = Run::new(Content::load("ship").expect("it loads"));
    run.frames(120);
    assert_eq!(run.helm(), Controls { sails: vec![Trim::default()], wheel: 0.0, anchor: 1.0 }, "at anchor, the sail rolled up");
    assert_eq!(run.prompt(), Some(("E", "Take Wheel")), "one starts behind the wheel");
    run.tap(KeyCode::KeyE);
    assert_eq!(run.prompt(), Some(("E", "Let go of Wheel")));
    run.until(&[KeyCode::KeyD], 30, |_| false);
    let wheel = run.helm().wheel;
    assert!(wheel > 0.2, "D steers to the right: {wheel}");
    run.tap(KeyCode::KeyE);
    assert_eq!(run.prompt(), Some(("E", "Take Wheel")));

    let over_the_bow = std::f32::consts::PI;
    for (at, verb, key, frames) in [(Vec3::new(0.0, 3.45, -7.6), "Raise or drop Anchor", KeyCode::KeyW, 360), (Vec3::new(-2.0, 3.45, -3.2), "Lower or raise Sail", KeyCode::KeyW, 240), (Vec3::new(2.0, 3.45, -3.2), "Turn Sail", KeyCode::KeyA, 60)] {
        run.aboard(at, over_the_bow);
        assert_eq!(run.prompt(), Some(("E", verb)), "at {at}");
        run.tap(KeyCode::KeyE);
        run.until(&[key], frames, |_| false);
        run.tap(KeyCode::KeyE);
    }
    let set = run.helm();
    assert!(set.anchor < 1e-3 && set.sails[0].set > 0.999 && set.sails[0].yard < -0.3 && (set.wheel - wheel).abs() < 1e-3, "{set:?}");
    let place = |run: &mut Run| {
        let world = run.app.world_mut();
        let body = world.query_filtered::<&PhysicsBody, With<Ship>>().single(world).expect("one ship").clone();
        world.resource::<Physics>().world(&body.worldspace).and_then(|w| w.pose(body.id)).expect("its pose").pos
    };
    let from = place(&mut run);
    run.frames(900);
    let sailed = from.delta_f32(place(&mut run)).with_y(0.0).length();
    println!("by hand it sailed {sailed:.1} m in 15 s");
    assert!(sailed > 10.0, "{sailed}");
}
