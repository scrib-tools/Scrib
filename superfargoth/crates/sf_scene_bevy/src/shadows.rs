//! The cached lamp shadows' view of the scene (perf audit 2026-11-11, fix 5; shadow fix F3, BG-72).
//!
//! The lamp shadow cache (`sf_sky_bevy::lamp_cache`) bakes static casters into each shadowed lamp
//! and recaptures a face when a static in it changes. It sees a batch only
//! as one `GpuBatchedMesh3d` entity (a static caster), not the instances behind
//! its slots, so this module tells it where they changed: a cell committed
//! (its slots written), a cell streamed out (its ranges released) and a
//! placement promoted out of the scene (its slots written inactive) each send
//! one [`StaticCastersChanged`] around the cell's table bounds, in the render
//! frame of the floating origin's cell (the frame the batch slots are placed in).
//!
//! The diff runs over the resident tables (`SpaceState::tables`) rather than
//! inside `SceneHook::upload`/`release`, so the residency code stays as it is
//! and every path that commits or drops a cell is covered by one comparison.
//! The same diff keeps `sf_world_bevy::BatchedStaticCasters` (each resident cell's shadow-casting
//! instance spheres) current, so the cache counts a batch only on the lamp faces its instances
//! meet (shadow fix F4, BG-75); the batch entities carry `IndexedCasterBatch`.
//! Origin shifts send nothing: the cache removes them from its lamps' positions and the
//! shift rewrite places the same statics again. Without `sf_world_bevy::StaticCastersPlugin`
//! (no `Messages<StaticCastersChanged>`) this is a no-op.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use bevy_asset::Assets;
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use bevy_math::{IVec3, Vec3};
use sf_coords::WorldPos;
use bevy_math::Vec4;
use sf_scene::{Aabb, InstanceFlags, StaticCellTableView};
use sf_world_bevy::{BatchedStaticCasters, CasterCell, StaticCastersChanged};
use sf_world::WorldspaceId;
use sf_world_bevy::WorldOrigin;

use crate::SceneTableAsset;
use crate::residency::{PromotePlacement, SceneSpaces};

/// A resident cell's table bounds: its origin cell and cell-relative box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellBounds {
    pub origin_cell: IVec3,
    pub aabb: Aabb,
}

/// The cells reported so far ([`report_shadow_casters`]'s memory).
#[derive(Resource, Default)]
pub struct ReportedCells(pub HashMap<(WorldspaceId, IVec3), CellBounds>);

/// Brings `known` up to `resident` and returns every cell that came or went,
/// with its bounds. `bounds` reads a cell's bounds, `None` while its table
/// can't be read yet (it is reported once it can); it runs only for cells not
/// known yet, since parsing a table validates all of it (perf pass 2026-12-06:
/// reading every resident table each frame cost 1.7 ms on `balmora_walk`).
fn diff_cells<K: Clone + Eq + Hash>(
    known: &mut HashMap<K, CellBounds>,
    resident: impl IntoIterator<Item = K>,
    mut bounds: impl FnMut(&K) -> Option<CellBounds>,
) -> Vec<(K, CellBounds)> {
    let mut changed = Vec::new();
    let mut seen = HashSet::with_capacity(known.len());
    for key in resident {
        if !known.contains_key(&key)
            && let Some(b) = bounds(&key)
        {
            known.insert(key.clone(), b);
            changed.push((key.clone(), b));
        }
        seen.insert(key);
    }
    known.retain(|key, b| {
        let keep = seen.contains(key);
        if !keep {
            changed.push((key.clone(), *b));
        }
        keep
    });
    changed
}

/// A cell's shadow-casting instances as `sf_world_bevy::BatchedStaticCasters` lists them.
pub fn caster_cell(view: &StaticCellTableView<'_>) -> CasterCell {
    let spheres = view
        .instances()
        .filter(|i| i.flags.contains(InstanceFlags::CASTS_SHADOW))
        .map(|i| Vec4::new(i.sphere.center.x, i.sphere.center.y, i.sphere.center.z, i.sphere.radius))
        .collect();
    CasterCell::new(view.origin_cell(), spheres)
}

/// The message around `bounds`, placed in the frame of `frame` (the origin's cell).
pub fn casters_changed(bounds: CellBounds, frame: IVec3) -> StaticCastersChanged {
    let offset = sf_scene::cell_offset(bounds.origin_cell, WorldPos::new(frame, Vec3::ZERO));
    let b = bounds.aabb.translated(offset);
    StaticCastersChanged { min: b.min, max: b.max }
}

