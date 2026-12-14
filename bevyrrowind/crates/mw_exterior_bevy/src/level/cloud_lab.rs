//! The cloud lab (`levels/cloud-lab.ron`, test-levels.md "Cloud lab"; weather/clouds.md CL-1..CL-5, visual
//! check WE-20): an 8 km plate with marker towers under the live clouds, and the keys of the owner's
//! old / new comparison.
//!
//! - **N** flips `sky.clouds.noise.v2` (old clouds / the cloudscape port) at the `Console` layer, the same
//!   path as the console's `toggle`.
//! - **1-5** pin a cloud type over the weather (`WeatherOverrides::clouds`, the `--clouds` flag's path):
//!   overcast, stratocumulus, cumulus, fair (small heaps), storm (Morrowind's decks, halved heights);
//!   **6** cloudscape's own default deck at real scale (base 1 500 m, 2 900 m thick, coverage 0.51,
//!   cumulus), the lab's start: the like-for-like comparison with the web demo.
//! - **K** flips `sky.sun_vis.sky` (sky shafts: rays between the clouds toward a low sun; aerial-shadow.md
//!   "Sky shafts") at the `Console` layer, live; K is no game key (`mw_controls_bevy` defaults).
//! - **The slider panel** ([`panel`]): cloudscape's own cloud controls, its wind among them; H hides
//!   it, 0 resets it.
//! - **Alt+7 / Alt+8** (the kit's buttons, `levels/cloud-lab.kit.ron`) step to the next / previous weather of the
//!   weather book (forced on every climate, the pin released): each weather's own deck and cloud genus
//!   (`weather/clouds.ron`, CL-7). The line names the live weather and its genus; a digit pins a deck again.
//! - One line on screen says which clouds are live and which type is pinned, and confirms every key
//!   (owner 2026-11-26: minimal overlay, visible confirmation).

use bevy::prelude::*;
use sf_atmos_bevy::sf_atmos::{CloudPreset, CloudWeather};
use sf_records::RecordId;
use sf_scenekit_bevy::KitAppExt;
use sf_sky_bevy::GameClock;
use sf_atmos_bevy::{v2_bound, CloudImages, CloudNoise2, Noise2State, SunVisibility, NOISE_V2, SUN_VIS_SKY};
use sf_tunables_bevy::{SetBy, SetTunable};
use sf_weather_bevy::{WeatherOverrides, WeatherRecords, WorldWeather, WorldWeatherMap};

mod panel;

/// The level this module drives.
pub const LEVEL: &str = "cloud-lab";

/// Flips the sky shafts (`sky.sun_vis.sky`).
const SKY_SHAFTS_KEY: KeyCode = KeyCode::KeyK;

/// The types on keys 1-5, in key order.
const TYPES: [(KeyCode, CloudPreset); 5] = [
    (KeyCode::Digit1, CloudPreset::Overcast),
    (KeyCode::Digit2, CloudPreset::Stratocumulus),
    (KeyCode::Digit3, CloudPreset::Cumulus),
    (KeyCode::Digit4, CloudPreset::Fair),
    (KeyCode::Digit5, CloudPreset::Storm),
];

/// Key 6: cloudscape's default deck (index.html SCHEMA: coverage 0.51, type 1 = cumulus, base 1.5 km,
/// thickness 2.9 km; its density 0.19 is `sky.clouds.extinction_per_m`), unscaled.
fn cloudscape_deck() -> CloudWeather {
    CloudWeather { coverage: 0.51, cloud_type: 1.0, density: 1.0, wetness: 0.0, base: 1_500.0, thickness: 2_900.0, ..CloudWeather::preset(CloudPreset::Cumulus) }
}

/// What a key pins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Deck {
    Morrowind(CloudPreset),
    Cloudscape,
}

impl Deck {
    fn weather(self) -> CloudWeather {
        match self {
            Self::Morrowind(genus) => mw_game_core::exterior::pinned_clouds(genus),
            Self::Cloudscape => cloudscape_deck(),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Morrowind(genus) => genus.name(),
            Self::Cloudscape => "cloudscape deck",
        }
    }
}

/// The kit's actions: the next and the previous weather of the book.
pub const ACTIONS: [&str; 2] = ["weather-next", "weather-prev"];

/// The lab's start (applied once the weather overrides exist).
const START: Deck = Deck::Cloudscape;

#[derive(Component)]
struct LabLine;

