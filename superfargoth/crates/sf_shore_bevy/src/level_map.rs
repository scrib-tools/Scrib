//! The shore window as an input of the water level map (M3; `shore-sim.md` "Water: one surface", `water-seams.md`
//! M3). `ShorePlugin` registers one [`LevelMapInput`] named `"shore"`; its shader (`shaders/shore_level_map.wesl`)
//! runs after the sea default and writes, for every map texel inside the window's mask, level, ground, weight,
//! flow, foam and sea share from the solver's `surface` (mip by the map level's texel size, Swash's
//! `water_level_at`) and `flow`/`foam` textures.
//!
//! The input's prepare closure runs inside `sf_water_bevy`'s map prepare; it reads the window and the solver's
//! texture views from [`ShoreLevelMapShared`], updated each frame in the render world's extract from the main
//! world's square and the solver built by the shore's own prepare (one frame after the solver first exists).

use std::num::NonZeroU64;
use std::sync::{Arc, Mutex};

use bevy_app::App;
use bevy_asset::Handle;
use bevy_ecs::prelude::Resource;
use bevy_math::{DVec2, UVec4, Vec2, Vec4};
use bevy_render::render_resource::binding_types::{sampler, texture_2d, texture_storage_2d_array, uniform_buffer, uniform_buffer_sized};
use bevy_render::render_resource::encase::UniformBuffer;
use bevy_render::render_resource::{
    BindGroupLayoutDescriptor, BindGroupLayoutEntries, BindingResource, BufferInitDescriptor, BufferUsages, SamplerBindingType, ShaderStages, ShaderType,
    StorageTextureAccess, TextureFormat, TextureSampleType,
};
use bevy_shader::Shader;
use sf_water_bevy::{add_level_map_input, LevelMapFrame, LevelMapInput, LevelMapPrepare, LevelMapRefresh, LevelMapUniform, LevelMapWork, MAX_LEVELS};

/// Compute workgroup side of `compose_shore` (`shore_level_map.wesl`).
const WORKGROUP: u32 = 8; // tunables: const (format: the shader's `@workgroup_size`)

/// The window in the solver's world frame (from `ShoreSetup::frame` and `sea_level`), as the map input needs it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ShoreMapWindow {
    /// World XZ of the window centre (`ShoreFrame::at`).
    pub(crate) at: Vec2,
    /// Local +X in world XZ (unit).
    pub(crate) ex: Vec2,
    /// Local +Z in world XZ (unit).
    pub(crate) ez: Vec2,
    /// Side in metres (`ShoreFrame::size`, Swash `DOMAIN_SIZE`).
    pub(crate) domain: f32,
    /// World Y of the level's sea level (`ShoreSetup::sea_level`).
    pub(crate) sea_level: f32,
    /// Blend weight 0..1 of the window in the map (D3 fades it; 1 for a pinned window).
    pub(crate) fade: f32,
}

/// The window uniform of `compose_shore` (`ShoreLevelUniform` in `shore_level_map.wesl`; 272 B).
#[derive(Clone, Copy, Debug, PartialEq, ShaderType)]
pub(crate) struct ShoreLevelUniform {
    /// Render-space xz of the window centre, its side in metres, the shore sea level minus the map's sea level.
    pub(crate) window: Vec4,
    /// Local +X and +Z of the window in render xz.
    pub(crate) axes: Vec4,
    /// x: fade 0..1; y, z, w: 0.
    pub(crate) params: Vec4,
    /// Per map level: the texels inside the window's bounding box (x0, z0, x1, z1), exclusive end; zeros = none.
    pub(crate) rects: [UVec4; MAX_LEVELS],
}

/// The solver textures the map input reads, kept alive by the solver; created with it in the shore's prepare.
pub(crate) struct ShoreMapViews {
    /// `surface` with all six mips (`srgb`-free `Rg32Float`: level, depth).
    pub(crate) surface: Arc<wgpu::TextureView>,
    /// The depth-averaged flow (`Rgba16Float`: flow x, flow z, breaking, rise).
    pub(crate) flow: Arc<wgpu::TextureView>,
    /// Both foam ping-pong sides (`Rgba16Float`: x = foam amount).
    pub(crate) foam: [Arc<wgpu::TextureView>; 2],
    /// The finished foam side (`u32` 0 or 1 in a 16-byte uniform), written by the shore's `solve` after its steps so
    /// the map pass, which runs after it on the GPU, reads this frame's foam whatever the steps did (M3).
    pub(crate) foam_side: Arc<wgpu::Buffer>,
    /// Linear clamp sampler, as the solver reads its own textures (`Water.ts` sampler).
    pub(crate) sampler: Arc<wgpu::Sampler>,
    /// The rim targets (J2, `Rgba32Float`: held level, local current, kind), read by the nearest cell (J5 held rims).
    pub(crate) rim: Arc<wgpu::TextureView>,
    /// The held water's share `1 - S` (J5-look, `R8Unorm`, `RimTargets::river_share`), bilinear.
    pub(crate) river_share: Arc<wgpu::TextureView>,
}

