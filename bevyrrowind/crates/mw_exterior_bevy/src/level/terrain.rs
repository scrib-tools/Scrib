//! A level's land drawn through the terrain system (`shore-sim.md` C1): [`LevelTiles`], a [`TerrainTiles`] provider
//! over one `sf_level::Land` on the canonical tile lattice (`sf_terrain`: 0.5 m samples at level 0, 256 m tiles).
//! Samples on the plain are [`Land::ground`] (rocks included); past the plain's edge the land's [`Land::height`]
//! continues, one tile out, and missing tiles draw the fill height.
//!
//! **Layers.** The level names terrain layer records (`Land::ground_layer`, `Land::rock_layer`, a shape's `layer`):
//! the layer map's palette holds those records' [`LayerId`]s (`sf_terrain::layer_id`), and the macro albedo is their
//! mean albedo from the bake's layer table (or the greybox material's colour without a bake). The layer textures
//! themselves are the bake's global `terrain.layers` arrays, the same the exterior draws with.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::log::warn;
use glam::DVec2;
use sf_bake::{Manifest, Store};
use sf_level::Land;
use sf_terrain_bevy::sf_terrain::bake::{BakedTerrain, linear_to_srgb};
use sf_terrain_bevy::sf_terrain::{
    BlockBounds, EncodedHeights, HeightTile, LAYER_SAMPLES, LayerArrays, LayerCap, LayerId, LayerMap, MacroProduct,
    TILE_SAMPLES, TerrainTiles, TileCoord, TileProduct, layer_id, sample_meters,
};
use sf_world::WorldspaceId;

/// How many level-0 tiles past the plain's edge the terrain keeps drawing (`Land::height` continues there).
// tunables: const (layout: one tile of the height continuation past the plain's edge)
const EDGE_TILES: f64 = 1.0;

/// `level`'s terrain provider when its land is drawn through the terrain (`land_draw: Terrain`): [`LevelTiles`] over
/// its land, with the bake's layer arrays; `None` for a greybox (`Mesh`) level.
pub fn provider(
    level: &sf_level::Level,
    ws: &WorldspaceId,
    store: &Store,
    manifest: &Manifest,
) -> Option<Arc<dyn TerrainTiles>> {
    if level.land_draw != sf_level::LandDraw::Terrain {
        return None;
    }
    let land = Arc::new(level.land.clone()?);
    Some(Arc::new(LevelTiles::with_bake(ws.clone(), land, store.clone(), manifest)))
}

/// The terrain tiles of a level's [`Land`].
pub struct LevelTiles {
    ws: WorldspaceId,
    land: Arc<Land>,
    /// Layer record name the plain (and unlayered regions) draws with, lower-cased.
    ground: String,
    /// Layer record name the rocks draw with, lower-cased.
    rock: String,
    /// Vertical margin of finer detail under a coarse sample, meters (rock tops and rough).
    margin: f32,
    /// Mean albedos (linear RGB) of the baked layer table by record name, for the macro albedo; empty without a bake.
    means: HashMap<String, [f32; 3]>,
    /// The bake's global layer arrays (`terrain.layers`), delegated on request.
    baked: Option<BakedTerrain>,
}

impl LevelTiles {
    /// The level's land as tiles, without the bake's layer textures (the macro albedo falls back to the greybox
    /// colours).
    pub fn new(ws: WorldspaceId, land: Arc<Land>) -> Self {
        let ground = land.ground_layer.as_deref().unwrap_or("sf.terrain.default").to_ascii_lowercase();
        let rock = land.rock_layer.clone().map_or_else(|| ground.clone(), |r| r.to_ascii_lowercase());
        let margin = land.rocks.iter().map(|r| r.up).fold(0.0_f64, f64::max) + land.rough.map_or(0.0, |(up, _)| up);
        #[allow(clippy::cast_possible_truncation)]
        let margin = margin as f32 + 0.05;
        Self { ws, land, ground, rock, margin, means: HashMap::new(), baked: None }
    }

    /// [`Self::new`] with the bake's layer arrays and layer table (the store's global `terrain.layers` and
    /// `terrain.layer_table` products).
    pub fn with_bake(ws: WorldspaceId, land: Arc<Land>, store: Store, manifest: &Manifest) -> Self {
        let baked = BakedTerrain::new(store, manifest, ws.clone());
        let means: HashMap<String, [f32; 3]> = match baked.layer_table() {
            Some(Ok(table)) => table.layers.iter().map(|l| (l.record.to_ascii_lowercase(), l.mean_albedo)).collect(),
            Some(Err(e)) => {
                warn!("level terrain: layer table: {e}");
                HashMap::new()
            }
            None => HashMap::new(),
        };
        if !means.is_empty() {
            for name in missing_layers(&land, |n| means.contains_key(n)) {
                warn!("level terrain: layer {name:?} is not in the bake's layer table; it draws the default layer");
            }
        }
        let mut tiles = Self::new(ws, land);
        tiles.means = means;
        tiles.baked = Some(baked);
        tiles
    }

    /// Whether layer `name` is the rock layer.
    fn is_rock(&self, name: &str) -> bool {
        name.eq_ignore_ascii_case(&self.rock) && self.rock != self.ground
    }

    /// The layer id at `p`.
    fn layer_at(&self, p: DVec2) -> LayerId {
        let name = self.land.layer_name(p).unwrap_or(&self.ground);
        layer_id(name)
    }

