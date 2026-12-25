//! Prints with the shape of the foot (foot-shapes.md): the fine ring beside the trail ring
//! ([`crate::trail`]), sharp near the camera, holding what [`PrintMark`]s press.
//!
//! - **Main world** ([`update_prints`]): the host fills [`PrintShapes`] from its records and writes
//!   a [`PrintMark`] beside the `TrailStamp` of a foot whose body carries a [`FootShape`]. The
//!   marks go into the memory (`sf_surface::print::Memory`), the uniform gets the ring's placement
//!   (`print`, `print_cells`; zero: no print near, one branch per pixel).
//! - **Render world** ([`PrintGpu`]): the memory tells what the ring lacks; one compute pass
//!   (`prints.wgsl`, twin `sf_surface::print::print_texel_update`) beside the trail pass brings it
//!   up to date. Mesh-view binding 58 holds the ring. The textures are made when the first print
//!   is near.
//!
//! Presentation only: prints never feed gameplay.

use std::num::NonZeroU64;

use bevy_app::App;
use bevy_asset::{Assets, Handle, uuid_handle};
use bevy_core_pipeline::schedule::camera_driver;
use bevy_ecs::prelude::*;
use bevy_math::{DVec2, IVec2, IVec4, Vec2, Vec4};
use bevy_render::diagnostic::RecordDiagnostics;
use bevy_render::render_resource::binding_types::{texture_2d, texture_2d_array, texture_storage_2d, uniform_buffer_sized};
use bevy_render::render_resource::{
    BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, BufferInitDescriptor, BufferUsages, CachedComputePipelineId,
    ComputePassDescriptor, ComputePipelineDescriptor, Extent3d, PipelineCache, ShaderStages, StorageTextureAccess, TextureDataOrder,
    TextureDescriptor, TextureDimension, TextureFormat, TextureSampleType, TextureUsages, TextureView, TextureViewDescriptor,
    TextureViewDimension,
};
use bevy_render::renderer::{RenderContext, RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue};
use bevy_render::{Extract, Render, RenderStartup, RenderSystems};
use bevy_shader::Shader;
use bevy_transform::components::GlobalTransform;
use sf_coords::WorldPos;
use sf_records::RecordId;
use sf_surface::print::{
    Held, Look, Memory, PICTURE_SIZE, PRINT_PARAM_SLOTS, PRINT_RING_SIZE, PRINT_TEXEL_M, Picture, PrintPass, PrintShape, print_window_min,
};
use sf_surface::trail::STAMP_RANGE_M;
use sf_tunables::{Def, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;

use crate::trail::{TrailFrame, TrailPassSystems};
use crate::{SurfaceOrigin, SurfaceUniform, SurfaceWeatherCamera};

const PRINTS_SHADER: Handle<Shader> = uuid_handle!("b1f3c7e2-4a86-4d15-9c0e-73d25a9e6f41");
const FORMAT: TextureFormat = TextureFormat::Rgba16Float;

/// `surface.prints.enabled`: [`PrintSettings::on`].
// spec: superfargoth/docs/specs/foot-shapes.md
pub const PRINTS_ENABLED: Def<bool> = def!(bool "surface.prints.enabled" = false)
    .help("Prints in snow and ash near the camera show the foot that made them: boot, bare foot, paw, claw or hoof, left and right (off: a plain oval)")
    .source(Source::Owner("2026-12-25"));

/// `surface.prints.memory`: [`PrintSettings::memory`].
pub const PRINTS_MEMORY: Def<i64> = def!(int "surface.prints.memory" = 1024)
    .range(64, 8192)
    .unit(Unit::Count)
    .help("How many of the last shaped prints are remembered: they are there again when you come back, unless snow filled them")
    .source(Source::Guess);

/// `surface.prints.relief`: [`PrintSettings::relief`].
pub const PRINTS_RELIEF: Def<f32> = def!(float "surface.prints.relief" = 1.0)
    .range(0.0, 3.0)
    .unit(Unit::Ratio)
    .help("How clearly toes and treads stand out at the bottom of a print (0: a smooth sole, 1: as the shape's file says)")
    .source(Source::Guess);

/// `surface.prints.scale`: [`PrintSettings::scale`].
pub const PRINTS_SCALE: Def<f32> = def!(float "surface.prints.scale" = 1.0)
    .range(0.5, 2.0)
    .unit(Unit::Ratio)
    .help("Size of shaped prints against the foot that makes them (1: as the shape's file says)")
    .source(Source::Guess);

/// The live values of this module's tunables.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct PrintSettings {
    pub on: bool,
    pub memory: i64,
    pub relief: f32,
    pub scale: f32,
}

