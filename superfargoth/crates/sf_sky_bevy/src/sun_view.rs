//! Extra depth views drawn by Bevy's own shadow pass (casters with their alpha
//! mask, GPU preprocessing, its pipelines): orthographic, depth-clamped views
//! of a shadow-casting directional light (`sf_precip_bevy`'s rain occlusion
//! map), or of a [`DepthViewAnchor`], which needs no light at all
//! (`sf_surface_bevy`'s top-down shelter and canopy maps, drawn at night too).
//!
//! Bevy 0.20 has no depth-only view API; its shadow pass is the stock
//! facility that draws mesh casters into a depth target, and it reads a view's
//! casters from the `RenderShadowMapVisibleEntities` table of the render
//! entity its `LightEntity` names (only that: `queue_shadows`,
//! `specialize_shadows`; `LightEntity::Directional` picks the orthographic,
//! unclipped-depth pipeline key). A light owns such a table; an anchor is a
//! main-world entity synced to the render world whose render entity gets the
//! same two public tables and nothing else, so Bevy's visibility collection
//! (`collect_visible_cpu_culled_entities`, `collect_gpu_culled_meshes`) and the
//! shadow queue treat it like a light with no cascades of its own. No private
//! state or ordering is touched.
//!
//! A host system fills a [`SunViewSource`] resource in the main world on a
//! redraw frame; [`add_sun_view`] mirrors it into the render world, adds the
//! request's casters as one more subview of the light's visible-entity tables
//! (before Bevy collects them), and spawns the view (a [`ShadowView`] whose
//! depth attachment is the host's image) after `prepare_lights`, appended to
//! the camera's [`ViewLightEntities`], drawing the light's render layers (an
//! anchor's view: the camera's). Between redraws no view exists.
//!
//! A request is not a capture. Bevy builds a mesh's shadow pipeline in the background the first
//! time a view needs it, and its pass skips, without a word, a mesh whose pipeline, GPU
//! preprocessing or data is not there yet: the target is cleared and holds nothing. A cascade is
//! drawn again next frame; a view that lives one frame is not, so a host that took its request for
//! a capture kept an empty map until something else redrew it. [`report_view`] therefore tells the
//! host what became of each request ([`SunViewReport`]): drawn, or worth asking again, said once
//! what was missing is there and not before (no redraw that would be empty too). Casters whose mesh
//! or material is still loading don't hold a capture back (the map is right for what is loaded);
//! the report says when one of them has arrived, which is a caster streaming in. The vendored lamp
//! shadow cache confirms its faces by the same conditions (`point_shadow_cache.rs`, SH-44).
//!
//! Invariant (`bevy_pbr`'s shadow queue panics with "Failed to get directional
//! light visible entities" otherwise): a view tagged
//! `LightEntity::Directional { light_entity }` may sit in a camera's
//! `ViewLightEntities` only if that light's render entity has
//! [`RenderShadowMapVisibleEntities`] with an entry for the view's retained
//! key. Bevy extracts that table only for a visible light with shadow maps on,
//! and the main-world request (made in `PreUpdate`) can be stale by render
//! time: the sky turns the sun's shadows off in `Update` (interiors, night).
//! [`view_allowed`] is checked at spawn, so such a request is dropped. An
//! anchor's tables are put back every frame after Bevy's light extraction has
//! stripped them (`extract_anchors`), whatever the sky does; a dropped anchor
//! capture is a bug and logs a warning.

