//! The foam field's ticks in the render world (`water_foam_field.wesl`; [`crate::foam_field`]): after the waves, before anything
//! draws water. A tick reads the kept texture and writes a scratch one, whose layer is copied back; the far tier goes first, the
//! near one starts from it where it holds nothing. What the texture holds is remembered here, not in the main world: a frame
//! without the pass loses no shift.

use std::sync::atomic::{AtomicBool, Ordering};

use bevy_ecs::prelude::*;
use bevy_math::UVec3;
use bevy_render::diagnostic::RecordDiagnostics;
use bevy_render::render_asset::RenderAssets;
use bevy_render::render_resource::{
    BindGroup, BindGroupEntries, CachedComputePipelineId, ComputePassDescriptor, ComputePipelineDescriptor, Extent3d, Origin3d, PipelineCache, StorageBuffer, Texture, TextureAspect,
    TexelCopyTextureInfo, TextureDescriptor, TextureDimension, TextureFormat, TextureUsages, TextureView, TextureViewDescriptor, TextureViewDimension, UniformBuffer,
};
use bevy_render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy_render::texture::GpuImage;
use bevy_shader::Shader;

use crate::foam_field::{foam_tick_layout, FoamSourceGpu, FoamTick, TickPlace, FIELD_PX};
use crate::render::{WaterRender, WaterView};
use crate::water_map::Laid;

/// The shader, kept loaded.
#[derive(Resource)]
pub(crate) struct FoamShader(pub bevy_asset::Handle<Shader>);

#[derive(Resource, Default)]
pub(crate) struct FoamGpu {
    pub(crate) pipeline: Option<CachedComputePipelineId>,
    scratch: Option<(Texture, TextureView)>,
    /// Per tier: what its layer holds, and since when (s).
    held: [Option<(Laid, f64)>; 2],
    place: u64,
    /// This frame's ticks: (bind group, layer), and whether a view already ran them.
    ticks: Vec<(BindGroup, u32)>,
    ran: AtomicBool,
}

pub(crate) fn queue(shader: Option<Res<FoamShader>>, cache: Res<PipelineCache>, mut gpu: ResMut<FoamGpu>) {
    let (None, Some(shader)) = (gpu.pipeline, shader) else { return };
    gpu.pipeline = Some(cache.queue_compute_pipeline(ComputePipelineDescriptor {
        label: Some("water_foam_tick".into()),
        layout: vec![foam_tick_layout()],
        shader: shader.0.clone(),
        entry_point: Some("foam_tick".into()),
        zero_initialize_workgroup_memory: false,
        ..ComputePipelineDescriptor::default()
    }));
}

