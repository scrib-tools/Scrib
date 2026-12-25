//! NIF particle systems in Bevy: each emitter instance runs its own
//! [`mw_nif::particles::Simulation`] on the CPU and the GPU draws its
//! particles as camera-facing quads pulled from a shared buffer.
//!
//! CPU simulation over a GPU particle crate: vanilla emitters hold tens of
//! particles, the NIF semantics (box emitters, grow/fade, color keys) stay
//! exact and unit-tested in a Bevy-free crate, and there's no third-party
//! renderer to track across Bevy releases (`bevy_hanabi` isn't on 0.20).
//!
//! Rendering is vertex pulling, as Bevy 0.20's own `storage_buffer` example
//! (and UE Niagara's CPU-sim sprite renderer) does it: every emitter owns a
//! slot of one [`ShaderBuffer`] ([`ParticleBuffers`]); its [`MeshTag`] is the
//! slot's first index; its mesh is a static, shared quad list; the vertex
//! shader (`shaders/particles.wesl`) places and turns each quad toward the
//! view. Each frame only the buffer's contents change: an upload of the runs
//! the emitters wrote ([`ParticleUpload`]), no `Mesh`
//! asset churn (rewriting a mesh per emitter per frame made Bevy rescan every
//! `Mesh3d` and reallocate the mesh slabs: ~1 ms on the Balmora walk,
//! perf.md "Audit").

use std::collections::HashMap;
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::camera::primitives::{Aabb, Frustum, Sphere};
use bevy::camera::visibility::NoAutoAabb;
use bevy::math::Vec3A;
use bevy::mesh::{Indices, MeshTag, PrimitiveTopology};
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::Extract;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::AsBindGroup;
use bevy::render::renderer::RenderQueue;
use bevy::render::storage::{GpuShaderBuffer, ShaderBuffer};
use bevy::shader::ShaderRef;
use mw_nif::glam as nif_glam;
use mw_nif::particles::Simulation;
use sf_render_order_bevy::{TranslucentFog, TranslucentMedium};

use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{Cost, Def, Effect, FeatureSwitch, Group, Source, Unit, def};

use crate::animation::{ModelAnimation, NifAnimation, seed_unit};
use crate::gpu_particles;

/// `mw.particles.upload_gap`: written runs of the particle buffer closer than this go to the GPU as one write. A
/// write costs about as much as copying a few kilobytes, so near runs are cheaper joined. At its maximum
/// everything between the first and the last written particle goes up, as before 2026-12-23.
pub const UPLOAD_GAP: Def<i64> = def!(int "mw.particles.upload_gap" = 256)
    .range(0, 1_000_000)
    .unit(Unit::Count)
    .help("Particle upload: written runs with at most this many particles between them are sent as one")
    .source(Source::Guess)
    .group(Group::Effects);

/// [`UPLOAD_GAP`], live.
#[derive(Resource, Clone, Copy, Debug)]
pub(crate) struct UploadGap(pub(crate) u32);

impl Default for UploadGap {
    fn default() -> Self {
        Self(gap(UPLOAD_GAP.default_value()))
    }
}

fn gap(particles: i64) -> u32 {
    u32::try_from(particles.max(0)).unwrap_or(u32::MAX)
}

/// `mw.particles.far_every`: emitters farther from the camera than [`FAR_FROM`] are worked out once in this many
/// frames, in equal parts per frame, each time with the time they missed. 1: every frame (off).
pub const FAR_EVERY: Def<i64> = def!(int "mw.particles.far_every" = 1)
    .range(1, 8)
    .unit(Unit::Count)
    .help("Particles: far emitters move once in this many frames (1 = every frame)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `mw.particles.far_from_m`: from which distance [`FAR_EVERY`] holds.
pub const FAR_FROM: Def<f32> = def!(float "mw.particles.far_from_m" = 40.0)
    .range(0.0, 1000.0)
    .unit(Unit::Meters)
    .help("Particles: emitters farther than this from the camera count as far")
    .source(Source::Guess)
    .group(Group::Effects);

/// [`FAR_EVERY`] and [`FAR_FROM`], live.
#[derive(Resource, Clone, Copy, Debug)]
pub(crate) struct FarRate {
    pub(crate) every: u32,
    pub(crate) from_m: f32,
}

impl Default for FarRate {
    fn default() -> Self {
        Self { every: every(FAR_EVERY.default_value()), from_m: FAR_FROM.default_value() }
    }
}

fn every(frames: i64) -> u32 {
    u32::try_from(frames).unwrap_or(1).max(1)
}

/// `mw.particles.enabled`: the models' own emitters are there.
pub const ENABLED: Def<bool> = def!(bool "mw.particles.enabled" = true)
    .help("Particles of the models (flames, smoke, steam); off: none is worked out, uploaded or drawn")
    .source(Source::Owner("2026-12-24"))
    .group(Group::Effects);

/// The feature switch on [`ENABLED`] (feature-switches.md, FS-L7).
pub const SWITCH: FeatureSwitch = FeatureSwitch::new(&ENABLED)
    .label("Flames, smoke and steam of the models")
    .effect(Effect::Skips)
    .cost(&[Cost::Cpu("mw_assets::particles::simulate_particles"), Cost::Cpu("mw_assets::particles::upload_particles")])
    .at(file!(), line!());

/// [`ENABLED`], live.
#[derive(Resource, Clone, Copy, Debug)]
pub(crate) struct Enabled(bool);

impl Default for Enabled {
    fn default() -> Self {
        Self(ENABLED.default_value())
    }
}

/// Run condition: there are particles.
#[allow(clippy::needless_pass_by_value)]
fn enabled(on: Res<Enabled>) -> bool {
    on.0
}

/// Run condition: switched off since the last frame.
#[allow(clippy::needless_pass_by_value)]
fn switched_off(on: Res<Enabled>) -> bool {
    !on.0 && on.is_changed()
}

/// This module's systems of a frame. Switched off, [`stop_particles`] and one last [`upload_particles`] run (or the
/// render world would send the last upload again every frame), then none.
pub(crate) fn add_update(app: &mut App) {
    app.init_resource::<Enabled>().add_systems(
        Update,
        (
            stop_particles.run_if(switched_off),
            (sync_materials, gpu_particles::switch, gpu_particles::refresh, start_particles, simulate_particles).chain().run_if(enabled),
            upload_particles.run_if(|on: Res<Enabled>| on.0 || on.is_changed()),
        )
            .chain(),
    );
}

/// Switched off: every emitter instance goes, on the processor or the graphics card, and its node counts as not started, so [`start_particles`] makes it anew
/// (prewarmed: a torch burns at once). The made materials go too: nobody follows their sources meanwhile.
fn stop_particles(
    mut commands: Commands,
    started: Query<Entity, With<ParticlesStarted>>,
    instances: Query<Entity, gpu_particles::EitherPath>,
    mut buffers: ResMut<ParticleBuffers>,
) {
    for instance in &instances {
        commands.entity(instance).try_despawn();
    }
    for node in &started {
        commands.entity(node).try_remove::<ParticlesStarted>();
    }
    buffers.materials.clear();
}

/// The module's live tunables.
pub(crate) fn add_tunables(app: &mut App) {
    app.init_resource::<UploadGap>().init_resource::<FarRate>().init_resource::<Enabled>();
    let _ = app.add_tunable(&ENABLED).bind_resource(|e: &mut Enabled, v| e.0 = v);
    app.add_feature_switch(&SWITCH);
    let _ = app.add_tunable(&UPLOAD_GAP).bind_resource(|g: &mut UploadGap, v| g.0 = gap(v));
    let _ = app.add_tunable(&FAR_EVERY).bind_resource(|r: &mut FarRate, v| r.every = every(v));
    let _ = app.add_tunable(&FAR_FROM).bind_resource(|r: &mut FarRate, v| r.from_m = v);
}

const SHADER: &str = "embedded://mw_assets/shaders/particles.wesl";

/// A particle system's `StandardMaterial` drawn from the particle buffer and
/// fogged like `sf_atmos_bevy::FroxelFogMaterial` (render-order.md rule 1).
pub type ParticleMaterial = ExtendedMaterial<StandardMaterial, ParticleExt>;

/// The particle buffer, fog, light and emitter bindings of [`ParticleMaterial`]
/// (bindings 110-115 of the material group; 110-112 as `FroxelFogExt`).
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug, Default)]
pub struct ParticleExt {
    /// [`TranslucentFog::params`]; kept current by [`sync_materials`].
    #[uniform(110)]
    fog_params: Vec4,
    #[texture(111, dimension = "3d")]
    #[sampler(112)]
    fog_volume: Handle<Image>,
    /// [`ParticleBuffers::buffer`].
    #[storage(113, read_only)]
    particles: Handle<ShaderBuffer>,
    /// [`TranslucentMedium::texels`]: the water's fog when the view is under water
    /// (water-translucents.md, WT-4b); a fixed handle, set when the material is made.
    #[texture(114, sample_type = "float", filterable = false)]
    fog_medium: Handle<Image>,
    /// An emitting system's class terms (emitters.md E2), `(scale, weight, on, 0)`: with `on` the shader draws
    /// `texture × colour × scale × mix(1, exposure, weight)` in place of the lit path and its "fully lit" cap. Zero
    /// for smoke and dust, and for every system with `render.emitters` on `classic` (the lit path exactly as before).
    /// Kept current by [`sync_flames`].
    #[uniform(115)]
    emit: Vec4,
    /// What the emitter class is resolved from; `None`: not an emitter (no binding).
    flame: Option<Flame>,
}

