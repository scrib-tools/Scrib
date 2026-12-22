//! A made-up wooded land for the example `far_forest` and the canopy's GPU test (`src/tests_gpu.rs`): hills as a sum of
//! waves, a round clearing, bare tops, and trees that stand on the same ground. Everything is a function of the place,
//! so nothing is baked.

use bevy_math::{DVec2, Vec2};
use sf_bigworld::{CanopySpecies, Instance, InstanceSource, SpeciesDims, SyntheticForest, TileKey};
use sf_terrain_bevy::sf_terrain::{
    BlockBounds, EncodedHeights, HeightTile, LAYER_SAMPLES, LayerArrays, LayerCap, MacroProduct, TILE_SAMPLES, TerrainTiles,
    TileCoord, TileProduct, sample_meters,
};
use sf_world::WorldspaceId;

/// The land: waves (height m, length m, direction in radians, phase), their heights times `relief`.
pub struct Land {
    ws: WorldspaceId,
    pub relief: f64,
    /// Centre and radius of a clearing, metres.
    pub clearing: (DVec2, f64),
    /// Ground above this height is bare, metres.
    pub tree_line_m: f64,
}

const WAVES: [(f64, f64, f64, f64); 6] = [
    (160.0, 9000.0, 0.4, 1.0),
    (90.0, 4700.0, 1.9, 0.3),
    (45.0, 2300.0, 2.9, 2.0),
    (18.0, 1050.0, 0.9, 4.0),
    (7.0, 430.0, 2.2, 0.0),
    (2.5, 170.0, 1.2, 5.0),
];

/// Half the edge of the land, metres; past it the ground is level.
const HALF_M: f64 = 40_000.0;

/// Linear colour of the grass, of the clearing and of the bare tops.
pub const GRASS: [f32; 3] = [0.16, 0.18, 0.05];
pub const MEADOW: [f32; 3] = [0.35, 0.33, 0.12];
pub const ROCK: [f32; 3] = [0.24, 0.22, 0.20];

impl Land {
    pub fn new(relief: f64, clearing: (DVec2, f64)) -> Self {
        Self { ws: WorldspaceId::new("made_up"), relief, clearing, tree_line_m: 190.0 }
    }

    pub fn height(&self, p: DVec2) -> f64 {
        let wave = |&(a, len, dir, phase): &(f64, f64, f64, f64)| {
            a * (std::f64::consts::TAU / len * p.dot(DVec2::from_angle(dir)) + phase).sin()
        };
        self.relief * WAVES.iter().map(wave).sum::<f64>()
    }

    /// How far a straight line between samples `spacing` metres apart can leave the land: the waves' curvature.
    fn sag(&self, spacing: f64) -> f64 {
        let bend = |&(a, len, ..): &(f64, f64, f64, f64)| {
            let k = std::f64::consts::TAU / len;
            (a * k * k * spacing * spacing / 4.0).min(2.0 * a)
        };
        self.relief * WAVES.iter().map(bend).sum::<f64>()
    }

    pub fn wooded(&self, p: DVec2) -> bool {
        p.distance(self.clearing.0) > self.clearing.1 && self.height(p) < self.tree_line_m
    }

    fn colour(&self, p: DVec2) -> [f32; 3] {
        if p.distance(self.clearing.0) <= self.clearing.1 {
            MEADOW
        } else if self.height(p) >= self.tree_line_m {
            ROCK
        } else {
            GRASS
        }
    }

    fn at(c: TileCoord, i: usize, j: usize) -> DVec2 {
        let sample = c.global_sample(i, j);
        DVec2::new(sample_meters(sample.0), sample_meters(sample.1))
    }
}

impl TerrainTiles for Land {
    fn worldspace(&self) -> &WorldspaceId {
        &self.ws
    }

