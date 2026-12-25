//! `evaluate`: the climates around the camera at a time → one
//! [`WeatherFrame`] for the renderer, wind, audio and gameplay.

use std::f32::consts::TAU;

use glam::{DVec2, Vec2};
use smallvec::SmallVec;

use sf_atmos::fog::KOSCHMIEDER;
use sf_atmos::{CloudWeather, FogSettings};
use sf_records::RecordId;
use sf_sky::{KeyCurve, Weather};
use sf_wind::{Wind, WindSource};

use crate::book::{BookPreset, ClimateIx, PrecipIx, PresetIx, WeatherBook};
use crate::hash::{self, salt};
use crate::map::ClimateRaster;
use crate::records::{BoltTerms, CloudTerms, FogTerms, Lightning, SurfaceRates};
use crate::state::{Blend, CHANNELS, CLOUDS, CUES, FOG, PRECIP, SKY, WIND, WeatherState};
use crate::storm::Storms;
use crate::strike::{StrikeLand, StrikePoint};

/// Strike rates are capped here (the thinning bound of the schedule), per game hour.
pub const LIGHTNING_CAP_PER_HOUR: f32 = 120.0;
/// Candidate strikes are drawn per bucket of this many game hours.
pub(crate) const LIGHTNING_BUCKET_HOURS: f64 = 1.0 / 30.0;
/// A frame step longer than this (sleep, time skip) reports no strikes.
const LIGHTNING_MAX_SPAN_HOURS: f64 = 1.0;
/// Default width of the region border blend, meters.
pub const BORDER_BAND_M: f32 = 256.0;
/// Visibility without fog or precipitation, meters.
pub const MAX_VISIBILITY_M: f32 = 100_000.0;

/// What `evaluate` needs besides the records and the state.
#[derive(Clone, Copy, Debug)]
pub struct WeatherInput<'a> {
    /// Game time, hours since the clock's epoch (`GameInstant::hours`).
    pub hours: f64,
    /// The previous evaluation's `hours` (lightning reports strikes in `[prev_hours, hours)`).
    pub prev_hours: f64,
    /// Hour of the day (time-of-day curves).
    pub hour_of_day: f32,
    /// Camera altitude above sea level, meters (visibility).
    pub altitude: f32,
    /// Climates at the camera with spatial weights ([`border_blend`]); empty
    /// for no weather (interiors).
    pub climates: &'a [(ClimateIx, f32)],
}

/// One precipitation kind at an intensity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrecipFrame {
    pub kind: PrecipIx,
    pub intensity: f32,
}

/// A sound loop at a volume.
#[derive(Clone, Debug, PartialEq)]
pub struct CueFrame {
    pub sound: RecordId,
    pub volume: f32,
    /// A climate (region) ambient loop rather than a weather loop.
    pub region: bool,
}

/// A climate's one-shot ambience set that is on, at a volume (the set's
/// own × spatial climate weight × the weather's `climate_ambience`). The
/// audio layer schedules its draws: `book.climate_record(climate).one_shots[set]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OneShotFrame {
    pub climate: ClimateIx,
    /// Index into the climate's `one_shots`.
    pub set: usize,
    pub volume: f32,
}

/// A lightning strike in this frame's time step.
#[derive(Clone, Debug, PartialEq)]
pub struct LightningStrike {
    /// Game hours.
    pub time: f64,
    pub climate: ClimateIx,
    /// Direction from the camera, radians from +X toward +Z.
    pub azimuth: f32,
    pub distance_m: f32,
    pub flash: f32,
    /// Flash fade-out, real seconds ([`crate::Lightning::fade_s`]).
    pub fade_s: f32,
    /// Thunder sound, delayed by `distance_m / 343` real seconds.
    pub thunder: Option<RecordId>,
    /// Draws its bolt and its strokes.
    pub seed: u64,
    /// World X, Z when it is placed in the world (else it is camera-relative).
    pub pos: Option<DVec2>,
    /// What it hits; `None`: the flash stays in the cloud.
    pub foot: Option<StrikePoint>,
    /// Altitude of the cloud base there.
    pub cloud_base_m: f32,
    pub bolt: BoltTerms,
}

/// Speed of sound for thunder delays, m/s.
pub const SPEED_OF_SOUND: f32 = 343.0;

impl LightningStrike {
    /// Real seconds from the flash to the thunder: `distance_m / 343`.
    pub fn thunder_delay_s(&self) -> f32 {
        self.distance_m.max(0.0) / SPEED_OF_SOUND
    }

    /// Thunder loudness, `(0, 1]`: full within 500 m, then falling as
    /// 1/distance (a floor of 0.1 so far storms still rumble).
    pub fn thunder_volume(&self) -> f32 {
        (500.0 / self.distance_m.max(500.0)).max(0.1)
    }

