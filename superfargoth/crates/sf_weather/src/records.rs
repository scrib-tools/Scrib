//! The weather records: presets, climates and precipitation kinds. Plain
//! serde data, registered as `sf_records` kinds ([`crate::register_kinds`]),
//! so adapters generate them and mods patch them field by field.
//!
//! Durations are in **game hours** (the sky clock), so time scale and
//! sleeping work. Speeds are m/s, lengths meters, densities 1/m.

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use sf_atmos::{CloudWeather, FogBanks, FogLayer, FogSettings};
use sf_records::RecordId;
use sf_sky::KeyCurve;
use sf_wind::{Wind, WindSource};

/// Record kind names.
pub const PRESET_KIND: &str = "weather.preset";
pub const CLIMATE_KIND: &str = "weather.climate";
pub const PRECIP_KIND: &str = "weather.precip";
/// The record kind of a cloud genus (CL-7).
pub const GENUS_KIND: &str = "weather.cloud_genus";
/// The record kind of a sculpted cloud form (weather/cloud-forms.md).
pub const FORM_KIND: &str = "weather.cloud_form";

/// A part of a transition, as fractions `[start, end]` of its duration;
/// the channel's progress is a smoothstep across it (lead/lag).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub start: f32,
    pub end: f32,
}

impl Window {
    pub const fn new(start: f32, end: f32) -> Self {
        Self { start, end }
    }

    /// Progress of the channel at transition fraction `s` (0..1, C1).
    pub fn ramp(self, s: f32) -> f32 {
        let (a, b) = (self.start.clamp(0.0, 1.0), self.end.clamp(0.0, 1.0));
        if s >= b {
            return 1.0;
        }
        if s <= a {
            return 0.0;
        }
        let t = (s - a) / (b - a);
        t * t * (3.0 - 2.0 * t)
    }
}

/// When each channel changes during a transition *into* this preset
/// (`*_out`: while it leaves, for the discrete channels). Defaults
/// (weather.md): clouds lead (0-60 %), wind in the middle (20-80 %),
/// precipitation and fog lag (40-100 %); precipitation and its sound stop
/// early when leaving (0-60 %), so rain clears before the sky does.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TransitionTiming {
    pub clouds: Window,
    pub sky: Window,
    pub wind: Window,
    pub fog: Window,
    /// Precipitation, lightning, surface rates and tags fading in.
    pub precipitation: Window,
    /// The same fading out when this preset is the one leaving.
    pub precipitation_out: Window,
    pub cues: Window,
    pub cues_out: Window,
}

impl Default for TransitionTiming {
    fn default() -> Self {
        Self {
            clouds: Window::new(0.0, 0.6),
            sky: Window::new(0.0, 0.6),
            wind: Window::new(0.2, 0.8),
            fog: Window::new(0.4, 1.0),
            precipitation: Window::new(0.4, 1.0),
            precipitation_out: Window::new(0.0, 0.6),
            cues: Window::new(0.4, 1.0),
            cues_out: Window::new(0.0, 0.6),
        }
    }
}

/// The volumetric cloud layer and the high layer (`sf_atmos::CloudWeather`
/// as data; the direction comes from the wind).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CloudTerms {
    /// The cloud genus record (`weather.cloud_genus`) that shapes this weather's clouds (CL-7): the
    /// book sets `cloud_type` to its position on the type axis, and the density reads its profile
    /// and multipliers there. `None`, or an unknown id (a warning): `cloud_type` stands.
    pub genus: Option<RecordId>,
    pub coverage: f32,
    /// 0 flat stratus, 1 piled cumulus.
    pub cloud_type: f32,
    pub density: f32,
    pub wetness: f32,
    pub storm: f32,
    pub erosion: f32,
    /// Layer base, meters above sea level.
    pub base: f32,
    pub thickness: f32,
    /// Wind speed at cloud altitude, m/s (direction: the ground wind's).
    pub speed: f32,
    pub cirrus: f32,
    pub cirrus_height: f32,
    /// Sculpted clouds of this weather's own, in place of its genus's ([`CloudGenus::forms`]); `None`: the genus's. The
    /// usual clouds (forms off) stay the genus's.
    pub forms: Option<WeatherForms>,
}

