//! The low ground the valley fog lies on (weather/fog.md "Valley fog"): the resident terrain's heights on
//! the fog map's lattice around the camera, filtered off the frame, handed to `sf_atmos_bevy::FogGround`.
//!
//! The heights are read from one terrain level whose samples are [`TEXEL_M`] apart. Its window reaches 16 km,
//! past the fog's 8.2 km, and it loads before the finer ones; a place therefore has one height at every
//! distance, and neither finer tiles streaming in nor a recenter changes the fog on it.

use std::sync::Arc;

use bevy::math::{DVec2, I64Vec2};
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use sf_atmos_bevy::sf_atmos::valley_fog::{Grid, low_ground};
use sf_atmos_bevy::{FogGround, ValleyFogLook};
use sf_terrain_bevy::sf_terrain::{ResidentTile, TILE_QUADS, TerrainHeights, TileCoord, global_coords};
use sf_terrain_bevy::{TerrainCamera, TerrainHeightsMap, TerrainOrigin, TerrainSystems};
use sf_world_bevy::WorldspaceRecords;

/// Texels per side: the world weather map's, so the two maps cover the same land.
pub(crate) const SIZE: usize = 256; // tunables: const (the weather map's layout)
/// The terrain level read, and the spacing of its samples.
pub(crate) const LEVEL: u8 = 7; // tunables: const (the level whose samples are `TEXEL_M` apart)
pub(crate) const TEXEL_M: f64 = 64.0; // tunables: const (the weather map's layout)
/// The camera moves this many texels before the grid follows it.
const RECENTER: i64 = 8; // tunables: const (a half kilometer of a 16 km map; no look: the land keeps its values)

/// What the last grid was made from.
#[derive(Clone, Default)]
pub(crate) struct Made {
    /// The grid's first sample, in level samples.
    pub(crate) corner: I64Vec2,
    radius: usize,
    water: f32,
    /// The tiles under it (a missing one is still loading, or has no terrain).
    pub(crate) tiles: Vec<(TileCoord, Option<Arc<ResidentTile>>)>,
}

impl Made {
    fn same(&self, o: &Self) -> bool {
        let tile = |t: &Option<Arc<ResidentTile>>| t.as_ref().map(Arc::as_ptr);
        self.corner == o.corner
            && self.radius == o.radius
            && self.water.to_bits() == o.water.to_bits()
            && self.tiles.iter().map(|(c, t)| (*c, tile(t))).eq(o.tiles.iter().map(|(c, t)| (*c, tile(t))))
    }

    /// The altitude of level sample `at`, at least the water's; the water where no tile is.
    fn height(&self, at: I64Vec2) -> f32 {
        let (tile, local) = place(at);
        let h = self.tiles.iter().find(|(c, _)| *c == tile).and_then(|(_, t)| t.as_ref()).map(|t| t.tile.get(local[0], local[1]));
        h.map_or(self.water, |h| h.max(self.water))
    }

    /// The low ground over the grid. It is filtered with the land its window reaches past the edge, so
    /// a texel's value does not depend on where the grid lies.
    pub(crate) fn low(&self) -> Vec<f32> {
        let apron = apron(self.radius);
        let size = SIZE + 2 * apron;
        let first = self.corner - I64Vec2::splat(to_i64(apron));
        let heights: Vec<f32> = (0..size * size).map(|i| self.height(first + I64Vec2::new(to_i64(i % size), to_i64(i / size)))).collect();
        let low = low_ground(&Grid { size, values: &heights }, self.radius);
        (apron..apron + SIZE).flat_map(|z| low[z * size + apron..z * size + apron + SIZE].iter().copied()).collect()
    }
}

/// Texels the filter reads past the grid: its two passes, a radius each.
fn apron(radius: usize) -> usize {
    2 * radius
}

fn to_i64(n: usize) -> i64 {
    i64::try_from(n).expect("a texel count")
}

/// The tile of level sample `at` and the sample in it.
fn place(at: I64Vec2) -> (TileCoord, [usize; 2]) {
    let quads = to_i64(TILE_QUADS);
    let tile = |v: i64| i32::try_from(v.div_euclid(quads)).expect("the i32 cell grid");
    let local = |v: i64| usize::try_from(v.rem_euclid(quads)).expect("not negative");
    (TileCoord::new(LEVEL, tile(at.x), tile(at.y)), [local(at.x), local(at.y)])
}