    /// The strokes of its flash (the same for every peer).
    pub fn strokes(&self) -> crate::Strokes {
        crate::Strokes::new(&self.bolt.strokes, self.seed, self.fade_s)
    }

    /// Seen from `camera` (world X, Z): its azimuth and distance.
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn seen_from(&mut self, at: DVec2, camera: DVec2) {
        let d = at - camera;
        self.pos = Some(at);
        self.azimuth = d.y.atan2(d.x) as f32;
        self.distance_m = d.length() as f32;
    }
}

/// A climate's storm wind source and how strongly it is on (0..1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StormFrame {
    pub climate: ClimateIx,
    pub source: WindSource,
    pub strength: f32,
}

/// Everything the weather drives, for one frame.
#[derive(Clone, Debug, PartialEq)]
pub struct WeatherFrame {
    /// Sky medium, cloud cover dimming, and the ground wind target
    /// (`sky.wind`; `sf_wind_bevy::WindField.state.wind`).
    pub sky: Weather,
    pub clouds: CloudWeather,
    /// The sculpted clouds its weathers bring themselves ([`crate::CloudTerms::forms`]): the heaviest such weather's, and how
    /// much of the sky's weather has some, 0..1.
    pub own_forms: Option<sf_atmos::OwnForms>,
    pub own_share: f32,
    /// Weather part of the fog; look fields are `FogSettings::default()`.
    pub fog: FogSettings,
    pub precip: Vec<PrecipFrame>,
    pub surface: SurfaceRates,
    pub lightning: Vec<LightningStrike>,
    /// Current mean strike rate, per game hour.
    pub lightning_per_hour: f32,
    pub cues: Vec<CueFrame>,
    pub one_shots: Vec<OneShotFrame>,
    pub tags: Vec<(RecordId, f32)>,
    pub storms: Vec<StormFrame>,
    /// Meteorological visibility at the camera (Koschmieder), meters.
    pub visibility_m: f32,
    /// Cap on the precipitation's lean from vertical, degrees (the presets'
    /// `wind.precip_tilt_max_deg`, blended like the wind). Presentation only.
    pub precip_tilt_max_deg: f32,
    /// The middle of the presets' mean wind speed ranges (`wind.speed`), blended like the wind, m/s:
    /// the wind's speed without its slow wander (`sky.wind` wanders inside the ranges). For hosts
    /// that want the weather's steady speed, such as a sea state (WA-10).
    pub wind_mid_speed: f32,
}

impl Default for WeatherFrame {
    fn default() -> Self {
        Self {
            sky: Weather::default(),
            clouds: CloudWeather { coverage: 0.0, cirrus: 0.0, ..CloudWeather::default() },
            own_forms: None,
            own_share: 0.0, // tunables: const (runtime state: no weather)
            fog: FogSettings::default(),
            precip: Vec::new(),
            surface: SurfaceRates::default(),
            lightning: Vec::new(),
            lightning_per_hour: 0.0,
            cues: Vec::new(),
            one_shots: Vec::new(),
            tags: Vec::new(),
            storms: Vec::new(),
            visibility_m: MAX_VISIBILITY_M,
            precip_tilt_max_deg: crate::UNCAPPED_DEG,
            wind_mid_speed: 0.0, // tunables: const (runtime state: the blended mean wind speed, computed every frame)
        }
    }
}

impl WeatherFrame {
    /// The ground wind target.
    pub fn wind(&self) -> &Wind {
        &self.sky.wind
    }
}

/// Spatial weight of the camera's own climate at `distance_m` inside it
/// from the nearest border: ½ on the border, 1 from half the band in, a
/// smoothstep between. The neighbor gets the rest, so crossing a border
/// is a continuous crossfade.
pub fn border_weight(distance_m: f32, band_m: f32) -> f32 {
    let half = (0.5 * band_m).max(1e-3);
    let t = (distance_m / half).clamp(0.0, 1.0);
    0.5 + 0.5 * t * t * (3.0 - 2.0 * t)
}

/// The climates at a point `distance_m` inside `own` from its border with `neighbor`.
pub fn border_blend(own: ClimateIx, neighbor: Option<ClimateIx>, distance_m: f32, band_m: f32) -> SmallVec<[(ClimateIx, f32); 2]> {
    let mut out = SmallVec::new();
    match neighbor {
        Some(n) if n != own => {
            let w = border_weight(distance_m, band_m);
            out.push((own, w));
            if w < 1.0 {
                out.push((n, 1.0 - w));
            }
        }
        _ => out.push((own, 1.0)),
    }
    out
}

fn by_hour(curve: &KeyCurve, hour: f32) -> f32 {
    if curve.keys().is_empty() { 1.0 } else { curve.sample(hour) }
}