/// The sculpted clouds a weather brings itself ([`CloudTerms::forms`]; `sf_atmos::OwnForms`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherForms {
    /// The bodies ([`CloudForm`] records), one drawn for each place in the sky; all of them sheets or none.
    pub shapes: Vec<RecordId>,
    /// Width of a place against the common one (`sky.clouds.forms.cell_m`).
    pub size: f32,
    /// They lie along the cloud wind (the form's x downwind) instead of turned at random.
    pub aligned: bool,
    /// How much the shape noise carves them, and the detail noise their edges (1: as any cloud, 0: smooth).
    pub carve: f32,
    pub detail: f32,
    /// How many times longer than wide the carving noise is along the form's x: ice fibres (1: round).
    pub stretch: f32,
}

impl Default for WeatherForms {
    fn default() -> Self {
        // tunables: const (a record's field defaults: as any cloud; the values are data, weather/clouds.ron)
        Self { shapes: Vec::new(), size: 1.0, aligned: false, carve: 1.0, detail: 1.0, stretch: 1.0 }
    }
}

impl CloudTerms {
    /// From a cloud weather (e.g. an `sf_atmos::CloudPreset` genus).
    pub fn from_weather(w: &CloudWeather) -> Self {
        Self {
            genus: None,
            coverage: w.coverage,
            cloud_type: w.cloud_type,
            density: w.density,
            wetness: w.wetness,
            storm: w.storm,
            erosion: w.erosion,
            base: w.base,
            thickness: w.thickness,
            speed: w.wind.length(),
            cirrus: w.cirrus,
            cirrus_height: w.cirrus_height,
            forms: None,
        }
    }

    /// The renderer's cloud weather, moving along `direction` (unit X, Z).
    pub fn to_weather(&self, direction: Vec2) -> CloudWeather {
        CloudWeather {
            coverage: self.coverage,
            cloud_type: self.cloud_type,
            density: self.density,
            wetness: self.wetness,
            storm: self.storm,
            erosion: self.erosion,
            base: self.base,
            thickness: self.thickness,
            wind: direction * self.speed,
            cirrus: self.cirrus,
            cirrus_height: self.cirrus_height,
        }
    }
}

impl Default for CloudTerms {
    fn default() -> Self {
        Self::from_weather(&CloudWeather::default())
    }
}

/// A cloud genus (CL-7, RDR2's cloud height LUT as data): a position on the type axis, the
/// height-profile knots and multipliers on the global cloud look. Weathers name one in
/// [`CloudTerms::genus`]; the book resamples all of them into [`sf_atmos::GenusTable`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CloudGenus {
    /// Where on the type axis, 0 stratiform .. 1 cumuliform (the `cloud_type` sense).
    pub position: f32,
    /// Height fractions of the profile: bottom in/out, top in/out.
    pub profile: [f32; 4],
    /// Multiplier on the global edge sharpness.
    pub sharpness: f32,
    /// Multiplier on the curl displacement (wispiness).
    pub wispiness: f32,
    /// Multiplier on the detail erosion.
    pub erosion: f32,
    /// Multiplier on the global top narrowing.
    pub top_narrow: f32,
    /// Multiplier on the type jitter of the weather field (cell variety).
    pub variety: f32,
    /// How far the top spreads into an anvil, 0..1 (Nubis anvil bias; a cumulonimbus): 0 none.
    pub anvil: f32,
    /// The sculpted forms ([`CloudForm`] records) its clouds take while `sky.clouds.forms.enabled` is on; empty: the
    /// height profile always.
    pub forms: Vec<RecordId>,
}

impl Default for CloudGenus {
    fn default() -> Self {
        // tunables: const (a genus record's field defaults: identity multipliers, no anvil; the shapes are data, weather/clouds.ron)
        Self { position: 1.0, profile: sf_atmos::density2::PROFILE_CUMULUS, sharpness: 1.0, wispiness: 1.0, erosion: 1.0, top_narrow: 1.0, variety: 1.0, anvil: 0.0, forms: Vec::new() }
    }
}

