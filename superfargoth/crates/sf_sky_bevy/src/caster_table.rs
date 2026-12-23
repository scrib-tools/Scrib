//! One lamp's casters and, kept with every change, what its six faces add up to: a frame in which nothing
//! moved near a lamp does not walk its casters again.

use bevy_ecs::entity::{EntityHashMap, EntityHashSet};
use bevy_ecs::prelude::Entity;
use sf_sky::local_shadows::{mix, Casters, FaceInput, FACES};

/// Folded into a GPU instance batch's caster key.
const BATCH_TAG: u64 = 0xBA7C; // tunables: const (format: hash tag)

/// What a caster is to the layers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A GPU instance batch (static).
    Batch,
    /// World geometry.
    Static,
    Dynamic,
    /// Skinned or morphed and dynamic: its key changes every frame.
    Animated,
}

/// One caster of one light.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Caster {
    pub faces: u8,
    /// Entity, mesh, bounds and light-relative transform (1 mm).
    pub key: u64,
    pub kind: Kind,
    /// A CPU-culled mesh: marked view-visible when listed, so it is extracted.
    pub extract: bool,
}

impl Caster {
    pub fn is_static(&self) -> bool {
        matches!(self.kind, Kind::Batch | Kind::Static)
    }

    fn meets(&self, face: usize) -> bool {
        self.faces & (1 << face) != 0
    }
}

pub(crate) fn batch_caster(entity: Entity, faces: u8) -> Caster {
    Caster { faces, key: mix(entity.to_bits(), BATCH_TAG), kind: Kind::Batch, extract: false }
}

/// The casters of one light. Written only through [`Self::insert`], [`Self::remove`] and [`Self::clear`], which
/// keep the sums.
#[derive(Default)]
pub(crate) struct CasterTable {
    casters: EntityHashMap<Caster>,
    /// Per face: the static casters' keys added up, and how many.
    statics: [Casters; FACES],
    /// The same of [`Kind::Dynamic`].
    dynamics: [Casters; FACES],
    /// Batches among `statics`, per face.
    batches: [u32; FACES],
    /// The [`Kind::Animated`] ones: their keys take the frame's number, so they are added each frame.
    animated: EntityHashSet,
}

impl CasterTable {
    pub fn len(&self) -> usize {
        self.casters.len()
    }

    pub fn get(&self, entity: Entity) -> Option<&Caster> {
        self.casters.get(&entity)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&Entity, &Caster)> {
        self.casters.iter()
    }

    pub fn insert(&mut self, entity: Entity, caster: Caster) {
        let old = self.casters.insert(entity, caster);
        if old == Some(caster) {
            return;
        }
        if let Some(old) = old {
            self.count(entity, &old, false);
        }
        self.count(entity, &caster, true);
    }

    pub fn remove(&mut self, entity: Entity) {
        if let Some(old) = self.casters.remove(&entity) {
            self.count(entity, &old, false);
        }
    }

    pub fn clear(&mut self) {
        self.casters.clear();
        self.animated.clear();
        self.statics = Default::default();
        self.dynamics = Default::default();
        self.batches = Default::default();
    }

    /// Adds a caster to the sums, or takes it out.
    fn count(&mut self, entity: Entity, caster: &Caster, add: bool) {
        let sums = match caster.kind {
            Kind::Animated => {
                if add {
                    self.animated.insert(entity);
                } else {
                    self.animated.remove(&entity);
                }
                return;
            }
            Kind::Dynamic => &mut self.dynamics,
            Kind::Batch | Kind::Static => &mut self.statics,
        };
        for f in (0..FACES).filter(|f| caster.meets(*f)) {
            let batch = u32::from(caster.kind == Kind::Batch);
            if add {
                sums[f].hash = sums[f].hash.wrapping_add(caster.key);
                sums[f].count += 1;
                self.batches[f] += batch;
            } else {
                sums[f].hash = sums[f].hash.wrapping_sub(caster.key);
                sums[f].count -= 1;
                self.batches[f] -= batch;
            }
        }
    }

    /// The core's view of the faces this frame; `batch_gen` = each face's count of changed batch boxes, `seen` =
    /// the faces a camera may see.
    pub fn faces(&self, frame: u64, seen: u8, batch_gen: &[u64; FACES]) -> [FaceInput; FACES] {
        let mut faces: [FaceInput; FACES] = std::array::from_fn(|f| {
            let mut statics = self.statics[f];
            if self.batches[f] > 0 {
                statics.hash = mix(statics.hash, batch_gen[f]);
            }
            FaceInput { statics, dynamics: self.dynamics[f], seen: seen & (1 << f) != 0 }
        });
        for caster in self.animated.iter().filter_map(|e| self.casters.get(e)) {
            let key = mix(caster.key, frame);
            for (_, face) in faces.iter_mut().enumerate().filter(|(f, _)| caster.meets(*f)) {
                face.dynamics.hash = face.dynamics.hash.wrapping_add(key);
                face.dynamics.count += 1;
            }
        }
        faces
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sums made from nothing, as every frame did before they were kept.
    fn from_scratch(table: &CasterTable, frame: u64, batch_gen: &[u64; FACES]) -> [FaceInput; FACES] {
        std::array::from_fn(|f| {
            let mut face = FaceInput { seen: true, ..Default::default() };
            let mut batched = false;
            for c in table.casters.values().filter(|c| c.meets(f)) {
                let set = if c.is_static() { &mut face.statics } else { &mut face.dynamics };
                set.hash = set.hash.wrapping_add(if c.kind == Kind::Animated { mix(c.key, frame) } else { c.key });
                set.count += 1;
                batched |= c.kind == Kind::Batch;
            }
            if batched {
                face.statics.hash = mix(face.statics.hash, batch_gen[f]);
            }
            face
        })
    }

    #[test]
    fn the_kept_sums_equal_a_full_walk_after_every_change() {
        let mut table = CasterTable::default();
        let batch_gen = [3, 1, 4, 1, 5, 9];
        let (mut seed, mut fullest) = (7u64, 0);
        for frame in 0..2000u64 {
            seed = mix(seed, frame);
            let entity = Entity::from_bits(1 + seed % 40);
            let kind = [Kind::Batch, Kind::Static, Kind::Dynamic, Kind::Animated][(seed >> 8) as usize % 4];
            let faces = seed.to_le_bytes()[2] & 0b11_1111;
            match (seed >> 24) % 50 {
                0 => table.clear(),
                1..15 => table.remove(entity),
                _ => table.insert(entity, Caster { faces, key: seed >> 5, kind, extract: false }),
            }
            assert_eq!(table.faces(frame, 0b11_1111, &batch_gen), from_scratch(&table, frame, &batch_gen), "step {frame}");
            fullest = fullest.max(table.len());
        }
        assert!(fullest > 10, "the walk above filled the table");
    }
}
