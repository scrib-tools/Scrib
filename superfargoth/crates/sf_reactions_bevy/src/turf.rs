//! Ground that grows something (reacting-world.md "Burning grass"): it carries nothing by itself, only its **cells** that caught do.
//!
//! - **[`Turf`]**: the host says for a point how high the ground is and what grows there. None: nothing does.
//! - **Cell**: a [`crate::Patch`] on a fixed lattice of `magic.world.turf_cell_m`, one per place, made where tags arrive that do
//!   something else to ground with that growth than to bare ground. It goes when it carries nothing: it has grown back.
//! - **Ceiling** (`magic.world.turf_cells_max`): full, nothing new catches and no cell is dropped, so a fire on a meadow ends.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use sf_coords::WorldPos;
use sf_effects::{GROUND, Tag, WorldRules, WorldStates};

/// What grows at a point of the active worldspace.
#[derive(Clone, Debug, PartialEq)]
pub struct Growth {
    /// The ground there, meters over the world's zero.
    pub height: f64,
    /// `material.grass`, or whatever the records ask for.
    pub tags: Vec<Tag>,
}

/// The answer for a world x and z, meters.
type Grows = dyn Fn(f64, f64) -> Option<Growth> + Send + Sync;

/// Asked for the middle of a cell. The host's.
#[derive(Resource, Clone)]
pub struct Turf(pub Arc<Grows>);

/// The place of a cell in the lattice: x and z.
pub type CellKey = (i64, i64);

/// A cell that caught.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct TurfCell(pub CellKey);

/// The cells there are.
#[derive(Clone, Debug, Default)]
pub(crate) struct Cells {
    at: BTreeMap<CellKey, Entity>,
}

/// A cell about to be.
pub(crate) struct NewCell {
    pub key: CellKey,
    pub at: WorldPos,
    pub own: Vec<Tag>,
    pub states: WorldStates,
}

impl Cells {
    pub fn len(&self) -> usize {
        self.at.len()
    }

    pub fn insert(&mut self, key: CellKey, entity: Entity) {
        self.at.insert(key, entity);
    }

    /// Only if it is still that one's.
    pub fn remove(&mut self, key: CellKey, entity: Entity) {
        if self.at.get(&key) == Some(&entity) {
            self.at.remove(&key);
        }
    }

    pub fn clear(&mut self) {
        self.at.clear();
    }

    /// The cells `size` m wide that catch where `tags` arrive: nearest first, those there are already left out.
    pub fn caught(&self, turf: &Turf, rules: &WorldRules, tags: &[Tag], (at, reach): (WorldPos, f32), size: f32, room: usize) -> Vec<NewCell> {
        if room == 0 || size <= 0.0 {
            return Vec::new();
        }
        let from = at.to_f64();
        let (size, reach) = (f64::from(size), f64::from(reach));
        // A few cells around a place in the world.
        #[allow(clippy::cast_possible_truncation)]
        let key = |v: f64| (v / size).floor() as i64;
        #[allow(clippy::cast_precision_loss)]
        let middle = |k: i64| (k as f64 + 0.5) * size;
        let mut near = Vec::new();
        for x in key(from.x - reach - size / 2.0)..=key(from.x + reach + size / 2.0) {
            for z in key(from.z - reach - size / 2.0)..=key(from.z + reach + size / 2.0) {
                let far = (middle(x) - from.x).hypot(middle(z) - from.z);
                // The cell it arrives in always counts: a corner of a square is outside of its circle.
                if (far - size / 2.0 <= reach || (x, z) == (key(from.x), key(from.z))) && !self.at.contains_key(&(x, z)) {
                    near.push((far, (x, z)));
                }
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let bare = after(rules, &[Tag::new(GROUND)], tags);
        let caught = near.into_iter().filter_map(|(_, key)| {
            let growth = (turf.0)(middle(key.0), middle(key.1))?;
            // The ground under a bridge does not catch from what burns on it.
            if (growth.height - from.y).abs() > reach + size / 2.0 {
                return None;
            }
            let mut own = growth.tags;
            own.push(Tag::new(GROUND));
            let states = after(rules, &own, tags);
            let other = !states.is_bare() && !states.running().eq(bare.running());
            #[allow(clippy::cast_possible_truncation, reason = "from the arrival, a few meters")]
            let d = Vec3::new((middle(key.0) - from.x) as f32, (growth.height - from.y) as f32, (middle(key.1) - from.z) as f32);
            other.then(|| NewCell { key, at: at.offset(d), own, states })
        });
        caught.take(room).collect()
    }
}

/// What `tags` make of something that is `own`.
fn after(rules: &WorldRules, own: &[Tag], tags: &[Tag]) -> WorldStates {
    let mut states = rules.carrier(own);
    rules.meet(&mut states, tags);
    states
}