/// Mean wind of `preset` in `climate` at `t`: speed and direction wander
/// inside the preset's ranges (smooth in time).
#[allow(clippy::many_single_char_names)]
fn preset_wind(book: &WeatherBook, state: &WeatherState, climate_key: u64, p: &BookPreset, t: f64) -> Vec2 {
    let w = &p.record.wind;
    let key = climate_key ^ p.key.rotate_left(17);
    let period = crate::records::WindTerms::WANDER_HOURS;
    let s = hash::value_noise(state.seed, key, salt::WIND_SPEED, t, period);
    let d = hash::value_noise(state.seed, key, salt::WIND_DIR, t, period);
    let speed = w.speed[0] + (w.speed[1] - w.speed[0]) * s;
    let own = (w.direction_deg + w.direction_jitter_deg * (2.0 * d - 1.0)).to_radians();
    // Under a main weather the wind blows the way its patches go; a weather with a fixed direction keeps it.
    let angle = state.drift(book, t).filter(|_| w.direction_jitter_deg > 0.0).unwrap_or(own);
    Vec2::new(angle.cos(), angle.sin()) * speed
}

/// The weather at the camera (allocating convenience over [`evaluate_into`]).
pub fn evaluate(book: &WeatherBook, state: &WeatherState, input: &WeatherInput) -> WeatherFrame {
    let mut frame = WeatherFrame::default();
    evaluate_into(book, state, input, &mut frame);
    frame
}

#[derive(Default)]
struct Acc {
    clouds: CloudTerms,
    /// Weight of the weathers with sculpted clouds of their own, and the heaviest one's.
    w_own: f32,
    own: Option<(sf_atmos::OwnForms, f32)>,
    fog: FogTerms,
    haze: f32,
    dust: f32,
    dust_tint: glam::Vec3,
    dimming: f32,
    deck_light: [f32; 2],
    sun_breaks: f32,
    deck_shadow: f32,
    deck_sun: f32,
    eye_dark: f32,
    fog_light: f32,
    glare: f32,
    /// Ambient tint of the presets that have one, and their sky weight.
    ambient_tint: glam::Vec3,
    w_ambient: f32,
    cloud_ambient: f32,
    /// Night sky hue of the presets that have one, and their sky weight.
    night_sky_tint: glam::Vec3,
    w_night_sky: f32,
    /// Moonlight hue of the presets that have one, and their sky weight (N3).
    moonlight_tint: glam::Vec3,
    w_moonlight: f32,
    w_clouds: f32,
    w_sky: f32,
    w_fog: f32,
    wind: Vec2,
    /// Σ mid speed · weight (`WeatherFrame::wind_mid_speed`).
    wind_mid: f32,
    gustiness: f32,
    w_wind: f32,
    gust_length: (f32, f32),
    precip_tilt: f32,
}

macro_rules! add_scaled {
    ($acc:expr, $src:expr, $w:expr; $($f:ident),*) => { $( $acc.$f += $src.$f * $w; )* };
}

macro_rules! scale {
    ($acc:expr, $s:expr; $($f:ident),*) => { $( $acc.$f *= $s; )* };
}

