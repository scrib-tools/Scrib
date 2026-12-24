//! Publishing the sand solver's state as the terrain's ground window (`shore-sim.md` C3): after the sand step the
//! render world draws `shore_ground_window.wesl` into the terrain's `GroundWindow` textures (`sf_terrain_bevy`):
//! `delta` (`RG32F`) = sand height minus the undisturbed bed (`scene.x`) and the water's depth on it, `wet` (`RGBA16F`) = the sand state
//! (moisture, film, ripple strength, packing). Both the sand grid and the ground window cover the grid's square with the same normalized texel
//! grid, so the pass only resamples; the terrain applies the frame's fade and edge mask (`ground_window_at`).
//! Render attachments (not storage): `Rgba16Float` is no storage texture format, and a render pass fills both maps at
//! once. The sand textures are the read side after the step; `frame.sand` off skips the pass (the main world zeroes
//! the frame's fade then).

use bevy_render::render_resource::binding_types::{sampler, texture_2d};
use bevy_render::render_resource::{BindGroupLayoutDescriptor, BindGroupLayoutEntries, SamplerBindingType, ShaderStages};

use crate::gpu::{filtered, make_bind_group, raw_layout, tex_bind};
use crate::sand::SandGpu;

/// The publish pass's layout (group 0): {0 sampler (Filtering), 1 sand height `r32float`, 2 sand state `rgba16float`,
/// 3 scene map `rgba32float`, 4 the water's surface `rg32float`}; all read with the sand's linear sampler (`FLOAT32_FILTERABLE`, required by the shore).
#[must_use]
pub fn publish_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "shore_ground_publish",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::FRAGMENT,
            (
                (0, sampler(SamplerBindingType::Filtering)),
                (1, texture_2d(filtered())),
                (2, texture_2d(filtered())),
                (3, texture_2d(filtered())),
                (4, texture_2d(filtered())),
            ),
        ),
    )
}

/// The raw layout of the publish pass (made once with the solver, in `prepare`).
#[must_use]
pub(crate) fn prepare_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    raw_layout(device, &publish_layout())
}

#[allow(clippy::too_many_arguments)]
/// Encodes the publish pass: a fullscreen triangle writing `delta` and `wet` over the target textures.
pub(crate) fn encode_publish(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    pipeline: &wgpu::RenderPipeline,
    layout: &wgpu::BindGroupLayout,
    sand: &SandGpu,
    surface: &wgpu::TextureView,
    delta: &wgpu::TextureView,
    wet: &wgpu::TextureView,
) {
    let group = make_bind_group(
        device,
        "shore.ground_publish",
        layout,
        vec![
            (0, wgpu::BindingResource::Sampler(&sand.sampler)),
            (1, tex_bind(sand.height_view())),
            (2, tex_bind(sand.state_view())),
            (3, tex_bind(&sand.scene_view)),
            (4, tex_bind(surface)),
        ],
    );
    let clear = wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store };
    let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("shore.ground_publish"),
        color_attachments: &[
            Some(wgpu::RenderPassColorAttachment { view: delta, depth_slice: None, resolve_target: None, ops: clear }),
            Some(wgpu::RenderPassColorAttachment { view: wet, depth_slice: None, resolve_target: None, ops: clear }),
        ],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    let mut pass = pass;
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &group, &[]);
    pass.draw(0..3, 0..1);
}
