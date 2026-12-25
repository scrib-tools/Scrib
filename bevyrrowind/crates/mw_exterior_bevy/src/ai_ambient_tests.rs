//! `AI27d3`: the storm and rain shares from Morrowind's own presets over a forced transition (a
//! clear region forced to ash storm, blizzard, rain and snow at 10:00, one game hour of
//! transition), the keys they turn on, and the reader in a headless app: the storm turns on
//! half-way through and ends at the clock's hour while the site is empty (indoors); night by the
//! calendar's hour.

use std::collections::BTreeSet;
use std::sync::Arc;

use bevy::prelude::*;
use mw_actors::held::DayCycle;
use mw_ai::MorrowindAmbientRules;
use mw_weather::{MwWeather, WeatherType, climate_id};
use sf_ai::{AmbientConfig, AmbientInput, AmbientKeys};
use sf_ai_bevy::AiAmbient;
use sf_calendar::{Calendar, CalendarView};
use sf_records::{RecordDb, RecordId};
use sf_sky_bevy::{GameClock, GameInstant};
use sf_weather_bevy::sf_weather::{Override, WeatherBook, WeatherState};
use sf_weather_bevy::{WeatherRecords, WeatherSite, WorldWeather};
use tes3::esp::{Region, WeatherChances};

use super::{AmbientPresets, AmbientReader, hour_of, night_edges, read_ambient, shares};

const ISLES: &str = "Ascadian Isles Region";
const START_H: f64 = 10.0;
const UNTIL_H: f64 = 20.0;

fn book() -> WeatherBook {
    let mut db = RecordDb::new();
    db.register::<Region>("REGN").unwrap();
    let esm = db.add_source("Test.esm", &[]);
    let chances = WeatherChances { clear: 100, ..WeatherChances::default() };
    let isles = Region { id: ISLES.to_owned(), name: ISLES.to_owned(), weather_chances: chances, ..Region::default() };
    db.define(esm, RecordId::new(ISLES), isles).unwrap();
    let w = MwWeather::build(&db, None);
    WeatherBook::new(w.presets, w.climates, w.precip_kinds)
}

/// The clear region forced to `to` at 10:00 for one hour of transition, back at 20:00.
fn forced(to: WeatherType) -> WeatherState {
    let force = Override::Force {
        climate: climate_id(ISLES),
        preset: to.preset_id(),
        start: START_H,
        transition_hours: Some(1.0),
        until: Some(UNTIL_H),
    };
    WeatherState { seed: 7, overrides: vec![force] }
}

/// (hours, storm, rain) every 3 game minutes from 09:00 to 12:00.
fn sweep(book: &WeatherBook, state: &WeatherState) -> Vec<(f64, f32, f32)> {
    let climates = [(book.climate(&climate_id(ISLES)).unwrap(), 1.0)];
    let presets = AmbientPresets::of(book);
    (0..=60)
        .map(|i| {
            let h = 9.0 + f64::from(i) * 0.05;
            let (s, r) = shares(book, state, &climates, h, &presets);
            (h, s, r)
        })
        .collect()
}

#[test]
fn presets_are_found_and_night_follows_the_torches() {
    let p = AmbientPresets::of(&book());
    assert_eq!((p.storm.len(), p.rain.len()), (3, 2), "Ashstorm, Blight, Blizzard; Rain, Thunderstorm");
    let n = night_edges(DayCycle::default());
    assert_eq!((n.dusk_h, n.dawn_h), (19.0, 6.0));
    let cal = CalendarView::new(&Calendar::default()).unwrap();
    let at = |h: u64, m: u64| GameInstant(((h * 60) + m) * 60_000);
    assert!((hour_of(&cal, at(19, 30)) - 19.5).abs() < 1e-4);
    assert!((hour_of(&cal, at(24 + 5, 0)) - 5.0).abs() < 1e-4, "the next day");
}

