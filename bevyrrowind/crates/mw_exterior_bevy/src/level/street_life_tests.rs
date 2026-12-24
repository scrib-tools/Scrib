//! What the owner's IN-LIFE check asks is there to see, over the real install and the last bake (skips without them): the
//! street as the game runs it (`live.rs`).

use std::collections::{BTreeMap, BTreeSet};

use bevy::math::DVec3;
use mw_graphs::names::params as gp;
use mw_walkers_bevy::mannerism::{Falling, MannerismRun};
use sf_anim_bevy::Animator;
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;
use sf_interaction_bevy::{Lights, ObjectUseData};
use sf_weather_bevy::sf_precip_bevy::Precip;
use sf_weather_bevy::{CurrentWeather, WorldWeatherMap};
use sf_world_bevy::{ActiveWorldspace, StreamingAnchor, to_grid};

use super::*;
use crate::level::live::{HZ, LiveLevel};

/// How long each state is watched, as the owner is asked to: who makes which gesture when is chance, so a state's own comes
/// within this long, most often within 20 s.
const WATCH_S: u32 = 60;
/// No idle of Morrowind's: what a body keeps until the wander gives it one.
const NO_IDLE: f32 = -1.0;

/// The tunables the scene sets (`--set` in `scenes.ron`).
fn scene_tunables() -> Vec<(&'static str, &'static str)> {
    let text: &'static str = Box::leak(mw_base::GAME.text("scenes.ron").into_boxed_str());
    let scene = text.split("name: \"level-street-life\"").nth(1).expect("the scene").split("checks:").next().unwrap_or_default();
    scene.split('"').filter(|s| s.starts_with("interact.")).filter_map(|s| s.split_once('=')).collect()
}

/// The street as the game runs it, at the scene's own pauses.
fn street() -> Option<LiveLevel> {
    let tunables = scene_tunables();
    assert!(!tunables.is_empty(), "the scene's own pauses");
    LiveLevel::open(LEVEL, "street", &tunables)
}

impl LiveLevel {
    /// The gestures whose clip starts in the next `secs` (not one still running from before): who and which row, and the second it
    /// first did.
    fn watch(&mut self, secs: u32) -> BTreeMap<(String, String), u32> {
        let who = self.awake();
        let plays = |app: &App, e: Entity| app.world().get::<MannerismRun>(e).filter(|r| r.plays()).map(|r| r.id.as_str().to_owned());
        let mut was: BTreeMap<Entity, Option<String>> = who.values().map(|e| (*e, plays(&self.app, *e))).collect();
        let mut seen = BTreeMap::new();
        for tick in 0..secs * HZ {
            self.app.update();
            for (name, e) in &who {
                let now = plays(&self.app, *e);
                if let Some(row) = now.clone().filter(|_| was[e] != now) {
                    seen.entry((name.clone(), row)).or_insert(tick / HZ);
                }
                was.insert(*e, now);
            }
        }
        seen
    }

    /// The idle of Morrowind's each body was last given; `forget`: and then none.
    fn idles(&mut self, forget: bool) -> Vec<f32> {
        let bodies: Vec<Entity> = self.awake().into_values().collect();
        let world = self.app.world_mut();
        let idle = |e: Entity| {
            let body = world.get::<Mover>(e).and_then(|m| m.animator).expect("a body");
            let mut a = world.get_mut::<Animator>(body).expect("a dressed body");
            let id = a.param(gp::IDLE_VARIANT).expect("a humanoid graph");
            let was = a.instance.params.get(id)[0];
            if forget {
                a.set_float(gp::IDLE_VARIANT, NO_IDLE);
            }
            was
        };
        bodies.into_iter().map(idle).collect()
    }
}

/// The street opened for a state test: the fire burns in the light list, and nobody keeps a Morrowind idle from here on.
fn street_with_fire() -> Option<LiveLevel> {
    let mut street = street()?;
    let world = street.app.world();
    let data = world.resource::<ObjectUseData>();
    let fires = world.resource::<Lights>().iter().filter(|(_, l)| l.state.lit && data.mannerisms().landmark(&l.def.id) == Some("fire")).count();
    assert_eq!(fires, 1, "the placed fire burns, and the records call it one");
    street.idles(true);
    Some(street)
}

