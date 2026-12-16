//! The texture streamer (textures.md §6, slice S4): floor-first KTX2 residency driven by what is
//! drawn, under a budget and a per-frame upload cap.
//!
//! Ported from `ByroRedux` (MIT, commit `f7da2b3d6bdee6e9ba92615e474e1bbd3f8fbec2`): the stream
//! pool of `byroredux/src/texture_streamer.rs` (`TextureStreamer::step`: land finished reads,
//! start new ones up to the in-flight bound, a read that panics or fails backs off), its wanted
//! pass `compute_wanted` (here over visible mesh entities), and the per-frame flush of
//! `crates/renderer/src/texture_registry/upload.rs` (`flush_pending_promotions`: changes in queue
//! order under the byte and count caps, a new image of the new level range, the shared levels
//! copied on the GPU, only the new levels uploaded; [`crate::stream_gpu`]). The rules are
//! `sf_texture::stream` (the Bevy-free port).
//!
//! Bevy side, ours:
//! - The floor is a load: [`crate::CappedKtx2Loader`] loads a streamable file only down to the
//!   floor (`texture.stream.floor_px`) and records its level table in the [`StreamCatalog`].
//! - A residency change replaces the `Image` asset under its handle with a data-less image of the
//!   new level range (`Assets::insert` → `Modified`); Bevy creates the new texture, the render
//!   world copies and uploads into it in the same frame, and `ImageRebindPlugin<M>` (S2) re-binds
//!   the materials using it the next frame (the old view stays valid until then).
//! - Draws: every visible entity with a `Mesh3d` and a `MeshMaterial3d<M>`, its mesh's texel
//!   density from [`MeshTexelDensity`] (computed when the mesh asset arrives, `ByroRedux` §5.1),
//!   the material's images from `ImageUsers<M>`. Other draw paths add wants through
//!   [`TextureStreamer::want`] in [`TextureStreamSystems::Wanted`].
//! - Budget: `derive_budget` over the declared device size (wgpu reports no live budget), the
//!   process's GPU allocations (`generate_allocator_report`) and the resident texture bytes.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};

use bevy_app::{App, Plugin, PostUpdate};
use bevy_asset::{AssetEvent, AssetEventSystems, AssetId, AssetPath, AssetServer, Assets, RenderAssetUsages};
use bevy_camera::{Camera, Projection};
use bevy_camera::visibility::{ViewVisibility, VisibilitySystems};
use bevy_ecs::message::{MessageCursor, Messages};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_log::{info, warn};
use bevy_mesh::{Indices, Mesh, Mesh3d, VertexAttributeValues};
use bevy_pbr::{Material, MeshMaterial3d};
use bevy_render::render_resource::{Extent3d, TextureFormat, TextureUsages};
use bevy_render::renderer::RenderDevice;
use bevy_tasks::IoTaskPool;
use bevy_time::{Real, Time};
use bevy_transform::components::GlobalTransform;
use futures_lite::{AsyncReadExt, FutureExt};
use sf_texture::stream::{
    self, BudgetInputs, BudgetPolicy, LevelUpload, PendingChange, PromotionLanding, Residency, SettleClock, StreamLine,
    StreamPolicy, StreamRegistry, StreamSource, TextureHandle, WantedCase, WantedDraw, WantedMip, WantedStats,
};

use sf_view_bevy::Offscreen;

use crate::rebind::ImageUsers;
use crate::stream_gpu::{GpuLevelJob, StreamGpuJobs};

/// A streamable KTX2 the loader loaded at its floor: what the streamer needs to read its finer
/// levels again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamableFile {
    /// Level 0 of the full chain.
    pub width: u32,
    pub height: u32,
    pub mip_count: u32,
    /// The finest level the load-time cap allows.
    pub finest: u32,
    /// The first level loaded (the floor).
    pub floor_first: u32,
    /// Per level (level 0 first): byte offset and length in the file.
    pub levels: Vec<(u64, u64)>,
}

