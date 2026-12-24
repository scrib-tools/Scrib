use std::sync::Arc;

use bevy_ecs::change_detection::Tick;
use bevy_ecs::schedule::{IntoSystemSet, Schedules, SystemSet};
use bevy_time::TimePlugin;
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_weather::{ClimateDrawing, WeatherBook, WeatherState};
use sf_weather_bevy::WeatherPlugin;

use super::*;

/// The page's made-up island.
#[derive(serde::Deserialize)]
struct Island {
    seed: u64,
    land: ClimateDrawing,
}

/// A frame loop over the island, its weather travelling; the panel as it starts: off.
fn app() -> App {
    let here = concat!(env!("CARGO_MANIFEST_DIR"), "/../sf_weather/examples/weather_page/");
    let read = |file: &str| std::fs::read_to_string(format!("{here}{file}")).unwrap();
    let island: Island = ron::from_str(&read("island.ron")).unwrap();
    let mut db = RecordDb::new();
    sf_weather::register_kinds(&mut db).unwrap();
    let source = db.add_source("island", &[]);
    assert!(apply_record_file(&mut db, source, &read("records.ron"), RecordFormat::Ron).unwrap().errors.is_empty());
    let book = WeatherBook::from_db(&db);
    let mut map = WorldWeatherMap::new(island.land.raster(&book).unwrap());
    let (min, max) = map.map.raster().bounds();
    let middle = 0.5 * (min + max);
    map.camera = Some(middle);
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin))
        .init_resource::<Assets<Image>>()
        .init_resource::<SkyConfig>()
        .insert_resource(GameClock::at(3.0, 12.0, 24 * 3_600_000))
        .add_plugins((WeatherPlugin { book: Arc::new(book), state: WeatherState::new(island.seed) }, WeatherMapPlugin))
        .insert_resource(WeatherMapHost { places: vec![("Midtown".to_owned(), middle), ("Nowhere".to_owned(), max * 9.0)], ..WeatherMapHost::default() })
        .insert_resource(map);
    set(&mut app, "weather.moving", "true");
    app
}

fn set(app: &mut App, name: &str, value: &str) {
    app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    for _ in 0..3 {
        app.update();
    }
}

fn texts(app: &mut App) -> Vec<String> {
    app.world_mut().query::<&Text>().iter(app.world()).map(|t| t.0.clone()).collect()
}

fn pixels(app: &App) -> Vec<u8> {
    let panel = app.world().resource::<Panel>();
    app.world().resource::<Assets<Image>>().get(&panel.image).unwrap().data.clone().unwrap()
}

/// Whether two pictures are the same, without printing them.
fn same(a: &[u8], b: &[u8]) -> bool {
    a == b
}

fn last_run<M>(app: &App, system: impl IntoSystemSet<M>) -> Tick {
    let schedule = app.world().resource::<Schedules>().get(Update).unwrap();
    let keys = schedule.graph().systems_in_set(system.into_system_set().intern()).unwrap();
    let mut systems = schedule.systems().unwrap();
    systems.find(|(key, _)| keys.contains(key)).unwrap().1.get_last_run()
}

/// Closed it costs nothing: no node, no picture, neither system runs. The switch opens it, and closing takes all of it away.
#[test]
fn closed_there_is_nothing_and_the_switch_opens_and_closes_it() {
    let mut app = app();
    let idle = |app: &mut App| {
        let before = (last_run(app, paint), last_run(app, close));
        for _ in 0..10 {
            app.world_mut().resource_mut::<GameClock>().skip(60_000);
            app.update();
        }
        assert_eq!((last_run(app, paint), last_run(app, close)), before, "closed, yet a system ran");
        assert!(!app.world().contains_resource::<Panel>());
        assert!(texts(app).is_empty() && app.world().resource::<Assets<Image>>().is_empty());
    };
    idle(&mut app);
    set(&mut app, "weather.map.enabled", "true");
    let said = texts(&mut app);
    assert!(said.iter().any(|t| t == "Midtown") && !said.iter().any(|t| t == "Nowhere"), "{said:?}");
    assert_eq!(app.world().resource::<Assets<Image>>().len(), 1);
    set(&mut app, "weather.map.enabled", "false");
    idle(&mut app);
}

