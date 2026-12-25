//! NPC free time's keys from the game's weather and clock (slice `AI27d3`,
//! `superfargoth/docs/specs/ai-freetime.md` section 1): who shelters and where, at load; the storm,
//! rain and night keys every fixed tick.
//!
//! - **At load** ([`add`], with the walkers): `mw_ai::AmbientIndex::build` over the record db gives
//!   the shelterers and the public interiors; `sf_ai_bevy::AiAmbient` gets
//!   `MorrowindAmbientRules` with the held torches' night ([`night_edges`] of the app's
//!   `mw_actors_bevy::held::HeldDayCycle`, [`day_cycle`] of `Morrowind.ini` `[Weather]`: dusk 19, dawn 6
//!   in vanilla, `mw_actors::held::exterior_dark`; BG-83), so lamps and torches light at
//!   the same hour, on the content's calendar (the one the sky uses); the walkers get
//!   `mw_walkers_bevy::ambient::AmbientShelters`. The towns' lamp rounds (`AI27f`,
//!   `mw_ai::lamp_rounds` over `ai/lamp_rounds.ron` read through the VFS, so a mod's file replaces the shipped
//!   one) join the rules: one line per town, a warning for a town the content refuses.
//! - **Live reload** (AIX-3b, dev builds): the lamp rounds file changing (`mw_boot_bevy::DataChanged`) is parsed
//!   again (a parse error keeps the last good file) and records reloading (`RecordsChanged` without errors)
//!   re-resolve it; the town rounds are rebuilt over the live records ([`reload_lamp_rounds`]), placed rounds (the
//!   AI lab's) kept, and `AiAmbient` replaced (a rules change: the new set lights at the next dusk edge).
//! - **Dark by day** (`AI27g`): `mw.rules.ai.lamps_dark_by_day` (`mw_walkers_bevy::lamp_round::LAMPS_DARK_BY_DAY`,
//!   on: Modern) goes into the rules; switching it rebuilds `AiAmbient` ([`sync_dark_by_day`]), the next dawn
//!   or dusk edge walks the round it asks for.
//! - **Each fixed tick** ([`read_ambient`], before `AiAmbientSystems::Edges`): the storm and rain
//!   strengths are blend shares of the adapter's own presets ([`shares`]): the `PRECIP`-channel
//!   weight of Ashstorm, Blight and Blizzard (storm) and of Rain and Thunderstorm (rain) in
//!   `WorldWeather`'s blend at the clock's hour, weighted by the site's climate weights. Plain snow
//!   and the clear presets count as neither. A share is 0..1 and INI-free, so `ai.ambient.storm_on`
//!   (0.5) turns the key on half-way through the transition. The hour is the AI calendar's (the
//!   tier-0 night edges' too).
//! - **Indoors** the camera's `WeatherSite` is kept as it was (`exterior::weather_site`) and the
//!   reader also remembers the last non-empty site: the blend keeps being evaluated at the clock's
//!   hour, so a storm that ends while the player shops still ends for the street.
//!
//! - **What people say** ([`tell_the_talk`]): the same reading tells the talk the weather, rain and night outside.
//!
//! Without weather records (none loaded) the shares read 0: the night key still moves.

use bevy::prelude::*;
use mw_actors::held::DayCycle;
use mw_actors_bevy::held::HeldDayCycle;
use std::sync::Arc;

use mw_ai::{AmbientIndex, LampRoundsData, MorrowindAmbientRules};
use mw_boot_bevy::hot_reload::{DataChanged, LiveRecords, RecordsChanged};
use mw_walkers_bevy::ambient::AmbientShelters;
use mw_walkers_bevy::mannerism::Falling;
use sf_people_bevy::performer::HostSystems;
use mw_walkers_bevy::lamp_round::LAMPS_DARK_BY_DAY;
use sf_tunables_bevy::{Id, Tunables, TunablesAppExt, tunable_changed};
use mw_rpg_bevy::dialogue::Rpg;
use mw_weather::WeatherType;
use sf_rpg::rules::Outside;
use sf_ai::{AmbientInput, NightEdges};
use sf_ai_bevy::{AiAmbient, AiAmbientSettings, AiAmbientSystems};
use sf_calendar::{Calendar, CalendarView};
use sf_records::RecordDb;
use sf_vfs::{Vfs, VfsPath};
use sf_sky_bevy::{GameClock, GameInstant};
use sf_weather_bevy::sf_weather::{ClimateIx, PRECIP, PresetIx, WeatherBook, WeatherState};
use sf_weather_bevy::{CurrentWeather, WeatherRecords, WeatherSite, WorldWeather, WorldWeatherMap};

