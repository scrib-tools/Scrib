//! What cached shadow maps need to hear about static casters they cannot see change (shadow fix
//! F3, BG-72; spec `docs/specs/lamp-shadow-cache.md` "F3 as built").
//!
//! A GPU instance batch (`bevy_pbr::GpuBatchedMesh3d`) is one entity whose instances are rewritten
//! in place: a cell commit writes slots, a stream-out releases ranges, a placement promotion writes
//! a slot inactive. A shadow cache watching entities sees none of it. The batch's producer sends a
//! [`StaticCastersChanged`] around the instances it changed (the union of their old and new
//! bounds, as UE invalidates cached shadow pages under a changed primitive's bounds), in this
//! frame's render space of the rendered worldspace (the floating origin's cell), inside
//! [`StaticCastersReport`]; caches read it after that set and recapture the shadow faces it meets.
//!
//! A batch has no CPU bounds either, so a lamp cache would count it on every face of every lamp
//! (shadow fix F4, BG-75: a cube face is a tile, so six tiles per lamp where a wall lamp needs
//! three). A producer that knows its instances' bounds lists them per cell in
//! [`BatchedStaticCasters`] (cell-relative spheres, the scene table's) and marks its batch
//! entities [`IndexedCasterBatch`]: caches then count such a batch only on the faces an instance
//! sphere meets ([`BatchedStaticCasters::spheres_near`]). An unmarked batch still counts
//! everywhere, the safe side.
//!
//! [`NotLampShadowCaster`] keeps a caster out of lamp (point and spot) shadow views only: the sun's
//! maps still take it. Grass is the case: games keep it out of local-light shadow maps (contact
//! shadows cover it) since its instances follow the player.

use std::collections::HashMap;

use bevy_app::{App, Plugin};
use bevy_ecs::prelude::*;
use bevy_math::{IVec3, Vec3, Vec4};
use sf_coords::WorldPos;
use sf_world::WorldspaceId;

/// Static casters changed inside this box (render space of this frame, the rendered worldspace).
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct StaticCastersChanged {
    pub min: Vec3,
    pub max: Vec3,
}

/// Where [`StaticCastersChanged`] is written (`PostUpdate`, after transform propagation): caches
/// order their readers after it so a change is read the frame it happens.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StaticCastersReport;

/// On a caster (or a GPU instance batch): never drawn into lamp shadow views; sun shadows keep it.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NotLampShadowCaster;

/// On a GPU instance batch whose instances' bounds its producer lists in [`BatchedStaticCasters`]:
/// caches count it on the faces those bounds meet, not everywhere.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IndexedCasterBatch;

/// One resident cell's shadow-casting batch instances: cell-relative bounding spheres
/// (`xyz` centre, `w` radius) and their box, relative to `origin_cell`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CasterCell {
    pub origin_cell: IVec3,
    pub min: Vec3,
    pub max: Vec3,
    pub spheres: Vec<Vec4>,
}

impl CasterCell {
    /// The cell from its origin and spheres (the box is their union; empty: a zero box).
    pub fn new(origin_cell: IVec3, spheres: Vec<Vec4>) -> Self {
        let (mut min, mut max) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for s in &spheres {
            min = min.min(s.truncate() - s.w);
            max = max.max(s.truncate() + s.w);
        }
        if spheres.is_empty() {
            (min, max) = (Vec3::ZERO, Vec3::ZERO);
        }
        Self { origin_cell, min, max, spheres }
    }
}

/// The shadow-casting instances of [`IndexedCasterBatch`] batches, per resident cell (written by
/// the batches' producer when a cell commits or streams out, `StaticCastersReport`).
#[derive(Resource, Default, Debug)]
pub struct BatchedStaticCasters {
    cells: HashMap<(WorldspaceId, IVec3), CasterCell>,
    generation: u64,
}

impl BatchedStaticCasters {
    /// Lists `cell` of `worldspace` (replacing what it held).
    pub fn insert(&mut self, worldspace: WorldspaceId, cell: IVec3, casters: CasterCell) {
        self.cells.insert((worldspace, cell), casters);
        self.generation = self.generation.wrapping_add(1);
    }