use core::any::TypeId;
use core::marker::PhantomData;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bevy_app::App;
use bevy_asset::{AssetId, UntypedAssetId};
use bevy_camera::primitives::Frustum;
use bevy_camera::visibility::RenderLayers;
use bevy_core_pipeline::schedule::camera_driver;
use bevy_ecs::prelude::*;
use bevy_ecs::system::{SystemChangeTick, SystemParam};
use bevy_image::Image;
use bevy_math::{Mat4, UVec4};
use bevy_mesh::{Mesh, Mesh3d};
use bevy_pbr::{
    prepare_lights, ExtractedDirectionalLight, LightEntity, PendingShadowQueues, PreparedMaterial, PreprocessBindGroups,
    PreprocessPipelines, RenderMaterialInstances, RenderMeshDraws, Shadow, ShadowView, ViewLightEntities,
};
use bevy_render::batching::gpu_preprocessing::{GpuPreprocessingMode, GpuPreprocessingSupport};
use bevy_render::erased_render_asset::ErasedRenderAssets;
use bevy_render::mesh::allocator::MeshAllocator;
use bevy_render::mesh::RenderMesh;
use bevy_render::render_asset::RenderAssets;
use bevy_render::render_phase::{BinnedRenderPhase, ViewBinnedRenderPhases};
use bevy_render::render_resource::{CachedPipelineState, CachedRenderPipelineId, PipelineCache};
use bevy_render::renderer::{RenderGraph, RenderGraphSystems};
use bevy_render::sync_world::{MainEntity, RenderEntity, SyncToRenderWorld};
use bevy_render::texture::{DepthStencilViewAttachment, DepthStencilViews, GpuImage};
use bevy_render::view::{
    collect_visible_cpu_culled_entities, ExtractedView, NoIndirectDrawing, RenderExtractedShadowMapVisibleEntities,
    RenderExtractedVisibleEntities, RenderExtractedVisibleEntitiesClass, RenderShadowMapVisibleEntities,
    RenderVisibleEntities, RetainedViewEntity, SkipRootViewRendering,
};
use bevy_render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems};
use bevy_shader::ShaderCacheError;
use bevy_shape::{HalfSpace, ViewFrustum};
use bevy_transform::components::GlobalTransform;
/// The static scene's batches and where their instances changed, for hosts that list casters:
/// a batch has no `Mesh3d` and no `Added` when a cell commits into it (BG-276).
pub use sf_world_bevy::{IndexedCasterBatch, StaticCastersChanged, StaticCastersReport};

/// Owns depth views that belong to no light (module docs). Spawn it with
/// [`depth_view_anchor`]; requests name it as their `light`.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct DepthViewAnchor;

/// A [`DepthViewAnchor`] bundle (synced to the render world).
pub fn depth_view_anchor() -> (DepthViewAnchor, SyncToRenderWorld) {
    (DepthViewAnchor, SyncToRenderWorld::default())
}

/// Which part of a redraw a request draws, when its casters are spread over several frames: part 0 clears the target, the
/// others draw into what is there. The same serial for all of them, in order, one a frame at most; [`SunViewReport`] answers
/// for the whole redraw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewPart {
    pub index: u32,
    pub of: u32,
}

impl Default for ViewPart {
    /// The whole redraw.
    fn default() -> Self {
        Self { index: 0, of: 1 }
    }
}

impl ViewPart {
    fn last(self) -> bool {
        self.index + 1 >= self.of
    }
}

/// One redraw of an extra sun view (main-world entities).
#[derive(Clone, Debug)]
pub struct SunViewRequest {
    /// The directional light the view belongs to, or a [`DepthViewAnchor`].
    pub light: Entity,
    /// The camera whose shadow pass draws it.
    pub camera: Entity,
    /// Subview index among the light's subviews (cascades use 0..4).
    pub subview: u32,
    /// The `Depth32Float` target (cleared to 0 by the first part, reverse Z).
    pub image: AssetId<Image>,
    /// Target edge in texels.
    pub size: u32,
    pub view_from_world: Mat4,
    pub clip_from_world: Mat4,
    /// Casters as `(render entity, main entity)`.
    pub casters: Vec<(Entity, MainEntity)>,
    /// The host's number for this redraw, a new one each time: [`SunViewReport`] answers by it.
    pub serial: u64,
    /// The whole redraw by default.
    pub part: ViewPart,
}

impl SunViewRequest {
    /// The view's key in the light's visible-entity tables and in the phases.
    pub fn retained(&self) -> RetainedViewEntity {
        RetainedViewEntity::new(MainEntity::from(self.light), Some(MainEntity::from(self.camera)), self.subview)
    }
}

/// A resource holding this frame's request (or none), in both worlds.
pub trait SunViewSource: Resource + Clone + Default {
    /// Shadow pass label.
    const PASS_NAME: &'static str;
    fn request(&self) -> Option<&SunViewRequest>;
}

/// What became of a request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Capture {
    /// Not drawn: the render world has not run it yet, or what it misses (pipelines, its light or
    /// camera) is not there. Asking again now would draw nothing either.
    #[default]
    Waiting,
    /// It was not drawn, and now it can be: ask again.
    Redraw,
    /// Every caster whose mesh and material are on the GPU is in the map.
    Drawn,
}

