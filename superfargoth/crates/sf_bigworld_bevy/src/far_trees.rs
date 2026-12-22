//! The trees between the meshes and the far forest, drawn as cards (big-world-rendering.md "Tiers", T1): which clusters of
//! which tiles are in the pool of the impostors' material, and in their batch.
//!
//! The tiles out to where the far forest is complete are placed on worker threads ([`TreeTiles`]) and stay in main memory as
//! [`TreeBlock`]s, their trees in the order they leave in. Of each tile the pool holds the first clusters, as many as
//! have a tree left at the tile's nearest point, less the `bigworld.impostor.update_m` metres the camera may move before
//! that is looked at again. When that number changes, clusters are added at the end or taken off: a place of the
//! pool and the slot of the same number are written together, so a slot never shows trees that are not there yet or not any
//! more. A full pool leaves out the farthest clusters.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};
use std::sync::Arc;

use bevy_asset::{AssetId, Assets};
use bevy_ecs::prelude::*;
use bevy_math::DVec3;
use bevy_render::renderer::RenderDevice;
use bevy_render::storage::ShaderBuffer;
use bevy_transform::components::GlobalTransform;
use sf_bigworld::{RingSettings, TileKey, canopy_math};
use sf_coords::WorldPos;
use sf_diag_bevy::{DiagCounters, sf_diag::unit};
use sf_terrain_bevy::{TerrainCamera, TerrainOrigin};

use crate::blocks::{CLUSTER_BYTES, TreeBlock};
use crate::impostor::{TreeImpostorMaterial, TreeImpostors};
use crate::tiles::TreeTiles;
use crate::upload::{SLOT_BYTES, SlotUploads, SlotWrite, WriteTarget};
use crate::{CanopyForest, NearTreesSettings, TreeImpostorsSettings};

/// What the impostors are doing, for overlays, counters and tests.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TreeImpostorsStats {
    /// Tiles held.
    pub tiles: usize,
    /// Trees in them.
    pub trees: usize,
    /// Clusters drawn: slots of the batch, places of the pool.
    pub clusters: usize,
    /// Trees in those.
    pub drawn: usize,
    /// Trees that should be drawn and have no place in a pool of `bigworld.impostor.max_clusters`.
    pub overflow: usize,
    /// Bytes sent to the GPU this frame.
    pub upload_bytes: usize,
    /// Every tile there is room for is placed and on the GPU.
    pub complete: bool,
}

#[allow(clippy::cast_precision_loss, clippy::needless_pass_by_value)] // counts; system parameters
pub(crate) fn publish_counters(stats: Res<TreeImpostorsStats>, counters: Res<DiagCounters>) {
    let set = |name: &str, u: &str, v: usize| counters.set_named(name, u, v as f64);
    set("bigworld/tiles/t1", unit::COUNT, stats.tiles);
    set("bigworld/instances/t1", unit::COUNT, stats.trees);
    set("bigworld/slots/t1", unit::COUNT, stats.clusters);
    set("bigworld/overflow/t1", unit::COUNT, stats.overflow);
    set("bigworld/upload_bytes/t1", unit::BYTES, stats.upload_bytes);
}

/// What the clusters were chosen for.
#[derive(Clone, Copy, PartialEq)]
struct Seen {
    eye: DVec3,
    origin: WorldPos,
    /// Metres: the trees leave between the two.
    reach: [f32; 2],
    /// Metres the camera may move before the choice is made again; every tile counts as that much nearer.
    slack: f32,
}

impl Seen {
    /// Whether the clusters chosen for `self` still hold every tree that stays for `now`: no tile is nearer than its
    /// distance then less the way the camera went.
    fn holds(&self, now: &Self) -> bool {
        Self { eye: now.eye, ..*self } == *now && self.eye.distance(now.eye) <= f64::from(self.slack)
    }
}

pub(crate) struct FarTrees {
    material: AssetId<TreeImpostorMaterial>,
    tile_m: f32,
    max_clusters: u32,
    tiles: TreeTiles<TreeBlock>,
    buffer: AssetId<ShaderBuffer>,
    batch: Entity,
    /// Places of the pool.
    size: u32,
    /// The unused ones, the lowest on top.
    free: BinaryHeap<Reverse<u32>>,
    /// The places of each tile's first clusters.
    shown: BTreeMap<TileKey, Vec<u32>>,
    seen: Option<Seen>,
    /// Clusters are missing that the last frame had no budget for.
    behind: bool,
    /// Metres to the nearest tile the pool has not enough room for.
    full_from: f64,
}

