//! Who asks for what under water, headless: nothing is drawn.

use std::time::Duration;

use bevy_app::Last;
use bevy_math::DVec2;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use sf_fx::{BreathFx, DriftStep, Plume, Plunge, SpeedStep, Trail};
use sf_water::network::spray::Spray;

use super::*;

#[derive(Resource, Default)]
struct Seen(Vec<FxRequest>);

fn rules() -> Below {
    let steps = |effect: &str, from_mps| vec![SpeedStep { from_mps, effect: RecordId::new(effect) }];
    Below {
        reach_m: 20.0,
        drift: vec![DriftStep { from_per_m: 0.0, effect: RecordId::new("clear") }, DriftStep { from_per_m: 0.5, effect: RecordId::new("murk") }],
        breath: Some(BreathFx { effect: RecordId::new("puff"), every_s: 1.0, empty_every_s: 0.5, puffs: 2, gap_s: 0.1 }),
        plunge: Some(Plunge { steps: steps("cloud", 1.0), waits_s: 0.5, max_size: 9.0 }),
        trail: Some(Trail { every_m: 0.5, steps: steps("trail", 1.0), max_size: 9.0 }),
        plume: Some(Plume { steps: steps("plume", 5.0), max_size: 2.0, max_amount: 4.0 }),
    }
}

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((TimePlugin, BelowPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .init_resource::<Seen>()
        .add_systems(Last, |mut asked: MessageReader<FxRequest>, mut seen: ResMut<Seen>| seen.0.extend(asked.read().cloned()));
    app.world_mut().resource_mut::<Divers>().rules = Some(Arc::new(rules()));
    app.world_mut().spawn((WaterCamera, GlobalTransform::IDENTITY));
    app
}

fn eye(sigma: f32) -> EyeMedium {
    EyeMedium { sigma_t: Vec3::splat(sigma), depth_m: 2.0, kd_scale: 1.0, ..EyeMedium::default() }
}

fn run(app: &mut App, frames: u32) -> Vec<FxRequest> {
    for _ in 0..frames {
        app.update();
    }
    std::mem::take(&mut app.world_mut().resource_mut::<Seen>().0)
}

fn plays<'a>(seen: &'a [FxRequest], effect: &str) -> Vec<&'a PlayFx> {
    seen.iter().filter_map(|r| if let FxRequest::Play(p) = r { Some(p) } else { None }).filter(|p| p.effect.as_str() == effect).collect()
}

/// A body twice as large goes down at 2 m/s from 0.5 m over the water of height 0.
fn dive(app: &mut App, frames: std::ops::Range<u32>) -> Vec<FxRequest> {
    let mut seen = Vec::new();
    for i in frames {
        let y = 0.5 - 2.0 * f64::from(i) / 60.0;
        let body = DiverBody { key: 7, mouth: DVec3::new(3.0, y, 0.0), limbs: vec![DVec3::new(3.0, y - 1.0, 0.0)], surface: 0.0, air: Some(1.0), girth: 2.0 };
        app.world_mut().resource_mut::<Divers>().bodies = vec![body];
        seen.extend(run(app, 1));
    }
    seen
}

#[test]
fn specks_follow_the_eye_while_it_is_under_by_how_murky_it_is() {
    let mut app = app();
    assert!(run(&mut app, 10).is_empty(), "over the water");
    for _ in 0..2 {
        app.insert_resource(eye(0.1));
        let seen = run(&mut app, 10);
        assert!(seen.len() == 1 && matches!(plays(&seen, "clear")[..], [PlayFx { at: FxPlace::Follow { .. }, key: Some(_), .. }]), "{seen:?}");
        app.world_mut().remove_resource::<EyeMedium>();
        assert!(run(&mut app, 10).is_empty());
        assert!(app.world().resource::<Runs>().idle());
    }
    app.insert_resource(eye(0.1));
    run(&mut app, 2);
    app.insert_resource(eye(0.9));
    let seen = run(&mut app, 10);
    assert!(seen.len() == 1 && plays(&seen, "murk").len() == 1, "{seen:?}");
    app.world_mut().resource_mut::<Divers>().rules = None;
    assert!(matches!(run(&mut app, 10)[..], [FxRequest::Stop(_)]), "switched off");
}

#[test]
fn a_diver_leaves_air_that_stops_at_the_surface() {
    let mut app = app();
    app.insert_resource(eye(0.1));
    let seen = dive(&mut app, 0..90);
    let (cloud, trail, puff) = (plays(&seen, "cloud"), plays(&seen, "trail"), plays(&seen, "puff"));
    assert!(cloud.len() == 1 && (cloud[0].size - 4.0).abs() < 0.2, "{cloud:?}");
    assert!((3..=6).contains(&trail.len()) && puff.len() >= 2, "{} {}", trail.len(), puff.len());
    for p in cloud.iter().chain(&trail).chain(&puff) {
        let (top, up) = p.ground.expect("the surface");
        assert!(top.to_f64().y.abs() < 1e-6 && up == Vec3::NEG_Y);
    }
    run(&mut app, 1);
    assert!(app.world().resource::<Runs>().divers.is_empty(), "no longer listed");
}

/// The eye is over the water when the body goes under: what it took down waits a moment, its breath does not.
#[test]
fn an_eye_that_goes_under_after_the_body_sees_its_air() {
    let mut app = app();
    let seen = dive(&mut app, 0..25);
    assert!(seen.is_empty(), "{seen:?}");
    app.insert_resource(eye(0.1));
    assert_eq!(plays(&dive(&mut app, 25..27), "cloud").len(), 1);
    app.world_mut().remove_resource::<EyeMedium>();
    let _again = dive(&mut app, 0..60);
    app.insert_resource(eye(0.1));
    assert!(plays(&dive(&mut app, 60..62), "cloud").is_empty(), "too late");
}

#[test]
fn a_fall_near_the_eye_has_its_column() {
    let mut app = app();
    let fall = |width, speed| FallSpray(Spray { at: DVec3::new(0.0, 0.0, -5.0), along: DVec2::Y, width, drop: 5.0, run: 1.0, unit: 1.0, speed, time: 1.0 });
    let near = app.world_mut().spawn((fall(4.0, 10.0), GlobalTransform::from_translation(Vec3::NEG_Z * 5.0))).id();
    app.world_mut().spawn((fall(4.0, 10.0), GlobalTransform::from_translation(Vec3::NEG_Z * 50.0)));
    app.world_mut().spawn((fall(4.0, 2.0), GlobalTransform::from_translation(Vec3::NEG_Z * 5.0)));
    assert!(run(&mut app, 3).is_empty());
    app.insert_resource(eye(0.1));
    let seen = run(&mut app, 10);
    let column = plays(&seen, "plume");
    assert!(column.len() == 1 && (column[0].size - 2.0).abs() < 1e-4, "{column:?}");
    let spread = column[0].spread.expect("as wide as the fall");
    assert!((spread.x - 2.0).abs() < 1e-4 && spread.z < 1.0, "{spread}");
    assert!(seen.iter().any(|r| matches!(r, FxRequest::Amount(_, n) if *n > 0.0 && *n <= 4.0)), "{seen:?}");
    app.world_mut().despawn(near);
    assert!(matches!(run(&mut app, 10)[..], [FxRequest::Stop(_)]));
}