    /// The land's height at `p` for a tile sample: the ground (rocks included) on the plain, the land's height past
    /// its edge.
    #[allow(clippy::cast_possible_truncation)]
    fn height_at(&self, p: DVec2) -> f32 {
        self.land.ground(p).unwrap_or_else(|| self.land.height(p)) as f32
    }

    /// The macro albedo sample for layer record `name`: its mean albedo when the layer table has it, else the
    /// greybox material's colour.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn colour(&self, name: &str) -> [u8; 4] {
        let key = name.to_ascii_lowercase();
        if let Some(rgb) = self.means.get(&key) {
            return [linear_to_srgb(rgb[0]), linear_to_srgb(rgb[1]), linear_to_srgb(rgb[2]), 255];
        }
        let c = if self.is_rock(&key) { self.land.rock_material.srgb() } else { self.land.material.srgb() };
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        [byte(c[0]), byte(c[1]), byte(c[2]), 255]
    }

    /// The land's plain [min, max] XZ.
    fn plain(&self) -> (DVec2, DVec2) {
        self.land.bounds()
    }
}

/// The world XZ rectangle a level tile covers (its corner samples).
fn tile_rect(c: TileCoord) -> (DVec2, DVec2) {
    let (x0, z0) = c.first_sample();
    let span = i64::try_from(TILE_SAMPLES - 1).expect("small tile") << c.level;
    let lo = DVec2::new(sample_meters(x0), sample_meters(z0));
    let hi = DVec2::new(sample_meters(x0 + span), sample_meters(z0 + span));
    (lo, hi)
}

/// The layer record names `land` uses (lower-cased, each once, in order) that `known` (a lower-cased record name in the
/// layer table) does not hold: each draws the table's default layer.
pub fn missing_layers(land: &Land, known: impl Fn(&str) -> bool) -> Vec<String> {
    let mut missing: Vec<String> = Vec::new();
    for name in land.layer_names().map(str::to_ascii_lowercase) {
        if !known(&name) && !missing.contains(&name) {
            missing.push(name);
        }
    }
    missing
}

/// World position of layer sample `(i, j)` of tile `c` (layer maps are at half the height lattice: 1 m at level 0).
fn layer_point(c: TileCoord, i: usize, j: usize) -> DVec2 {
    let (gx, gz) = c.global_sample(2 * i, 2 * j);
    DVec2::new(sample_meters(gx), sample_meters(gz))
}

impl TerrainTiles for LevelTiles {
    fn worldspace(&self) -> &WorldspaceId {
        &self.ws
    }

    fn has_tile(&self, c: TileCoord) -> bool {
        let (lo, hi) = tile_rect(c);
        let (plo, phi) = self.plain();
        let edge = EDGE_TILES * f64::from(c.extent());
        hi.x >= plo.x - edge && lo.x <= phi.x + edge && hi.y >= plo.y - edge && lo.y <= phi.y + edge
    }

    #[allow(clippy::cast_possible_truncation)]
    fn tile(&self, c: TileCoord) -> Option<Result<TileProduct, String>> {
        if !self.has_tile(c) {
            return None;
        }
        let mut heights = Vec::with_capacity(TILE_SAMPLES * TILE_SAMPLES);
        for j in 0..TILE_SAMPLES {
            for i in 0..TILE_SAMPLES {
                let (gx, gz) = c.global_sample(i, j);
                heights.push(self.height_at(DVec2::new(sample_meters(gx), sample_meters(gz))));
            }
        }
        let tile = HeightTile { coord: c, heights };
        let mut bounds = BlockBounds::of(&tile);
        let margin = self.margin + self.land.sag(f64::from(c.spacing())) as f32;
        for v in &mut bounds.min {
            *v -= margin;
        }
        for v in &mut bounds.max {
            *v += margin;
        }
        Some(Ok(TileProduct { coord: c, heights: EncodedHeights::F32(tile.heights), bounds, layers: None, tint: None }))
    }

    fn macro_albedo(&self, c: TileCoord) -> Option<Result<MacroProduct, String>> {
        if !self.has_tile(c) {
            return None;
        }
        let mut rgba = Vec::with_capacity(LAYER_SAMPLES * LAYER_SAMPLES);
        for j in 0..LAYER_SAMPLES {
            for i in 0..LAYER_SAMPLES {
                let p = layer_point(c, i, j);
                rgba.push(self.colour(self.land.layer_name(p).unwrap_or(&self.ground)));
            }
        }
        Some(Ok(MacroProduct { coord: c, rgba }))
    }

    fn layers_capped(&self, size: Option<u32>, cap: &LayerCap) -> Option<Result<LayerArrays, String>> {
        self.baked.as_ref()?.layers_capped(size, cap)
    }

    fn layer_map(&self, c: TileCoord) -> Option<Result<LayerMap, String>> {
        if !self.has_tile(c) {
            return None;
        }
        let mut samples = Vec::with_capacity(LAYER_SAMPLES * LAYER_SAMPLES);
        for j in 0..LAYER_SAMPLES {
            for i in 0..LAYER_SAMPLES {
                let id = self.layer_at(layer_point(c, i, j));
                samples.push([(id, 255), (id, 0), (id, 0), (id, 0)]);
            }
        }
        Some(LayerMap::from_samples(c, &samples).map_err(|e| e.to_string()))
    }

    fn fill_height(&self) -> f32 {
        #[allow(clippy::cast_possible_truncation)]
        let h = self.land.height as f32;
        h
    }
}