/// A picture only when it is due: none while the clock stands, one when it went on and the interval is over.
#[test]
fn it_paints_when_the_clock_went_on_and_not_while_it_stands() {
    let mut app = app();
    set(&mut app, "weather.map.interval_s", "0");
    set(&mut app, "weather.map.enabled", "true");
    let shown = |app: &App| app.world().resource::<Panel>().shown.map(|m| m.now);
    let marked = |app: &mut App| app.world_mut().resource_mut::<Panel>().since_s = 7.0;
    let first = pixels(&app);
    marked(&mut app);
    app.update();
    assert!(app.world().resource::<Panel>().since_s >= 7.0, "the clock stands: no new picture");
    app.world_mut().resource_mut::<GameClock>().skip(8 * 3_600_000);
    app.update();
    assert!((shown(&app).unwrap() - app.world().resource::<GameClock>().now.hours()).abs() < 1e-9);
    assert!(!same(&pixels(&app), &first), "eight hours later the weather has moved");
    // With a second between two pictures, a frame right after one brings none.
    set(&mut app, "weather.map.interval_s", "10");
    let before = shown(&app);
    app.world_mut().resource_mut::<GameClock>().skip(3_600_000);
    app.update();
    assert_eq!(shown(&app), before);
}

/// The hours ahead change picture and words at once: they are those of the same place when the clock gets there.
#[test]
fn hours_ahead_show_what_the_clock_comes_to() {
    let mut app = app();
    set(&mut app, "weather.map.enabled", "true");
    let now = pixels(&app);
    set(&mut app, "weather.map.ahead_h", "9");
    let ahead = pixels(&app);
    assert!(!same(&ahead, &now), "another moment, another picture");
    assert!(texts(&mut app).iter().any(|t| t.starts_with("21:00 (in 9 h)  main weather: ")), "{:?}", texts(&mut app));
    app.world_mut().resource_mut::<GameClock>().skip(9 * 3_600_000);
    set(&mut app, "weather.map.ahead_h", "0");
    assert!(same(&pixels(&app), &ahead), "the forecast was the weather that came");
}

/// What the panel says is coming comes: at the hour it names, that weather begins to lie over the player.
#[test]
fn the_next_weather_it_names_arrives() {
    let mut app = app();
    set(&mut app, "weather.map.next_h", "240");
    set(&mut app, "weather.map.enabled", "true");
    let said = texts(&mut app).into_iter().find_map(|t| Some(t.split_once("\nnext: ")?.1.to_owned())).expect("a line on what is next");
    let (what, hours) = said.split(", ").next().unwrap().split_once(" in ").unwrap();
    let hours: f64 = hours.trim_end_matches(" h").parse().unwrap();
    // The name is there within the hour (a cover of 2 % is where it begins), and was not before.
    app.world_mut().resource_mut::<GameClock>().skip(hours_ms(hours + 0.5));
    set(&mut app, "weather.map.ahead_h", "0.1");
    let over = texts(&mut app).into_iter().find_map(|t| Some(t.split_once("over you: ")?.1.lines().next()?.to_owned())).unwrap();
    assert!(over.contains(what), "{what} was to come in {hours} h: {over}");
}

/// Without travelling weather it still draws the regions' own, and says so; another world gets a panel of its own.
#[test]
fn it_follows_the_switch_and_the_world() {
    let mut app = app();
    set(&mut app, "weather.map.enabled", "true");
    set(&mut app, "weather.moving", "false");
    assert!(texts(&mut app).iter().any(|t| t.contains("nothing travels")));
    let root = app.world().resource::<Panel>().root;
    let book = Arc::clone(&app.world().resource::<WeatherRecords>().0);
    let land = app.world().resource::<WorldWeatherMap>().climates()[0];
    let other = sf_weather::ClimateRaster::new(DVec2::ZERO, 500.0, 6, 3, &[Some(land); 18], sf_weather::BORDER_BAND_M).unwrap();
    assert!(book.climate_count() > 0);
    app.insert_resource(WorldWeatherMap::new(other));
    for _ in 0..3 {
        app.update();
    }
    let panel = app.world().resource::<Panel>();
    assert!(panel.root != root && panel.picture.size() == [320, 160], "{:?}", panel.picture.size());
    assert_eq!(app.world().resource::<Assets<Image>>().len(), 1);
}

/// Every tunable here reaches the panel's settings.
#[test]
fn the_tunables_reach_the_settings() {
    let mut app = app();
    for (name, value) in [("weather.map.ahead_h", "5"), ("weather.map.next_h", "12"), ("weather.map.height_vh", "30"), ("weather.map.interval_s", "2"), ("weather.map.enabled", "true")] {
        set(&mut app, name, value);
    }
    assert_eq!(*app.world().resource::<WeatherMapSettings>(), WeatherMapSettings { enabled: true, ahead_h: 5.0, next_h: 12.0, height_vh: 30.0, interval_s: 2.0 });
    let frame = app.world().resource::<Panel>().frame;
    set(&mut app, "weather.map.height_vh", "60");
    assert_eq!(app.world().get::<Node>(frame).unwrap().height, Val::Vh(60.0));
}
