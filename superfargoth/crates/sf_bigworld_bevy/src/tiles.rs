//! The world tiles of single trees around the viewer: which ones are held ([`Ring`]), placed on worker threads from the
//! forest's own source, nearest first. What is kept of a tile (`T`) is its tier's choice.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy_tasks::{AsyncComputeTaskPool, Task, block_on};
use sf_bigworld::{Instance, InstanceSource, Ring, RingSettings, TileKey};

/// Makes what is kept of a tile from its trees; runs on a worker thread.
pub(crate) type Keep<T> = Arc<dyn Fn(TileKey, Vec<Instance>) -> T + Send + Sync>;

pub(crate) struct TreeTiles<T: Send + 'static> {
    source: Arc<dyn InstanceSource>,
    keep: Keep<T>,
    ring: Ring,
    waiting: Vec<TileKey>,
    tasks: Vec<(TileKey, Task<T>)>,
    ready: BTreeMap<TileKey, T>,
}

impl<T: Send + 'static> TreeTiles<T> {
    pub(crate) fn new(source: Arc<dyn InstanceSource>, keep: Keep<T>) -> Self {
        Self { source, keep, ring: Ring::new(), waiting: Vec::new(), tasks: Vec::new(), ready: BTreeMap::new() }
    }

    pub(crate) fn are_from(&self, source: &Arc<dyn InstanceSource>) -> bool {
        Arc::ptr_eq(&self.source, source)
    }

    /// Follows the viewer: drops the tiles left behind, takes the finished ones in and starts new ones up to
    /// `in_flight`, none from `within` metres on (nobody has room for them). Whether [`Self::ready`] changed.
    pub(crate) fn advance(&mut self, viewer: [f64; 2], ring: &RingSettings, in_flight: u32, within: f64) -> bool {
        let mut changed = false;
        let delta = self.ring.update(viewer, ring);
        self.waiting.extend(delta.enter);
        if !delta.leave.is_empty() {
            let held = &self.ring;
            self.waiting.retain(|key| held.contains(*key));
            self.tasks.retain(|(key, _)| held.contains(*key));
            for key in &delta.leave {
                changed |= self.ready.remove(key).is_some();
            }
        }
        for (key, task) in self.tasks.extract_if(.., |(_, task)| task.is_finished()) {
            self.ready.insert(key, block_on(task));
            changed = true;
        }
        while self.tasks.len() < in_flight as usize {
            let away = |key: &TileKey| key.distance_to(viewer[0], viewer[1], ring.tile_m);
            let next = (0..self.waiting.len()).map(|i| (away(&self.waiting[i]), i)).min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((_, next)) = next.filter(|(away, _)| *away < within) else { break };
            let key = self.waiting.swap_remove(next);
            let (source, keep, tile_m) = (self.source.clone(), self.keep.clone(), ring.tile_m);
            let task = AsyncComputeTaskPool::get().spawn(async move {
                let mut trees = Vec::new();
                source.tile(key, tile_m, &mut trees);
                keep(key, trees)
            });
            self.tasks.push((key, task));
        }
        changed
    }

    /// The finished tiles, in key order.
    pub(crate) fn ready(&self) -> impl Iterator<Item = (TileKey, &T)> {
        self.ready.iter().map(|(key, tile)| (*key, tile))
    }

    pub(crate) fn get(&self, key: TileKey) -> Option<&T> {
        self.ready.get(&key)
    }

    /// Metres on the ground to the nearest tile around the viewer that is not finished; infinite when all are.
    pub(crate) fn missing_from(&self, viewer: [f64; 2], tile_m: f32) -> f64 {
        let missing = self.waiting.iter().chain(self.tasks.iter().map(|(key, _)| key));
        missing.map(|key| key.distance_to(viewer[0], viewer[1], tile_m)).fold(f64::INFINITY, f64::min)
    }
}
