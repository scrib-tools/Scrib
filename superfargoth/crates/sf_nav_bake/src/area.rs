//! Which tiles a bake makes first (nav.md "The start first"): those of a few [`NavArea`]s, so a game can start while the
//! others are still made. The host names the places and runs the two parts; its last products are the same either way.

use glam::Vec3Swizzles;
use sf_coords::WorldPos;
use sf_nav::TileKey;
use sf_nav::ring::tile_distance;
use sf_tunables::{AnyDef, Def, Lifetime, Scope, Source, Tunables, Unit, def};
use sf_world::WorldspaceId;

use crate::NavBake;

/// `ai.nav.bake.start_first`: whether the bake lets the game start before all tiles are made.
pub const START_FIRST: Def<bool> = def!(bool "ai.nav.bake.start_first" = false)
    .help("The bake makes only the navmesh tiles near the start places before the game may start, the others after; off until looked at")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Bake);

/// `ai.nav.bake.start_m`: how far around a start place its tiles come first. The ring's load radius (`ai.nav.ring.load_m`),
/// so all the player has around at the start is there.
pub const START_M: Def<f32> = def!(float "ai.nav.bake.start_m" = 256.0)
    .range(0.0, 4096.0)
    .unit(Unit::Meters)
    .help("Navmesh tiles this near a start place are made before the game may start (with ai.nav.bake.start_first)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Bake);

pub const TUNABLES: &[&dyn AnyDef] = &[&START_FIRST, &START_M];

/// The distance around the start places whose tiles come first; `None`: all tiles before the start.
pub fn start_radius(t: &Tunables) -> Option<f32> {
    let first = t.id_of(&START_FIRST).map_or(START_FIRST.default_value(), |id| t.read(id));
    first.then(|| t.id_of(&START_M).map_or(START_M.default_value(), |id| t.read(id)))
}

/// A part of the world.
#[derive(Clone, Debug, PartialEq)]
pub enum NavArea {
    /// What lies within `radius` meters of `at` (XZ), as the ring measures it.
    Around { ws: WorldspaceId, at: WorldPos, radius: f32 },
    /// A whole worldspace: a room.
    Whole(WorldspaceId),
}

impl NavBake {
    /// Whether tile `key` lies in one of `areas`.
    pub fn is_in(&self, key: &TileKey, areas: &[NavArea]) -> bool {
        areas.iter().any(|area| match area {
            NavArea::Whole(ws) => *ws == key.ws,
            NavArea::Around { ws, .. } if *ws != key.ws => false,
            NavArea::Around { ws, at, radius } => {
                let Some(class) = self.0.class(key.class) else { return false };
                let near = |origin: WorldPos| tile_distance(origin.delta_f32(*at).xz(), key.x, key.z, class.tile_size()) <= *radius;
                self.0.source.regions(ws).iter().any(|r| r.region == key.region && near(r.origin))
            }
        })
    }
}

#[cfg(test)]
#[path = "area_tests.rs"]
mod tests;
