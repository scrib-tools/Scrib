//! Valley fog on the GPU (weather/fog.md "Valley fog"): fog that lies in the low ground, per place.
//!
//! - The game gives the low ground around the camera ([`FogGround`], `sf_atmos::valley_fog::low_ground`
//!   over its terrain); none: flat ground at sea level.
//! - `atmos_fog_map` (`fog_map.wesl`) adds the weather at each place (the world weather map's layer E,
//!   spread over [`ValleyFogLook::fade_m`]; [`sf_atmos::FogSettings::valley`] while one weather covers
//!   everything): start altitude, density, falloff. Run when an input changed.
//! - `atmos_valley_fog` (`valley_march.wesl`) marches every fog tile's ray through it into a volume of
//!   optical depth, per view and frame. Every reader of the fog takes it at its own distance
//!   (`valley_fog.wesl` `valley_read`); the froxels read the map itself.
//!
//! It depends on no graphics preset: the weather map resolves whenever the weathers differ.

use std::sync::Arc;

use bevy_app::App;
use bevy_asset::{load_embedded_asset, Handle};
use bevy_ecs::prelude::*;
use bevy_math::{DVec2, Mat4, Vec2, Vec3, Vec4};
use bevy_pbr::ExtractedAtmosphere;
use bevy_render::render_resource::binding_types::{sampler, texture_2d, texture_2d_array, texture_storage_2d, texture_storage_3d, uniform_buffer};
use bevy_render::render_resource::{
    AddressMode, BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, CachedComputePipelineId, ComputePipelineDescriptor, Extent3d,
    FilterMode, PipelineCache, Sampler, SamplerBindingType, SamplerDescriptor, ShaderStages, ShaderType, StorageTextureAccess, TextureDataOrder, TextureDescriptor,
    TextureDimension, TextureFormat, TextureSampleType, TextureUsages, TextureView, TextureViewDescriptor, UniformBuffer,
};
use bevy_render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy_render::texture::{CachedTexture, TextureCache};
use bevy_render::view::ExtractedView;
use bevy_render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use bevy_shader::Shader;

use crate::{CloudCamera, CloudFrame};

const FORMAT: TextureFormat = TextureFormat::Rgba16Float;
/// Slices of the optical depth volume, quadratic in distance.
const SLICES: u32 = 64; // tunables: const (the march's quadrature, checked against a fine one)
/// Volume rows per fog tile: the fog's top is a thin edge seen at a grazing angle, and the read is
/// linear between rows.
const ROWS_PER_TILE: u32 = 2; // tunables: const (the read's quadrature, `valley_rows_hold_the_fogs_edge`)
/// The map without any ground given: the weather map's own size and texel.
const FLAT: (u32, f64) = (256, 64.0); // tunables: const (the weather map's layout)

/// The low ground around the camera, meters of altitude (main world; the game writes it).
#[derive(Resource, Clone, Debug, Default)]
pub struct FogGround {
    /// `size²` altitudes, rows along z (`sf_atmos::valley_fog::low_ground`); empty: flat, at sea level.
    pub low: Arc<Vec<f32>>,
    pub size: u32,
    /// Absolute position of the grid's minimum corner, on the texel lattice.
    pub corner: DVec2,
    pub texel_m: f64,
    /// Changes with the contents.
    pub generation: u64,
}

/// How the valley fog is laid out (the `sky.fog.valley_*` tunables).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ValleyFogLook {
    /// [`VALLEY_FADE`].
    pub fade_m: f32,
    /// [`VALLEY_GROUND_RADIUS`]; read by the game's [`FogGround`].
    pub ground_radius_m: f32,
}

impl Default for ValleyFogLook {
    fn default() -> Self {
        Self { fade_m: VALLEY_FADE.default_value(), ground_radius_m: VALLEY_GROUND_RADIUS.default_value() }
    }
}

/// `sky.fog.valley_fade_m`: the distance over which a region's valley fog thins out across its border.
pub const VALLEY_FADE: sf_tunables::Def<f32> = sf_tunables::def!(float "sky.fog.valley_fade_m" = 1_000.0)
    .range(100.0, 4_000.0)
    .unit(sf_tunables::Unit::Meters)
    .help("Over how far a foggy region's fog thins out sideways at its border")
    .source(sf_tunables::Source::Owner("2026-12-15"))
    .group(sf_tunables::Group::Sky)
    .lifetime(sf_tunables::Lifetime::Live);