impl CloudGenus {
    /// The table entry of this genus, its forms not resolved yet ([`crate::WeatherBook::set_genera`] does).
    pub fn entry(&self) -> sf_atmos::GenusEntry {
        let [a, b, c, d] = self.profile;
        // Knots stay ordered inside 0..1 so the profile never inverts.
        let (a, b, c, d) = (a.clamp(0.0, 1.0), b.clamp(a.clamp(0.0, 1.0), 1.0), c.clamp(0.0, 1.0), d.clamp(c.clamp(0.0, 1.0), 1.0));
        sf_atmos::GenusEntry {
            profile: [a, b, c, d],
            sharpness: self.sharpness.max(0.0),
            wispiness: self.wispiness.max(0.0),
            erosion: self.erosion.max(0.0),
            top_narrow: self.top_narrow.max(0.0),
            variety: self.variety.max(0.0),
            anvil: self.anvil.clamp(0.0, 1.0),
            forms: sf_atmos::FormSet::default(),
            form_share: 0.0,
        }
    }
}

/// A sculpted cloud body (`weather/cloud-forms.md`): groups of round puffs in a box as wide as the cloud's place in the
/// sky and as tall as its deck. Named by a genus ([`CloudGenus::forms`]); several variants are grown from each.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CloudForm {
    /// The deck height over the form's radius it is drawn for: what keeps a puff round.
    pub aspect: f32,
    /// How deep under the surface the cloud is full, form radii: small is hard, large is soft and more torn by the noise.
    pub edge: f32,
    /// How far the whole body is bent out of its round puffs, form radii.
    pub warp: f32,
    /// How deep the creases between the cauliflower lumps of its surface are, and how wide the largest lumps, form radii.
    pub lumps: f32,
    pub lump_size: f32,
    /// How far the body's ends hang below its middle, along x and z: deck heights at one form radius.
    pub bow: [f32; 2],
    /// A deck without gaps or walls that repeats across the sky, instead of one body in its place.
    pub sheet: bool,
    /// Solid cloud between two heights of the deck, its top moved by a long swell: (bottom, top, swell), deck heights.
    pub layer: Option<[f32; 3]>,
    pub groups: Vec<CloudFormGroup>,
}

impl Default for CloudForm {
    fn default() -> Self {
        // tunables: const (a record's field defaults; the shapes are data, weather/clouds.ron)
        Self { aspect: 1.0, edge: 0.1, warp: 0.0, lumps: 0.0, lump_size: 0.2, bow: [0.0; 2], sheet: false, layer: None, groups: Vec::new() }
    }
}

/// How a group's puffs spread (`sf_atmos::forms::FormSpread`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FormWithin {
    #[default]
    Box,
    Disc,
    Ring,
    Grid,
}

/// A group of puffs (`sf_atmos::forms::FormGroup`). Across: form radii, -1..1; up: deck heights, 0 base .. 1 top.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CloudFormGroup {
    pub count: u32,
    pub at: [f32; 3],
    pub spread: [f32; 3],
    pub within: FormWithin,
    /// For a `Grid`: nodes across and along the box (`count` puffs at each), how far every other row is set off and how far a
    /// puff strays from its node (in node distances), and the share of nodes left empty.
    pub grid: [u32; 2],
    pub stagger: f32,
    pub stray: f32,
    pub skip: f32,
    /// Radii of the smallest and the largest puff.
    pub radius: ([f32; 3], [f32; 3]),
    /// How much smaller puffs get toward the edge of the spread, 0..1.
    pub taper: f32,
    /// The puffs stand on the cloud's base instead of at `at`'s height.
    pub grounded: bool,
    /// How far neighbouring puffs melt into each other, form radii.
    pub blend: f32,
    /// Billows on each puff, and their smallest and largest size as a share of its width.
    pub billows: u32,
    pub billow_size: [f32; 2],
}