/// Places of the pool that a buffer of this device can have, at most `asked`.
fn pool_size(asked: u32, device: Option<&RenderDevice>) -> u32 {
    let Some(limits) = device.map(RenderDevice::limits) else { return asked };
    let most = limits.max_storage_buffer_binding_size.min(limits.max_buffer_size) / CLUSTER_BYTES as u64;
    let size = asked.min(u32::try_from(most).unwrap_or(u32::MAX));
    if size < asked {
        log::warn!("sf_bigworld_bevy: this device's buffers hold {size} clusters of trees, {asked} asked");
    }
    size
}

/// Queues `parts` (first byte, bytes; in order), those that touch as one run. How many bytes.
fn queue<'a>(uploads: &mut Vec<SlotWrite>, target: WriteTarget, parts: impl Iterator<Item = (u64, &'a [u8])>) -> usize {
    let (mut sent, first) = (0, uploads.len());
    for (offset, bytes) in parts {
        sent += bytes.len();
        match uploads[first..].last_mut().filter(|w| w.offset + w.bytes.len() as u64 == offset) {
            Some(run) => run.bytes.extend(bytes),
            None => uploads.push(SlotWrite { target, offset, bytes: bytes.to_vec() }),
        }
    }
    sent
}

impl FarTrees {
    /// Chooses the clusters for `now` and queues what changes, at most `budget` new clusters. Returns the trees that found no
    /// place and the bytes queued.
    fn write(&mut self, now: Seen, budget: u32, uploads: &mut Vec<SlotWrite>) -> (usize, usize) {
        let zero = now.origin.to_f64();
        let [start, end] = now.reach;
        #[allow(clippy::cast_possible_truncation, reason = "metres")]
        let keep = |away: f64| canopy_math::keep(away as f32 - now.slack, start, end);
        let mut wanted: Vec<(f64, TileKey, u32)> = self
            .tiles
            .ready()
            .map(|(key, block)| (block.nearest(now.eye), key, block))
            .map(|(away, key, block)| (away, key, block.clusters_active(keep(away))))
            .filter(|(.., clusters)| *clusters > 0)
            .collect();
        wanted.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let (mut left, mut overflow) = (self.size, 0);
        self.full_from = f64::INFINITY;
        for (away, key, clusters) in &mut wanted {
            let fits = left.min(*clusters);
            if fits < *clusters
                && let Some(block) = self.tiles.get(*key)
            {
                overflow += (block.trees_in(*clusters) - block.trees_in(fits)) as usize;
                self.full_from = self.full_from.min(*away);
                *clusters = fits;
            }
            left -= fits;
        }

        // First what goes, so that there is room for all that comes. A slot of zeros is an unused one.
        // The last entry of a place counts.
        let mut slots: Vec<(u32, [u8; SLOT_BYTES])> = Vec::new();
        let stays: BTreeMap<TileKey, u32> = wanted.iter().map(|(_, key, clusters)| (*key, *clusters)).collect();
        let free = &mut self.free;
        self.shown.retain(|key, places| {
            let stay = stays.get(key).map_or(0, |n| *n as usize).min(places.len());
            for place in places.drain(stay..) {
                free.push(Reverse(place));
                slots.push((place, [0; SLOT_BYTES]));
            }
            !places.is_empty()
        });
        let mut scratch = Vec::with_capacity(SLOT_BYTES);
        let mut slot = |block: &TreeBlock, place: u32| {
            scratch.clear();
            block.push_slot(&mut scratch, place, zero);
            let mut bytes = [0; SLOT_BYTES];
            bytes.copy_from_slice(&scratch);
            (place, bytes)
        };
        if self.seen.is_some_and(|s| s.origin != now.origin) {
            for (key, places) in &self.shown {
                let Some(block) = self.tiles.get(*key) else { continue };
                slots.extend(places.iter().map(|place| slot(block, *place)));
            }
        }

        let mut trees: BTreeMap<u32, &[u8]> = BTreeMap::new();
        self.behind = false;
        'nearest_first: for (_, key, clusters) in &wanted {
            let have = self.shown.get(key).map_or(0, Vec::len);
            let Some(block) = self.tiles.get(*key).filter(|_| have < *clusters as usize) else { continue };
            for cluster in have..*clusters as usize {
                if trees.len() >= budget as usize {
                    self.behind = true;
                    break 'nearest_first;
                }
                let Some(Reverse(place)) = self.free.pop() else { break 'nearest_first };
                self.shown.entry(*key).or_default().push(place);
                trees.insert(place, block.cluster(cluster));
                slots.push(slot(block, place));
            }
        }
        self.seen = Some(now);
        // Stable, so of a place that went and came again the new slot stays.
        slots.sort_by_key(|(place, _)| *place);
        slots.dedup_by(|later, kept| {
            let same = later.0 == kept.0;
            if same {
                *kept = *later;
            }
            same
        });

        let at = |place: u32, size: usize| u64::from(place) * size as u64;
        let sent = queue(uploads, WriteTarget::Buffer(self.buffer), trees.iter().map(|(p, b)| (at(*p, CLUSTER_BYTES), *b)))
            + queue(uploads, WriteTarget::Batch(self.batch), slots.iter().map(|(p, b)| (at(*p, SLOT_BYTES), &b[..])));
        (overflow, sent)
    }