/// Files the loader loaded at their floor, by asset path; shared with [`crate::CappedKtx2Loader`].
#[derive(Resource, Clone, Default)]
pub struct StreamCatalog(pub Arc<Mutex<HashMap<AssetPath<'static>, StreamableFile>>>);

impl StreamCatalog {
    pub fn get(&self, path: &AssetPath<'_>) -> Option<StreamableFile> {
        self.0.lock().ok()?.get(path).cloned()
    }

    pub fn insert(&self, path: AssetPath<'static>, file: StreamableFile) {
        if let Ok(mut map) = self.0.lock() {
            map.insert(path, file);
        }
    }

    pub fn len(&self) -> usize {
        self.0.lock().map_or(0, |m| m.len())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The streamer's knobs (tunables `texture.stream.*`; the game fills it from its tunable store).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct TextureStreamSettings {
    /// Off: no floor loads, nothing streams (the loader serves files whole under the cap).
    pub enabled: bool,
    pub floor_px: u32,
    pub upload_bytes_per_frame: u64,
    pub changes_per_frame: usize,
    pub reads_in_flight: usize,
    /// 0: derive the budget.
    pub budget_override_bytes: u64,
    pub device_bytes: u64,
    pub budget_policy: BudgetPolicy,
    pub policy: StreamPolicy,
    /// Output height used when a camera reports no target size yet (headless).
    pub fallback_height_px: u32,
}

impl Default for TextureStreamSettings {
    fn default() -> Self {
        Self {
            enabled: true, // tunables: const (a switch; the game sets it)
            floor_px: stream::FLOOR_PX.default_value(),
            upload_bytes_per_frame: u64::from(stream::UPLOAD_MIB_PER_FRAME.default_value()) << 20,
            changes_per_frame: stream::CHANGES_PER_FRAME.default_value() as usize,
            reads_in_flight: stream::READS_IN_FLIGHT.default_value() as usize,
            budget_override_bytes: u64::from(stream::BUDGET_MIB.default_value()) << 20,
            device_bytes: u64::from(stream::DEVICE_MIB.default_value()) << 20,
            budget_policy: BudgetPolicy::default(),
            policy: StreamPolicy::default(),
            fallback_height_px: 1080, // tunables: const (headless fallback only)
        }
    }
}

/// Per mesh asset: object-space length per UV unit and bounding sphere (`ByroRedux`
/// `MeshRegistry::world_per_uv` / `local_bound`), computed when the mesh arrives.
#[derive(Resource, Default, Debug)]
pub struct MeshTexelDensity(pub HashMap<AssetId<Mesh>, (f32, [f32; 4])>);

/// Ordering: wants are gathered in `Wanted`, applied and executed in `Apply`.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextureStreamSystems {
    Register,
    Wanted,
    Apply,
}

struct FinishedRead {
    handle: TextureHandle,
    target: u32,
    levels: Option<Vec<LevelUpload>>,
}

struct StreamedImage {
    id: AssetId<Image>,
    path: AssetPath<'static>,
    file: StreamableFile,
}

/// What the last frames did, for overlays and the log line.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FrameStats {
    pub wanted: WantedStats,
    /// Changes applied and bytes uploaded this frame.
    pub changes: usize,
    pub upload_bytes: u64,
    pub reads_started: usize,
    pub reads_landed: usize,
}

/// The streamer: the registry, the image ↔ handle maps, the stream pool's channel, the wanted
/// map, the settle clock (`ByroRedux` `TextureStreamer`).
#[derive(Resource)]
pub struct TextureStreamer {
    pub registry: StreamRegistry,
    by_image: HashMap<AssetId<Image>, TextureHandle>,
    images: Vec<Option<StreamedImage>>,
    in_flight: HashSet<TextureHandle>,
    done_tx: mpsc::Sender<FinishedRead>,
    done_rx: Mutex<mpsc::Receiver<FinishedRead>>,
    /// This frame's wanted mips, kept across frames so the pass allocates nothing in steady state.
    wanted: HashMap<TextureHandle, WantedMip>,
    pub last: FrameStats,
    pub settle: SettleClock,
    frame: u64,
    budget_due_s: f64,
    whole_bytes: HashMap<AssetId<Image>, u64>,
    whole_dirty: bool,
    /// Bumped whenever an image starts or stops streaming ([`Self::generation`]).
    generation: u64,
    /// Images an off-screen picture wants sharper than they are: counted now, and over the last whole frame.
    offscreen_next: usize,
    offscreen_waiting: usize,
}