/// `sky.fog.valley_ground_radius_m`: how far around a place the low ground it is measured from is sought.
pub const VALLEY_GROUND_RADIUS: sf_tunables::Def<f32> = sf_tunables::def!(float "sky.fog.valley_ground_radius_m" = 512.0)
    .range(64.0, 2_000.0)
    .unit(sf_tunables::Unit::Meters)
    .help("Valley fog lies on the lowest ground within this distance: larger = ridges and hills stand clear of it, smaller = it climbs the slopes")
    .source(sf_tunables::Source::Guess)
    .group(sf_tunables::Group::Sky)
    .lifetime(sf_tunables::Lifetime::Live);

pub(crate) fn build(app: &mut App) {
    use sf_tunables_bevy::TunablesAppExt;
    app.init_resource::<FogGround>().init_resource::<ValleyFogLook>();
    let _bound = app.add_tunable(&VALLEY_FADE).bind_resource(|l: &mut ValleyFogLook, v| l.fade_m = v);
    let _bound = app.add_tunable(&VALLEY_GROUND_RADIUS).bind_resource(|l: &mut ValleyFogLook, v| l.ground_radius_m = v);
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    render_app
        .init_resource::<FogMapInput>()
        .add_systems(RenderStartup, bevy_render::init_gpu_resource::<FogMapGpu>)
        .add_systems(ExtractSchedule, extract)
        .add_systems(Render, prepare.in_set(RenderSystems::PrepareResources).after(crate::weather_map::prepare));
}

#[derive(Resource, Clone, Default)]
pub(crate) struct FogMapInput {
    ground: FogGround,
    look: ValleyFogLook,
}

fn extract(ground: Extract<Res<FogGround>>, look: Extract<Res<ValleyFogLook>>, mut out: ResMut<FogMapInput>) {
    out.ground.clone_from(&ground);
    out.look = **look;
}

/// GPU layout of `FogMap` in `fog_map.wesl` (field order is the layout).
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub(crate) struct FogMapUniform {
    everywhere: Vec4,
    offset: Vec2,
    wrap: Vec2,
    step: f32,
    weather_size: f32,
    fade: f32,
    weather_on: u32,
}

/// GPU layout of `ValleyMarch` in `valley_march.wesl` (field order is the layout).
#[derive(Clone, Copy, Debug, Default, ShaderType)]
pub(crate) struct ValleyMarchUniform {
    world_from_clip: Mat4,
    camera: Vec3,
    h_cam: f32,
    up: Vec3,
    reach: f32,
    place: Vec4,
}

/// What the map was last resolved from: the ground, the weather map's resolve, the uniform.
type MapKey = (Option<u64>, u64, FogMapUniform);

/// Render world: the fog map, its inputs and the pending resolve.
#[derive(Resource)]
pub(crate) struct FogMapGpu {
    /// The map (start altitude, density, falloff), bound by the march and the froxels.
    pub view: TextureView,
    /// Its render-space corner (x, z) and 1 / its extent (m), and the reach of the views' volumes
    /// (m): the readers' `Fog.valley`. Zero: no valley fog draws.
    pub place: Vec4,
    size: u32,
    /// The low ground's texture and its generation.
    ground: Option<(Option<u64>, TextureView)>,
    resolved: Option<MapKey>,
    pending: Option<BindGroup>,
    map_layout: BindGroupLayoutDescriptor,
    march_layout: BindGroupLayoutDescriptor,
    map_pipeline: CachedComputePipelineId,
    march_pipeline: CachedComputePipelineId,
    linear: Sampler,
    repeat: Sampler,
}