/// Evaluates into `frame`, reusing its allocations.
#[allow(clippy::too_many_lines)]
pub fn evaluate_into(book: &WeatherBook, state: &WeatherState, input: &WeatherInput, frame: &mut WeatherFrame) {
    frame.precip.clear();
    frame.lightning.clear();
    frame.cues.clear();
    frame.one_shots.clear();
    frame.tags.clear();
    frame.storms.clear();

    // Per-climate blends, spatially weighted; patches lie over the climates (`patch::over`, patches first).
    let mut drawn: SmallVec<[(ClimateIx, f32, Blend); 4]> = SmallVec::new();
    for &(c, w) in input.climates {
        if w <= 0.0 {
            continue;
        }
        let blend = state.blend(book, c, input.hours);
        if !blend.is_empty() {
            drawn.push((c, w, blend));
        }
    }
    let total: f32 = drawn.iter().map(|b| b.1).sum();
    if total <= 0.0 {
        let d = WeatherFrame::default();
        frame.sky = d.sky;
        frame.clouds = d.clouds;
        (frame.own_forms, frame.own_share) = (None, 0.0);
        frame.fog = d.fog;
        frame.surface = d.surface;
        frame.lightning_per_hour = 0.0;
        frame.visibility_m = d.visibility_m;
        frame.precip_tilt_max_deg = d.precip_tilt_max_deg;
        return;
    }

    let mut acc = Acc { clouds: zero_clouds(), fog: zero_fog(), ..Acc::default() };
    acc.gust_length = (0.0, Wind::default().gust_length);
    let mut surface = SurfaceRates::default();
    let mut lightning_rate = 0.0;
    let site: SmallVec<[(ClimateIx, f32); 4]> = drawn.iter().map(|d| (d.0, d.1)).collect();
    let is_patch = |c: ClimateIx| book.patch_windows(c).is_some();
    let ground: f32 = site.iter().filter(|e| !is_patch(e.0)).map(|e| e.1).sum();
    let shares = crate::patch::over(&site, |c| book.patch_windows(c));
    // What the patches do to the climates' ambience and storm wind.
    let (mut patch_hush, mut patch_storm) = (0.0, 0.0);
    for (c, wc) in &shares {
        let Some((_, weight, blend)) = drawn.iter().find(|d| d.0 == *c) else { continue };
        let climate = book.c(*c);
        let lies_over = ground > 0.0 && is_patch(*c);
        // The climate's part of the place, patches or not.
        let part = if ground > 0.0 { weight / ground } else { weight / total };
        let mut storm = 0.0;
        // How much of the climate's ambience the weather hushes (cue channel).
        let mut hush = 0.0;
        for (p, w) in blend {
            let bp = book.p(*p);
            let rec = &bp.record;
            let mut w = *w;
            for (x, share) in w.iter_mut().zip(wc) {
                *x *= share;
            }
            // Continuous channels.
            add_scaled!(acc.clouds, rec.clouds, w[CLOUDS]; coverage, cloud_type, density, wetness, storm, erosion, base, thickness, speed, cirrus, cirrus_height);
            // Valley fog (weather/fog.md "Valley fog"): while it is on, a weather that lies in the low ground
            // keeps a share of its sky-wide fog and swaps its low deck for the one above the fog.
            let valley = Some(&rec.fog.valley).filter(|v| book.valley_fog && v.density > 0.0);
            if let Some(deck) = valley.and_then(|v| v.deck) {
                acc.clouds.base += (deck.base - rec.clouds.base) * w[CLOUDS];
                acc.clouds.thickness += (deck.thickness - rec.clouds.thickness) * w[CLOUDS];
                acc.clouds.density += (deck.density - rec.clouds.density) * w[CLOUDS];
            }
            acc.w_clouds += w[CLOUDS];
            if let Some(own) = bp.own_forms {
                acc.w_own += w[CLOUDS];
                if acc.own.is_none_or(|(_, heaviest)| w[CLOUDS] > heaviest) {
                    acc.own = Some((own, w[CLOUDS]));
                }
            }
            acc.haze += rec.sky.haze * by_hour(&rec.sky.haze_by_hour, input.hour_of_day) * w[SKY];
            acc.dust += rec.sky.dust * w[SKY];
            acc.dust_tint += rec.sky.dust_tint * w[SKY];
            acc.dimming += rec.sky.overcast_dimming * w[SKY];
            for (sum, v) in acc.deck_light.iter_mut().zip(rec.sky.deck_light) {
                *sum += v * w[SKY];
            }
            add_scaled!(acc, rec.sky, w[SKY]; sun_breaks, deck_shadow, deck_sun, eye_dark);
            acc.fog_light += rec.sky.fog_light * w[SKY];
            acc.glare += rec.sky.sun_glare * w[SKY];
            acc.cloud_ambient += by_hour(&rec.sky.cloud_ambient_by_hour, input.hour_of_day) * w[SKY];
            if let Some(tint) = rec.sky.ambient_tint(input.hour_of_day) {
                acc.ambient_tint += tint * w[SKY];
                acc.w_ambient += w[SKY];
            }
            if let Some(tint) = rec.sky.night_sky_tint(input.hour_of_day) {
                acc.night_sky_tint += tint * w[SKY];
                acc.w_night_sky += w[SKY];
            }
            if let Some(tint) = rec.sky.moonlight_tint(input.hour_of_day) {
                acc.moonlight_tint += tint * w[SKY];
                acc.w_moonlight += w[SKY];
            }
            acc.w_sky += w[SKY];
            let f = &rec.fog;
            let hf = by_hour(&f.height_by_hour, input.hour_of_day);
            let bf = by_hour(&f.banks_by_hour, input.hour_of_day);
            let keep = valley.map_or(1.0, |v| v.height_share.clamp(0.0, 1.0));
            let hf = hf * keep;
            acc.fog.height_density += f.height_density * hf * w[FOG];
            acc.fog.bank_density += f.bank_density * bf * keep * w[FOG];
            acc.fog.valley.density += valley.map_or(0.0, |v| v.density) * bf * w[FOG];
            acc.fog.valley.falloff += f.valley.falloff * w[FOG];
            acc.fog.valley.lift += f.valley.lift * w[FOG];
            // The precipitation share blends by the fog each weather brings (a share of a density).
            acc.fog.precip_share += f.precip_share.clamp(0.0, 1.0) * f.height_density * hf * w[FOG];
            add_scaled!(acc.fog, f, w[FOG]; height_falloff, height_base, bank_falloff, bank_coverage, albedo, phase_g, ambient);
            acc.w_fog += w[FOG];
            acc.wind += preset_wind(book, state, climate.key, bp, input.hours) * w[WIND];
            acc.wind_mid += f32::midpoint(rec.wind.speed[0], rec.wind.speed[1]) * w[WIND];
            acc.gustiness += rec.wind.gustiness * w[WIND];
            acc.w_wind += w[WIND];
            acc.precip_tilt += rec.wind.precip_tilt_max_deg * w[WIND];
            if w[WIND] > acc.gust_length.0 {
                acc.gust_length = (w[WIND], rec.wind.gust_length);
            }
            storm += rec.wind.storm * w[WIND];
            hush += (1.0 - rec.climate_ambience.clamp(0.0, 1.0)) * w[CUES];
            // Discrete channels: each preset's contribution on its own.
            for &(kind, intensity) in &bp.precip {
                let x = intensity * w[PRECIP];
                match frame.precip.iter_mut().find(|e| e.kind == kind) {
                    Some(e) => e.intensity += x,
                    None => frame.precip.push(PrecipFrame { kind, intensity: x }),
                }
            }
            add_scaled!(surface, rec.surface, w[PRECIP]; wet, puddle, snow, ash, drying);
            if let Some(l) = &rec.lightning {
                lightning_rate += l.per_hour.min(LIGHTNING_CAP_PER_HOUR) * w[PRECIP];
            }
            for (tag, strength) in &rec.tags {
                add_named(&mut frame.tags, tag, strength * w[PRECIP]);
            }
            for cue in &rec.cues {
                add_cue(&mut frame.cues, &cue.sound, cue.volume * w[CUES], false);
            }
        }
        if lies_over {
            patch_hush += hush;
            patch_storm += storm;
            continue;
        }
        storm += patch_storm * part;
        let ambience = (part * (1.0 - patch_hush) - hush).max(0.0);
        for cue in &climate.record.cues {
            add_cue(&mut frame.cues, &cue.sound, cue.volume * ambience, true);
        }
        for (set, s) in climate.record.one_shots.iter().enumerate() {
            let volume = s.volume * ambience;
            if volume > 1e-6 && !s.sounds.is_empty() {
                frame.one_shots.push(OneShotFrame { climate: *c, set, volume });
            }
        }
        if let Some(source) = climate.record.storm_source
            && storm > 0.0
        {
            frame.storms.push(StormFrame { climate: *c, source, strength: storm });
        }
    }
    frame.precip.retain(|e| e.intensity > 1e-6);
    frame.cues.retain(|e| e.volume > 1e-6);
    frame.tags.retain(|e| e.1 > 1e-6);

    let norm = |w: f32| if w > 0.0 { 1.0 / w } else { 0.0 };
    let (nc, ns, nf, nw) = (norm(acc.w_clouds), norm(acc.w_sky), norm(acc.w_fog), norm(acc.w_wind));
    let wind = Wind { velocity: acc.wind * nw, gustiness: acc.gustiness * nw, gust_length: acc.gust_length.1 };
    let direction = wind.velocity.try_normalize().unwrap_or(Vec2::X);
    let mut clouds = acc.clouds;
    scale!(clouds, nc; coverage, cloud_type, density, wetness, storm, erosion, base, thickness, speed, cirrus, cirrus_height);
    frame.clouds = clouds.to_weather(direction);
    (frame.own_forms, frame.own_share) = (acc.own.filter(|o| o.1 > 0.0).map(|o| o.0), acc.w_own * nc);
    let mut fog = acc.fog;
    scale!(fog, nf; height_density, bank_density, height_falloff, height_base, bank_falloff, bank_coverage, albedo, phase_g, ambient);
    scale!(fog.valley, nf; density, falloff, lift);
    fog.precip_share = if fog.height_density > 0.0 { (fog.precip_share * nf / fog.height_density).clamp(0.0, 1.0) } else { 0.0 };
    frame.fog = fog.to_settings(wind.velocity);
    frame.sky = Weather {
        cloud_cover: frame.clouds.mean_cover(),
        overcast_dimming: acc.dimming * ns,
        deck_light: if acc.w_sky > 0.0 { acc.deck_light.map(|v| v * ns) } else { [1.0; 2] },
        sun_breaks: acc.sun_breaks * ns,
        deck_shadow: if acc.w_sky > 0.0 { acc.deck_shadow * ns } else { sf_sky::DECK_SHADOW },
        deck_sun: if acc.w_sky > 0.0 { acc.deck_sun * ns } else { 1.0 },
        eye_dark: if acc.w_sky > 0.0 { acc.eye_dark * ns } else { 1.0 },
        fog_light: if acc.w_sky > 0.0 { acc.fog_light * ns } else { 1.0 },
        haze: acc.haze * ns,
        dust: acc.dust * ns,
        dust_tint: acc.dust_tint * ns,
        sun_glare: if acc.w_sky > 0.0 { acc.glare * ns } else { 1.0 },
        ambient_tint: (acc.w_ambient > 0.0).then(|| acc.ambient_tint / acc.w_ambient),
        cloud_ambient: if acc.w_sky > 0.0 { acc.cloud_ambient * ns } else { 1.0 },
        night_sky_tint: (acc.w_night_sky > 0.0).then(|| acc.night_sky_tint / acc.w_night_sky),
        moonlight_tint: (acc.w_moonlight > 0.0).then(|| acc.moonlight_tint / acc.w_moonlight),
        wind,
    };
    frame.surface = surface;
    frame.precip_tilt_max_deg = if acc.w_wind > 0.0 { acc.precip_tilt * nw } else { crate::UNCAPPED_DEG };
    frame.wind_mid_speed = acc.wind_mid * nw;
    frame.lightning_per_hour = lightning_rate;

    // Standing in the low ground: the valley fog at its full density.
    let mut extinction = frame.fog.extinction_at(input.altitude, 0.0) + frame.fog.valley.density;
    for e in &frame.precip {
        extinction += book.precip_kind(e.kind).extinction.max(0.0) * e.intensity;
    }
    frame.visibility_m = if extinction > 0.0 { (KOSCHMIEDER / extinction).min(MAX_VISIBILITY_M) } else { MAX_VISIBILITY_M };

    for (c, wc) in &shares {
        strikes(book, state, *c, wc[PRECIP], input.prev_hours, input.hours, &mut frame.lightning);
    }
    frame.lightning.sort_by(|a, b| a.time.total_cmp(&b.time));
}

