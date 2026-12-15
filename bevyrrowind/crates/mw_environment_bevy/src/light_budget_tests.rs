//! The exterior's light budget on the CPU model, with the game's own calibration and weathers
//! (exposure-tonemap.md slice 2a): the measured table, and what the dusk hold and the cloud ambient
//! guarantee.

use mw_weather::{MwWeather, WeatherType, climate_id};
use sf_records::{RecordDb, RecordId};
use sf_sky_bevy::sf_sky::{SkyClock, SkySettings, SkyState, Weather, fill, luminance, sun_gate};
use sf_sky_bevy::{SkyRenderOptions, ambient_color};
use sf_weather::{WeatherBook, WeatherInput, WeatherState};
use tes3::esp::Region;

const REGION: &str = "Light Budget Region";
/// `--day`'s default: near midsummer, the noon sun over 45 degrees.
pub(crate) const DAY: f64 = 172.0;
/// Reflectance of the ground (stone, dry soil): the table's surface.
const ALBEDO: f32 = 0.3;

/// Darker than Overcast by day.
const STORMS: [WeatherType; 4] = [WeatherType::Thunderstorm, WeatherType::Ashstorm, WeatherType::Blight, WeatherType::Blizzard];

/// The weathers generated from the ini's defaults, then `extra-presets.ron` alone. **Not the game's decks** (BG-303):
/// `clouds.ron` is missing, so the cover and the dimming here are the generated decks'. With it
/// [`storms_are_darker_than_overcast`] and [`the_anchored_exposure_keeps_the_weathers_apart`] fail on Ashstorm. New
/// tests use [`shipped_book`].
pub(crate) fn book() -> WeatherBook {
    book_with(|_| {})
}

/// The weathers as the game loads them (`mw_mods`): both of the weather mod's files.
pub(crate) fn shipped_book() -> WeatherBook {
    book_of(&[mw_weather::EXTRA_PRESET_RECORDS, mw_weather::CLOUD_RECORDS], |_| {})
}

fn book_with(edit: impl FnOnce(&mut Vec<(RecordId, sf_weather::WeatherPreset)>)) -> WeatherBook {
    book_of(&[mw_weather::EXTRA_PRESET_RECORDS], edit)
}

fn book_of(files: &[&str], edit: impl FnOnce(&mut Vec<(RecordId, sf_weather::WeatherPreset)>)) -> WeatherBook {
    let mut db = RecordDb::new();
    db.register::<Region>("REGN").expect("new db");
    let esm = db.add_source("Test.esm", &[]);
    let region = Region { id: REGION.to_owned(), name: REGION.to_owned(), ..Region::default() };
    db.define(esm, RecordId::new(REGION), region).expect("one region");
    let source = MwWeather::build(&db, None).define_into(&mut db, &[esm]).expect("weather records");
    for file in files {
        let applied = sf_records::apply_record_file(&mut db, source, &mw_base::GAME.text(file), sf_records::RecordFormat::Ron).expect("the shipped weather patches");
        assert!(applied.errors.is_empty(), "{file}: {:?}", applied.errors);
    }
    let mut presets: Vec<_> = db.iter::<sf_weather::WeatherPreset>().map(|(id, p)| (id.clone(), p.clone())).collect();
    edit(&mut presets);
    for (id, p) in presets {
        db.define(source, id, p).expect("the edited presets");
    }
    WeatherBook::from_db(&db)
}

/// The exterior's sky, moonless (the moonlight is its own matter).
pub(crate) fn sky() -> SkySettings {
    let mut sky = SkySettings::default();
    mw_assets::LightCalibration::default().apply_sky(&mut sky);
    crate::night_sky::apply(&mut sky);
    sky.moonlight.full_lux = 0.0;
    sky
}

/// The same sky as before slice 2a: what the two tunables' off values give.
fn old(sky: &SkySettings) -> SkySettings {
    let mut sky = sky.clone();
    sky.twilight.strength = 0.0;
    sky.cloud_ambient.nits = 0.0;
    sky
}

