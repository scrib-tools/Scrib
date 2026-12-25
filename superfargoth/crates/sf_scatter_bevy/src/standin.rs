//! Stand-in plants as placements: one shared mesh per model id, one shared material for all (the colours are the
//! vertices'), one entity per plant, or one per kind and cell ([`crate::PlantBatch`]).

use std::collections::HashMap;
use std::sync::Arc;

use bevy_asset::{Assets, Handle, RenderAssetUsages};
use bevy_camera::primitives::Aabb;
use bevy_camera::visibility::{NoAutoAabb, NoCpuCulling, VisibilityRange};
use bevy_color::{ColorToComponents, LinearRgba, Srgba};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_mesh::{Indices, Mesh, Mesh3d, PrimitiveTopology};
use bevy_pbr::{MeshMaterial3d, StandardMaterial};
use sf_vfs::VfsPath;
use sf_world::IndexedPlacement;
use sf_world_bevy::{PlacementSpawner, SpawnCx, StaticGpuCulling, shared_range};
use sf_worldgen::standin::{StandinLook, StandinMesh, mesh};

use crate::batch::{self, Plant};
use crate::{ScatterLayer, ScatterView};

/// The end of a plant nothing ends.
// tunables: const (maths: an open range end, not a distance anyone tunes)
const OPEN_END_M: f32 = 1.0e7;
/// Leaves and bark of a stand-in: no gloss.
// tunables: const (a stand-in's plain matte material, gone with the first real model)
const ROUGHNESS: f32 = 0.95;

/// A stand-in's mesh as a Bevy one: the vertex colours from sRGB to linear.
#[must_use]
pub fn standin_mesh(m: &StandinMesh) -> Mesh {
    let linear = |c: &[f32; 3]| LinearRgba::from(Srgba::rgb(c[0], c[1], c[2])).to_f32_array();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, m.positions.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, m.normals.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, m.colors.iter().map(linear).collect::<Vec<_>>())
        .with_inserted_indices(Indices::U32(m.indices.clone()))
}

/// The spawner of plants whose model id has a [`StandinLook`]; any other id draws nothing. The clones of one
/// ([`Self::on`], one per layer) share its meshes and its material.
#[derive(Clone)]
pub struct StandinSpawner {
    models: Arc<HashMap<VfsPath, (Handle<Mesh>, Aabb)>>,
    material: Handle<StandardMaterial>,
    layer: ScatterLayer,
}

impl StandinSpawner {
    /// Builds the mesh of every model id of `looks`. The layer is the canopy's until [`Self::on`] says another.
    pub fn new<'a>(
        looks: impl IntoIterator<Item = (&'a VfsPath, &'a StandinLook)>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Self {
        let models = looks.into_iter().map(|(id, look)| {
            let m = mesh(look);
            let at = m.positions.iter().map(|&p| Vec3::from_array(p));
            let (lo, hi) = at.fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
            (id.clone(), (meshes.add(standin_mesh(&m)), Aabb::from_min_max(lo, hi)))
        });
        Self {
            models: Arc::new(models.collect()),
            material: materials.add(StandardMaterial { perceptual_roughness: ROUGHNESS, ..StandardMaterial::default() }),
            layer: ScatterLayer::Canopy,
        }
    }

    /// The same one drawing as `layer`: its draw distance.
    #[must_use]
    pub fn on(&self, layer: ScatterLayer) -> Self {
        Self { layer, ..self.clone() }
    }

    /// Meshes held, for the boot summary.
    #[must_use]
    pub fn mesh_count(&self) -> usize {
        self.models.len()
    }
}

impl PlacementSpawner for StandinSpawner {
    fn spawn(&self, world: &mut World, cx: &SpawnCx<'_>, placement: &IndexedPlacement) -> u32 {
        let Some((mesh, aabb)) = placement.placement.model.as_ref().and_then(|m| self.models.get(m)) else { return 0 };
        let ends = cx.max_distance > 0.0 && cx.max_distance.is_finite();
        let mut end = if ends { [cx.max_distance, cx.end_band.max(0.0)] } else { [OPEN_END_M, 0.0] };
        if let Some(d) = world.get_resource::<ScatterView>().and_then(|v| v.draw_m(self.layer)).filter(|d| d[0] < end[0]) {
            end = d;
        }
        if world.get_resource::<ScatterView>().is_some_and(|v| v.batches(world)) {
            let plant = Plant { mesh, material: &self.material, layers: cx.layers, at: cx.local, ends: [end[0], end[0] + end[1]] };
            batch::add(world, cx.parent, &plant);
            return 0;
        }
        let range = VisibilityRange { start_margin: 0.0..0.0, end_margin: end[0]..end[0] + end[1], use_aabb: false };
        let bundle = (
            Mesh3d(mesh.clone()),
            MeshMaterial3d(self.material.clone()),
            shared_range(range),
            cx.local,
            cx.layers.clone(),
            *aabb,
            NoAutoAabb,
            ChildOf(cx.parent),
        );
        // Plants never move: GPU-culled like statics when the app allows it.
        if StaticGpuCulling::on(world) {
            world.spawn((bundle, NoCpuCulling));
        } else {
            world.spawn(bundle);
        }
        1
    }

    fn needs_model(&self, _placement: &IndexedPlacement) -> bool {
        false
    }
}