    fn drawn(&self) -> usize {
        let trees = |(key, places): (&TileKey, &Vec<u32>)| {
            #[allow(clippy::cast_possible_truncation, reason = "places of the pool, a u32")]
            self.tiles.get(*key).map_or(0, |b| b.trees_in(places.len() as u32) as usize)
        };
        self.shown.iter().map(trees).sum()
    }
}

/// Absent in an app that draws nothing.
type DrawAssets<'w> = (ResMut<'w, Assets<ShaderBuffer>>, ResMut<'w, Assets<TreeImpostorMaterial>>);

/// See the module docs. Runs after `crate::impostor::update`, whose change-over distances of this frame it takes.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn update(
    mut commands: Commands,
    (set, near): (Res<TreeImpostorsSettings>, Res<NearTreesSettings>),
    forest: Option<Res<CanopyForest>>,
    (cameras, origin): (Query<&GlobalTransform, With<TerrainCamera>>, Res<TerrainOrigin>),
    mut trees: ResMut<TreeImpostors>,
    mut far: Local<Option<FarTrees>>,
    (assets, device): (Option<DrawAssets>, Option<Res<RenderDevice>>),
    mut uploads: ResMut<SlotUploads>,
    mut stats: ResMut<TreeImpostorsStats>,
) {
    let material = trees.cards.as_ref().map(|c| c.material.id());
    let stale = |f: &FarTrees| {
        Some(f.material) != material
            || !forest.as_ref().is_some_and(|forest| f.tiles.are_from(&forest.source))
            || f.tile_m.to_bits() != near.tile_m.to_bits()
            || f.max_clusters != set.max_clusters
    };
    if let Some(old) = far.take_if(|f| stale(f)) {
        commands.entity(old.batch).despawn();
        uploads.drop_target(WriteTarget::Batch(old.batch));
        uploads.drop_target(WriteTarget::Buffer(old.buffer));
        *stats = TreeImpostorsStats::default();
    }
    let (Some(forest), Some(cards), Some((mut buffers, mut materials))) = (forest, &mut trees.cards, assets) else { return };
    let Some(at) = cameras.iter().next() else { return };
    let reach = [cards.params.reach.x, cards.params.reach.y];
    if reach[1] <= 0.0 {
        // No view yet.
        return;
    }

    let f = far.get_or_insert_with(|| {
        let size = pool_size(set.max_clusters, device.as_deref());
        let (buffer, batch) = cards.pool(size, near.tile_m, &mut buffers, &mut materials);
        let (species, tile_m) = (cards.species.clone(), near.tile_m);
        FarTrees {
            material: cards.material.id(),
            tile_m,
            max_clusters: set.max_clusters,
            tiles: TreeTiles::new(forest.source.clone(), Arc::new(move |key, mut trees| TreeBlock::pack(key, tile_m, &mut trees, &species))),
            buffer,
            batch: commands.spawn(batch).id(),
            size,
            free: (0..size).map(Reverse).collect(),
            shown: BTreeMap::new(),
            seen: None,
            behind: false,
            full_from: f64::INFINITY,
        }
    });
    let now = Seen { eye: origin.0.offset(at.translation()).to_f64(), origin: origin.0, reach, slack: set.update_m };
    let ground = [now.eye.x, now.eye.z];
    let ring = RingSettings { tile_m: f.tile_m, radius_m: reach[1] + set.update_m, hysteresis_tiles: near.hysteresis_tiles, bounds: None };
    let changed = f.tiles.advance(ground, &ring, near.tiles_in_flight, f.full_from);
    let mut next = TreeImpostorsStats { upload_bytes: 0, ..*stats };
    if changed || f.behind || !f.seen.is_some_and(|s| s.holds(&now)) {
        let (overflow, bytes) = f.write(now, set.clusters_per_frame, &mut uploads.0);
        next.overflow = overflow;
        next.upload_bytes = bytes;
        next.tiles = f.tiles.ready().count();
        next.trees = f.tiles.ready().map(|(_, b)| b.count as usize).sum();
        next.clusters = f.shown.values().map(Vec::len).sum();
        next.drawn = f.drawn();
    }
    next.complete = !f.behind && f.tiles.missing_from(ground, f.tile_m) >= f.full_from;
    stats.set_if_neq(next);
}
