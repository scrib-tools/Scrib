//! Pipeline warm-up W3 (`docs/specs/pipeline-warmup.md` §5.2): the main-world surface of the
//! precache (vendored `bevy_pbr` patch `own, W3`, `bevy_pbr::precache`).
//!
//! A client asks [`Precache::request`] for a set of [`Specimen`]s under a tag ("arrival",
//! "catalog") and polls [`Precache::status`]; the render world specialises each specimen for every
//! known view kind (camera main pass and prepass, directional and perspective shadows) with the same
//! key code as the draw path, so an entity drawn later gets the precached pipeline (a hash hit).
//! Counters (`sf_diag`): `precache/requested`, `/hit`, `/missed` (distinct pipelines the draw path
//! needed that a specimen had / had not predicted, UE's validation set) and `/pending_assets`.
//! Low priority (W4b1-fix, W4b1-throughput): [`Precache::set_limits`] caps the precache pipelines
//! queued or compiling at once, lower while a draw-path pipeline is queued or compiling
//! (`compile_pool::precache_limit`; held-back specimens count as queued), counters
//! `precache/throttled`, `/outstanding`, `/draw_waiting` and `/limit` (the cap applied).
//! Each draw pipeline the precache missed is logged once ("precache missed: ...").
//! W4 builds the catalog and wires the status into the reveal gate. W4b3: background tags
//! ([`Precache::set_background`], the catalog) are admitted after every other tag (the reveal's
//! resident set) and paused while a reveal drains its last compiles ([`Precache::pause_background`]).

use std::sync::{Arc, Mutex, MutexGuard};

use bevy_app::{App, Plugin};
use bevy_asset::{Asset, Handle};
use bevy_camera::visibility::VisibilityRange;
use bevy_ecs::prelude::*;
use bevy_mesh::Mesh;
use bevy_pbr::Lightmap;
use bevy_render::{
    ExtractSchedule, Render, RenderApp, RenderSystems,
    render_resource::{CachedPipelineState, PipelineCache},
};
use bevy_shader::ShaderCacheError;
use sf_diag_bevy::DiagCounters;

pub use bevy_pbr::precache::{
    EntityKeyFlags as SpecimenFlags, PREPASS_VIEW_BITS, PipelinePrecache, PlannedView, PrecacheLimit, PrecacheResolved, PrecacheStats, PrecacheWaiting, Specimen,
    ViewLooks, ViewPipelineId, ViewPipelinePlan,
};

/// Where one specimen (or one pipeline) stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Progress {
    /// Its mesh or material is not prepared in the render world yet.
    PendingAssets,
    /// Waiting for a camera view, or a pipeline is queued (or waits for a shader to load).
    Queued,
    /// A pipeline is compiling.
    Compiling,
    /// Every pipeline is ready.
    Ready,
    /// A specialisation or a pipeline failed.
    Failed,
}

/// The counts of one tag's specimens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PrecacheStatus {
    pub pending_assets: u32,
    pub queued: u32,
    pub compiling: u32,
    pub ready: u32,
    pub failed: u32,
}

impl PrecacheStatus {
    pub fn add(&mut self, progress: Progress) {
        let slot = match progress {
            Progress::PendingAssets => &mut self.pending_assets,
            Progress::Queued => &mut self.queued,
            Progress::Compiling => &mut self.compiling,
            Progress::Ready => &mut self.ready,
            Progress::Failed => &mut self.failed,
        };
        *slot += 1;
    }

    #[must_use]
    pub fn total(&self) -> u32 {
        self.pending_assets + self.queued + self.compiling + self.ready + self.failed
    }

    /// Nothing left to wait for (failures included: they never finish).
    #[must_use]
    pub fn is_settled(&self) -> bool {
        self.pending_assets + self.queued + self.compiling == 0
    }
}

/// A pipeline's progress from its cache state. A shader still loading is retried by the cache, so
/// it counts as queued, not failed.
#[must_use]
pub fn pipeline_progress(state: &CachedPipelineState) -> Progress {
    match state {
        CachedPipelineState::Queued
        | CachedPipelineState::Err(ShaderCacheError::ShaderNotLoaded(_) | ShaderCacheError::ShaderImportNotYetAvailable) => {
            Progress::Queued
        }
        CachedPipelineState::Creating(_) => Progress::Compiling,
        CachedPipelineState::Ok(_) => Progress::Ready,
        CachedPipelineState::Err(_) => Progress::Failed,
    }
}

