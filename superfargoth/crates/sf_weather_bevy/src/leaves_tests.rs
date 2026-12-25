//! `leaves`: what the crowns ask for, from the messages written. Kinds and seasons have made-up names.
#![allow(clippy::float_cmp)]

use bevy_camera::{Camera, Camera3d};
use bevy_math::Vec3;
use bevy_transform::components::{GlobalTransform, Transform};
use sf_coords::WorldPos;
use sf_fx::{Crown, FX_ENABLED, FxKey, FxRequest, SheddingCrowns, Sheds};
use sf_records::{RecordDb, RecordId};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_wind_bevy::WindField;
use sf_wind_bevy::sf_wind::{Wind, WindSettings};

use super::*;

const FILE: &str = r#"[
  define(kind: "sf.fx.effect", id: "flake", value: (emitters: [(spawn: Rate(2.0), life_s: (4.0, 4.0), lies_s: (6.0, 6.0), size_m: [(0.0, 0.1)], color: [(0.0, (1.0, 1.0, 1.0, 1.0))])])),
  define(kind: "sf.fx.shed", id: "puffwood", value: (effect: "flake", per_s: 1.0, gust: [(1.0, 1.0), (11.0, 11.0)], seasons: [("bright", 3.0)], rain: 0.0)),
]"#;

struct Wood(App);

impl Wood {
    fn new() -> Self {
        let mut db = RecordDb::new();
        sf_fx::register_kinds(&mut db).unwrap();
        sf_records::apply_record_file(&mut db, sf_records::SourceId(0), FILE, sf_records::RecordFormat::Ron).unwrap();
        let mut sheds = Sheds::default();
        assert_eq!(sheds.refill(&db), Vec::<String>::new());
        let mut app = App::new();
        app.add_plugins(TunablesPlugin).insert_resource(sheds).init_resource::<CurrentWeather>().add_message::<FxRequest>();
        app.add_tunable(&FX_ENABLED);
        app.add_systems(Update, leaves::shed);
        leaves_resources(&mut app);
        app.world_mut().spawn((Camera3d::default(), Camera::default(), Transform::default(), GlobalTransform::default()));
        let mut wood = Self(app);
        wood.blow(0.0);
        wood
    }

    fn blow(&mut self, mps: f32) {
        let mut field = WindField::new(Wind { velocity: Vec2::new(mps, 0.0), gustiness: 0.0, ..Wind::default() }, WindSettings::default());
        field.step(0.0, WorldPos::default());
        self.0.insert_resource(field);
    }

    /// Crowns of 100 m², `far` metres away each.
    fn plant(&mut self, far: &[f32]) {
        let half = (100.0 / std::f32::consts::PI).sqrt();
        let crown = |(i, x): (usize, &f32)| Crown {
            key: i as u64,
            middle: WorldPos::default().offset(Vec3::new(*x, 0.0, 0.0)),
            half: Vec3::new(half, 2.0, half),
            ground: (WorldPos::default().offset(Vec3::new(*x, -10.0, 0.0)), Vec3::Y),
            sheds: RecordId::new("puffwood"),
        };
        let crowns = far.iter().enumerate().map(crown).collect();
        self.0.world_mut().resource_mut::<SheddingCrowns>().list("test", crowns);
    }

    fn tune(&mut self, name: &str, value: &str) {
        self.0.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
        self.0.update();
    }

    /// Settled, then what a frame asks for: plays, stops, amounts.
    fn frame(&mut self) -> (usize, usize, Vec<(FxKey, f32)>) {
        self.0.update();
        let asked: Vec<_> = self.0.world_mut().resource_mut::<Messages<FxRequest>>().drain().collect();
        let count = |f: fn(&FxRequest) -> bool| asked.iter().filter(|r| f(r)).count();
        let amounts = asked.iter().filter_map(|r| if let FxRequest::Amount(k, a) = r { Some((*k, *a)) } else { None }).collect();
        (count(|r| matches!(r, FxRequest::Play(_))), count(|r| matches!(r, FxRequest::Stop(_))), amounts)
    }

    fn on() -> Self {
        let mut wood = Self::new();
        wood.tune("fx.enabled", "true");
        wood.tune("fx.leaves.enabled", "true");
        wood
    }
}

#[test]
fn off_it_wants_and_asks_nothing_and_switched_off_it_stops() {
    let mut wood = Wood::new();
    wood.tune("fx.enabled", "true");
    wood.plant(&[5.0]);
    assert_eq!(wood.frame(), (0, 0, vec![]), "off by default");
    assert_eq!(wood.0.world().resource::<SheddingCrowns>().wanted, None);
    wood.tune("fx.leaves.enabled", "true");
    let (plays, _, amounts) = wood.frame();
    assert_eq!((plays, amounts.len()), (1, 1));
    assert_eq!(amounts[0].1, 0.5, "one a second, the file's stream gives two");
    assert!(wood.0.world().resource::<SheddingCrowns>().wanted.is_some());
    wood.tune("fx.leaves.enabled", "false");
    assert_eq!(wood.frame(), (0, 1, vec![]));
    assert_eq!(wood.0.world().resource::<SheddingCrowns>().wanted, None);
}

#[test]
fn a_gust_shakes_more_loose_and_a_steady_wind_says_nothing() {
    let mut wood = Wood::on();
    wood.plant(&[5.0]);
    let still = wood.frame().2[0].1;
    assert_eq!(wood.frame(), (0, 0, vec![]), "nothing changed");
    wood.blow(8.0);
    let (plays, stops, gust) = wood.frame();
    assert_eq!((plays, stops), (0, 0), "the same leaves go on");
    assert!(gust[0].1 > 3.0 * still, "{} after {still}", gust[0].1);
    assert_eq!(wood.frame(), (0, 0, vec![]));
}

#[test]
fn the_nearest_shed_and_all_together_keep_under_the_ceiling() {
    let mut wood = Wood::on();
    wood.tune("fx.leaves.max_crowns", "2");
    wood.plant(&[30.0, 5.0, 10.0, 90.0]);
    assert_eq!(wood.frame().0, 2);
    wood.tune("fx.leaves.max_crowns", "9");
    assert_eq!(wood.frame().0, 1, "the third; the fourth is out of reach");
    // Three crowns, one leaf a second each for ten seconds: 30.
    wood.tune("fx.leaves.max", "15");
    let amounts = wood.frame().2;
    assert_eq!(amounts.len(), 3);
    assert!((amounts.iter().map(|(_, a)| a * 2.0 * 10.0).sum::<f32>() - 15.0).abs() < 0.01, "{amounts:?}");
    wood.plant(&[]);
    assert_eq!(wood.frame().1, 3, "trees that are gone stop");
}

#[test]
fn the_season_counts_when_it_should_and_rain_as_the_file_says() {
    let mut wood = Wood::on();
    wood.plant(&[5.0]);
    let plain = wood.frame().2[0].1;
    wood.0.insert_resource(SeasonPin(Some("bright".to_owned())));
    assert_eq!(wood.frame().2[0].1, 3.0 * plain);
    wood.tune("fx.leaves.seasons", "false");
    assert_eq!(wood.frame().2[0].1, plain);
    let mut weather = wood.0.world_mut().resource_mut::<CurrentWeather>();
    weather.valid = true;
    weather.frame.precip.push(sf_weather::PrecipFrame { kind: sf_weather::PrecipIx(0), intensity: 1.0 });
    assert_eq!(wood.frame().1, 1, "this kind sheds nothing in the rain");
}
