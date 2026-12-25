//! The light through the sea's crests (`water_crest_light.wesl`; storm sea slice 7): toward the sun a pinched crest glows in the
//! water's own colour. Off, every wave top is a little brighter by its height in metres, wherever the sun stands.

use bevy_ecs::prelude::*;
use bevy_math::Vec4;
use sf_tunables::{def, Def, Group, Source, Unit};

/// `water.crest_light`.
// spec: superfargoth/docs/specs/storm-sea.md
pub const WATER_CREST_LIGHT: Def<bool> = def!(bool "water.crest_light" = true)
    .help("Wave crests glow where the sun shines through them; off: every wave top is a little brighter, sun or not")
    .source(Source::Owner("2026-12-25: storm sea, look B, lit crests"))
    .group(Group::Water);

/// `water.crest_light.strength`.
pub const WATER_CREST_LIGHT_STRENGTH: Def<f32> = def!(float "water.crest_light.strength" = 1.7)
    .range(0.0, 10.0)
    .unit(Unit::Ratio)
    .help("How strongly the sun shines through a crest (too much looks like glass)")
    .source(Source::Industry("Crest (MIT) Ocean.shader _SubSurfaceSun"))
    .group(Group::Water);

/// `water.crest_light.falloff`.
pub const WATER_CREST_LIGHT_FALLOFF: Def<f32> = def!(float "water.crest_light.falloff" = 5.0)
    .range(1.0, 16.0)
    .unit(Unit::None)
    .help("How near the sun one must look to see crests glow (higher = only close to it)")
    .source(Source::Industry("Crest (MIT) Ocean.shader _SubSurfaceSunFallOff"))
    .group(Group::Water);

/// `water.crest_light*`, live.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct CrestLightSettings {
    pub on: bool,
    pub strength: f32,
    pub falloff: f32,
}

impl Default for CrestLightSettings {
    fn default() -> Self {
        Self { on: WATER_CREST_LIGHT.default_value(), strength: WATER_CREST_LIGHT_STRENGTH.default_value(), falloff: WATER_CREST_LIGHT_FALLOFF.default_value() }
    }
}

impl CrestLightSettings {
    /// `WaterParams::crest_light` for a sea of significant height `hs` m whose crests break at the fold `breaks_at`
    /// (`water.whitecaps.threshold`). A crest is full at half `hs`. Its last number is over 0 while the switch is on: a strength
    /// of 0 is a sea without any such light, not the older look.
    pub(crate) fn slots(self, hs: f32, breaks_at: f32) -> Vec4 {
        const LEAST: f32 = 1e-2; // tunables: const (maths: no division by 0)
        if !self.on {
            return Vec4::ZERO;
        }
        let full = 0.5 * hs;
        Vec4::new(self.strength, if full > LEAST { 1.0 / full } else { 0.0 }, 1.0 / (1.0 - breaks_at).max(LEAST), self.falloff)
    }
}