fn map_texture(device: &RenderDevice, size: u32) -> TextureView {
    let texture = device.create_texture(&TextureDescriptor {
        label: Some("atmos_fog_map"),
        size: Extent3d { width: size, height: size, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: FORMAT,
        usage: TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    texture.create_view(&TextureViewDescriptor::default())
}

/// The low ground as a texture; a single texel at sea level without one.
fn ground_texture(device: &RenderDevice, queue: &RenderQueue, ground: &FogGround) -> TextureView {
    let flat = [0.0_f32];
    let (size, values) = if has_ground(ground) { (ground.size, ground.low.as_slice()) } else { (1, flat.as_slice()) };
    let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    let texture = device.create_texture_with_data(
        queue,
        &TextureDescriptor {
            label: Some("atmos_fog_ground"),
            size: Extent3d { width: size, height: size, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::R32Float,
            usage: TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        TextureDataOrder::LayerMajor,
        &bytes,
    );
    texture.create_view(&TextureViewDescriptor::default())
}

fn has_ground(g: &FogGround) -> bool {
    g.size > 0 && g.texel_m > 0.0 && g.low.len() == g.size as usize * g.size as usize
}

impl FromWorld for FogMapGpu {
    fn from_world(world: &mut World) -> Self {
        let unfiltered = TextureSampleType::Float { filterable: false };
        let map_layout = BindGroupLayoutDescriptor::new(
            "atmos_fog_map",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::COMPUTE,
                (
                    uniform_buffer::<FogMapUniform>(false),
                    texture_2d(unfiltered),
                    texture_2d_array(TextureSampleType::default()),
                    sampler(SamplerBindingType::Filtering),
                    texture_storage_2d(FORMAT, StorageTextureAccess::WriteOnly),
                ),
            ),
        );
        let march_layout = BindGroupLayoutDescriptor::new(
            "atmos_valley_fog",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::COMPUTE,
                (
                    uniform_buffer::<ValleyMarchUniform>(false),
                    texture_2d(TextureSampleType::default()),
                    sampler(SamplerBindingType::Filtering),
                    texture_storage_3d(FORMAT, StorageTextureAccess::WriteOnly),
                ),
            ),
        );
        let shaders: [Handle<Shader>; 2] = [load_embedded_asset!(world, "shaders/fog_map.wesl"), load_embedded_asset!(world, "shaders/valley_march.wesl")];
        let device = world.resource::<RenderDevice>();
        let linear = |address| {
            device.create_sampler(&SamplerDescriptor {
                label: Some("atmos_fog_map"),
                address_mode_u: address,
                address_mode_v: address,
                address_mode_w: address,
                mag_filter: FilterMode::Linear,
                min_filter: FilterMode::Linear,
                ..SamplerDescriptor::default()
            })
        };
        let cache = world.resource::<PipelineCache>();
        let queue = |label: &'static str, layout: &BindGroupLayoutDescriptor, shader: &Handle<Shader>, entry: &'static str| {
            cache.queue_compute_pipeline(ComputePipelineDescriptor {
                label: Some(label.into()),
                layout: vec![layout.clone()],
                shader: shader.clone(),
                entry_point: Some(entry.into()),
                zero_initialize_workgroup_memory: false,
                ..ComputePipelineDescriptor::default()
            })
        };
        Self {
            view: map_texture(device, 1),
            place: Vec4::ZERO,
            size: 1,
            ground: None,
            resolved: None,
            pending: None,
            map_pipeline: queue("atmos_fog_map", &map_layout, &shaders[0], "resolve"),
            march_pipeline: queue("atmos_valley_fog", &march_layout, &shaders[1], "march"),
            map_layout,
            march_layout,
            linear: linear(AddressMode::ClampToEdge),
            repeat: linear(AddressMode::Repeat),
        }
    }
}

/// One view's optical depth volume and the march that fills it.
#[derive(Component)]
pub(crate) struct ValleyFogView {
    texture: CachedTexture,
    march: Option<BindGroup>,
    size: [u32; 3],
}

impl ValleyFogView {
    /// The volume, or a stand-in nobody reads (`Fog.valley.w` 0).
    pub(crate) fn volume(&self) -> &TextureView {
        &self.texture.default_view
    }
}

/// The weather map's inputs of the fog map whose first texel's centre is at absolute `first`.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
pub(crate) fn weather_place(map: &crate::weather_map::MapView, first: DVec2, texel_m: f64, fade_m: f32) -> FogMapUniform {
    FogMapUniform {
        everywhere: Vec4::ZERO,
        offset: (first / map.texel_m - map.window.as_dvec2()).as_vec2(),
        wrap: Vec2::new(map.window.x.rem_euclid(map.size) as f32, map.window.y.rem_euclid(map.size) as f32),
        step: (texel_m / map.texel_m) as f32,
        weather_size: map.size as f32,
        fade: (f64::from(fade_m) / map.texel_m) as f32,
        weather_on: 1,
    }
}

#[allow(clippy::too_many_arguments, clippy::cast_possible_truncation)]
pub(crate) fn prepare(
    mut commands: Commands,
    input: Res<FogMapInput>,
    frame: Res<CloudFrame>,
    gpu: Option<ResMut<FogMapGpu>>,
    weather: Option<Res<crate::weather_map::WeatherMapGpu>>,
    views: Query<(Entity, &ExtractedView, &ExtractedAtmosphere, Has<CloudCamera>)>,
    (device, queue): (Res<RenderDevice>, Res<RenderQueue>),
    cache: Res<PipelineCache>,
    mut textures: ResMut<TextureCache>,
) {
    let (Some(mut gpu), Some(weather)) = (gpu, weather) else { return };
    let gpu = &mut *gpu;
    let map = weather.active;
    let valley = frame.fog.filter(|_| frame.active).map_or(sf_atmos::ValleyFog::default(), |f| f.valley);
    // With a weather map each place has its own; the camera's own weather may have none.
    let most = map.map_or(valley.density, |m| m.valley);
    let camera = views.iter().find(|v| v.3).map(|(_, v, ..)| v.world_from_view.translation());
    let ready = [gpu.map_pipeline, gpu.march_pipeline].iter().all(|id| cache.get_compute_pipeline(*id).is_some());
    gpu.place = Vec4::ZERO;
    let camera = camera.filter(|_| ready && frame.fog.is_some() && frame.active && most > 0.0);
    if let Some(camera) = camera {
        let ground = Some(&input.ground).filter(|g| has_ground(g));
        let generation = ground.map(|g| g.generation);
        let (size, texel_m, corner) = ground.map_or_else(
            || {
                let (size, texel) = FLAT;
                let at = (DVec2::new(frame.origin.x, frame.origin.z) + DVec2::new(f64::from(camera.x), f64::from(camera.z))) / texel;
                (size, texel, (at.round() - 0.5 * f64::from(size)) * texel)
            },
            |g| (g.size, g.texel_m, g.corner),
        );
        if gpu.size != size {
            gpu.view = map_texture(&device, size);
            gpu.size = size;
            gpu.resolved = None;
        }
        if gpu.ground.as_ref().is_none_or(|g| g.0 != generation) {
            gpu.ground = Some((generation, ground_texture(&device, &queue, &input.ground)));
        }
        if gpu.pending.take().is_some() {
            // Last frame's resolve never ran (no camera drew): start over.
            gpu.resolved = None;
        }
        let uniform = map.map_or(
            FogMapUniform { everywhere: Vec4::new(valley.density, valley.falloff, valley.lift, 0.0), ..FogMapUniform::default() },
            |m| weather_place(&m, corner + 0.5 * texel_m, texel_m, input.look.fade_m),
        );
        let key = (generation, if map.is_some() { weather.revision } else { 0 }, uniform);
        if gpu.resolved != Some(key) {
            let mut buffer = UniformBuffer::from(uniform);
            buffer.write_buffer(&device, &queue);
            if let (Some(binding), Some((_, low))) = (buffer.binding(), &gpu.ground) {
                gpu.pending = Some(device.create_bind_group(
                    "atmos_fog_map",
                    &cache.get_bind_group_layout(&gpu.map_layout),
                    &BindGroupEntries::sequential((binding, low, &weather.view, &gpu.repeat, &gpu.view)),
                ));
                gpu.resolved = Some(key);
            }
        }
        let extent = f64::from(size) * texel_m;
        let at = corner - DVec2::new(frame.origin.x, frame.origin.z);
        gpu.place = Vec4::new(at.x as f32, at.y as f32, (1.0 / extent) as f32, (0.5 * extent) as f32);
    }
    let [x, y, _] = frame.froxels.unwrap_or_default().size;
    for (entity, view, atmosphere, clouds) in &views {
        let on = clouds && gpu.place.w > 0.0;
        let size = if on { [x, y * ROWS_PER_TILE, SLICES] } else { [1, 1, 1] };
        let texture = crate::render::cached_3d(&mut textures, &device, "atmos_valley_fog", size);
        let march = on
            .then(|| {
                let centre = atmosphere.world_to_atmosphere.inverse().transform_point3(Vec3::ZERO);
                let camera = view.world_from_view.translation();
                let r = (camera - centre).length();
                let mut buffer = UniformBuffer::from(ValleyMarchUniform {
                    world_from_clip: view.world_from_view.to_matrix() * view.clip_from_view.inverse(),
                    camera,
                    h_cam: r - atmosphere.inner_radius,
                    up: (camera - centre) / r,
                    reach: gpu.place.w,
                    place: gpu.place,
                });
                buffer.write_buffer(&device, &queue);
                Some(device.create_bind_group(
                    "atmos_valley_fog",
                    &cache.get_bind_group_layout(&gpu.march_layout),
                    &BindGroupEntries::sequential((buffer.binding()?, &gpu.view, &gpu.linear, &texture.default_view)),
                ))
            })
            .flatten();
        commands.entity(entity).insert(ValleyFogView { texture, march, size });
    }
}

/// The fog map's resolve (when an input changed), then this view's optical depths (GPU timers
/// `render/atmos_fog_map/elapsed_gpu` and `render/atmos_valley_fog/elapsed_gpu`).
pub(crate) fn valley_pass(view: ViewQuery<&ValleyFogView>, gpu: Option<ResMut<FogMapGpu>>, cache: Res<PipelineCache>, mut ctx: RenderContext) {
    let Some(mut gpu) = gpu else { return };
    let Some(march) = view.into_inner().march_groups() else { return };
    let (Some(resolve), Some(pipeline)) = (cache.get_compute_pipeline(gpu.map_pipeline), cache.get_compute_pipeline(gpu.march_pipeline)) else { return };
    if let Some(group) = gpu.pending.take() {
        let n = gpu.size.div_ceil(8);
        crate::render::compute(&mut ctx, "atmos_fog_map", resolve, (&group, &[]), [n, n, 1]);
    }
    crate::render::compute(&mut ctx, "atmos_valley_fog", pipeline, (march.0, &[]), march.1);
}

impl ValleyFogView {
    fn march_groups(&self) -> Option<(&BindGroup, [u32; 3])> {
        let [x, y, _] = self.size;
        self.march.as_ref().map(|g| (g, [x.div_ceil(8), y.div_ceil(8), 1]))
    }
}

/// Whether some view marches the valley fog this frame, its map resolved.
#[cfg(test)]
pub(crate) fn valley_runs(world: &mut World) -> bool {
    world.resource::<FogMapGpu>().resolved.is_some() && world.query::<&ValleyFogView>().iter(world).any(|v| v.march.is_some())
}

#[cfg(test)]
mod tests {
    use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

    use super::*;

    /// How far past a border at x = 0 (valley fog east of it) the fog reaches, as the shader spreads it: the
    /// uniform's fade, in weather map texels.
    fn reaches(app: &App) -> f32 {
        let look = *app.world().resource::<ValleyFogLook>();
        let map = crate::weather_map::MapView { window: bevy_math::IVec2::ZERO, size: 256, texel_m: 64.0, band_m: 256.0, envelope: [0.0; 4], valley: 0.01 };
        let fade = weather_place(&map, DVec2::ZERO, 64.0, look.fade_m).fade;
        let density = |x: f32| sf_atmos::valley_fog::spread(fade, |dx, _| f32::from(u8::from(x + dx > 0.0)));
        (0_u8..100).map(|i| -0.5 * f32::from(i)).take_while(|x| density(*x) > 0.0).last().expect("fog at the border").abs() * 64.0
    }

    #[test]
    fn an_override_of_the_fade_widens_the_border() {
        let mut app = App::new();
        app.add_plugins((bevy::MinimalPlugins, TunablesPlugin));
        build(&mut app);
        app.update();
        let stock = reaches(&app);
        app.world_mut().write_message(SetTunable::new(VALLEY_FADE.name(), "3000", SetBy::Console));
        app.update();
        app.update();
        let wide = reaches(&app);
        assert!((0.3..=0.5).contains(&(stock / VALLEY_FADE.default_value())), "{stock}");
        assert!(wide > 2.5 * stock, "{wide} m against {stock} m");
    }
}
