//! `landing`: what the rain asks for, from the messages it writes.
#![allow(clippy::float_cmp)]

use std::collections::BTreeMap;

use bevy_camera::{Camera, Camera3d};
use bevy_transform::components::Transform;
use sf_fx::{FxKey, FxPlace, FxRequest};
use sf_precip_bevy::{Precip, PrecipSystems};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_weather::{Climate, PrecipFrame, PrecipIx, PrecipKind, WeatherPreset};

use super::*;

fn id(s: &str) -> sf_records::RecordId {
    sf_records::RecordId::new(s)
}

/// What falls, in place of the weather's.
#[derive(Resource, Default)]
struct Falls(Vec<PrecipFrame>);

/// The host says each frame whether the eye is under water, between the weather and who draws the drops.
#[derive(Resource, Default)]
struct UnderWater(bool);

/// Drizzle and downpour are two kinds that name the same splash; the downpour names a mist too; ash names nothing.
fn book(splash: &str) -> WeatherBook {
    let kind = |effects: &[(&str, f32, f32)]| PrecipKind { effects: effects.iter().map(|(e, from, full)| (id(e), *from, *full)).collect(), ..PrecipKind::default() };
    WeatherBook::new(
        [(id("clear"), WeatherPreset::default())],
        [(id("land"), Climate { weights: vec![(id("clear"), 1.0)], ..Climate::default() })],
        [
            (id("downpour"), kind(&[(splash, 0.0, 0.8), ("mist", 0.5, 1.0)])),
            (id("drizzle"), kind(&[(splash, 0.0, 0.8)])),
            (id("ash"), kind(&[])),
        ],
    )
}
const DOWNPOUR: PrecipIx = PrecipIx(0);
const DRIZZLE: PrecipIx = PrecipIx(1);
const ASH: PrecipIx = PrecipIx(2);

struct Stage {
    app: App,
    eye: Entity,
}

impl Stage {
    fn new() -> Self {
        let mut app = App::new();
        app.insert_resource(GameClock::default())
            .init_resource::<SkyConfig>()
            .init_resource::<sf_sky_bevy::WeatherState>()
            .init_resource::<Precip>()
            .init_resource::<Falls>()
            .init_resource::<UnderWater>()
            .add_plugins((TunablesPlugin, WeatherPlugin { book: Arc::new(book("splash")), state: WeatherState::new(3) }))
            .add_systems(
                Update,
                (
                    // As a host does: the place says yes, then the water says no.
                    (|falls: Res<Falls>, mut current: ResMut<CurrentWeather>, mut precip: ResMut<Precip>| {
                        current.frame.precip.clone_from(&falls.0);
                        precip.enabled = true;
                    })
                    .after(WeatherSystems::Evaluate)
                    .before(WeatherSystems::Apply),
                    (|water: Res<UnderWater>, mut precip: ResMut<Precip>| {
                        if water.0 {
                            precip.enabled = false;
                        }
                    })
                    .in_set(PrecipSystems),
                ),
            );
        app.add_tunable(&sf_fx::FX_ENABLED);
        let land = app.world().resource::<WeatherRecords>().0.climate(&id("land")).unwrap();
        app.world_mut().resource_mut::<WeatherSite>().climates.push((land, 1.0));
        let eye = Self::eye(&mut app);
        let mut stage = Self { app, eye };
        stage.run(2);
        stage
    }

    /// A stage where it can rain on somebody.
    fn on() -> Self {
        let mut stage = Self::new();
        stage.tune("fx.enabled", "true");
        stage.tune("weather.precip.landing", "true");
        stage
    }

    /// A camera in a world of its own.
    fn eye(app: &mut App) -> Entity {
        let world = app.world_mut().spawn(Transform::default()).id();
        app.world_mut().spawn((Camera3d::default(), Camera::default(), ChildOf(world))).id()
    }

    fn tune(&mut self, name: &str, value: &str) -> Vec<FxRequest> {
        self.app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
        self.run(2)
    }

    fn run(&mut self, frames: usize) -> Vec<FxRequest> {
        let mut asked = Vec::new();
        for _ in 0..frames {
            self.app.update();
            asked.extend(self.app.world_mut().resource_mut::<Messages<FxRequest>>().drain());
        }
        asked
    }