/// The presets whose share is the storm strength.
pub const STORM: [WeatherType; 3] = [WeatherType::Ashstorm, WeatherType::Blight, WeatherType::Blizzard];
/// The presets whose share is the rain strength.
pub const RAIN: [WeatherType; 2] = [WeatherType::Rain, WeatherType::Thunderstorm];

/// The held torches' day cycle from the ini's day corners (`mw_weather::ambient::day_times`):
/// sunrise at `Sunrise Time`, night at `Sunset Time` + `Sunset Duration`.
#[must_use]
pub fn day_cycle(times: mw_weather::ambient::DayTimes) -> DayCycle {
    DayCycle { sunrise: times.night_end, night_start: times.night_start }
}

/// The held torches' night as the free time's night edges: dark from an hour before night starts
/// to sunrise (`exterior_dark`).
pub fn night_edges(cycle: DayCycle) -> NightEdges {
    NightEdges { dusk_h: cycle.night_start - 1.0, dawn_h: cycle.sunrise }
}

/// The book's indices of [`STORM`] and [`RAIN`] (a preset the book lacks is left out).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AmbientPresets {
    pub storm: Vec<PresetIx>,
    pub rain: Vec<PresetIx>,
}

impl AmbientPresets {
    pub fn of(book: &WeatherBook) -> Self {
        let ix = |types: &[WeatherType]| types.iter().filter_map(|t| book.preset(&t.preset_id())).collect();
        Self { storm: ix(&STORM), rain: ix(&RAIN) }
    }
}

/// The (storm, rain) strengths at `hours` (game hours since the epoch) over `climates` and their
/// spatial weights: each climate's blend, the `PRECIP` channel's weight of the presets in
/// `presets`, weighted and normalised by the weights' sum; clamped to 0..1. No climate: (0, 0).
pub fn shares(book: &WeatherBook, state: &WeatherState, climates: &[(ClimateIx, f32)], hours: f64, presets: &AmbientPresets) -> (f32, f32) {
    let total: f32 = climates.iter().map(|(_, w)| w.max(0.0)).sum();
    if total <= 0.0 || !total.is_finite() {
        return (0.0, 0.0);
    }
    let (mut storm, mut rain) = (0.0f32, 0.0f32);
    for (p, ch) in state.blend_at(book, climates, hours) {
        if presets.storm.contains(&p) {
            storm += ch[PRECIP];
        } else if presets.rain.contains(&p) {
            rain += ch[PRECIP];
        }
    }
    (storm.clamp(0.0, 1.0), rain.clamp(0.0, 1.0))
}

/// The game hour of `t` on `cal` (0 up to its hours per day), as `NightEdges::is_night_at` reads it.
pub fn hour_of(cal: &CalendarView, t: GameInstant) -> f32 {
    let day = cal.day_ms().max(1);
    #[expect(clippy::cast_precision_loss, reason = "a day's milliseconds fit f64 exactly")]
    let frac = (t.0 % day) as f64 / day as f64;
    #[expect(clippy::cast_possible_truncation, reason = "an hour of the day")]
    let hour = (frac * f64::from(cal.hours_per_day())) as f32;
    hour
}

/// What the reader keeps between ticks: the presets of the loaded book and the last exterior site.
#[derive(Resource, Clone, Debug, Default)]
pub struct AmbientReader {
    pub presets: AmbientPresets,
    /// The last non-empty `WeatherSite` climates.
    pub climates: Vec<(ClimateIx, f32)>,
    /// The last shares read (storm, rain).
    pub last: (f32, f32),
    /// The weather over the player's place, patches included (indoors: outside the door).
    pub weather: Option<PresetIx>,
}