/// `PostUpdate`, after `WorldOriginSystems`, in `sf_world_bevy::StaticCastersReport`:
/// sends a [`StaticCastersChanged`] for each cell of the rendered worldspace
/// (the origin's; every space while there is no origin) that committed or
/// streamed out since the last run, and for each cell a placement was promoted out of.
pub fn report_shadow_casters(
    spaces: Res<SceneSpaces>,
    tables: Res<Assets<SceneTableAsset>>,
    origin: Option<Res<WorldOrigin>>,
    mut promotions: MessageReader<PromotePlacement>,
    mut reported: ResMut<ReportedCells>,
    (out, mut index): (Option<ResMut<Messages<StaticCastersChanged>>>, Option<ResMut<BatchedStaticCasters>>),
) {
    let Some(mut out) = out else {
        promotions.clear();
        return;
    };
    let frame = origin.as_ref().map_or(IVec3::ZERO, |o| o.cell);
    let shown = |ws: &WorldspaceId| origin.as_ref().and_then(|o| o.worldspace.as_ref()).is_none_or(|o| o == ws);
    let view = |ws: &WorldspaceId, cell: IVec3| {
        let handle = spaces.0.get(ws).and_then(|s| s.tables.get(&cell))?;
        tables.get(handle).and_then(|a| a.view().ok())
    };
    // A cell's casters are read with its bounds, from the one parse.
    let mut casters = HashMap::new();
    let resident = spaces.0.iter().flat_map(|(ws, state)| state.tables.keys().map(|cell| (ws.clone(), *cell)));
    let changed = diff_cells(&mut reported.0, resident, |(ws, cell)| {
        let v = view(ws, *cell)?;
        if index.is_some() {
            casters.insert((ws.clone(), *cell), caster_cell(&v));
        }
        Some(CellBounds { origin_cell: v.origin_cell(), aabb: v.aabb() })
    });
    for ((ws, cell), b) in changed {
        if let Some(index) = index.as_deref_mut() {
            match casters.remove(&(ws.clone(), cell)) {
                Some(listed) => index.insert(ws.clone(), cell, listed),
                None => {
                    index.remove(&ws, cell);
                }
            }
        }
        if shown(&ws) {
            out.write(casters_changed(b, frame));
        }
    }
    for p in promotions.read() {
        if shown(&p.worldspace)
            && let Some(b) = reported.0.get(&(p.worldspace.clone(), p.cell))
        {
            out.write(casters_changed(*b, frame));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(x: f32) -> CellBounds {
        CellBounds { origin_cell: IVec3::ZERO, aabb: Aabb { min: Vec3::splat(x), max: Vec3::splat(x + 1.0) } }
    }

    #[test]
    fn diff_reports_cells_that_came_and_went_once() {
        let mut known = HashMap::new();
        // A table not readable yet waits; a new one is reported once.
        assert_eq!(diff_cells(&mut known, [1u8, 2], |&k| (k == 1).then(|| bounds(1.0))), vec![(1, bounds(1.0))]);
        assert_eq!(diff_cells(&mut known, [1, 2], |&k| Some(bounds(f32::from(k)))), vec![(2, bounds(2.0))]);
        assert!(diff_cells(&mut known, [1, 2], |&k| Some(bounds(f32::from(k)))).is_empty());
        // Known cells' tables are never read again (perf pass 2026-12-06).
        assert!(diff_cells(&mut known, [1, 2], |_| panic!("read a known cell")).is_empty());
        // Streamed out: reported with the bounds it was reported with.
        assert_eq!(diff_cells(&mut known, [2], |&k| Some(bounds(f32::from(k)))), vec![(1, bounds(1.0))]);
        assert_eq!(known.len(), 1);
    }

    #[test]
    fn message_is_placed_in_the_origin_frame() {
        let b = CellBounds { origin_cell: IVec3::new(1, 0, 0), aabb: Aabb { min: Vec3::new(-1.0, 0.0, -1.0), max: Vec3::new(1.0, 2.0, 1.0) } };
        let here = casters_changed(b, IVec3::new(1, 0, 0));
        assert_eq!((here.min, here.max), (Vec3::new(-1.0, 0.0, -1.0), Vec3::new(1.0, 2.0, 1.0)));
        // Seen from the neighbouring cell's frame the same box sits one cell over.
        let there = casters_changed(b, IVec3::ZERO);
        assert!((there.min - here.min).length() > 1.0);
        assert!(((there.max - there.min) - (here.max - here.min)).length() < 1e-4);
    }
}
