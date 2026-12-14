//! The cloud lab (`levels/cloud-lab.ron`, test-levels.md "Cloud lab"; weather/clouds.md CL-1..CL-7, visual checks WE-20
//! and WE-22): an 8 km plate with marker towers under the live clouds, and one panel (`levels/cloud-lab.kit.ron`), no lab
//! keys (CONTRIBUTING: test scenes are driven from a panel).
//!
//! - **Weather** is a choice row whose options come from the loaded weather book ([`KitAppExt::kit_options`], so a new weather
//!   is a new button): picking one forces it on every climate at once, releases the deck pin and the wind pin (the weather
//!   brings its own deck and wind), and the Deck sliders then show that live deck. The last button is cloudscape's own deck at
//!   real scale (the web demo's, no wind), the only pinned preset.
//! - **An edit** of a Deck slider pins a copy of the live deck with that one value changed
//!   ([`WeatherOverrides::clouds`], [`WeatherOverrides::cloud_wind_mps`]); "Back to the preset" releases both and peels the
//!   Look sliders (`sky.clouds.*` at the `Console` layer, never saved).
//! - **Switches** are rows: old / new clouds (`sky.clouds.noise.v2`), sky shafts (`sky.sun_vis.sky`), the hour.
//! - One line on screen says which clouds and which weather and genus are live, and whether a value is edited.
//! - Rain and snow: no precipitation shows in this lab; the level sets no surface weather, so only the clouds are tested.

use bevy::prelude::*;
use sf_atmos_bevy::sf_atmos::{CloudPreset, CloudWeather};
use sf_atmos_bevy::{v2_bound, CloudImages, CloudNoise2, Noise2State, SunVisibility};
use sf_records::RecordId;
use sf_scenekit_bevy::sf_scenekit::KitValue;
use sf_scenekit_bevy::{ActiveKit, KitAppExt};
use sf_sky_bevy::sf_ids::clock::MS_PER_HOUR;
use sf_sky_bevy::GameClock;
use sf_weather_bevy::{CurrentWeather, WeatherOverrides, WeatherRecords, WorldWeather, WorldWeatherMap};

/// The level this module drives.
pub const LEVEL: &str = "cloud-lab";

/// The lab opens on this weather.
const START: mw_weather::WeatherType = mw_weather::WeatherType::Cloudy;

/// The kit's weather choice and its option provider.
const WEATHER: &str = "lab-weather";
const WEATHERS: &str = "lab-weathers";

/// cloudscape's default deck (index.html SCHEMA: coverage 0.51, type 1 = cumulus, base 1.5 km, thickness 2.9 km; its density
/// 0.19 is `sky.clouds.extinction_per_m`), unscaled: the web demo's like-for-like comparison.
fn cloudscape_deck() -> CloudWeather {
    CloudWeather { coverage: 0.51, cloud_type: 1.0, density: 1.0, wetness: 0.0, base: 1_500.0, thickness: 2_900.0, ..CloudWeather::preset(CloudPreset::Cumulus) }
}

/// What the lab shows.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Pick {
    /// Nothing picked yet.
    None,
    /// A weather of the book (its preset record).
    Weather(RecordId),
    /// cloudscape's own deck, pinned.
    Cloudscape,
}

/// One Deck slider: its action, and how it reads and writes the deck.
struct DeckRow {
    action: &'static str,
    get: fn(&CloudWeather) -> f32,
    set: fn(&mut CloudWeather, f32),
}

/// The Deck section's rows (the wind is separate: it is not part of the deck).
const DECK: [DeckRow; 4] = [
    DeckRow { action: "lab-coverage", get: |d| d.coverage, set: |d, v| d.coverage = v },
    DeckRow { action: "lab-type", get: |d| d.cloud_type, set: |d, v| d.cloud_type = v },
    DeckRow { action: "lab-base", get: |d| d.base, set: |d, v| d.base = v },
    DeckRow { action: "lab-thickness", get: |d| d.thickness, set: |d, v| d.thickness = v },
];

