//! The content's terrain layer shading (`sf.terrain.layer_shading` records, `bevyrrowind/base/records/terrain_layers.ron`;
//! superfargoth terrain.md "Layer shading") for `sf_terrain_bevy`: from the loaded records (the builtin mod's when the
//! app has none), again after a records reload (dev builds), so saving the file changes a layer's anti-tiling on the
//! next frame. Nothing is baked: no re-bake.

use std::sync::Arc;

use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::prelude::*;
use mw_boot_bevy::hot_reload::{LiveRecords, RecordsChanged};
use sf_records::RecordDb;
use sf_terrain_bevy::TerrainLayerShading;
use sf_terrain_bevy::sf_terrain::{LayerShadings, SurfaceLook};

/// The surface look a `TerrainLayer.surface` record id asks for (`shore-sim.md` C4): `sand` takes Swash's sand
/// look in the terrain material; every other type shades with its layer textures.
#[must_use]
pub fn surface_look(surface_id: &str) -> SurfaceLook {
    if surface_id.eq_ignore_ascii_case("sand") { SurfaceLook::Sand } else { SurfaceLook::Default }
}

/// The content's layer shading records with every terrain layer's `surface` filled from its `TerrainLayer` record
/// (the adapter's surface type reaches the terrain material, C4).
#[must_use]
pub fn layer_shadings(db: &RecordDb) -> LayerShadings {
    let mut shadings = LayerShadings::from_db(db);
    let surfaces = mw_world::terrain::terrain_layers(db, None).into_iter().map(|(id, def)| {
        (id.as_str().to_owned(), surface_look(def.surface.id.as_str()))
    });
    shadings.with_surfaces(surfaces);
    shadings
}

/// Sets [`TerrainLayerShading`] from these records (`None`: the builtin mod's) and keeps it after a records reload.
pub struct TerrainShadingRecords(pub Option<Arc<RecordDb>>);

impl Plugin for TerrainShadingRecords {
    fn build(&self, app: &mut App) {
        let start = match self.0.as_deref() {
            Some(db) => layer_shadings(db),
            None => layer_shadings(crate::shadow_tunables::base_records()),
        };
        app.insert_resource(TerrainLayerShading(start))
            .add_message::<RecordsChanged>()
            .add_systems(PreUpdate, reload.run_if(on_message::<RecordsChanged>));
    }
}

/// The shading after a records reload; a reload with errors keeps the last one.
#[allow(clippy::needless_pass_by_value)]
fn reload(mut changed: MessageReader<RecordsChanged>, live: Option<Res<LiveRecords>>, mut current: ResMut<TerrainLayerShading>) {
    let Some(last) = changed.read().last() else { return };
    if let Some(live) = live.filter(|_| last.errors.is_empty()) {
        current.set_if_neq(TerrainLayerShading(layer_shadings(&live.0)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reach: the builtin mod's records carry the kind (registered by `mw_mods`), the shipped file parses, and the
    /// plugin puts its shading where the terrain reads it; a sand surface type maps to the sand look.
    #[test]
    fn builtin_terrain_layer_shading_reaches_the_terrain() {
        let db = crate::shadow_tunables::base_records();
        assert!(db.is_serde_kind(sf_terrain_bevy::sf_terrain::shading::KIND), "mw_mods registers the kind");
        let mut app = App::new();
        app.add_plugins(TerrainShadingRecords(None));
        let got = app.world().resource::<TerrainLayerShading>();
        assert_eq!(got.0, layer_shadings(db));
        assert_eq!(surface_look("sand"), SurfaceLook::Sand);
        assert_eq!(surface_look("rock"), SurfaceLook::Default);
        assert_eq!(mw_world::terrain::surface_for("tx_sand_01", "").id.as_str(), "sand");
    }
}