impl Capture {
    /// Of two maps drawn together: drawn when both are; waits while either waits.
    #[must_use]
    pub fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Drawn, Self::Drawn) => Self::Drawn,
            (Self::Waiting, _) | (_, Self::Waiting) => Self::Waiting,
            _ => Self::Redraw,
        }
    }
}

#[derive(Debug, Default)]
struct Report {
    serial: u64,
    capture: Capture,
    arrived: bool,
}

/// What became of `S`'s requests (module docs), shared by both worlds. Without a renderer every
/// request counts as drawn.
#[derive(Resource)]
pub struct SunViewReport<S> {
    slot: Option<Arc<Mutex<Report>>>,
    source: PhantomData<fn() -> S>,
}

impl<S> Clone for SunViewReport<S> {
    fn clone(&self) -> Self {
        Self { slot: self.slot.clone(), source: PhantomData }
    }
}

impl<S> SunViewReport<S> {
    /// With a renderer that answers, or without one. [`add_sun_view`] makes the app's.
    pub fn new(renderer: bool) -> Self {
        Self { slot: renderer.then(Arc::default), source: PhantomData }
    }

    fn lock(&self) -> Option<MutexGuard<'_, Report>> {
        Some(self.slot.as_ref()?.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// What became of request `serial`.
    pub fn capture(&self, serial: u64) -> Capture {
        self.lock().map_or(Capture::Drawn, |r| if r.serial == serial { r.capture } else { Capture::Waiting })
    }

    /// Whether a caster the last drawn capture had to leave out (its mesh or material was still
    /// loading) can be drawn since: for the host, a caster that streamed in. Said once.
    pub fn take_arrived(&self) -> bool {
        self.lock().is_some_and(|mut r| core::mem::take(&mut r.arrived))
    }

    /// The render world's answer (and a headless test's).
    pub fn tell(&self, serial: u64, capture: Capture) {
        if let Some(mut r) = self.lock() {
            r.serial = serial;
            r.capture = capture;
        }
    }

    fn tell_arrived(&self) {
        if let Some(mut r) = self.lock() {
            r.arrived = true;
        }
    }
}

/// Installs the render side for `S` (and `S` and its [`SunViewReport`] in both worlds).
pub fn add_sun_view<S: SunViewSource>(app: &mut App) {
    let report = SunViewReport::<S>::new(app.get_sub_app(RenderApp).is_some());
    app.init_resource::<S>().insert_resource(report.clone());
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    // Late in the frame: its preprocess bind groups exist and the pipelines built by now are in.
    render_app
        .insert_resource(report)
        .add_systems(RenderGraph, report_view::<S>.in_set(RenderGraphSystems::Render).before(camera_driver));
    if !render_app.world().contains_resource::<AnchorsExtracted>() {
        render_app.init_resource::<AnchorsExtracted>().add_systems(ExtractSchedule, extract_anchors.after(bevy_pbr::extract_lights));
    }
    render_app.init_resource::<S>().add_systems(ExtractSchedule, extract::<S>).add_systems(
        Render,
        (
            inject_casters::<S>.in_set(RenderSystems::PrepareAssets).before(collect_visible_cpu_culled_entities),
            spawn_view::<S>.in_set(RenderSystems::CreateViews).after(prepare_lights),
        ),
    );
}

/// Whether a view keyed `key` may be handed to Bevy's shadow pass for a light
/// with these extracted state: shadow maps on and a visible-entities entry.
pub fn view_allowed(shadow_maps_enabled: bool, visible: Option<&RenderShadowMapVisibleEntities>, key: &RetainedViewEntity) -> bool {
    shadow_maps_enabled && visible.is_some_and(|v| v.subviews.contains_key(key))
}

fn extract<S: SunViewSource>(mut commands: Commands, source: Extract<Res<S>>) {
    commands.insert_resource(source.clone());
}

/// The anchor extraction is installed once, whatever the number of sources.
#[derive(Resource, Default)]
struct AnchorsExtracted;

/// Gives each anchor's render entity the marker and the two (empty) visibility
/// tables a light would have; the sources fill their subviews.
///
/// After `bevy_pbr::extract_lights`, always: that system ends by removing both
/// tables from every render entity that holds them and is not one of its own
/// lights ("clear out any shadow maps that correspond to lights that have become
/// invisible"), so it strips an anchor every frame it finds one dressed. Unordered
/// (until 2026-11-17) the two systems' commands landed in either order: when the
/// removal came last the anchor had no tables that frame, [`inject_casters`] found
/// no owner and [`spawn_view`] dropped the request, while the host went on as if
/// the capture had been drawn (the shelter maps kept last capture's texels under
/// the new centre: sheltered patches off by a recentre step, SW-5; the deform
/// capture missed frames, SW-8). Ordered, the removal is applied first and the
/// tables are back, empty, before the render schedule runs.
fn extract_anchors(mut commands: Commands, anchors: Extract<Query<&RenderEntity, With<DepthViewAnchor>>>) {
    for render in &anchors {
        if let Ok(mut e) = commands.get_entity(**render) {
            e.insert_if_new((
                DepthViewAnchor,
                RenderShadowMapVisibleEntities::default(),
                RenderExtractedShadowMapVisibleEntities::default(),
            ));
        }
    }
}

/// Whether a render entity may own the request's view: an anchor always, a
/// directional light while its shadow maps are on.
fn owner_enabled(light: Option<&ExtractedDirectionalLight>, anchor: bool) -> bool {
    anchor || light.is_some_and(|l| l.shadow_maps_enabled)
}

/// The request's visible list, fresh each redraw (every caster "added", so
/// Bevy specialises and bins them all for the new view). Lights without the
/// tables (shadows off, invisible) get nothing, and no view is spawned.
#[allow(clippy::type_complexity)]
fn inject_casters<S: SunViewSource>(
    source: Res<S>,
    ticks: SystemChangeTick,
    mut lights: Query<(
        &MainEntity,
        Option<&ExtractedDirectionalLight>,
        Has<DepthViewAnchor>,
        &mut RenderShadowMapVisibleEntities,
        &mut RenderExtractedShadowMapVisibleEntities,
    )>,
) {
    let Some(req) = source.request() else { return };
    let Some((_, _, _, mut visible, mut extracted)) =
        lights.iter_mut().find(|(main, light, anchor, _, _)| main.id() == req.light && owner_enabled(*light, *anchor))
    else {
        log::debug!("sun view {}: no owner to list the casters on", S::PASS_NAME);
        return;
    };
    let key = req.retained();
    visible.subviews.insert(key, (ticks.this_run(), RenderVisibleEntities::default()));
    let mut list = RenderExtractedVisibleEntities::default();
    list.classes.insert(TypeId::of::<Mesh3d>(), RenderExtractedVisibleEntitiesClass { entities: req.casters.clone() });
    extracted.subviews.insert(key, list);
}

/// The render layers a view draws (Bevy's shadow queue skips casters outside
/// them). A light's views take the light's layers; an anchor has none of its
/// own, so its views take the camera's (on its render entity, `extract_cameras`):
/// what the camera sees casts. Neither: layer 0 only.
fn view_layers(anchor: bool, light: Option<&RenderLayers>, camera: Option<&RenderLayers>) -> RenderLayers {
    if anchor { camera } else { light }.cloned().unwrap_or_default()
}

/// Spawns this redraw's view (despawning the last one) if [`view_allowed`].
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn spawn_view<S: SunViewSource>(
    mut commands: Commands,
    source: Res<S>,
    images: Res<RenderAssets<GpuImage>>,
    lights: Query<
        (
            Entity,
            &MainEntity,
            Option<&ExtractedDirectionalLight>,
            Has<DepthViewAnchor>,
            Option<&RenderShadowMapVisibleEntities>,
            Option<&RenderLayers>,
        ),
        Or<(With<ExtractedDirectionalLight>, With<DepthViewAnchor>)>,
    >,
    mut views: Query<(&MainEntity, &mut ViewLightEntities, Has<NoIndirectDrawing>, Option<&RenderLayers>)>,
    mut phases: ResMut<ViewBinnedRenderPhases<Shadow>>,
    support: Res<GpuPreprocessingSupport>,
    mut spawned: Local<Option<Entity>>,
) {
    if let Some(old) = spawned.take() {
        commands.entity(old).despawn();
    }
    let Some(req) = source.request() else { return };
    let Some(gpu) = images.get(req.image) else {
        log::warn!("sun view {}: request dropped: target image not on the GPU", S::PASS_NAME);
        return;
    };
    let key = req.retained();
    let Some((light, _, _, anchor, _, layers)) = lights
        .iter()
        .find(|(_, main, extracted, anchor, visible, _)| main.id() == req.light && view_allowed(owner_enabled(*extracted, *anchor), *visible, &key))
    else {
        // A light with its shadows off drops the request by design (module docs). An anchor
        // never should: its tables and this view's entry exist every frame (`extract_anchors`,
        // `inject_casters`), and the host believes the capture was drawn, so say it loudly.
        if let Some((.., tables, _)) = lights.iter().find(|(_, main, _, anchor, ..)| main.id() == req.light && *anchor) {
            log::warn!(
                "sun view {}: capture dropped: the anchor has {}",
                S::PASS_NAME,
                if tables.is_some() { "no entry for this view" } else { "no shadow visibility tables" }
            );
        }
        return;
    };
    let Some((_, mut view_lights, no_indirect, camera_layers)) = views.iter_mut().find(|(m, ..)| m.id() == req.camera) else {
        log::warn!("sun view {}: request dropped: camera has no shadow view list this frame", S::PASS_NAME);
        return;
    };
    let layers = view_layers(anchor, layers, camera_layers);
    let mode = support.min(if no_indirect { GpuPreprocessingMode::PreprocessingOnly } else { GpuPreprocessingMode::Culling });
    let world_from_view = req.view_from_world.inverse();
    let mut frustum = ViewFrustum::from_clip_from_world(&req.clip_from_world);
    // Like Bevy's cascades: casters between the light and the near plane still cast.
    let near = frustum.half_spaces[ViewFrustum::NEAR_PLANE_IDX].normal();
    frustum.half_spaces[ViewFrustum::NEAR_PLANE_IDX] = HalfSpace::new(near.extend(f32::INFINITY));
    // Without a clear value the pass loads what the parts before drew.
    let clear = (req.part.index == 0).then_some(0.0);
    let depth_attachment = DepthStencilViewAttachment::new(DepthStencilViews::DepthOnly { depth_view: gpu.texture_view.clone() }, clear, None);
    let mut entity = commands.spawn((
        ShadowView { depth_attachment, pass_name: S::PASS_NAME.into() },
        ExtractedView {
            retained_view_entity: key,
            viewport: UVec4::new(0, 0, req.size, req.size),
            world_from_view: GlobalTransform::from(world_from_view),
            clip_from_view: req.clip_from_world * world_from_view,
            clip_from_world: Some(req.clip_from_world),
            target_format: bevy_pbr::CORE_3D_SHADOW_MAP_FORMAT,
            color_grading: bevy_render::view::ColorGrading::default(),
            invert_culling: false,
        },
        Frustum(frustum),
        LightEntity::Directional { light_entity: light, cascade_index: 0 },
        layers,
    ));
    if mode != GpuPreprocessingMode::Culling {
        entity.insert(NoIndirectDrawing);
    }
    view_lights.lights.push(entity.id());
    phases.prepare_for_new_frame(key, mode);
    *spawned = Some(entity.id());
}

/// A caster a capture had to leave out, with its mesh and material as far as the render world knows
/// them.
#[derive(Clone, Copy, Debug)]
struct Owed {
    caster: MainEntity,
    mesh: Option<AssetId<Mesh>>,
    material: Option<UntypedAssetId>,
}

/// What the last request still waits for.
#[derive(Debug, Default)]
enum Missing {
    #[default]
    Nothing,
    /// No view was spawned: its target, light or camera was not there.
    View { image: AssetId<Image>, light: Entity, camera: Entity },
    /// The target was cleared and not every mesh drawn: GPU preprocessing or these pipelines.
    Pipelines(Vec<CachedRenderPipelineId>),
    /// Drawn, without these casters.
    Casters(Vec<Owed>),
}

impl Missing {
    /// Of two parts of a redraw: what has to be there before asking for it again is worth it.
    fn and(self, other: Self) -> Self {
        match (self, other) {
            (view @ Self::View { .. }, _) | (_, view @ Self::View { .. }) => view,
            (Self::Pipelines(mut a), Self::Pipelines(b)) => {
                a.extend(b);
                Self::Pipelines(a)
            }
            (pipelines @ Self::Pipelines(_), _) | (_, pipelines @ Self::Pipelines(_)) => pipelines,
            (Self::Casters(mut a), Self::Casters(b)) => {
                a.extend(b);
                Self::Casters(a)
            }
            (casters @ Self::Casters(_), Self::Nothing) | (Self::Nothing, casters @ Self::Casters(_)) => casters,
            (Self::Nothing, Self::Nothing) => Self::Nothing,
        }
    }

