//! What the models of the world are made of, by the names of their textures (records `sf.surface.texture`, [`SurfaceTable`]): the
//! bake keeps the names beside each collision mesh (`collision.surface`), [`shape`] gives them their words as a model loads.
//! Loaded again (a dev build's saved records), the words count at once, for the models there are too.

use bevy_ecs::prelude::*;
use bevy_log::info;
use sf_bake::{Manifest, Store};
use sf_controller::steps::{COLLISION_COOK, COLLISION_SURFACE};
use sf_controller::{CollisionMesh, StaticShape, SurfaceSheet, SurfaceTable};
use sf_controller_bevy::Surfaces;
use sf_records::RecordDb;

/// The app's table, shared with the physics' shape source.
#[derive(Resource, Clone, Debug, Default)]
pub struct TextureSurfaces(pub SurfaceTable);

/// Fills the app's [`TextureSurfaces`] from the records of `db`.
pub fn load(world: &mut World, db: &RecordDb) {
    let table = world.get_resource_or_init::<TextureSurfaces>().clone();
    let words = table.0.load(db, &mut world.get_resource_or_init::<Surfaces>().0);
    info!("physics: {words} words in textures' names say what models are made of");
}

/// The collision shape of `model` in a bake. Without a sheet of its textures' names, with a damaged one or with another mesh's, its
/// surfaces are the mesh's own: the default.
pub(crate) fn shape(store: &Store, manifest: &Manifest, table: &SurfaceTable, model: &str) -> Option<StaticShape> {
    let product = |step| store.get(&manifest.get(step, model)?).ok();
    let mesh = CollisionMesh::from_bytes(&product(COLLISION_COOK)?).ok()?;
    let shape = StaticShape::new(&mesh)?;
    let sheet = product(COLLISION_SURFACE).and_then(|bytes| SurfaceSheet::from_bytes(&bytes).ok()).filter(|sheet| sheet.fits(&mesh));
    Some(match sheet {
        Some(sheet) => shape.with_surfaces(table.surfaces(&sheet)),
        None => shape,
    })
}

#[cfg(test)]
#[path = "texture_surfaces_tests.rs"]
mod tests;
