//! Local light shadows, the Bevy host (spec `docs/specs/local-shadows.md` v2 §3.6, slice L2). The
//! policy is [`sf_sky::local_shadows`] (L1); the render side is the vendored atlas (`bevy_pbr`
//! patches "own, CW-13b" and "own, local-shadows v2 L2": every drawn face reported).
//!
//! Active while `shadow.lamp.v2` and `shadow.lamp.atlas.enabled` are both on ([`v2_active`]); the
//! v1 lamp cache then stands down. Each frame:
//! 1. **Holders.** A [`BudgetedShadow`] light holding a budget slot gets `AtlasPointShadowMap` and
//!    [`ShadowMapCached`] (`ready` from the plan); one that loses its slot loses both.
//! 2. **Casters per face.** One scan when a light becomes a holder or moves (1 mm, floating
//!    origin removed) or its reach, near plane, layers or fixture change; else only casters that
//!    changed transform, bounds, visibility, layers or mesh, or were removed, and batches whose
//!    visibility changed. A `StaticCastersChanged` box bumps the batch generation of the faces it
//!    meets. Static: a GPU instance batch, `NoCpuCulling`, or marked static (or animated static:
//!    placed still); everything else is dynamic.
//! 3. **Keys.** Per face, a hash of its static and of its dynamic casters (entity, mesh, bounds,
//!    light-relative transform at 1 mm; a skinned or morphed dynamic caster adds the frame). The
//!    light's pose is its move count, reach and near plane. `CarriedLight` or a move: moving.
//! 4. **Plan.** [`LocalShadows::plan`] within `shadow.lamp.draws_per_frame` casters and
//!    `shadow.lamp.static_faces_per_frame` faces (unlimited while [`LampCaptureWarmup`]); the
//!    component and the drawn faces' lists (`CubemapVisibleEntities`) are written from it, listed casters marked view-visible.
//! 5. **Feedback.** `PointShadowAtlasFeedback` (and [`LampShadowAtlasReports`]) into
//!    [`LocalShadows::report`] / [`LocalShadows::lost`].
//!
//! Gauges `local_shadows/*` every frame; a `debug` line every [`LOG_EVERY_FRAMES`] frames.

use std::hash::{DefaultHasher, Hash, Hasher};

use bevy_app::{App, PostUpdate};
use bevy_camera::primitives::{Aabb, CubemapFrusta, Frustum, Sphere};
use bevy_camera::visibility::{
    CubemapVisibleEntities, InheritedVisibility, NoCpuCulling, NoFrustumCulling, RenderLayers, SetViewVisibility,
    ViewVisibility, VisibilityRange, VisibilitySystems,
};
use bevy_camera::Camera;
use bevy_ecs::entity::{EntityHashMap, EntityHashSet};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_light::{NotShadowCaster, PointLight, SimulationLightSystems};
use bevy_math::{IVec3, Vec3, Vec3A};
use bevy_mesh::morph::MeshMorphWeights;
use bevy_mesh::skinning::SkinnedMesh;
use bevy_mesh::Mesh3d;
use bevy_pbr::gpu_instance_batch::{GpuBatchedLightVisibility, GpuBatchedMesh3d};
use bevy_pbr::{point_shadow_faces_seen, AtlasPointShadowMap, PointShadowAtlasFeedback, PointShadowFaceCull};
use bevy_shape::ViewFrustum;
use bevy_transform::components::GlobalTransform;
use sf_diag_bevy::DiagCounters;
use sf_sky::local_shadows::{
    self as policy, mix, AtlasSizes, Fit, Casters as CasterSet, Draw, FaceInput, FrameStats, LightId, LightInput, LightPlan,
    LocalShadows, FACES,
};
use sf_sky::shadow_atlas::{guard_band_fov_y, pick_tile_size, sphere_faces, AtlasRect};
use sf_tunables_bevy::TunablesAppExt;
use sf_world_bevy::big_space::prelude::Grid;
use sf_world_bevy::{
    BatchedStaticCasters, IndexedCasterBatch, NotLampShadowCaster, StaticCastersChanged, StaticCastersReport,
    WorldOrigin,
};

use crate::caster_grid::CasterGrid;
use crate::gpu_culled_casters::{caster_faces, list_gpu_culled_casters};
use crate::lamp_cache::{
    cube_frusta_fov, shadowed_reach, tier_input, CarriedLight, LampCaptureWarmup, LampAdmission, LampFixture,
    LampShadowMobility, OriginShifts, Viewer,
};
use crate::shadow_atlas::{LampShadowAtlas, LampShadowAtlasReports};
use crate::shadow_budget::{budget_shadows, BudgetedShadow, ShadowMapCached, ShadowReach, ShadowSlot};

