//! Bevy-free water core (water.md): water body records, the directional wave spectrum and its
//! cascades, the CPU wave twin, and the [`WaterQuery`] that rendering, buoyancy, swimming, wetness,
//! sound and AI share. The GPU side (FFT cascades, surface, water pass) is `sf_water_bevy` (W2).
//!
//! Waves are a pure function of `(seed, spectrum inputs, time, absolute XZ)`: saves store nothing
//! for water, and the floating origin never moves a wave ([`twin::tile_coords`]).

pub mod body_mesh;
#[cfg(test)]
mod body_mesh_tests;
pub mod breath;
#[cfg(test)]
mod breath_tests;
pub mod buoyancy;
#[cfg(test)]
mod buoyancy_tests;
pub mod caustics;
#[cfg(test)]
mod caustics_tests;
pub mod cover;
pub mod flow_field;
#[cfg(test)]
mod flow_field_tests;
pub mod flow_normals;
#[cfg(test)]
mod flow_normals_tests;
pub mod foam_pattern;
pub mod joins;
#[cfg(test)]
mod joins_tests;
pub mod lens;
#[cfg(test)]
mod lens_tests;
pub mod lens_rain;
#[cfg(test)]
mod lens_rain_tests;
pub mod level_map;
#[cfg(test)]
mod level_map_draw_tests;
#[cfg(test)]
mod film_edge_tests;
#[cfg(test)]
mod level_map_tests;
pub mod local_swell;
pub mod medium;
pub mod mirror;
mod mirror_sea;
#[cfg(test)]
mod medium_tests;
pub mod network;
pub mod query;
pub mod rayengine_foam;
#[cfg(test)]
mod rayengine_foam_tests;
pub mod records;
pub mod sea_wind;
#[cfg(test)]
mod long_swell_tests;
#[cfg(test)]
mod sea_wind_tests;
pub mod shafts;
#[cfg(test)]
mod shafts_tests;
pub mod shore;
pub mod shore_waves;
pub mod spectrum;
pub mod solids;
pub mod sspr;
pub mod swim;
#[cfg(test)]
mod swim_tests;
pub mod twin;
pub mod underwater;
#[cfg(test)]
mod underwater_tests;
pub mod waterline;
#[cfg(test)]
mod waterline_tests;
pub mod wet_tiles;
pub mod whitecaps;
#[cfg(test)]
mod whitecaps_tests;
pub mod volume;
#[cfg(test)]
mod volume_tests;
pub mod window;
#[cfg(test)]
mod wet_tiles_tests;

#[cfg(test)]
mod tests;