/// Absolute (x, z) of level sample `at`, and its inverse in samples ([`global_coords`]'s lattice).
#[allow(clippy::cast_precision_loss)]
pub(crate) fn meters(at: I64Vec2) -> DVec2 {
    at.as_dvec2() * TEXEL_M - DVec2::splat(128.0)
}

/// What to make for a camera at `cam` (in level samples): the grid stays while it is within [`RECENTER`].
pub(crate) fn wanted(kept: Option<I64Vec2>, cam: DVec2, radius: usize, water: f32, land: &TerrainHeights) -> Made {
    let centered = cam.round().as_i64vec2() - I64Vec2::splat(to_i64(SIZE / 2));
    let corner = kept.filter(|k| (*k - centered).abs().max_element() < RECENTER).unwrap_or(centered);
    let past = to_i64(apron(radius));
    let (lo, hi) = (place(corner - past).0, place(corner + to_i64(SIZE - 1) + past).0);
    let tiles = (lo.z..=hi.z).flat_map(|z| (lo.x..=hi.x).map(move |x| TileCoord::new(LEVEL, x, z)));
    Made { corner, radius, water, tiles: tiles.map(|c| (c, land.get(c).cloned())).collect() }
}

/// What the last grid was made from, and the running one.
#[derive(Resource, Default)]
struct FogGroundState {
    made: Option<Made>,
    task: Option<Task<(I64Vec2, Vec<f32>)>>,
}

/// Keeps [`FogGround`] around the camera.
pub struct FogGroundPlugin;

impl Plugin for FogGroundPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FogGroundState>()
            .add_systems(PostUpdate, fog_ground.after(TerrainSystems::Update).before(sf_atmos_bevy::CloudSystems::Drive));
    }
}

/// A new grid when the camera left the last one's middle, its terrain loaded or the radius changed.
#[allow(clippy::too_many_arguments, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn fog_ground(
    mut state: ResMut<FogGroundState>,
    (look, weather): (Res<ValleyFogLook>, Res<sf_weather_bevy::WeatherLookScale>),
    heights: Res<TerrainHeightsMap>,
    origin: Res<TerrainOrigin>,
    records: Option<Res<WorldspaceRecords>>,
    camera: Query<&GlobalTransform, With<TerrainCamera>>,
    mut ground: ResMut<FogGround>,
) {
    if let Some(task) = state.task.as_mut() {
        let Some((corner, low)) = block_on(poll_once(task)) else { return };
        state.task = None;
        // A sample is the middle of its texel.
        let corner = meters(corner) - 0.5 * TEXEL_M;
        let generation = ground.generation + 1;
        *ground = FogGround { low: Arc::new(low), size: SIZE as u32, corner, texel_m: TEXEL_M, generation };
    }
    // `sky.fog.valley` off: nothing reads the ground.
    let Some(cam) = camera.iter().next().filter(|_| weather.valley) else { return };
    let ws = mw_world::ids::exterior();
    let Some(land) = heights.0.get(&ws) else { return };
    let cam = global_coords(origin.0.offset(cam.translation())) / f64::from(1_u32 << LEVEL);
    let radius = (f64::from(look.ground_radius_m) / TEXEL_M).round().max(1.0) as usize;
    let water = records.as_ref().and_then(|r| r.0.get(&ws)).and_then(|w| w.sea_level).unwrap_or(0.0);
    let next = wanted(state.made.as_ref().map(|m| m.corner), cam, radius, water, land);
    // Nothing loaded yet: the flat ground stays.
    if state.made.as_ref().is_some_and(|m| m.same(&next)) || next.tiles.iter().all(|(_, t)| t.is_none()) {
        return;
    }
    state.made = Some(next.clone());
    state.task = Some(AsyncComputeTaskPool::get().spawn(async move { (next.corner, next.low()) }));
}

#[cfg(test)]
#[path = "fog_ground_tests.rs"]
mod tests;