const ALL_FACES: u8 = 0b11_1111; // tunables: const (layout: the six cube faces)
/// A light moved once its position left its anchor by more than this (the spec's 1 mm rule).
const STILL_M: f32 = 1e-3; // tunables: const (fixture: the spec's 1 mm comparison)
/// Steps per metre (and per unit of a basis vector) a caster's key is quantised to: 1 mm.
const KEY_STEPS_PER_M: f32 = 1000.0; // tunables: const (fixture: the spec's 1 mm comparison)
/// The smallest atlas tile, the widest guard band: the face frusta casters are listed with.
const MIN_TILE_PX: u16 = 128; // tunables: const (layout: lowest atlas tile tier)
/// Ancestors searched for a [`LampShadowMobility`] or fixture.
const MARK_DEPTH: usize = 16; // tunables: const (capacity: hierarchy depth searched)
/// Frames between `debug` lines of the frame's counters.
pub const LOG_EVERY_FRAMES: u64 = 120; // tunables: const (fixture: diagnostic log rate)
/// Folded into a GPU instance batch's caster key.
const BATCH_TAG: u64 = 0xBA7C; // tunables: const (format: hash tag)

/// `shadow.lamp.v2`, the two per-frame limits and the fit tunables, bound live.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct LocalShadowsSettings {
    pub v2: bool,
    pub draws_per_frame: u32,
    pub static_faces_per_frame: u32,
    pub fit: Fit,
}

/// What the host did this frame (also the `local_shadows/*` gauges).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct LocalShadowsStats {
    pub frame: FrameStats,
    /// Caster entries over all holders' tables.
    pub casters: u32,
    /// Full caster scans since v2 went on.
    pub scans: u64,
    /// The budget's pick this frame (candidates, picked, faded at its edge).
    pub budget: crate::shadow_budget::PointShadowBudgetStats,
}

/// This module drives the lamp shadows: `shadow.lamp.v2` and the atlas both on.
pub(crate) fn v2_active(settings: Option<Res<LocalShadowsSettings>>, atlas: Option<Res<LampShadowAtlas>>) -> bool {
    settings.is_some_and(|s| s.v2) && atlas.is_some_and(|a| a.enabled)
}

pub(crate) fn add(app: &mut App) {
    app.register_tunables(policy::TUNABLES);
    let _v2 = app.add_tunable(&policy::V2).bind_resource(|s: &mut LocalShadowsSettings, v| s.v2 = v);
    let _draws = app.add_tunable(&policy::DRAWS_PER_FRAME).bind_resource(|s: &mut LocalShadowsSettings, v| s.draws_per_frame = v);
    let _faces = app
        .add_tunable(&policy::STATIC_FACES_PER_FRAME)
        .bind_resource(|s: &mut LocalShadowsSettings, v| s.static_faces_per_frame = v);
    let _fill = app.add_tunable(&policy::FIT_FILL).bind_resource(|s: &mut LocalShadowsSettings, v| s.fit.fill = v);
    let _hyst = app.add_tunable(&policy::FIT_HYSTERESIS).bind_resource(|s: &mut LocalShadowsSettings, v| s.fit.hysteresis = v);
    let _floor = app.add_tunable(&policy::QUEUE_FLOOR).bind_resource(|s: &mut LocalShadowsSettings, v| s.fit.queue_floor = v);
    app.init_resource::<LocalShadowsSettings>()
        .init_resource::<LocalShadowsStats>()
        .init_resource::<HostState>()
        .add_systems(
            PostUpdate,
            (
                stand_down.before(LampAdmission).run_if(not(v2_active)),
                local_shadows
                    .run_if(v2_active)
                    .after(budget_shadows)
                    .after(LampAdmission)
                    .after(SimulationLightSystems::CheckLightVisibility)
                    .after(GpuBatchedLightVisibility)
                    .after(list_gpu_culled_casters)
                    .after(StaticCastersReport)
                    .before(VisibilitySystems::MarkNewlyHiddenEntitiesInvisible),
            ),
        );
}

/// What a caster is to the layers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A GPU instance batch (static).
    Batch,
    /// World geometry.
    Static,
    Dynamic,
    /// Skinned or morphed and dynamic: its key changes every frame.
    Animated,
}

/// One caster of one light.
#[derive(Clone, Copy, Debug)]
struct Caster {
    faces: u8,
    /// Entity, mesh, bounds and light-relative transform (1 mm).
    key: u64,
    kind: Kind,
    /// A CPU-culled mesh: marked view-visible when listed, so it is extracted.
    extract: bool,
}

impl Caster {
    fn is_static(&self) -> bool {
        matches!(self.kind, Kind::Batch | Kind::Static)
    }
}

/// What a light's lists are built from: a change rescans.
#[derive(Clone, Debug, PartialEq)]
struct ViewKey {
    reach: u32,
    near: u32,
    layers: RenderLayers,
}

/// On a [`BudgetedShadow`] point light with a [`LampFixture`]: the parts of that fixture that
/// enclose the light (its flame, glass, shade), each with its subtree. With the fixture out of its
/// shadow (`shadow.lamp.fixture_out`, `shadow.lamp.bias.texel`) only these are left out and the
/// rest of the fixture (holder, bracket, chain) casts (BG-119; UE "Ray End Bias ... a lamp's
/// enclosure mesh", Godot `Light3D.shadow_caster_mask`: a per-light exclusion). How the parts were
/// found is the game's business.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct LampEnclosure(pub Vec<Entity>);