/// This frame's bind groups. The held windows move on here, so only when the ticks are sure to run: pipeline, images and a view.
pub(crate) fn prepare(
    state: Res<WaterRender>,
    views: Query<(), With<WaterView>>,
    (cache, device, queue): (Res<PipelineCache>, Res<RenderDevice>, Res<RenderQueue>),
    images: Res<RenderAssets<GpuImage>>,
    mut gpu: ResMut<FoamGpu>,
) {
    let gpu = &mut *gpu;
    gpu.ticks.clear();
    *gpu.ran.get_mut() = false;
    let (Some(frame), Some(ids)) = (state.foam.as_ref(), state.images.filter(|_| state.active && !views.is_empty())) else { return };
    if gpu.pipeline.and_then(|id| cache.get_compute_pipeline(id)).is_none() {
        return;
    }
    let (Some(held), Some(waves), Some(shore), Some(bed)) = (images.get(frame.held), images.get(ids.displacement), images.get(ids.shore), images.get(ids.shore_bed)) else { return };
    if gpu.place != frame.place {
        gpu.held = [None; 2];
        gpu.place = frame.place;
    }
    // Foam not ticked for longer than it lasts is not what lies there now.
    for h in &mut gpu.held {
        *h = h.filter(|(_, since)| (0.0..=f64::from(frame.rates.settled_s)).contains(&(frame.time - since)));
    }
    let (_, next) = gpu.scratch.get_or_insert_with(|| {
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("water_foam_next"),
            size: Extent3d { width: FIELD_PX, height: FIELD_PX, depth_or_array_layers: 2 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba16Float,
            usage: TextureUsages::STORAGE_BINDING | TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..TextureViewDescriptor::default() });
        (texture, view)
    });
    let mut params = UniformBuffer::from(state.params);
    params.write_buffer(&device, &queue);
    // (A storage buffer is never empty.)
    let mut list: Vec<FoamSourceGpu> = frame.sources.iter().map(|s| s.gpu(frame.origin)).collect();
    list.resize(list.len().max(1), FoamSourceGpu::default());
    let mut sources = StorageBuffer::from(list);
    sources.write_buffer(&device, &queue);
    let layout = cache.get_bind_group_layout(&foam_tick_layout());
    for tier in [1u8, 0] {
        let k = usize::from(tier);
        let Some(t) = frame.tiers[k] else { continue };
        let Some(map) = images.get(t.map_image) else { continue };
        let place = TickPlace {
            origin: frame.origin,
            tier,
            window: t.window,
            held: gpu.held.map(|h| h.map(|(laid, _)| laid)),
            map: t.map,
            sea: frame.sea,
            sources: u32::try_from(frame.sources.len()).unwrap_or(0),
        };
        let mut tick = UniformBuffer::from(FoamTick::new(&place, t.dt, &frame.rates));
        tick.write_buffer(&device, &queue);
        let (Some(tick), Some(params), Some(sources)) = (tick.binding(), params.binding(), sources.binding()) else { continue };
        let group = device.create_bind_group(
            "water_foam_tick",
            &layout,
            &BindGroupEntries::sequential((
                tick,
                params,
                &held.texture_view,
                &*next,
                &map.texture_view,
                &shore.sampler,
                &waves.texture_view,
                &waves.sampler,
                &shore.texture_view,
                &bed.texture_view,
                sources,
            )),
        );
        gpu.ticks.push((group, u32::from(tier)));
        gpu.held[k] = Some((Laid { window: t.window, base: t.map.base }, frame.time));
    }
}

/// GPU-timed as `water_foam_field`.
pub(crate) fn foam_pass(_view: ViewQuery<&WaterView>, gpu: Res<FoamGpu>, state: Res<WaterRender>, cache: Res<PipelineCache>, images: Res<RenderAssets<GpuImage>>, mut ctx: RenderContext) {
    if gpu.ticks.is_empty() || gpu.ran.swap(true, Ordering::Relaxed) {
        return;
    }
    let (Some(pipeline), Some((next, _))) = (gpu.pipeline.and_then(|id| cache.get_compute_pipeline(id)), gpu.scratch.as_ref()) else { return };
    let Some(held) = state.foam.as_ref().and_then(|f| images.get(f.held)) else { return };
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let span = diagnostics.time_span(ctx.command_encoder(), "water_foam_field");
    for (group, layer) in &gpu.ticks {
        {
            let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some("water_foam_field"), timestamp_writes: None });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            let n = UVec3::new(FIELD_PX.div_ceil(8), FIELD_PX.div_ceil(8), 1);
            pass.dispatch_workgroups(n.x, n.y, n.z);
        }
        ctx.command_encoder().copy_texture_to_texture(at(next, *layer), at(&held.texture, *layer), Extent3d { width: FIELD_PX, height: FIELD_PX, depth_or_array_layers: 1 });
    }
    span.end(ctx.command_encoder());
}

/// One layer of `texture`.
fn at(texture: &Texture, layer: u32) -> TexelCopyTextureInfo<'_> {
    TexelCopyTextureInfo { texture, mip_level: 0, origin: Origin3d { x: 0, y: 0, z: layer }, aspect: TextureAspect::All }
}