#[test]
fn an_ash_storm_transition_turns_the_storm_key_on_half_way_and_snow_never() {
    let book = book();
    let cfg = AmbientConfig::default();
    for (to, storm, rain) in [
        (WeatherType::Ashstorm, true, false),
        (WeatherType::Blizzard, true, false),
        (WeatherType::Rain, false, true),
        (WeatherType::Snow, false, false),
    ] {
        let rows = sweep(&book, &forced(to));
        let mut keys: Option<AmbientKeys> = None;
        let mut on_at = None;
        let mut prev_share = 0.0f32;
        for &(h, s, r) in &rows {
            let (share, other) = if rain { (r, s) } else { (s, r) };
            assert!(other.abs() < 1e-9, "{to:?} {h}: only its own key's presets: {other}");
            if h < START_H {
                assert!(share.abs() < 1e-9, "{to:?} before the change: {share}");
            }
            assert!(share + 1e-6 >= prev_share, "{to:?} {h}: the share only rises through the change");
            let input = AmbientInput { storm: s, rain: r, hour: 13.0 };
            let next = keys.map_or_else(|| AmbientKeys::first(input, &cfg, &night_edges(DayCycle::default())), |k| {
                k.update(input, &cfg, &night_edges(DayCycle::default()))
            });
            let key = if rain { next.rain } else { next.storm };
            if key && on_at.is_none() {
                on_at = Some((h, share, prev_share));
            }
            assert!(!next.storm || storm, "{to:?} {h}: no storm");
            assert!(!next.rain || rain, "{to:?} {h}: no rain");
            keys = Some(next);
            prev_share = share;
        }
        if storm || rain {
            let (h, share, before) = on_at.unwrap_or_else(|| panic!("{to:?}: the key turned on"));
            let on = if rain { cfg.rain_on } else { cfg.storm_on };
            assert!(share >= on && before < on, "{to:?}: on at {h} with {share} (was {before}, threshold {on})");
            assert!((START_H..=START_H + 1.0).contains(&h), "{to:?}: inside the transition, {h}");
            assert!((rows.last().unwrap().1.max(rows.last().unwrap().2) - 1.0).abs() < 1e-6, "{to:?}: all in after it");
        } else {
            assert!(on_at.is_none(), "{to:?}: plain snow is neither");
            assert!(rows.iter().all(|&(_, s, r)| s.abs() < 1e-9 && r.abs() < 1e-9));
        }
    }
}

fn clock_at(app: &mut App, hours: f64) {
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "test hours")]
    let ms = (hours * 3_600_000.0).round() as u64;
    app.world_mut().resource_mut::<GameClock>().now = GameInstant(ms);
    app.update();
}

fn keys(app: &App) -> AmbientKeys {
    app.world().resource::<AiAmbient>().keys().expect("a reading")
}

#[test]
fn the_reader_keeps_evaluating_the_last_site_indoors() {
    let book = book();
    let climate = book.climate(&climate_id(ISLES)).unwrap();
    let mut app = App::new();
    let cal = CalendarView::new(&Calendar::default()).unwrap();
    let rules = MorrowindAmbientRules::new(night_edges(DayCycle::default()), BTreeSet::default());
    app.insert_resource(GameClock::new(GameInstant(9 * 3_600_000), 0.0))
        .insert_resource(WeatherRecords(Arc::new(book)))
        .insert_resource(WorldWeather(forced(WeatherType::Ashstorm)))
        .insert_resource(WeatherSite { climates: [(climate, 1.0)].into_iter().collect(), altitude: 0.0 })
        .insert_resource(AiAmbient::new(rules, cal))
        .init_resource::<AmbientReader>()
        .add_systems(Update, read_ambient);
    clock_at(&mut app, 9.0);
    assert!(!keys(&app).storm && !keys(&app).night, "09:00 clear, day");

    // The player goes inside: the camera's site is emptied (the reader keeps its own copy).
    app.world_mut().resource_mut::<WeatherSite>().climates.clear();
    // A sample inside the change (the ash fades in late in its hour): the share read indoors.
    let mid_h = {
        let records = app.world().resource::<WeatherRecords>().0.clone();
        let state = app.world().resource::<WorldWeather>().0.clone();
        sweep(&records, &state).into_iter().find(|&(_, s, _)| s > 0.0 && s < 1.0).expect("a mid sample").0
    };
    clock_at(&mut app, mid_h);
    let mid = app.world().resource::<AmbientReader>().last.0;
    assert!(mid > 0.0 && mid < 1.0, "inside the change at {mid_h}: {mid}");
    clock_at(&mut app, 12.0);
    assert!(keys(&app).storm, "12:00 the storm, read indoors");
    let (s, r) = app.world().resource::<AmbientReader>().last;
    assert!((s - 1.0).abs() < 1e-6 && r.abs() < 1e-9, "({s}, {r})");
    // Back to the clear draw at 20:00; by 23:00 the storm is over, still indoors, and it is night.
    clock_at(&mut app, 23.0);
    let k = keys(&app);
    assert!(!k.storm && k.night, "23:00 clear and night: {k:?}");
}

