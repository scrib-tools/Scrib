//! Precipitation and sound cues from the frame (weather.md "WE3
//! as built (part 2b)").
//!
//! - [`apply_precip`]: `frame.precip` (up to [`sf_precip_bevy::SLOTS`]
//!   kinds, each kept in its slot while it falls so a crossfade never
//!   swaps boxes) and the ground wind into [`Precip`]; brightness from the
//!   sun's elevation, the overcast dimming and the lightning flash. The
//!   wind is [`PrecipWind`]'s: the frame's, low-passed, at drop height
//!   (the wind field's profile), and each slot's follow share is rescaled
//!   so its lean is [`sf_weather::drop_drift`]'s, capped by
//!   `frame.precip_tilt_max_deg` (the occlusion map reads the same velocity).
//! - [`emit_cues`]: [`WeatherSound`] messages: loop volumes on start, stop
//!   and change (the thunder's one-shots are `lightning`'s). Playing them is the host's
//!   (no audio backend in the workspace yet).

use bevy_ecs::prelude::*;
use bevy_math::Vec2;
use bevy_time::Time;
use sf_precip_bevy::{Precip, PrecipShape, PrecipSlot, SLOTS};
use sf_records::RecordId;
use sf_weather::{PrecipIx, PrecipKind, PrecipLook, PrecipWindFilter};
use sf_wind_bevy::WindField;

use crate::{CurrentWeather, LightningFlash, WeatherRecords};

/// Change of a loop's volume, or of how much an effect of the rain is played (`landing`), that is told on.
pub const CUE_STEP: f32 = 0.02;

/// A weather sound for the host's audio (messages; the weather never plays
/// sound itself).
#[derive(Message, Clone, Debug, PartialEq)]
pub enum WeatherSound {
    /// A loop's target volume; 0 stops it.
    Loop { sound: RecordId, volume: f32, region: bool },
    /// A one-shot (thunder) from `azimuth` (radians from +X toward +Z) at
    /// `distance_m`.
    OneShot { sound: RecordId, volume: f32, azimuth: f32, distance_m: f32 },
}

fn shape(look: PrecipLook) -> (PrecipShape, f32, f32) {
    // (shape, flutter m, wind share): flakes ride the wind, rain mostly falls.
    match look {
        PrecipLook::Streak => (PrecipShape::Streak, 0.0, 0.8),
        PrecipLook::Flake => (PrecipShape::Flake, 0.15, 1.0),
        // Blowing grit: wind streaks (owner: ash storms need visible blowing ash).
        PrecipLook::Dust => (PrecipShape::Streak, 0.3, 1.0),
    }
}

/// The drawn slot of a precipitation kind at `intensity`.
pub fn precip_slot(kind: &PrecipKind, intensity: f32) -> PrecipSlot {
    let (shape, flutter, wind_follow) = shape(kind.look);
    PrecipSlot {
        shape,
        intensity: intensity.clamp(0.0, 1.0),
        fall_speed: kind.fall_speed,
        size: kind.size,
        color: kind.tint.into(),
        flutter,
        wind_follow,
    }
}

/// The wind the precipitation leans in (presentation only; `sf_weather::PrecipWindFilter`).
#[derive(Resource, Clone, Debug)]
pub struct PrecipWind {
    /// `false`: the old lean (the frame's wind as is, no cap, no smoothing), for A/B
    /// (console `flip rain_slant_cap`). The filter keeps running, so a flip never jumps.
    pub slant_cap: bool,
    pub filter: PrecipWindFilter,
}

impl Default for PrecipWind {
    fn default() -> Self {
        Self { slant_cap: true, filter: PrecipWindFilter::default() }
    }
}

/// `slot` leaning in `wind` (m/s, at drop height): its follow share rescaled so its drift is
/// [`sf_weather::drop_drift`] of the followed wind, capped at `max_tilt_deg`.
pub fn capped_slot(mut slot: PrecipSlot, wind: Vec2, max_tilt_deg: f32) -> PrecipSlot {
    let u = wind.length();
    if u > 1e-4 {
        slot.wind_follow = sf_weather::drop_drift(u * slot.wind_follow, slot.fall_speed, max_tilt_deg) / u;
    }
    slot
}