impl Default for PrintSettings {
    fn default() -> Self {
        Self {
            on: PRINTS_ENABLED.default_value(),
            memory: PRINTS_MEMORY.default_value(),
            relief: PRINTS_RELIEF.default_value(),
            scale: PRINTS_SCALE.default_value(),
        }
    }
}

/// The print a body's feet leave (a `sf.surface.print` record), on the animator's entity; the
/// host's rules fill it. Without one its feet leave the plain oval only.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct FootShape {
    pub shape: RecordId,
    /// This body's feet against the shape's own size, before the body's scale.
    pub size: f32,
}

/// A planted foot with a shape, written beside its [`crate::TrailStamp`]. Presentation only.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct PrintMark {
    pub at: WorldPos,
    /// Facing on the ground (world X, Z). Zero: +X.
    pub forward: Vec2,
    /// The `TrailStamp`'s half extents (m): the oval this print stands in for near the camera.
    pub half_m: Vec2,
    /// Body scale: the shape's own size times this.
    pub scale: f32,
    /// Depth as a share of the cover depth.
    pub depth: f32,
    pub shape: RecordId,
    pub left: bool,
}

/// The shapes prints can have. An id keeps its picture's index for good: remembered prints name it.
#[derive(Resource, Clone, Debug, Default)]
pub struct PrintShapes {
    ids: Vec<RecordId>,
    pictures: Vec<Picture>,
    version: u64,
}

impl PrintShapes {
    /// Takes the records as they are now (load, a saved file); returns the ids that draw nothing
    /// (no size, no parts). A shape no longer named keeps its last picture.
    pub fn set<'a>(&mut self, shapes: impl IntoIterator<Item = (RecordId, &'a PrintShape)>) -> Vec<RecordId> {
        let mut empty = Vec::new();
        for (id, shape) in shapes {
            let Some(picture) = Picture::of(shape) else {
                empty.push(id);
                continue;
            };
            match self.ids.iter().position(|i| *i == id) {
                Some(i) if self.pictures[i] == picture => {}
                Some(i) => {
                    self.pictures[i] = picture;
                    self.version += 1;
                }
                None => {
                    self.ids.push(id);
                    self.pictures.push(picture);
                    self.version += 1;
                }
            }
        }
        empty
    }

    pub fn index(&self, id: &RecordId) -> Option<usize> {
        self.ids.iter().position(|i| i == id)
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }
}

/// The prints and where the ring stands this frame (main world, extracted).
#[derive(Resource, Clone, Debug, Default)]
pub struct PrintFrame {
    /// A shaped print reaches the ring: it is placed and drawn.
    pub on: bool,
    pub memory: Memory,
    pub min: IVec2,
    pub depth_m: f32,
    look: Option<Look>,
}

/// Takes the marks into the memory, fills them with what fell and places the ring (after
/// `trail::update_trails`, whose depth and refill it shares).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn update_prints(
    settings: Res<PrintSettings>,
    shapes: Res<PrintShapes>,
    trail: Res<TrailFrame>,
    origin: Res<SurfaceOrigin>,
    cameras: Query<&GlobalTransform, With<SurfaceWeatherCamera>>,
    mut marks: MessageReader<PrintMark>,
    mut frame: ResMut<PrintFrame>,
    mut uniform: ResMut<SurfaceUniform>,
) {
    let (mut place, mut cells) = (Vec4::ZERO, IVec4::ZERO);
    let camera = cameras.iter().next().map(GlobalTransform::translation);
    let cut = trail.on && trail.depth_m > 0.0;
    if cut && !frame.memory.is_empty() {
        frame.memory.fill(trail.refill_m, trail.depth_m);
    }
    let on = settings.on && cut;
    if let Some(camera) = camera.filter(|_| on) {
        for m in marks.read() {
            let near = origin.0.delta_f32(m.at).distance(camera) <= STAMP_RANGE_M;
            let (Some(picture), true) = (shapes.index(&m.shape), near && m.depth > 0.0 && m.scale > 0.0) else { continue };
            let at = m.at.to_f64();
            let axis = m.forward.try_normalize().unwrap_or(Vec2::X);
            let limit = settings.memory.max(1) as usize;
            frame.memory.add(DVec2::new(at.x, at.z), axis, m.half_m, m.scale, m.depth.min(1.0), picture as u32, m.left, limit);
        }
        let world = origin.0.offset(camera).to_f64();
        let o = origin.0.to_f64();
        let look = Look { scale: settings.scale, relief: settings.relief, origin: DVec2::new(o.x, o.z) };
        frame.min = print_window_min(DVec2::new(world.x, world.z));
        frame.depth_m = trail.depth_m;
        frame.look = Some(look);
        frame.on = frame.memory.near(frame.min, &look, &shapes.pictures);
        if frame.on {
            let corner = (frame.min.as_dvec2() * PRINT_TEXEL_M - look.origin).as_vec2();
            place = Vec4::new(corner.x, corner.y, (1.0 / PRINT_TEXEL_M) as f32, 0.0);
            let first = frame.min.rem_euclid(IVec2::splat(PRINT_RING_SIZE));
            cells = IVec4::new(first.x, first.y, PRINT_RING_SIZE, 0);
        }
    } else {
        marks.clear();
        if frame.on {
            frame.on = false;
        }
    }
    if uniform.print != place || uniform.print_cells != cells {
        uniform.print = place;
        uniform.print_cells = cells;
    }
}