impl Default for CloudFormGroup {
    fn default() -> Self {
        // tunables: const (a record's field defaults: one plain puff; the shapes are data, weather/clouds.ron)
        Self { count: 1, at: [0.0; 3], spread: [0.0; 3], within: FormWithin::Box, grid: [1, 1], stagger: 0.0, stray: 0.0, skip: 0.0, radius: ([0.2; 3], [0.2; 3]), taper: 0.0, grounded: false, blend: 0.02, billows: 0, billow_size: [0.19, 0.53] }
    }
}

impl CloudForm {
    /// What the bake takes.
    pub fn recipe(&self) -> sf_atmos::FormRecipe {
        use sf_atmos::forms::{FormGroup, FormSpread};
        let groups = self.groups.iter().map(|g| FormGroup {
            count: g.count,
            at: g.at.into(),
            spread: g.spread.into(),
            within: match g.within {
                FormWithin::Box => FormSpread::Box,
                FormWithin::Disc => FormSpread::Disc,
                FormWithin::Ring => FormSpread::Ring,
                FormWithin::Grid => FormSpread::Grid,
            },
            grid: g.grid,
            stagger: g.stagger,
            stray: g.stray,
            skip: g.skip,
            radius: [g.radius.0.into(), g.radius.1.into()],
            taper: g.taper,
            grounded: g.grounded,
            blend: g.blend,
            billows: g.billows,
            billow_size: g.billow_size,
        });
        sf_atmos::FormRecipe {
            aspect: self.aspect,
            edge: self.edge,
            warp: self.warp,
            lumps: self.lumps,
            lump_size: self.lump_size,
            bow: self.bow.into(),
            sheet: self.sheet,
            layer: self.layer,
            groups: groups.collect(),
        }
    }
}

/// What the weather does to the sky medium (`sf_sky::Weather` minus the
/// cloud cover, which comes from the clouds).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkyTerms {
    pub haze: f32,
    pub dust: f32,
    pub dust_tint: Vec3,
    pub overcast_dimming: f32,
    /// What a thick deck leaves of the sun beyond its cover, sun low then high
    /// (`sf_sky::Weather::deck_light`; `[1, 1]`: all of it).
    pub deck_light: [f32; 2],
    /// How far the beam keeps the sun the deck takes, so its gaps light the ground (`sf_sky::Weather::sun_breaks`;
    /// `0`: none).
    pub sun_breaks: f32,
    /// With breaks: how much of the sun the deck's shadow takes from the land (`sf_sky::Weather::deck_shadow`), the light
    /// on the clouds (`deck_sun`) and the eye's share of its adaptation to the dark (`eye_dark`).
    pub deck_shadow: f32,
    pub deck_sun: f32,
    pub eye_dark: f32,
    /// Share of the day's light the fog scatters, the sun high (`sf_sky::Weather::fog_light`; `1`: all).
    pub fog_light: f32,
    /// Sun glare multiplier, `[0, 1]` (`sf_sky::Weather::sun_glare`).
    pub sun_glare: f32,
    /// Multiplier on `haze` over the hour of day (empty: 1), e.g. morning haze.
    pub haze_by_hour: KeyCurve,
    /// Tint of the sky's ambient floor over the hour of day
    /// (`sf_sky::Weather::ambient_tint`): linear R, G and B curves, luminance
    /// relative to the renderer's default tint (1 = same brightness). Any
    /// curve empty: this preset has no say (the renderer's default tint).
    pub ambient_tint_by_hour: [KeyCurve; 3],
    /// Brightness of the cloud deck's own light over the hour of day, relative to a reference
    /// overcast (`sf_sky::Weather::cloud_ambient`; empty: 1).
    pub cloud_ambient_by_hour: KeyCurve,
    /// Hue of the night sky's glow over the hour of day (`sf_sky::Weather::night_sky_tint`):
    /// linear R, G and B curves, only the hue counts. Any curve empty: no say (the floor's
    /// colour).
    pub night_sky_tint_by_hour: [KeyCurve; 3],
    /// Hue of the moonlight over the hour of day (`sf_sky::Weather::moonlight_tint`, N3):
    /// linear R, G and B curves, only the hue counts. Any curve empty: no say (the moons'
    /// tint).
    pub moonlight_tint_by_hour: [KeyCurve; 3],
}

