//! superfargoth patch (own, TB): terrain blending bindings in the mesh view bind group, and the
//! per-instance flag that says which meshes blend.
//!
//! A view with a [`TerrainBlendView`] component gets [`MeshPipelineViewLayoutKey::TERRAIN_BLEND`]
//! and the `TERRAIN_BLEND` shader def (forward main pass only: no prepass, no deferred G-buffer):
//! bindings 100-110 and 113 of the mesh view bind group then hold the ground's own material
//! resources, at the numbers the provider's material uses in its own group, so one set of shader
//! functions reads either. The provider (superfargoth `sf_terrain_bevy`) owns the resources,
//! inserts the component on its cameras' render-world view entities, and provides the WESL module
//! `sf_terrain_bevy::shaders::blend` that `render/pbr.wesl` calls between `apply_decals` and the
//! surface weather layer. That module is the only coupling; this file knows nothing of the
//! parameters' layout. The bindings travel with the component, so a view's layout key and its bind
//! group can never disagree. A material that declares its own group at these numbers through the
//! same module (the ground itself) strips the def in its `specialize`.
//!
//! Which meshes blend is one bit per instance, [`MeshFlags::TERRAIN_BLEND`], from the marker
//! component [`TerrainBlendReceiver`] (mesh entities) or [`GpuBatchedMeshRange::flags`] (GPU
//! instance batches). No material, pipeline key, bin or batch depends on it.
//!
//! Drop when upstream Bevy gets a view-level material hook (see `surface_weather.rs`).
//!
//! [`MeshPipelineViewLayoutKey::TERRAIN_BLEND`]: crate::MeshPipelineViewLayoutKey::TERRAIN_BLEND
//! [`MeshFlags::TERRAIN_BLEND`]: crate::MeshFlags::TERRAIN_BLEND
//! [`GpuBatchedMeshRange::flags`]: crate::gpu_instance_batch::GpuBatchedMeshRange::flags

use bevy_ecs::component::Component;
use bevy_ecs::reflect::ReflectComponent;
use bevy_reflect::{std_traits::ReflectDefault, Reflect};
use bevy_render::render_resource::{
    binding_types::{sampler, storage_buffer_read_only_sized, texture_2d_array},
    Buffer, DynamicBindGroupEntries, DynamicBindGroupLayoutEntries, Sampler, SamplerBindingType,
    ShaderStages, TextureSampleType, TextureView,
};

/// Binding numbers in the mesh view bind group (group 0): the provider's material numbers.
pub const TERRAIN_BLEND_PARAMS_BINDING: u32 = 100;
pub const TERRAIN_BLEND_HEIGHT_BINDING: u32 = 101;
pub const TERRAIN_BLEND_LAYER_ID_BINDING: u32 = 102;
pub const TERRAIN_BLEND_LAYER_WEIGHT_BINDING: u32 = 103;
pub const TERRAIN_BLEND_MACRO_BINDING: u32 = 104;
pub const TERRAIN_BLEND_MACRO_SAMPLER_BINDING: u32 = 105;
pub const TERRAIN_BLEND_ALBEDO_HEIGHT_BINDING: u32 = 106;
pub const TERRAIN_BLEND_LAYER_SAMPLER_BINDING: u32 = 107;
pub const TERRAIN_BLEND_NORMAL_BINDING: u32 = 108;
pub const TERRAIN_BLEND_NORMAL_CLIPMAP_BINDING: u32 = 109;
pub const TERRAIN_BLEND_NORMAL_SAMPLER_BINDING: u32 = 110;
// 111-112 are the ground's far shadow map: the ground's own lighting only.
pub const TERRAIN_BLEND_AO_ROUGHNESS_BINDING: u32 = 113;

/// What a view reads: a read-only storage buffer (layout owned by the provider), then 2D arrays:
/// heights (unfilterable float), layer ids (uint), layer weights, the macro albedo and its
/// sampler, the layers' albedo + height and their sampler, the layers' normals, the normal
/// clipmap and its sampler, and the layers' AO + roughness.
#[derive(Clone)]
pub struct TerrainBlendBindings {
    pub params: Buffer,
    pub heights: TextureView,
    pub layer_ids: TextureView,
    pub layer_weights: TextureView,
    pub macro_albedo: TextureView,
    pub macro_sampler: Sampler,
    pub albedo_height: TextureView,
    pub layer_sampler: Sampler,
    pub normal: TextureView,
    pub normals: TextureView,
    pub normal_sampler: Sampler,
    pub ao_roughness: TextureView,
}