/// AIX-3b: a town with a lamplighter and two street lamps; the rounds file read through the VFS lists one lamp,
/// a reload of the file (`DataChanged`) lists both and the rebuilt `AiAmbient` has the lamplighter light both, a
/// placed round (the AI lab's) kept; a reload whose file does not parse keeps the last good rounds.
#[test]
fn a_lamp_rounds_reload_rebuilds_the_town_round_and_a_bad_file_keeps_the_old() {
    use mw_boot_bevy::hot_reload::DataChanged;
    use sf_vfs::{MemSource, Vfs};
    use tes3::esp::{AiPackage, AiWanderPackage, Cell, CellData, CellFlags, Light, Npc, Reference};

    const FILE: &str = "Town.esm";
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source(FILE, &[]);
    for lamp in ["t_lamp_a", "t_lamp_b"] {
        db.define(src, RecordId::new(lamp), Light { id: lamp.into(), ..Light::default() }).unwrap();
    }
    let wander = AiPackage::Wander(AiWanderPackage { distance: 512, ..AiWanderPackage::default() });
    db.define(src, RecordId::new("t_lighter"), Npc { id: "t_lighter".into(), ai_packages: vec![wander], ..Npc::default() }).unwrap();
    let refs = [(1, "t_lamp_a"), (2, "t_lamp_b"), (3, "t_lighter")]
        .map(|(i, id)| ((src.0, i), Reference { refr_index: i, id: id.into(), ..Reference::default() }));
    let cell = Cell { name: "Town".into(), data: CellData { flags: CellFlags::empty(), grid: (0, 0) }, references: refs.into_iter().collect(), ..Cell::default() };
    db.define(src, RecordId::new("cell:Town"), cell).unwrap();
    let db = Arc::new(db);
    let placement = |i: u32| mw_world::ids::placement_id(FILE, i);
    let lighter = sf_ai::ActorKey(placement(3).0);

    let vfs = |text: &str| Arc::new(Vfs::builder().mount(MemSource::new("t").with(mw_ai::lamp_rounds::PATH, text.to_owned())).build());
    let rounds = |lamps: &str| format!(r#"(towns: [(town: "Town", lamplighter: "t_lighter", lamps: [{lamps}])])"#);
    let mut app = App::new();
    super::add(&mut app, &db, Some(&vfs(&rounds(r#""t_lamp_a""#))));
    app.insert_resource(super::AmbientDb(db.clone()));
    let round = |app: &App, who: sf_ai::ActorKey| app.world().resource::<AiAmbient>().rules().lamp_round(who).to_vec();
    assert_eq!(round(&app, lighter), vec![placement(1)], "the file from the VFS");

    let lab = (sf_ai::ActorKey(99), vec![sf_world::PlacementId(5)]);
    let mut build = app.world().resource::<super::AmbientBuild>().clone();
    build.placed_rounds.push(lab.clone());
    app.insert_resource(build.ambient()).insert_resource(build);

    let changed = |app: &mut App, text: &str| {
        let files = vec![mw_ai::lamp_rounds::PATH.to_owned()];
        app.world_mut().write_message(DataChanged { files, vfs: vfs(text) });
        app.update();
    };
    changed(&mut app, &rounds(r#""t_lamp_a", "t_lamp_b""#));
    assert_eq!(round(&app, lighter), vec![placement(1), placement(2)], "the edited file, live");
    assert_eq!(round(&app, lab.0), lab.1, "the placed round is kept");

    changed(&mut app, "(towns: [(town: \"Town\"");
    assert_eq!(round(&app, lighter), vec![placement(1), placement(2)], "a file that does not parse keeps the last rounds");
}

/// `AI27g`: the free-time rules register `mw.rules.ai.lamps_dark_by_day`, on by default (Modern: street lamps dark by
/// day); an override through the store rebuilds `AiAmbient` with it at the next update, a placed round (the AI lab's)
/// kept, and back on again.
#[test]
fn the_dark_by_day_switch_is_on_by_default_and_an_override_rebuilds_the_rules() {
    use sf_tunables_bevy::{Tunables, Value};
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let mut app = App::new();
    super::add(&mut app, &db, None);
    let dark = |app: &App| app.world().resource::<AiAmbient>().rules().lamps_dark_by_day();
    assert!(dark(&app), "on by default");
    let lab = (sf_ai::ActorKey(99), vec![sf_world::PlacementId(5)]);
    let mut build = app.world().resource::<super::AmbientBuild>().clone();
    build.placed_rounds.push(lab.clone());
    app.insert_resource(build.ambient()).insert_resource(build);

    let id = app.world().resource::<super::DarkByDaySwitch>().0;
    app.world_mut().resource_mut::<Tunables>().set(id.into(), Value::Bool(false)).unwrap();
    app.update();
    assert!(!dark(&app), "the override reaches the rules");
    assert_eq!(app.world().resource::<AiAmbient>().rules().lamp_round(lab.0), &lab.1[..], "the placed round is kept");
    app.world_mut().resource_mut::<Tunables>().set(id.into(), Value::Bool(true)).unwrap();
    app.update();
    assert!(dark(&app), "and back on");
}

/// BG-83: a modded `Morrowind.ini` day (`Sunrise Time=5`, `Sunset Time=21`) reaches the free time's night
/// edges through the app's `HeldDayCycle` (the torches' rule reads the same resource), and a rebuild of the
/// rules (`AmbientBuild::ambient`) keeps it; without the resource, vanilla's.
#[test]
fn the_ini_day_cycle_moves_the_lamp_and_torch_night() {
    use mw_actors_bevy::held::HeldDayCycle;
    let ini = mw_install::MorrowindIni::parse(b"[Weather]\nSunrise Time=5\nSunset Time=21\n");
    let cycle = super::day_cycle(mw_weather::ambient::day_times(Some(&ini)));
    assert_eq!(cycle, DayCycle { sunrise: 5.0, night_start: 23.0 });
    assert_eq!(super::day_cycle(mw_weather::ambient::day_times(None)), DayCycle::default(), "no ini: vanilla");

    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let night = |app: &App| {
        let n = app.world().resource::<AiAmbient>().rules().night();
        (n.dusk_h, n.dawn_h)
    };
    let mut vanilla = App::new();
    super::add(&mut vanilla, &db, None);
    assert_eq!(night(&vanilla), (19.0, 6.0), "no day cycle: vanilla");

    let mut app = App::new();
    app.insert_resource(HeldDayCycle(cycle));
    super::add(&mut app, &db, None);
    assert_eq!(night(&app), (22.0, 5.0), "the ini's night, an hour early as the torches'");
    assert!(!mw_actors::held::exterior_dark(21.5, cycle) && mw_actors::held::exterior_dark(22.5, cycle), "torches: same hour");
    let build = app.world().resource::<super::AmbientBuild>().clone();
    app.insert_resource(build.ambient());
    assert_eq!(night(&app), (22.0, 5.0), "a rebuild keeps it");
}

/// A shower that drifts over the player (weather that travels) is rain for the people there too, indoors as well, and none
/// once it has passed on.
#[test]
fn a_shower_that_passes_over_is_rain_for_the_people() {
    use bevy::math::DVec2;
    use sf_weather_bevy::WorldWeatherMap;
    use sf_weather_bevy::sf_weather::{ClimateRaster, MainWeather, MovingRecords, PatchKind};
    let mut db = RecordDb::new();
    db.register::<Region>("REGN").unwrap();
    let esm = db.add_source("Test.esm", &[]);
    let chances = WeatherChances { clear: 80, rain: 20, ..WeatherChances::default() };
    db.define(esm, RecordId::new(ISLES), Region { id: ISLES.to_owned(), name: ISLES.to_owned(), weather_chances: chances, ..Region::default() }).unwrap();
    let w = MwWeather::build(&db, None);
    let mut book = WeatherBook::new(w.presets, w.climates, w.precip_kinds);
    let shower = PatchKind { preset: WeatherType::Rain.preset_id(), under: Some(WeatherType::Clear.preset_id()), ..PatchKind::default() };
    book.set_moving_records(MovingRecords::new([(RecordId::new("sky"), MainWeather::default())], [], [(RecordId::new("shower"), shower)]));
    let climate = book.climate(&climate_id(ISLES)).unwrap();
    let raster = ClimateRaster::new(DVec2::ZERO, 1000.0, 16, 16, &[Some(climate); 256], 256.0).unwrap();
    assert!(book.set_moving(Some(&raster)));
    let state = WeatherState::new(7);
    // A shower with nothing else over its place at its height, and an hour of the next days when none is there.
    let over = |p: DVec2, t: f64| state.site_under_patches(&book, &[(climate, 1.0)], p, t).len() > 1;
    let shower = state.patches_between(&book, 48.0, 2000.0).into_iter().find(|e| e.birth() > 48.0).expect("a shower");
    let dry = (0..200).map(|i| shower.death() + f64::from(i)).find(|t| !over(shower.target, *t)).expect("a dry hour");
    let mut map = WorldWeatherMap::new(raster);
    map.camera = Some(shower.target);

    let mut app = App::new();
    let rules = MorrowindAmbientRules::new(night_edges(DayCycle::default()), BTreeSet::default());
    app.insert_resource(GameClock::new(GameInstant(0), 0.0))
        .insert_resource(WeatherRecords(Arc::new(book.clone())))
        .insert_resource(WorldWeather(state.clone()))
        .insert_resource(WeatherSite { climates: [(climate, 1.0)].into_iter().collect(), altitude: 0.0 })
        .insert_resource(map)
        .insert_resource(AiAmbient::new(rules, CalendarView::new(&Calendar::default()).unwrap()))
        .init_resource::<AmbientReader>()
        .insert_resource(mw_rpg_bevy::dialogue::Rpg::new(Arc::new(db)).unwrap())
        .add_systems(Update, (read_ambient, super::tell_the_talk).chain());
    let told = |app: &App| app.world().resource::<mw_rpg_bevy::dialogue::Rpg>().outside().clone();
    let (rain, clear) = (Some(WeatherType::Rain.preset_id()), Some(WeatherType::Clear.preset_id()));
    clock_at(&mut app, shower.birth() - 0.01);
    app.world_mut().resource_mut::<WeatherSite>().climates.clear();
    clock_at(&mut app, shower.mid);
    assert!(keys(&app).rain && !keys(&app).storm, "{:?}", app.world().resource::<AmbientReader>().last);
    assert_eq!((told(&app).weather, told(&app).raining), (rain, true), "people speak of the shower");
    clock_at(&mut app, dry);
    assert_eq!((told(&app).weather, told(&app).raining), (clear, false));
    assert!(!keys(&app).rain, "{:?}", app.world().resource::<AmbientReader>().last);
}