// -- render world ----------------------------------------------------------------------------

struct Rings {
    sampled: [TextureView; 2],
    storage: [TextureView; 2],
}

/// What was pressed with: any change presses every remembered print again.
#[derive(Clone, Copy, PartialEq)]
struct Epoch {
    shapes: u64,
    scale: f32,
    relief: f32,
    depth_m: f32,
}

/// Render world: the two rings (made with the first print), the pictures and the pass.
#[derive(Resource)]
pub(crate) struct PrintGpu {
    empty: TextureView,
    rings: Option<Rings>,
    current: usize,
    held: Held,
    epoch: Option<Epoch>,
    /// The ring holds this frame's window.
    ready: bool,
    pictures: Option<(u64, TextureView)>,
    layout: BindGroupLayoutDescriptor,
    pipeline: CachedComputePipelineId,
    pending: Option<PrintPass>,
    group: Option<BindGroup>,
}

impl PrintGpu {
    /// What the lit materials bind (mesh-view binding 58).
    pub fn view(&self) -> &TextureView {
        self.rings.as_ref().map_or(&self.empty, |r| &r.sampled[self.current])
    }

    /// Whether that ring holds the window the uniform places.
    pub fn ready(&self) -> bool {
        self.ready
    }
}

fn texture(device: &RenderDevice, label: &'static str, edge: u32, usage: TextureUsages) -> [TextureView; 2] {
    let texture = device.create_texture(&TextureDescriptor {
        label: Some(label),
        size: Extent3d { width: edge, height: edge, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: FORMAT,
        usage,
        view_formats: &[],
    });
    [texture.create_view(&TextureViewDescriptor::default()), texture.create_view(&TextureViewDescriptor::default())]
}

impl FromWorld for PrintGpu {
    fn from_world(world: &mut World) -> Self {
        let [empty, _] = texture(world.resource::<RenderDevice>(), "surface_prints_none", 1, TextureUsages::TEXTURE_BINDING);
        let layout = BindGroupLayoutDescriptor::new(
            "surface_prints",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::COMPUTE,
                (
                    uniform_buffer_sized(false, NonZeroU64::new((PRINT_PARAM_SLOTS * 16) as u64)),
                    texture_2d(TextureSampleType::Float { filterable: false }),
                    texture_storage_2d(FORMAT, StorageTextureAccess::WriteOnly),
                    texture_2d_array(TextureSampleType::Float { filterable: false }),
                ),
            ),
        );
        let pipeline = world.resource::<PipelineCache>().queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some("surface_prints".into()),
            layout: vec![layout.clone()],
            shader: PRINTS_SHADER,
            entry_point: Some("main".into()),
            zero_initialize_workgroup_memory: false,
            ..ComputePipelineDescriptor::default()
        });
        Self {
            empty,
            rings: None,
            current: 0,
            held: Held::default(),
            epoch: None,
            ready: false,
            pictures: None,
            layout,
            pipeline,
            pending: None,
            group: None,
        }
    }
}

fn picture_array(device: &RenderDevice, queue: &RenderQueue, pictures: &[Picture]) -> TextureView {
    #[allow(clippy::cast_possible_truncation)]
    let (edge, layers) = (PICTURE_SIZE as u32, pictures.len() as u32);
    let bytes: Vec<u8> = pictures.iter().flat_map(|p| p.texels.iter().flatten().copied()).collect();
    device
        .create_texture_with_data(
            queue,
            &TextureDescriptor {
                label: Some("surface_print_pictures"),
                size: Extent3d { width: edge, height: edge, depth_or_array_layers: layers },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Rg8Unorm,
                usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
                view_formats: &[],
            },
            TextureDataOrder::LayerMajor,
            &bytes,
        )
        .create_view(&TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..TextureViewDescriptor::default() })
}

