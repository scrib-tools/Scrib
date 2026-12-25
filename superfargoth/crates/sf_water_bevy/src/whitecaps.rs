//! Whitecaps of the open sea on the GPU (`water_whitecaps.wesl`; law and CPU twin: `sf_water::whitecaps`): their settings, uniform
//! and image. One 512² map over a tile of the longest cascade, read by the water draw and the carried foam.

use bevy_ecs::prelude::*;
use bevy_image::{Image, ImageAddressMode};
use bevy_math::Vec4;
use bevy_render::render_resource::{Extent3d, ShaderType, TextureDimension, TextureFormat, TextureUsages, TextureViewDescriptor, TextureViewDimension};
use sf_tunables::{def, Def, Group, Source, Unit};
use sf_water::whitecaps::FOLD_CASCADES;

use crate::OceanSpectrum;

/// Texels across the map (0.5 m on the default 256 m tile).
pub const WHITECAP_PX: u32 = 512; // tunables: const (layout: the foam buffer and the image share it)

/// `water.whitecaps`.
// spec: superfargoth/docs/specs/storm-sea.md
pub const WATER_WHITECAPS: Def<bool> = def!(bool "water.whitecaps" = true)
    .help("White crests on the open sea where its waves fold over, more with the wind")
    .source(Source::Industry("Tessendorf 2001 fold on the summed cascades, as Crest (MIT)"))
    .group(Group::Water);

/// `water.whitecaps.threshold`.
pub const WATER_WHITECAPS_THRESHOLD: Def<f32> = def!(float "water.whitecaps.threshold" = 0.71)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("How little a crest must pinch to turn white (1 = the flat sea; higher = more white)")
    .source(Source::Measured("docs/ledger/water.md 2026-12-21: cover follows 3.84e-6 U^3.41"))
    .group(Group::Water);

/// `water.whitecaps.gain`.
pub const WATER_WHITECAPS_GAIN: Def<f32> = def!(float "water.whitecaps.gain" = 16.0)
    .range(0.1, 100.0)
    .unit(Unit::None)
    .help("How fast a crest goes from water to full white past the threshold (higher = harder edges)")
    .source(Source::Measured("docs/ledger/water.md 2026-12-21: cover follows 3.84e-6 U^3.41"))
    .group(Group::Water);

/// `water.whitecaps.decay_s`.
pub const WATER_WHITECAPS_DECAY_S: Def<f32> = def!(float "water.whitecaps.decay_s" = 2.5)
    .range(0.1, 30.0)
    .unit(Unit::Seconds)
    .help("Seconds until about two thirds of a whitecap are gone")
    .source(Source::Measured("docs/ledger/water.md 2026-12-21: cover follows 3.84e-6 U^3.41"))
    .group(Group::Water);

/// `water.choppiness`.
pub const WATER_CHOPPINESS: Def<f32> = def!(float "water.choppiness" = 0.8)
    .range(0.0, 1.5)
    .unit(Unit::Ratio)
    .help("How sharp the sea's crests are (0 = round swell; higher = pinched crests and more white)")
    .source(Source::Measured("docs/ledger/water.md 2026-12-21: no self-crossing at 30 m/s"))
    .group(Group::Water);

/// The whitecaps' settings and the sharpness of the crests that make them (`water.whitecaps*`, `water.choppiness`).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct WhitecapSettings {
    pub on: bool,
    pub threshold: f32,
    pub gain: f32,
    pub decay_s: f32,
    pub choppiness: f32,
}

impl Default for WhitecapSettings {
    fn default() -> Self {
        Self {
            on: WATER_WHITECAPS.default_value(),
            threshold: WATER_WHITECAPS_THRESHOLD.default_value(),
            gain: WATER_WHITECAPS_GAIN.default_value(),
            decay_s: WATER_WHITECAPS_DECAY_S.default_value(),
            choppiness: WATER_CHOPPINESS.default_value(),
        }
    }
}

/// `water_whitecaps.wesl` `Fold`.
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub(crate) struct FoldUniform {
    pub sizes: Vec4,
    pub count: u32,
    pub dt: f32,
    pub decay: f32,
    pub threshold: f32,
    pub gain: f32,
}

impl WhitecapSettings {
    /// This frame's step, `since` the last one's time (`None`, or a clock set back: what the map holds is gone). `None`: off.
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn step(&self, sizes: Vec4, cascades: usize, time: f64, since: Option<f64>) -> Option<FoldUniform> {
        const GONE_S: f64 = 1e4; // tunables: const (maths: longer than any foam lives)
        let dt = since.map(|s| time - s).filter(|dt| *dt >= 0.0).unwrap_or(GONE_S).min(GONE_S) as f32;
        (self.on && cascades > 0).then(|| FoldUniform { sizes, count: cascades.min(FOLD_CASCADES) as u32, dt, decay: self.decay_s, threshold: self.threshold, gain: self.gain })
    }
}

/// The sea takes `water.choppiness`: the GPU and the CPU twin both read it from the spectrum.
pub(crate) fn follow_choppiness(settings: Res<WhitecapSettings>, mut spectrum: ResMut<OceanSpectrum>) {
    if spectrum.params.choppiness.to_bits() != settings.choppiness.to_bits() {
        spectrum.params.choppiness = settings.choppiness;
    }
}

/// The map: (foam, fold, 0, 0), one layer, repeating, with mips (far off, the mean cover).
pub(crate) fn image() -> Image {
    let size = Extent3d { width: WHITECAP_PX, height: WHITECAP_PX, depth_or_array_layers: 1 };
    let mut i = crate::image(size, TextureDimension::D2, TextureFormat::Rgba16Float, TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING, None);
    i.texture_descriptor.mip_level_count = crate::wave_mips(WHITECAP_PX as usize);
    i.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..TextureViewDescriptor::default() });
    i.sampler = crate::sampler(ImageAddressMode::Repeat);
    i
}