impl SkyTerms {
    /// The ambient tint at `hour`, `None` when a channel's curve is empty.
    pub fn ambient_tint(&self, hour: f32) -> Option<Vec3> {
        rgb_at(&self.ambient_tint_by_hour, hour)
    }

    /// The night sky's hue at `hour`, `None` when a channel's curve is empty.
    pub fn night_sky_tint(&self, hour: f32) -> Option<Vec3> {
        rgb_at(&self.night_sky_tint_by_hour, hour)
    }

    /// The moonlight's hue at `hour`, `None` when a channel's curve is empty.
    pub fn moonlight_tint(&self, hour: f32) -> Option<Vec3> {
        rgb_at(&self.moonlight_tint_by_hour, hour)
    }
}

fn rgb_at([r, g, b]: &[KeyCurve; 3], hour: f32) -> Option<Vec3> {
    if r.keys().is_empty() || g.keys().is_empty() || b.keys().is_empty() {
        return None;
    }
    Some(Vec3::new(r.sample(hour), g.sample(hour), b.sample(hour)))
}

impl Default for SkyTerms {
    fn default() -> Self {
        let w = sf_sky::Weather::default();
        Self {
            haze: w.haze,
            dust: w.dust,
            dust_tint: w.dust_tint,
            overcast_dimming: w.overcast_dimming,
            deck_light: w.deck_light,
            sun_breaks: w.sun_breaks,
            deck_shadow: w.deck_shadow,
            deck_sun: w.deck_sun,
            eye_dark: w.eye_dark,
            fog_light: w.fog_light,
            sun_glare: w.sun_glare,
            haze_by_hour: KeyCurve::default(),
            ambient_tint_by_hour: Default::default(),
            cloud_ambient_by_hour: KeyCurve::default(),
            night_sky_tint_by_hour: Default::default(),
            moonlight_tint_by_hour: Default::default(),
        }
    }
}

/// Height fog and ground-fog banks (`sf_atmos::FogSettings`' weather part).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FogTerms {
    /// Height fog extinction at `height_base`, 1/m (0: none).
    pub height_density: f32,
    pub height_falloff: f32,
    pub height_base: f32,
    /// Ground-fog bank extinction at its base, 1/m (0: none).
    pub bank_density: f32,
    pub bank_falloff: f32,
    pub bank_coverage: f32,
    pub albedo: Vec3,
    pub phase_g: f32,
    pub ambient: f32,
    /// Share of the height fog that is the precipitation's own (rain fog), 0..1: it surrounds the player
    /// where it rains and lives under the rain cells farther out, so distant storms show through the rest
    /// (`sf_atmos::FogLocal`, WE-23). 0: all of it is the weather's sky-wide fog.
    pub precip_share: f32,
    /// Multiplier on the height fog over the hour of day (empty: 1).
    pub height_by_hour: KeyCurve,
    /// Multiplier on the banks over the hour of day (empty: 1), e.g. dawn banks.
    pub banks_by_hour: KeyCurve,
    /// Fog that lies in the low ground, per place (the fog map).
    pub valley: ValleyFogTerms,
}

/// A weather's valley fog (weather/fog.md "Valley fog"): full density up to `lift` over the local low
/// ground, thinning upward; over the hour it follows [`FogTerms::banks_by_hour`], the ground fog's curve.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ValleyFogTerms {
    /// Extinction inside it, 1/m (0: this weather has none).
    pub density: f32,
    /// Height over which it thins to 1/e, meters.
    pub falloff: f32,
    /// How far above the low ground it starts to thin, meters.
    pub lift: f32,
    /// Share of the weather's own sky-wide height fog and banks that stays while valley fog is on.
    pub height_share: f32,
    /// The cloud deck while valley fog is on (none: the weather's own). Goes with the switch
    /// `sky.fog.valley`: once the old look is dropped, it becomes the weather's `clouds`.
    pub deck: Option<DeckTerms>,
}