/// Decides this frame's pass and flips the rings (before `render::extract_view` binds the current
/// one).
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn extract(
    frame: Extract<Res<PrintFrame>>,
    shapes: Extract<Res<PrintShapes>>,
    gpu: Option<ResMut<PrintGpu>>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let Some(mut gpu) = gpu else { return };
    if gpu.pending.take().is_some() || gpu.group.take().is_some() {
        // Last frame's pass never ran: its ring holds nothing valid.
        gpu.held = Held::default();
    }
    gpu.ready = false;
    let Some(look) = frame.look.filter(|_| frame.on) else { return };
    if cache.get_compute_pipeline(gpu.pipeline).is_none() {
        return;
    }
    let epoch = Epoch { shapes: shapes.version, scale: look.scale, relief: look.relief, depth_m: frame.depth_m };
    if gpu.epoch != Some(epoch) {
        gpu.epoch = Some(epoch);
        gpu.held = Held::default();
    }
    if gpu.pictures.as_ref().is_none_or(|(v, _)| *v != shapes.version) {
        gpu.pictures = Some((shapes.version, picture_array(&device, &queue, &shapes.pictures)));
    }
    if gpu.rings.is_none() {
        let usage = TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING;
        let [a, a_storage] = texture(&device, "surface_prints_ring_a", PRINT_RING_SIZE.unsigned_abs(), usage);
        let [b, b_storage] = texture(&device, "surface_prints_ring_b", PRINT_RING_SIZE.unsigned_abs(), usage);
        gpu.rings = Some(Rings { sampled: [a, b], storage: [a_storage, b_storage] });
    }
    if let Some((pass, held)) = frame.memory.pass(gpu.held, frame.min, frame.depth_m, &look, &shapes.pictures) {
        gpu.current ^= 1;
        gpu.held = held;
        gpu.pending = Some(pass);
    }
    gpu.ready = true;
}

#[allow(clippy::needless_pass_by_value)]
fn prepare(gpu: Option<ResMut<PrintGpu>>, device: Res<RenderDevice>, cache: Res<PipelineCache>) {
    let Some(mut gpu) = gpu else { return };
    let Some(pass) = gpu.pending.take() else { return };
    let (Some(rings), Some((_, pictures))) = (&gpu.rings, &gpu.pictures) else { return };
    let bytes: Vec<u8> = pass.slots().iter().flatten().flat_map(|w| w.to_le_bytes()).collect();
    let params = device.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("surface_prints_params"),
        contents: &bytes,
        usage: BufferUsages::UNIFORM,
    });
    let group = device.create_bind_group(
        "surface_prints",
        &cache.get_bind_group_layout(&gpu.layout),
        &BindGroupEntries::sequential((params.as_entire_binding(), &rings.sampled[gpu.current ^ 1], &rings.storage[gpu.current], pictures)),
    );
    gpu.group = Some(group);
}

/// The ring pass, before any camera renders.
fn print_pass(gpu: Option<ResMut<PrintGpu>>, cache: Res<PipelineCache>, mut ctx: RenderContext) {
    let Some(mut gpu) = gpu else { return };
    let Some(pipeline) = cache.get_compute_pipeline(gpu.pipeline) else { return };
    let Some(group) = gpu.group.take() else { return };
    let groups = PRINT_RING_SIZE.unsigned_abs().div_ceil(8);
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some("surface_prints"), timestamp_writes: None });
    let span = diagnostics.pass_span(&mut pass, "surface_prints");
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &group, &[]);
    pass.dispatch_workgroups(groups, groups, 1);
    span.end(&mut pass);
}

pub(crate) fn build(app: &mut App) {
    type S = PrintSettings;
    app.init_resource::<PrintSettings>().init_resource::<PrintShapes>().init_resource::<PrintFrame>().add_message::<PrintMark>();
    let _ = app.add_tunable(&PRINTS_ENABLED).bind_resource(|s: &mut S, v| s.on = v);
    let _ = app.add_tunable(&PRINTS_MEMORY).bind_resource(|s: &mut S, v| s.memory = v);
    let _ = app.add_tunable(&PRINTS_RELIEF).bind_resource(|s: &mut S, v| s.relief = v);
    let _ = app.add_tunable(&PRINTS_SCALE).bind_resource(|s: &mut S, v| s.scale = v);
}

pub(crate) fn build_render(app: &mut App) {
    if let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<Shader>>() {
        shaders
            .insert(&PRINTS_SHADER, Shader::from_wgsl(include_str!("prints.wgsl"), "embedded://sf_surface_bevy/prints.wgsl"))
            .expect("uuid handles always insert");
    }
    let Some(render_app) = app.get_sub_app_mut(bevy_render::RenderApp) else { return };
    render_app
        .add_systems(RenderStartup, bevy_render::init_gpu_resource::<PrintGpu>)
        .add_systems(Render, prepare.in_set(RenderSystems::PrepareBindGroups))
        .add_systems(RenderGraph, print_pass.in_set(TrailPassSystems).in_set(RenderGraphSystems::Render).before(camera_driver));
}