    /// What the redraw is worth with this missing: a map, or nothing yet.
    fn capture(&self) -> Capture {
        match self {
            Self::Nothing | Self::Casters(_) => Capture::Drawn,
            Self::View { .. } | Self::Pipelines(_) => Capture::Waiting,
        }
    }
}

/// The redraw [`report_view`] answers for.
#[derive(Debug, Default)]
struct Redraw {
    serial: u64,
    missing: Missing,
    /// Parts of it are still to come.
    open: bool,
}

impl Redraw {
    /// Takes in a part and what it missed; what the redraw is worth now.
    fn take(&mut self, serial: u64, part: ViewPart, missing: Missing) -> Capture {
        let before = core::mem::take(&mut self.missing);
        let first = part.index == 0;
        self.missing = if first || self.serial != serial { missing } else { before.and(missing) };
        self.serial = serial;
        self.open = !part.last();
        if self.open { Capture::Waiting } else { self.missing.capture() }
    }
}

/// A light or an anchor.
type Owner = (&'static MainEntity, Option<&'static ExtractedDirectionalLight>, Has<DepthViewAnchor>);

/// The tables Bevy's shadow queue and draw read to decide whether a mesh is drawn.
#[derive(SystemParam)]
struct Drawable<'w, 's> {
    cache: Res<'w, PipelineCache>,
    preprocess: Option<Res<'w, PreprocessPipelines>>,
    support: Res<'w, GpuPreprocessingSupport>,
    pending: Res<'w, PendingShadowQueues>,
    draws: RenderMeshDraws<'w>,
    meshes: Res<'w, RenderAssets<RenderMesh>>,
    allocator: Res<'w, MeshAllocator>,
    material_instances: Res<'w, RenderMaterialInstances>,
    materials: Res<'w, ErasedRenderAssets<PreparedMaterial>>,
    images: Res<'w, RenderAssets<GpuImage>>,
    owners: Query<'w, 's, Owner, With<RenderShadowMapVisibleEntities>>,
    cameras: Query<'w, 's, (&'static MainEntity, &'static ViewLightEntities)>,
}

impl Drawable<'_, '_> {
    fn settled(&self, id: CachedRenderPipelineId) -> bool {
        pipeline_settled(self.cache.get_render_pipeline_state(id))
    }

