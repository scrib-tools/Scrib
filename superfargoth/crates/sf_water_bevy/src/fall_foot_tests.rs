//! The foot of the falls: which fall is fed, how the list of bodies is kept (the pure choice and the system, no GPU).

#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // a few bodies, round positions

use bevy_app::{App, Update};
use bevy_math::{DVec3, Vec2, Vec3};
use bevy_transform::components::GlobalTransform;
use sf_water::network::foot::Foot;

use super::*;

fn foot(x: f64, z: f64) -> Foot {
    Foot { from: DVec3::new(x - 1.0, 0.0, z), to: DVec3::new(x + 1.0, 0.0, z), width: 2.0, unit: 1.0, drop: 4.0, speed: 8.0, thickness: 0.12, depth: 1.5 }
}

fn reach(eye: DVec3, room: usize) -> FootReach {
    FootReach { eye, foam_m: Some(500.0), focus: Some((eye, 16.0)), room }
}

#[test]
fn the_nearest_falls_are_fed_up_to_the_cap_and_out_of_reach_nothing() {
    let feet: Vec<Vec<Foot>> = (0..5).map(|k| vec![foot(10.0 * f64::from(k), 0.0)]).collect();
    let s = WaterFootSettings { near: 2, ..WaterFootSettings::default() };
    let (mut foam, mut bodies) = (Vec::new(), Vec::new());
    gather(&feet, &s, 0.3, &reach(DVec3::new(31.0, 0.0, 0.0), 16), &mut foam, &mut bodies);
    let xs: Vec<f64> = foam.iter().map(|f| f.from.x + 1.0).collect();
    println!("fed: foam at {xs:?}, {} bodies", bodies.len());
    assert_eq!(foam.len(), 2, "two falls, one piece each");
    assert!(xs.contains(&30.0) && xs.contains(&40.0), "the nearest two: {xs:?}");
    assert!(!bodies.is_empty() && bodies.iter().all(|b| b.draft == 0.0 && b.velocity.y <= 0.0 && b.velocity.x == 0.0));
    // Far from all of them (past the far grid and the window): nothing, so the window can sleep.
    let (mut foam, mut bodies) = (Vec::new(), Vec::new());
    gather(&feet, &s, 0.3, &reach(DVec3::new(2000.0, 0.0, 0.0), 16), &mut foam, &mut bodies);
    assert!(foam.is_empty() && bodies.is_empty());
    // Switches: no scale, no foam; no plunge, no bodies.
    let (mut foam, mut bodies) = (Vec::new(), Vec::new());
    gather(&feet, &WaterFootSettings { foam: 0.0, plunge: 0.0, near: 5, ..s }, 0.3, &reach(DVec3::new(20.0, 0.0, 0.0), 16), &mut foam, &mut bodies);
    assert!(foam.is_empty() && bodies.is_empty());
}

fn app_with(feet: Vec<Vec<Foot>>, listed: usize, focus: DVec3) -> App {
    let mut app = App::new();
    app.init_resource::<WaterFootSettings>()
        .init_resource::<WaterFallSettings>()
        .init_resource::<FoamFieldSettings>()
        .init_resource::<WaterReactiveSettings>()
        .init_resource::<WaterFrame>()
        .init_resource::<WaterQuality>()
        .init_resource::<WaterFoamSources>()
        .insert_resource(WaterFallFeet(feet))
        .insert_resource(WaterBodies {
            focus: Some(focus),
            bodies: (0..listed).map(|k| WaterBody { key: k as u64, at: focus + DVec3::new(k as f64 * 0.1, 0.0, 0.0), axis: Vec2::ZERO, half: Vec2::splat(0.3), draft: 0.5, velocity: Vec3::X }).collect(),
        });
    app.world_mut().spawn((WaterCamera, GlobalTransform::from_xyz(focus.x as f32, 10.0, focus.z as f32)));
    app.add_systems(Update, feed_feet);
    app
}

#[test]
fn the_plunges_take_only_free_places_and_never_push_the_listed_bodies_out() {
    let capped = WaterReactiveSettings::default().bodies;
    let feet = vec![vec![foot(2.0, 0.0), foot(5.0, 0.0), foot(8.0, 0.0)]];
    for (listed, want_room) in [(0, capped), (capped - 4, 4), (capped, 0)] {
        let mut app = app_with(feet.clone(), listed, DVec3::ZERO);
        app.update();
        let bodies = &app.world().resource::<WaterBodies>().bodies;
        println!("{listed} listed of {capped}: {} bodies after", bodies.len());
        assert!(bodies.len() <= capped, "the list stays within the cap");
        assert_eq!(bodies.len() - listed, want_room.min(bodies.len() - listed), "only free places");
        assert!(bodies[..listed].iter().enumerate().all(|(k, b)| b.key == k as u64), "the listed ones are untouched");
        if want_room > 0 {
            assert!(bodies.len() > listed, "plunges fill what is free");
        }
    }
    // Off: no falls drawn, no foam and no rings; a camera is needed.
    let mut app = app_with(feet.clone(), 0, DVec3::ZERO);
    app.world_mut().resource_mut::<WaterFallSettings>().shown = false;
    app.update();
    assert!(app.world().resource::<WaterBodies>().bodies.is_empty() && app.world().resource::<WaterFoamSources>().0.is_empty());
    let mut app = app_with(feet, 0, DVec3::ZERO);
    app.world_mut().resource_mut::<FoamFieldSettings>().on = false;
    app.world_mut().resource_mut::<WaterReactiveSettings>().on = false;
    app.update();
    assert!(app.world().resource::<WaterBodies>().bodies.is_empty() && app.world().resource::<WaterFoamSources>().0.is_empty(), "both off");
}

#[test]
fn an_override_of_the_foot_settings_changes_what_is_fed() {
    let feet = vec![vec![foot(2.0, 0.0)]];
    let rate = |s: WaterFootSettings| {
        let mut app = app_with(feet.clone(), 0, DVec3::ZERO);
        *app.world_mut().resource_mut::<WaterFootSettings>() = s;
        app.update();
        let (foam, bodies) = (app.world().resource::<WaterFoamSources>().0.clone(), app.world().resource::<WaterBodies>().bodies.clone());
        (foam.first().map_or(0.0, |f| f.rate), bodies.iter().map(|b| b.velocity.y.abs()).fold(0.0, f32::max))
    };
    let base = WaterFootSettings::default();
    let (r1, v1) = rate(base);
    let (r2, _) = rate(WaterFootSettings { foam: 2.0 * base.foam, ..base });
    let (_, v2) = rate(WaterFootSettings { plunge: 2.0 * base.plunge, pulse_s: 0.4, ..base });
    assert!(r1 > 0.0 && (r2 - 2.0 * r1).abs() < 1e-4, "foam follows its scale: {r1} {r2}");
    assert!(v2 > v1 || v1 == 0.0 && v2 > 0.0, "plunge follows its scale: {v1} {v2}");
}