    /// Drops `cell` of `worldspace`; whether it was listed.
    pub fn remove(&mut self, worldspace: &WorldspaceId, cell: IVec3) -> bool {
        let gone = self.cells.remove(&(worldspace.clone(), cell)).is_some();
        if gone {
            self.generation = self.generation.wrapping_add(1);
        }
        gone
    }

    /// Bumped on every insert or removal.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Listed cells.
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    /// Whether no cell is listed.
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// Every listed sphere of `worldspace` (every worldspace when `None`) meeting the sphere at
    /// `center` of `radius`, as `(centre, radius)` in the render space of `frame` (the floating
    /// origin's cell, as [`StaticCastersChanged`]).
    pub fn spheres_near(
        &self,
        worldspace: Option<&WorldspaceId>,
        frame: IVec3,
        center: Vec3,
        radius: f32,
    ) -> impl Iterator<Item = (Vec3, f32)> + '_ {
        let frame = WorldPos::new(frame, Vec3::ZERO);
        let worldspace = worldspace.cloned();
        self.cells
            .iter()
            .filter(move |((ws, _), _)| worldspace.as_ref().is_none_or(|w| w == ws))
            .filter_map(move |(_, cell)| {
                let offset = sf_scene::cell_offset(cell.origin_cell, frame);
                let local = center - offset;
                let nearest = local.clamp(cell.min, cell.max);
                ((nearest - local).length_squared() <= radius * radius).then_some((cell, offset, local))
            })
            .flat_map(move |(cell, offset, local)| {
                cell.spheres.iter().filter_map(move |s| {
                    let reach = radius + s.w;
                    ((s.truncate() - local).length_squared() <= reach * reach).then(|| (s.truncate() + offset, s.w))
                })
            })
    }
}

/// Registers [`StaticCastersChanged`] and [`BatchedStaticCasters`] (also safe to add next to a
/// cache that registers them).
pub struct StaticCastersPlugin;

impl Plugin for StaticCastersPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<StaticCastersChanged>().init_resource::<BatchedStaticCasters>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spheres_near_finds_listed_spheres_in_the_frame() {
        let ws = WorldspaceId::from("w");
        let other = WorldspaceId::from("o");
        let mut index = BatchedStaticCasters::default();
        let cell = CasterCell::new(IVec3::new(1, 0, 0), vec![Vec4::new(0.0, 0.0, 0.0, 1.0), Vec4::new(50.0, 0.0, 0.0, 1.0)]);
        assert_eq!((cell.min, cell.max), (Vec3::new(-1.0, -1.0, -1.0), Vec3::new(51.0, 1.0, 1.0)));
        index.insert(ws.clone(), IVec3::new(1, 0, 0), cell.clone());
        index.insert(other.clone(), IVec3::ZERO, cell);
        assert_eq!(index.len(), 2);
        // In the cell's own frame: the sphere at its origin, not the one 50 m away.
        let near: Vec<_> = index.spheres_near(Some(&ws), IVec3::new(1, 0, 0), Vec3::new(2.0, 0.0, 0.0), 2.0).collect();
        assert_eq!(near, vec![(Vec3::ZERO, 1.0)]);
        // From the next cell's frame the same sphere sits one cell over.
        let offset = sf_scene::cell_offset(IVec3::new(1, 0, 0), WorldPos::new(IVec3::ZERO, Vec3::ZERO));
        let there: Vec<_> = index.spheres_near(Some(&ws), IVec3::ZERO, offset, 0.5).collect();
        assert_eq!(there.len(), 1);
        assert!((there[0].0 - offset).length() < 1e-4);
        // Every worldspace: both listings.
        assert_eq!(index.spheres_near(None, IVec3::new(1, 0, 0), Vec3::ZERO, 0.5).count(), 2);
        // Streamed out: gone.
        let generation = index.generation();
        assert!(index.remove(&ws, IVec3::new(1, 0, 0)));
        assert!(!index.remove(&ws, IVec3::new(1, 0, 0)));
        assert_ne!(index.generation(), generation);
        assert_eq!(index.spheres_near(Some(&ws), IVec3::new(1, 0, 0), Vec3::ZERO, 5.0).count(), 0);
    }
}
