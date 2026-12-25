//! Records of weather that travels (weather/patches.md): one timeline for the
//! whole world ([`MainWeather`]), the island's main weathers ([`Regime`]) and
//! the kinds of patches that drift over it ([`PatchKind`]). A world without a
//! [`MainWeather`] record has none of it: its climates stay independent.

use serde::{Deserialize, Serialize};
use sf_records::RecordId;

use crate::state::{CHANNELS, CLOUDS, CUES, FOG, PRECIP, SKY, WIND};

pub const MAIN_KIND: &str = "weather.main";
pub const REGIME_KIND: &str = "weather.regime";
pub const PATCH_KIND: &str = "weather.patch";

/// The clock every climate of the world shares, and the wind patches ride on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MainWeather {
    /// Range of time between changes of the main weather, game hours.
    pub change_interval_hours: (f32, f32),
    /// How often a climate draws on its own instead of with the others, 0..1. The others get the
    /// same draw, so climates with alike chances have alike weather.
    pub own_draw: f32,
    /// Where the main wind blows to, degrees from +X toward +Z, and how far it wanders to either side.
    pub drift_deg: f32,
    pub drift_jitter_deg: f32,
    /// How long the main wind takes to wander, game hours.
    pub drift_hours: f32,
    /// How the land's shape is measured for [`PatchKind::ground`].
    pub land: LandScale,
}

impl Default for MainWeather {
    fn default() -> Self {
        Self {
            change_interval_hours: (12.0, 24.0), // tunables: const (record defaults: the records are the data)
            own_draw: 0.25,                      // tunables: const (record default)
            drift_deg: 15.0,                     // tunables: const (record default)
            drift_jitter_deg: 60.0,              // tunables: const (record default)
            drift_hours: 36.0,                   // tunables: const (record default)
            land: LandScale::default(),
        }
    }
}

/// How the land's shape is measured: what counts as a mountain, a valley and far inland in this world. Meters.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LandScale {
    /// A rise of the ground along the wind that counts in full, and a ridge upwind that shelters in full.
    pub climb_m: f32,
    /// How far upwind slopes and ridges count, less and less.
    pub reach_m: f32,
    /// A valley this deep under the land around it holds fog in full.
    pub valley_m: f32,
    /// How far around the land is looked at for that.
    pub valley_reach_m: f32,
    /// The way over land after which a patch from the sea has lost what it loses.
    pub inland_m: f32,
}

impl Default for LandScale {
    fn default() -> Self {
        Self {
            climb_m: 150.0,        // tunables: const (record default)
            reach_m: 1500.0,       // tunables: const (record default)
            valley_m: 60.0,        // tunables: const (record default)
            valley_reach_m: 600.0, // tunables: const (record default)
            inland_m: 4000.0,      // tunables: const (record default)
        }
    }
}

/// How much the land changes a kind of patch, each 0 (not at all, the default) to 1. They need a raster with heights.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GroundEffect {
    /// Stronger, and born more often, where the wind climbs.
    pub climb: f32,
    /// Weaker behind a ridge.
    pub shadow: f32,
    /// Stronger in valleys, weaker on summits.
    pub valley: f32,
    /// Weaker far inland from the sea it comes from.
    pub inland: f32,
}

/// A main weather of the whole world (fair, damp, stormy). It says how much likelier each preset
/// gets while it lasts: for the climates' own draws, and for how many patches carry it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Regime {
    /// Its share before the climates' chances count: a regime comes as often as `weight` times how
    /// well it suits them.
    pub weight: f32,
    /// Factor on each preset's chance; a preset not named keeps its own (factor 1).
    pub presets: Vec<(RecordId, f32)>,
}

impl Default for Regime {
    fn default() -> Self {
        Self { weight: 1.0, presets: Vec::new() } // tunables: const (record default)
    }
}

/// Part of the weather a patch may bring.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PatchPart {
    Clouds,
    Sky,
    Wind,
    Fog,
    Precipitation,
    Sounds,
}