/// `FixedUpdate`, before [`AiAmbientSystems::Edges`]: the keys for this tick (module docs).
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)]
pub fn read_ambient(
    clock: Res<GameClock>,
    weather: (Option<Res<WeatherRecords>>, Option<Res<WorldWeather>>, Option<Res<WeatherSite>>, Option<Res<WorldWeatherMap>>),
    settings: Option<Res<AiAmbientSettings>>,
    mut reader: ResMut<AmbientReader>,
    mut ambient: ResMut<AiAmbient>,
) {
    let (records, world, site, map) = weather;
    if let Some(site) = site.as_deref()
        && !site.climates.is_empty()
        && site.climates[..] != reader.climates[..]
    {
        reader.climates = site.climates.to_vec();
    }
    let (storm, rain) = match (records.as_ref(), world.as_deref()) {
        (Some(records), Some(world)) => {
            if records.is_changed() || reader.presets == AmbientPresets::default() {
                reader.presets = AmbientPresets::of(&records.0);
            }
            let hours = clock.now.hours();
            // The patches of a travelling weather pass over the player's place, indoors too.
            let over = map.map(|m| m.under_patches(&records.0, &world.0, &reader.climates, hours));
            let site = over.as_deref().unwrap_or(&reader.climates);
            let weather = world.0.prevailing(&records.0, site, hours);
            let shares = shares(&records.0, &world.0, site, hours, &reader.presets);
            reader.weather = weather;
            shares
        }
        _ => (0.0, 0.0),
    };
    reader.last = (storm, rain);
    let hour = hour_of(ambient.calendar(), clock.now);
    let cfg = settings.as_deref().map(|s| s.keys).unwrap_or_default();
    let _ = ambient.read(AmbientInput { storm, rain, hour }, &cfg, clock.now);
}

/// `FixedUpdate`, after [`read_ambient`]: what it is like outside, for what people say (`world.weather`, `world.raining`,
/// `world.night`, Morrowind's own weather condition). Written only when it changes.
#[allow(clippy::needless_pass_by_value)]
pub fn tell_the_talk(reader: Res<AmbientReader>, ambient: Res<AiAmbient>, records: Option<Res<WeatherRecords>>, rpg: Option<ResMut<Rpg>>) {
    let (Some(keys), Some(mut rpg)) = (ambient.keys(), rpg) else { return };
    let weather = reader.weather.zip(records.as_deref()).map(|(p, records)| records.0.preset_id(p));
    let told = rpg.outside();
    if (told.weather.as_ref(), told.raining, told.night) != (weather, keys.rain, keys.night) {
        let outside = Outside { weather: weather.cloned(), raining: keys.rain, night: keys.night };
        rpg.set_outside(outside);
    }
}

/// `FixedUpdate`, before the walkers' hosts: what falls (the frame's precipitation kinds and weather tags) for the NPCs'
/// everyday gestures. Like the camera's weather it is kept while the camera is indoors.
#[allow(clippy::needless_pass_by_value)]
pub fn read_falling(current: Option<Res<CurrentWeather>>, records: Option<Res<WeatherRecords>>, mut falling: ResMut<Falling>) {
    let (Some(current), Some(records)) = (current.filter(|c| c.valid), records) else { return };
    let frame = &current.frame;
    let now = Falling(frame.precip.iter().map(|p| (records.0.precip_id(p.kind).clone(), p.intensity)).chain(frame.tags.iter().cloned()).collect());
    falling.set_if_neq(now);
}