pub use body_mesh::{BodyAabb, BodyMesh, LakeMeshParams, RiverMeshParams, RiverSample, lake_mesh, river_mesh, river_mesh_on, river_samples};
pub use breath::{Breath, BreathInput, BreathParams};
pub use flow_field::{FlowField, FlowFieldSettings};
pub use flow_normals::{FlowNormals, flow_normals};
pub use joins::{Join, JoinEnd, JoinLake, JoinRiver, JoinSettings, JoinStart, resolve as resolve_joins};
pub use level_map::{Axis, LevelMapLayout, MapGrid, MapSample, Strip, bspline_weights, film_cover, film_level, film_shows, surface_height};
pub use local_swell::{FAR_RAMP_M, LocalSwell, SWELL_COUNT};
pub use medium::{CameraMedium, MediumCues, MediumState, NearPlane, optics_index_at};
pub use network::{Fall, FallColumn, FallSheet, FootPoint, LipEdge, LipPoint, SheetSettings, Network, NetworkInput, NetworkMesh, NetworkSample, NetworkSettings};
pub use network::rest::{NetworkRest, ShapeKind, ShapeRest};
pub use sf_records::RecordId;
pub use query::{
    BedHeights, Capsule, DrySpaces, Immersion, SimSample, SimSurface, WaterQuery, WaterSample, WaterWorld,
    WorldspaceWater,
};
pub use records::{
    FoamTerms, RiverPoint, WaterBody, WaterKind, WaterOptics, WaterShape, WaveTerms,
};
pub use sea_wind::{SeaTransition, SeaWind, SeaWindSettings, wind_input};
pub use shore::{OpticsMap, ShoreField, ShoreSettings, ShoreStats, SurfFoam, SurfShape, WetMask};
pub use shore_waves::{ShoreWave, ShoreWaves, SurfFoamInput, SurfFoamTerms, SurfLife, shore_foam_weight, surf_birth, surf_envelope, surf_foam, surf_life, swash_edge};
pub use spectrum::{Cascades, DEFAULT_CASCADES, DEVELOPED_FETCH, GRAVITY, H0, LONG_CASCADES, REPEAT_PERIOD, SpectrumParams, WindInput};
pub use mirror::{LevelPoint, MirrorPlane, WaterLevels, mirror_plane, mirror_share};
pub use mirror_sea::sea_distance;
pub use sspr::{PlaneCandidate, blended_level, nearest_plane, plane_distance, reflection_plane};
// Renamed at the root: `Medium` would clash with the `medium` module (camera medium).
pub use swim::{Medium as SwimMedium, SwimParams, medium as swim_medium};
pub use twin::{CascadeTwin, WaveSample, WaveTwin, origin_phase, tile_coords};
pub use underwater::{translucent_water_length, UnderwaterLight, UnderwaterOptics, ViewMediumMode, sun_term, underwater_colour};
pub use cover::{Cover, CoverMap, CoverSample};
pub use volume::{DryVolumes, Placement, Volume, VolumeError, VolumeShape};
pub use wet_tiles::WetTiles;
pub use window::Window;

use sf_coords::WorldPos;
pub use sf_world::WorldspaceId;
use sf_world::{RecordRef, Worldspace};

/// This crate's tunables (declared beside their settings structs, whose `Default`s read them).
pub const TUNABLES: &[&dyn sf_tunables::AnyDef] = &[
    &body_mesh::LAKE_MAX_TRIANGLE_M2,
    &body_mesh::LAKE_MIN_ANGLE_DEG,
    &body_mesh::LAKE_MAX_STEINER,
    &body_mesh::RIVER_SPACING_M,
    &body_mesh::RIVER_CROSS_SAMPLES,
    &flow_field::FLOW_COLUMNS,
    &flow_field::FLOW_BEND,
    &flow_field::FLOW_FILM_M,
    &flow_field::FLOW_SOLVE_TOLERANCE,
    &flow_field::FLOW_SOLVE_SWEEPS,
    &body_mesh::RIVER_BANK_EXTEND_M,
    &network::NETWORK_CELL_M,
    &network::NETWORK_COARSER,
    &network::NETWORK_TO_SHORE,
    &network::NETWORK_MANNING_N,
    &network::NETWORK_FILM_M,
    &network::NETWORK_COURANT,
    &network::NETWORK_REST_M_PER_MIN,
    &network::NETWORK_REST_SHARE,
    &network::NETWORK_REST_OUTFLOW,
    &network::NETWORK_STEPS,
    &network::NETWORK_COARSE_STARTS,
    &network::NETWORK_SEARCH_CELLS,
    &solids::SOLID_GAP_M,
    &sea_wind::SEA_WIND_MPS,
    &network::NETWORK_TILE_M,
    &network::FALL_MIN_DROP_M,
    &network::sheet::FALL_MIN_FLOW,
    &network::sheet::FALL_ROW_M,
    &network::FALL_MIN_GRADE,
    &network::FALL_DROWNED_M,
    &shore::SURF_HEIGHT_GAIN,
    &shore::SURF_BREAK_CREST_MIN_M,
    &shore::SURF_BREAK_SHARPNESS,
    &shore::SURF_GAP_CELL_M,
    &shore::SURF_FOAM_BORE_DECAY_RAD,
    &shore::SURF_FOAM_FRONT_RAD,
    &shore::SURF_FOAM_LACE_CELL_M,
    &shore::SURF_FOAM_LACE_AGED,
    &shore::SURF_FOAM_ALBEDO_AGED,
    &shore::SURF_FOAM_AGED_TINT,
    &shore::SURF_FOAM_AGED_OPACITY,
    &shore::SURF_FOAM_BUMP_M,
    &shore::SURF_FOAM_SWASH_RESIDUE_RAD,
    &shore::SURF_FOAM_SWASH_SPREAD,
    &shore::SHORE_FOAM_FULL_BREAKING,
    &breath::HOLD_S,
    &breath::REFILL_S,
    &breath::DAMAGE_PER_S,
    &breath::SUBMERGED_FRACTION,
    &volume::VOLUME_REACH_M,
    &volume::VOLUMES,
];