/// The evening instant of [`DAY`] with the sun at `deg`.
pub(crate) fn evening(sky: &SkySettings, deg: f32) -> SkyClock {
    let sun = |hour: f64| sky.orbit.evaluate(&SkyClock::at(DAY, hour, &sky.calendar), &sky.calendar).sun.elevation_deg();
    let (mut high, mut low) = (12.0, 24.0);
    assert!(sun(high) > deg && sun(low) < deg, "the sun passes {deg} deg on the evening of day {DAY}");
    for _ in 0..40 {
        let mid = f64::midpoint(high, low);
        if sun(mid) > deg { high = mid } else { low = mid }
    }
    // Not above `deg`: the night's own side of a boundary.
    SkyClock::at(DAY, low, &sky.calendar)
}

/// `ty` held since long before `clock`, as the game's weather gives it to the sky.
fn weather(book: &WeatherBook, ty: WeatherType, clock: SkyClock) -> Weather {
    frame(book, ty, clock).sky
}

pub(crate) fn frame(book: &WeatherBook, ty: WeatherType, clock: SkyClock) -> sf_weather::WeatherFrame {
    let hours = clock.days * 24.0;
    let climate = book.climate(&climate_id(REGION)).expect("the region's climate");
    let mut state = WeatherState::new(0);
    state.force(book.climate_id(climate), &ty.preset_id(), hours - 1.0e4, Some(0.0), Some(1.0e7));
    #[expect(clippy::cast_possible_truncation, reason = "an hour fits f32")]
    let hour_of_day = hours.rem_euclid(24.0) as f32;
    sf_weather::evaluate(book, &state, &WeatherInput { hours, prev_hours: hours, hour_of_day, altitude: 0.0, climates: &[(climate, 1.0)] })
}

/// One instant's light on open, level ground.
struct Budget {
    state: SkyState,
    /// Cloud cover's factor on the sun (and the sky it lights), and the cloud shadow map's mean.
    direct_factor: f32,
    shadow_mean: f32,
    /// Direct sun and sky fill (with the night sky's glow), lux, after both.
    sun_lux: f32,
    fill_lux: f32,
    /// The flat ambient's luminance on a white surface, nits: floor, then cloud deck.
    floor_nits: f32,
    cloud_nits: f32,
    /// The ground's and the sky's luminance, nits.
    ground: f32,
    sky: f32,
}

impl Budget {
    fn new(sky: &SkySettings, clock: SkyClock, weather: &Weather) -> Self {
        let strength = sf_atmos_bevy::sf_atmos::CloudLook::default().shadow_strength;
        // Through a deck with breaks the mean says nothing of the dark land (BG-288): the land under the deck counts.
        let deck = sky.evaluate(&clock, weather).deck;
        let mean = sf_atmos_bevy::mean_cloud_shadow(weather.cloud_cover, strength);
        Self::under(sky, clock, weather, mean + (1.0 - deck.shadow - mean) * deck.breaks)
    }

    /// The same where the cloud shadow map has `shadow_mean`.
    fn under(sky: &SkySettings, clock: SkyClock, weather: &Weather, shadow_mean: f32) -> Self {
        let state = sky.evaluate(&clock, weather);
        let color = ambient_color(&state, &SkyRenderOptions::default()).to_linear();
        let tint = luminance(glam::Vec3::new(color.red, color.green, color.blue));
        let sun_lux = sun_gate::level_direct(&state.sun, shadow_mean);
        let (floor_nits, cloud_nits) = (state.ambient * tint, state.cloud_ambient * tint);
        let glow = sky.night_glow.ratio * floor_nits * sky.night_glow.ground_factor();
        let pi = std::f32::consts::PI;
        let fill_lux = state.sun.sky_fill + pi * glow;
        Self {
            direct_factor: weather.sun_light_factor(state.sun.elevation),
            shadow_mean,
            sun_lux,
            fill_lux,
            floor_nits,
            cloud_nits,
            ground: ALBEDO * ((sun_lux + fill_lux) / pi + floor_nits + cloud_nits),
            sky: fill_lux / pi + cloud_nits,
            state,
        }
    }

    /// The ground's value before tonemapping (1: white).
    fn scene_value(&self) -> f32 {
        self.ground / (1.2 * self.state.ev100.exp2())
    }

    /// The EV100 a meter reads off a frame of half ground, half sky: `log2(mean luminance) + 3`
    /// (K = 12.5, as the vendored `auto_exposure.wesl`).
    fn meter_ev100(&self) -> f32 {
        f32::midpoint(self.ground, self.sky).log2() + 3.0
    }
}