/// What `extract` hands the input's prepare closure this frame; `None` fields skip the input.
#[derive(Default)]
pub(crate) struct ShoreLevelMapShared {
    pub(crate) views: Option<Arc<ShoreMapViews>>,
    pub(crate) window: Option<ShoreMapWindow>,
}

/// Render-world resource holding the shared state the input's closure reads.
#[derive(Resource)]
pub(crate) struct ShoreLevelMapState(pub(crate) Arc<Mutex<ShoreLevelMapShared>>);

/// The input's bind group layout (`group(0)`, bindings 0-11).
pub(crate) fn shore_level_map_layout() -> BindGroupLayoutDescriptor {
    let filtered = TextureSampleType::Float { filterable: true };
    BindGroupLayoutDescriptor::new(
        "shore_level_map",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                uniform_buffer::<LevelMapUniform>(false),
                uniform_buffer::<ShoreLevelUniform>(false),
                texture_2d(filtered),
                texture_2d(filtered),
                texture_2d(filtered),
                sampler(SamplerBindingType::Filtering),
                texture_storage_2d_array(TextureFormat::Rgba32Float, StorageTextureAccess::WriteOnly),
                texture_storage_2d_array(TextureFormat::Rgba16Float, StorageTextureAccess::WriteOnly),
                texture_2d(filtered),
                uniform_buffer_sized(false, NonZeroU64::new(16)),
                texture_2d(TextureSampleType::Float { filterable: false }),
                texture_2d(filtered),
            ),
        ),
    )
}

/// The window uniform for one map frame: render-space centre and sea-level offset (under the floating origin),
/// and per level the texel rectangle whose centres fall inside the window's bounding box (the rotated square's
/// AABB; the shader then applies Swash's `domain_mask` per texel and writes only where it weighs in: past that the
/// map keeps the rest bodies and the sea, J5 amended).
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
pub(crate) fn shore_level_uniform(window: &ShoreMapWindow, frame: &LevelMapFrame) -> ShoreLevelUniform {
    let cell = f64::from(sf_coords::GRID_CELL);
    let ox = f64::from(frame.origin_cell.x) * cell;
    let oy = f64::from(frame.origin_cell.y) * cell;
    let oz = f64::from(frame.origin_cell.z) * cell;
    let at = DVec2::new(f64::from(window.at.x) - ox, f64::from(window.at.y) - oz);
    let half = 0.5 * f64::from(window.domain);
    let hx = half * (f64::from(window.ex.x).abs() + f64::from(window.ez.x).abs());
    let hz = half * (f64::from(window.ex.y).abs() + f64::from(window.ez.y).abs());
    let layout = frame.layout;
    let n = f64::from(layout.texels);
    let mut rects = [UVec4::ZERO; MAX_LEVELS];
    let levels = layout.levels.min(u32::try_from(MAX_LEVELS).unwrap_or(u32::MAX));
    for level in 0..levels {
        let t = layout.texel_size(level);
        let low = layout.low_corner(level, frame.eye);
        let (low_x, low_z) = (low.x - ox, low.y - oz);
        // Texel i's centre is low + (i + 0.5) * t; keep the centres within the AABB.
        let i0 = ((at.x - hx - low_x) / t - 0.5).ceil();
        let i1 = ((at.x + hx - low_x) / t - 0.5).floor() + 1.0;
        let j0 = ((at.y - hz - low_z) / t - 0.5).ceil();
        let j1 = ((at.y + hz - low_z) / t - 0.5).floor() + 1.0;
        let cl = |v: f64| v.clamp(0.0, n) as u32;
        let (x0, x1, z0, z1) = (cl(i0), cl(i1), cl(j0), cl(j1));
        if x1 > x0 && z1 > z0 {
            rects[level as usize] = UVec4::new(x0, z0, x1, z1);
        }
    }
    ShoreLevelUniform {
        window: Vec4::new(at.x as f32, at.y as f32, window.domain, window.sea_level - oy as f32 - frame.sea_level),
        axes: Vec4::new(window.ex.x, window.ex.y, window.ez.x, window.ez.y),
        params: Vec4::new(window.fade, 0.0, 0.0, 0.0),
        rects,
    }
}