/// Where a deck hangs and how thick it is ([`CloudTerms`]' fields of the same names).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DeckTerms {
    pub base: f32,
    pub thickness: f32,
    pub density: f32,
}

impl Default for ValleyFogTerms {
    fn default() -> Self {
        let v = sf_atmos::ValleyFog::default();
        Self { density: 0.0, falloff: v.falloff, lift: v.lift, height_share: 1.0, deck: None } // tunables: const (a weather without valley fog; the values are the weather records')
    }
}

impl Default for FogTerms {
    fn default() -> Self {
        let f = FogSettings::default();
        Self {
            height_density: 0.0,
            height_falloff: f.height.falloff,
            height_base: f.height.base,
            bank_density: 0.0,
            bank_falloff: f.banks.layer.falloff,
            bank_coverage: f.banks.coverage,
            albedo: f.albedo,
            phase_g: f.phase_g,
            ambient: f.ambient,
            precip_share: 0.0,
            height_by_hour: KeyCurve::default(),
            banks_by_hour: KeyCurve::default(),
            valley: ValleyFogTerms::default(),
        }
    }
}

impl FogTerms {
    /// The fog settings with these terms; the look fields (bank tiles,
    /// march reach, sky distance) keep `FogSettings::default()`.
    pub fn to_settings(&self, wind: Vec2) -> FogSettings {
        let d = FogSettings::default();
        FogSettings {
            height: FogLayer { density: self.height_density, falloff: self.height_falloff, base: self.height_base },
            banks: FogBanks {
                layer: FogLayer { density: self.bank_density, falloff: self.bank_falloff, base: self.height_base },
                coverage: self.bank_coverage,
                ..d.banks
            },
            albedo: self.albedo,
            phase_g: self.phase_g,
            ambient: self.ambient,
            wind,
            // The reach is the renderer's (`sky.fog.precip_reach_m`); the weather gives the share.
            local: sf_atmos::FogLocal { share: self.precip_share, reach: 0.0 },
            valley: sf_atmos::ValleyFog { density: self.valley.density, falloff: self.valley.falloff, lift: self.valley.lift },
            ..d
        }
    }
}

/// One precipitation kind at an intensity (0..1 nominal; more is heavier).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PrecipTerm {
    pub kind: RecordId,
    pub intensity: f32,
}

/// Ground wind of a preset. Speed and direction wander slowly inside their
/// ranges (smooth value noise, [`WindTerms::WANDER_HOURS`]), so a long
/// spell of one weather isn't a frozen wind.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindTerms {
    /// Mean speed range at the reference height (10 m), m/s.
    pub speed: [f32; 2],
    pub gustiness: f32,
    /// Gust cell size, meters. Discrete in blends (the heavier preset's),
    /// since `sf_wind` snaps it to lattice divisors.
    pub gust_length: f32,
    /// Direction the wind blows toward, degrees from +X toward +Z.
    pub direction_deg: f32,
    /// Wander around `direction_deg`, ± degrees (0 locks it).
    pub direction_jitter_deg: f32,
    /// How much of the climate's storm source applies, 0..1 (e.g. a storm
    /// blowing away from a volcano).
    pub storm: f32,
    /// Cap on the precipitation's lean from vertical, degrees (soft:
    /// [`crate::drop_drift`]); [`crate::UNCAPPED_DEG`] = the physical lean.
    /// Presentation only.
    pub precip_tilt_max_deg: f32,
}

impl WindTerms {
    /// Lattice spacing of the speed and direction wander, game hours.
    pub const WANDER_HOURS: f64 = 3.0;
}

impl Default for WindTerms {
    fn default() -> Self {
        let w = Wind::default();
        Self {
            speed: [1.5, 3.5],
            gustiness: w.gustiness,
            gust_length: w.gust_length,
            direction_deg: 15.0,
            direction_jitter_deg: 60.0,
            storm: 0.0,
            precip_tilt_max_deg: crate::UNCAPPED_DEG,
        }
    }
}