/// What [`AiAmbient`]'s rules are made of, kept so a test level can add its own shelterers and lamp round
/// and rebuild them (the AI lab, `level::ai_lab`, AIL-2b1).
#[derive(Resource, Clone, Debug)]
pub struct AmbientBuild {
    pub shelterers: std::collections::BTreeSet<sf_ai::ActorKey>,
    /// Lamplighter and its lamps, one per town round of the lamp rounds file (rebuilt on a reload).
    pub rounds: Vec<(sf_ai::ActorKey, Vec<sf_world::PlacementId>)>,
    /// Rounds placed outside the record db's cells (the AI lab's), kept by a reload.
    pub placed_rounds: Vec<(sf_ai::ActorKey, Vec<sf_world::PlacementId>)>,
    pub cal: CalendarView,
    /// Street lamps dark by day (`mw.rules.ai.lamps_dark_by_day`, `AI27g`).
    pub dark_by_day: bool,
    /// The held torches' day cycle (`HeldDayCycle`): the night edges.
    pub cycle: DayCycle,
}

impl AmbientBuild {
    /// The free-time rules: the held torches' night, the shelterers, every round.
    #[must_use]
    pub fn ambient(&self) -> AiAmbient {
        let rules = self.rounds.iter().chain(&self.placed_rounds).cloned().fold(
            MorrowindAmbientRules::new(night_edges(self.cycle), self.shelterers.clone()).with_dark_by_day(self.dark_by_day),
            |rules, (lighter, lamps)| rules.with_round(lighter, lamps),
        );
        AiAmbient::new(rules, self.cal.clone())
    }
}

/// The AI's calendar: the content's main calendar, else the default one (the sky's fallback too).
///
/// # Errors
/// Neither validates.
pub fn ai_calendar(db: &RecordDb) -> Result<CalendarView, sf_calendar::CalendarError> {
    CalendarView::new(&sf_calendar::main_calendar(db)).or_else(|_| CalendarView::new(&Calendar::default()))
}

/// The last lamp rounds file that parsed (module docs, "Live reload").
#[derive(Resource, Clone, Debug, Default)]
pub struct LampRoundsFile(pub LampRoundsData);

/// The record db the town rounds resolve against until records reload (`LiveRecords` then).
#[derive(Resource, Clone)]
pub struct AmbientDb(pub Arc<RecordDb>);

/// The lamp rounds file from `vfs` ([`mw_ai::lamp_rounds::PATH`]), the embedded copy when the VFS lacks it or there
/// is none.
///
/// # Errors
/// The file does not read or parse.
pub fn lamp_rounds_data(vfs: Option<&Vfs>) -> Result<LampRoundsData, String> {
    let path = VfsPath::new(mw_ai::lamp_rounds::PATH).expect("a valid path");
    match vfs.map(|v| v.read(&path)) {
        Some(Ok(bytes)) => {
            let text = String::from_utf8(bytes).map_err(|e| format!("{path}: {e}"))?;
            LampRoundsData::parse(&text).map_err(|e| format!("{path}: {e}"))
        }
        Some(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("{path}: {e}")),
        _ => LampRoundsData::builtin().map_err(|e| format!("builtin {path}: {e}")),
    }
}

/// The towns' rounds of `data` over `db`, one log line per round and a warning per town refused.
pub fn town_rounds(data: &LampRoundsData, db: &RecordDb) -> Vec<(sf_ai::ActorKey, Vec<sf_world::PlacementId>)> {
    let rounds = data.resolve(db);
    for round in &rounds.rounds {
        info!("ai ambient: {} lamp round, {} lamps", round.town, round.lamps.len());
    }
    for (town, why) in &rounds.skipped {
        warn!("ai ambient: {town} has no lamp round ({why:?})");
    }
    rounds.rounds.into_iter().map(|r| (r.lamplighter, r.lamps)).collect()
}

