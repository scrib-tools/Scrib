//! What stands in the running waters (`superfargoth/docs/specs/water-river-flow.md` "Solids in the simulation"): the host side of
//! the framework's `water.solids` step ([`sf_water::solids`]).
//!
//! A tile of it is a nav cell ([`crate::nav::CELL_STEP`]): the same squares, and the same shapes as the mover meets. Two things
//! of that list are left out, since a solved water stays: doors, and items a hand can take away. Reading the list through the
//! step makes a tile again when something in it moved, and only then.

use std::sync::Arc;

use glam::Vec3;
use sf_bake::{BakeError, Baker, RunCx};
use sf_records::RecordDb;
use sf_water::solids::{Solid, SolidSource, SolidsStep, Standing};
use sf_world::WorldspaceId;

use crate::nav::{GeometryCache, NavObject, NavWorld, cell_subject};

const _: () = assert!(sf_water::solids::TILE_M == crate::nav::NAV_CELL as f64, "a tile is a nav cell");

struct PlacedSolids {
    world: Arc<NavWorld>,
    cache: GeometryCache,
}

/// `mesh` at the place of `object`.
#[must_use]
pub fn placed(object: &NavObject, mesh: &sf_controller::CollisionMesh) -> Solid {
    Solid { vertices: mesh.positions.iter().map(|v| object.apply(Vec3::from(*v)).as_dvec3()).collect(), triangles: mesh.triangles.clone() }
}

impl SolidSource for PlacedSolids {
    /// Which of the cell's things are loose: its bytes do not say.
    fn key(&self, ws: &WorldspaceId, at: (i32, i32)) -> Vec<u8> {
        let Some((space, cell)) = self.world.spaces.get(ws).and_then(|s| Some((s, s.cells.get(&at)?))) else { return Vec::new() };
        cell.solids.iter().filter(|o| space.loose.contains(&o.id)).flat_map(|o| o.id.to_le_bytes()).collect()
    }

    fn standing(&self, cx: &mut RunCx<'_>, ws: &WorldspaceId, at: (i32, i32)) -> Result<Standing, BakeError> {
        let cell = self.cache.cell(cx, &cell_subject(ws, at))?;
        let mut standing = Standing { ground: !cell.terrain.is_empty(), ..Standing::default() };
        if standing.ground {
            let loose = self.world.spaces.get(ws).map(|s| &s.loose);
            for object in cell.solids.iter().filter(|o| loose.is_none_or(|l| !l.contains(&o.id))) {
                if let Some(mesh) = self.cache.mesh(cx, &object.model)?.as_ref() {
                    standing.solids.push(placed(object, mesh));
                }
            }
        }
        Ok(standing)
    }
}

/// Registers `water.solids` on `baker`, which has the steps of [`crate::nav::bake_nav`]; `world` is what that pass was made
/// from ([`crate::nav::NavReport::world`]).
pub fn register(baker: &mut Baker, db: &RecordDb, world: Arc<NavWorld>) {
    baker.register(SolidsStep { source: PlacedSolids { world, cache: GeometryCache::default() }, gap: sf_water::solids::gap(db) });
}
