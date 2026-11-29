//! Caustics seen from below (U5d, `water-caustics.md` "From below"): what the underwater post
//! (`water_underwater.wesl` under `CAUSTICS`, group 1) needs besides its medium. Per view, the
//! camera's body ([`UnderwaterCaustics`]: its look's caustics × chop, its rest level, its swell
//! scale) and the key light's texture (the cloud shadow cookie, Bevy's `DirectionalLightTexture`);
//! the bind group layout ([`below_layout`]); the group itself is made in `render.rs`
//! `prepare_underwater` from the ocean's water params, the caustics array (U5b1), the cascades'
//! slopes, Bevy's lights and shadow maps, and the opaque snapshot (a bed pixel is one the water
//! surface is not in front of). The factor multiplies the scene's share of the fogged pixel on both
//! the blend and the replace path.

use bevy_asset::AssetId;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_image::Image;
use bevy_light::DirectionalLightTexture;
use bevy_math::{Mat4, Vec4};
use bevy_pbr::{GpuLights, LightMeta, ShadowSamplers, ViewShadowBindings};
use bevy_render::render_asset::RenderAssets;
use bevy_render::render_resource::binding_types::{sampler, storage_buffer_read_only_sized, texture_2d, texture_2d_array, uniform_buffer};
use bevy_render::render_resource::{
    BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, BindingResource, Buffer, PipelineCache, SamplerBindingType, ShaderStages, ShaderType, TextureSampleType,
    UniformBuffer,
};
use bevy_render::renderer::{RenderDevice, RenderQueue};
use bevy_render::texture::{FallbackImage, GpuImage};
use bevy_transform::components::GlobalTransform;

use crate::WaterParams;

/// The post's caustics uniform (`water_underwater.wesl` `UnderwaterCaustics`; field order is the
/// layout).
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct UnderwaterCausticsUniform {
    /// (the body's `WaterLook::caustics` × its chop scale, the body's rest level render-space y, its
    /// swell scale, 0).
    pub body: Vec4,
    /// The key light's texture: (1 = bound, 1 = tiled, 0, 0).
    pub cookie: Vec4,
    /// The key light's `local_from_world` (the affine inverse of its transform, Bevy's rule).
    pub cookie_from_world: Mat4,
}

/// The camera's body under the water, for the caustics: what [`UnderwaterCaustics::new`] reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CausticsBody {
    /// The body's `WaterLook::caustics` (0 = none, 1 = physical).
    pub caustics: f32,
    /// Its rest level, render-space y (the ocean's `WaterFrame::level`, a flat body's own): waves
    /// ignored, so the pattern does not slide as the swell passes over the camera.
    pub level: f32,
    /// Its swell and chop scales (`WaterSurface::swell` / `::chop`; 1, 1 on the ocean).
    pub swell: f32,
    pub chop: f32,
}

/// One underwater view's caustics inputs (render world, on the camera's render entity beside its
/// `UnderwaterUniform`): the uniform and the key light's texture, if it has one.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct UnderwaterCaustics {
    pub uniform: UnderwaterCausticsUniform,
    pub cookie: Option<AssetId<Image>>,
}

impl UnderwaterCaustics {
    /// Whether the post has anything to apply: a body with caustics, and planes drawn this frame
    /// with a direct share (`params.caustics`: strength × `s_dir`, the body look, planes).
    #[must_use]
    pub fn applies(&self, params: &WaterParams) -> bool {
        self.uniform.body.x > 0.0 && params.caustics.x > 0.0 && params.caustics.z >= 1.0
    }

    /// From the camera's body and the key light's texture with its transform.
    #[must_use]
    pub fn new(body: CausticsBody, key_texture: Option<(&DirectionalLightTexture, &GlobalTransform)>) -> Self {
        let (cookie, cookie_from_world, id) = key_texture.map_or((Vec4::ZERO, Mat4::IDENTITY, None), |(t, g)| {
            (Vec4::new(1.0, f32::from(u8::from(t.tiled)), 0.0, 0.0), Mat4::from(g.affine().inverse()), Some(t.image.id()))
        });
        let uniform = UnderwaterCausticsUniform {
            body: Vec4::new(body.caustics.max(0.0) * body.chop.max(0.0), body.level, body.swell.max(0.0), 0.0),
            cookie,
            cookie_from_world,
        };
        Self { uniform, cookie: id }
    }
}