impl Default for TextureStreamer {
    fn default() -> Self {
        let (done_tx, done_rx) = mpsc::channel();
        Self {
            registry: StreamRegistry::new(StreamPolicy::default()),
            by_image: HashMap::new(),
            images: Vec::new(),
            in_flight: HashSet::new(),
            done_tx,
            done_rx: Mutex::new(done_rx),
            wanted: HashMap::new(),
            last: FrameStats::default(),
            settle: SettleClock::default(),
            frame: 0,
            budget_due_s: 0.0, // tunables: const (state, not a value)
            whole_bytes: HashMap::new(),
            whole_dirty: false,
            generation: 0,
            offscreen_next: 0,
            offscreen_waiting: 0,
        }
    }
}

impl TextureStreamer {
    /// The handle of a streamed image.
    pub fn handle(&self, id: AssetId<Image>) -> Option<TextureHandle> {
        self.by_image.get(&id).copied()
    }

    /// Fold one instance's want for `image` into this frame's wanted map (other draw paths call
    /// this in [`TextureStreamSystems::Wanted`]). Not streamed: ignored.
    pub fn want(&mut self, image: AssetId<Image>, w: WantedMip) {
        if let Some(&handle) = self.by_image.get(&image) {
            stream::merge_wanted(&mut self.wanted, handle, w);
        }
    }

    /// Level 0's edge of a streamed image's full chain.
    pub fn edge(&self, image: AssetId<Image>) -> Option<u32> {
        self.handle(image).and_then(|h| self.registry.stream_width(h))
    }

    /// The first resident level of a streamed image.
    pub fn resident_level(&self, image: AssetId<Image>) -> Option<u32> {
        self.handle(image).and_then(|h| self.registry.residency(h)).map(|r| r.first_resident)
    }

    /// Changes whenever an image starts or stops streaming: a draw path that keys its wants by
    /// path rebuilds its map from [`Self::streamed`] only then.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Every streamed image and the asset path it loaded from.
    pub fn streamed(&self) -> impl Iterator<Item = (AssetId<Image>, &AssetPath<'static>)> {
        self.images.iter().flatten().map(|image| (image.id, &image.path))
    }

    /// How many images of an off-screen picture ([`Offscreen`]) were still coarser than it asked for last frame. The
    /// budget may keep it above 0 for good, so a wait on it needs an end.
    pub fn offscreen_waiting(&self) -> usize {
        self.offscreen_waiting
    }

    /// Reads running on the IO pool.
    pub fn reads_running(&self) -> usize {
        self.in_flight.len()
    }

    /// The `texture.stream:` line.
    pub fn line(&self, now_s: f64) -> String {
        let r = &self.registry;
        stream::bench_line(
            &StreamLine {
                streamed: r.len(),
                resident_bytes: r.resident_bytes(),
                peak_bytes: r.peak_resident_bytes(),
                floor_bytes: r.floor_bytes(),
                whole_bytes: r.whole_bytes(),
                budget_bytes: r.texture_budget().map_or(0, |b| b.bytes),
                deficits: self.last.wanted.deficits,
                hysteresis_frames: r.policy().demote_after_frames,
                counters: r.counters(),
            },
            self.settle.reading(now_s),
        )
    }
}

/// The streamer for material type `M` (`StandardMaterial` in the game): needs
/// [`crate::ImageRebindPlugin<M>`] (its reverse index, and the rebind of replaced images) and
/// [`crate::TextureCapPlugin`] built with a [`StreamCatalog`].
pub struct TextureStreamPlugin<M>(std::marker::PhantomData<fn() -> M>);

impl<M> Default for TextureStreamPlugin<M> {
    fn default() -> Self {
        Self(std::marker::PhantomData)
    }
}

impl<M: Material> Plugin for TextureStreamPlugin<M> {
    fn build(&self, app: &mut App) {
        app.init_resource::<TextureStreamSettings>()
            .init_resource::<StreamCatalog>()
            .init_resource::<TextureStreamer>()
            .init_resource::<MeshTexelDensity>()
            .init_resource::<StreamGpuJobs>()
            .configure_sets(
                PostUpdate,
                (TextureStreamSystems::Register, TextureStreamSystems::Wanted, TextureStreamSystems::Apply)
                    .chain()
                    .after(AssetEventSystems),
            )
            // `ViewVisibility` is cleared every frame (`VisibilityPropagate`) and set again in
            // `CheckVisibility`: read it in between and every draw looks hidden, so nothing is ever
            // wanted (TX-3, 2026-11-30).
            .configure_sets(PostUpdate, TextureStreamSystems::Wanted.after(VisibilitySystems::CheckVisibility))
            .add_systems(
                PostUpdate,
                (
                    (track_images, mesh_texel_density).in_set(TextureStreamSystems::Register),
                    want_mesh_draws::<M>.in_set(TextureStreamSystems::Wanted),
                    (stream_step, log_stream).chain().in_set(TextureStreamSystems::Apply),
                ),
            );
        crate::stream_gpu::build(app);
    }
}