/// Every action the kit names (the lab's test checks the kit binds exactly these).
pub const ACTIONS: [&str; 9] =
    [WEATHER, "lab-restore", "lab-live", "lab-hour", "lab-coverage", "lab-type", "lab-base", "lab-thickness", "lab-wind"];

#[derive(Component)]
struct LabLine;

/// What is picked, and what the line last showed.
#[derive(Resource)]
struct CloudLab {
    pick: Pick,
    started: bool,
    shown: Option<(bool, bool, String, bool)>,
}

pub fn add(app: &mut App) {
    app.insert_resource(CloudLab { pick: Pick::None, started: false, shown: None })
        .add_systems(Startup, spawn_line)
        .add_systems(Update, (start, line).chain());
    register(app);
}

/// The kit's actions and its option provider.
fn register(app: &mut App) {
    app.kit_options(WEATHERS, weather_options)
        .kit_value(WEATHER, |world| {
            let n = presets(world).len();
            match &world.get_resource::<CloudLab>()?.pick {
                Pick::Weather(id) => presets(world).iter().position(|(p, _)| p == id).map(KitValue::Index),
                Pick::Cloudscape => Some(KitValue::Index(n)),
                Pick::None => None,
            }
        })
        .kit_action(WEATHER, |world, value| match value {
            Some(KitValue::Index(i)) => pick(world, i),
            _ => "pick a weather".to_owned(),
        })
        .kit_action("lab-restore", |world, _| restore(world))
        .kit_value("lab-live", |world| Some(KitValue::Text(live_text(world))))
        .kit_action("lab-hour", |world, value| {
            let Some(KitValue::Float(h)) = value else { return String::new() };
            let Some(mut clock) = world.get_resource_mut::<GameClock>() else { return "no clock in this run".to_owned() };
            let day = 24 * MS_PER_HOUR;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
            let at = (h.clamp(0.0, 24.0) * MS_PER_HOUR as f64) as u64;
            clock.now.0 = clock.now.0 / day * day + at;
            format!("hour {h:.2}")
        })
        .kit_value("lab-hour", |world| Some(KitValue::Float(world.get_resource::<GameClock>()?.now.hours().rem_euclid(24.0))));
    for row in DECK {
        app.kit_value(row.action, move |world| Some(KitValue::Float(f64::from((row.get)(&live_deck(world)?)))))
            .kit_action(row.action, move |world, value| {
                let Some(KitValue::Float(v)) = value else { return String::new() };
                let Some(mut deck) = live_deck(world) else { return "no weather in this run".to_owned() };
                #[allow(clippy::cast_possible_truncation)]
                (row.set)(&mut deck, v as f32);
                if let Some(mut o) = world.get_resource_mut::<WeatherOverrides>() {
                    o.clouds = Some(deck);
                }
                String::new()
            });
    }
    app.kit_value("lab-wind", |world| {
        let o = world.get_resource::<WeatherOverrides>()?;
        let live = world.get_resource::<CurrentWeather>().map_or(0.0, |c| c.frame.clouds.wind.length());
        Some(KitValue::Float(f64::from(o.cloud_wind_mps.unwrap_or(live))))
    })
    .kit_action("lab-wind", |world, value| {
        let Some(KitValue::Float(v)) = value else { return String::new() };
        #[allow(clippy::cast_possible_truncation)]
        if let Some(mut o) = world.get_resource_mut::<WeatherOverrides>() {
            o.cloud_wind_mps = Some(v as f32);
        }
        String::new()
    });
}

/// The deck now: the pinned one, else the live weather's.
fn live_deck(world: &World) -> Option<CloudWeather> {
    let pinned = world.get_resource::<WeatherOverrides>()?.clouds;
    pinned.or_else(|| world.get_resource::<CurrentWeather>().filter(|c| c.valid).map(|c| c.frame.clouds))
}

/// The book's weathers with their genus, in book order.
fn presets(world: &World) -> Vec<(RecordId, Option<RecordId>)> {
    world.get_resource::<WeatherRecords>().map(|r| r.0.preset_genera()).unwrap_or_default()
}