/// An emitting particle system's content, as the emitter classes read it ([`crate::emitters::SOURCE_FLAME`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Flame {
    /// The base texture's asset path, for the classes' `matches`.
    pub texture: Option<String>,
}

impl Flame {
    /// A particle system drawing `source` emits when it is additive or carries a NIF emissive colour (`Surface::
    /// to_material` gives such a material an emissive texture); blended ones without (smoke, dust, ash) do not.
    pub fn of(source: &StandardMaterial, texture: Option<String>) -> Option<Self> {
        (matches!(source.alpha_mode, AlphaMode::Add) || source.emissive_texture.is_some()).then_some(Self { texture })
    }

    /// The `emit` uniform for the live terms: zero when no class takes it (or on `classic`).
    fn emit(flame: Option<&Self>) -> Vec4 {
        flame
            .and_then(|f| crate::emitters::class_terms(crate::emitters::SOURCE_FLAME, f.texture.as_deref()))
            .map_or(Vec4::ZERO, |t| Vec4::new(t.scale, t.weight, 1.0, 0.0))
    }
}

impl ParticleExt {
    /// The extension of a system drawing `source` (its base texture's asset path in `texture`), with the live emitter
    /// terms; the buffer and fog bindings are filled when the material is made.
    pub fn for_source(source: &StandardMaterial, texture: Option<String>) -> Self {
        let flame = Flame::of(source, texture);
        Self { emit: Flame::emit(flame.as_ref()), flame, ..Default::default() }
    }

    /// The `emit` uniform: `(scale, weight, on, 0)`.
    pub fn emit(&self) -> Vec4 {
        self.emit
    }

    /// Whether this system is an emitter ([`Flame::of`]).
    pub fn is_flame(&self) -> bool {
        self.flame.is_some()
    }
}

/// Morrowind's light saturation on a particle (CPU twin of `saturated_light`
/// in `shaders/particles.wesl`): the factor on its texture × colour, in units
/// of "fully lit": `1 / view.exposure` nits, the exposed white (equal to
/// [`crate::emissive_nits`] at [`crate::SCENE_EV100`]). Every light term is the
/// non-directional luminance of a white face: `scene` the scene's own light
/// (indirect + sun/moon), `lamps` the sum of the point and spot lights;
/// `tint` is the particle's vertex colour (its `NiColorData` key).
///
/// The original lights a vertex in fixed function with the vertex colour
/// driving ambient and diffuse (`AmbientAndDiffuse`, the NIF default:
/// [`mw_nif::VertexColorMode::AmbientDiffuse`]) and clamps the *sum* at 1 per
/// channel, `min(tint × (ambient + Σ lights), 1)`, before the texture
/// multiplies it: `min(S, 1 / tint)` here. Near a torch a grey puff (tint
/// 0.302) saturates to its plain texture: never a dark veil, never blown out.
/// The scene's own light stays physical (`max(scene, ..)`): by day it is far
/// past "fully lit", where a clamp would blacken smoke, and the lamps only
/// fill the headroom it leaves, as they do in the original.
#[cfg(test)]
fn saturated_light(scene: Vec3, lamps: Vec3, tint: Vec3) -> Vec3 {
    let cap = Vec3::ONE / tint.max(Vec3::splat(1e-4));
    scene.max((scene + lamps).min(cap))
}

impl MaterialExtension for ParticleExt {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    /// Translucents cast no shadows (render-order.md rule 4).
    fn enable_shadows() -> bool {
        false
    }

    /// Always blended (see [`particle_base`]): no depth prepass, whose
    /// default vertex shader couldn't place the quads.
    fn enable_prepass() -> bool {
        false
    }
}

/// One particle in the buffer (`Particle` in the shader, 48 bytes): node-space
/// center and radius, linear RGBA, angle and padding, as raw f32 bits.
type GpuParticle = [u32; 12];

/// Particles per buffer growth step (48 KB).
const BUFFER_CHUNK: usize = 1024;

/// The GPU side of every emitter: one shared particle buffer carved into
/// per-instance slots, the quad mesh per slot size, and a [`ParticleMaterial`]
/// per source material.
#[derive(Resource)]
pub(crate) struct ParticleBuffers {
    buffer: Handle<ShaderBuffer>,
    /// The buffer's contents. The asset gets all of it only when `data` grew
    /// (`resized`); otherwise only the runs written this frame (`written`) go
    /// to the GPU, through [`ParticleUpload`].
    data: Vec<GpuParticle>,
    /// End of the last slot ever handed out (`data` grows in chunks past it).
    end: u32,
    /// `data` grew since the last upload: the asset is rewritten whole (a new GPU buffer).
    resized: bool,
    /// Runs of particles written since the last upload, `[lo, hi)`, in the order written.
    written: Vec<(u32, u32)>,
    /// Freed slots' first indices, by slot size.
    free: HashMap<u32, Vec<u32>>,
    meshes: HashMap<u32, Handle<Mesh>>,
    materials: HashMap<AssetId<StandardMaterial>, Handle<ParticleMaterial>>,
}

impl FromWorld for ParticleBuffers {
    fn from_world(world: &mut World) -> Self {
        let data = vec![[0; 12]; BUFFER_CHUNK];
        let buffer = world.resource_mut::<Assets<ShaderBuffer>>().add(ShaderBuffer::new(data.clone(), RenderAssetUsages::default()));
        Self { buffer, data, end: 0, resized: false, written: Vec::new(), free: HashMap::new(), meshes: HashMap::new(), materials: HashMap::new() }
    }
}