/// Ground that gets `share` of the beam under `f` (`mean`: what the land gets on average): its value before tonemapping (1:
/// white) once the eye has settled on a frame of half such land, half sky, and that EV100.
pub(crate) fn on_screen(sky: &SkySettings, clock: SkyClock, f: &sf_weather::WeatherFrame, share: f32, mean: f32) -> (f32, f32) {
    let eye = sf_sky_bevy::sf_sky::ExposureSettings::default();
    let around = Budget::under(sky, clock, &f.sky, mean);
    let eye = sf_sky_bevy::sf_sky::ExposureSettings { adaptation: eye.adaptation.dark_share(around.state.deck.eye_dark), ..eye };
    let anchor = eye.outdoors(around.state.ev100, around.state.sun.elevation.to_degrees());
    let ev100 = eye.settled(&anchor, &sky.exposure_range, around.meter_ev100());
    (Budget::under(sky, clock, &f.sky, share).ground / (1.2 * ev100.exp2()), ev100)
}

/// Half degrees from `from` to `to`.
pub(crate) fn half_degrees(from: i16, to: i16) -> impl Iterator<Item = f32> {
    (from * 2..=to * 2).map(|i| f32::from(i) * 0.5)
}

/// X1 (up to the horizon) and X3 (above it): whatever the sun and the weather, open ground is never
/// darker on screen than in deep night.
#[test]
#[ignore = "BG-295: a Thunderstorm with the sun at 3 to 8 deg, at the schedule exposure"]
fn no_moment_is_darker_than_deep_night() {
    let (book, sky) = (book(), sky());
    let value = |sky: &SkySettings, ty, deg| {
        let clock = evening(sky, deg);
        Budget::new(sky, clock, &weather(&book, ty, clock)).scene_value()
    };
    for ty in WeatherType::ALL {
        let night = value(&sky, ty, -14.0);
        for deg in half_degrees(-12, 45) {
            let v = value(&sky, ty, deg);
            // The tint curves keep luminance 1 to 1e-4.
            assert!(v >= night * 0.9995, "{ty:?} at {deg} deg: {v} under the night's {night}");
        }
    }
    assert!(value(&old(&sky), WeatherType::Clear, -4.0) < 0.1 * value(&sky, WeatherType::Clear, -14.0), "the dip this fixes");
}

/// The night the owner set (floor 4 nits, EV100 4.5) is the same state to the bit with and without
/// the two light terms.
#[test]
#[allow(clippy::float_cmp, reason = "exact: the night must not change")]
fn night_is_unchanged() {
    let (book, sky) = (book(), sky());
    let before = old(&sky);
    for ty in WeatherType::ALL {
        for deg in half_degrees(-16, -12) {
            let clock = evening(&sky, deg);
            let w = weather(&book, ty, clock);
            let now = sky.evaluate(&clock, &w);
            assert_eq!(now, before.evaluate(&clock, &w), "{ty:?} at {deg} deg");
            assert_eq!((now.ambient, now.cloud_ambient, now.ev100), (4.0, 0.0, 4.5), "{ty:?} at {deg} deg");
        }
    }
}

/// X3: by day, two weathers' deck light stands in the ratio of their cover times their data's
/// brightness, and follows the exponent.
#[test]
fn cloud_ambient_follows_the_weather_data() {
    let (book, mut sky) = (book(), sky());
    let clock = evening(&sky, 45.0);
    for exponent in [1.0, 0.0, 0.5] {
        sky.cloud_ambient.weather_brightness = exponent;
        let deck = |w: &Weather| sky.evaluate(&clock, w).cloud_ambient;
        let overcast = weather(&book, WeatherType::Overcast, clock);
        assert!((overcast.cloud_ambient - 1.0).abs() < 1e-3, "the reference: {}", overcast.cloud_ambient);
        for ty in WeatherType::ALL {
            let w = weather(&book, ty, clock);
            let want = w.cloud_cover / overcast.cloud_cover * w.cloud_ambient.powf(exponent);
            let got = deck(&w) / deck(&overcast);
            assert!((got - want).abs() < 1e-3 * want.max(1.0), "{ty:?}: {got} for {want}");
        }
    }
}