/// One option per weather of the book, then cloudscape's deck.
fn weather_options(world: &World) -> Vec<String> {
    let mut options: Vec<String> = presets(world).iter().map(|(id, _)| weather_name(id)).collect();
    if !options.is_empty() {
        options.push("cloudscape's deck".to_owned());
    }
    options
}

/// Option `i` of [`weather_options`]: that weather forced on every climate now (no transition), the pins released so its own
/// deck and wind show; the last: cloudscape's deck. Returns the toast.
fn pick(world: &mut World, i: usize) -> String {
    let presets = presets(world);
    if i == presets.len() {
        let Some(mut o) = world.get_resource_mut::<WeatherOverrides>() else { return "no weather in this run".to_owned() };
        o.clouds = Some(cloudscape_deck());
        o.cloud_wind_mps = Some(0.0);
        world.resource_mut::<CloudLab>().pick = Pick::Cloudscape;
        return "cloudscape's own deck (no wind)".to_owned();
    }
    let Some((id, genus)) = presets.get(i).cloned() else { return "no such weather".to_owned() };
    match force(world, &id) {
        Ok(()) => {
            world.resource_mut::<CloudLab>().pick = Pick::Weather(id.clone());
            format!("{} ({}/{}): {}", weather_name(&id), i + 1, presets.len(), genus_name(genus.as_ref()))
        }
        Err(why) => why.to_owned(),
    }
}

/// `id` on every climate at once, the cloud and wind pins released.
fn force(world: &mut World, id: &RecordId) -> Result<(), &'static str> {
    let records = world.get_resource::<WeatherRecords>().map(|r| r.0.clone()).ok_or("no weather in this run")?;
    let clock = world.get_resource::<GameClock>().map(|c| c.now.hours()).ok_or("no clock in this run")?;
    let climates = world.get_resource::<WorldWeatherMap>().map(|m| m.climates().to_vec()).ok_or("no weather in this run")?;
    let mut weather = world.get_resource_mut::<WorldWeather>().ok_or("no weather in this run")?;
    mw_environment_bevy::weather::force_live(&records, &mut weather.0, &climates, Some(id), clock, Some(0.0));
    if let Some(mut o) = world.get_resource_mut::<WeatherOverrides>() {
        o.clouds = None;
        o.cloud_wind_mps = None;
    }
    Ok(())
}

/// "Back to the preset": the picked weather's own deck and wind (or cloudscape's), the Look sliders peeled.
fn restore(world: &mut World) -> String {
    let again = world.resource::<CloudLab>().pick.clone();
    let look = world.get_resource::<ActiveKit>().and_then(|k| k.kit.sections.iter().position(|s| s.name == "Look"));
    if let Some(section) = look {
        sf_scenekit_bevy::reset_section(world, section);
    }
    match again {
        Pick::Weather(id) => {
            if let Err(why) = force(world, &id) {
                return why.to_owned();
            }
            format!("{}: back to its preset", weather_name(&id))
        }
        Pick::Cloudscape => pick(world, presets(world).len()),
        Pick::None => "nothing picked yet".to_owned(),
    }
}

/// The lab's start: Cloudy forced once the weather exists, and the panel open.
fn start(world: &mut World) {
    if world.resource::<CloudLab>().started || world.get_resource::<WorldWeatherMap>().is_none() || world.get_resource::<WeatherRecords>().is_none() {
        return;
    }
    world.resource_mut::<CloudLab>().started = true;
    let id = START.preset_id();
    if let Some(i) = presets(world).iter().position(|(p, _)| *p == id) {
        info!("cloud-lab: {}", pick(world, i));
    } else {
        warn!("cloud-lab: the book has no {id}");
    }
    sf_scenekit_bevy::set_open(world, true);
}

fn weather_name(id: &RecordId) -> String {
    mw_weather::preset_name_of(id).map_or_else(|| id.as_str().to_owned(), str::to_owned)
}

fn genus_name(genus: Option<&RecordId>) -> String {
    genus.map_or_else(|| "no genus (cloud type as generated)".to_owned(), |g| format!("genus {g}"))
}