/// A resolved specimen's progress: failed if any specialisation or pipeline failed, else its least
/// advanced pipeline (none: ready).
#[must_use]
pub fn specimen_progress(pipelines: impl IntoIterator<Item = Progress>, errors: u32) -> Progress {
    let mut worst = Progress::Ready;
    let mut failed = errors > 0;
    for p in pipelines {
        if p == Progress::Failed {
            failed = true;
        } else {
            worst = worst.min(p);
        }
    }
    if failed { Progress::Failed } else { worst }
}

/// The status of every tag: waiting specimens (assets or a camera view) then resolved ones, rated
/// with `pipeline` (the render world passes the pipeline cache's states).
#[must_use]
pub fn tag_status(
    tags: usize,
    waiting: &[PrecacheWaiting],
    resolved: &[PrecacheResolved],
    pipeline: impl FnMut(bevy_render::render_resource::CachedRenderPipelineId) -> Progress,
) -> Vec<PrecacheStatus> {
    tag_report(tags, waiting, resolved, |_| false, pipeline).0
}

/// A specimen not settled yet (pending assets, queued or compiling) and its tag, as the render
/// world last reported it (BG-223: the shown set counts only the ones something still draws).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PendingSpecimen {
    pub tag: u32,
    pub specimen: Specimen,
    pub progress: Progress,
}

/// [`tag_status`] plus every unsettled specimen of the tags `listed` accepts (in queue order:
/// waiting, then resolved).
#[must_use]
pub fn tag_report(
    tags: usize,
    waiting: &[PrecacheWaiting],
    resolved: &[PrecacheResolved],
    listed: impl Fn(u32) -> bool,
    mut pipeline: impl FnMut(bevy_render::render_resource::CachedRenderPipelineId) -> Progress,
) -> (Vec<PrecacheStatus>, Vec<PendingSpecimen>) {
    let mut status = vec![PrecacheStatus::default(); tags];
    let mut pending = Vec::new();
    let mut add = |tag: u32, specimen: Specimen, progress: Progress| {
        let Some(s) = status.get_mut(tag as usize) else { return };
        s.add(progress);
        if progress < Progress::Ready && listed(tag) {
            pending.push(PendingSpecimen { tag, specimen, progress });
        }
    };
    for w in waiting {
        add(w.tag, w.specimen, if w.assets_ready { Progress::Queued } else { Progress::PendingAssets });
    }
    for r in resolved {
        add(r.tag, r.specimen, specimen_progress(r.pipelines.iter().map(|&id| pipeline(id)), r.errors));
    }
    (status, pending)
}

/// Where the view pipelines planned ahead of their views stand (BG-233: the sky, clouds and fog
/// passes of a look no camera shows yet; `bevy_pbr::precache::ViewPipelinePlan`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ViewPipelineStatus {
    /// Pipelines planned, every source.
    pub planned: u32,
    /// Queued or compiling.
    pub pending: u32,
    /// Failed (never finish; logged by the pipeline cache).
    pub failed: u32,
    /// Pipelines per source, in the order the sources first noted one.
    pub sources: Vec<(&'static str, u32)>,
}

