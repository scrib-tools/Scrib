//! A uniform grid of shadow-caster bounds (local-shadows v2, host): a light that moves rescans
//! only the casters whose bounds meet the cells of its reach, not every mesh in the world (the
//! standard broad phase before a light's caster culling: UE's scene octree, Unity's culling).
//! Kept current from the same per-frame changes the host already reads (transform, bounds,
//! visibility, layers, mesh changed; removed). Casters with no bounds, or bounds wider than
//! [`MAX_SPAN_CELLS`], sit in one list every query visits.

use bevy_ecs::entity::{Entity, EntityHashMap, EntityHashSet};
use bevy_math::{IVec3, Vec3A};
use std::collections::HashMap;

/// Side of a grid cell, meters: about a room, a few lamp reaches per town street.
const CELL_M: f32 = 8.0; // tunables: const (layout: index cell; changes only the index's cost, never what casts)
/// A caster spanning more cells than this goes in the always-visited list.
const MAX_SPAN_CELLS: i64 = 64; // tunables: const (capacity: cells one caster is filed under)
/// A query spanning more cells than this visits every caster instead.
const MAX_QUERY_CELLS: i64 = 4096; // tunables: const (capacity: cells one query walks)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Filed {
    Span(IVec3, IVec3),
    Wide,
}

/// Caster bounds by cell.
#[derive(Default)]
pub(crate) struct CasterGrid {
    built: bool,
    cells: HashMap<IVec3, EntityHashSet>,
    filed: EntityHashMap<Filed>,
    wide: EntityHashSet,
}

fn cell(p: Vec3A) -> IVec3 {
    (p / CELL_M).floor().as_ivec3()
}

fn span((center, radius): (Vec3A, f32)) -> Option<(IVec3, IVec3)> {
    if !radius.is_finite() || !center.is_finite() {
        return None;
    }
    let r = Vec3A::splat(radius);
    Some((cell(center - r), cell(center + r)))
}

fn cells_in((lo, hi): (IVec3, IVec3)) -> i64 {
    let d = (hi - lo + IVec3::ONE).as_i64vec3();
    d.x * d.y * d.z
}

fn each_cell((lo, hi): (IVec3, IVec3)) -> impl Iterator<Item = IVec3> {
    (lo.x..=hi.x).flat_map(move |x| (lo.y..=hi.y).flat_map(move |y| (lo.z..=hi.z).map(move |z| IVec3::new(x, y, z))))
}

impl CasterGrid {
    /// Whether the grid holds every caster (built once, then kept current).
    pub(crate) fn built(&self) -> bool {
        self.built
    }

    /// Every caster was [`Self::file`]d: the grid is current from now on.
    pub(crate) fn mark_built(&mut self) {
        self.built = true;
    }

    /// Files `entity` under its bounds sphere (replacing where it was).
    pub(crate) fn file(&mut self, entity: Entity, bounds: (Vec3A, f32)) {
        let to = match span(bounds) {
            Some(s) if cells_in(s) <= MAX_SPAN_CELLS => Filed::Span(s.0, s.1),
            _ => Filed::Wide,
        };
        if self.filed.get(&entity) == Some(&to) {
            return;
        }
        self.remove(entity);
        match to {
            Filed::Span(lo, hi) => {
                for c in each_cell((lo, hi)) {
                    self.cells.entry(c).or_default().insert(entity);
                }
            }
            Filed::Wide => {
                self.wide.insert(entity);
            }
        }
        self.filed.insert(entity, to);
    }

    /// Forgets `entity`.
    pub(crate) fn remove(&mut self, entity: Entity) {
        match self.filed.remove(&entity) {
            Some(Filed::Span(lo, hi)) => {
                for c in each_cell((lo, hi)) {
                    if let Some(set) = self.cells.get_mut(&c) {
                        set.remove(&entity);
                        if set.is_empty() {
                            self.cells.remove(&c);
                        }
                    }
                }
            }
            Some(Filed::Wide) => {
                self.wide.remove(&entity);
            }
            None => {}
        }
    }

    /// The casters whose cells meet a sphere at `center` of `radius`, each once (`None`: the
    /// sphere spans too many cells; the caller visits every caster).
    pub(crate) fn near(&self, center: Vec3A, radius: f32) -> Option<EntityHashSet> {
        let s = span((center, radius))?;
        if cells_in(s) > MAX_QUERY_CELLS {
            return None;
        }
        let mut out = self.wide.clone();
        for c in each_cell(s) {
            if let Some(set) = self.cells.get(&c) {
                out.extend(set.iter().copied());
            }
        }
        Some(out)
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.filed.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(i: u32) -> Entity {
        Entity::from_raw_u32(i).expect("valid index")
    }

    #[test]
    fn a_query_finds_only_casters_near_it() {
        let mut g = CasterGrid::default();
        g.file(e(1), (Vec3A::new(1.0, 1.0, 1.0), 0.5));
        g.file(e(2), (Vec3A::new(100.0, 0.0, 0.0), 0.5));
        g.file(e(3), (Vec3A::ZERO, f32::INFINITY));
        let near = g.near(Vec3A::ZERO, 5.0).expect("small query");
        assert!(near.contains(&e(1)));
        assert!(!near.contains(&e(2)));
        assert!(near.contains(&e(3)), "unbounded casters are always visited");
    }

    #[test]
    fn a_moved_caster_is_refiled_and_a_removed_one_forgotten() {
        let mut g = CasterGrid::default();
        g.file(e(1), (Vec3A::ZERO, 0.5));
        g.file(e(1), (Vec3A::new(100.0, 0.0, 0.0), 0.5));
        assert!(!g.near(Vec3A::ZERO, 5.0).expect("small").contains(&e(1)));
        assert!(g.near(Vec3A::new(100.0, 0.0, 0.0), 5.0).expect("small").contains(&e(1)));
        g.remove(e(1));
        assert_eq!(g.len(), 0);
        assert!(g.cells.is_empty());
    }

    #[test]
    fn a_huge_caster_or_query_falls_back_to_everything() {
        let mut g = CasterGrid::default();
        g.file(e(1), (Vec3A::ZERO, 1000.0));
        assert!(g.wide.contains(&e(1)));
        assert!(g.near(Vec3A::ZERO, 10_000.0).is_none());
    }
}