/// Which weather and genus are live, and whether a value is edited.
fn live_text(world: &World) -> String {
    let (Some(lab), Some(records)) = (world.get_resource::<CloudLab>(), world.get_resource::<WeatherRecords>()) else { return "-".to_owned() };
    match &lab.pick {
        Pick::Weather(id) => {
            let genus = records.0.preset_genera().into_iter().find(|(p, _)| p == id).and_then(|(_, g)| g);
            let edited = world.get_resource::<WeatherOverrides>().is_some_and(|o| o.clouds.is_some() || o.cloud_wind_mps.is_some());
            format!("weather {} | {}{}", weather_name(id), genus_name(genus.as_ref()), if edited { " | EDITED" } else { "" })
        }
        Pick::Cloudscape => "cloudscape's own deck".to_owned(),
        Pick::None => "no weather picked".to_owned(),
    }
}

fn spawn_line(mut commands: Commands) {
    commands.spawn((
        LabLine,
        Text::new(""),
        TextFont::from_font_size(15.0),
        TextColor(Color::srgb(0.95, 0.95, 0.85)),
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
        Node { position_type: PositionType::Absolute, bottom: Val::Px(6.0), left: Val::Px(6.0), padding: UiRect::all(Val::Px(6.0)), ..Node::default() },
    ));
}