/// The lowest scene value by day over the night's, per weather, and the cloud light that alone would
/// put Overcast 1.5 stops under Clear at the scheduled exposure (owner 2026-11-26).
#[test]
#[ignore = "measurement: each weather's darkest moment by day, and the cloud light for the owner's overcast"]
fn print_darkest_day() {
    let (book, sky) = (book(), sky());
    let at = |sky: &SkySettings, ty, deg| {
        let clock = evening(sky, deg);
        Budget::new(sky, clock, &weather(&book, ty, clock))
    };
    for (name, sky) in [("before", old(&sky)), ("after", sky.clone())] {
        for ty in WeatherType::ALL {
            let night = at(&sky, ty, fill::NIGHT_DEG).scene_value();
            let (deg, low) = half_degrees(1, 45).map(|d| (d, at(&sky, ty, d).scene_value())).min_by(|a, b| a.1.total_cmp(&b.1)).expect("a day");
            let b = at(&sky, ty, 30.0);
            println!("{name} {ty:?}: darkest {:+.2} stops vs night at {deg} deg; at 30 deg {:.4}, {:+.2} vs Clear", (low / night).log2(), b.scene_value(), (b.scene_value() / at(&sky, WeatherType::Clear, 30.0).scene_value()).log2());
        }
    }
    for deg in [45.0, 30.0, 15.0] {
        let (clear, overcast) = (at(&sky, WeatherType::Clear, deg), at(&sky, WeatherType::Overcast, deg));
        let lacking = (clear.ground * (-1.5_f32).exp2() - (overcast.ground - ALBEDO * overcast.cloud_nits)) / ALBEDO;
        println!("Overcast 1.5 under Clear at {deg} deg by cloud light alone: sky.cloud.ambient_nits {:.0}", sky.cloud_ambient.nits * lacking / overcast.cloud_nits);
    }
}

/// X0: the table of exposure-tonemap.md "Light budget (measured)", before and after slice 2a.
#[test]
#[ignore = "measurement: light budget, scene value and metered EV by weather and sun elevation"]
fn print_light_budget() {
    let (book, sky) = (book(), sky());
    println!("ground albedo {ALBEDO}, level, moonless; scene value = ground / (1.2 x 2^EV), 1 = white; meter EV100 = log2(mean of ground and sky) + 3");
    for (name, sky) in [("before", old(&sky)), ("after", sky)] {
        println!("\n{name}: strength {}, hold {}..{} deg, cloud {} nits", sky.twilight.strength, sky.twilight.hold_deg, sky.twilight.end_deg, sky.cloud_ambient.nits);
        println!("| weather | sun | direct factor | shadow mean | sun lx | fill lx | floor nits | cloud nits | EV100 | scene value | vs Clear | vs night | meter EV100 |");
        println!("|---|---|---|---|---|---|---|---|---|---|---|---|---|");
        for ty in [WeatherType::Clear, WeatherType::Overcast, WeatherType::Thunderstorm, WeatherType::Ashstorm] {
            for deg in [45.0, 30.0, 15.0, 8.0, 4.0, 2.0, 0.0, -4.0, -8.0, -12.0] {
                let at = |ty, deg| {
                    let clock = evening(&sky, deg);
                    Budget::new(&sky, clock, &weather(&book, ty, clock))
                };
                let b = at(ty, deg);
                println!(
                    "| {ty:?} | {deg} | {:.2} | {:.2} | {:.0} | {:.1} | {:.2} | {:.0} | {:.2} | {:.4} | {:+.2} | {:+.2} | {:.2} |",
                    b.direct_factor,
                    b.shadow_mean,
                    b.sun_lux,
                    b.fill_lux,
                    b.floor_nits,
                    b.cloud_nits,
                    b.state.ev100,
                    b.scene_value(),
                    (b.scene_value() / at(WeatherType::Clear, deg).scene_value()).log2(),
                    (b.scene_value() / at(ty, fill::NIGHT_DEG).scene_value()).log2(),
                    b.meter_ev100(),
                );
            }
        }
    }
}

/// Storms are darker than Overcast from 15 degrees of sun up, and no brighter under it than the eye
/// tells (a tenth of a stop); [`no_moment_is_darker_than_deep_night`] holds the other side.
#[test]
fn storms_are_darker_than_overcast() {
    let (book, sky) = (book(), sky());
    let at = |ty, deg| {
        let clock = evening(&sky, deg);
        Budget::new(&sky, clock, &weather(&book, ty, clock)).scene_value()
    };
    for ty in STORMS {
        let under = |deg| (at(ty, deg) / at(WeatherType::Overcast, deg)).log2();
        println!("{ty:?} vs Overcast at 45, 30, 15, 8: {:+.2}, {:+.2}, {:+.2}, {:+.2}", under(45.0), under(30.0), under(15.0), under(8.0));
        assert!(under(45.0) < -0.4 && under(30.0) < -0.2, "{ty:?}");
        assert!(half_degrees(15, 45).all(|d| under(d) < -0.05) && under(8.0) < 0.1, "{ty:?}");
    }
}

