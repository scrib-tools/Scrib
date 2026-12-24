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
//!   startup, and again when the live blend switch (`terrain.blend.enabled`) changes the exterior look (a part
//!   switched live from the console is not re-registered).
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
    add_view_looks(app);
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
/// light unless `--off envmap`), surface weather's (the terrain camera's, unless `--off
/// terrain`; `--off surface` only masks the layer's flags, the view keeps the bit) and the
/// object-terrain blend's (the terrain camera's while `terrain.blend.enabled` is on).
fn exterior_look(off: &Off, surface: bool, blend: bool) -> bevy::pbr::MeshPipelineKey {
    let mut bits = bevy::pbr::MeshPipelineKey::empty();
    if !off.has(Part::Sky) {
        bits |= sf_sky_bevy::SkyCamera { environment_light: !off.has(Part::Envmap), ..default() }.view_key_bits();
    }
    if surface && !off.has(Part::Terrain) {
        bits |= sf_surface_bevy::SURFACE_WEATHER_VIEW_BITS;
    }
    if blend && !off.has(Part::Terrain) {
        bits |= sf_terrain_bevy::TERRAIN_BLEND_VIEW_BITS;
    }
    bits
}

/// The view looks last registered with the precache: the registration is redone when the live blend
/// switch changes them (specimens resolved before the change are not re-planned, so the other state
/// compiles on its first draw, once).
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub(crate) struct RegisteredLooks(pub ViewLooks);

/// Registers the startup looks and keeps them following the live blend switch.
pub(crate) fn add_view_looks(app: &mut App) {
    app.add_systems(Startup, register_view_looks);
    app.add_systems(Update, register_view_looks);
}

/// Registers the interior and exterior looks with the precache (BG-224, see the module docs), again when the
/// blend switch (`TerrainSettings::blend`) changes the exterior's.
#[allow(clippy::needless_pass_by_value)] // system params
fn register_view_looks(
    off: Option<Res<Off>>,
    precache: Option<Res<Precache>>,
    surface: Option<Res<sf_surface_bevy::SurfaceSettings>>,
    terrain: Option<Res<sf_terrain_bevy::TerrainSettings>>,
    registered: Option<Res<RegisteredLooks>>,
    mut commands: Commands,
    mut parts: Local<Option<(bool, bool)>>,
) {
    let (Some(off), Some(precache)) = (off, precache) else { return };
    // Every frame of the game ends here: the looks are worked out only when a part came, went or changed.
    let now = Some((surface.is_some(), terrain.is_some()));
    if *parts == now && !off.is_changed() && !precache.is_changed() && !terrain.as_ref().is_some_and(Res::is_changed) {
        return;
    }
    *parts = now;
    let exterior = exterior_look(&off, surface.is_some(), terrain.is_some_and(|t| t.blend.enabled));
    let looks = if exterior.is_empty() {
        ViewLooks::default()
    } else {
        ViewLooks::new(exterior, [bevy::pbr::MeshPipelineKey::empty(), exterior])
    };
    if registered.as_ref().map_or(looks == ViewLooks::default(), |r| r.0 == looks) {
        return;
    }
    precache.set_view_looks(looks.clone());
    commands.insert_resource(RegisteredLooks(looks));
    if exterior.is_empty() {
        info!("warmup: view looks cleared: only the live keys are planned");
    } else {
        info!("warmup: view looks interior and exterior ({exterior:?}): every camera key planned in both");
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use sf_terrain_bevy::{TERRAIN_BLEND_VIEW_BITS, TerrainSettings};

    fn app(off: Off, blend: bool) -> (App, Precache) {
        let precache = Precache::default();
        let mut settings = TerrainSettings::default();
        settings.blend.enabled = blend;
        let mut app = App::new();
        app.insert_resource(off).insert_resource(precache.clone()).insert_resource(settings);
        add_view_looks(&mut app);
        app.update();
        (app, precache)
    }

    fn mask(app: &App) -> bevy::pbr::MeshPipelineKey {
        app.world().resource::<RegisteredLooks>().0.mask
    }

    /// The warm-up plans the pipelines really used: the blend bit is in the exterior look while the switch is on,
    /// absent while it is off, and follows a live toggle both ways.
    #[test]
    fn the_exterior_look_follows_the_blend_switch() {
        let (mut app, precache) = app(Off::default(), true);
        assert!(mask(&app).contains(TERRAIN_BLEND_VIEW_BITS), "on: the exterior look has the blend bit");
        let on = app.world().resource::<RegisteredLooks>().clone();
        assert_eq!(on.0.looks.len(), 2);
        assert!(on.0.looks.iter().any(|l| l.contains(TERRAIN_BLEND_VIEW_BITS)) && on.0.looks.iter().any(|l| !l.contains(TERRAIN_BLEND_VIEW_BITS)));
        assert_eq!(precache.view_look_count(), 2);

        app.world_mut().resource_mut::<TerrainSettings>().blend.enabled = false;
        app.update();
        assert!(!mask(&app).contains(TERRAIN_BLEND_VIEW_BITS), "off: no blend bit anywhere");
        assert!(app.world().resource::<RegisteredLooks>().0.looks.iter().all(|l| !l.contains(TERRAIN_BLEND_VIEW_BITS)));
        assert_eq!(precache.view_look_count(), 2, "the other bits stay planned");

        app.world_mut().resource_mut::<TerrainSettings>().blend.enabled = true;
        app.update();
        assert_eq!(*app.world().resource::<RegisteredLooks>(), on, "toggled back on: the same looks");
    }

    /// Started with the switch off, the first registration has no blend bit; without the terrain part it never has one.
    #[test]
    fn started_off_or_without_terrain_there_is_no_blend_bit() {
        let (app_off, _) = app(Off::default(), false);
        assert!(!mask(&app_off).contains(TERRAIN_BLEND_VIEW_BITS));
        let (without_terrain, _) = app(Off::from_flags(&["terrain".to_owned()]).unwrap(), true);
        assert!(without_terrain.world().get_resource::<RegisteredLooks>().is_none_or(|r| !r.0.mask.contains(TERRAIN_BLEND_VIEW_BITS)));
    }
}
