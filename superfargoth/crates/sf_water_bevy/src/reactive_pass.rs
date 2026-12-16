//! The reacting water's ticks in the render world (`water_reactive.wesl`; [`crate::reactive`]), before the foam field and anything
//! that draws water. A tick is two dispatches: `carry` (held state -> scratch, and the bodies laid out), `settle` (scratch -> held
//! state); the last one is followed by `show`, which writes the texture the material reads. Nothing runs without a frame.

use std::sync::atomic::{AtomicBool, Ordering};

use bevy_ecs::prelude::*;
use bevy_render::diagnostic::RecordDiagnostics;
use bevy_render::render_asset::RenderAssets;
use bevy_render::render_resource::{
    BindGroup, BindGroupEntries, CachedComputePipelineId, ComputePassDescriptor, ComputePipelineDescriptor, Extent3d, PipelineCache, StorageBuffer, TextureDescriptor, TextureDimension, TextureFormat, TextureUsages,
    TextureView, TextureViewDescriptor, UniformBuffer,
};
use bevy_render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy_render::texture::GpuImage;
use bevy_shader::Shader;
use sf_water::Window;

use crate::reactive::{reactive_layouts, BodyGpu, ReactiveTick, REACTIVE_PX, TICK_S};
use crate::render::{WaterRender, WaterView};

/// The shader, kept loaded.
#[derive(Resource)]
pub(crate) struct ReactiveShader(pub bevy_asset::Handle<Shader>);

#[derive(Resource, Default)]
pub(crate) struct ReactiveGpu {
    /// `carry`, `settle`, `show`.
    pipelines: Option<[CachedComputePipelineId; 3]>,
    /// The state, the state between a tick's halves, the bodies laid out.
    textures: Option<[TextureView; 3]>,
    /// Where the state lies, and the life it is of.
    held: Option<(Window, u64)>,
    /// (Pipeline, bind group) in order; texels along a side.
    steps: Vec<(usize, BindGroup)>,
    size: u32,
    ran: AtomicBool,
    /// Ticks run since the start.
    pub(crate) ticked: u64,
}

pub(crate) fn queue(shader: Option<Res<ReactiveShader>>, cache: Res<PipelineCache>, mut gpu: ResMut<ReactiveGpu>) {
    let (None, Some(shader)) = (gpu.pipelines, shader) else { return };
    let [carry, settle, show] = reactive_layouts();
    gpu.pipelines = Some([("carry", carry), ("settle", settle), ("show", show)].map(|(entry, layout)| {
        cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some(format!("water_reactive_{entry}").into()),
            layout: vec![layout],
            shader: shader.0.clone(),
            entry_point: Some(entry.into()),
            zero_initialize_workgroup_memory: false,
            ..ComputePipelineDescriptor::default()
        })
    }));
}

/// This frame's bind groups; the held window moves on here, so only when the ticks are sure to run.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn prepare(
    state: Res<WaterRender>,
    views: Query<(), With<WaterView>>,
    (cache, device, queue): (Res<PipelineCache>, Res<RenderDevice>, Res<RenderQueue>),
    images: Res<RenderAssets<GpuImage>>,
    mut gpu: ResMut<ReactiveGpu>,
) {
    let gpu = &mut *gpu;
    gpu.steps.clear();
    *gpu.ran.get_mut() = false;
    let Some(frame) = state.reactive.as_ref().filter(|_| state.active && !views.is_empty()) else { return };
    if !gpu.pipelines.is_some_and(|ids| ids.iter().all(|id| cache.get_compute_pipeline(*id).is_some())) {
        return;
    }
    let (Some(map), Some(drawn)) = (images.get(frame.map_image), images.get(frame.drawn)) else { return };
    let [held, between, ground] = &*gpu.textures.get_or_insert_with(|| {
        ["water_reactive", "water_reactive_between", "water_reactive_bodies"].map(|label| {
            let texture = device.create_texture(&TextureDescriptor {
                label: Some(label),
                size: Extent3d { width: REACTIVE_PX, height: REACTIVE_PX, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Rgba32Float,
                usage: TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            texture.create_view(&TextureViewDescriptor::default())
        })
    });
    let layouts = reactive_layouts().map(|l| cache.get_bind_group_layout(&l));
    let mut old = gpu.held.filter(|(_, life)| *life == frame.life).map(|(w, _)| w);
    for k in 0..frame.ticks {
        let ago = (f64::from(frame.ticks - 1 - k) * TICK_S) as f32;
        let mut list: Vec<BodyGpu> = frame.pushing.iter().map(|p| p.gpu(frame.origin, ago, &frame.settings)).collect();
        // (A storage buffer is never empty.)
        list.resize(list.len().max(1), BodyGpu::default());
        let mut bodies = StorageBuffer::from(list);
        bodies.write_buffer(&device, &queue);
        let mut tick = UniformBuffer::from(ReactiveTick::new(frame.window, old, frame.map, frame.origin, frame.pushing.len(), &frame.settings));
        tick.write_buffer(&device, &queue);
        let (Some(tick), Some(bodies)) = (tick.binding(), bodies.binding()) else { return };
        let (cover, linear) = (&map.texture_view, &drawn.sampler);
        let carry = BindGroupEntries::with_indices(((0, tick.clone()), (1, cover), (2, linear), (3, bodies), (4, held), (6, between), (7, ground)));
        gpu.steps.push((0, device.create_bind_group("water_reactive_carry", &layouts[0], &carry)));
        let settle = BindGroupEntries::with_indices(((0, tick.clone()), (4, between), (5, ground), (6, held)));
        gpu.steps.push((1, device.create_bind_group("water_reactive_settle", &layouts[1], &settle)));
        if k + 1 == frame.ticks {
            let show = BindGroupEntries::with_indices(((0, tick), (1, cover), (2, linear), (4, held), (8, &drawn.texture_view)));
            gpu.steps.push((2, device.create_bind_group("water_reactive_show", &layouts[2], &show)));
        }
        old = Some(frame.window);
    }
    gpu.size = frame.window.size;
    gpu.held = Some((frame.window, frame.life));
    gpu.ticked += u64::from(frame.ticks);
}

/// GPU-timed as `water_reactive`.
pub(crate) fn reactive_pass(_view: ViewQuery<&WaterView>, gpu: Res<ReactiveGpu>, cache: Res<PipelineCache>, mut ctx: RenderContext) {
    if gpu.steps.is_empty() || gpu.ran.swap(true, Ordering::Relaxed) {
        return;
    }
    let Some(ids) = gpu.pipelines else { return };
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let span = diagnostics.time_span(ctx.command_encoder(), "water_reactive");
    for (k, group) in &gpu.steps {
        let Some(pipeline) = cache.get_compute_pipeline(ids[*k]) else { continue };
        let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some("water_reactive"), timestamp_writes: None });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        let n = if *k == 2 { REACTIVE_PX } else { gpu.size }.div_ceil(8);
        pass.dispatch_workgroups(n, n, 1);
    }
    span.end(ctx.command_encoder());
}
