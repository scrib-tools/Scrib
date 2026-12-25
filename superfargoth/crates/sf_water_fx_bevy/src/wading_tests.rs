use std::time::Duration;

use bevy_app::Last;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use sf_fx::{Drip, Push, SpeedStep};
use sf_records::RecordId;

use super::*;

#[derive(Resource, Default)]
struct Seen(Vec<PlayFx>, usize);

fn rules() -> Wade {
    let steps = |effect: &str| vec![SpeedStep { from_mps: 1.0, effect: RecordId::new(effect) }];
    Wade {
        reach_m: 30.0,
        goes_in: steps("in"),
        pushes: Push { every_m: 0.25, to_depth_m: 1.0, up: 1.0, steps: steps("push") },
        comes_out: steps("out"),
        drips: Some(Drip { effect: RecordId::new("drip"), every_s: 0.1, for_s: 0.5 }),
        max_size: 2.0,
    }
}

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((TimePlugin, WadingPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .init_resource::<Seen>()
        .add_systems(Last, |mut asked: MessageReader<FxRequest>, wading: Res<Wading>, mut seen: ResMut<Seen>| {
            seen.0.extend(asked.read().filter_map(|r| if let FxRequest::Play(p) = r { Some(p.clone()) } else { None }));
            seen.1 += usize::from(wading.is_changed());
        });
    app.world_mut().resource_mut::<WadingFeet>().rules = Some(Arc::new(rules()));
    app
}

/// Two feet, one of a body twice as large, go down at 2 m/s through the water at height 0, stay a moment and come out again.
fn stride(app: &mut App, frames: u32) {
    for i in 0..frames {
        let t = f64::from(i) / 60.0;
        let y = if t < 0.5 { 0.5 - 2.0 * t } else if t < 1.0 { -0.5 } else { (-0.5 + 2.0 * (t - 1.0)).min(0.5) };
        let foot = |key: u64, girth| WadingFoot { key, at: DVec3::new(f64::from(u32::try_from(key).unwrap()), y, 0.0), surface: Some(0.0), girth };
        app.world_mut().resource_mut::<WadingFeet>().feet = vec![foot(1, 1.0), foot(2, 2.0)];
        app.update();
    }
}

#[test]
fn feet_splash_in_and_out_by_the_size_of_their_body() {
    let mut app = app();
    stride(&mut app, 150);
    let seen = std::mem::take(&mut app.world_mut().resource_mut::<Seen>().0);
    let of = |effect: &str| seen.iter().filter(|p| p.effect.as_str() == effect).map(|p| p.size).collect::<Vec<_>>();
    for effect in ["in", "out"] {
        let sizes = of(effect);
        assert!(sizes.len() == 2 && (sizes[0] - 2.0).abs() < 0.2 && (sizes[1] / sizes[0] - 2.0).abs() < 1e-3, "{effect}: {sizes:?}");
    }
    assert!(!of("drip").is_empty());
}

/// Forgotten once the host stops listing them, and then nothing runs.
#[test]
fn without_feet_nothing_runs() {
    let mut app = app();
    stride(&mut app, 40);
    assert!(app.world().resource::<Wading>().busy(1) && app.world().resource::<Wading>().len() == 2);
    for _ in 0..3 {
        app.update();
    }
    assert!(app.world().resource::<Wading>().is_empty());
    app.world_mut().resource_mut::<Seen>().1 = 0;
    for _ in 0..100 {
        app.update();
    }
    assert_eq!(app.world().resource::<Seen>().1, 0);
}
