//! Blocks of trees for the impostors: a block is one tile's header and its 16-byte instances in the storage buffer of
//! [`TreeImpostorMaterial`](crate::impostor::TreeImpostorMaterial), drawn by one slot per [`CLUSTER_CARDS`] trees. The tiles
//! around the camera (slice S3) are to keep these blocks in a pool; so far a test fills one.

use bevy_asset::{Assets, RenderAssetUsages};
use bevy_ecs::prelude::*;
use bevy_light::NotShadowCaster;
use bevy_math::{DVec3, Mat3, Vec3};
use bevy_pbr::MeshMaterial3d;
use bevy_pbr::gpu_instance_batch::GpuBatchedMesh3d;
use bevy_render::storage::ShaderBuffer;
use sf_bigworld::{Instance, PackedInstance, PackedTile, TileKey, canopy_math};

use crate::impostor::{CLUSTER_BITS, CLUSTER_CARDS, SpeciesCard, TreeCards, TreeImpostorMaterial};
use crate::upload;

/// On the instance batch of the cards.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct TreeImpostorBatch;

/// A tile's trees, ready for the GPU.
pub(crate) struct TreeBlock {
    /// The block's entries of the storage buffer from its first: the header (the lowest and the highest foot over `middle` as
    /// f32 bits, the tree count, 0), then the trees in the order they leave in, so that far away the first clusters are enough.
    pub bytes: Vec<u8>,
    pub count: u32,
    /// The middle of the tile and of its heights, world metres.
    pub middle: DVec3,
    /// Half the size of the box all cards are in around it, metres.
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
        let mut bytes = Vec::with_capacity((1 + trees.len()) * PackedInstance::BYTES);
        bytes.extend([(-half_y).to_bits(), half_y.to_bits(), head.count, 0].into_iter().flat_map(u32::to_le_bytes));
        tile.write_le_bytes(&mut bytes);
        // How far a card can reach from its tree's foot, whichever way the tree leans.
        let pad = trees
            .iter()
            .filter_map(|t| cards.get(usize::from(t.species)).map(|c| t.scale * (c.middle_m.abs() + c.radius_m)))
            .fold(0.0, f32::max);
        let [x, z] = key.min_corner(tile_m);
        let half_tile = 0.5 * f64::from(tile_m);
        Self {
            bytes,
            count: head.count,
            middle: DVec3::new(x + half_tile, f64::from(head.y_min).midpoint(f64::from(head.y_max)), z + half_tile),
            half: Vec3::new(0.5 * tile_m, half_y, 0.5 * tile_m) + pad,
        }
    }

    pub const fn clusters(&self) -> u32 {
        self.count.div_ceil(CLUSTER_CARDS)
    }

    /// Appends the slot of cluster `cluster` of this block, which lies at place `block` of the buffer, seen from the render
    /// origin `zero`. Its place is the tile's middle, its scale only the box for culling.
    pub fn push_slot(&self, out: &mut Vec<u8>, block: u32, cluster: u32, zero: DVec3) {
        debug_assert!(cluster < 1 << CLUSTER_BITS && block < 1 << (32 - CLUSTER_BITS));
        upload::push_slot(out, Mat3::from_diagonal(self.half), (self.middle - zero).as_vec3(), block << CLUSTER_BITS | cluster);
    }
}

impl TreeCards {
    /// Gives the material a new, empty buffer for `blocks` blocks of up to `trees_per_block` trees of tiles `tile_m` wide.
    pub fn reserve(
        &mut self,
        (blocks, trees_per_block, tile_m): (u32, u32, f32),
        buffers: &mut Assets<ShaderBuffer>,
        materials: &mut Assets<TreeImpostorMaterial>,
    ) {
        self.params.pool.x = 1 + trees_per_block;
        self.params.look.x = tile_m;
        let size = u64::from(blocks) * u64::from(self.params.pool.x) * PackedInstance::BYTES as u64;
        if let Some(mut m) = materials.get_mut(&self.material) {
            m.params = self.params;
            m.trees = buffers.add(ShaderBuffer::with_size(size, RenderAssetUsages::default()));
        }
    }

    /// Byte of the buffer where block `block` starts.
    pub fn offset(&self, block: u32) -> u64 {
        u64::from(block) * u64::from(self.params.pool.x) * PackedInstance::BYTES as u64
    }

    /// A batch of up to `clusters` clusters. It casts no shadow (fill rule 1).
    pub fn batch(&self, clusters: u32) -> impl Bundle {
        let mesh = GpuBatchedMesh3d { mesh: self.mesh.clone(), max_capacity: clusters, ranges: Vec::new() };
        (mesh, MeshMaterial3d(self.material.clone()), NotShadowCaster, TreeImpostorBatch)
    }
}
