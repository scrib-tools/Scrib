//! What the floating origin moves with it.

use bevy_app::{App, PostUpdate};
use bevy_ecs::prelude::*;
use bevy_log::info;
use bevy_math::{IVec3, Vec3};
use bevy_render::view::OriginRebase;
use bevy_transform::TransformSystems;
use sf_coords::{GRID_CELL, WorldPos};
use sf_diag_bevy::DiagCounters;
use sf_sky_bevy::{SkyRenderOptions, SkySystems, TemporalHistory};
use sf_terrain_bevy::{TerrainCamera, TerrainOrigin, TerrainSystems};
use sf_world::WorldspaceId;
use sf_world_bevy::big_space::prelude::Grid;
use sf_world_bevy::origin_rebase::{ShiftHandling, ShiftRebase, on_shift};
use sf_world_bevy::{ActiveWorldspace, WorldspaceRoot};

/// The render-space height of the world's zero with the floating origin in cell `origin`.
#[must_use]
#[allow(clippy::cast_precision_loss)] // cells are small integers
pub fn sea_level(origin: IVec3) -> f32 {
    -(origin.y as f32) * GRID_CELL
}

/// [`sync_origin`] in its place in the frame, with temporal history kept over a shift. A game with more to move along schedules
/// it itself.
pub fn add_origin(app: &mut App) {
    app.insert_resource(ShiftRebase(true)).add_systems(
        PostUpdate,
        sync_origin.in_set(TerrainSystems::Origin).after(TransformSystems::Propagate).before(TerrainSystems::Update).before(SkySystems::Origin),
    );
}

/// The floating origin's cell drives the terrain's render origin and the atmosphere's sea level. Runs after `big_space`'s
/// propagation, before the terrain update and the sky's atmosphere placement, so all of them move in the same frame as the
/// origin. The origin is that of the worldspace the terrain camera stands in, else the active worldspace's.
#[allow(clippy::too_many_arguments)] // system parameters
pub fn sync_origin(
    roots: Query<(&WorldspaceRoot, &Grid)>,
    active: Res<ActiveWorldspace>,
    terrain_camera: Query<&ChildOf, With<TerrainCamera>>,
    mut terrain_origin: ResMut<TerrainOrigin>,
    (sky, history): (Option<ResMut<SkyRenderOptions>>, Option<ResMut<TemporalHistory>>),
    counters: Option<Res<DiagCounters>>,
    (rebase_on, mut rebase, mut last_grid): (Res<ShiftRebase>, Query<&mut OriginRebase>, Local<Option<WorldspaceId>>),
) {
    // FLICKER-1: no rebase unless this frame shifts (below).
    for mut r in &mut rebase {
        r.set_if_neq(OriginRebase::default());
    }
    let by_camera = terrain_camera.iter().next().and_then(|parent| roots.get(parent.parent()).ok());
    let by_active = || active.0.as_ref().and_then(|ws| roots.iter().find(|(r, _)| r.id == *ws));
    let Some((root, grid)) = by_camera.or_else(by_active) else { return };
    let same_grid = last_grid.as_ref() == Some(&root.id);
    if !same_grid {
        *last_grid = Some(root.id.clone());
    }
    let c = grid.local_floating_origin().cell();
    let origin = WorldPos::new(IVec3::new(c.x, c.y, c.z), Vec3::ZERO);
    if terrain_origin.0 != origin {
        // FLICKER-1 (ST-2): the terrain, impostors and GPU-batched statics pair this frame's
        // positions with last frame's view: the camera's `OriginRebase` moves their previous
        // positions into last frame's render space, so temporal history (TAA/DLSS) is kept.
        // A grid change (teleport), the first frame and the switch off start it over
        // instead (one frame of plain anti-aliasing: the periodic pop of ST-2).
        match on_shift(terrain_origin.0.cell, origin.cell, GRID_CELL, same_grid, *rebase_on) {
            ShiftHandling::Rebase(v) => {
                for mut r in &mut rebase {
                    r.0 = v;
                }
                info!("origin shift {} -> {}: rebase {v} (history kept)", terrain_origin.0.cell, origin.cell);
            }
            ShiftHandling::Reset => {
                if let Some(mut history) = history {
                    history.reset = true;
                }
                info!("origin shift {} -> {}: history reset", terrain_origin.0.cell, origin.cell);
            }
        }
        terrain_origin.0 = origin;
        // big_space re-expresses every resident transform: a hitch suspect.
        if let Some(c) = &counters {
            c.add_named("world/origin_shifts", "count", 1.0);
        }
    }
    let sea_level = sea_level(origin.cell);
    if let Some(mut sky) = sky.filter(|s| (s.sea_level - sea_level).abs() > f32::EPSILON) {
        sky.sea_level = sea_level;
    }
}
