//! Waves out to the end of the clipmap (`water_common.wesl` `displacement_weight`, `displacement_level`; storm sea slice 3).
//!
//! The clipmap's vertices lie about `d / 48` apart at distance `d`. Off, a cascade is read at full detail and fades out where its
//! *shortest* waves no longer fit between them, which flattens the sea far too near: the long waves go with the short ones. On, the
//! displacement has mips and a vertex reads the one its spacing asks for, so only the waves the mesh can't carry are gone.

use bevy_ecs::prelude::*;
use bevy_math::Vec4;
use sf_tunables::{def, Def, Group, Source};

/// `water.sea_far_waves`.
// spec: superfargoth/docs/specs/storm-sea.md
pub const WATER_SEA_FAR_WAVES: Def<bool> = def!(bool "water.sea_far_waves" = true)
    .help("Waves stand out to the horizon's edge; off: the sea goes flat a few hundred metres away")
    .source(Source::Reference("docs/reviews/storm-sea-diagnosis-2026-12-21.md, section 5, slice 3"))
    .group(Group::Water);

/// `water.sea_far_waves`, live.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct FarWaveSettings {
    pub on: bool,
}

impl Default for FarWaveSettings {
    fn default() -> Self {
        Self { on: WATER_SEA_FAR_WAVES.default_value() }
    }
}

impl FarWaveSettings {
    /// Mip levels of the displacement made and read this frame: 1 = level 0 alone (off).
    #[must_use]
    pub(crate) fn levels(self, n: usize) -> u32 {
        if self.on { crate::wave_mips(n) } else { 1 }
    }
}

/// `WaterParams::far_waves` for this many levels: (the coarsest level a vertex reads, 0 = off; 0, 0, 0).
#[allow(clippy::cast_precision_loss)] // a handful
pub(crate) fn slot(levels: u32) -> Vec4 {
    Vec4::X * levels.saturating_sub(1) as f32
}