struct Light {
    /// Where it last moved to, moved along with floating-origin shifts.
    anchor: Vec3A,
    /// This frame's render-space position.
    pos: Vec3A,
    /// Times it moved: its pose.
    moves: u64,
    view: ViewKey,
    /// Roots of the subtrees left out of its shadow: its [`LampEnclosure`] or [`LampFixture`].
    out: Vec<Entity>,
    reach: f32,
    frusta: CubemapFrusta,
    face_tan: f32,
    casters: EntityHashMap<Caster>,
    /// Per face: bumped by every `StaticCastersChanged` box that meets it.
    batch_gen: [u64; FACES],
    tile_px: Option<u16>,
    rescan: bool,
    /// Since when it has waited for its first complete shadow (frames, time); `None` once ready.
    waiting: Option<(u64, std::time::Instant)>,
}

impl Light {
    fn new(pos: Vec3A, view: ViewKey, reach: f32, frame: u64) -> Self {
        Self {
            anchor: pos,
            pos,
            moves: 0,
            view,
            out: Vec::new(),
            reach,
            frusta: CubemapFrusta::default(),
            face_tan: 1.0,
            casters: EntityHashMap::default(),
            batch_gen: [0; FACES],
            tile_px: None,
            rescan: true,
            waiting: Some((frame, std::time::Instant::now())),
        }
    }
}

/// The active cameras, as the tiers and the face test see them.
struct Views {
    viewers: Vec<Viewer>,
    frusta: Vec<Frustum>,
    view_frusta: Vec<ViewFrustum>,
    margin_deg: f32,
}

impl Views {
    fn new(cameras: &CameraQuery, face_cull: Option<&PointShadowFaceCull>) -> Self {
        let mut viewers = Vec::new();
        let mut frusta = Vec::new();
        for (camera, at, frustum) in cameras {
            if camera.is_active {
                viewers.push(Viewer::new(camera, at));
                frusta.extend(frustum.copied());
            }
        }
        let view_frusta = frusta.iter().map(|f| f.0).collect();
        let margin_deg = face_cull.map_or(PointShadowFaceCull::default().margin_deg, |c| c.margin_deg);
        Self { viewers, frusta, view_frusta, margin_deg }
    }

    /// The faces of a light at `pos` a camera may see (none when its sphere is out of view).
    fn seen(&self, pos: Vec3A, reach: f32) -> u8 {
        let sphere = Sphere { center: pos, radius: reach };
        if !self.frusta.is_empty() && !self.frusta.iter().any(|f| f.intersects_sphere(&sphere, true)) {
            0
        } else if self.view_frusta.is_empty() {
            ALL_FACES
        } else {
            point_shadow_faces_seen(Vec3::from(pos), reach, self.margin_deg, &self.view_frusta)
        }
    }
}

type CameraQuery<'w, 's> = Query<'w, 's, (&'static Camera, &'static GlobalTransform, Option<&'static Frustum>), sf_view_bevy::GameView>;

#[derive(Resource, Default)]
struct HostState {
    core: Option<LocalShadows>,
    lights: EntityHashMap<Light>,
    origin: OriginShifts,
    /// Caster bounds by cell: a moving light rescans only its neighbourhood.
    grid: CasterGrid,
    frames: u64,
    scans: u64,
}

type MeshData<'a> = (
    &'a GlobalTransform,
    Option<&'a Aabb>,
    &'a InheritedVisibility,
    Option<&'a RenderLayers>,
    (Has<NoFrustumCulling>, Has<NoCpuCulling>, Has<SkinnedMesh>, Has<MeshMorphWeights>),
    Option<&'a VisibilityRange>,
    &'a Mesh3d,
);
type IsCaster = (With<Mesh3d>, Without<NotShadowCaster>, Without<NotLampShadowCaster>, Without<PointLight>);
type IsBatch = (With<GpuBatchedMesh3d>, Without<Mesh3d>, Without<NotShadowCaster>, Without<NotLampShadowCaster>, Without<NoCpuCulling>);
type BatchData<'a> = (Entity, Ref<'a, InheritedVisibility>, Option<&'a RenderLayers>, Has<IndexedCasterBatch>);
type TurnedShadowless = (With<Mesh3d>, Or<(Added<NotShadowCaster>, Added<NotLampShadowCaster>)>);
type CasterChanged =
    Or<(Changed<GlobalTransform>, Changed<Aabb>, Changed<InheritedVisibility>, Changed<RenderLayers>, Changed<Mesh3d>)>;