/// "new" only once the v2 textures are bound (the first switch-on generates them, ~1 s).
fn line(world: &mut World) {
    let wanted = world.get_resource::<CloudNoise2>().is_some_and(|n| n.enabled);
    let bound = match (world.get_resource::<CloudNoise2>(), world.get_resource::<Noise2State>(), world.get_resource::<CloudImages>()) {
        (Some(n), Some(s), Some(i)) => v2_bound(*n, s, i),
        _ => false,
    };
    let sky = world.get_resource::<SunVisibility>().is_some_and(|s| s.enabled && s.sky);
    let what = live_text(world);
    let state = (wanted, bound, what.clone(), sky);
    if world.resource::<CloudLab>().shown.as_ref() == Some(&state) {
        return;
    }
    world.resource_mut::<CloudLab>().shown = Some(state);
    let clouds = match (wanted, bound) {
        (false, _) => "OLD clouds",
        (true, true) => "NEW clouds (cloudscape)",
        (true, false) => "NEW clouds: generating...",
    };
    let shafts = if sky { "sky shafts: ON" } else { "sky shafts: OFF" };
    let mut q = world.query_filtered::<&mut Text, With<LabLine>>();
    for mut t in q.iter_mut(world) {
        t.0 = format!("{clouds} | {what} | {shafts}");
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bevy::prelude::*;
    use sf_atmos_bevy::sf_atmos::{CloudWeather, GenusTable};
    use sf_records::{apply_record_file, RecordDb, RecordFormat, RecordId};
    use sf_scenekit_bevy::sf_scenekit::{Kit, KitValue};
    use sf_scenekit_bevy::{press, ActiveKit, KitActions, KitToast};
    use sf_sky_bevy::GameClock;
    use sf_weather_bevy::sf_weather::WeatherBook;
    use sf_weather_bevy::{CurrentWeather, WeatherOverrides, WeatherRecords, WorldWeather, WorldWeatherMap};

    use super::{cloudscape_deck, pick, register, restore, weather_options, CloudLab, Pick, ACTIONS, WEATHERS};

    /// The shipped weather records (the book's presets and `weather/clouds.ron`) over one test region.
    fn db() -> RecordDb {
        let mut db = RecordDb::new();
        db.register::<tes3::esp::Region>("REGN").unwrap();
        db.register::<tes3::esp::Cell>("CELL").unwrap();
        mw_weather::register_kinds(&mut db).unwrap();
        let esm = db.add_source("Test.esm", &[]);
        db.define(esm, RecordId::new("Test Region"), tes3::esp::Region { id: "Test Region".into(), name: "Test Region".into(), ..Default::default() }).unwrap();
        let cell = tes3::esp::Cell { region: Some("Test Region".into()), data: tes3::esp::CellData { grid: (0, 0), ..Default::default() }, ..Default::default() };
        db.define(esm, RecordId::new("Test Cell"), cell).unwrap();
        let source = mw_weather::MwWeather::build(&db, None).define_into(&mut db, &[esm]).unwrap();
        for file in [mw_weather::EXTRA_PRESET_RECORDS, mw_weather::CLOUD_RECORDS] {
            let applied = apply_record_file(&mut db, source, &mw_base::GAME.text(file), RecordFormat::Ron).unwrap();
            assert!(applied.errors.is_empty(), "{file}: {:?}", applied.errors);
        }
        db
    }

    /// The lab's world: the real book, a world weather, a clock, the pins as an owner's edit leaves them, the real kit.
    fn app(db: &RecordDb) -> App {
        let setup = mw_environment_bevy::weather::WeatherSetup::build(db, bevy::math::DVec3::ZERO, 12.0, None, 7);
        let map = WorldWeatherMap::new(setup.raster().expect("a climate raster"));
        let live = CloudWeather { coverage: 0.42, base: 1_234.0, thickness: 777.0, wind: Vec2::new(6.0, 0.0), ..cloudscape_deck() };
        let mut app = App::new();
        app.insert_resource(GameClock::default())
            .insert_resource(WeatherRecords(setup.book.clone()))
            .insert_resource(WorldWeather(setup.state.clone()))
            .insert_resource(map)
            .insert_resource(WeatherOverrides { clouds: Some(cloudscape_deck()), cloud_wind_mps: Some(0.0), ..WeatherOverrides::default() })
            .insert_resource(CurrentWeather { valid: true, frame: sf_weather_bevy::sf_weather::WeatherFrame { clouds: live, ..Default::default() }, ..Default::default() })
            .insert_resource(CloudLab { pick: Pick::None, started: false, shown: None })
            .init_resource::<KitToast>()
            .insert_resource(ActiveKit { scene: "level-cloud-lab".into(), kit: Kit::parse(&mw_base::GAME.text("levels/cloud-lab.kit.ron")).expect("the lab's kit parses") });
        register(&mut app);
        app
    }

    /// WE-22 reach: the kit binds only what the lab registers (no key is left on it), the panel lists every weather of the
    /// shipped book plus cloudscape's deck, picking one forces it and releases both pins, a Deck slider edits only its own
    /// value of the live deck and "Back to the preset" releases the edit; every weather names a genus from `clouds.ron`.
    #[test]
    fn the_panel_lists_every_weather_and_a_pick_releases_the_pins() {
        let db = db();
        let mut app = app(&db);
        let kit = app.world().resource::<ActiveKit>().kit.clone();
        let known: Vec<&str> = sf_atmos_bevy::TUNABLES.iter().map(|d| d.name()).collect();
        let actions = app.world().resource::<KitActions>().clone();
        kit.check_bindings(|n| known.contains(&n), |a| actions.has(a)).expect("every row binds something that exists");
        kit.check_options(|o| actions.has_options(o)).expect("the weather choice has its provider");
        assert!(kit.quick_keys().is_empty(), "no quick key: the lab is driven from the panel");
        for a in ACTIONS {
            assert!(kit.rows().any(|r| matches!(r.bind(), Ok(sf_scenekit_bevy::sf_scenekit::Bind::Action(x)) if x == a)), "{a} is on a row");
        }
        assert!(kit.rows().any(|r| matches!(r, sf_scenekit_bevy::sf_scenekit::Row::Choice { options_from: Some(o), .. } if o == WEATHERS)));

        let book = app.world().resource::<WeatherRecords>().0.clone();
        let presets = book.preset_genera();
        assert!(presets.len() >= 10, "the lab offers the book's weathers");
        let options = weather_options(app.world());
        assert_eq!(options.len(), presets.len() + 1, "one button per weather, then cloudscape's deck");
        for (id, genus) in &presets {
            assert!(genus.is_some(), "{id} names a genus in clouds.ron");
            assert!(options.contains(&super::weather_name(id)), "{id} has a button");
        }

        // Picking Cloudy (through the kit's press, as a click) releases the deck pin and the wind pin.
        let cloudy = presets.iter().position(|(id, _)| *id == mw_weather::WeatherType::Cloudy.preset_id()).expect("Cloudy in the book");
        press(app.world_mut(), "weather", Some(KitValue::Index(cloudy))).expect("the pick goes through");
        let o = *app.world().resource::<WeatherOverrides>();
        assert_eq!((o.clouds, o.cloud_wind_mps), (None, None), "a weather brings its own deck and its own wind");
        assert_eq!(app.world().resource::<CloudLab>().pick, Pick::Weather(presets[cloudy].0.clone()));

        // The sliders show the live deck; an edit pins a copy with one value changed; wind has its own pin.
        let deck = app.world().resource::<CurrentWeather>().frame.clouds;
        let read = |app: &mut App, row: &str| {
            let r = app.world().resource::<ActiveKit>().kit.row(row).cloned().unwrap();
            sf_scenekit_bevy::current(app.world(), &r)
        };
        assert_eq!(read(&mut app, "coverage"), Some(KitValue::Float(0.42_f32.into())));
        assert_eq!(read(&mut app, "wind"), Some(KitValue::Float(6.0)), "the weather's own wind");
        press(app.world_mut(), "base", Some(KitValue::Float(2_000.0))).unwrap();
        let edited = app.world().resource::<WeatherOverrides>().clouds.expect("an edit pins the deck");
        assert_eq!((edited.base, edited.coverage, edited.thickness), (2_000.0, deck.coverage, deck.thickness), "only the edited value changed");
        assert_eq!(app.world().resource::<WeatherOverrides>().cloud_wind_mps, None, "wind untouched");
        press(app.world_mut(), "wind", Some(KitValue::Float(20.0))).unwrap();
        assert_eq!(app.world().resource::<WeatherOverrides>().cloud_wind_mps, Some(20.0));
        assert!(super::live_text(app.world()).contains("EDITED"));
        press(app.world_mut(), "restore", None).unwrap();
        let o = *app.world().resource::<WeatherOverrides>();
        assert_eq!((o.clouds, o.cloud_wind_mps), (None, None), "back to the preset releases the edits");

        // cloudscape's deck is the one pinned preset.
        let n = presets.len();
        assert!(pick(app.world_mut(), n).contains("cloudscape"));
        assert_eq!(app.world().resource::<WeatherOverrides>().clouds, Some(cloudscape_deck()));
        let _ = restore(app.world_mut());
        assert_eq!(app.world().resource::<WeatherOverrides>().cloud_wind_mps, Some(0.0));
    }

    /// The shipped genera shape the table, and a changed genus record reaches it through a reload.
    #[test]
    fn genus_records_reach_the_table_and_a_reload_swaps_the_book() {
        let mut db = db();
        let book = WeatherBook::from_db(&db);
        assert!(book.warnings.iter().all(|w| !w.contains("genus")), "{:?}", book.warnings);
        assert_ne!(*book.genus_table(), GenusTable::default(), "the shipped genera shape the table");
        let source = db.add_source("owner", &[]);
        let file = "[patch(kind: \"weather.cloud_genus\", id: \"mw_weather/cumulus\", set: { \"erosion\": 2.0 })]";
        let applied = apply_record_file(&mut db, source, file, RecordFormat::Ron).unwrap();
        assert!(applied.errors.is_empty(), "{:?}", applied.errors);
        let changed = WeatherBook::from_db(&db);
        assert_ne!(changed.genus_table(), book.genus_table());
        assert!((changed.genus_table().at(0.75).erosion - 2.0).abs() < 1e-6);
        let mut live = WeatherRecords(Arc::new(book));
        assert!(crate::weather_reload::swap(&mut live, changed));
        assert!((live.0.genus_table().at(0.75).erosion - 2.0).abs() < 1e-6);
    }
}