fn zero_clouds() -> CloudTerms {
    CloudTerms {
        genus: None,
        coverage: 0.0,
        cloud_type: 0.0,
        density: 0.0,
        wetness: 0.0,
        storm: 0.0,
        erosion: 0.0,
        base: 0.0,
        thickness: 0.0,
        speed: 0.0,
        cirrus: 0.0,
        cirrus_height: 0.0,
        forms: None,
    }
}

fn zero_fog() -> FogTerms {
    FogTerms {
        height_density: 0.0,
        height_falloff: 0.0,
        height_base: 0.0,
        bank_density: 0.0,
        bank_falloff: 0.0,
        bank_coverage: 0.0,
        albedo: glam::Vec3::ZERO,
        phase_g: 0.0,
        ambient: 0.0,
        valley: crate::ValleyFogTerms { falloff: 0.0, lift: 0.0, ..crate::ValleyFogTerms::default() },
        ..FogTerms::default()
    }
}

fn add_named(list: &mut Vec<(RecordId, f32)>, id: &RecordId, x: f32) {
    match list.iter_mut().find(|e| e.0 == *id) {
        Some(e) => e.1 += x,
        None => list.push((id.clone(), x)),
    }
}

fn add_cue(list: &mut Vec<CueFrame>, sound: &RecordId, volume: f32, region: bool) {
    match list.iter_mut().find(|e| e.sound == *sound && e.region == region) {
        Some(e) => e.volume += volume,
        None => list.push(CueFrame { sound: sound.clone(), volume, region }),
    }
}