/// Surface accumulation per game hour (fractions of full coverage); the
/// surface system integrates them. Rates add across blended presets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SurfaceRates {
    pub wet: f32,
    pub puddle: f32,
    pub snow: f32,
    pub ash: f32,
    /// Drying (wet and puddles) per hour.
    pub drying: f32,
}

/// Lightning of a preset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lightning {
    /// Mean strikes per game hour (capped at [`crate::LIGHTNING_CAP_PER_HOUR`]).
    pub per_hour: f32,
    /// Flash intensity scale.
    pub flash: f32,
    /// Flash fade-out, real seconds (a visual: it doesn't follow the game clock).
    pub fade_s: f32,
    /// Strike distance range from the camera, meters.
    pub distance_m: [f32; 2],
    /// Thunder sounds (one is picked per strike).
    pub thunder: Vec<RecordId>,
    /// How its bolts strike and look.
    pub bolt: BoltTerms,
}

impl Default for Lightning {
    fn default() -> Self {
        Self { per_hour: 12.0, flash: 1.0, fade_s: 0.25, distance_m: [300.0, 6_000.0], thunder: Vec::new(), bolt: BoltTerms::default() }
    }
}

/// The bolts of a [`Lightning`]: weather data and not settings, because co-op peers must draw the same bolt.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BoltTerms {
    pub shape: crate::BoltShape,
    pub strokes: crate::StrokeShape,
    pub seek: crate::StrikeSeek,
    /// Linear color of the bolt and of its light.
    pub tint: [f32; 3],
    /// The bolt goes on this far up into the cloud, fading out, meters.
    pub into_cloud_m: f32,
}

impl Default for BoltTerms {
    fn default() -> Self {
        Self {
            shape: crate::BoltShape::default(),
            strokes: crate::StrokeShape::default(),
            seek: crate::StrikeSeek::default(),
            tint: [0.85, 0.92, 1.0],
            into_cloud_m: 300.0, // tunables: const (default of a weather record field; a weather's `lightning.bolt` sets it)
        }
    }
}

/// A looping sound while the weather (or climate) is present.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cue {
    pub sound: RecordId,
    pub volume: f32,
}

/// Random one-shot ambience (a "scatterer": FMOD Studio's scatterer
/// instrument, Wwise random containers on a trigger rate, UE sound cues with
/// Random + Delay, region sound lists with chances): every `interval_s` (a
/// uniform draw in the range) one draw from `sounds`, where each entry's
/// chance is its probability per draw and the rest is silence.
///
/// Intervals are **real seconds**, not game hours: ambience density is
/// perceptual and mustn't follow the time scale. The audio layer schedules
/// draws ([`OneShotSet::next_interval_s`], [`OneShotSet::pick`]); the weather
/// only says which sets are on and how loud ([`crate::OneShotFrame`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OneShotSet {
    /// Sounds with their chance per draw (0..1). Chances summing above 1
    /// are normalized (no silence).
    pub sounds: Vec<(RecordId, f32)>,
    /// Time between draws, real seconds `[min, max]`.
    pub interval_s: [f32; 2],
    pub volume: f32,
}

impl Default for OneShotSet {
    fn default() -> Self {
        Self { sounds: Vec::new(), interval_s: [1.0, 5.0], volume: 1.0 }
    }
}

impl OneShotSet {
    /// The sound of one draw with `u` uniform in `[0, 1)`, or `None` (silence).
    pub fn pick(&self, u: f32) -> Option<&RecordId> {
        let total: f32 = self.sounds.iter().map(|(_, c)| c.max(0.0)).sum();
        let mut x = u * total.max(1.0);
        for (sound, chance) in &self.sounds {
            let c = chance.max(0.0);
            if x < c {
                return Some(sound);
            }
            x -= c;
        }
        None
    }