impl ViewPipelineStatus {
    /// The status of `pipelines` (source, id), rated with `progress`.
    #[must_use]
    pub fn of(pipelines: &[(&'static str, ViewPipelineId)], mut progress: impl FnMut(ViewPipelineId) -> Progress) -> Self {
        let mut out = Self::default();
        for &(source, id) in pipelines {
            out.planned += 1;
            match progress(id) {
                Progress::Ready => {}
                Progress::Failed => out.failed += 1,
                _ => out.pending += 1,
            }
            match out.sources.iter_mut().find(|(s, _)| *s == source) {
                Some((_, n)) => *n += 1,
                None => out.sources.push((source, 1)),
            }
        }
        out
    }

    /// `atmosphere 2, clouds 8, ...`.
    #[must_use]
    pub fn sources_text(&self) -> String {
        self.sources.iter().map(|(s, n)| format!("{s} {n}")).collect::<Vec<_>>().join(", ")
    }
}

/// The entity-level key bits of an entity with these components (what the draw path would read).
/// `previous_skin` / `previous_morph`: skinned / morphed (the precache also covers the first frame,
/// before the previous-frame data exists).
#[must_use]
pub fn specimen_flags(
    shadow_caster: bool,
    visibility_range: Option<&VisibilityRange>,
    lightmap: Option<&Lightmap>,
    previous_skin: bool,
    previous_morph: bool,
) -> SpecimenFlags {
    let mut flags = SpecimenFlags::empty();
    flags.set(SpecimenFlags::SHADOW_CASTER, shadow_caster);
    flags.set(SpecimenFlags::VISIBILITY_RANGE_DITHER, visibility_range.is_some_and(|r| !r.is_abrupt()));
    if let Some(lightmap) = lightmap {
        flags |= SpecimenFlags::LIGHTMAPPED;
        flags.set(SpecimenFlags::LIGHTMAP_BICUBIC_SAMPLING, lightmap.bicubic_sampling);
    }
    flags.set(SpecimenFlags::HAS_PREVIOUS_SKIN, previous_skin);
    flags.set(SpecimenFlags::HAS_PREVIOUS_MORPH, previous_morph);
    flags
}

/// A specimen of `mesh` drawn with `material` (a `MaterialPlugin` material).
#[must_use]
pub fn specimen<M: Asset>(mesh: &Handle<Mesh>, material: &Handle<M>, flags: SpecimenFlags) -> Specimen {
    Specimen { mesh: mesh.id(), material: material.id().untyped(), flags }
}

#[derive(Default)]
struct Shared {
    tags: Vec<String>,
    inbox: Vec<(u32, Specimen)>,
    releases: Vec<u32>,
    status: Vec<PrecacheStatus>,
    /// Specimens per tag sent to the render world since its last status report (W4b1: without
    /// them a tag read between the extract and the report would look settled).
    in_flight: Vec<u32>,
    /// The render-world limit on precache pipelines queued or compiling (W4b1-fix, W4b1-throughput).
    limit: Option<PrecacheLimit>,
    /// Background tags (W4b3): admitted after every other tag's specimens.
    background: Vec<u32>,
    /// Background tags admit nothing new (W4b3: a reveal drains them).
    background_paused: bool,
    /// The unsettled specimens of every foreground tag, as last reported (BG-223).
    pending: Vec<PendingSpecimen>,
    /// The view looks every camera key is planned in (BG-224), until the render world takes them.
    looks: Option<ViewLooks>,
    /// Distinct pipelines the render world has submitted, as last reported.
    planned: u32,
    /// How many view looks were registered (for the log).
    look_count: usize,
    /// Plan the view pipelines of every camera target (BG-233), sent to the render world each frame.
    plan_views: bool,
    /// The planned view pipelines, as last reported.
    views: ViewPipelineStatus,
    /// The app has no render world: nothing asked for is ever compiled.
    unrendered: bool,
    /// What the live camera views' keys come to, as last reported.
    view_base: Option<u64>,
}

/// The precache, main world (added by [`PrecachePlugin`]). Cheap to clone (shared with the render
/// world).
#[derive(Resource, Clone, Default)]
pub struct Precache(Arc<Mutex<Shared>>);

impl Precache {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn tag_id(shared: &mut Shared, tag: &str) -> u32 {
        let index = shared.tags.iter().position(|t| t == tag).unwrap_or_else(|| {
            shared.tags.push(tag.to_owned());
            shared.tags.len() - 1
        });
        u32::try_from(index).unwrap_or(u32::MAX)
    }

    /// Queues `specimens` under `tag`; returns how many. A tag may be requested again (adds).
    pub fn request(&self, specimens: impl IntoIterator<Item = Specimen>, tag: &str) -> usize {
        let mut shared = self.lock();
        let id = Self::tag_id(&mut shared, tag);
        let before = shared.inbox.len();
        shared.inbox.extend(specimens.into_iter().map(|s| (id, s)));
        shared.inbox.len() - before
    }

    /// The app has a render world that takes the requests. Without one a reveal would wait for what it asked until its cap
    /// ([`crate::RevealGate::max_secs`]), at every load and every door: the shown set is not requested then (BG-539).
    #[must_use]
    pub fn is_rendered(&self) -> bool {
        !self.lock().unrendered
    }

    /// Where `tag`'s specimens stand (as of the last rendered frame; ones not yet sent to the render
    /// world count as queued).
    #[must_use]
    pub fn status(&self, tag: &str) -> PrecacheStatus {
        let shared = self.lock();
        let Some(id) = shared.tags.iter().position(|t| t == tag) else { return PrecacheStatus::default() };
        let mut status = shared.status.get(id).copied().unwrap_or_default();
        let unsent = shared.inbox.iter().filter(|(t, _)| *t as usize == id).count();
        status.queued += u32::try_from(unsent).unwrap_or(u32::MAX) + shared.in_flight.get(id).copied().unwrap_or(0);
        status
    }

    /// `tag`'s specimens sent to the render world and not reported on yet, or not sent yet (they
    /// count as queued in [`Self::status`]).
    #[must_use]
    pub fn unreported(&self, tag: &str) -> u32 {
        let shared = self.lock();
        let Some(id) = shared.tags.iter().position(|t| t == tag) else { return 0 };
        let unsent = shared.inbox.iter().filter(|(t, _)| *t as usize == id).count();
        u32::try_from(unsent).unwrap_or(u32::MAX) + shared.in_flight.get(id).copied().unwrap_or(0)
    }

    /// `tag`'s unsettled specimens (pending assets, queued or compiling) as the render world last
    /// reported them, in queue order; background tags are not listed (counts only).
    #[must_use]
    pub fn pending_specimens(&self, tag: &str) -> Vec<(Specimen, Progress)> {
        let shared = self.lock();
        let Some(id) = shared.tags.iter().position(|t| t == tag) else { return Vec::new() };
        shared.pending.iter().filter(|p| p.tag as usize == id).map(|p| (p.specimen, p.progress)).collect()
    }

    /// Forgets `tag`'s specimens (their pipelines stay compiled).
    pub fn release(&self, tag: &str) {
        let mut shared = self.lock();
        if let Some(id) = shared.tags.iter().position(|t| t == tag) {
            if let Some(n) = shared.in_flight.get_mut(id) {
                *n = 0;
            }
            // Until the render world reports again, nothing of the tag is left (not its last status).
            if let Some(s) = shared.status.get_mut(id) {
                *s = PrecacheStatus::default();
            }
            let id = u32::try_from(id).unwrap_or(u32::MAX);
            shared.inbox.retain(|(t, _)| *t != id);
            shared.pending.retain(|p| p.tag != id);
            shared.releases.push(id);
        }
    }

    /// Makes `tag` a background tag (W4b3, UE5's low-priority bundled precache): its specimens are
    /// admitted only after every other tag's ([`PipelinePrecache::set_background`]).
    pub fn set_background(&self, tag: &str) {
        let mut shared = self.lock();
        let id = Self::tag_id(&mut shared, tag);
        if !shared.background.contains(&id) {
            shared.background.push(id);
        }
    }

    /// Whether `tag` is a background tag.
    #[must_use]
    pub fn is_background(&self, tag: &str) -> bool {
        let shared = self.lock();
        shared.tags.iter().position(|t| t == tag).is_some_and(|id| shared.background.contains(&u32::try_from(id).unwrap_or(u32::MAX)))
    }

    /// While paused, background tags admit no new pipeline (W4b3: the reveal gate pauses them once
    /// only compiles are left, so `waiting_pipelines()` drains; unpaused when no reveal holds).
    pub fn pause_background(&self, paused: bool) {
        self.lock().background_paused = paused;
    }

    #[must_use]
    pub fn is_background_paused(&self) -> bool {
        self.lock().background_paused
    }

    /// Precache at low priority (W4b1-throughput): at most `limit.draw_waiting` precache pipelines
    /// queued or compiling at once in the render world while a draw-path pipeline is, `limit.idle`
    /// otherwise (`None`: no limit). Specimens held back count as queued. The compile pool plugin
    /// sets it every frame from the compile threads (`precache_limit`).
    pub fn set_limits(&self, limit: Option<PrecacheLimit>) {
        self.lock().limit = limit;
    }

    /// The same limit whether a draw waits or not ([`Self::set_limits`]).
    pub fn set_limit(&self, limit: Option<usize>) {
        self.set_limits(limit.map(PrecacheLimit::uniform));
    }

    /// Plans every camera key in each of `looks` (BG-224, [`PipelinePrecache::set_view_looks`]):
    /// the view looks gameplay switches between without a settings change (an interior and an
    /// exterior look). Set them before the first request (a game's plugin, at build).
    pub fn set_view_looks(&self, looks: ViewLooks) {
        let mut shared = self.lock();
        shared.look_count = looks.looks.len();
        shared.looks = Some(looks);
    }

    /// How many view looks every camera key is planned in (0: only the live keys).
    #[must_use]
    pub fn view_look_count(&self) -> usize {
        self.lock().look_count
    }

    /// Distinct pipelines the precache has submitted so far, every tag and look (as of the last
    /// rendered frame).
    #[must_use]
    pub fn planned_pipelines(&self) -> u32 {
        self.lock().planned
    }

    /// The live camera views' keys as one number, without what the registered looks plan both ways
    /// ([`PipelinePrecache::view_base`]; `None`: no camera view yet). Specimens settled under another number were
    /// planned for other views (a settings change).
    #[must_use]
    pub fn view_base(&self) -> Option<u64> {
        self.lock().view_base
    }

    pub(crate) fn report_view_base(&self, base: Option<u64>) {
        self.lock().view_base = base;
    }

    /// Plans the view pipelines (sky, clouds, fog volumes: `bevy_pbr::precache::ViewPipelinePlan`)
    /// for every camera target from now on, whether a camera shows their look yet or not (BG-233).
    /// The catalog warm-up turns it on when it starts.
    pub fn plan_view_pipelines(&self) {
        self.lock().plan_views = true;
    }

    /// Whether [`Self::plan_view_pipelines`] was called.
    #[must_use]
    pub fn plans_view_pipelines(&self) -> bool {
        self.lock().plan_views
    }

    /// The planned view pipelines, as the render world last reported them.
    #[must_use]
    pub fn view_pipelines(&self) -> ViewPipelineStatus {
        self.lock().views.clone()
    }

    /// The render world's report on the planned view pipelines.
    pub(crate) fn report_views(&self, status: ViewPipelineStatus) {
        self.lock().views = status;
    }

    /// The limit last set ([`Self::set_limits`]).
    #[must_use]
    pub fn limit(&self) -> Option<PrecacheLimit> {
        self.lock().limit
    }

    /// The new requests and releases, for the render world (they count as queued, in flight, until
    /// the next [`Self::report`]).
    pub(crate) fn take(&self) -> (Vec<(u32, Specimen)>, Vec<u32>) {
        let mut shared = self.lock();
        let inbox = std::mem::take(&mut shared.inbox);
        let releases = std::mem::take(&mut shared.releases);
        let tags = shared.tags.len();
        shared.in_flight.resize(tags, 0);
        for (tag, _) in &inbox {
            if let Some(n) = shared.in_flight.get_mut(*tag as usize) {
                *n += 1;
            }
        }
        (inbox, releases)
    }

    /// The render world's per-tag status, covering everything [`Self::take`] handed it (no
    /// specimen list: [`Self::report_with`]).
    #[cfg(test)]
    pub(crate) fn report(&self, status: Vec<PrecacheStatus>) {
        self.report_with(status, Vec::new());
    }

    /// [`Self::report`] with the foreground tags' unsettled specimens ([`tag_report`]).
    #[cfg(test)]
    pub(crate) fn report_with(&self, status: Vec<PrecacheStatus>, pending: Vec<PendingSpecimen>) {
        self.report_full(status, pending, None);
    }

    /// The status by tag, the foreground tags' unsettled specimens ([`tag_report`]) and the distinct
    /// pipelines submitted so far.
    pub(crate) fn report_full(&self, status: Vec<PrecacheStatus>, pending: Vec<PendingSpecimen>, planned: Option<u32>) {
        let mut shared = self.lock();
        if let Some(planned) = planned {
            shared.planned = planned;
        }
        shared.status = status;
        shared.pending = pending;
        shared.in_flight.iter_mut().for_each(|n| *n = 0);
    }
}

/// The render world's handle on the main-world [`Precache`].
#[derive(Resource, Clone)]
struct PrecacheLink(Precache);

/// Adds [`Precache`] and the render-world queue. `WorldStreamingPlugin` adds it; inert until a
/// request.
#[derive(Default)]
pub struct PrecachePlugin;

impl Plugin for PrecachePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Precache>();
    }