/// Lightning strike rate of a blend, per game hour (precipitation channel).
fn strike_rate(book: &WeatherBook, blend: &[(PresetIx, [f32; CHANNELS])]) -> (f32, Option<PresetIx>) {
    let mut rate = 0.0;
    let mut heaviest = (0.0, None);
    for (p, w) in blend {
        if let Some(l) = &book.p(*p).record.lightning {
            let r = l.per_hour.min(LIGHTNING_CAP_PER_HOUR) * w[PRECIP];
            rate += r;
            if r > heaviest.0 {
                heaviest = (r, Some(*p));
            }
        }
    }
    (rate, heaviest.1)
}

/// Strikes of `climate` in `[from, to)`: a non-homogeneous Poisson process
/// by thinning (Lewis and Shedler 1979). Candidates arrive at the cap rate,
/// drawn per fixed time bucket from the hash (Poisson count, uniform
/// times); each is kept with probability `rate(t) / cap`. Deterministic and
/// independent of frame boundaries.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
#[allow(clippy::many_single_char_names)]
fn strikes(book: &WeatherBook, state: &WeatherState, climate: ClimateIx, weight: f32, from: f64, to: f64, out: &mut Vec<LightningStrike>) {
    if to <= from || to - from > LIGHTNING_MAX_SPAN_HOURS {
        return;
    }
    let key = book.c(climate).key;
    let cap = f64::from(LIGHTNING_CAP_PER_HOUR);
    let mean = cap * LIGHTNING_BUCKET_HOURS;
    let first = (from / LIGHTNING_BUCKET_HOURS).floor() as i64;
    let last = (to / LIGHTNING_BUCKET_HOURS).floor() as i64;
    for b in first..=last {
        let n = poisson(mean, hash::unit(hash::hash(state.seed, key, salt::STRIKE_COUNT, b as u64)));
        for i in 0..n {
            let h = hash::hash(state.seed, key, salt::STRIKE, (b as u64).wrapping_mul(64).wrapping_add(i));
            let time = (b as f64 + hash::unit(h)) * LIGHTNING_BUCKET_HOURS;
            if time < from || time >= to {
                continue;
            }
            let blend = state.blend(book, climate, time);
            let (rate, heaviest) = strike_rate(book, &blend);
            let Some(p) = heaviest else { continue };
            if hash::unit(hash::mix(h ^ 1)) * cap >= f64::from(rate * weight) {
                continue;
            }
            let l = book.p(p).record.lightning.as_ref().expect("heaviest has lightning");
            let thunder = thunder(l, h);
            let d = hash::unit(hash::mix(h ^ 3)) as f32;
            out.push(LightningStrike {
                time,
                climate,
                azimuth: hash::unit(hash::mix(h ^ 2)) as f32 * TAU,
                distance_m: l.distance_m[0] + (l.distance_m[1] - l.distance_m[0]) * d,
                flash: l.flash,
                fade_s: l.fade_s,
                thunder,
                seed: h,
                pos: None,
                foot: None,
                cloud_base_m: cloud_base(book, &blend),
                bolt: l.bolt,
            });
        }
    }
}