/// The pinned type, and the noise state the line last showed.
#[derive(Resource)]
struct CloudLab {
    pinned: Deck,
    started: bool,
    /// The weather the Alt+7 / Alt+8 steps forced (its preset record id), until a digit pins a deck.
    weather: Option<RecordId>,
    shown: Option<(bool, bool, String, bool)>,
}

pub fn add(app: &mut App) {
    app.insert_resource(CloudLab { pinned: START, started: false, weather: None, shown: None })
        .add_systems(Startup, spawn_line)
        .add_systems(Update, (keys, line).chain());
    app.kit_action(ACTIONS[0], |world, _| step(world, true));
    app.kit_action(ACTIONS[1], |world, _| step(world, false));
    panel::add(app);
}

/// The preset after (or before) the live one in the book's order, forced on every climate now (no transition) with
/// the pin released: the weather's own deck and genus show. Returns the toast.
fn step(world: &mut World, forward: bool) -> String {
    let Some(records) = world.get_resource::<WeatherRecords>().map(|r| r.0.clone()) else { return "no weather in this run".to_owned() };
    let presets = records.preset_genera();
    if presets.is_empty() {
        return "the weather book has no presets".to_owned();
    }
    let n = presets.len();
    let now = world.resource::<CloudLab>().weather.as_ref().and_then(|id| presets.iter().position(|(p, _)| p == id));
    let next = match (now, forward) {
        (None, true) => 0,
        (None, false) => n - 1,
        (Some(i), true) => (i + 1) % n,
        (Some(i), false) => (i + n - 1) % n,
    };
    let (id, genus) = presets[next].clone();
    let (Some(clock), Some(climates)) = (world.get_resource::<GameClock>().map(|c| c.now.hours()), world.get_resource::<WorldWeatherMap>().map(|m| m.climates().to_vec())) else {
        return "no weather in this run".to_owned();
    };
    let Some(mut weather) = world.get_resource_mut::<WorldWeather>() else { return "no weather in this run".to_owned() };
    mw_environment_bevy::weather::force_live(&records, &mut weather.0, &climates, Some(&id), clock, Some(0.0));
    if let Some(mut o) = world.get_resource_mut::<WeatherOverrides>() {
        o.clouds = None;
    }
    world.resource_mut::<CloudLab>().weather = Some(id.clone());
    format!("{} ({}/{}): {}", weather_name(&id), next + 1, n, genus_name(genus.as_ref()))
}

fn weather_name(id: &RecordId) -> String {
    mw_weather::preset_name_of(id).map_or_else(|| id.as_str().to_owned(), str::to_owned)
}