/// The input's prepare closure: creates this frame's window uniform and bind group from the shared solver views,
/// dispatches over every map level (the shader visits only each level's window rectangle).
fn prepare_shore_input(shared: &Mutex<ShoreLevelMapShared>, ctx: &LevelMapPrepare<'_>) -> Option<LevelMapWork> {
    let shared = shared.lock().ok()?;
    let views = shared.views.as_ref()?;
    let window = shared.window?;
    if window.fade <= 0.0 {
        return None;
    }
    let current = shore_level_uniform(&window, ctx.frame);
    let mut bytes = UniformBuffer::new(Vec::<u8>::new());
    bytes.write(&current).ok()?;
    let bytes = bytes.into_inner();
    let device = ctx.device.wgpu_device();
    let buf = ctx.device.create_buffer_with_data(&BufferInitDescriptor { label: Some("shore_level_map_window"), contents: &bytes, usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST });
    let layout = ctx.cache.get_bind_group_layout(&shore_level_map_layout());
    let map_a: &wgpu::TextureView = ctx.map_a;
    let map_b: &wgpu::TextureView = ctx.map_b;
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("shore_level_map"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: ctx.map_binding.clone() },
            wgpu::BindGroupEntry { binding: 1, resource: buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: BindingResource::TextureView(views.surface.as_ref()) },
            wgpu::BindGroupEntry { binding: 3, resource: BindingResource::TextureView(views.flow.as_ref()) },
            wgpu::BindGroupEntry { binding: 4, resource: BindingResource::TextureView(views.foam[0].as_ref()) },
            wgpu::BindGroupEntry { binding: 5, resource: BindingResource::Sampler(views.sampler.as_ref()) },
            wgpu::BindGroupEntry { binding: 6, resource: BindingResource::TextureView(map_a) },
            wgpu::BindGroupEntry { binding: 7, resource: BindingResource::TextureView(map_b) },
            wgpu::BindGroupEntry { binding: 8, resource: BindingResource::TextureView(views.foam[1].as_ref()) },
            wgpu::BindGroupEntry { binding: 9, resource: views.foam_side.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 10, resource: BindingResource::TextureView(views.rim.as_ref()) },
            wgpu::BindGroupEntry { binding: 11, resource: BindingResource::TextureView(views.river_share.as_ref()) },
        ],
    });
    let layout = ctx.frame.layout;
    let dispatch = [layout.texels.div_ceil(WORKGROUP), layout.texels.div_ceil(WORKGROUP), layout.levels.min(u32::try_from(MAX_LEVELS).unwrap_or(u32::MAX))];
    // S4: the window's rectangles, so the map recomposes the texels it leaves (moved, faded out, switched off).
    let covers = (0u32..)
        .zip(current.rects)
        .filter(|(_, r)| r.z > r.x && r.w > r.y)
        .map(|(level, r)| (level, [r.x, r.y, r.z, r.w]))
        .collect();
    Some(LevelMapWork { bind_group: bevy_render::render_resource::BindGroup::from(group), dispatch, covers })
}

/// Registers the shore window as an input of the water level map (`ShorePlugin`; the render world must exist).
pub(crate) fn register(app: &mut App, shader: Handle<Shader>) {
    let shared = Arc::new(Mutex::new(ShoreLevelMapShared::default()));
    let Some(render_app) = app.get_sub_app_mut(bevy_render::RenderApp) else { return };
    render_app.insert_resource(ShoreLevelMapState(shared.clone()));
    let state = shared;
    add_level_map_input(
        app,
        LevelMapInput {
            name: "shore".to_string(),
            // Live input: above the sea default and the rest inputs to come (`water-seams.md` priority).
            priority: 100,
            refresh: LevelMapRefresh::Live,
            shader,
            entry_point: "compose_shore".to_string(),
            layout: shore_level_map_layout(),
            prepare: Box::new(move |ctx| prepare_shore_input(&state, ctx)),
        },
    );
}