/// The thunder of the strike `seed`.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn thunder(l: &Lightning, seed: u64) -> Option<RecordId> {
    (!l.thunder.is_empty()).then(|| l.thunder[(hash::mix(seed ^ 4) % l.thunder.len() as u64) as usize].clone())
}

/// The cloud base of a blend, meters (cloud channel).
pub(crate) fn cloud_base(book: &WeatherBook, blend: &[(PresetIx, [f32; CHANNELS])]) -> f32 {
    let (sum, weight) = blend.iter().fold((0.0, 0.0), |(s, n), (p, w)| (s + book.p(*p).record.clouds.base * w[CLOUDS], n + w[CLOUDS]));
    if weight > 0.0 { sum / weight } else { 0.0 }
}

/// Poisson-distributed count with mean `lambda` by CDF inversion (capped at 63).
pub(crate) fn poisson(lambda: f64, u: f64) -> u64 {
    let mut p = (-lambda).exp();
    let mut cdf = p;
    let mut k = 0;
    while u > cdf && k < 63 {
        k += 1;
        #[allow(clippy::cast_precision_loss)]
        let kf = k as f64;
        p *= lambda / kf;
        cdf += p;
    }
    k
}

/// Cell size of the world strike grid, meters.
pub const WORLD_STRIKE_CELL_M: f64 = 2000.0;
/// How far from the camera world strikes are placed, meters (storms past it are the clouds' business).
pub const WORLD_STRIKE_RADIUS_M: f64 = 16_000.0;

/// What world strikes hit: the same for every peer.
#[derive(Clone, Copy, Default)]
pub struct StrikeGround<'a> {
    /// `None`: not known (yet), the flashes stay in the clouds.
    pub land: Option<&'a dyn StrikeLand>,
    /// Added to the weather's cloud bases, meters (a per-world setting).
    pub cloud_base_lift_m: f32,
}

/// A strike called by a spell, a quest or a test: at `at` (world X, Z), hitting exactly the altitude `altitude`, or
/// seeking the highest place around when `None`. Its looks and its cloud base are those of the weather of `climate` at
/// `time`, or of the storm that drifts over `at` (the default lightning where that weather has none).
#[allow(clippy::too_many_arguments)]
pub fn called_strike(
    book: &WeatherBook,
    state: &WeatherState,
    ground: &StrikeGround,
    climate: ClimateIx,
    camera: DVec2,
    time: f64,
    (at, altitude): (DVec2, Option<f32>),
    seed: u64,
) -> LightningStrike {
    // The storm it comes from may be one that drifts over the place.
    let blend = state.blend_at(book, &state.site_under_patches(book, &[(climate, 1.0)], at, time), time);
    let l = strike_rate(book, &blend).1.and_then(|p| book.p(p).record.lightning.clone()).unwrap_or_default();
    let cloud_base_m = cloud_base(book, &blend) + ground.cloud_base_lift_m;
    let foot = match altitude {
        Some(y) => Some(StrikePoint { pos: at, ground: y, top: y }),
        None => ground.land.and_then(|land| crate::strike::pick(&l.bolt.seek, land, seed, at, cloud_base_m)),
    };
    let mut strike = LightningStrike {
        time,
        climate,
        azimuth: 0.0,
        distance_m: 0.0,
        flash: l.flash,
        fade_s: l.fade_s,
        thunder: thunder(&l, seed),
        seed,
        pos: None,
        foot,
        cloud_base_m,
        bolt: l.bolt,
    };
    strike.seen_from(foot.map_or(at, |f| f.pos), camera);
    strike
}