/// The world's shadow casters.
#[derive(SystemParam)]
struct Scene<'w, 's> {
    meshes: Query<'w, 's, (Entity, MeshData<'static>), IsCaster>,
    batches: Query<'w, 's, BatchData<'static>, IsBatch>,
    parents: Query<'w, 's, &'static ChildOf>,
    marks: Query<'w, 's, &'static LampShadowMobility>,
    fixtures: Query<'w, 's, &'static LampFixture>,
    enclosures: Query<'w, 's, &'static LampEnclosure>,
    index: Option<Res<'w, BatchedStaticCasters>>,
    origin: Option<Res<'w, WorldOrigin>>,
}

impl Scene<'_, '_> {
    /// Whether `entity` is one of `out` or under one (F8, BG-119).
    fn in_fixture(&self, entity: Entity, out: &[Entity]) -> bool {
        !out.is_empty() && self.ancestry(entity).any(|e| out.contains(&e))
    }

    /// What `light` leaves out of its own shadow: its enclosure, else its whole fixture (F8, BG-119).
    fn left_out(&self, light: Entity) -> &[Entity] {
        match (self.enclosures.get(light), self.fixtures.get(light)) {
            (Ok(enclosure), Ok(_)) => &enclosure.0,
            (_, Ok(fixture)) => std::slice::from_ref(&fixture.0),
            _ => &[],
        }
    }

    fn ancestry(&self, entity: Entity) -> impl Iterator<Item = Entity> + '_ {
        std::iter::successors(Some(entity), |e| self.parents.get(*e).ok().map(ChildOf::parent)).take(MARK_DEPTH)
    }

    /// World geometry: `NoCpuCulling`, or the nearest mark says static (placed still).
    fn is_static(&self, entity: Entity, no_cpu_culling: bool) -> bool {
        no_cpu_culling
            || self.ancestry(entity).find_map(|e| match self.marks.get(e) {
                Ok(LampShadowMobility::Static | LampShadowMobility::AnimatedStatic) => Some(true),
                Ok(LampShadowMobility::Movable) => Some(false),
                Ok(LampShadowMobility::Auto) | Err(_) => None,
            }) == Some(true)
    }

    /// The faces of `light` an [`IndexedCasterBatch`] instance meets (F4); every face without
    /// the index.
    fn indexed_faces(&self, light: &Light) -> u8 {
        let Some(index) = self.index.as_deref() else { return ALL_FACES };
        let (worldspace, cell) = self.origin.as_deref().map_or((None, IVec3::ZERO), |o| (o.worldspace.as_ref(), o.cell));
        let pos = Vec3::from(light.pos);
        let mut faces = 0u8;
        for (center, radius) in index.spheres_near(worldspace, cell, pos, light.reach) {
            faces |= sphere_faces(center - pos, radius, light.reach, light.face_tan);
            if faces == ALL_FACES {
                break;
            }
        }
        faces
    }

    /// `entity` as a caster of `light`, or `None` (not a caster, hidden, other layers, out of
    /// reach, part of its fixture).
    fn caster(&self, entity: Entity, light: &Light) -> Option<Caster> {
        let (_, (transform, aabb, shown, layers, (unculled, no_cpu, skinned, morphed), range, mesh)) =
            self.meshes.get(entity).ok()?;
        if !shown.get() || !light.view.layers.intersects(layers.unwrap_or_default()) || self.in_fixture(entity, &light.out) {
            return None;
        }
        let affine = transform.affine();
        let center = aabb.map_or(affine.translation, |a| affine.transform_point3a(a.center));
        if let Some(range) = range {
            let at = if range.use_aabb { center } else { affine.translation };
            if !range.is_visible_at_all((at - light.pos).length()) {
                return None;
            }
        }
        let sphere = Sphere { center: light.pos, radius: light.reach };
        let faces = if unculled { ALL_FACES } else { caster_faces(&sphere, &light.frusta, aabb, transform) };
        if faces == 0 {
            return None;
        }
        let is_static = self.is_static(entity, no_cpu);
        let mut rel = affine;
        rel.translation -= light.anchor;
        let mut mesh_hash = DefaultHasher::new();
        mesh.0.id().hash(&mut mesh_hash);
        let mut key = mix(entity.to_bits(), mesh_hash.finish());
        key = rel.to_cols_array().iter().fold(key, |k, v| mix(k, quantise(*v)));
        if let Some(a) = aabb {
            key = a.center.to_array().into_iter().chain(a.half_extents.to_array()).fold(key, |k, v| mix(k, quantise(v)));
        }
        let kind = match (is_static, skinned || morphed) {
            (true, _) => Kind::Static,
            (false, true) => Kind::Animated,
            (false, false) => Kind::Dynamic,
        };
        Some(Caster { faces, key, kind, extract: !no_cpu })
    }
}

fn batch_caster(entity: Entity, faces: u8) -> Caster {
    Caster { faces, key: mix(entity.to_bits(), BATCH_TAG), kind: Kind::Batch, extract: false }
}

/// A value at 1 mm (positions) or 1e-3 (basis vectors), as hash input.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn quantise(v: f32) -> u64 {
    (v * KEY_STEPS_PER_M).round() as i64 as u64
}