/// A kind of patch: a piece of weather that drifts. Climates no longer draw the preset it carries.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PatchKind {
    /// The preset inside it.
    pub preset: RecordId,
    /// What a climate has instead when it would have drawn `preset` (`None`: it draws among its
    /// other presets).
    pub under: Option<RecordId>,
    /// Which parts of the preset it brings (empty: all). The rest of the weather stays the climate's.
    pub parts: Vec<PatchPart>,
    /// Factor on the number of patches. At 1 they cover about the share of time the climates'
    /// chances give `preset`.
    pub amount: f32,
    /// Range of its radius, meters.
    pub radius_m: [f32; 2],
    /// Width of its soft edge and how far noise pushes the edge in and out, both as shares of the radius.
    pub edge: f32,
    pub ragged: f32,
    /// Range of its speed, meters per game hour, and how far its way may differ from the main wind, ± degrees.
    pub speed_m_per_hour: [f32; 2],
    pub spread_deg: f32,
    /// Range of its lifetime, game hours, and the share of it spent growing, and again fading.
    pub life_hours: [f32; 2],
    pub fade: f32,
    /// Range of its strength at its height, 0..1.
    pub strength: [f32; 2],
    /// What the land under it does to it.
    pub ground: GroundEffect,
}

impl Default for PatchKind {
    fn default() -> Self {
        Self {
            preset: RecordId::new(""),
            under: None,
            parts: Vec::new(),
            amount: 1.0,                       // tunables: const (record default)
            radius_m: [800.0, 1600.0],         // tunables: const (record default)
            edge: 0.4,                         // tunables: const (record default)
            ragged: 0.25,                      // tunables: const (record default)
            speed_m_per_hour: [500.0, 1000.0], // tunables: const (record default)
            spread_deg: 15.0,                  // tunables: const (record default)
            life_hours: [5.0, 10.0],           // tunables: const (record default)
            fade: 0.25,                        // tunables: const (record default)
            strength: [0.9, 1.0],              // tunables: const (record default)
            ground: GroundEffect::default(),
        }
    }
}

/// Factors on every patch kind of a world, over what its records say: for a slider while the weather is judged, or a
/// player's setting. All 1 is the records unchanged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PatchScale {
    /// On how much of the time a place lies under patches ([`PatchKind::amount`]).
    pub amount: f32,
    /// On their radius. Larger patches are fewer, so that it rains as often as before.
    pub size: f32,
    /// On their speed.
    pub speed: f32,
    /// On what the land does to them ([`PatchKind::ground`]); 0: they drift as over a plain.
    pub ground: f32,
}

impl Default for PatchScale {
    fn default() -> Self {
        Self { amount: 1.0, size: 1.0, speed: 1.0, ground: 1.0 } // tunables: const (identity: the records unchanged)
    }
}

impl PatchScale {
    pub(crate) fn of(&self, k: &PatchKind) -> PatchKind {
        PatchKind {
            amount: k.amount * self.amount.max(0.0),
            radius_m: k.radius_m.map(|r| r * self.size.max(0.0)),
            speed_m_per_hour: k.speed_m_per_hour.map(|v| v * self.speed.max(0.0)),
            ground: {
                let (g, by) = (k.ground, self.ground.max(0.0));
                GroundEffect { climb: g.climb * by, shadow: g.shadow * by, valley: g.valley * by, inland: g.inland * by }
            },
            ..k.clone()
        }
    }
}

impl PatchKind {
    /// Whether it brings blend channel `ch`.
    pub(crate) fn brings(&self, ch: usize) -> bool {
        debug_assert!(ch < CHANNELS);
        self.parts.is_empty()
            || self.parts.iter().any(|p| {
                ch == match p {
                    PatchPart::Clouds => CLOUDS,
                    PatchPart::Sky => SKY,
                    PatchPart::Wind => WIND,
                    PatchPart::Fog => FOG,
                    PatchPart::Precipitation => PRECIP,
                    PatchPart::Sounds => CUES,
                }
            })
    }
}