/// Default CPU twin grid (water.md: 64²).
pub const TWIN_RESOLUTION: usize = 64;

impl WaveTwin {
    /// The twin of the first `count` cascades (1-4) of a sea state, on an `n × n` grid each.
    pub fn new(
        params: &SpectrumParams,
        cascades: &Cascades,
        seed: u32,
        count: usize,
        n: usize,
    ) -> Self {
        assert!(
            (1..=4).contains(&count) && count <= cascades.len(),
            "the twin evaluates 1-4 cascades"
        );
        let cascades = (0..count)
            .map(|i| CascadeTwin::new(&H0::generate(params, cascades, i, n, seed), params))
            .collect();
        Self { cascades }
    }

    /// The twin of a spectrum transition (W-WIND, [`SeaWind`]): `mix(from, to, w)` with `w` from
    /// [`Self::set_mix`] (0 = the `from` sea). Same seed, so the phases are the same in both.
    pub fn blended(
        from: &SpectrumParams,
        to: &SpectrumParams,
        cascades: &Cascades,
        seed: u32,
        count: usize,
        n: usize,
    ) -> Self {
        assert!(
            (1..=4).contains(&count) && count <= cascades.len(),
            "the twin evaluates 1-4 cascades"
        );
        let cascades = (0..count)
            .map(|i| {
                let a = H0::generate(from, cascades, i, n, seed);
                let b = H0::generate(to, cascades, i, n, seed);
                CascadeTwin::blended(&a, &b, to)
            })
            .collect();
        Self { cascades }
    }

    /// The transition weight of every cascade ([`SeaTransition::weight`]).
    pub fn set_mix(&mut self, w: f32) {
        for c in &mut self.cascades {
            c.set_mix(w);
        }
    }

    /// Twin from already generated (e.g. blended) amplitudes.
    pub fn from_h0(h0: &[H0], params: &SpectrumParams) -> Self {
        assert!(
            (1..=4).contains(&h0.len()),
            "the twin evaluates 1-4 cascades"
        );
        Self {
            cascades: h0.iter().map(|h| CascadeTwin::new(h, params)).collect(),
        }
    }
}

/// How a content pack gets rivers (water.md "Rivers").
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RiverPolicy {
    /// Use the content's river records.
    Authored,
    /// No new water: bake flow on the water the content already has.
    FlowOnly,
    /// Create rivers above sea level from drainage.
    Generate { min_catchment_km2: f32, carve: bool },
}

/// Adapter hook: the water bodies of a worldspace.
pub trait WaterSource: Send + Sync {
    /// Bodies of `ws`. The default is the one body `Worldspace::sea_level` implies.
    fn bodies(&self, id: &WorldspaceId, ws: &Worldspace, out: &mut Vec<WaterBody>) {
        out.extend(WaterBody::from_worldspace(id, ws));
    }

    fn river_policy(&self) -> RiverPolicy {
        RiverPolicy::Authored
    }

    /// The ocean's sea state inputs other than wind (fetch, depth, amplitude, chop) for `ws`.
    fn ocean_spectrum(&self, _id: &WorldspaceId) -> SpectrumParams {
        SpectrumParams::default()
    }
}

/// The framework default: bodies from `sea_level` only.
pub struct DefaultWaterSource;

impl WaterSource for DefaultWaterSource {}

/// Adapter hook: optics by area (a swamp inside the ocean). Rasterized per worldspace at bake (W3).
pub trait WaterOpticsSource: Send + Sync {
    fn optics_at(&self, ws: &WorldspaceId, at: WorldPos) -> Option<RecordRef>;
}