    fn finish(&self, app: &mut App) {
        let precache = app.world().resource::<Precache>().clone();
        let counters = app.world().get_resource::<DiagCounters>().cloned();
        let Some(render) = app.get_sub_app_mut(RenderApp) else {
            precache.lock().unrendered = true;
            return;
        };
        if let Some(counters) = counters
            && !render.world().contains_resource::<DiagCounters>()
        {
            render.insert_resource(counters);
        }
        render
            .insert_resource(PrecacheLink(precache))
            .init_resource::<PipelinePrecache>()
            .init_resource::<ViewPipelinePlan>()
            .add_systems(ExtractSchedule, (take_requests, take_view_plan))
            .add_systems(
                Render,
                (
                    // After the main and shadow draw specialisers (it sees this frame's draws).
                    bevy_pbr::precache::precache_specimens_systems(),
                    // The view pipeline sources queue in `Queue` or later and read the targets a
                    // frame late at worst.
                    bevy_pbr::precache::plan_view_targets.in_set(RenderSystems::Queue),
                    (report_views, report_status).in_set(RenderSystems::Cleanup),
                ),
            );
    }
}

/// Turns the render world's view pipeline plan on once the main world asked (BG-233).
fn take_view_plan(link: Res<PrecacheLink>, mut plan: ResMut<ViewPipelinePlan>) {
    sync_view_plan(&link.0, &mut plan);
}