/// Every state the keys offer starts its own gestures within [`WATCH_S`] and none of another state's; the two at the fire warm
/// their hands; nobody is given an idle of Morrowind's meanwhile. One test per (hour, weather): each opens its own street (the
/// files and records are shared, `mw_testkit`) and presses its way from the scene's own state to its.
fn the_street_shows_its_gestures_in(hour: usize, weather: usize) {
    let Some(mut street) = street_with_fire() else { return };
    let state = |street: &LiveLevel| (street.app.world().resource::<StreetLife>().hour, street.app.world().resource::<weather_pick::WeatherPick>().now);
    let start = state(&street);
    for _ in 0..(hour + HOURS.len() - start.0) % HOURS.len() {
        street.press("hour");
    }
    for _ in 0..(weather + WEATHERS.len() - start.1) % WEATHERS.len() {
        street.press("weather");
    }
    assert_eq!(state(&street), (hour, weather), "the keys reach the state");
    let (weather, picked_hour, hour) = (WEATHERS[weather].0, hour, HOURS[hour].0);
    let seen = street.watch(WATCH_S);
    println!("{weather}, {hour}: {:?}", street.app.world().resource::<Falling>());
    for ((who, row), s) in &seen {
        println!("  {s:2} s {who}: {row}");
    }
    let made = |place: &str, rows: &[&str]| seen.keys().any(|(who, row)| who.starts_with(place) && rows.contains(&row.as_str()));
    assert!(street.app.world().resource::<Precip>().enabled, "what falls is drawn");
    assert!(made("fire", &["warm_hands"]), "hands are warmed at the fire");
    assert!(!made("open", &["warm_hands"]) && !made("roof", &["warm_hands"]), "and only there");
    match weather {
        "Rain" => {
            assert!(made("open", &["shiver.rain", "look_sky.falling"]), "the rain is felt in the open");
            assert!(made("", &["shiver.rain"]), "somebody shivers");
            assert!(!made("roof", &["shiver.rain", "look_sky.falling"]), "the roof keeps it off");
        }
        "Snow" => assert!(made("", &["shiver.snow"]), "somebody shivers"),
        _ => {
            assert!(street.app.world().resource::<CurrentWeather>().frame.precip.is_empty(), "a dry street stays dry");
            assert!(!made("", &["shiver.rain", "shiver.snow", "look_sky.falling"]), "nothing falls");
        }
    }
    let of_the_hour: &[&str] = match (weather, picked_hour) {
        ("Dry", 0) => &["stretch.morning"],
        ("Dry", 1) => &["wipe_brow.noon", "look_sky.day"],
        ("Dry", _) => &["yawn.late", "nod_off.night"],
        _ => &[],
    };
    assert!(of_the_hour.is_empty() || made("", of_the_hour), "one of {of_the_hour:?}");
    let idles = street.idles(false);
    assert!(idles.iter().all(|v| v.to_bits() == NO_IDLE.to_bits()), "gestures on: none of Morrowind's idles ({idles:?})");
}

/// The states of [`the_street_shows_its_gestures_in`], as (hour, weather) indices: one test each, named by the state.
macro_rules! state_tests {
    ($($name:ident: ($hour:expr, $weather:expr)),+ $(,)?) => {
        const STATES: &[(usize, usize)] = &[$(($hour, $weather)),+];
        $(
            #[test]
            fn $name() {
                the_street_shows_its_gestures_in($hour, $weather);
            }
        )+
    };
}

state_tests! {
    the_street_shows_its_gestures_morning_dry: (0, 0),
    the_street_shows_its_gestures_morning_rain: (0, 1),
    the_street_shows_its_gestures_morning_snow: (0, 2),
    the_street_shows_its_gestures_noon_dry: (1, 0),
    the_street_shows_its_gestures_noon_rain: (1, 1),
    the_street_shows_its_gestures_noon_snow: (1, 2),
    the_street_shows_its_gestures_late_dry: (2, 0),
    the_street_shows_its_gestures_late_rain: (2, 1),
    the_street_shows_its_gestures_late_snow: (2, 2),
}