/// Track streamed images as they load, count whole ones, forget removed ones.
pub fn track_images(
    mut streamer: ResMut<TextureStreamer>,
    catalog: Res<StreamCatalog>,
    server: Option<Res<AssetServer>>,
    images: Res<Assets<Image>>,
    events: Option<Res<Messages<AssetEvent<Image>>>>,
    mut cursor: Local<MessageCursor<AssetEvent<Image>>>,
) {
    let Some(events) = events else { return };
    let s = &mut *streamer;
    for event in cursor.read(&events) {
        match *event {
            AssetEvent::Added { id } => {
                let path = server.as_ref().and_then(|server| server.get_path(id)).map(AssetPath::into_owned);
                let file = path.as_ref().and_then(|p| catalog.get(p));
                match (path, file) {
                    (Some(path), Some(file)) if !s.by_image.contains_key(&id) => {
                        let level_bytes: Vec<u64> = file.levels.iter().map(|&(_, len)| len).collect();
                        let floor_bytes = level_bytes.iter().skip(file.floor_first as usize).sum();
                        let residency =
                            Residency::at_floor(file.mip_count, file.floor_first, floor_bytes).capped(file.finest);
                        let handle = s.registry.insert(StreamSource::new(file.width, file.height, level_bytes), residency);
                        s.by_image.insert(id, handle);
                        let slot = handle as usize;
                        if s.images.len() <= slot {
                            s.images.resize_with(slot + 1, || None);
                        }
                        s.images[slot] = Some(StreamedImage { id, path, file });
                        s.generation += 1;
                    }
                    _ => {
                        if let Some(image) = images.get(id) {
                            s.whole_bytes.insert(id, image_gpu_bytes(image));
                            s.whole_dirty = true;
                        }
                    }
                }
            }
            AssetEvent::Removed { id } | AssetEvent::Unused { id } => {
                if let Some(handle) = s.by_image.remove(&id) {
                    s.registry.release(handle);
                    s.in_flight.remove(&handle);
                    if let Some(slot) = s.images.get_mut(handle as usize) {
                        *slot = None;
                    }
                    s.generation += 1;
                }
                s.whole_dirty |= s.whole_bytes.remove(&id).is_some();
            }
            AssetEvent::Modified { .. } | AssetEvent::LoadedWithDependencies { .. } => {}
        }
    }
    if s.whole_dirty {
        s.whole_dirty = false;
        let total = s.whole_bytes.values().sum();
        s.registry.set_whole_bytes(total);
    }
}

/// GPU bytes of an image from its descriptor: every level, every layer.
pub fn image_gpu_bytes(image: &Image) -> u64 {
    let d = &image.texture_descriptor;
    let (bw, bh) = d.format.block_dimensions();
    let block = u64::from(d.format.block_copy_size(None).unwrap_or(4));
    (0..d.mip_level_count)
        .map(|l| {
            let (w, h) = ((d.size.width >> l).max(1), (d.size.height >> l).max(1));
            u64::from(w.div_ceil(bw)) * u64::from(h.div_ceil(bh)) * block * u64::from(d.size.depth_or_array_layers)
        })
        .sum()
}

/// `ByroRedux` §5.1: texel density and bound of each mesh, while its data is still in the main
/// world (before extraction takes it from a render-world-only mesh).
pub fn mesh_texel_density(
    mut density: ResMut<MeshTexelDensity>,
    meshes: Res<Assets<Mesh>>,
    events: Option<Res<Messages<AssetEvent<Mesh>>>>,
    mut cursor: Local<MessageCursor<AssetEvent<Mesh>>>,
) {
    let Some(events) = events else { return };
    for event in cursor.read(&events) {
        match *event {
            AssetEvent::Added { id } | AssetEvent::Modified { id } => {
                if let Some(entry) = meshes.get(id).and_then(mesh_density) {
                    density.0.insert(id, entry);
                }
            }
            AssetEvent::Removed { id } => {
                density.0.remove(&id);
            }
            _ => {}
        }
    }
}

