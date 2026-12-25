//! What lightning strikes in the exterior (`sf_weather::StrikeLand`): the baked terrain and the tall objects placed on it,
//! read once from the world's data in a startup task. Never the streamed part, so every co-op peer picks the same target.
//!
//! An object counts by the top of its model's bounds; the bolt's foot is the ground under its middle, so the object hides
//! the end of the channel. Objects that scripts move, enable or disable stay where the data puts them.
//!
//! The same ground goes to the weather map: rain and storms that travel follow it (`sf_weather::GroundEffect`).

use std::collections::HashMap;
use std::sync::Arc;

use bevy::math::{DVec2, DVec3, I64Vec2};
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use sf_bake::{Manifest, Store};
use sf_coords::WorldPos;
use sf_terrain_bevy::sf_terrain::bake::BakedTerrain;
use sf_terrain_bevy::sf_terrain::{ResidentTile, TerrainHeights};
use sf_weather_bevy::{StrikeGroundLand, WorldWeatherMap};
use sf_weather_bevy::sf_weather::{StrikeLand, StrikePoint};
use sf_world::{IndexReader, WorldspaceId, placement_bounds};
use sf_world_bevy::{WorldIndexSource, WorldspaceRecords};

use crate::groundcover_statics::{is_standing, read_placements};

/// The terrain level read: samples 4 m apart.
const LEVEL: u8 = 3; // tunables: const (co-op peers must read the same heights)
/// An object this far above the ground is a target.
const TALL_M: f32 = 4.0; // tunables: const (co-op peers must know the same objects)
/// The objects' lookup cell.
const CELL_M: f64 = 64.0; // tunables: const (a hash grid's layout)

/// See the module docs.
pub struct Land {
    terrain: TerrainHeights,
    sea: f32,
    tall: HashMap<I64Vec2, Vec<StrikePoint>>,
}

impl Land {
    pub fn read(reader: &dyn IndexReader, store: &Store, manifest: &Manifest, ws: &WorldspaceId, sea: f32) -> Result<Self, String> {
        let baked = BakedTerrain::new(store.clone(), manifest, ws.clone());
        let mut terrain = TerrainHeights::new();
        for c in baked.tiles().into_iter().filter(|c| c.level == LEVEL) {
            if let Some(tile) = baked.tile(c) {
                terrain.insert(Arc::new(ResidentTile::new(tile?.height_tile())));
            }
        }
        let mut land = Self { terrain, sea, tall: HashMap::new() };
        let (_, placed) = read_placements(reader, ws, is_standing)?;
        let infos = crate::worldgen::model_infos(store, manifest, placed.iter().filter_map(|p| p.model.as_ref()));
        for p in &placed {
            let Some(info) = p.model.as_ref().and_then(|m| infos.get(m)) else { continue };
            let (bounds, pivot) = (placement_bounds(p, Some(info)).0, p.transform.pos.to_f64());
            let middle = (bounds.min + bounds.max).as_dvec3() * 0.5 + pivot;
            #[expect(clippy::cast_possible_truncation, reason = "an altitude")]
            let top = pivot.y as f32 + bounds.max.y;
            let pos = DVec2::new(middle.x, middle.z);
            let ground = land.ground(pos);
            if top > ground + TALL_M {
                land.tall.entry(cell(pos)).or_default().push(StrikePoint { pos, ground, top });
            }
        }
        Ok(land)
    }

    /// The ground, or the water over it.
    fn ground(&self, at: DVec2) -> f32 {
        self.terrain.height(WorldPos::from_f64(DVec3::new(at.x, 0.0, at.y))).map_or(self.sea, |h| h.max(self.sea))
    }

    /// Gives `map` its heights over the sea, if it is the exterior's (a level draws its own).
    pub fn lay_under(&self, map: &mut WorldWeatherMap) {
        if map.worldspace.as_ref() == Some(&mw_world::ids::exterior().0) {
            map.map.set_heights(|p| self.ground(p) - self.sea);
        }
    }

    pub fn tall_objects(&self) -> usize {
        self.tall.values().map(Vec::len).sum()
    }
}

fn cell(at: DVec2) -> I64Vec2 {
    (at / CELL_M).floor().as_i64vec2()
}

impl StrikeLand for Land {
    fn highest(&self, pos: DVec2, reach_m: f64) -> Option<StrikePoint> {
        let (lo, hi) = (cell(pos - reach_m), cell(pos + reach_m));
        let ground = self.ground(pos);
        let mut best = StrikePoint { pos, ground, top: ground };
        for at in (lo.y..=hi.y).flat_map(|z| (lo.x..=hi.x).map(move |x| I64Vec2::new(x, z))) {
            for o in self.tall.get(&at).into_iter().flatten() {
                if o.top > best.top && o.pos.distance(pos) <= reach_m {
                    best = *o;
                }
            }
        }
        Some(best)
    }
}

#[derive(Resource)]
struct Reading(Task<Result<Land, String>>);

/// Reads the [`Land`] and hands it to the weather; until then the flashes stay in the clouds.
pub struct StrikeLandPlugin {
    pub store: Store,
    pub manifest: Arc<Manifest>,
}

impl Plugin for StrikeLandPlugin {
    fn build(&self, app: &mut App) {
        let (store, manifest) = (self.store.clone(), self.manifest.clone());
        let read = move |mut commands: Commands, index: Option<Res<WorldIndexSource>>, records: Option<Res<WorldspaceRecords>>| {
            let Some(index) = index.map(|i| i.0.clone()) else { return };
            let ws = mw_world::ids::exterior();
            let sea = records.as_ref().and_then(|r| r.0.get(&ws)).and_then(|w| w.sea_level).unwrap_or(0.0);
            let (store, manifest) = (store.clone(), manifest.clone());
            commands.insert_resource(Reading(AsyncComputeTaskPool::get().spawn(async move { Land::read(&*index, &store, &manifest, &ws, sea) })));
        };
        app.add_systems(Startup, read).add_systems(Update, hand_over.run_if(resource_exists::<Reading>));
    }
}

fn hand_over(mut commands: Commands, mut reading: ResMut<Reading>, map: Option<ResMut<WorldWeatherMap>>) {
    let Some(read) = block_on(poll_once(&mut reading.0)) else { return };
    commands.remove_resource::<Reading>();
    match read {
        Ok(land) => {
            info!("lightning: {} tall objects to strike", land.tall_objects());
            if let Some(mut map) = map {
                land.lay_under(&mut map);
            }
            commands.insert_resource(StrikeGroundLand(Arc::new(land)));
        }
        Err(e) => warn!("lightning: no targets on the land, the flashes stay in the clouds: {e}"),
    }
}