    fn has_tile(&self, c: TileCoord) -> bool {
        let (lo, hi) = (Self::at(c, 0, 0), Self::at(c, TILE_SAMPLES - 1, TILE_SAMPLES - 1));
        hi.cmpge(DVec2::splat(-HALF_M)).all() && lo.cmple(DVec2::splat(HALF_M)).all()
    }

    fn tile(&self, c: TileCoord) -> Option<Result<TileProduct, String>> {
        if !self.has_tile(c) {
            return None;
        }
        let samples = (0..TILE_SAMPLES * TILE_SAMPLES).map(|k| Self::at(c, k % TILE_SAMPLES, k / TILE_SAMPLES));
        #[allow(clippy::cast_possible_truncation, reason = "metres to f32")]
        let tile = HeightTile { coord: c, heights: samples.map(|p| self.height(p) as f32).collect() };
        let mut bounds = BlockBounds::of(&tile);
        #[allow(clippy::cast_possible_truncation, reason = "metres to f32")]
        let sag = self.sag(f64::from(c.spacing())) as f32;
        bounds.min.iter_mut().for_each(|v| *v -= sag);
        bounds.max.iter_mut().for_each(|v| *v += sag);
        Some(Ok(TileProduct { coord: c, heights: EncodedHeights::F32(tile.heights), bounds, layers: None, tint: None }))
    }

    fn macro_albedo(&self, c: TileCoord) -> Option<Result<MacroProduct, String>> {
        self.has_tile(c).then(|| {
            let at = |k: usize| Self::at(c, 2 * (k % LAYER_SAMPLES), 2 * (k / LAYER_SAMPLES));
            let rgba = (0..LAYER_SAMPLES * LAYER_SAMPLES).map(|k| srgb(self.colour(at(k)))).collect();
            Ok(MacroProduct { coord: c, rgba })
        })
    }

    fn layers_capped(&self, _: Option<u32>, _: &LayerCap) -> Option<Result<LayerArrays, String>> {
        None
    }
}

/// Linear colour to sRGB bytes.
fn srgb(c: [f32; 3]) -> [u8; 4] {
    let [r, g, b] = c.map(|v| {
        let s = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a colour byte")]
        let byte = (s.clamp(0.0, 1.0) * 255.0).round() as u8;
        byte
    });
    [r, g, b, 255]
}

/// The trees of a [`Land`]: two species, thinned to where it is wooded.
pub struct Woods {
    pub land: std::sync::Arc<Land>,
    pub density_per_ha: f32,
}

impl Woods {
    /// A broad tree and a tall narrow one.
    pub fn species() -> Vec<CanopySpecies> {
        vec![
            CanopySpecies { dims: SpeciesDims { height_m: 17.0, crown_m: 9.0 }, albedo: [0.035, 0.075, 0.014], rho: 1.2 },
            CanopySpecies { dims: SpeciesDims { height_m: 24.0, crown_m: 7.0 }, albedo: [0.018, 0.045, 0.016], rho: 2.8 },
        ]
    }
}

impl InstanceSource for Woods {
    fn tile(&self, key: TileKey, tile_m: f32, out: &mut Vec<Instance>) {
        let all = SyntheticForest {
            seed: 41,
            density_per_ha: self.density_per_ha,
            species_count: 2,
            scale: [0.7, 1.3],
            relief_m: 0.0,
            relief_wavelength_m: 0.0,
        };
        let first = out.len();
        all.tile(key, tile_m, out);
        let corner = DVec2::new(f64::from(key.x), f64::from(key.z)) * f64::from(tile_m);
        let mut kept = first;
        for i in first..out.len() {
            let mut tree = out[i];
            let p = corner + Vec2::new(tree.pos[0], tree.pos[2]).as_dvec2();
            if self.land.wooded(p) {
                #[allow(clippy::cast_possible_truncation, reason = "metres to f32")]
                let y = self.land.height(p) as f32;
                tree.pos[1] = y;
                out[kept] = tree;
                kept += 1;
            }
        }
        out.truncate(kept);
    }
}