/// `(world_per_uv, sphere)` of a triangle-list mesh with positions and UV 0.
pub fn mesh_density(mesh: &Mesh) -> Option<(f32, [f32; 4])> {
    let Some(VertexAttributeValues::Float32x3(positions)) = mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok() else {
        return None;
    };
    let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.try_attribute(Mesh::ATTRIBUTE_UV_0).ok() else {
        return None;
    };
    let indices: Vec<u32> = match mesh.try_indices().ok() {
        Some(Indices::U16(i)) => i.iter().map(|&v| u32::from(v)).collect(),
        Some(Indices::U32(i)) => i.clone(),
        None => (0..u32::try_from(positions.len()).ok()?).collect(),
    };
    Some((stream::uv_texel_density(positions, uvs, &indices)?, stream::bounding_sphere(positions)?))
}

/// A drawn mesh, and whether it belongs to an off-screen picture ([`Offscreen`]).
type MeshDraw<M> = (
    &'static Mesh3d,
    &'static MeshMaterial3d<M>,
    &'static GlobalTransform,
    Option<&'static ViewVisibility>,
    Has<Offscreen>,
);

/// `ByroRedux` `compute_wanted` over this frame's visible mesh entities of material `M`, for every
/// active perspective camera (the finest over views).
pub fn want_mesh_draws<M: Material>(
    mut streamer: ResMut<TextureStreamer>,
    settings: Res<TextureStreamSettings>,
    density: Res<MeshTexelDensity>,
    users: Option<Res<ImageUsers<M>>>,
    cameras: Query<(&Camera, &GlobalTransform, &Projection, Has<Offscreen>)>,
    draws: Query<MeshDraw<M>>,
) {
    let Some(users) = users else { return };
    // An off-screen picture asks for its own meshes only, the game for its own.
    let views: Vec<([f32; 3], f32, bool)> = cameras
        .iter()
        .filter(|(camera, ..)| camera.is_active)
        .filter_map(|(camera, transform, projection, offscreen)| {
            let Projection::Perspective(p) = projection else { return None };
            let height = camera.physical_viewport_size().map_or(settings.fallback_height_px, |s| s.y);
            Some((transform.translation().to_array(), stream::px_per_unit_at_unit_depth(height, p.fov), offscreen))
        })
        .collect();
    if views.is_empty() || streamer.registry.is_empty() {
        return;
    }
    let s = &mut *streamer;
    for (mesh, material, transform, visibility, offscreen) in &draws {
        if visibility.is_some_and(|v| !v.get()) {
            continue;
        }
        let Some(&(world_per_uv, bound)) = density.0.get(&mesh.id()) else { continue };
        let images = users.images_of_material(material.id());
        if images.is_empty() {
            continue;
        }
        let affine = transform.affine();
        let scale = affine.matrix3.x_axis.length().max(affine.matrix3.y_axis.length()).max(affine.matrix3.z_axis.length());
        let centre = transform.transform_point(bevy_math::Vec3::new(bound[0], bound[1], bound[2])).to_array();
        let draw = WantedDraw { centre, radius: bound[3] * scale, scale, world_per_uv, case: WantedCase::Drawn };
        for &image in images {
            let Some(&handle) = s.by_image.get(&image) else { continue };
            let Some(width) = s.registry.stream_width(handle) else { continue };
            for &(eye, ppu, _) in views.iter().filter(|v| v.2 == offscreen) {
                let wanted = stream::wanted_level(&draw, eye, ppu, width);
                if offscreen && s.registry.residency(handle).is_some_and(|r| r.first_resident > wanted.level.max(r.finest)) {
                    s.offscreen_next += 1;
                }
                stream::merge_wanted(&mut s.wanted, handle, wanted);
            }
        }
    }
}