    /// Seconds until the next draw, with `u` uniform in `[0, 1)`.
    pub fn next_interval_s(&self, u: f32) -> f32 {
        let [a, b] = self.interval_s.map(|s| s.max(0.0));
        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
        lo + (hi - lo) * u
    }
}

/// One weather type.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherPreset {
    pub clouds: CloudTerms,
    pub sky: SkyTerms,
    pub fog: FogTerms,
    pub precipitation: Vec<PrecipTerm>,
    pub wind: WindTerms,
    pub surface: SurfaceRates,
    pub lightning: Option<Lightning>,
    pub cues: Vec<Cue>,
    /// How much of the climate's own ambience (its `cues` and `one_shots`)
    /// plays during this weather, 0..1 (e.g. birds hush in a storm). Fades
    /// on the cue channel.
    pub climate_ambience: f32,
    /// Gameplay tags with a strength (rules read them).
    pub tags: Vec<(RecordId, f32)>,
    pub transition: TransitionTiming,
}

impl Default for WeatherPreset {
    fn default() -> Self {
        Self {
            clouds: CloudTerms::default(),
            sky: SkyTerms::default(),
            fog: FogTerms::default(),
            precipitation: Vec::new(),
            wind: WindTerms::default(),
            surface: SurfaceRates::default(),
            lightning: None,
            cues: Vec::new(),
            climate_ambience: 1.0,
            tags: Vec::new(),
            transition: TransitionTiming::default(),
        }
    }
}

/// Region weather: which presets occur, how often the weather changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Climate {
    /// Relative chance of each preset at a change (needn't sum to 1).
    pub weights: Vec<(RecordId, f32)>,
    /// Range of time between changes, game hours.
    pub change_interval_hours: (f32, f32),
    /// Duration of a transition, game hours (clamped to the minimum interval).
    pub transition_hours: f32,
    /// A wind source that presets with `wind.storm > 0` switch on.
    pub storm_source: Option<WindSource>,
    /// Ambient loops of the region (played under the weather's own cues).
    pub cues: Vec<Cue>,
    /// Random one-shot ambience of the region (birds, insects, distant calls).
    pub one_shots: Vec<OneShotSet>,
    /// How mossy its stones, walls and trunks are, 0 (dry, bare) to 1 (moss.md in the framework's specs).
    pub moss: f32,
}

impl Default for Climate {
    fn default() -> Self {
        Self {
            weights: Vec::new(),
            change_interval_hours: (8.0, 16.0),
            transition_hours: 1.5,
            storm_source: None,
            cues: Vec::new(),
            one_shots: Vec::new(),
            moss: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrecipLook {
    #[default]
    Streak,
    Flake,
    Dust,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SurfaceChannel {
    #[default]
    None,
    Wet,
    Snow,
    Ash,
}

/// A precipitation kind (rain, snow, ash, ...). Kinds crossfade, never morph.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrecipKind {
    pub look: PrecipLook,
    /// m/s.
    pub fall_speed: f32,
    /// Streak/flake size range, meters.
    pub size: [f32; 2],
    /// VFS path of the texture.
    pub texture: String,
    /// What it does where it lands: (effect, from, full). The particle effect (`sf.fx.effect`) starts at the intensity `from` and is
    /// as much as its file says at `full`. Kinds that name the same one share it: their intensities add up.
    pub effects: Vec<(RecordId, f32, f32)>,
    pub accumulates: SurfaceChannel,
    /// Extinction at intensity 1, 1/m (heavy rain ≈ 2e-3: about 2 km
    /// visibility; snow and ash much more). Feeds `visibility_m`.
    pub extinction: f32,
    /// Linear rgb and opacity of the drops (lit by the sky's brightness).
    pub tint: [f32; 4],
}

impl Default for PrecipKind {
    fn default() -> Self {
        Self {
            look: PrecipLook::Streak,
            fall_speed: 7.0,
            size: [0.002, 0.004],
            texture: String::new(),
            effects: Vec::new(),
            accumulates: SurfaceChannel::Wet,
            extinction: 2e-3,
            tint: [0.55, 0.6, 0.65, 0.3],
        }
    }
}