fn genus_name(genus: Option<&RecordId>) -> String {
    genus.map_or_else(|| "no genus (cloud type as generated)".to_owned(), |g| format!("genus {g}"))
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

fn keys(
    input: Res<ButtonInput<KeyCode>>,
    noise: Option<Res<CloudNoise2>>,
    sun_vis: Option<Res<SunVisibility>>,
    mut lab: ResMut<CloudLab>,
    overrides: Option<ResMut<WeatherOverrides>>,
    mut set: MessageWriter<SetTunable>,
) {
    if input.just_pressed(SKY_SHAFTS_KEY) {
        let on = !sun_vis.is_some_and(|s| s.sky);
        set.write(SetTunable::new(SUN_VIS_SKY.name(), if on { "true" } else { "false" }, SetBy::Console).note("cloud lab K"));
        info!("cloud-lab: K -> sky shafts {}", if on { "on" } else { "off" });
    }
    if input.just_pressed(KeyCode::KeyN) {
        let on = !noise.is_some_and(|n| n.enabled);
        set.write(SetTunable::new(NOISE_V2.name(), if on { "true" } else { "false" }, SetBy::Console).note("cloud lab N"));
        info!("cloud-lab: N -> {} clouds", if on { "new" } else { "old" });
    }
    let pressed = TYPES.iter().find(|(k, _)| input.just_pressed(*k)).map(|(_, g)| Deck::Morrowind(*g));
    let pressed = pressed.or_else(|| input.just_pressed(KeyCode::Digit6).then_some(Deck::Cloudscape));
    if pressed.is_some() {
        lab.weather = None;
    }
    let Some(mut o) = overrides else { return };
    let deck = match pressed {
        Some(d) => d,
        None if !lab.started => START,
        None => return,
    };
    if !lab.started {
        // cloudscape's start: no wind (its `wind` default 0; the panel's Wind row).
        o.cloud_wind_mps = Some(0.0);
    }
    lab.started = true;
    lab.pinned = deck;
    o.clouds = Some(deck.weather());
    info!("cloud-lab: clouds pinned {}", deck.name());
}

/// "new" only once the v2 textures are bound (the first switch-on generates them, ~1 s).
fn line(
    noise: Option<Res<CloudNoise2>>,
    state: Option<Res<Noise2State>>,
    images: Option<Res<CloudImages>>,
    sun_vis: Option<Res<SunVisibility>>,
    records: Option<Res<WeatherRecords>>,
    mut lab: ResMut<CloudLab>,
    mut text: Query<&mut Text, With<LabLine>>,
) {
    let wanted = noise.as_ref().is_some_and(|n| n.enabled);
    let bound = match (noise, state, images) {
        (Some(n), Some(s), Some(i)) => v2_bound(*n, &s, &i),
        _ => false,
    };
    let sky = sun_vis.is_some_and(|s| s.enabled && s.sky);
    // What is live: the stepped weather and its genus (read from the book, so a reload shows), else the pinned deck.
    let what = match (&lab.weather, &records) {
        (Some(id), Some(r)) => {
            let genus = r.0.preset_genera().into_iter().find(|(p, _)| p == id).and_then(|(_, g)| g);
            format!("weather {} | {}", weather_name(id), genus_name(genus.as_ref()))
        }
        _ => lab.pinned.name().to_owned(),
    };
    let state = (wanted, bound, what.clone(), sky);
    if lab.shown.as_ref() == Some(&state) {
        return;
    }
    lab.shown = Some(state);
    let clouds = match (wanted, bound) {
        (false, _) => "OLD clouds",
        (true, true) => "NEW clouds (cloudscape)",
        (true, false) => "NEW clouds: generating...",
    };
    for mut t in &mut text {
        let shafts = if sky { "sky shafts: ON" } else { "sky shafts: OFF" };
        t.0 = format!("{clouds} | {what} | {shafts} | N old/new  1-6 decks  Alt+7/8 weather  K sky shafts  H panel");
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::message::Messages;
    use bevy::prelude::*;
    use sf_atmos_bevy::sf_atmos::CloudPreset;
    use sf_atmos_bevy::{CloudNoise2, SunVisibility, NOISE_V2, SUN_VIS_SKY};

    use super::{cloudscape_deck, Deck};
    use sf_tunables_bevy::SetTunable;
    use sf_weather_bevy::WeatherOverrides;

    use super::{keys, CloudLab, SKY_SHAFTS_KEY, START};

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<CloudNoise2>()
            .init_resource::<SunVisibility>()
            .init_resource::<WeatherOverrides>()
            .add_message::<SetTunable>()
            .insert_resource(CloudLab { pinned: START, started: false, weather: None, shown: None })
            .add_systems(Update, keys);
        app
    }

    fn press(app: &mut App, key: KeyCode) {
        let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        input.release_all();
        input.clear();
        input.press(key);
        app.update();
    }

    #[test]
    fn n_flips_the_noise_tunable_from_its_current_state() {
        let mut app = app();
        press(&mut app, KeyCode::KeyN);
        let sent: Vec<_> = app.world_mut().resource_mut::<Messages<SetTunable>>().drain().collect();
        assert_eq!(sent.len(), 1);
        assert_eq!((sent[0].name.as_str(), sent[0].value.as_str()), (NOISE_V2.name(), "true"), "off by default: N asks for new");
        app.world_mut().resource_mut::<CloudNoise2>().enabled = true;
        press(&mut app, KeyCode::KeyN);
        let sent: Vec<_> = app.world_mut().resource_mut::<Messages<SetTunable>>().drain().collect();
        assert_eq!(sent.last().map(|m| m.value.as_str()), Some("false"), "on: N asks for old");
    }

    #[test]
    fn k_flips_the_sky_shafts_from_their_current_state() {
        let mut app = app();
        press(&mut app, SKY_SHAFTS_KEY);
        let sent: Vec<_> = app.world_mut().resource_mut::<Messages<SetTunable>>().drain().collect();
        assert_eq!(sent.len(), 1);
        assert_eq!((sent[0].name.as_str(), sent[0].value.as_str()), (SUN_VIS_SKY.name(), "false"), "on by default: K asks for off");
        app.world_mut().resource_mut::<SunVisibility>().sky = false;
        press(&mut app, SKY_SHAFTS_KEY);
        let sent: Vec<_> = app.world_mut().resource_mut::<Messages<SetTunable>>().drain().collect();
        assert_eq!(sent.last().map(|m| m.value.as_str()), Some("true"), "off: K asks for on");
    }

    #[test]
    fn digits_pin_the_cloud_type() {
        let mut app = app();
        app.update();
        assert_eq!(app.world().resource::<CloudLab>().pinned, Deck::Cloudscape, "starts on cloudscape's deck");
        assert_eq!(app.world().resource::<WeatherOverrides>().clouds, Some(cloudscape_deck()));
        press(&mut app, KeyCode::Digit2);
        assert_eq!(app.world().resource::<CloudLab>().pinned, Deck::Morrowind(CloudPreset::Stratocumulus));
        assert_eq!(
            app.world().resource::<WeatherOverrides>().clouds,
            Some(mw_game_core::exterior::pinned_clouds(CloudPreset::Stratocumulus))
        );
        press(&mut app, KeyCode::Digit5);
        assert_eq!(app.world().resource::<CloudLab>().pinned, Deck::Morrowind(CloudPreset::Storm));
        press(&mut app, KeyCode::Digit6);
        assert_eq!(app.world().resource::<CloudLab>().pinned, Deck::Cloudscape);
    }

    /// WE-22 reach: on the real content the kit's keys are bound to actions, every weather of the shipped book names a genus
    /// that resolves from `weather/clouds.ron`, and overriding a genus changes the table the density reads.
    #[test]
    fn the_weather_steps_are_bound_and_every_weather_has_a_genus_from_the_data() {
        use sf_atmos_bevy::sf_atmos::GenusTable;
        use sf_records::{RecordDb, RecordId, RecordFormat, apply_record_file};
        use sf_scenekit_bevy::sf_scenekit::Kit;
        use sf_weather_bevy::sf_weather::WeatherBook;

        let kit = Kit::parse(&mw_base::GAME.text("levels/cloud-lab.kit.ron")).expect("the lab's kit parses");
        for (action, quick) in [("weather-next", 7u8), ("weather-prev", 8)] {
            kit.check_bindings(|_| false, |a| super::ACTIONS.contains(&a)).expect("every row is an action");
            assert!(kit.quick_keys().iter().any(|(k, row)| k.digit() == quick && row.id() == action), "{action} on Alt+{quick}");
        }
        let mut db = RecordDb::new();
        db.register::<tes3::esp::Region>("REGN").unwrap();
        db.register::<tes3::esp::Cell>("CELL").unwrap();
        mw_weather::register_kinds(&mut db).unwrap();
        let esm = db.add_source("Test.esm", &[]);
        db.define(esm, RecordId::new("Test Region"), tes3::esp::Region { id: "Test Region".into(), name: "Test Region".into(), ..Default::default() }).unwrap();
        let source = mw_weather::MwWeather::build(&db, None).define_into(&mut db, &[esm]).unwrap();
        for file in [mw_weather::EXTRA_PRESET_RECORDS, mw_weather::CLOUD_RECORDS] {
            let applied = apply_record_file(&mut db, source, &mw_base::GAME.text(file), RecordFormat::Ron).unwrap();
            assert!(applied.errors.is_empty(), "{file}: {:?}", applied.errors);
        }
        let book = WeatherBook::from_db(&db);
        assert!(book.warnings.iter().all(|w| !w.contains("genus")), "{:?}", book.warnings);
        let presets = book.preset_genera();
        assert!(presets.len() >= 10, "the lab steps through the book's weathers");
        for (id, genus) in &presets {
            assert!(genus.is_some(), "{id} names a genus in clouds.ron");
        }
        let default = GenusTable::default();
        assert_ne!(*book.genus_table(), default, "the shipped genera shape the table");
        // Overriding a genus changes the table (the data path a hot reload takes).
        let source = db.add_source("owner", &[]);
        let file = "[patch(kind: \"weather.cloud_genus\", id: \"mw_weather/cumulus\", set: { \"erosion\": 2.0 })]";
        let applied = apply_record_file(&mut db, source, file, RecordFormat::Ron).unwrap();
        assert!(applied.errors.is_empty(), "{:?}", applied.errors);
        let changed = WeatherBook::from_db(&db);
        assert_ne!(changed.genus_table(), book.genus_table());
        assert!((changed.genus_table().at(0.75).erosion - 2.0).abs() < 1e-6);
        // A reload swaps the book only for the same records.
        let mut live = sf_weather_bevy::WeatherRecords(std::sync::Arc::new(book));
        assert!(crate::weather_reload::swap(&mut live, changed));
        assert!((live.0.genus_table().at(0.75).erosion - 2.0).abs() < 1e-6);
    }
}