    /// Bevy's `DrawMesh` skips every mesh until GPU preprocessing can run.
    fn preprocess_loaded(&self) -> bool {
        self.preprocess.as_deref().is_none_or(|p| p.pipelines_are_loaded(&self.cache, &self.support))
    }

    /// A caster off screen has its instance only on a capture's frame, so `known` stays known.
    fn owed(&self, caster: MainEntity, known: Option<Owed>) -> Owed {
        let mesh = known.and_then(|k| k.mesh).or_else(|| self.draws.mesh_asset_id(caster));
        let material = known.and_then(|k| k.material).or_else(|| self.material_instances.instances.get(&caster).map(|i| i.asset_id));
        Owed { caster, mesh, material }
    }

    fn loaded(&self, owed: Owed) -> bool {
        let owed = self.owed(owed.caster, Some(owed));
        owed.mesh.is_some_and(|m| self.meshes.get(m).is_some() && self.allocator.mesh_slabs(&m).is_some())
            && owed.material.is_some_and(|m| self.materials.get(m).is_some())
    }

    /// Whether what was missing is there.
    fn arrived(&self, missing: &Missing) -> bool {
        match missing {
            Missing::Nothing => false,
            Missing::View { image, light, camera } => {
                self.images.get(*image).is_some()
                    && self.owners.iter().any(|(m, l, anchor)| m.id() == *light && owner_enabled(l, anchor))
                    && self.cameras.iter().any(|(m, _)| m.id() == *camera)
            }
            Missing::Pipelines(ids) => self.preprocess_loaded() && ids.iter().all(|id| self.settled(*id)),
            Missing::Casters(casters) => casters.iter().any(|c| self.loaded(*c)),
        }
    }
}

/// Built, or never going to be (Bevy logs a broken shader; it must not hold a map back).
fn pipeline_settled(state: &CachedPipelineState) -> bool {
    match state {
        CachedPipelineState::Ok(_) => true,
        CachedPipelineState::Err(e) => !matches!(e, ShaderCacheError::ShaderNotLoaded(_) | ShaderCacheError::ShaderImportNotYetAvailable),
        CachedPipelineState::Queued | CachedPipelineState::Creating(_) => false,
    }
}

/// The pipelines a phase draws with.
fn phase_pipelines(phase: &BinnedRenderPhase<Shadow>) -> impl Iterator<Item = CachedRenderPipelineId> + '_ {
    let multidraw = phase.multidrawable_meshes.keys().map(|key| key.pipeline);
    let single = phase.batchable_meshes.keys().chain(phase.unbatchable_meshes.keys()).map(|(key, _)| key.pipeline);
    multidraw.chain(single).chain(phase.instance_batches.keys().map(|(key, _)| key.pipeline))
}