/// The particles written this frame: their bytes, and which of them one `write_buffer`
/// each puts where in the particle buffer. Main world: filled by
/// [`upload_particles`]; render world: copied by [`extract_particle_upload`]
/// and written by [`write_particle_upload`]. Empty when nothing was written or
/// when the whole buffer went through the asset instead.
///
/// Why not the asset every frame: a modified `ShaderBuffer` is copied whole
/// three times a frame (into the asset, cloned at extract, staged by
/// `write_buffer`), however few emitters wrote; on the Balmora walk that was
/// ~0.55 ms of extract and `prepare_assets` on the render thread's path
/// (trace 2026-12-06, ledger perf). Uploading only the written range is the
/// standard dynamic-buffer update (wgpu `Queue::write_buffer` at an offset).
#[derive(Resource, Default)]
pub(crate) struct ParticleUpload {
    pub(crate) buffer: AssetId<ShaderBuffer>,
    /// `(offset in the particle buffer, length)` in bytes, by offset, never overlapping; `bytes` holds them one after another.
    pub(crate) runs: Vec<(u64, usize)>,
    /// Shared, so extract copies no bytes while both threads wait.
    pub(crate) bytes: Arc<Vec<u8>>,
}

impl ParticleUpload {
    /// Each run's offset in the particle buffer, and its bytes.
    pub(crate) fn writes(&self) -> impl Iterator<Item = (u64, &[u8])> {
        let mut at = 0;
        self.runs.iter().map(move |&(offset, len)| {
            let bytes = &self.bytes[at..at + len];
            at += len;
            (offset, bytes)
        })
    }
}

/// A run of [`ParticleBuffers::data`] owned by one emitter instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slot {
    first: u32,
    size: u32,
}

impl ParticleBuffers {
    /// A cleared slot for `max` particles (sizes are powers of two, so slots
    /// and meshes are shared).
    fn allocate(&mut self, max: usize) -> Slot {
        let size = u32::try_from(max.max(1).next_power_of_two()).unwrap_or(u32::MAX);
        let first = if let Some(first) = self.free.get_mut(&size).and_then(Vec::pop) {
            first
        } else {
            let first = self.end;
            self.end += size;
            if self.end as usize > self.data.len() {
                // Grows in chunks; Bevy rebinds the materials to the new buffer.
                self.data.resize((self.end as usize).next_multiple_of(BUFFER_CHUNK), [0; 12]);
                self.resized = true;
            }
            first
        };
        self.data[first as usize..(first + size) as usize].fill([0; 12]);
        self.touch(first, first + size);
        Slot { first, size }
    }

    /// Marks particles `[lo, hi)` as written since the last upload.
    fn touch(&mut self, lo: u32, hi: u32) {
        if lo < hi {
            self.written.push((lo, hi));
        }
    }

    fn release(&mut self, slot: Slot) {
        self.free.entry(slot.size).or_default().push(slot.first);
    }

    /// Writes `particles` into `slot`, clearing the ones left over from the
    /// last write (`written`).
    fn write(&mut self, slot: Slot, particles: &[mw_nif::particles::Particle], written: &mut u32) {
        let out = &mut self.data[slot.first as usize..(slot.first + slot.size) as usize];
        let n = particles.len().min(out.len());
        for (out, p) in out.iter_mut().zip(&particles[..n]) {
            let mut gpu = [0.0f32; 12];
            gpu[..3].copy_from_slice(&p.position.to_array());
            gpu[3] = p.size;
            // NiColorData keys are vertex colours (the original's per-particle
            // vertex colour), taken as stored like model vertex colours
            // (`bevy_mesh` in lib.rs, the bake's `mesh_data`); only material
            // colours are converted from sRGB.
            gpu[4..8].copy_from_slice(&p.color.to_array());
            gpu[8] = p.angle;
            *out = gpu.map(f32::to_bits);
        }
        let stale = (*written as usize).min(out.len());
        if stale > n {
            out[n..stale].fill([0; 12]);
        }
        *written = u32::try_from(n).unwrap_or(u32::MAX);
        let touched = u32::try_from(n.max(stale)).unwrap_or(u32::MAX);
        self.touch(slot.first, slot.first + touched);
    }

    /// The shared quad mesh for slots of `size` particles.
    fn mesh(&mut self, size: u32, meshes: &mut Assets<Mesh>) -> Handle<Mesh> {
        self.meshes.entry(size).or_insert_with(|| meshes.add(quad_mesh(size))).clone()
    }

    /// The [`ParticleMaterial`] drawing `source`.
    fn material(
        &mut self,
        source: &Handle<StandardMaterial>,
        (standard, assets): (&Assets<StandardMaterial>, &AssetServer),
        (fog, medium): (&TranslucentFog, &TranslucentMedium),
        materials: &mut Assets<ParticleMaterial>,
    ) -> Option<Handle<ParticleMaterial>> {
        let source_id = source.id();
        if let Some(handle) = self.materials.get(&source_id) {
            return Some(handle.clone());
        }
        let source = standard.get(source)?;
        let texture = source.base_color_texture.as_ref().and_then(|t| assets.get_path(t.id())).map(|p| p.path().to_string_lossy().into_owned());
        let base = particle_base(source);
        let extension = ParticleExt {
            fog_params: fog.params,
            fog_volume: fog.volume.clone(),
            particles: self.buffer.clone(),
            fog_medium: medium.texels.clone(),
            ..ParticleExt::for_source(source, texture)
        };
        let handle = materials.add(ParticleMaterial { base, extension });
        // A model that loads again brings materials with new ids. What was made of those that are gone goes with its last
        // emitter: kept, every visit to a place would add to what a new buffer rebinds and a change of the fog walks.
        self.materials.retain(|id, _| standard.contains(*id));
        self.materials.insert(source_id, handle.clone());
        Some(handle)
    }
}

/// A particle system's material as drawn: always blended. NIF particles are
/// blended or additive; the rare alpha-tested or opaque one blends too (the
/// quads have no depth prepass, and the fog composite would fog an opaque
/// one a second time). Lit as a volume by the shader (non-directional, no
/// specular), so the surface lighting fields stay as authored; a
/// camera-facing quad has no back to cull.
fn particle_base(source: &StandardMaterial) -> StandardMaterial {
    let mut base = source.clone();
    if matches!(base.alpha_mode, AlphaMode::Opaque | AlphaMode::Mask(_)) {
        base.alpha_mode = AlphaMode::Blend;
    }
    base.double_sided = true;
    base.cull_mode = None;
    base
}

/// Live local-space bounds of `particles` (for frustum culling and
/// `Transparent3d` plume-centroid sorting: RO-10, RO-B).
fn particle_aabb(particles: &[mw_nif::particles::Particle]) -> Aabb {
    let Some(first) = particles.first() else {
        return Aabb::default();
    };
    let mut min = Vec3A::splat(f32::INFINITY);
    let mut max = Vec3A::splat(f32::NEG_INFINITY);
    for p in particles {
        let pos = Vec3A::from_array(p.position.to_array());
        let r = Vec3A::splat(p.size.max(0.01));
        min = min.min(pos - r);
        max = max.max(pos + r);
    }
    if !min.is_finite() || !max.is_finite() {
        let pos = Vec3A::from_array(first.position.to_array());
        return Aabb { center: pos, half_extents: Vec3A::splat(first.size.max(0.05)) };
    }
    Aabb::from_min_max(Vec3::from(min), Vec3::from(max))
}