/// The state tests above reach every hour and weather the kit offers, each once.
#[test]
fn the_state_tests_cover_every_hour_and_weather() {
    let states: BTreeSet<(usize, usize)> = STATES.iter().copied().collect();
    assert_eq!(states.len(), STATES.len(), "no state twice");
    assert_eq!(states.len(), WEATHERS.len() * HOURS.len(), "{states:?}");
    assert!(states.iter().all(|(h, w)| *h < HOURS.len() && *w < WEATHERS.len()));
}

/// With the gestures on nobody keeps a Morrowind idle; off they are given one and none is made; on again they are made.
#[test]
fn the_gestures_switch_turns_them_off_and_on() {
    let Some(mut street) = street_with_fire() else { return };
    let _ = street.watch(WATCH_S);
    let idles = street.idles(false);
    assert!(idles.iter().all(|v| v.to_bits() == NO_IDLE.to_bits()), "gestures on: none of Morrowind's idles ({idles:?})");
    street.press("gestures");
    assert!(street.watch(60).is_empty(), "gestures off");
    let idles = street.idles(false);
    assert!(idles.iter().any(|v| (2.0..=9.0).contains(v)), "gestures off: Morrowind's idles ({idles:?})");
    street.press("gestures");
    assert!(!street.watch(WATCH_S).is_empty(), "gestures on again");
}

/// The free camera flies to any corner of the street: the six stay awake (BG-250).
#[test]
fn the_six_stay_awake_with_the_camera_in_any_corner_of_the_street() {
    let Some(mut street) = street() else { return };
    for at in [DVec3::new(-15.0, 3.0, -15.0), DVec3::new(15.0, 3.0, 15.0), DVec3::new(0.0, 20.0, 25.0)] {
        let world = street.app.world_mut();
        let anchors: Vec<Entity> = world.query_filtered::<Entity, With<StreamingAnchor>>().iter(world).collect();
        for anchor in anchors {
            world.entity_mut(anchor).insert(to_grid(WorldPos::from_f64(at)));
        }
        let _ = street.watch(5);
        assert_eq!(street.awake().len(), street.spots.len(), "awake with the camera at {at}");
    }
}

/// Rain is drawn in the exterior and on the street; every other level and interior stays dry, with or without the street's.
#[test]
fn rain_falls_in_no_other_level() {
    let raster = || {
        let game = mw_testkit::game()?;
        mw_environment_bevy::weather::WeatherSetup::build(&game.db, DVec3::ZERO, 36.0, None, 7).raster()
    };
    let Some(raster) = raster() else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let street = crate::level::worldspace(LEVEL);
    let mut app = App::new();
    app.insert_resource(WorldWeatherMap::new(raster))
        .init_resource::<sf_weather_bevy::WeatherSite>()
        .init_resource::<sf_terrain_bevy::TerrainOrigin>()
        .init_resource::<Precip>()
        .add_systems(Update, crate::exterior::weather_site);
    let mut falls = |ws: &WorldspaceId, rainy: bool| {
        app.insert_resource(ActiveWorldspace(Some(ws.clone())));
        if rainy {
            app.insert_resource(crate::exterior::RainyLevel(street.clone()));
        }
        app.update();
        app.world().resource::<Precip>().enabled
    };
    for rainy in [false, true] {
        assert!(falls(&mw_world::ids::exterior(), rainy));
        for name in crate::level::names() {
            let name = name.as_str();
            assert_eq!(falls(&crate::level::worldspace(name), rainy), rainy && name == LEVEL, "{name}");
        }
    }
}

/// The kit's options are the lab's states, on keys Alt+5 to Alt+7.
#[test]
fn the_kit_offers_the_streets_states() {
    use sf_scenekit_bevy::sf_scenekit::Row;
    let kit = crate::level::kit::find(LEVEL).expect("parses").expect("the street has a kit");
    let options = |id: &str| kit.rows().find_map(|r| if let Row::Choice { id: i, options, .. } = r { (i == id).then(|| options.clone()) } else { None }).expect("a choice");
    assert_eq!(options("weather"), WEATHERS.map(|(n, _)| n.to_owned()));
    assert_eq!(options("hour"), HOURS.map(|(n, _)| n.to_owned()));
    assert_eq!(kit.quick_keys().iter().map(|(k, _)| k.digit()).collect::<Vec<_>>(), [5, 6, 7]);
}