/// Rebuilds the town rounds when their file or the records change (module docs, "Live reload").
#[allow(clippy::needless_pass_by_value)]
pub fn reload_lamp_rounds(
    mut commands: Commands,
    mut data: MessageReader<DataChanged>,
    mut records: MessageReader<RecordsChanged>,
    mut file: ResMut<LampRoundsFile>,
    build: Option<ResMut<AmbientBuild>>,
    dbs: (Option<Res<LiveRecords>>, Option<Res<AmbientDb>>),
) {
    let mut dirty = false;
    for changed in data.read() {
        if !changed.files.iter().any(|f| f.eq_ignore_ascii_case(mw_ai::lamp_rounds::PATH)) {
            continue;
        }
        match lamp_rounds_data(Some(&changed.vfs)) {
            Ok(parsed) => {
                file.0 = parsed;
                dirty = true;
            }
            Err(e) => warn!("ai ambient: {e}; kept the lamp rounds from before"),
        }
    }
    // Every message read (no short-circuit), so none is seen again next frame.
    dirty |= records.read().fold(false, |any, r| any | r.errors.is_empty());
    let Some(mut build) = build.filter(|_| dirty) else { return };
    let db = match dbs {
        (Some(live), _) => live.0.clone(),
        (None, Some(db)) => db.0.clone(),
        (None, None) => {
            warn!("ai ambient: no record db to resolve the lamp rounds against; kept them");
            return;
        }
    };
    build.rounds = town_rounds(&file.0, &db);
    commands.insert_resource(build.ambient());
}

/// The id of `mw.rules.ai.lamps_dark_by_day` in the store.
#[derive(Resource, Clone, Copy, Debug)]
pub struct DarkByDaySwitch(pub Id<bool>);

/// The switch changed: the rules are rebuilt with it (module docs, "Dark by day").
#[allow(clippy::needless_pass_by_value)]
pub fn sync_dark_by_day(mut commands: Commands, switch: Res<DarkByDaySwitch>, tunables: Res<Tunables>, build: Option<ResMut<AmbientBuild>>) {
    let Some(mut build) = build else { return };
    let dark = tunables.read(switch.0);
    if build.dark_by_day != dark {
        build.dark_by_day = dark;
        commands.insert_resource(build.ambient());
    }
}

/// [`AiAmbient`] and the walkers' [`AmbientShelters`] from `db` (module docs), [`read_ambient`] and
/// [`reload_lamp_rounds`]. `vfs`: where the lamp rounds file is read (`None`: the embedded copy).
/// The night edges are the app's `HeldDayCycle` at this call (absent: vanilla).
pub fn add(app: &mut App, db: &RecordDb, vfs: Option<&Vfs>) {
    let index = AmbientIndex::build(db);
    let cal = match ai_calendar(db) {
        Ok(cal) => cal,
        Err(e) => {
            warn!("ai ambient: no valid calendar ({e}); NPC free time is off");
            return;
        }
    };
    info!(
        "ai ambient: {} shelterers, {} public interiors, {} vetoed",
        index.shelterers.len(),
        index.public.len(),
        index.vetoed.values().sum::<usize>()
    );
    let data = lamp_rounds_data(vfs).unwrap_or_else(|e| {
        warn!("ai ambient: {e}; no lamp rounds");
        LampRoundsData::default()
    });
    let switch = app.add_tunable(&LAMPS_DARK_BY_DAY).id();
    let dark_by_day = app.world().resource::<Tunables>().read(switch);
    let cycle = app.world().get_resource::<HeldDayCycle>().copied().unwrap_or_default().0;
    let build = AmbientBuild { shelterers: index.shelterers, rounds: town_rounds(&data, db), placed_rounds: Vec::new(), cal, dark_by_day, cycle };
    app.add_message::<DataChanged>().add_message::<RecordsChanged>();
    app.insert_resource(build.ambient())
        .insert_resource(build)
        .insert_resource(LampRoundsFile(data))
        .insert_resource(AmbientShelters::new(index.public))
        .insert_resource(DarkByDaySwitch(switch))
        .init_resource::<AmbientReader>()
        .add_systems(
            FixedUpdate,
            (
                (read_ambient, tell_the_talk).chain().before(AiAmbientSystems::Edges).run_if(resource_exists::<GameClock>),
                read_falling.before(HostSystems::Gesture).run_if(resource_exists::<Falling>),
            ),
        )
        // Every frame: two empty message reads when nothing changed (a combined `on_message` condition would
        // short-circuit one reader, Bevy's `SystemCondition::or` docs).
        .add_systems(Update, (reload_lamp_rounds, sync_dark_by_day.run_if(tunable_changed(switch))));
}

#[cfg(test)]
#[path = "ai_ambient_tests.rs"]
mod tests;