/// One frame: budget, wanted pass, land and start reads, flush changes into image replacements
/// and GPU jobs (`ByroRedux` `update_wanted` + `step` + `flush_pending_promotions`).
#[allow(clippy::too_many_arguments)]
pub fn stream_step(
    mut streamer: ResMut<TextureStreamer>,
    settings: Res<TextureStreamSettings>,
    server: Option<Res<AssetServer>>,
    mut images: ResMut<Assets<Image>>,
    mut jobs: ResMut<StreamGpuJobs>,
    device: Option<Res<RenderDevice>>,
    time: Res<Time<Real>>,
    // cameras: all (textures are made sharp for every view, the offscreen ones too)
    cameras: Query<(&Camera, &GlobalTransform, &Projection)>,
) {
    let s = &mut *streamer;
    let now = time.elapsed_secs_f64();
    s.frame += 1;
    s.offscreen_waiting = std::mem::take(&mut s.offscreen_next);
    s.registry.set_frame(s.frame);
    s.registry.set_policy(settings.policy);
    if !settings.enabled {
        s.wanted.clear();
        return;
    }
    // ByroRedux §7.1: the budget is set before the wanted pass, re-derived twice a second.
    if now >= s.budget_due_s || s.registry.texture_budget().is_none() {
        s.budget_due_s = now + 0.5;
        let in_use = device.as_ref().and_then(|d| d.wgpu_device().generate_allocator_report()).map_or(0, |r| r.total_allocated_bytes);
        let budget = stream::derive_budget(
            &BudgetInputs {
                capacity_bytes: settings.device_bytes,
                capacity_is_live: false,
                in_use_bytes: in_use,
                texture_bytes: s.registry.resident_bytes(),
                headroom_bytes: 0,
                override_bytes: settings.budget_override_bytes,
            },
            &settings.budget_policy,
        );
        if s.registry.texture_budget().is_none() {
            info!(
                "texture.stream: budget {} MiB ({}; capacity {} MiB, reserve {} MiB)",
                budget.bytes >> 20,
                budget.source.label(),
                budget.capacity_bytes >> 20,
                budget.reserve_bytes >> 20
            );
        }
        s.registry.set_texture_budget(Some(budget));
    }
    let wanted = std::mem::take(&mut s.wanted);
    let stats = s.registry.apply_wanted(&wanted);
    s.wanted = wanted;
    s.wanted.clear();
    if let Some(w) = stats.floor_warning {
        warn!(
            "texture.stream: budget {} MiB cannot be met: floors {} MiB + whole textures {} MiB leave {} MiB of queued \
             changes and reads in flight above it",
            w.budget_bytes >> 20,
            w.floor_bytes >> 20,
            w.whole_bytes >> 20,
            w.other_bytes >> 20
        );
    }
    let (landed, started) = step_reads(s, settings.reads_in_flight, server.as_deref());
    let changes = s.registry.take_changes(settings.upload_bytes_per_frame, settings.changes_per_frame);
    let (mut applied, mut upload_bytes) = (0, 0);
    for change in changes {
        let staged = change.staged_bytes;
        if install(s, change, &mut images, &mut jobs) {
            applied += 1;
            upload_bytes += staged;
        }
    }
    s.last = FrameStats { wanted: stats, changes: applied, upload_bytes, reads_started: started, reads_landed: landed };
    let pose = cameras
        .iter()
        .find(|(c, ..)| c.is_active)
        .map_or(([0.0; 3], [0.0, 0.0, -1.0], 0.0), |(_, t, p)| {
            let fov = if let Projection::Perspective(p) = p { p.fov } else { 0.0 };
            (t.translation().to_array(), t.forward().as_vec3().to_array(), fov)
        });
    let idle = s.in_flight.is_empty() && s.registry.promotions_idle();
    s.settle.observe(pose, 0, idle, now);
}

/// Land the reads that finished, then start new ones up to the in-flight bound (`ByroRedux`
/// `TextureStreamer::step`). Returns (landed, started).
fn step_reads(s: &mut TextureStreamer, max_in_flight: usize, server: Option<&AssetServer>) -> (usize, usize) {
    let finished: Vec<FinishedRead> = s.done_rx.lock().map(|rx| rx.try_iter().collect()).unwrap_or_default();
    let mut landed = 0;
    for read in finished {
        s.in_flight.remove(&read.handle);
        let Some(levels) = read.levels else {
            s.registry.note_promotion_read_failed(read.handle);
            warn!("texture.stream: level read for handle {} (level {}) failed; backing off", read.handle, read.target);
            continue;
        };
        match s.registry.queue_promotion_bytes(read.handle, read.target, levels) {
            PromotionLanding::Queued => landed += 1,
            PromotionLanding::NothingToDo => {}
            PromotionLanding::Unusable => {
                warn!("texture.stream: read for handle {} does not supply level {}; backing off", read.handle, read.target);
            }
        }
    }
    let Some(server) = server else { return (landed, 0) };
    let room = max_in_flight.saturating_sub(s.in_flight.len());
    let mut started = 0;
    for request in s.registry.take_promotion_requests(room) {
        let Some(Some(image)) = s.images.get(request.handle as usize) else {
            s.registry.note_promotion_read_failed(request.handle);
            continue;
        };
        if !s.in_flight.insert(request.handle) {
            continue;
        }
        let (server, path, file, done) = (server.clone(), image.path.clone(), image.file.clone(), s.done_tx.clone());
        let (handle, target) = (request.handle, request.target);
        IoTaskPool::get()
            .spawn(async move {
                // A read that panics lands as unreadable instead of losing its handle (ByroRedux #6810).
                let levels = std::panic::AssertUnwindSafe(read_levels(&server, &path, &file, target))
                    .catch_unwind()
                    .await
                    .unwrap_or(None);
                let _ = done.send(FinishedRead { handle, target, levels });
            })
            .detach();
        started += 1;
    }
    (landed, started)
}