/// A mesh's world bounding sphere (`radius` infinite: no bounds, or never culled).
fn bounds(transform: &GlobalTransform, aabb: Option<&Aabb>, unculled: bool) -> (Vec3A, f32) {
    let affine = transform.affine();
    let center = aabb.map_or(affine.translation, |a| affine.transform_point3a(a.center));
    let radius = match aabb {
        Some(a) if !unculled => {
            let m = affine.matrix3;
            a.half_extents.length() * m.x_axis.length_squared().max(m.y_axis.length_squared()).max(m.z_axis.length_squared()).sqrt()
        }
        _ => f32::INFINITY,
    };
    (center, radius)
}

/// Sphere pre-rejection: `(center, radius)` can't meet `light`.
fn out_of_reach(light: &Light, (center, radius): (Vec3A, f32)) -> bool {
    radius.is_finite() && (center - light.pos).length_squared() > (light.reach + radius).powi(2)
}

type LightItem<'a> = (
    Entity,
    &'a PointLight,
    &'a GlobalTransform,
    &'a BudgetedShadow,
    Option<&'a RenderLayers>,
    Option<&'a ShadowReach>,
    Option<&'a ShadowSlot>,
    Has<CarriedLight>,
    Option<&'a mut AtlasPointShadowMap>,
    &'a mut CubemapVisibleEntities,
    Option<&'a mut ShadowMapCached>,
);