/// [`take_view_plan`] without the system (tests play the render world with it).
pub(crate) fn sync_view_plan(link: &Precache, plan: &mut ViewPipelinePlan) {
    if !plan.is_active() && link.plans_view_pipelines() {
        plan.set_active(true);
    }
}

/// The planned view pipelines' status back to the main world (BG-233).
fn report_views(link: Res<PrecacheLink>, plan: Res<ViewPipelinePlan>, cache: Res<PipelineCache>) {
    if plan.is_active() {
        link.0.report_views(ViewPipelineStatus::of(plan.pipelines(), |id| pipeline_progress(id.state(&cache))));
    }
}

/// Moves new requests and releases into the render-world queue, and the limit.
fn take_requests(link: Res<PrecacheLink>, mut precache: ResMut<PipelinePrecache>) {
    sync_requests(&link.0, &mut precache);
}

/// [`take_requests`] without the system (tests play the render world with it).
pub(crate) fn sync_requests(link: &Precache, precache: &mut PipelinePrecache) {
    let limit = link.limit();
    if precache.limit() != limit.map(PrecacheLimit::normalized) {
        precache.set_limits(limit);
    }
    let (background, paused, looks) = {
        let mut shared = link.lock();
        (shared.background.clone(), shared.background_paused, shared.looks.take())
    };
    if let Some(looks) = looks {
        precache.set_view_looks(looks);
    }
    for tag in background {
        if !precache.is_background(tag) {
            precache.set_background(tag, true);
        }
    }
    if precache.is_background_paused() != paused {
        precache.pause_background(paused);
    }
    let (inbox, releases) = link.take();
    if inbox.is_empty() && releases.is_empty() {
        return;
    }
    for tag in releases {
        precache.release(tag);
    }
    for (tag, specimen) in inbox {
        precache.request(tag, specimen);
    }
}

