//! The running waters of a world as records (kind [`KIND`], one per connected water), and the baked terrain as their
//! ground. The bake solves them ahead ([`solve_ahead`]); a game asks for the same [`NetworkJob`] and reads it back.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use glam::DVec2;
use serde::{Deserialize, Serialize};
use sf_coords::WorldPos;
use sf_records::{RecordDb, RecordError};
use sf_terrain::bake::BakedTerrain;
use sf_terrain::{ResidentTile, TerrainHeights, TileCoord};
use sf_tunables::presets::{TunableRecord, apply_mod_values};
use sf_tunables::{Def, Group, Lifetime, Scope, Source, Tunables, def};

use super::save::{Answer, GroundFn, NetworkJob, folder, solve_or_load};
use super::{Area, Inflow, NetworkSettings, Outlet, Pool};
use crate::solids::{TileFn, solid_ground};

/// Record kind of a world's running water.
pub const KIND: &str = "sf.water.network";

/// `water.network.world`: whether the [`KIND`] records run.
pub const WORLD_WATERS: Def<bool> = def!(bool "water.network.world" = true)
    .help("The files' own springs, brooks, lakes and rivers run through the world (off: the world's water as it was)")
    .source(Source::Owner("2026-12-17: on by default"))
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// `water.network.solids`: whether the bake lays what stands in a water on its ground.
pub const SOLIDS: Def<bool> = def!(bool "water.network.solids" = true)
    .help("The world's waters go round rocks, piers and quays (off: over bare ground). Read by the bake. Off until the Odai comes to rest with them")
    .source(Source::Measured("2026-12-17: the Odai at 0.5 m cells not at rest after 4000 steps, 721 s; bare 114 s"))
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// Registers [`KIND`] with `db`.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<WorldWater>(KIND)
}

/// Where water comes in: x east, y north, metres.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spring {
    pub x: f64,
    pub y: f64,
    pub radius: f64,
    /// m³/s.
    pub flow: f64,
}

/// Where water leaves: all within `reach` metres of the line between two points.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drain {
    pub from: (f64, f64),
    pub to: (f64, f64),
    pub reach: f64,
    /// The level it is held at there (the sea's); without one the water drops away.
    #[serde(default)]
    pub level: Option<f64>,
}

/// Standing water nothing needs to flow through.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Still {
    pub x: f64,
    pub y: f64,
    pub level: f64,
}

/// One connected water (record [`KIND`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldWater {
    pub worldspace: String,
    #[serde(default)]
    pub springs: Vec<Spring>,
    #[serde(default)]
    pub drains: Vec<Drain>,
    #[serde(default)]
    pub pools: Vec<Still>,
    /// Smallest cell, metres; `water.network.cell_m` without one.
    #[serde(default)]
    pub cell_m: Option<f64>,
    /// River files this water stands for (`water/odai.json`): not drawn and not asked while it runs.
    #[serde(default)]
    pub replaces: Vec<String>,
}

fn at(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, -y)
}

impl WorldWater {
    /// Its solve on `ground`.
    #[must_use]
    pub fn job(&self, ground: GroundFn, settings: &NetworkSettings) -> NetworkJob {
        NetworkJob {
            ground,
            inflows: self.springs.iter().map(|s| Inflow { area: Area::Disc { centre: at(s.x, s.y), radius: s.radius }, discharge: s.flow }).collect(),
            outlets: self.drains.iter().map(|d| Outlet { area: Area::Band { from: at(d.from.0, d.from.1), to: at(d.to.0, d.to.1), half_width: d.reach }, level: d.level }).collect(),
            pools: self.pools.iter().map(|p| Pool { at: at(p.x, p.y), level: p.level }).collect(),
            settings: NetworkSettings { cell_m: self.cell_m.unwrap_or(settings.cell_m), ..*settings },
        }
    }
}

/// Where the water called `id` is kept under a bake store's root.
#[must_use]
pub fn kept_in(store: &Path, id: &str) -> PathBuf {
    folder(&store.join("water"), id)
}

/// The baked terrain as a network's ground: its finest tiles, each read when first asked. `trouble` hears of a tile that is
/// there and cannot be read: the world seems to end at it.
#[must_use]
pub fn baked_ground(terrain: BakedTerrain, trouble: impl Fn(String) + Send + Sync + 'static) -> GroundFn {
    let tiles: RwLock<HashMap<TileCoord, Option<Arc<TerrainHeights>>>> = RwLock::default();
    Arc::new(move |p| {
        let at = WorldPos::from_f64(glam::DVec3::new(p.x, 0.0, p.y));
        let c = TileCoord::containing(at, 0);
        let known = tiles.read().unwrap_or_else(PoisonError::into_inner).get(&c).cloned();
        let tile = known.unwrap_or_else(|| {
            let read = terrain.tile(c).and_then(|read| read.map_err(|e| trouble(format!("{c:?}: {e}"))).ok()).map(|t| {
                let mut one = TerrainHeights::new();
                one.insert(Arc::new(ResidentTile::new(t.height_tile())));
                Arc::new(one)
            });
            tiles.write().unwrap_or_else(PoisonError::into_inner).insert(c, read.clone());
            read
        });
        tile?.height(at).map(f64::from)
    })
}

/// Every water of `db`'s records, solved on `terrain` with `solids` standing on it and kept under `store`, or found there.
/// `told` hears each answer.
pub fn solve_ahead(db: &RecordDb, store: &Path, terrain: impl Fn(&str) -> BakedTerrain, solids: impl Fn(&str) -> TileFn, mut told: impl FnMut(&str, &Answer)) {
    let mut tunables = Tunables::default();
    let on = tunables.register_def(&WORLD_WATERS).expect("the switch registers once");
    let round = tunables.register_def(&SOLIDS).expect("the switch registers once");
    let rows = db.iter::<TunableRecord>().map(|(k, r)| (k.as_str(), r, "records")).filter(|(k, ..)| k.starts_with("water.network.") || k.starts_with("water.fall."));
    // A refused value leaves its default; the game's own settings store reports it.
    let settings = NetworkSettings::of(&mut tunables, |t| drop(apply_mod_values(t, rows)));
    let on = tunables.read(on);
    if !on {
        return;
    }
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let settings = NetworkSettings { threads, ..settings };
    for (id, water) in db.iter::<WorldWater>() {
        let unread: Arc<Mutex<Vec<String>>> = Arc::default();
        let heard = unread.clone();
        let ground = baked_ground(terrain(&water.worldspace), move |e| heard.lock().unwrap_or_else(PoisonError::into_inner).push(e));
        let ground = if tunables.read(round) { solid_ground(ground, solids(&water.worldspace), water.cell_m.unwrap_or(settings.cell_m)) } else { ground };
        let folder = kept_in(store, id.as_str());
        let mut answer = solve_or_load(&water.job(ground, &settings), &folder);
        let unread = std::mem::take(&mut *unread.lock().unwrap_or_else(PoisonError::into_inner));
        if answer.network.is_err() || !unread.is_empty() {
            // Nothing kept: the game then leaves the world's own water as it was.
            let _ = std::fs::remove_dir_all(&folder);
        }
        if !unread.is_empty() {
            answer.trouble = Some(format!("ground not read: {}", unread.join("; ")));
        }
        told(id.as_str(), &answer);
    }
}