/// Caster changes since last frame.
#[derive(SystemParam)]
struct Changes<'w, 's> {
    changed: Query<'w, 's, Entity, (IsCaster, CasterChanged)>,
    removed: RemovedComponents<'w, 's, Mesh3d>,
    removed_batches: RemovedComponents<'w, 's, GpuBatchedMesh3d>,
    recast: RemovedComponents<'w, 's, NotShadowCaster>,
    shadowless: Query<'w, 's, Entity, TurnedShadowless>,
    boxes: MessageReader<'w, 's, StaticCastersChanged>,
    /// A mark changed after spawn (an item woke or slept): its meshes are re-classed.
    marks: Query<'w, 's, (Entity, Ref<'static, LampShadowMobility>)>,
    children: Query<'w, 's, &'static Children>,
}

/// Render-world feedback and the frame's inputs from the rest of the app.
#[derive(SystemParam)]
struct Inputs<'w, 's> {
    settings: Res<'w, LocalShadowsSettings>,
    atlas: Res<'w, LampShadowAtlas>,
    warmup: Option<Res<'w, LampCaptureWarmup>>,
    feedback: Option<Res<'w, PointShadowAtlasFeedback>>,
    reports: Option<ResMut<'w, LampShadowAtlasReports>>,
    face_cull: Option<Res<'w, PointShadowFaceCull>>,
    counters: Option<Res<'w, DiagCounters>>,
    budget: Option<Res<'w, crate::shadow_budget::PointShadowBudgetStats>>,
    grids: Query<'w, 's, (Entity, &'static Grid)>,
    cameras: CameraQuery<'w, 's>,
}

/// The frame: feedback, holders, casters, keys, the plan, the components.
#[allow(clippy::needless_pass_by_value)]
fn local_shadows(
    mut commands: Commands,
    mut inputs: Inputs,
    (mut state, mut gauges): (ResMut<HostState>, ResMut<LocalShadowsStats>),
    mut lights: Query<LightItem>,
    scene: Scene,
    mut changes: Changes,
    mut visibility: Query<&mut ViewVisibility>,
) {
    let state = &mut *state;
    let cfg = inputs.atlas.config;
    let sizes = AtlasSizes {
        static_px: cfg.clamped_static_size(),
        live_px: cfg.clamped_live_size(),
        min_tile: MIN_TILE_PX,
        max_tile: cfg.max_tile(),
    };
    let core = state.core.get_or_insert_with(|| {
        log::info!("local shadows v2: on (static atlas {} px, live atlas {} px)", sizes.static_px, sizes.live_px);
        LocalShadows::new(sizes)
    });
    core.configure(sizes);
    core.set_fit(inputs.settings.fit);
    state.frames += 1;
    state.origin.update(inputs.grids.iter());

    // Render-world reports of earlier plans.
    let host_reports = inputs.reports.as_deref_mut().map(|r| std::mem::take(&mut r.0)).unwrap_or_default();
    for (entity, report) in inputs.feedback.as_deref().map(PointShadowAtlasFeedback::drain).unwrap_or_default().into_iter().chain(host_reports) {
        if report.lost {
            core.lost();
        }
        core.report(LightId(entity.to_bits()), report.plan, report.confirmed, report.confirmed_live);
    }

    let views = Views::new(&inputs.cameras, inputs.face_cull.as_deref());
    let fov_y = guard_band_fov_y(u32::from(MIN_TILE_PX), cfg.guard_texels);

    let mut held = EntityHashSet::default();
    let mut light_inputs = Vec::new();
    for (entity, light, at, prio, layers, reach, slot, carried, map, ..) in &lights {
        if !slot.is_some_and(|s| s.held) {
            if state.lights.remove(&entity).is_some() || map.is_some() {
                commands.entity(entity).try_remove::<(AtlasPointShadowMap, ShadowMapCached)>();
            }
            continue;
        }
        held.insert(entity);
        let pos = at.translation_vec3a();
        let reach = shadowed_reach(light, reach);
        let out: &[Entity] = if cfg.fixture_out() { scene.left_out(entity) } else { &[] };
        let view = ViewKey { reach: reach.to_bits(), near: light.shadow_map_near_z.to_bits(), layers: layers.cloned().unwrap_or_default() };
        let shift = state.origin.of(entity, &scene.parents);
        let h = state.lights.entry(entity).or_insert_with(|| Light::new(pos, view.clone(), reach, state.frames));
        h.anchor += shift;
        let moved = (pos - h.anchor).length() > STILL_M;
        if moved {
            h.anchor = pos;
            h.moves += 1;
        }
        h.rescan |= moved || h.view != view;
        h.view = view;
        if h.out != out {
            h.out = out.to_vec();
            h.rescan = true;
        }
        h.pos = pos;
        h.reach = reach;
        h.frusta = cube_frusta_fov(at, light.shadow_map_near_z, reach, fov_y);
        h.face_tan = (fov_y * 0.5).tan();
        let tier = tier_input(&views.viewers, pos, reach);
        if tier.distance_m.is_finite() || h.tile_px.is_none() {
            h.tile_px = Some(pick_tile_size(tier, prio.priority, h.tile_px, f32::INFINITY, &cfg));
        }
        light_inputs.push((entity, carried || moved, slot.map_or(0.0, |s| s.importance), views.seen(pos, reach)));
    }
    state.lights.retain(|e, _| held.contains(e));

    state.scans += update_casters(&mut state.lights, &mut state.grid, &scene, &mut changes);

    let frame = state.frames;
    let mut cfg_inputs: Vec<LightInput> = Vec::with_capacity(light_inputs.len());
    for &(entity, moving, importance, seen) in &light_inputs {
        let h = &state.lights[&entity];
        let pose = mix(mix(h.moves, u64::from(h.view.reach)), u64::from(h.view.near));
        cfg_inputs.push(LightInput {
            id: LightId(entity.to_bits()),
            pose,
            moving,
            importance,
            tile_px: h.tile_px.unwrap_or(MIN_TILE_PX),
            faces: face_inputs(h, frame, seen),
        });
    }
    let budget = if inputs.warmup.is_some_and(|w| w.0) {
        None
    } else {
        Some(policy::DrawBudget { casters: inputs.settings.draws_per_frame, faces: inputs.settings.static_faces_per_frame })
    };
    let core = state.core.as_mut().expect("created above");
    let plans = core.plan(&cfg_inputs, budget);
    log_ready(&mut state.lights, &plans, frame);
    write_plans(&mut commands, &plans, core.frame(), &state.lights, &mut lights, &mut visibility);

    *gauges = LocalShadowsStats {
        frame: core.stats(),
        casters: state.lights.values().map(|h| u32::try_from(h.casters.len()).unwrap_or(u32::MAX)).sum(),
        scans: state.scans,
        budget: inputs.budget.as_deref().copied().unwrap_or_default(),
    };
    if let Some(counters) = inputs.counters.as_deref() {
        publish(counters, &gauges);
    }
    if frame.is_multiple_of(LOG_EVERY_FRAMES) {
        log_frame(&gauges);
    }
}

/// One debug line per lamp when its first shadow is complete: how long it waited since it got its
/// slot (BG-228).
fn log_ready(lights: &mut EntityHashMap<Light>, plans: &[(LightId, LightPlan)], frame: u64) {
    for (id, _) in plans.iter().filter(|(_, plan)| plan.ready) {
        if let Some((since, at)) = lights.get_mut(&Entity::from_bits(id.0)).and_then(|h| h.waiting.take()) {
            log::debug!("local shadows: lamp {} ready after {} frames, {:.0} ms", id.0, frame - since, at.elapsed().as_secs_f32() * 1000.0);
        }
    }
}

/// Each planned light's component, readiness and drawn faces' lists.
fn write_plans(
    commands: &mut Commands,
    plans: &[(LightId, LightPlan)],
    plan_no: u64,
    hosts: &EntityHashMap<Light>,
    lights: &mut Query<LightItem>,
    visibility: &mut Query<&mut ViewVisibility>,
) {
    for (id, plan) in plans {
        let entity = Entity::from_bits(id.0);
        let (Some(h), Ok((.., map, mut lists, cached))) = (hosts.get(&entity), lights.get_mut(entity)) else { continue };
        write_lists(h, plan, &mut lists, visibility);
        let next = atlas_map(plan, plan_no);
        let ready = ShadowMapCached { ready: plan.ready };
        if let (Some(mut map), Some(mut cached)) = (map, cached) {
            if next.draw_faces != 0 || !map.same_state(&next) {
                *map = next;
            }
            cached.set_if_neq(ready);
        } else {
            // A new holder: inserted with this frame's plan (extracted as fresh).
            commands.entity(entity).try_insert((next, ready));
        }
    }
}

/// Keeps the caster grid current, rescans the lights that need it (each over the grid cells of
/// its reach), then applies the frame's caster changes to the others. Returns the lights scanned.
fn update_casters(lights: &mut EntityHashMap<Light>, grid: &mut CasterGrid, scene: &Scene, changes: &mut Changes) -> u64 {
    let removed: EntityHashSet = changes.removed.read().chain(changes.removed_batches.read()).chain(changes.shadowless.iter()).collect();
    let boxes: Vec<Aabb> = changes.boxes.read().map(|c| Aabb::from_min_max(c.min, c.max)).collect();
    let remarked = changes.marks.iter().filter(|(_, m)| m.is_changed() && !m.is_added()).map(|(e, _)| e);
    let remarked: Vec<Entity> = remarked.flat_map(|e| std::iter::once(e).chain(changes.children.iter_descendants(e))).collect();
    let touched: Vec<(Entity, Option<(Vec3A, f32)>)> = changes
        .changed
        .iter()
        .chain(changes.recast.read())
        .chain(remarked.into_iter().filter(|e| scene.meshes.contains(*e)))
        .map(|e| (e, scene.meshes.get(e).ok().map(|(_, (t, a, _, _, (u, ..), ..))| bounds(t, a, u))))
        .collect();

    // The grid: every caster once, then only the frame's changes.
    if grid.built() {
        for e in &removed {
            grid.remove(*e);
        }
        for &(e, b) in &touched {
            match b {
                Some(b) => grid.file(e, b),
                None => grid.remove(e),
            }
        }
    } else {
        for (entity, (transform, aabb, _, _, (unculled, ..), ..)) in &scene.meshes {
            grid.file(entity, bounds(transform, aabb, unculled));
        }
        grid.mark_built();
    }

    let mut scanned = 0;
    for h in lights.values_mut().filter(|h| h.rescan) {
        h.casters.clear();
        scanned += 1;
        // The grid's neighbourhood of its reach, or every mesh when the reach spans too many cells.
        let near: Vec<Entity> = match grid.near(h.pos, h.reach) {
            Some(near) => near.into_iter().collect(),
            None => scene.meshes.iter().map(|(e, _)| e).collect(),
        };
        for entity in near {
            let Ok((_, (transform, aabb, shown, _, (unculled, ..), ..))) = scene.meshes.get(entity) else { continue };
            if shown.get()
                && !out_of_reach(h, bounds(transform, aabb, unculled))
                && let Some(c) = scene.caster(entity, h)
            {
                h.casters.insert(entity, c);
            }
        }
        for (entity, shown, layers, listed) in &scene.batches {
            if shown.get() && h.view.layers.intersects(layers.unwrap_or_default()) {
                let faces = if listed { scene.indexed_faces(h) } else { ALL_FACES };
                h.casters.insert(entity, batch_caster(entity, faces));
            }
        }
    }

    for h in lights.values_mut() {
        if std::mem::take(&mut h.rescan) {
            continue;
        }
        for e in &removed {
            h.casters.remove(e);
        }
        for &(e, b) in &touched {
            let near = b.is_some_and(|b| !out_of_reach(h, b));
            match if near { scene.caster(e, h) } else { None } {
                Some(c) => h.casters.insert(e, c),
                None => h.casters.remove(&e),
            };
        }
        let sphere = Sphere { center: h.pos, radius: h.reach };
        let met = boxes.iter().fold(0u8, |m, b| m | caster_faces(&sphere, &h.frusta, Some(b), &GlobalTransform::IDENTITY));
        for f in (0..FACES).filter(|f| met & (1 << f) != 0) {
            h.batch_gen[f] = h.batch_gen[f].wrapping_add(1);
        }
        let mut indexed = None;
        for (entity, shown, layers, listed) in &scene.batches {
            let wanted = shown.get() && h.view.layers.intersects(layers.unwrap_or_default());
            if shown.is_changed() || (listed && met != 0 && wanted) {
                if wanted {
                    let faces = if listed { *indexed.get_or_insert_with(|| scene.indexed_faces(h)) } else { ALL_FACES };
                    h.casters.insert(entity, batch_caster(entity, faces));
                } else {
                    h.casters.remove(&entity);
                }
            }
        }
    }
    scanned
}

/// The core's view of a light's faces this frame.
fn face_inputs(h: &Light, frame: u64, seen: u8) -> [FaceInput; FACES] {
    let mut faces = [FaceInput::default(); FACES];
    let mut batched = 0u8;
    for c in h.casters.values() {
        let key = if c.kind == Kind::Animated { mix(c.key, frame) } else { c.key };
        for (f, face) in faces.iter_mut().enumerate().filter(|(f, _)| c.faces & (1 << *f) != 0) {
            let set: &mut CasterSet = if c.is_static() { &mut face.statics } else { &mut face.dynamics };
            set.hash = set.hash.wrapping_add(key);
            set.count += 1;
            if c.kind == Kind::Batch {
                batched |= 1 << f;
            }
        }
    }
    for (f, face) in faces.iter_mut().enumerate() {
        if batched & (1 << f) != 0 {
            face.statics.hash = mix(face.statics.hash, h.batch_gen[f]);
        }
        face.seen = seen & (1 << f) != 0;
    }
    faces
}

/// The drawn faces' caster lists: statics for a static draw, dynamics over a copy, all for a
/// draw from clear. Listed CPU-culled casters are marked view-visible (extracted off screen).
fn write_lists(h: &Light, plan: &LightPlan, lists: &mut Mut<CubemapVisibleEntities>, visibility: &mut Query<&mut ViewVisibility>) {
    for (f, draw) in plan.draws.iter().enumerate() {
        let wanted = |c: &Caster| match draw {
            Draw::None => false,
            Draw::Static => c.is_static(),
            Draw::DynamicOverStatic => !c.is_static(),
            Draw::DynamicAll => true,
        };
        if *draw == Draw::None {
            continue;
        }
        let mut list: Vec<Entity> = h.casters.iter().filter(|(_, c)| c.faces & (1 << f) != 0 && wanted(c)).map(|(e, _)| *e).collect();
        list.sort_unstable();
        for e in &list {
            if h.casters[e].extract
                && let Ok(mut v) = visibility.get_mut(*e)
            {
                v.set_visible();
            }
        }
        if lists.bypass_change_detection().get(f).entities != list {
            lists.get_mut(f).entities = list;
        }
    }
}

/// The render contract from a plan.
fn atlas_map(plan: &LightPlan, plan_no: u64) -> AtlasPointShadowMap {
    let rects = |r: [Option<AtlasRect>; FACES]| r.map(|r| r.map(AtlasRect::to_array));
    let draw_faces = plan.draw_mask();
    let copies = plan.copy_mask();
    AtlasPointShadowMap {
        static_rects: rects(plan.static_rects),
        draw_static_rects: rects(plan.draw_static_rects),
        live_rects: rects(plan.live_rects),
        view_faces: draw_faces | plan.live_mask(),
        draw_faces,
        draw_to_live: plan.live_draw_mask(),
        blit_from_static: copies,
        // Dynamic casters only (batches are static): one pass over the Live Atlas.
        mover_only_faces: copies,
        plan: plan_no,
    }
}

/// v2 went off (or the atlas did): every holder back to the v1 path, the gauges zeroed once.
fn stand_down(
    mut commands: Commands,
    mut state: ResMut<HostState>,
    mut gauges: ResMut<LocalShadowsStats>,
    counters: Option<Res<DiagCounters>>,
) {
    if state.core.is_none() && state.lights.is_empty() {
        return;
    }
    for entity in state.lights.keys() {
        commands.entity(*entity).try_remove::<(AtlasPointShadowMap, ShadowMapCached)>();
    }
    *state = HostState::default();
    *gauges = LocalShadowsStats::default();
    if let Some(counters) = counters.as_deref() {
        publish(counters, &gauges);
    }
    log::info!("local shadows v2: off");
}

fn publish(counters: &DiagCounters, s: &LocalShadowsStats) {
    let f = &s.frame;
    let count = sf_diag_bevy::sf_diag::unit::COUNT;
    for (name, value) in [
        ("lights", f.lights),
        ("ready", f.ready_lights),
        ("static_draws", f.static_draws),
        ("dynamic_draws", f.dynamic_draws),
        ("cost", f.cost),
        ("queued", f.queued),
        ("oldest_wait", f.oldest_wait),
        ("unconfirmed", f.unconfirmed),
        ("downsized", f.downsized),
        ("no_tile", f.no_tile),
        ("casters", s.casters),
        ("candidates", s.budget.candidates),
        ("edge_faded", s.budget.edge_faded),
    ] {
        counters.set_named(&format!("local_shadows/{name}"), count, f64::from(value));
    }
    #[allow(clippy::cast_precision_loss)]
    counters.set_named("local_shadows/scans", count, s.scans as f64);
    counters.set_named("local_shadows/static_fill_pct", "%", f64::from(f.static_fill) * 100.0);
    counters.set_named("local_shadows/live_fill_pct", "%", f64::from(f.live_fill) * 100.0);
}

fn log_frame(s: &LocalShadowsStats) {
    let f = &s.frame;
    log::debug!(
        "local shadows: lights={} ready={} draws static={} dynamic={} cost={} queued={} oldest_wait={} unconfirmed={} downsized={} no_tile={} fill static={:.0}% live={:.0}% casters={} scans={} candidates={} picked={} edge_faded={}",
        f.lights,
        f.ready_lights,
        f.static_draws,
        f.dynamic_draws,
        f.cost,
        f.queued,
        f.oldest_wait,
        f.unconfirmed,
        f.downsized,
        f.no_tile,
        f.static_fill * 100.0,
        f.live_fill * 100.0,
        s.casters,
        s.scans,
        s.budget.candidates,
        s.budget.picked,
        s.budget.edge_faded,
    );
}