/// Just before this frame's shadow pass: tells the host what becomes of its request (module docs),
/// and on the frames after one that was not drawn, or not whole, when asking again is worth it.
/// `RUST_LOG=sf_sky_bevy::sun_view=debug` logs each capture.
#[allow(clippy::type_complexity)]
fn report_view<S: SunViewSource>(
    source: Res<S>,
    report: Res<SunViewReport<S>>,
    views: Query<(Entity, &ExtractedView, Has<SkipRootViewRendering>, Has<PreprocessBindGroups>), With<ShadowView>>,
    phases: Res<ViewBinnedRenderPhases<Shadow>>,
    drawable: Drawable,
    mut last: Local<Redraw>,
) {
    let Some(req) = source.request() else {
        if !last.open && drawable.arrived(&last.missing) {
            log::debug!("sun view {}: capture {}: something it missed is there", S::PASS_NAME, last.serial);
            match core::mem::take(&mut last.missing) {
                Missing::Casters(_) => report.tell_arrived(),
                _ => report.tell(last.serial, Capture::Redraw),
            }
        }
        return;
    };
    let key = req.retained();
    let view = views.iter().find(|(_, v, ..)| v.retained_view_entity == key);
    let listed = view.is_some_and(|(e, ..)| drawable.cameras.iter().any(|(m, l)| m.id() == req.camera && l.lights.contains(&e)));
    let (Some((_, _, false, bind_groups)), true, Some(phase)) = (view, listed, phases.get(&key)) else {
        // No view: `spawn_view` dropped the request and said why. One that Bevy skips is a bug.
        if let Some((_, _, skipped, _)) = view {
            log::warn!("sun view {}: capture not drawn: in camera list {listed}, skip flag {skipped}", S::PASS_NAME);
        }
        let missing = Missing::View { image: req.image, light: req.light, camera: req.camera };
        report.tell(req.serial, last.take(req.serial, req.part, missing));
        return;
    };
    let building: Vec<_> = phase_pipelines(phase).filter(|id| !drawable.settled(*id)).collect();
    // A view without meshes has nothing to preprocess, and no bind groups.
    let preprocessed = phase_pipelines(phase).next().is_none() || (bind_groups && drawable.preprocess_loaded());
    let queue = drawable.pending.get(&key);
    let owed: Vec<_> = queue.into_iter().flat_map(|q| &q.current_frame).map(|(_, caster)| drawable.owed(*caster, None)).collect();
    log::debug!(
        "sun view {}: capture {} part {} of {}: casters {}, still loading {}, pipelines not built {}, preprocessing ready {preprocessed}",
        S::PASS_NAME,
        req.serial,
        req.part.index + 1,
        req.part.of,
        req.casters.len(),
        owed.len(),
        building.len()
    );
    let drawn = preprocessed && building.is_empty();
    let missing = if drawn { Missing::Casters(owed) } else { Missing::Pipelines(building) };
    report.tell(req.serial, last.take(req.serial, req.part, missing));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(subview: u32) -> RetainedViewEntity {
        RetainedViewEntity::new(MainEntity::from(Entity::from_raw_u32(7).unwrap()), None, subview)
    }

    #[test]
    fn a_report_answers_its_own_request() {
        let report = SunViewReport::<()>::new(true);
        assert_eq!(report.capture(1), Capture::Waiting, "not run yet");
        report.tell(1, Capture::Drawn);
        assert_eq!((report.capture(1), report.capture(2)), (Capture::Drawn, Capture::Waiting), "an old answer is not request 2's");
        report.clone().tell_arrived();
        assert!(report.take_arrived() && !report.take_arrived(), "said once, to the other world's copy");
        assert_eq!(SunViewReport::<()>::new(false).capture(1), Capture::Drawn, "no renderer");
    }

    #[test]
    fn maps_drawn_together_wait_for_each_other() {
        assert_eq!(Capture::Drawn.and(Capture::Drawn), Capture::Drawn);
        assert_eq!(Capture::Drawn.and(Capture::Redraw), Capture::Redraw);
        assert_eq!(Capture::Redraw.and(Capture::Waiting), Capture::Waiting);
    }

    #[test]
    fn a_redraw_in_parts_is_drawn_when_its_last_part_is() {
        let part = |index| ViewPart { index, of: 3 };
        let building = || Missing::Pipelines(Vec::new());
        let mut r = Redraw::default();
        assert_eq!([0, 1, 2].map(|i| r.take(1, part(i), Missing::Casters(Vec::new()))), [Capture::Waiting, Capture::Waiting, Capture::Drawn]);
        // One part whose pipelines were building spoils the redraw, whichever it was.
        for spoiled in 0..3 {
            let got = [0, 1, 2].map(|i| r.take(2, part(i), if i == spoiled { building() } else { Missing::Casters(Vec::new()) }));
            assert_eq!(got, [Capture::Waiting; 3], "part {spoiled}");
            assert!(matches!(r.missing, Missing::Pipelines(_)) && !r.open);
        }
        // Asked again from the first part: the last redraw's faults are gone.
        assert_eq!([0, 1, 2].map(|i| r.take(3, part(i), Missing::Nothing)), [Capture::Waiting, Capture::Waiting, Capture::Drawn]);
        assert_eq!(r.take(4, ViewPart::default(), Missing::Nothing), Capture::Drawn, "a whole one");
    }

    #[test]
    fn a_pipeline_still_building_is_not_settled() {
        assert!(!pipeline_settled(&CachedPipelineState::Queued));
        assert!(!pipeline_settled(&CachedPipelineState::Err(ShaderCacheError::ShaderImportNotYetAvailable)));
        // A broken shader never builds: waiting for it would keep the map off for good.
        assert!(pipeline_settled(&CachedPipelineState::Err(ShaderCacheError::CreateShaderModule(String::new()))));
    }

    #[test]
    fn an_anchor_owns_views_without_a_light() {
        assert!(owner_enabled(None, true));
        assert!(!owner_enabled(None, false));
    }

    #[test]
    fn an_anchor_view_draws_the_camera_layers() {
        let ws = RenderLayers::from_layers(&[0, 2]);
        // SW-2: an anchor's view on layer 0 alone drew none of the worldspace's casters.
        assert_eq!(view_layers(true, None, Some(&ws)), ws);
        assert_eq!(view_layers(false, Some(&ws), None), ws);
        assert_eq!(view_layers(false, Some(&ws), Some(&RenderLayers::layer(3))), ws);
        assert_eq!(view_layers(true, None, None), RenderLayers::default());
        assert_eq!(view_layers(false, None, Some(&ws)), RenderLayers::default());
    }

    #[test]
    fn view_needs_shadows_and_its_entry() {
        let mut visible = RenderShadowMapVisibleEntities::default();
        // Interior case: the sun's shadows went off, Bevy extracted no table.
        assert!(!view_allowed(false, None, &key(0xFA)));
        assert!(!view_allowed(true, None, &key(0xFA)));
        // Table present (cascades only) but our subview not injected.
        visible.subviews.insert(key(0), Default::default());
        assert!(!view_allowed(true, Some(&visible), &key(0xFA)));
        visible.subviews.insert(key(0xFA), Default::default());
        assert!(view_allowed(true, Some(&visible), &key(0xFA)));
        assert!(!view_allowed(false, Some(&visible), &key(0xFA)));
    }
}