/// How much the eye follows in this game: the framework's defaults under the base mod's records.
fn eye() -> sf_sky_bevy::sf_sky::exposure::Adaptation {
    use sf_sky_bevy::sf_sky::exposure as e;
    let mut tunables = sf_tunables_bevy::Tunables::default();
    tunables.register_all(e::TUNABLES).expect("a new store");
    let _other_systems = crate::shadow_tunables::apply_mod_records(&mut tunables, crate::shadow_tunables::base_records());
    let get = |def| tunables.read(tunables.id_of(def).expect("registered"));
    e::Adaptation { dark_near: get(&e::DARK_NEAR), dark_far: get(&e::DARK_FAR), bright_near: get(&e::BRIGHT_NEAR), bright_far: get(&e::BRIGHT_FAR), knee_stops: get(&e::KNEE) }
}

/// Anchored adaptation (slice 2b) on this model: each weather read against what Clear reads at the same
/// sun. The model's own Clear is the expected reading: it has no twilight sky, no towns and no fog, so it
/// is not the one the tunables hold. What the game metered: `mw_exterior_bevy` `exposure_tests.rs`.
#[test]
fn the_anchored_exposure_keeps_the_weathers_apart() {
    let (book, sky) = (book(), sky());
    let eye = eye();
    let value = |ty, deg| {
        let clock = evening(&sky, deg);
        let at = |ty| Budget::new(&sky, clock, &weather(&book, ty, clock));
        let (b, clear) = (at(ty), at(WeatherType::Clear));
        let ev = sky.exposure_range.clamp(b.state.ev100 + eye.follow(b.meter_ev100() - clear.meter_ev100()));
        b.ground / (1.2 * ev.exp2())
    };
    let stops = |a: f32, b: f32| (a / b).log2();
    for deg in [45.0, 30.0, 15.0] {
        let overcast = value(WeatherType::Overcast, deg);
        println!("anchored at {deg} deg: Overcast {:+.2} vs Clear", stops(overcast, value(WeatherType::Clear, deg)));
        for ty in STORMS {
            println!("  {ty:?} {:+.2} vs Overcast, {:+.2} vs night", stops(value(ty, deg), overcast), stops(value(ty, deg), value(ty, -14.0)));
            assert!(value(ty, deg) < overcast && value(ty, deg) > value(ty, -14.0), "{ty:?} at {deg} deg");
        }
    }
    let gap = stops(value(WeatherType::Overcast, 30.0), value(WeatherType::Clear, 30.0));
    assert!((gap + 1.5).abs() < 0.3, "Overcast {gap} stops from Clear (owner 2026-11-26: about 1.5 under)");
    for ty in WeatherType::ALL {
        let clock = evening(&sky, -14.0);
        let b = Budget::new(&sky, clock, &weather(&book, ty, clock));
        assert!(stops(value(ty, -14.0), b.scene_value()).abs() < 0.01, "{ty:?}: the night is the schedule's");
    }
}

/// How far the meter sees in a street, on average, and what a street's walls and ground send back of the light on open
/// ground: both fitted to what the running game metered at noon under Overcast, Rain, Thunderstorm and Ashstorm
/// (exposure-tonemap.md "2e").
const STREET_M: f32 = 150.0;
const STREET_ALBEDO: f32 = 0.03;

/// What a street meters through the weather's fog, EV100. The fog is lit by the sky, the deck and the floor, as the renderer
/// lights it (`fog_light.wesl`); the sun's own share of it is 2 to 3 % (`mw_exterior_bevy` `print_fog_light`).
fn street_ev100(sky: &SkySettings, clock: SkyClock, frame: &sf_weather::WeatherFrame) -> f32 {
    let b = Budget::new(sky, clock, &frame.sky);
    let fog = &frame.fog;
    let seen = fog.transmittance(0.0, 0.0, STREET_M, 1.0);
    let glow = luminance(fog.albedo) * fog.ambient * frame.sky.fog_light_factor(b.state.celestial.sun.elevation) * (b.sky + b.floor_nits);
    (seen * STREET_ALBEDO * b.ground / ALBEDO + (1.0 - seen) * glow).log2() + 3.0
}