/// Light on the drops: night floor to day by the sun's elevation (radians),
/// dimmed by overcast, plus the lightning flash.
pub fn precip_brightness(sun_elevation: f32, overcast_dimming: f32, flash: f32) -> f32 {
    let t = ((sun_elevation + 0.1) / 0.3).clamp(0.0, 1.0);
    let day = t * t * (3.0 - 2.0 * t);
    (0.04 + 0.96 * day) * (1.0 - 0.5 * overcast_dimming.clamp(0.0, 1.0)) + 1.5 * flash
}

/// Kinds into slots: a kind keeps its slot while it falls; new kinds take
/// free slots, the strongest first.
pub fn assign_slots(assigned: &mut [Option<PrecipIx>; SLOTS], falling: &[(PrecipIx, f32)]) {
    for a in assigned.iter_mut() {
        if a.is_some_and(|k| !falling.iter().any(|(f, i)| *f == k && *i > 0.0)) {
            *a = None;
        }
    }
    let mut order: Vec<_> = falling.iter().filter(|(_, i)| *i > 0.0).collect();
    order.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (k, _) in order {
        if assigned.contains(&Some(*k)) {
            continue;
        }
        if let Some(free) = assigned.iter_mut().find(|a| a.is_none()) {
            *free = Some(*k);
        }
    }
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
pub fn apply_precip(
    current: Res<CurrentWeather>,
    records: Res<WeatherRecords>,
    flash: Res<LightningFlash>,
    sky: Option<Res<sf_sky_bevy::CurrentSky>>,
    precip: Option<ResMut<Precip>>,
    time: Option<Res<Time>>,
    mut lean: ResMut<PrecipWind>,
    field: Option<Res<WindField>>,
    mut assigned: Local<[Option<PrecipIx>; SLOTS]>,
) {
    let Some(mut precip) = precip else { return };
    if !current.valid {
        return;
    }
    let frame = &current.frame;
    let target = frame.wind().velocity;
    let smoothed = lean.filter.update(target, time.map_or(0.0, |t| t.delta_secs()));
    let falling: Vec<(PrecipIx, f32)> = frame.precip.iter().map(|p| (p.kind, p.intensity)).collect();
    assign_slots(&mut assigned, &falling);
    let mut slots = [None; SLOTS];
    for (slot, kind) in slots.iter_mut().zip(assigned.iter()) {
        *slot = kind.and_then(|k| {
            let intensity = falling.iter().find(|(f, _)| *f == k)?.1;
            Some(precip_slot(records.0.precip_kind(k), intensity))
        });
    }
    let elevation = sky.map_or(1.0, |s| s.0.sun.elevation);
    let brightness = precip_brightness(elevation, frame.sky.overcast_dimming, flash.level);
    let wind = if lean.slant_cap {
        // The weather's wind is at the 10 m reference height: the drops see the profile's share.
        let profile = field.map_or(1.0, |f| f.frame().profile(sf_weather::DROP_HEIGHT_M));
        let wind = smoothed * profile;
        for slot in slots.iter_mut().flatten() {
            *slot = capped_slot(*slot, wind, frame.precip_tilt_max_deg);
        }
        wind
    } else {
        target
    };
    if precip.slots != slots || precip.wind != wind || (precip.brightness - brightness).abs() > 1e-3 {
        precip.slots = slots;
        precip.wind = wind;
        precip.brightness = brightness;
    }
}

/// Loop cues: a message when one starts, stops or moves by [`CUE_STEP`].
#[allow(clippy::needless_pass_by_value)]
pub fn emit_cues(current: Res<CurrentWeather>, mut sent: Local<Vec<(RecordId, f32)>>, mut sounds: MessageWriter<WeatherSound>) {
    if !current.valid {
        return;
    }
    let cues = &current.frame.cues;
    sent.retain(|(sound, _)| {
        let keep = cues.iter().any(|c| c.sound == *sound && c.volume > 0.0);
        if !keep {
            sounds.write(WeatherSound::Loop { sound: sound.clone(), volume: 0.0, region: false });
        }
        keep
    });
    for c in cues.iter().filter(|c| c.volume > 0.0) {
        match sent.iter_mut().find(|(s, _)| *s == c.sound) {
            Some((_, v)) if (*v - c.volume).abs() < CUE_STEP => {}
            Some((_, v)) => {
                *v = c.volume;
                sounds.write(WeatherSound::Loop { sound: c.sound.clone(), volume: c.volume, region: c.region });
            }
            None => {
                sent.push((c.sound.clone(), c.volume));
                sounds.write(WeatherSound::Loop { sound: c.sound.clone(), volume: c.volume, region: c.region });
            }
        }
    }
}
