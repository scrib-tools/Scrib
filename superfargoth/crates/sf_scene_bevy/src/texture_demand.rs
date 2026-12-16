//! The static scene's texture wants (textures.md §6 "Demand", slice S4c): the scene's batches are
//! `GpuBatchedMesh3d` draws, not `Mesh3d` entities, so the streamer's own draw pass
//! (`sf_texture_bevy::stream::want_mesh_draws`) never sees them. Their wants come from the baked
//! `texture.demand` product of each resident cell ([`sf_scene::demand`]): every cluster a view's
//! frustum touches wants each of its textures at the level its distance and UV density call for,
//! through [`TextureStreamer::want`] in [`TextureStreamSystems::Wanted`].
//!
//! A cluster is the unit of the estimate (`ByroRedux` `compute_wanted` works per instance): one
//! sphere of up to `sf_scene::demand::MAX_CLUSTER_RADIUS` around the placements that draw its
//! textures, each texture at its densest use there. A cell with no product (not baked) wants
//! nothing: its textures stay at their floor.
//!
//! Textures are matched by [`sf_scene::demand::texture_id`] of the path a streamed image loaded
//! from (the bake hashes the material's reference, the runtime the served path: same stem); the
//! map is rebuilt only when the set of streamed images changes ([`TextureStreamer::generation`]).
//!
//! **Reveal.** [`hold_reveal_for_promotions`] names the hold [`REVEAL_HOLD`] in
//! [`sf_world_bevy::RevealHolds`] while promotions are requested, being read or queued, so a door
//! fade or the loading screen lifts on the arrival's streamed detail (textures.md §6 "Reveal
//! gate"; Unreal's loading screen waits for texture streaming). Promotions the budget declined
//! are not work and never hold; the gate's own cap ends a hold that never clears.
//!
//! [`TextureStreamSystems::Wanted`]: sf_texture_bevy::TextureStreamSystems::Wanted

use std::collections::HashMap;

use bevy_asset::io::Reader;
use bevy_asset::{Asset, AssetId, AssetLoader, AssetServer, Assets, Handle, LoadContext};
use bevy_camera::primitives::{Frustum, Sphere};
use bevy_camera::{Camera, Projection};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_math::{IVec3, Vec3, Vec3A};
use bevy_reflect::TypePath;
use bevy_transform::components::GlobalTransform;
use sf_coords::WorldPos;
use sf_model_bevy::baked_path;
use sf_scene::demand::{CellDemand, DEMAND_EXT, DEMAND_STEP, DemandError, texture_id};
use sf_texture::stream::{self, WantedCase, WantedDraw};
use sf_texture_bevy::{TextureStreamSettings, TextureStreamer};
use sf_world::WorldspaceId;
use sf_world_bevy::{RevealHolds, WorldOrigin};

use crate::residency::SceneSpaces;

/// The [`RevealHolds`] name of the streamer's pending promotions.
pub const REVEAL_HOLD: &str = "texture.stream";

/// Hold every reveal while the streamer has promotion work (module docs, "Reveal").
pub fn hold_reveal_for_promotions(streamer: Res<TextureStreamer>, holds: Option<ResMut<RevealHolds>>) {
    let Some(mut holds) = holds else { return };
    let pending = !streamer.registry.promotions_idle();
    if holds.is_pending(REVEAL_HOLD) != pending {
        holds.set(REVEAL_HOLD, pending);
    }
}

/// A cell's `texture.demand` product, decoded.
#[derive(Asset, TypePath, Debug)]
pub struct DemandAsset(pub CellDemand);

#[derive(Debug, thiserror::Error)]
pub enum DemandLoadError {
    #[error("reading a texture demand product: {0}")]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Demand(#[from] DemandError),
}

/// Loads a cell's `texture.demand` product.
#[derive(Default, TypePath)]
pub struct DemandLoader;

const EXTENSIONS: &[&str] = &[DEMAND_EXT];

impl AssetLoader for DemandLoader {
    type Asset = DemandAsset;
    type Settings = ();
    type Error = DemandLoadError;

    async fn load(&self, reader: &mut dyn Reader, (): &(), _: &mut LoadContext<'_>) -> Result<DemandAsset, DemandLoadError> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        Ok(DemandAsset(CellDemand::read(&bytes)?))
    }

    fn extensions(&self) -> &[&str] {
        EXTENSIONS
    }
}