/// On a render-world view entity: the view's flagged meshes blend into the ground.
#[derive(Component, Clone)]
pub struct TerrainBlendView(pub TerrainBlendBindings);

/// On a mesh entity (main world): its instance carries [`MeshFlags::TERRAIN_BLEND`], so a view
/// with a [`TerrainBlendView`] blends it into the ground where it meets it.
///
/// [`MeshFlags::TERRAIN_BLEND`]: crate::MeshFlags::TERRAIN_BLEND
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component, Default, Clone, PartialEq)]
pub struct TerrainBlendReceiver;

/// Appends the layout entries (fragment only).
pub(crate) fn terrain_blend_layout_entries(
    entries: DynamicBindGroupLayoutEntries,
) -> DynamicBindGroupLayoutEntries {
    let f = ShaderStages::FRAGMENT;
    let filtered = || texture_2d_array(TextureSampleType::Float { filterable: true }).visibility(f);
    let filtering = || sampler(SamplerBindingType::Filtering).visibility(f);
    entries.extend_with_indices((
        (TERRAIN_BLEND_PARAMS_BINDING, storage_buffer_read_only_sized(false, None).visibility(f)),
        (TERRAIN_BLEND_HEIGHT_BINDING, texture_2d_array(TextureSampleType::Float { filterable: false }).visibility(f)),
        (TERRAIN_BLEND_LAYER_ID_BINDING, texture_2d_array(TextureSampleType::Uint).visibility(f)),
        (TERRAIN_BLEND_LAYER_WEIGHT_BINDING, filtered()),
        (TERRAIN_BLEND_MACRO_BINDING, filtered()),
        (TERRAIN_BLEND_MACRO_SAMPLER_BINDING, filtering()),
        (TERRAIN_BLEND_ALBEDO_HEIGHT_BINDING, filtered()),
        (TERRAIN_BLEND_LAYER_SAMPLER_BINDING, filtering()),
        (TERRAIN_BLEND_NORMAL_BINDING, filtered()),
        (TERRAIN_BLEND_NORMAL_CLIPMAP_BINDING, filtered()),
        (TERRAIN_BLEND_NORMAL_SAMPLER_BINDING, filtering()),
        (TERRAIN_BLEND_AO_ROUGHNESS_BINDING, filtered()),
    ))
}

/// Appends the bind group entries matching [`terrain_blend_layout_entries`].
pub(crate) fn terrain_blend_bind_entries<'a>(
    entries: DynamicBindGroupEntries<'a>,
    tb: &'a TerrainBlendBindings,
) -> DynamicBindGroupEntries<'a> {
    entries.extend_with_indices((
        (TERRAIN_BLEND_PARAMS_BINDING, tb.params.as_entire_binding()),
        (TERRAIN_BLEND_HEIGHT_BINDING, &tb.heights),
        (TERRAIN_BLEND_LAYER_ID_BINDING, &tb.layer_ids),
        (TERRAIN_BLEND_LAYER_WEIGHT_BINDING, &tb.layer_weights),
        (TERRAIN_BLEND_MACRO_BINDING, &tb.macro_albedo),
        (TERRAIN_BLEND_MACRO_SAMPLER_BINDING, &tb.macro_sampler),
        (TERRAIN_BLEND_ALBEDO_HEIGHT_BINDING, &tb.albedo_height),
        (TERRAIN_BLEND_LAYER_SAMPLER_BINDING, &tb.layer_sampler),
        (TERRAIN_BLEND_NORMAL_BINDING, &tb.normal),
        (TERRAIN_BLEND_NORMAL_CLIPMAP_BINDING, &tb.normals),
        (TERRAIN_BLEND_NORMAL_SAMPLER_BINDING, &tb.normal_sampler),
        (TERRAIN_BLEND_AO_ROUGHNESS_BINDING, &tb.ao_roughness),
    ))
}