/// `size` quads for the shader to place: four vertices each, the corner in
/// `uv`, the particle's index in `color.x`. Positions are all zero, so the
/// bounds (and the translucent sort key) sit at the particle node.
fn quad_mesh(size: u32) -> Mesh {
    let n = size as usize;
    let mut uvs = Vec::with_capacity(n * 4);
    let mut colors = Vec::with_capacity(n * 4);
    let mut indices = Vec::with_capacity(n * 6);
    for i in 0..size {
        let base = i * 4;
        #[allow(clippy::cast_precision_loss)] // sizes stay far below 2^24
        let index = i as f32;
        uvs.extend([[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
        colors.extend([[index, 0.0, 0.0, 0.0]; 4]);
        indices.extend([base, base + 2, base + 1, base, base + 3, base + 2]);
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; n * 4]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// Sorts `runs` and joins those that overlap or have at most `gap` particles between them.
fn join_runs(runs: &mut Vec<(u32, u32)>, gap: u32) {
    runs.sort_unstable();
    runs.dedup_by(|next, kept| {
        let joined = next.0 <= kept.1.saturating_add(gap);
        if joined {
            kept.1 = kept.1.max(next.1);
        }
        joined
    });
}

/// Sends this frame's particle writes to the GPU: the whole buffer through its
/// asset when it grew (a new, larger GPU buffer), else only the written runs
/// through [`ParticleUpload`].
pub(crate) fn upload_particles(
    mut buffers: ResMut<ParticleBuffers>,
    mut assets: ResMut<Assets<ShaderBuffer>>,
    mut upload: ResMut<ParticleUpload>,
    gap: Res<UploadGap>,
) {
    let ParticleUpload { buffer, runs, bytes } = &mut *upload;
    runs.clear();
    if Arc::strong_count(bytes) > 1 {
        *bytes = Arc::default(); // the render thread has not written the last ones yet
    }
    let bytes = Arc::make_mut(bytes);
    bytes.clear();
    let buffers = &mut *buffers;
    if std::mem::take(&mut buffers.resized) {
        buffers.written.clear();
        if let Some(mut asset) = assets.get_mut(&buffers.buffer) {
            asset.clear();
            asset.extend_from_slice(&buffers.data);
        }
        return;
    }
    join_runs(&mut buffers.written, gap.0);
    *buffer = buffers.buffer.id();
    for (lo, hi) in buffers.written.drain(..) {
        let words = buffers.data[lo as usize..hi as usize].as_flattened();
        let start = bytes.len();
        bytes.resize(start + size_of_val(words), 0);
        // Word by word into a slice of the right size: one plain copy once optimized.
        for (out, word) in bytes[start..].as_chunks_mut::<4>().0.iter_mut().zip(words) {
            *out = word.to_le_bytes();
        }
        runs.push((u64::from(lo) * size_of::<GpuParticle>() as u64, bytes.len() - start));
    }
}

/// Render world: this frame's [`ParticleUpload`] from the main world (only the written bytes).
pub(crate) fn extract_particle_upload(main: Extract<Res<ParticleUpload>>, mut upload: ResMut<ParticleUpload>) {
    upload.buffer = main.buffer;
    upload.runs.clone_from(&main.runs);
    upload.bytes = Arc::clone(&main.bytes);
}

/// Render world: writes [`ParticleUpload`] into the particle buffer, after
/// `prepare_assets` made or resized it. A run past the buffer (an asset
/// upload deferred this frame) is skipped: the next full upload carries it.
pub(crate) fn write_particle_upload(mut upload: ResMut<ParticleUpload>, buffers: Res<RenderAssets<GpuShaderBuffer>>, queue: Res<RenderQueue>) {
    if upload.bytes.is_empty() {
        return;
    }
    let Some(gpu) = buffers.get(upload.buffer) else { return };
    for (offset, bytes) in upload.writes() {
        if offset + bytes.len() as u64 <= gpu.buffer.size() {
            queue.write_buffer(&gpu.buffer, offset, bytes);
        }
    }
    upload.bytes = Arc::default(); // so the main thread can fill the same memory again
}

/// Keeps every [`ParticleMaterial`] matching its source (NIF material
/// controllers animate alpha, colour and UVs) and the fog volume.
pub(crate) fn sync_materials(
    mut events: MessageReader<AssetEvent<StandardMaterial>>,
    standard: Res<Assets<StandardMaterial>>,
    fog: Res<TranslucentFog>,
    buffers: Res<ParticleBuffers>,
    mut materials: ResMut<Assets<ParticleMaterial>>,
) {
    for event in events.read() {
        if let AssetEvent::Modified { id } = event
            && let (Some(handle), Some(source)) = (buffers.materials.get(id), standard.get(*id))
            && let Some(mut m) = materials.get_mut(handle)
        {
            m.base = particle_base(source);
        }
    }
    if fog.is_changed() {
        for handle in buffers.materials.values() {
            if let Some(mut m) = materials.get_mut(handle) {
                m.extension.fog_params = fog.params;
                m.extension.fog_volume = fog.volume.clone();
            }
        }
    }
}

/// Brings every emitting system's `emit` to the live emitter terms when they changed (the `render.emitters` switch, a
/// class record or slider: [`crate::emitters::generation`]). Chained after the emitter terms' own sync.
pub fn sync_flames(mut seen: Local<u64>, mut materials: ResMut<Assets<ParticleMaterial>>) {
    let generation = crate::emitters::generation();
    if *seen == generation {
        return;
    }
    *seen = generation;
    let stale: Vec<_> = materials
        .iter()
        .filter(|(_, m)| m.extension.flame.is_some() && m.extension.emit != Flame::emit(m.extension.flame.as_ref()))
        .map(|(id, _)| id)
        .collect();
    for id in stale {
        if let Some(mut m) = materials.get_mut(id) {
            m.extension.emit = Flame::emit(m.extension.flame.as_ref());
        }
    }
}

/// Frees a despawned emitter instance's slot.
pub(crate) fn release_slot(remove: On<Remove<ParticleInstance>>, instances: Query<&ParticleInstance>, mut buffers: ResMut<ParticleBuffers>) {
    if let Ok(instance) = instances.get(remove.entity) {
        buffers.release(instance.slot);
    }
}

/// On a particle node: the particle systems (indices into
/// [`NifAnimation::particles`]) it renders.
#[derive(Component, Clone, Debug, Reflect)]
#[reflect(Component)]
pub struct ParticleEmitter {
    pub animation: Handle<NifAnimation>,
    pub systems: Vec<u32>,
}

/// Runtime state of one emitter instance (a child of the particle node).
#[derive(Component)]
pub struct ParticleInstance {
    animation: Handle<NifAnimation>,
    system: usize,
    simulation: Simulation,
    /// Its run of the particle buffer, and how many particles it last wrote.
    slot: Slot,
    written: u32,
    /// Seconds added to the clock, so copies of a model differ.
    phase: f32,
    /// Back-to-front sorting, for alpha-blended (not additive) systems.
    sort: bool,
    /// Node-to-world transform at the last step, for world-space systems
    /// (`None`: paused, or not stepped yet).
    last: Option<bevy::math::Affine3A>,
    /// Which frames are its turn while it is far ([`FarRate`]): handed out one after another, so they spread evenly.
    turn: u32,
    /// Seconds since its last step (`None`: hidden, paused or new, so its next step is due at once).
    missed: Option<f32>,
    /// The emitter's [`ParticleRange`].
    range: Option<f32>,
    /// Its system's entry in the emitter's [`LiveEmitter`].
    live: Option<LiveSystem>,
    /// An actor's system: its emitter may carry an [`ActorEmitter`] gate.
    actor: bool,
    /// Live array targets, rebuilt each step.
    targets: Vec<mw_nif::particles::EmitTarget>,
}

/// On a [`ParticleEmitter`]: beyond this distance from the camera (meters)
/// its particles hide and pause. For emitters on moving actors, which no
/// visibility range covers.
#[derive(Component, Clone, Copy, Debug, Reflect)]
#[reflect(Component)]
pub struct ParticleRange(pub f32);

/// On a [`ParticleEmitter`] of an actor or a held prop: every system plays,
/// auto-play flag or not (an actor model's controllers run on its animation
/// time, nif-runtime.md "Actor parts"); the host gates them by visibility.
///
/// Emission follows the actor's animation: the host writes, per system,
/// whether its emission window is open at the current animation time (the
/// creature's `emit:` clip curves, `mw_anim::effects`). Systems it doesn't
/// list (a held torch) emit on their own controller clock, as on a placed
/// model.
#[derive(Component, Clone, Debug, Default, Reflect)]
#[reflect(Component)]
pub struct ActorEmitter {
    /// `(system, emitting)`; `system` indexes [`NifAnimation::particles`].
    pub emitting: Vec<(u32, bool)>,
}

impl ActorEmitter {
    /// Whether the host says `system` emits now (`None`: not gated).
    pub fn emits(&self, system: u32) -> Option<bool> {
        self.emitting.iter().find(|e| e.0 == system).map(|e| e.1)
    }
}

/// On a [`ParticleEmitter`]: systems that emit from where the pose puts their
/// emitter node (and, for array emitters, their [`EmitTarget`] nodes)
/// instead of from the rest transforms: a creature's joints, or a placed
/// model's keyframed nodes.
///
/// [`EmitTarget`]: mw_nif::particles::EmitTarget
#[derive(Component, Clone, Debug, Default)]
pub struct LiveEmitter {
    pub systems: Vec<LiveSystem>,
}

/// One system of a [`LiveEmitter`].
#[derive(Clone, Debug, Default)]
pub struct LiveSystem {
    /// Index into [`NifAnimation::particles`].
    pub system: u32,
    /// The emitter node (`None`: its rest transform).
    pub emitter: Option<LiveNode>,
    /// Per [`EmitTarget`] of the system, same order: the node and its parent
    /// (`None`: rest). Empty: all at rest.
    ///
    /// [`EmitTarget`]: mw_nif::particles::EmitTarget
    pub targets: Vec<(Option<LiveNode>, Option<LiveNode>)>,
}

/// A model node as placed at runtime: `offset` in the space of entity `node`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiveNode {
    pub node: Entity,
    pub offset: bevy::math::Affine3A,
}

/// On the nodes of a placed model that an animated emitter needs live:
/// the node's index in the model (`mw_nif::Model::nodes`).
#[derive(Component, Clone, Copy, Debug, Reflect)]
#[reflect(Component)]
pub struct NifNode(pub u32);

/// A node moving farther than this in one step teleported (or the floating
/// origin shifted): its world-space particles move with it.
const CARRY_MAX_STEP_M: f32 = 4.0;

#[derive(Component)]
pub(crate) struct ParticlesStarted;

/// Spawns one simulated child per particle system once the model's
/// animation asset is available.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(crate) fn start_particles(
    mut commands: Commands,
    time: Res<Time>,
    emitters: Query<
        (Entity, &ParticleEmitter, Option<&ParticleRange>, Option<&LiveEmitter>, Option<&ActorEmitter>),
        Without<ParticlesStarted>,
    >,
    parents: Query<&ChildOf>,
    roots: Query<(), With<ModelAnimation>>,
    children: Query<&Children>,
    nodes: Query<&NifNode>,
    animations: Res<Assets<NifAnimation>>,
    (standard, assets): (Res<Assets<StandardMaterial>>, Res<AssetServer>),
    mut gpu: gpu_particles::Gpu,
    (fog, medium): (Res<TranslucentFog>, Res<TranslucentMedium>),
    mut buffers: ResMut<ParticleBuffers>,
    mut materials: ResMut<Assets<ParticleMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut turns: Local<u32>,
) {
    for (entity, emitter, range, live, gate) in &emitters {
        let actor = gate.is_some();
        let Some(animation) = animations.get(&emitter.animation) else {
            continue;
        };
        let source = |index: &u32| animation.particles.get(*index as usize).and_then(|s| animation.materials.get(s.material));
        if emitter.systems.iter().filter_map(source).any(|m| !standard.contains(m)) {
            continue; // a material still loading
        }
        commands.entity(entity).try_insert(ParticlesStarted);
        // A placed model's keyframed emitter nodes, by model node index.
        let model_nodes = || {
            let root = parents.iter_ancestors(entity).find(|&a| roots.contains(a)).unwrap_or(entity);
            let found: Vec<(u32, Entity)> = children.iter_descendants(root).filter_map(|e| nodes.get(e).ok().map(|n| (n.0, e))).collect();
            found
        };
        let mut model_nodes_cache: Option<Vec<(u32, Entity)>> = None;
        for &index in &emitter.systems {
            let Some(system) = animation.particles.get(index as usize) else {
                continue;
            };
            if (!system.auto_play && !actor) || system.max_particles == 0 {
                continue; // driven by gameplay (spell effects): not yet
            }
            // Who asks it when to emit, or from where, needs the CPU's.
            let hosted = gate.is_some_and(|g| g.emits(index).is_some()) || live.is_some_and(|l| l.systems.iter().any(|s| s.system == index));
            if !hosted && let Some(burns) = gpu.emitter((&emitter.animation, animation), index, range.map(|r| r.0), &standard) {
                let (ours, effect) = burns;
                let mut child = commands.spawn((ours, Transform::IDENTITY, Visibility::Inherited, ChildOf(entity)));
                if let Some(effect) = effect {
                    child.insert(effect);
                }
                continue;
            }
            let Some(material) = animation.materials.get(system.material).and_then(|m| buffers.material(m, (&standard, &assets), (&fog, &medium), &mut materials))
            else {
                continue;
            };
            let sort = materials.get(&material).is_some_and(|m| matches!(m.base.alpha_mode, AlphaMode::Blend));
            let live = match live {
                Some(l) => l.systems.iter().find(|s| s.system == index).cloned(),
                None if system.animated_emitter && !actor => {
                    let found = model_nodes_cache.get_or_insert_with(model_nodes);
                    Some(static_live(index, system, found))
                }
                None => None,
            };
            // The model's controller clock: the phase its keyframed nodes use
            // (`animation::assign_phases`), so emission windows line up with
            // the motion.
            let phase = if system.random_start {
                seed_unit(parents.iter_ancestors(entity).last().unwrap_or(entity).to_bits()) * 600.0
            } else {
                0.0
            };
            let mut simulation = Simulation::new(u64::from(index) ^ entity.to_bits());
            let emitting = gate.and_then(|g| g.emits(index));
            simulation.prewarm(system, time.elapsed_secs() + phase, emitting);
            let aabb = particle_aabb(&simulation.particles);
            let slot = buffers.allocate(system.max_particles);
            let mesh = buffers.mesh(slot.size, &mut meshes);
            *turns = turns.wrapping_add(1);
            commands.spawn((
                ParticleInstance {
                    animation: emitter.animation.clone(),
                    system: index as usize,
                    simulation,
                    slot,
                    written: 0,
                    phase,
                    sort,
                    last: None,
                    turn: *turns,
                    missed: None,
                    range: range.map(|r| r.0),
                    live,
                    actor,
                    targets: Vec::new(),
                },
                Mesh3d(mesh),
                MeshMaterial3d(material),
                MeshTag::new(slot.first),
                // Live bounds from simulated particles (`simulate_particles`) so
                // plumes sort by their actual cloud centre instead of `(0,0,0)`.
                aabb,
                NoAutoAabb,
                // The material casts none either; without the marker every shadowed
                // light's faces list the emitter, and the lamp cache counts its
                // changing bounds as a mover that never settles (shadows2).
                bevy::light::NotShadowCaster,
                Transform::IDENTITY,
                Visibility::Inherited,
                ChildOf(entity),
            ));
        }
    }
}

/// A placed model's system whose emitter or array nodes are keyframed:
/// follows those node entities (marked [`NifNode`] by the loader).
fn static_live(index: u32, system: &mw_nif::particles::ParticleSystem, found: &[(u32, Entity)]) -> LiveSystem {
    let at = |node: usize| {
        let node = u32::try_from(node).ok()?;
        found.iter().find(|(n, _)| *n == node).map(|&(_, e)| LiveNode { node: e, offset: bevy::math::Affine3A::IDENTITY })
    };
    LiveSystem {
        system: index,
        emitter: at(system.emitter),
        targets: system.targets.iter().map(|t| (at(t.node), t.parent.and_then(at))).collect(),
    }
}

/// The nodes of `model` that [`static_live`] needs as entities.
pub(crate) fn live_nodes(model: &mw_nif::Model) -> Vec<usize> {
    let mut out: Vec<usize> = model
        .particles
        .iter()
        .filter(|s| s.animated_emitter)
        .flat_map(|s| std::iter::once(s.emitter).chain(s.targets.iter().flat_map(|t| std::iter::once(t.node).chain(t.parent))))
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Radius around an emitter node that its particles may reach (drift, rising
/// smoke), for the view test below. Generous: a false "visible" only costs a
/// step.
const PARTICLE_REACH_M: f32 = 12.0;

/// The longest step of an emitter, seconds: a slow frame loses the rest, and a far emitter never waits longer.
// tunables: const (numerical limit of the integration)
const MAX_STEP_S: f32 = 0.1;

/// Steps every emitter within reach of the camera frustum and writes its
/// particles into its buffer slot, updating its [`Aabb`] for translucent sorting.
/// Far ones only when it is their turn ([`FarRate`]).
#[allow(clippy::too_many_arguments, clippy::type_complexity)] // system parameters
pub(crate) fn simulate_particles(
    time: Res<Time>,
    animations: Res<Assets<NifAnimation>>,
    camera: Query<(&GlobalTransform, Option<&Frustum>), sf_view_bevy::GameView>,
    mut instances: Query<(&mut ParticleInstance, &mut Aabb, &ChildOf, &GlobalTransform, &InheritedVisibility, &mut Visibility)>,
    actor_gates: Query<&ActorEmitter>,
    nodes: Query<&GlobalTransform>,
    mut buffers: ResMut<ParticleBuffers>,
    far: Res<FarRate>,
    mut frame: Local<u32>,
) {
    let Ok((camera, frustum)) = camera.single() else {
        return;
    };
    *frame = frame.wrapping_add(1);
    let dt = time.delta_secs().min(MAX_STEP_S);
    let now = time.elapsed_secs();
    for (mut instance, mut aabb, parent, global, visible, mut visibility) in &mut instances {
        if let Some(range) = instance.range {
            let far = global.translation().distance_squared(camera.translation()) > range * range;
            visibility.set_if_neq(if far { Visibility::Hidden } else { Visibility::Inherited });
            if far {
                (instance.last, instance.missed) = (None, None);
                continue;
            }
        }
        let reach = Sphere { center: Vec3A::from(global.translation()), radius: PARTICLE_REACH_M };
        if !visible.get() || frustum.is_some_and(|f| !f.intersects_sphere(&reach, true)) {
            (instance.last, instance.missed) = (None, None);
            continue;
        }
        let dt = if far.every > 1 {
            let owed = instance.missed.unwrap_or(0.0) + dt;
            let near = global.translation().distance_squared(camera.translation()) <= far.from_m * far.from_m;
            // Particles left behind by a moving node must be carried every frame, or they would jump with it.
            let moved = instance.last.is_some_and(|last| last != global.affine());
            let due = near || moved || instance.missed.is_none() || owed + dt > MAX_STEP_S || frame.wrapping_add(instance.turn).is_multiple_of(far.every);
            instance.missed = Some(if due { 0.0 } else { owed });
            if !due {
                continue;
            }
            owed.min(MAX_STEP_S)
        } else {
            instance.missed = None;
            dt
        };
        let Some(system) = animations.get(&instance.animation).and_then(|a| a.particles.get(instance.system)) else {
            continue;
        };
        let instance = &mut *instance;
        if !system.local_space && !carry(instance, global.affine()) {
            continue; // collapsed: a hidden actor joint scales its subtree to zero
        }
        let index = u32::try_from(instance.system).unwrap_or(u32::MAX);
        let gated = if instance.actor { actor_gates.get(parent.parent()).ok().and_then(|g| g.emits(index)) } else { None };
        let emitting = gated.unwrap_or_else(|| system.emits_at(now + instance.phase));
        // Live nodes: where the pose puts them now, in this node's space.
        let to_node = global.affine().inverse();
        let place = |l: &LiveNode| nodes.get(l.node).ok().map(|g| to_nif(to_node * g.affine() * l.offset));
        let mut emitter = system.emitter_transform;
        instance.targets.clear();
        if let Some(live) = &instance.live {
            if let Some(at) = live.emitter.as_ref().and_then(place) {
                emitter = at;
            }
            for (rest, (node, parent)) in system.targets.iter().zip(&live.targets) {
                let transform = node.as_ref().and_then(place).unwrap_or(rest.transform);
                let parent_origin = match (parent, rest.parent) {
                    (Some(p), _) => place(p).map_or(rest.parent_origin, |a| a.translation.into()),
                    (None, Some(_)) => rest.parent_origin,
                    (None, None) => transform.translation.into(),
                };
                instance.targets.push(mw_nif::particles::EmitTarget { transform, parent_origin, ..*rest });
            }
        }
        let ParticleInstance { simulation, targets, .. } = &mut *instance;
        simulation.step(system, dt, emitting, emitter, targets);

        let particles = &mut instance.simulation.particles;
        if instance.sort {
            // Back to front within the emitter (the shader keeps the order).
            let eye = to_node.transform_point3(camera.translation());
            let distance = |p: &nif_glam::Vec3| (Vec3::from_array(p.to_array()) - eye).length_squared();
            particles.sort_by(|a, b| distance(&b.position).total_cmp(&distance(&a.position)));
        }
        buffers.write(instance.slot, particles, &mut instance.written);
        let next_aabb = particle_aabb(particles);
        aabb.set_if_neq(next_aabb);
    }
}

/// Moves a world-space system's particles by its node's motion since the
/// last step. `false`: the node is degenerate (scale zero) and can't host
/// particles this frame.
fn carry(instance: &mut ParticleInstance, now: bevy::math::Affine3A) -> bool {
    if now.matrix3.determinant().abs() < 1e-9 {
        instance.last = None;
        return false;
    }
    if let Some(before) = instance.last.replace(now)
        && before != now
        && before.translation.distance(now.translation) < CARRY_MAX_STEP_M
    {
        let delta = now.inverse() * before;
        instance.simulation.carry(nif_glam::Affine3A::from_cols_array(&delta.to_cols_array()));
    }
    true
}

fn to_nif(a: bevy::math::Affine3A) -> nif_glam::Affine3A {
    nif_glam::Affine3A::from_cols_array(&a.to_cols_array())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mw_nif::particles::{EmitTarget, Particle, ParticleSystem};

    /// A fire whose model loads anew at every visit leaves no particle material behind.
    #[test]
    fn the_particle_materials_of_models_that_are_gone_are_given_back() {
        let mut app = App::new();
        app.add_plugins((bevy::app::TaskPoolPlugin::default(), AssetPlugin::default())).init_asset::<ShaderBuffer>();
        let server = app.world().resource::<AssetServer>().clone();
        let mut buffers = ParticleBuffers::from_world(app.world_mut());
        let (mut standard, mut made) = (Assets::<StandardMaterial>::default(), Assets::<ParticleMaterial>::default());
        let fog = TranslucentFog { volume: Handle::default(), params: Vec4::ZERO };
        let medium = TranslucentMedium { texels: Handle::default() };
        for visit in 0..10 {
            let source = standard.add(StandardMaterial::default());
            let first = buffers.material(&source, (&standard, &server), (&fog, &medium), &mut made).expect("the source is there");
            let again = buffers.material(&source, (&standard, &server), (&fog, &medium), &mut made);
            assert_eq!(again.as_ref(), Some(&first), "visit {visit}: shared while the model is there");
            assert_eq!(buffers.materials.len(), 1, "visit {visit}: only this visit's");
            standard.remove(source.id());
        }
    }

    #[test]
    #[allow(clippy::float_cmp, reason = "the buffer holds the written floats bit for bit")]
    fn slots_share_sizes_reuse_freed_runs_and_clear_stale_particles() {
        let mut buffers = ParticleBuffers {
            buffer: Handle::default(),
            data: Vec::new(),
            end: 0,
            resized: false,
            written: Vec::new(),
            free: HashMap::new(),
            meshes: HashMap::new(),
            materials: HashMap::new(),
        };
        let a = buffers.allocate(20);
        let b = buffers.allocate(3);
        assert_eq!((a, b), (Slot { first: 0, size: 32 }, Slot { first: 32, size: 4 }));
        assert_eq!(buffers.data.len(), BUFFER_CHUNK, "grows in chunks");

        let p = |x: f32| Particle {
            position: nif_glam::Vec3::new(x, 2.0, 3.0),
            velocity: nif_glam::Vec3::ZERO,
            age: 0.0,
            lifetime: 1.0,
            size: 0.5,
            color: nif_glam::Vec4::new(0.1, 0.2, 0.3, 0.4),
            angle: 1.5,
        };
        let mut written = 0;
        buffers.write(b, &[p(1.0), p(7.0)], &mut written);
        assert_eq!(written, 2);
        // Colour keys go to the GPU as stored, like model vertex colours.
        assert_eq!(buffers.data[33].map(f32::from_bits)[..9], [7.0, 2.0, 3.0, 0.5, 0.1, 0.2, 0.3, 0.4, 1.5]);
        buffers.write(b, &[p(1.0)], &mut written);
        assert_eq!(buffers.data[33], [0; 12], "a particle that died draws nothing");

        buffers.release(b);
        let c = buffers.allocate(4);
        assert_eq!(c, b, "a freed slot of the same size is reused");
        assert_eq!(buffers.data[32], [0; 12], "and cleared");
        assert_eq!(buffers.allocate(2000).first, 36);
        assert_eq!(buffers.data.len(), 3 * BUFFER_CHUNK);
    }

    #[test]
    fn particles_always_blend_without_a_prepass() {
        for mode in [AlphaMode::Opaque, AlphaMode::Mask(0.5), AlphaMode::Blend] {
            let source = StandardMaterial { alpha_mode: mode, ..default() };
            let base = particle_base(&source);
            assert_eq!(base.alpha_mode, AlphaMode::Blend, "{mode:?}");
            assert!(base.diffuse_transmission.abs() < f32::EPSILON, "no surface-lighting hack: lit as a volume");
            assert!(base.cull_mode.is_none());
        }
        let flame = particle_base(&StandardMaterial { alpha_mode: AlphaMode::Add, ..default() });
        assert_eq!(flame.alpha_mode, AlphaMode::Add, "additive stays additive");
        assert!(!<ParticleExt as MaterialExtension>::enable_prepass());
        assert!(!<ParticleExt as MaterialExtension>::enable_shadows());
    }

    /// "Fully lit" (nits) as the shader sets it, `1 / view.exposure` (exposed
    /// units), at the calibrated exposure [`crate::SCENE_EV100`] (Bevy's
    /// exposure `2^-EV100 / 1.2`): the [`crate::emissive_nits`] of that EV.
    fn fully_lit() -> f32 {
        1.0 / ((-crate::SCENE_EV100).exp2() / 1.2)
    }

    /// A placed torch light (radius 256 units, in meters) as
    /// `LightCalibration::point_light` sets it: the white-face luminance at
    /// `d` m in units of "fully lit" ([`fully_lit`]), through Bevy's
    /// inverse-square falloff and range window (`getDistanceAttenuation` in
    /// `pbr_lighting.wesl`).
    fn torch_at(d: f32) -> f32 {
        let calibration = crate::lights::LightCalibration::default();
        let radius = 256.0 * 0.014_287_5; // units to meters, as lights.rs
        let candela = calibration.lumens_per_radius_sq * radius * radius / (4.0 * std::f32::consts::PI);
        let range = calibration.reach(radius).unshadowed;
        let window = (1.0 - (d * d / (range * range)).powi(2)).clamp(0.0, 1.0).powi(2);
        candela * window / (d * d).max(1e-4) / std::f32::consts::PI / fully_lit()
    }

    /// The night exterior's own light on a white face in units of "fully
    /// lit": the ambient floor (`night_ambient_nits` × the sky's blue
    /// ambient, luminance ~0.65) plus a full moon (~1.2x the floor, lights.rs
    /// `FULL_MOONLIGHT_FLOOR_RATIO`).
    fn night_scene() -> f32 {
        let floor = crate::lights::LightCalibration::default().night_ambient_nits * 0.65;
        2.2 * floor / fully_lit()
    }

    #[test]
    fn smoke_beside_its_torch_saturates_to_its_texture() {
        let tint = Vec3::splat(0.302); // `tx_smokealpha00` smoke's grey key
        let night = Vec3::splat(night_scene());
        // Morrowind's clamp of the sum: the puff shows its plain texture
        // (tint × factor = 1) as long as tint × (scene + lamps) reaches 1.
        for d in [0.05, 0.5, 1.5] {
            let lit = tint * saturated_light(night, Vec3::splat(torch_at(d)), tint);
            assert!((lit - Vec3::ONE).abs().max_element() < 1e-4, "at {d} m: {lit} is not the plain texture");
        }
        // Below the clamp the lights add up exactly and keep their hue.
        let warm = Vec3::new(1.0, 0.6, 0.3);
        for d in [6.0, 10.0] {
            let lamps = warm * torch_at(d);
            let factor = saturated_light(night, lamps, tint);
            assert!((factor - (night + lamps)).abs().max_element() < 1e-5, "at {d} m: {factor}");
        }
        // By day the scene's own light is far past "fully lit": kept, never clamped dark.
        let day = Vec3::splat(40.0);
        let factor = saturated_light(day, Vec3::splat(torch_at(0.05)), tint);
        assert!((factor - day).abs().max_element() < 1e-4, "{factor}");
        // Sane everywhere: finite, never below the scene, monotone in the lamps, a black key too.
        assert!(saturated_light(night, Vec3::splat(1e6), Vec3::ZERO).is_finite());
        let mut last = Vec3::ZERO;
        for i in 0..=400 {
            #[allow(clippy::cast_precision_loss)] // small test index
            let lamps = warm * (i as f32 / 40.0);
            let factor = saturated_light(night, lamps, tint);
            assert!(factor.is_finite() && factor.cmpge(night).all());
            assert!((tint * factor).cmple(Vec3::splat(1.0 + 1e-5)).all(), "never past fully lit: {factor}");
            assert!(factor.cmpge(last).all(), "monotone in the light");
            last = factor;
        }
    }

    #[test]
    #[ignore = "measurement: smoke radiance above a placed torch at night, old surface path vs volume paths"]
    fn print_torch_smoke_radiance() {
        // Displayed value of a white texel (1 = "fully lit" white at SCENE_EV100),
        // directly above a white torch, at night, at the calibrated exposure and
        // at the night exterior's exposure floor (lamps read 2^(7 - 3.5) ≈ 11x there).
        let calibration = crate::lights::LightCalibration::default();
        let floor_gain = (crate::SCENE_EV100 - calibration.exposure_floor_ev100).exp2();
        let scene = night_scene();
        let key = 0.302_f32; // smoke's grey NiColorData key, as stored
        let key_srgb_decoded = 0.0745_f32; // yesterday's sRGB -> linear conversion of it
        println!("night scene light {scene:.4} x fully lit; exposure-floor gain {floor_gain:.2}x");
        println!("     d |  lamp S | old surface (dt 0.5, uncapped) | per-lamp cap, sRGB key | per-lamp cap, raw key | sum clamp, raw key (now)");
        for d in [0.5_f32, 1.5, 3.0] {
            let s = torch_at(d);
            // The committed path: StandardMaterial, diffuse_transmission 0.5,
            // normal up; a torch below lights the transmitted back face (half
            // the albedo, N·L = 1, no clamp); ambient on both faces (1x albedo).
            let old = key * (scene + 0.5 * s);
            // The first RO-B volume path: each lamp `min(s, 1)` (its whitening
            // floor is 1 here), with the sRGB-decoded key, then the raw one.
            let capped = scene + s.min(1.0);
            let srgb_key = key_srgb_decoded * capped;
            let raw_key = key * capped;
            let new = key * saturated_light(Vec3::splat(scene), Vec3::splat(s), Vec3::splat(key)).x;
            // The fixed-nits paths read `floor_gain` brighter at the floor. "Now" saturates in
            // exposed units (`1 / view.exposure`): its lights read `floor_gain` times more
            // "fully lit" there, and the clamp still caps the display at the plain texture.
            let new_f = key * saturated_light(Vec3::splat(scene * floor_gain), Vec3::splat(s * floor_gain), Vec3::splat(key)).x;
            let (old_f, srgb_f, raw_f) = (old * floor_gain, srgb_key * floor_gain, raw_key * floor_gain);
            println!(
                "{d:4.1} m | {s:7.2} | {old:7.3} / floor {old_f:7.3} | {srgb_key:7.3} / floor {srgb_f:7.3} | {raw_key:7.3} / floor {raw_f:7.3} | {new:7.3} / floor {new_f:7.3}"
            );
        }
    }

    #[test]
    fn keyframed_emitters_follow_their_tagged_nodes() {
        let target = EmitTarget { node: 4, parent: Some(3), transform: nif_glam::Affine3A::IDENTITY, parent_origin: nif_glam::Vec3::ZERO };
        let moving = ParticleSystem { emitter: 2, targets: vec![target], animated_emitter: true, ..Default::default() };
        let still = ParticleSystem { emitter: 7, ..Default::default() };
        let model = mw_nif::Model { particles: vec![moving.clone(), still], ..Default::default() };
        assert_eq!(live_nodes(&model), [2, 3, 4], "only animated systems' nodes are tagged");

        let mut world = World::new();
        let [emitter, parent] = [world.spawn_empty().id(), world.spawn_empty().id()];
        let live = static_live(0, &moving, &[(2, emitter), (3, parent)]);
        assert_eq!(live.emitter.map(|l| l.node), Some(emitter));
        assert_eq!(live.targets.len(), 1);
        assert!(live.targets[0].0.is_none(), "untagged target: rest pose");
        assert_eq!(live.targets[0].1.map(|l| l.node), Some(parent));
    }

    #[test]
    fn plume_aabb_tracks_live_particle_centroid_and_radius() {
        assert_eq!(particle_aabb(&[]), Aabb::default());
        let puff = |y: f32, size: f32| Particle {
            position: nif_glam::Vec3::new(0.0, y, 0.0),
            velocity: nif_glam::Vec3::ZERO,
            age: 0.0,
            lifetime: 1.0,
            size,
            color: nif_glam::Vec4::ONE,
            angle: 0.0,
        };
        let bounds = particle_aabb(&[puff(1.0, 0.5), puff(5.0, 1.5)]);
        assert!((Vec3::from(bounds.center) - Vec3::new(0.0, 3.5, 0.0)).length() < 1e-5);
        assert!((Vec3::from(bounds.half_extents) - Vec3::new(1.5, 3.0, 1.5)).length() < 1e-5);
    }

    /// An emitter's range and culling count from the game's camera; an off-screen one changes neither.
    #[test]
    fn particles_follow_the_game_view_next_to_an_offscreen_camera() {
        let mut app = App::new();
        app.init_resource::<Time>().insert_resource(Assets::<NifAnimation>::default()).insert_resource(ParticleBuffers {
            buffer: Handle::default(),
            data: Vec::new(),
            end: 0,
            resized: false,
            written: Vec::new(),
            free: HashMap::new(),
            meshes: HashMap::new(),
            materials: HashMap::new(),
        });
        app.init_resource::<FarRate>().add_systems(Update, simulate_particles);
        let (near, far) = (GlobalTransform::from_xyz(0.0, 0.0, 1.0), GlobalTransform::from_xyz(0.0, 0.0, 100.0));
        let world = app.world_mut();
        let game = world.spawn((Camera3d::default(), near)).id();
        let studio = world.spawn((Camera3d::default(), sf_view_bevy::Offscreen, far)).id();
        let emitter = world.spawn_empty().id();
        let instance = ParticleInstance {
            animation: Handle::default(),
            system: 0,
            simulation: Simulation::new(0),
            slot: Slot { first: 0, size: 1 },
            written: 0,
            phase: 0.0,
            sort: false,
            last: None,
            turn: 0,
            missed: None,
            range: Some(5.0),
            live: None,
            actor: false,
            targets: Vec::new(),
        };
        let e = world.spawn((instance, Aabb::default(), ChildOf(emitter), GlobalTransform::IDENTITY, InheritedVisibility::VISIBLE, Visibility::Inherited)).id();
        for active in [true, false] {
            app.world_mut().get_mut::<Camera>(studio).unwrap().is_active = active;
            for (at, other, want) in [(near, far, Visibility::Inherited), (far, near, Visibility::Hidden)] {
                *app.world_mut().get_mut::<GlobalTransform>(game).unwrap() = at;
                *app.world_mut().get_mut::<GlobalTransform>(studio).unwrap() = other;
                app.update();
                assert_eq!(app.world().get::<Visibility>(e), Some(&want), "offscreen camera active: {active}");
            }
        }
    }
}

#[cfg(test)]
#[path = "particles_upload_tests.rs"]
mod upload_tests;

#[cfg(test)]
#[path = "particles_far_tests.rs"]
mod far_tests;

#[cfg(test)]
#[path = "particles_switch_tests.rs"]
mod switch_tests;