/// The demand product of every resident scene cell, and the streamed images by texture id.
#[derive(Resource, Default)]
pub struct SceneDemand {
    cells: HashMap<(WorldspaceId, IVec3), Handle<DemandAsset>>,
    images: HashMap<u64, Vec<AssetId<Image>>>,
    generation: Option<u64>,
}

impl SceneDemand {
    /// Cells whose demand is loading or loaded.
    pub fn cell_count(&self) -> usize {
        self.cells.len()
    }

    /// Streamed images a texture id names (one per load settings of its path).
    pub fn images_of(&self, id: u64) -> &[AssetId<Image>] {
        self.images.get(&id).map_or(&[], Vec::as_slice)
    }
}

/// Load the demand of every cell the scene holds a table for; drop it with the cell.
pub fn track_scene_demand(server: Res<AssetServer>, spaces: Res<SceneSpaces>, mut demand: ResMut<SceneDemand>) {
    demand.cells.retain(|(ws, cell), _| spaces.0.get(ws).is_some_and(|s| s.tables.contains_key(cell)));
    for (ws, state) in &spaces.0 {
        for &cell in state.tables.keys() {
            demand.cells.entry((ws.clone(), cell)).or_insert_with(|| {
                server.load(baked_path(DEMAND_STEP, &sf_scene::cell_subject(ws.as_str(), cell), Some(DEMAND_EXT)))
            });
        }
    }
}

/// Every cluster of the origin's worldspace a view's frustum touches wants its textures
/// (`ByroRedux` `compute_wanted`, per cluster; module docs).
pub fn want_scene_demand(
    mut streamer: ResMut<TextureStreamer>,
    settings: Res<TextureStreamSettings>,
    mut demand: ResMut<SceneDemand>,
    assets: Res<Assets<DemandAsset>>,
    spaces: Res<SceneSpaces>,
    origin: Option<Res<WorldOrigin>>,
    cameras: Query<(&Camera, &GlobalTransform, &Projection, &Frustum), Without<sf_view_bevy::Offscreen>>,
) {
    if streamer.registry.is_empty() {
        return;
    }
    let demand = &mut *demand;
    if demand.generation != Some(streamer.generation()) {
        demand.generation = Some(streamer.generation());
        demand.images.clear();
        for (image, path) in streamer.streamed() {
            demand.images.entry(texture_id(&path.path().to_string_lossy())).or_default().push(image);
        }
    }
    let views: Vec<([f32; 3], f32, &Frustum)> = cameras
        .iter()
        .filter(|(camera, ..)| camera.is_active)
        .filter_map(|(camera, transform, projection, frustum)| {
            let Projection::Perspective(p) = projection else { return None };
            let height = camera.physical_viewport_size().map_or(settings.fallback_height_px, |s| s.y);
            Some((transform.translation().to_array(), stream::px_per_unit_at_unit_depth(height, p.fov), frustum))
        })
        .collect();
    if views.is_empty() {
        return;
    }
    let active = origin.as_ref().and_then(|o| o.worldspace.as_ref());
    let mut seen = Vec::with_capacity(views.len());
    for ((ws, _), handle) in &demand.cells {
        if active.is_some_and(|a| a != ws) {
            continue;
        }
        let (Some(state), Some(DemandAsset(cell))) = (spaces.0.get(ws), assets.get(handle)) else { continue };
        let offset = sf_scene::cell_offset(cell.origin_cell, WorldPos::new(state.frame(), Vec3::ZERO));
        for cluster in &cell.clusters {
            let centre = offset + cluster.sphere.center;
            let sphere = Sphere { center: Vec3A::from(centre), radius: cluster.sphere.radius };
            seen.clear();
            seen.extend(views.iter().filter(|(.., f)| f.intersects_sphere(&sphere, true)).map(|&(eye, ppu, _)| (eye, ppu)));
            if seen.is_empty() {
                continue;
            }
            for texture in &cluster.textures {
                // No ρ: the streamer's 1 UV per metre fallback (sf_scene::demand module docs).
                let world_per_uv = texture.rho.filter(|r| *r > 0.0).map_or(1.0, f32::recip);
                let draw = WantedDraw {
                    centre: centre.to_array(),
                    radius: cluster.sphere.radius,
                    scale: 1.0,
                    world_per_uv,
                    case: WantedCase::Drawn,
                };
                for &image in demand.images.get(&texture.id).map_or(&[][..], Vec::as_slice) {
                    let Some(width) = streamer.edge(image) else { continue };
                    for &(eye, ppu) in &seen {
                        streamer.want(image, stream::wanted_level(&draw, eye, ppu, width));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "texture_demand_tests.rs"]
mod tests;