/// Per-tag status and the foreground tags' unsettled specimens back to the main world
/// ([`report_status`] without the system; tests play the render world with it).
pub(crate) fn report_tags(
    link: &Precache,
    precache: &PipelinePrecache,
    pipeline: impl FnMut(bevy_render::render_resource::CachedRenderPipelineId) -> Progress,
) {
    let tags = link.lock().tags.len();
    let (per_tag, pending) =
        tag_report(tags, precache.waiting(), precache.resolved(), |tag| !precache.is_background(tag), pipeline);
    link.report_full(per_tag, pending, Some(u32::try_from(precache.planned_pipelines()).unwrap_or(u32::MAX)));
    link.report_view_base(precache.view_base());
}

/// Per-tag status back to the main world, and the counters.
fn report_status(
    link: Res<PrecacheLink>,
    precache: Res<PipelinePrecache>,
    cache: Res<PipelineCache>,
    counters: Option<Res<DiagCounters>>,
    mut last: Local<PrecacheStats>,
) {
    let stats = precache.stats();
    if stats.requested == 0 {
        return;
    }
    report_tags(&link.0, &precache, |id| pipeline_progress(cache.get_render_pipeline_state(id)));
    if let Some(c) = counters {
        let count = sf_diag_bevy::sf_diag::unit::COUNT;
        #[allow(clippy::cast_precision_loss)]
        {
            c.add_named("precache/requested", count, (stats.requested - last.requested) as f64);
            c.add_named("precache/hit", count, (stats.hit - last.hit) as f64);
            c.add_named("precache/missed", count, (stats.missed - last.missed) as f64);
        }
        c.set_named("precache/pending_assets", count, f64::from(stats.pending_assets));
        c.set_named("precache/throttled", count, f64::from(stats.throttled));
        c.set_named("precache/outstanding", count, f64::from(stats.outstanding));
        c.set_named("precache/draw_waiting", count, f64::from(stats.draw_waiting));
        c.set_named("precache/limit", count, f64::from(stats.limit));
    }
    *last = stats;
}