    /// So much falls now: what is asked for in the next frames.
    fn fall(&mut self, falls: &[(PrecipIx, f32)]) -> Vec<FxRequest> {
        self.app.world_mut().resource_mut::<Falls>().0 = falls.iter().map(|&(kind, intensity)| PrecipFrame { kind, intensity }).collect();
        self.run(3)
    }
}

/// What runs once `asked` is answered: how much of each effect, and whom it follows.
#[derive(Default)]
struct Answered(BTreeMap<u64, (String, f32, Entity)>);

impl Answered {
    fn take(&mut self, asked: &[FxRequest]) {
        for request in asked {
            match request {
                FxRequest::Play(p) => {
                    let (Some(FxKey(key)), FxPlace::Follow { entity, .. }) = (p.key, p.at) else { panic!("{p:?}") };
                    self.0.insert(key, (p.effect.as_str().to_owned(), 1.0, entity));
                }
                FxRequest::Stop(FxKey(key)) => {
                    self.0.remove(key);
                }
                FxRequest::Amount(FxKey(key), amount) => self.0.get_mut(key).expect("it runs").1 = *amount,
            }
        }
    }

    fn of(asked: &[FxRequest]) -> Self {
        let mut answered = Self::default();
        answered.take(asked);
        answered
    }

    /// To a ten thousandth.
    fn amount(&self, effect: &str) -> Option<f32> {
        self.0.values().find(|r| r.0 == effect).map(|r| (r.1 * 1e4).round() / 1e4)
    }
}

fn plays(asked: &[FxRequest]) -> Vec<&str> {
    asked.iter().filter_map(|r| if let FxRequest::Play(p) = r { Some(p.effect.as_str()) } else { None }).collect()
}

#[test]
fn rain_plays_its_effects_around_the_eye_as_much_as_it_falls() {
    let mut stage = Stage::on();
    let asked = stage.fall(&[(DOWNPOUR, 0.4)]);
    let mut runs = Answered::of(&asked);
    assert_eq!((plays(&asked), runs.amount("splash")), (vec!["splash"], Some(0.5)), "no mist yet");
    assert!(runs.0.values().all(|r| r.2 == stage.eye));

    let asked = stage.fall(&[(DOWNPOUR, 0.75)]);
    runs.take(&asked);
    assert_eq!((plays(&asked), runs.amount("mist")), (vec!["mist"], Some(0.5)), "the splash runs on and is only told how much");
    assert_eq!(runs.amount("splash"), Some(0.9375));

    assert_eq!(stage.fall(&[(DOWNPOUR, 0.752)]), vec![], "too little to notice");

    runs.take(&stage.fall(&[(ASH, 1.0)]));
    assert!(runs.0.is_empty(), "it stopped: {:?}", runs.0);
}

#[test]
fn the_switch_turns_it_on_and_off_live() {
    let mut stage = Stage::new();
    stage.tune("fx.enabled", "true");
    assert_eq!(stage.fall(&[(DRIZZLE, 0.8)]), vec![], "off by default");
    let mut runs = Answered::of(&stage.tune("weather.precip.landing", "true"));
    assert_eq!(runs.amount("splash"), Some(1.0));
    runs.take(&stage.tune("weather.precip.landing", "false"));
    assert!(runs.0.is_empty());
    runs.take(&stage.tune("weather.precip.landing", "true"));
    assert_eq!(runs.amount("splash"), Some(1.0), "and on again");
}

#[test]
fn steady_dry_and_switched_off_frames_ask_for_nothing() {
    let mut stage = Stage::on();
    assert_eq!(stage.run(100), vec![], "dry");
    assert!(!stage.fall(&[(DOWNPOUR, 1.0)]).is_empty());
    assert_eq!(stage.run(100), vec![], "steady rain");
    stage.tune("weather.precip.landing", "false");
    assert_eq!(stage.run(100), vec![], "switched off");
    stage.tune("weather.precip.landing", "true");
    stage.tune("fx.enabled", "false");
    assert_eq!(stage.run(100), vec![], "no effects at all");
}