/// The post's group 1 under `CAUSTICS` (`water_underwater.wesl`): the ocean's water params, the
/// caustics uniform, the caustics array + sampler, the slopes array + sampler, Bevy's lights
/// (dynamic offset: the view's `ViewLightsUniformOffset`), the directional shadow maps + comparison
/// sampler, the key light's texture + sampler, the snapshot's depth (`R32Float`, unfilterable) and
/// its draw arguments.
#[must_use]
pub(crate) fn below_layout() -> BindGroupLayoutDescriptor {
    let filtered = TextureSampleType::Float { filterable: true };
    BindGroupLayoutDescriptor::new(
        "water_underwater_caustics",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                uniform_buffer::<WaterParams>(false),
                uniform_buffer::<UnderwaterCausticsUniform>(false),
                texture_2d_array(filtered),
                sampler(SamplerBindingType::Filtering),
                texture_2d_array(filtered),
                sampler(SamplerBindingType::Filtering),
                uniform_buffer::<GpuLights>(true),
                texture_2d_array(TextureSampleType::Depth),
                sampler(SamplerBindingType::Comparison),
                texture_2d(filtered),
                sampler(SamplerBindingType::Filtering),
                texture_2d(TextureSampleType::Float { filterable: false }),
                storage_buffer_read_only_sized(false, None),
            ),
        ),
    )
}

/// What group 1 binds besides the view's own and the water's images: Bevy's lights and shadow
/// samplers, and the white stand-in for a light without a texture.
#[derive(SystemParam)]
pub(crate) struct BelowInputs<'w> {
    lights: Res<'w, LightMeta>,
    samplers: Option<Res<'w, ShadowSamplers>>,
    fallback: Res<'w, FallbackImage>,
    images: Res<'w, RenderAssets<GpuImage>>,
}

/// The water's images group 1 reads: the caustics array, the cascades' slopes, the opaque
/// snapshot's depth.
pub(crate) type BelowImages = (AssetId<Image>, AssetId<Image>, AssetId<Image>);

impl BelowInputs<'_> {
    /// One view's group 1 (layout [`below_layout`]) and its lights offset, or `None` while an input
    /// is missing (the post then runs without caustics). `params` is the passes' water params
    /// binding, `args` the snapshot's draw arguments this view reads.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn group(
        &self,
        (device, queue, cache): (&RenderDevice, &RenderQueue, &PipelineCache),
        layout: &BindGroupLayoutDescriptor,
        caustics: &UnderwaterCaustics,
        params: BindingResource,
        (array, slopes, bed): BelowImages,
        shadows: &ViewShadowBindings,
        args: &Buffer,
    ) -> Option<BindGroup> {
        let samplers = self.samplers.as_deref()?;
        let lights = self.lights.view_gpu_lights.binding()?;
        let (array, slopes, bed) = (self.images.get(array)?, self.images.get(slopes)?, self.images.get(bed)?);
        let cookie = caustics.cookie.and_then(|id| self.images.get(id)).unwrap_or(&self.fallback.d2);
        let mut uniform = UniformBuffer::from(caustics.uniform);
        uniform.write_buffer(device, queue);
        let uniform = uniform.binding()?;
        Some(device.create_bind_group(
            "water_underwater_caustics",
            &cache.get_bind_group_layout(layout),
            &BindGroupEntries::sequential((
                params,
                uniform,
                &array.texture_view,
                &array.sampler,
                &slopes.texture_view,
                &slopes.sampler,
                lights,
                &shadows.directional_light_depth_texture_view,
                &samplers.directional_light_comparison_sampler,
                &cookie.texture_view,
                &cookie.sampler,
                &bed.texture_view,
                args.as_entire_binding(),
            )),
        ))
    }
}