/// Read chain levels `target..` of a streamable KTX2: the file prefix up to the end of level
/// `target` (KTX2 stores the smallest level first), split per level.
pub async fn read_levels(
    server: &AssetServer,
    path: &AssetPath<'static>,
    file: &StreamableFile,
    target: u32,
) -> Option<Vec<LevelUpload>> {
    let source = server.get_source(path.source()).ok()?;
    let rel: PathBuf = path.path().to_path_buf();
    let mut reader = source.reader().read(&rel).await.ok()?;
    let &(offset, len) = file.levels.get(target as usize)?;
    let end = usize::try_from(offset + len).ok()?;
    let mut bytes = vec![0; end];
    reader.read_exact(&mut bytes).await.ok()?;
    (target..file.mip_count)
        .map(|level| {
            let &(o, n) = file.levels.get(level as usize)?;
            let (o, n) = (usize::try_from(o).ok()?, usize::try_from(n).ok()?);
            Some(LevelUpload { level, bytes: bytes.get(o..o + n)?.to_vec() })
        })
        .collect()
}

/// Land one queued change and install it: a data-less image of the new level range under the
/// same handle, and the GPU job that fills it (`ByroRedux`: the new image, `vkCmdCopyImage` of the
/// shared levels, the upload of the new ones, the descriptor rewrite). `false`: stale or gone.
// One assignment per field of the new image keeps it readable; the rest stays Bevy's default.
#[allow(clippy::field_reassign_with_default)]
fn install(s: &mut TextureStreamer, change: PendingChange, images: &mut Assets<Image>, jobs: &mut StreamGpuJobs) -> bool {
    let Some(Some(streamed)) = s.images.get(change.handle as usize) else { return false };
    let id = streamed.id;
    let (w, h) = (streamed.file.width, streamed.file.height);
    let Some(old) = images.get(id) else { return false };
    let format: TextureFormat = old.texture_descriptor.format;
    let mut new = Image::default();
    new.data = None;
    new.asset_usage = RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD;
    new.sampler = old.sampler.clone();
    new.texture_view_descriptor = old.texture_view_descriptor.clone().map(|mut v| {
        v.base_mip_level = 0;
        v.mip_level_count = None;
        v
    });
    let c = change.change;
    new.texture_descriptor = old.texture_descriptor.clone();
    new.texture_descriptor.size = Extent3d {
        width: (w >> c.new_first).max(1),
        height: (h >> c.new_first).max(1),
        depth_or_array_layers: 1,
    };
    new.texture_descriptor.mip_level_count = c.mip_count - c.new_first;
    new.texture_descriptor.usage |= TextureUsages::COPY_SRC | TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING;
    if !s.registry.land(change.handle, c) {
        return false;
    }
    if images.insert(id, new).is_err() {
        return false;
    }
    jobs.0.push(GpuLevelJob { id, change: c, width: w, height: h, format, upload: change.upload, old: None, waited: 0 });
    true
}

/// `texture.stream: ...` once each burst of changes settles (every 2 s while busy).
pub fn log_stream(streamer: Res<TextureStreamer>, time: Res<Time<Real>>, mut last: Local<(f64, u64, u64)>) {
    let now = time.elapsed_secs_f64();
    let c = streamer.registry.counters();
    let moved = c.promotions + c.demotions;
    if moved != last.1 && now - last.0 >= 2.0 {
        info!("{}", streamer.line(now));
        *last = (now, moved, c.declines);
    }
}

#[cfg(test)]
#[path = "stream_tests.rs"]
mod tests;
