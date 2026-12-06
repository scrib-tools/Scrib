//! Pipeline warm-up W4b1, W4b3 (`superfargoth/docs/specs/pipeline-warmup.md` §5.3 rows 2-3, §9): the game's
//! side of `sf_world_bevy::CatalogWarmup`.
//!
//! - Entering `Loading` loads the profile's `pipeline.catalog` from the bake store (once per
//!   session) and starts the warm-up; the framework requests every representative in the
//!   background (W4b3: it no longer holds a reveal; `warmup: catalog ...` line when it resolves).
//! - The reveal's shown set (W4b3, `sf_world_bevy::ResidentWarmup`) also scans the terrain, water
//!   and precipitation entities near the focus (`StandardMaterial` is the framework's default).
//! - Skinned representatives (`mesh.rig` creature bodies, body parts) map their materials like the
//!   character path does (`MwCharacters::material`: `cooked_material`, no companions, no fold).
//! - View looks (BG-224): a door switches the camera between the interior look (no sky) and the
//!   exterior look (the sky camera's atmosphere and environment map, the terrain camera's surface
//!   weather; `mw_doors_bevy` `worldspace_look`). Both are registered at startup
//!   (`sf_world_bevy::Precache::set_view_looks`), so every specimen is planned in both and a door
//!   finds the other look's pipelines built. Built from the same `--off` parts the door honours, at
//!   startup (a part switched live from the console is not re-registered).
//!   A worldspace other than the exterior that shows the sky (sky camera, no terrain camera) is a
//!   third look, not registered: it compiles at its first visit.
//! - Builtins: `terrain`, `water`, `precipitation` take their systems' own live entities (mesh and
//!   material as those systems built them, flags from the entity); before one exists (the terrain
//!   in an interior, no sea yet) it is `NotYet` and retried on later reveals (a door hold). `sky`
//!   is covered by the framework's view pipeline plan (BG-233): Bevy's atmosphere, the night sky,
//!   the clouds, froxel fog and sun visibility are view pipelines, not mesh materials; the catalog
//!   warm-up plans them for the camera's target in every look, so a start indoors precompiles them.

use std::collections::HashSet;
use std::sync::Arc;

use bevy::camera::visibility::VisibilityRange;
use bevy::light::NotShadowCaster;
use bevy::pbr::{Lightmap, Material, MeshMaterial3d};
use bevy::prelude::*;
use sf_app_bevy::AppPhase;
use sf_bake::{Manifest, Store};
use mw_devtools_bevy::perf::{Off, Part};
use sf_world_bevy::{BuiltinOutcome, BuiltinSpecimens, CatalogWarmup, ModelMaterials, Precache, ViewLooks, WarmSpecimen, specimen_flags};

/// Registers the skinned material mapping and the builtins, and the catalog load on `Loading`.
pub fn add(app: &mut App, store: Store, manifest: Arc<Manifest>, vfs: Arc<sf_vfs::Vfs>) {
    // The reveal's shown set: the builtins' mesh materials too (W4b3).
    sf_world_bevy::add_resident_material::<sf_terrain_bevy::TerrainMaterial>(app);
    sf_world_bevy::add_resident_material::<mw_environment_bevy::water::WaterMaterial>(app);
    sf_world_bevy::add_resident_material::<sf_weather_bevy::sf_precip_bevy::PrecipMaterial>(app);
    let world = app.world_mut();
    if let Some(mut warmup) = world.get_resource_mut::<CatalogWarmup>() {
        warmup.skinned_materials = Some(ModelMaterials(Arc::new(move |m, s| mw_assets::cooked::cooked_material(m, &vfs, s))));
    }
    if let Some(mut builtins) = world.get_resource_mut::<BuiltinSpecimens>() {
        builtins
            .register("terrain", live::<sf_terrain_bevy::TerrainMaterial>)
            .register("water", live::<mw_environment_bevy::water::WaterMaterial>)
            .register("precipitation", live::<sf_weather_bevy::sf_precip_bevy::PrecipMaterial>)
            .register("sky", |_| BuiltinOutcome::Covered("view pipelines (atmosphere, night sky, clouds, fog): planned by the precache's view pipeline plan".to_owned()));
    }
    app.add_systems(Startup, register_view_looks);
    app.add_systems(OnEnter(AppPhase::Loading), move |warmup: Option<ResMut<CatalogWarmup>>| {
        let Some(mut warmup) = warmup else { return };
        if !warmup.has_catalog() {
            if let Some(catalog) = sf_model::catalog::load_catalog(&store, &manifest) {
                info!(
                    "warmup: catalog loaded: {} specimens ({} skinned), {} builtins",
                    catalog.entries.len(),
                    catalog.skinned(),
                    catalog.builtins.len()
                );
                warmup.set_catalog(catalog);
            } else {
                info!("warmup: no pipeline.catalog in the bake (run `bevyrrowind bake`): no catalog warm-up");
            }
        }
        warmup.start();
    });
}

/// The exterior look's view-key bits over the interior's, from the parts this run has on: the sky
/// camera's (`mw_doors_bevy` gives the exterior camera one unless `--off sky`, its environment
/// light unless `--off envmap`) and surface weather's (the terrain camera's, unless `--off
/// terrain`; `--off surface` only masks the layer's flags, the view keeps the bit).
fn exterior_look(off: &Off, surface: bool) -> bevy::pbr::MeshPipelineKey {
    let mut bits = bevy::pbr::MeshPipelineKey::empty();
    if !off.has(Part::Sky) {
        bits |= sf_sky_bevy::SkyCamera { environment_light: !off.has(Part::Envmap), ..default() }.view_key_bits();
    }
    if surface && !off.has(Part::Terrain) {
        bits |= sf_surface_bevy::SURFACE_WEATHER_VIEW_BITS;
    }
    bits
}

/// Registers the interior and exterior looks with the precache (BG-224, see the module docs).
#[allow(clippy::needless_pass_by_value)] // system params
fn register_view_looks(off: Option<Res<Off>>, precache: Option<Res<Precache>>, surface: Option<Res<sf_surface_bevy::SurfaceSettings>>) {
    let (Some(off), Some(precache)) = (off, precache) else { return };
    let exterior = exterior_look(&off, surface.is_some());
    if exterior.is_empty() {
        return;
    }
    precache.set_view_looks(ViewLooks::new(exterior, [bevy::pbr::MeshPipelineKey::empty(), exterior]));
    info!("warmup: view looks interior and exterior ({exterior:?}): every camera key planned in both");
}

/// The live entities drawn with `M`: one specimen per distinct (mesh, material, flags).
fn live<M: Material>(world: &mut World) -> BuiltinOutcome {
    if !world.contains_resource::<Assets<M>>() {
        return BuiltinOutcome::Skip("its plugin is not in this app".to_owned());
    }
    let mut query = world.query::<(&Mesh3d, &MeshMaterial3d<M>, Has<NotShadowCaster>, Option<&VisibilityRange>, Option<&Lightmap>)>();
    let mut seen = HashSet::new();
    let specimens: Vec<WarmSpecimen> = query
        .iter(world)
        .filter_map(|(mesh, material, no_shadow, range, lightmap)| {
            let flags = specimen_flags(!no_shadow, range, lightmap, false, false);
            seen.insert((mesh.id(), material.id(), flags.bits())).then(|| WarmSpecimen::new(mesh.0.clone(), material.0.clone(), flags))
        })
        .collect();
    if specimens.is_empty() { BuiltinOutcome::NotYet("no live entity yet".to_owned()) } else { BuiltinOutcome::Ready(specimens) }
}
