//! A level file's `sea` (`sf_level::LevelSea`) as the host takes it: where it is, its wind, and the shore and the bed of its land.

use std::sync::Arc;

use bevy_math::DVec2;
use sf_coords::WorldPos;
use sf_level::Level;
use sf_water::{BedHeights, WetMask, WindInput};
use sf_world::WorldspaceId;

use crate::SeaPlace;

/// A sea with a wind of its own: where, its rest level, and the wind that raises its swell.
#[derive(Clone, Debug, PartialEq)]
pub struct SeaInput {
    pub worldspace: WorldspaceId,
    /// World Y of the rest surface, metres.
    pub level: f32,
    /// The wind that raises its swell (`water.sea_wind_mps` starts at its speed, at the preset layer).
    pub wind: WindInput,
}

impl SeaInput {
    #[must_use]
    pub fn place(&self) -> SeaPlace {
        SeaPlace { worldspace: self.worldspace.clone(), level: self.level }
    }
}

/// The sea of `level` in `worldspace`: its level and wind, and the shore of its land sampled on the sea's `cell` over the land's
/// plain (`None` without a land: open sea everywhere). `None` for a level without a sea.
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn sea_of(level: &Level, worldspace: &WorldspaceId) -> Option<(SeaInput, Option<WetMask>)> {
    let sea = level.sea?;
    let wind = WindInput { speed: sea.wind, toward: sea.toward.normalize() };
    let input = SeaInput { worldspace: worldspace.clone(), level: sea.level as f32, wind };
    let mask = level.land.as_ref().map(|land| {
        let (lo, hi) = land.bounds();
        WetMask::from_ground(lo, hi, sea.cell, sea.level, |p| land.ground(p))
    });
    Some((input, mask))
}

/// The level's land as the bed of its water.
pub struct LandBed(pub Arc<Level>);

impl BedHeights for LandBed {
    #[allow(clippy::cast_possible_truncation)]
    fn bed_height(&self, at: WorldPos) -> Option<f32> {
        let p = at.to_f64();
        Some(self.0.land.as_ref()?.ground(DVec2::new(p.x, p.z))? as f32)
    }
}
