//! NPC free time's keys from the game's weather and clock (slice `AI27d3`,
//! `superfargoth/docs/specs/ai-freetime.md` section 1): who shelters and where, at load; the storm,
//! rain and night keys every fixed tick.
//!
//! - **At load** ([`add`], with the walkers): `mw_ai::AmbientIndex::build` over the record db gives
//!   the shelterers and the public interiors; `sf_ai_bevy::AiAmbient` gets
//!   `MorrowindAmbientRules` with the held torches' night ([`night_edges`] of `DayCycle::default()`:
//!   dusk 19, dawn 6 in vanilla, `mw_actors::held::exterior_dark`), so lamps and torches light at
//!   the same hour, on the content's calendar (the one the sky uses); the walkers get
//!   `mw_walkers_bevy::ambient::AmbientShelters`. The towns' lamp rounds (`AI27f`,
//!   `mw_ai::lamp_rounds` over `bevyrrowind/data/ai/lamp_rounds.ron`) join the rules: one line per
//!   town, a warning for a town the content refuses.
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
//! Without weather records (none loaded) the shares read 0: the night key still moves.

use bevy::prelude::*;
use mw_actors::held::DayCycle;
use mw_ai::{AmbientIndex, LampRounds, LampRoundsData, MorrowindAmbientRules};
use mw_walkers_bevy::ambient::AmbientShelters;
use mw_weather::WeatherType;
use sf_ai::{AmbientInput, NightEdges};
use sf_ai_bevy::{AiAmbient, AiAmbientSettings, AiAmbientSystems};
use sf_calendar::{Calendar, CalendarView};
use sf_records::RecordDb;
use sf_sky_bevy::{GameClock, GameInstant};
use sf_weather_bevy::sf_weather::{ClimateIx, PRECIP, PresetIx, WeatherBook, WeatherState};
use sf_weather_bevy::{WeatherRecords, WeatherSite, WorldWeather};

/// The presets whose share is the storm strength.
pub const STORM: [WeatherType; 3] = [WeatherType::Ashstorm, WeatherType::Blight, WeatherType::Blizzard];
/// The presets whose share is the rain strength.
pub const RAIN: [WeatherType; 2] = [WeatherType::Rain, WeatherType::Thunderstorm];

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
    for (climate, w) in climates {
        let w = w.max(0.0);
        for (p, ch) in state.blend(book, *climate, hours) {
            if presets.storm.contains(&p) {
                storm += w * ch[PRECIP];
            } else if presets.rain.contains(&p) {
                rain += w * ch[PRECIP];
            }
        }
    }
    ((storm / total).clamp(0.0, 1.0), (rain / total).clamp(0.0, 1.0))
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
}

/// `FixedUpdate`, before [`AiAmbientSystems::Edges`]: the keys for this tick (module docs).
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)]
pub fn read_ambient(
    clock: Res<GameClock>,
    weather: (Option<Res<WeatherRecords>>, Option<Res<WorldWeather>>, Option<Res<WeatherSite>>),
    settings: Option<Res<AiAmbientSettings>>,
    mut reader: ResMut<AmbientReader>,
    mut ambient: ResMut<AiAmbient>,
) {
    let (records, world, site) = weather;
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
            shares(&records.0, &world.0, &reader.climates, clock.now.hours(), &reader.presets)
        }
        _ => (0.0, 0.0),
    };
    reader.last = (storm, rain);
    let hour = hour_of(ambient.calendar(), clock.now);
    let cfg = settings.as_deref().map(|s| s.keys).unwrap_or_default();
    let _ = ambient.read(AmbientInput { storm, rain, hour }, &cfg, clock.now);
}

/// What [`AiAmbient`]'s rules are made of, kept so a test level can add its own shelterers and lamp round
/// and rebuild them (the AI lab, `level::ai_lab`, AIL-2b1).
#[derive(Resource, Clone, Debug)]
pub struct AmbientBuild {
    pub shelterers: std::collections::BTreeSet<sf_ai::ActorKey>,
    /// Lamplighter and its lamps, one per round.
    pub rounds: Vec<(sf_ai::ActorKey, Vec<sf_world::PlacementId>)>,
    pub cal: CalendarView,
}

impl AmbientBuild {
    /// The free-time rules: the held torches' night, the shelterers, every round.
    #[must_use]
    pub fn ambient(&self) -> AiAmbient {
        let rules = self.rounds.iter().cloned().fold(
            MorrowindAmbientRules::new(night_edges(DayCycle::default()), self.shelterers.clone()),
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

/// [`AiAmbient`] and the walkers' [`AmbientShelters`] from `db` (module docs) and [`read_ambient`].
pub fn add(app: &mut App, db: &RecordDb) {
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
    let rounds = match LampRoundsData::builtin() {
        Ok(data) => data.resolve(db),
        Err(e) => {
            warn!("ai ambient: {e}; no lamp rounds");
            LampRounds::default()
        }
    };
    for round in &rounds.rounds {
        info!("ai ambient: {} lamp round, {} lamps", round.town, round.lamps.len());
    }
    for (town, why) in &rounds.skipped {
        warn!("ai ambient: {town} has no lamp round ({why:?})");
    }
    let build = AmbientBuild {
        shelterers: index.shelterers,
        rounds: rounds.rounds.into_iter().map(|r| (r.lamplighter, r.lamps)).collect(),
        cal,
    };
    app.insert_resource(build.ambient())
        .insert_resource(build)
        .insert_resource(AmbientShelters::new(index.public))
        .init_resource::<AmbientReader>()
        .add_systems(
            FixedUpdate,
            read_ambient.before(AiAmbientSystems::Edges).run_if(resource_exists::<GameClock>),
        );
}

#[cfg(test)]
#[path = "ai_ambient_tests.rs"]
mod tests;