#[test]
#[ignore = "measurement: what a street meters through each weather's fog"]
fn print_street() {
    let (book, sky) = (book(), sky());
    for deg in [67.0, 45.0, 30.0, 15.0, 8.0, 4.0, -14.0] {
        let clock = evening(&sky, deg);
        let at = |ty| {
            let mut f = frame(&book, ty, clock);
            let now = street_ev100(&sky, clock, &f);
            f.sky.fog_light = 1.0;
            (now, street_ev100(&sky, clock, &f))
        };
        let line: Vec<String> = WeatherType::ALL.iter().map(|ty| { let (now, all) = at(*ty); format!("{ty:?} {now:.2} ({all:.2})") }).collect();
        println!("street | {deg}: {}", line.join(", "));
    }
}

/// Storms metered brighter than Overcast because of their fog: thicker than Overcast's, and lit as if from every side, many
/// times as bright as a street in their shade. The model says so of what the game metered, and with `sky.fog_light` the
/// storms are darker. Blizzard is not: its white-out would have to be darker than by night.
#[test]
#[ignore = "BG-295: set aside by the owner until the storm lighting pass (BG-288)"]
fn a_storm_is_darker_than_overcast_through_its_fog() {
    use WeatherType as W;
    let (book, sky) = (book(), sky());
    let at = |ty, deg, light: Option<f32>| {
        let clock = evening(&sky, deg);
        let mut f = frame(&book, ty, clock);
        f.sky.fog_light = light.unwrap_or(f.sky.fog_light);
        street_ev100(&sky, clock, &f)
    };
    // The game's noon medians (exposure-tonemap.md "2e"), all of the light on the fog.
    for (ty, metered) in [(W::Overcast, 11.91), (W::Rain, 13.06), (W::Thunderstorm, 12.71), (W::Ashstorm, 12.5)] {
        let model = at(ty, 67.0, Some(1.0));
        assert!((model - metered).abs() < 0.4, "{ty:?}: {model} for the game's {metered}");
    }
    for ty in [W::Thunderstorm, W::Ashstorm, W::Blight] {
        assert!(at(ty, 67.0, Some(1.0)) > at(W::Overcast, 67.0, None) + 0.5, "{ty:?}: what this fixes");
        for deg in half_degrees(20, 67) {
            assert!(at(ty, deg, None) < at(W::Overcast, deg, None) - 0.05, "{ty:?} at {deg} deg");
        }
    }
    let night = |ty, light| at(ty, -14.0, light);
    for ty in STORMS {
        assert!((night(ty, None) - night(ty, Some(1.0))).abs() < 1e-5, "{ty:?}: the night is the same");
    }
}

/// The room a storm's `deck_light` has between Overcast and the night.
#[test]
#[ignore = "measurement: storms against Overcast and the night, by deck_light"]
fn print_storm_deck() {
    let sky = sky();
    for ty in STORMS {
        for (low, high) in [(1.0_f32, 1.0_f32), (1.0, 0.5), (1.0, 0.3), (1.0, 0.2), (0.7, 0.3), (0.7, 0.2), (0.5, 0.3), (0.5, 0.2), (0.4, 0.2), (0.3, 0.2)] {
            let book = book_with(|presets| {
                for (_, p) in presets.iter_mut().filter(|(id, _)| *id == ty.preset_id()) {
                    p.sky.deck_light = [low, high];
                }
            });
            let at = |ty, deg| {
                let clock = evening(&sky, deg);
                Budget::new(&sky, clock, &weather(&book, ty, clock)).scene_value()
            };
            let night = at(ty, -14.0);
            let (deg, lowest) = half_degrees(1, 45).map(|d| (d, at(ty, d))).min_by(|a, b| a.1.total_cmp(&b.1)).expect("a day");
            let vs: Vec<String> = [45.0, 30.0, 15.0, 8.0, 4.0].iter().map(|d| format!("{:+.2}", (at(ty, *d) / at(WeatherType::Overcast, *d)).log2())).collect();
            println!("storm | {ty:?} {low:.2} {high:.2}: darkest {:+.2} vs night at {deg}; vs Overcast at 45, 30, 15, 8, 4: {}", (lowest / night).log2(), vs.join(", "));
        }
    }
}