/// `Precip::enabled` says yes before the drops are drawn and no in [`PrecipSystems`], each frame: who looked earlier would play.
#[test]
fn under_water_it_is_silent_for_it_asks_after_the_drops_are_settled() {
    let mut stage = Stage::on();
    stage.app.world_mut().resource_mut::<UnderWater>().0 = true;
    assert_eq!(stage.fall(&[(DOWNPOUR, 1.0)]), vec![]);
    assert_eq!(stage.run(100), vec![]);
    stage.app.world_mut().resource_mut::<UnderWater>().0 = false;
    let mut runs = Answered::of(&stage.run(2));
    assert_eq!(runs.amount("splash"), Some(1.0), "the head is out of the water");
    stage.app.world_mut().resource_mut::<UnderWater>().0 = true;
    runs.take(&stage.run(1));
    assert!(runs.0.is_empty(), "and stops in the frame it goes under");
}

#[test]
fn a_crossfade_of_two_kinds_keeps_the_amount() {
    let mut stage = Stage::on();
    let mut runs = Answered::of(&stage.fall(&[(DRIZZLE, 0.4)]));
    for step in 0..=20_u8 {
        let t = f32::from(step) / 20.0;
        let asked = stage.fall(&[(DRIZZLE, 0.4 * (1.0 - t)), (DOWNPOUR, 0.4 * t)]);
        assert!(plays(&asked).is_empty() && !asked.iter().any(|r| matches!(r, FxRequest::Stop(_))), "it is one and the same: {asked:?}");
        runs.take(&asked);
        assert!((runs.amount("splash").unwrap() - 0.5).abs() < CUE_STEP, "at {t}: {:?}", runs.0);
    }
    // Kinds that want it from another intensity on: the mean, by how much of each falls.
    let two = WeatherBook::new(
        [],
        [],
        [(id("a"), PrecipKind { effects: vec![(id("x"), 0.0, 1.0)], ..PrecipKind::default() }), (id("b"), PrecipKind { effects: vec![(id("x"), 0.2, 0.6)], ..PrecipKind::default() })],
    );
    let half = landing::amounts(&two, &[PrecipFrame { kind: PrecipIx(0), intensity: 0.25 }, PrecipFrame { kind: PrecipIx(1), intensity: 0.25 }]);
    assert!((half[0].1 - 0.4 / 0.7).abs() < 1e-5 && half.len() == 1, "{half:?}");
}

#[test]
fn another_eye_another_world_or_effects_switched_on_again_ask_anew() {
    let mut stage = Stage::on();
    let first = stage.fall(&[(DOWNPOUR, 1.0)]);
    assert_eq!(plays(&first).len(), 2);

    // Another eye.
    let old = std::mem::replace(&mut stage.eye, Stage::eye(&mut stage.app));
    stage.app.world_mut().entity_mut(old).despawn();
    let runs = Answered::of(&stage.run(2));
    assert_eq!((runs.amount("splash"), runs.amount("mist")), (Some(1.0), Some(1.0)));
    assert!(runs.0.values().all(|r| r.2 == stage.eye));

    // The same one in another world, below a cell of it.
    let world = stage.app.world_mut().spawn(Transform::default()).id();
    let cell = stage.app.world_mut().spawn((Transform::default(), ChildOf(world))).id();
    let eye = stage.eye;
    stage.app.world_mut().entity_mut(eye).insert(ChildOf(cell));
    assert_eq!(plays(&stage.run(2)).len(), 2);
    // Another cell of that world is no other world.
    let cell = stage.app.world_mut().spawn((Transform::default(), ChildOf(world))).id();
    stage.app.world_mut().entity_mut(eye).insert(ChildOf(cell));
    assert_eq!(stage.run(2), vec![]);

    // The effects off and on in the middle of the rain.
    stage.tune("fx.enabled", "false");
    assert_eq!(plays(&stage.tune("fx.enabled", "true")).len(), 2);

    // No eye at all, then one.
    stage.app.world_mut().entity_mut(eye).despawn();
    assert!(plays(&stage.run(2)).is_empty());
    stage.eye = Stage::eye(&mut stage.app);
    assert_eq!(plays(&stage.run(2)).len(), 2);
}

#[test]
fn records_read_again_ask_anew_and_end_what_is_no_longer_named() {
    let mut stage = Stage::on();
    let mut runs = Answered::of(&stage.fall(&[(DRIZZLE, 0.8)]));
    stage.app.world_mut().resource_mut::<WeatherRecords>().0 = Arc::new(book("drops"));
    let asked = stage.run(2);
    assert_eq!(plays(&asked), vec!["drops"], "once");
    runs.take(&asked);
    assert_eq!((runs.amount("splash"), runs.amount("drops")), (None, Some(1.0)));
}