/// Strikes placed in world space (`WE4e`): a pure function of the seed, the
/// time bucket and the grid cell (thinned like [`strikes`] by the rate of the
/// climate that owns the spot), so co-op peers agree without messages. The
/// disk of radius [`WORLD_STRIKE_RADIUS_M`] around `camera` carries the
/// climates' rate in total (`lightning_per_hour` is per disk, as for the
/// camera's own frame). Each strike's azimuth and distance are from `camera`.
/// With a `ground` it seeks the highest place around its spot ([`crate::strike`]);
/// where none lies under the cloud it stays at its spot, inside the cloud.
/// Patches of travelling weather have their own ([`crate::storm`]); the climates strike as far as patches leave them room.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, clippy::many_single_char_names, clippy::too_many_arguments)]
pub fn world_strikes(
    book: &WeatherBook,
    state: &WeatherState,
    raster: &ClimateRaster,
    ground: &StrikeGround,
    camera: DVec2,
    from: f64,
    to: f64,
    out: &mut Vec<LightningStrike>,
) {
    if to <= from || to - from > LIGHTNING_MAX_SPAN_HOURS {
        return;
    }
    let cap = f64::from(LIGHTNING_CAP_PER_HOUR);
    let disk = std::f64::consts::PI * WORLD_STRIKE_RADIUS_M * WORLD_STRIKE_RADIUS_M;
    let mean = cap * LIGHTNING_BUCKET_HOURS * WORLD_STRIKE_CELL_M * WORLD_STRIKE_CELL_M / disk;
    let c0 = ((camera - DVec2::splat(WORLD_STRIKE_RADIUS_M)) / WORLD_STRIKE_CELL_M).floor();
    let n = (2.0 * WORLD_STRIKE_RADIUS_M / WORLD_STRIKE_CELL_M) as i64 + 1;
    let first = (from / LIGHTNING_BUCKET_HOURS).floor() as i64;
    let last = (to / LIGHTNING_BUCKET_HOURS).floor() as i64;
    let storms = Storms::new(book, state, raster, from, to);
    storms.strikes(ground, camera, from, to, out);
    for iz in 0..n {
        for ix in 0..n {
            let (cx, cz) = (c0.x as i64 + ix, c0.y as i64 + iz);
            let key = hash::mix((cx as u64) ^ hash::mix(cz as u64));
            for b in first..=last {
                let count = poisson(mean, hash::unit(hash::hash(state.seed, key, salt::STRIKE_COUNT, b as u64)));
                for i in 0..count {
                    let h = hash::hash(state.seed, key, salt::STRIKE, (b as u64).wrapping_mul(64).wrapping_add(i));
                    let time = (b as f64 + hash::unit(h)) * LIGHTNING_BUCKET_HOURS;
                    if time < from || time >= to {
                        continue;
                    }
                    let pos = DVec2::new(
                        (cx as f64 + hash::unit(hash::mix(h ^ 5))) * WORLD_STRIKE_CELL_M,
                        (cz as f64 + hash::unit(hash::mix(h ^ 6))) * WORLD_STRIKE_CELL_M,
                    );
                    if pos.distance(camera) > WORLD_STRIKE_RADIUS_M {
                        continue;
                    }
                    let site = raster.site_at(pos);
                    let Some(&(climate, weight)) = site.iter().max_by(|a, b| a.1.total_cmp(&b.1)) else { continue };
                    let blend = state.blend(book, climate, time);
                    let (rate, heaviest) = strike_rate(book, &blend);
                    let Some(p) = heaviest else { continue };
                    // The shares under patches are asked last: most candidates have fallen away by then.
                    let kept = hash::unit(hash::mix(h ^ 1)) * cap;
                    if kept >= f64::from(rate * weight) || kept >= f64::from(rate * weight * storms.room(pos, time)) {
                        continue;
                    }
                    let l = book.p(p).record.lightning.as_ref().expect("heaviest has lightning");
                    let thunder = thunder(l, h);
                    let cloud_base_m = cloud_base(book, &blend) + ground.cloud_base_lift_m;
                    let foot = ground.land.and_then(|land| crate::strike::pick(&l.bolt.seek, land, h, pos, cloud_base_m));
                    let mut strike = LightningStrike {
                        time,
                        climate,
                        azimuth: 0.0,
                        distance_m: 0.0,
                        flash: l.flash,
                        fade_s: l.fade_s,
                        thunder,
                        seed: h,
                        pos: None,
                        foot,
                        cloud_base_m,
                        bolt: l.bolt,
                    };
                    strike.seen_from(foot.map_or(pos, |f| f.pos), camera);
                    out.push(strike);
                }
            }
        }
    }
}
