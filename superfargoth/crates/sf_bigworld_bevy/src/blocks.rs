//! A tile's trees as the impostors draw them: clusters of up to [`CLUSTER_CARDS`] trees, each a header and its 16-byte
//! instances. A cluster takes one place of the pool, the storage buffer of
//! [`TreeImpostorMaterial`](crate::impostor::TreeImpostorMaterial), and is drawn by the slot of the same number.
//! [`crate::far_trees`] decides which clusters are there.

use bevy_asset::{AssetId, Assets, RenderAssetUsages};
use bevy_ecs::prelude::*;
use bevy_light::{NotShadowCaster, TransmittedShadowReceiver};
use bevy_math::{DVec3, Mat3, Vec3};
use bevy_pbr::MeshMaterial3d;
use bevy_pbr::gpu_instance_batch::GpuBatchedMesh3d;
use bevy_render::storage::ShaderBuffer;
use sf_bigworld::{Instance, PackedInstance, PackedTile, TileKey, canopy_math};

use crate::impostor::{CLUSTER_CARDS, SpeciesCard, TreeCards, TreeImpostorMaterial};
use crate::upload;

/// Bytes of one place of the pool: a header and a whole cluster.
pub(crate) const CLUSTER_BYTES: usize = (1 + CLUSTER_CARDS as usize) * PackedInstance::BYTES;

/// On the instance batch of the cards.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct TreeImpostorBatch;

/// A tile's trees, ready for the GPU.
pub(crate) struct TreeBlock {
    /// The clusters, every one but the last [`CLUSTER_BYTES`] long: a header (the lowest and the highest foot of the tile over
    /// `middle` as f32 bits, the cluster's tree count, 0), then its trees. The trees are in the order of their rank, so that
    /// far away the first clusters are enough.
    bytes: Vec<u8>,
    /// Rank of each cluster's first tree.
    first_ranks: Vec<f32>,
    pub count: u32,
    /// The middle of the tile and of its heights, world metres.
    pub middle: DVec3,
    /// Half the size of the box all feet are in around it, metres.
    feet: DVec3,
    /// The same for the cards.
    pub half: Vec3,
}

impl TreeBlock {
    /// Packs `trees` of tile `key`; `cards` are the species'. The order of `trees` becomes that of their rank.
    pub fn pack(key: TileKey, tile_m: f32, trees: &mut [Instance], cards: &[SpeciesCard]) -> Self {
        // The last to leave first: a tree is there while its rank is below the share that stays.
        trees.sort_by(|a, b| canopy_math::rank(a.seed).total_cmp(&canopy_math::rank(b.seed)));
        let tile = PackedTile::pack(key, tile_m, trees);
        let head = &tile.header;
        let half_y = 0.5 * (head.y_max - head.y_min);
        let mut packed = Vec::with_capacity(trees.len() * PackedInstance::BYTES);
        tile.write_le_bytes(&mut packed);
        let clusters = trees.len().div_ceil(CLUSTER_CARDS as usize);
        let mut bytes = Vec::with_capacity(packed.len() + clusters * PackedInstance::BYTES);
        for cluster in packed.chunks(CLUSTER_CARDS as usize * PackedInstance::BYTES) {
            #[allow(clippy::cast_possible_truncation, reason = "at most CLUSTER_CARDS")]
            let count = (cluster.len() / PackedInstance::BYTES) as u32;
            bytes.extend([(-half_y).to_bits(), half_y.to_bits(), count, 0].into_iter().flat_map(u32::to_le_bytes));
            bytes.extend(cluster);
        }
        // How far a card can reach from its tree's foot, whichever way the tree leans.
        let pad = trees
            .iter()
            .filter_map(|t| cards.get(usize::from(t.species)).map(|c| t.scale * (c.middle_m.abs() + c.radius_m)))
            .fold(0.0, f32::max);
        let [x, z] = key.min_corner(tile_m);
        let half_tile = 0.5 * f64::from(tile_m);
        Self {
            bytes,
            first_ranks: trees.iter().step_by(CLUSTER_CARDS as usize).map(|t| canopy_math::rank(t.seed)).collect(),
            count: head.count,
            middle: DVec3::new(x + half_tile, f64::from(head.y_min).midpoint(f64::from(head.y_max)), z + half_tile),
            feet: DVec3::new(half_tile, 0.5 * (f64::from(head.y_max) - f64::from(head.y_min)), half_tile),
            half: Vec3::new(0.5 * tile_m, half_y, 0.5 * tile_m) + pad,
        }
    }

    /// Clusters that hold every tree of the share `keep` that stays.
    #[allow(clippy::cast_possible_truncation, reason = "below the count of trees, a u32")]
    pub fn clusters_active(&self, keep: f32) -> u32 {
        self.first_ranks.partition_point(|first| *first < keep) as u32
    }

    /// Trees of the first `clusters` clusters.
    pub fn trees_in(&self, clusters: u32) -> u32 {
        self.count.min(clusters * CLUSTER_CARDS)
    }

    /// No foot is nearer to `eye` than this, metres.
    pub fn nearest(&self, eye: DVec3) -> f64 {
        ((eye - self.middle).abs() - self.feet).max(DVec3::ZERO).length()
    }

    /// What place of the pool holds for cluster `cluster`.
    pub fn cluster(&self, cluster: usize) -> &[u8] {
        let first = cluster * CLUSTER_BYTES;
        &self.bytes[first..self.bytes.len().min(first + CLUSTER_BYTES)]
    }

    /// Appends the slot that draws what is at `place` of the pool, a cluster of this block, seen from the render origin
    /// `zero`. It lies at the tile's middle; its scale is only the box for culling.
    pub fn push_slot(&self, out: &mut Vec<u8>, place: u32, zero: DVec3) {
        upload::push_slot(out, Mat3::from_diagonal(self.half), (self.middle - zero).as_vec3(), place);
    }
}

impl TreeCards {
    /// Gives the material a new, empty pool of `clusters` places for trees of tiles `tile_m` wide, and a batch that draws them.
    /// It casts no shadow (fill rule 1).
    pub fn pool(
        &mut self,
        clusters: u32,
        tile_m: f32,
        buffers: &mut Assets<ShaderBuffer>,
        materials: &mut Assets<TreeImpostorMaterial>,
    ) -> (AssetId<ShaderBuffer>, impl Bundle + use<>) {
        self.params.look.x = tile_m;
        let trees = buffers.add(ShaderBuffer::with_size(u64::from(clusters) * CLUSTER_BYTES as u64, RenderAssetUsages::default()));
        let buffer = trees.id();
        if let Some(mut m) = materials.get_mut(&self.material) {
            m.params = self.params;
            m.trees = trees;
        }
        let mesh = GpuBatchedMesh3d { mesh: self.mesh.clone(), max_capacity: clusters, ranges: Vec::new() };
        // Else a leaf in shadow glows as if the sun were behind it, as with the near trees' leaves.
        let shadows = (NotShadowCaster, TransmittedShadowReceiver);
        (buffer, (mesh, MeshMaterial3d(self.material.clone()), shadows, TreeImpostorBatch))
    }
}
