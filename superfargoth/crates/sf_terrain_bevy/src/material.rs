//! The terrain material: a custom `Material` whose vertex stage is CDLOD
//! over the height clipmap and whose fragment stage builds Bevy's
//! `PbrInput`, so every Bevy light, shadow, fog and atmosphere path applies.

use bevy_asset::{Asset, Handle};
use bevy_image::Image;
use bevy_mesh::MeshVertexBufferLayoutRef;
use bevy_pbr::{Material, MaterialPipeline, MaterialPipelineKey};
use bevy_reflect::TypePath;
use bevy_render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy_render::storage::ShaderBuffer;
use bevy_shader::{ShaderDefVal, ShaderRef};

pub const SHADER_PATH: &str = "embedded://sf_terrain_bevy/shaders/terrain.wesl";
pub const PREPASS_SHADER_PATH: &str = "embedded://sf_terrain_bevy/shaders/terrain_prepass.wesl";

/// The ground's pipeline key: whether the sand look (`SAND_LOOK`, `terrain.sand_look.style`) is compiled in. Its
/// code costs every ground pixel registers even where a runtime switch skips it, so a game that has it off never has it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TerrainKey {
    pub sand_look: bool,
    /// The far forest (`CANOPY`, [`crate::CanopyLayer`]).
    pub canopy: bool,
}

impl From<&TerrainMaterial> for TerrainKey {
    fn from(m: &TerrainMaterial) -> Self {
        Self { sand_look: m.sand_look, canopy: m.canopy }
    }
}

/// Bindings: see `shaders/common.wesl`. One instance per terrain; every
/// patch entity shares it, so all patches batch into one indirect draw per
/// view and mesh (full patch / quadrant).
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug, Default)]
#[bind_group_data(TerrainKey)]
pub struct TerrainMaterial {
    /// Not a binding: the pipeline key ([`TerrainKey`]).
    pub sand_look: bool,
    /// Not a binding: the pipeline key ([`TerrainKey`]).
    pub canopy: bool,
    /// Per-frame parameters (`params.rs`), rewritten in place each frame.
    #[storage(100, read_only)]
    pub params: Handle<ShaderBuffer>,
    /// 10 × 512² `R32Float`, toroidal.
    #[texture(101, dimension = "2d_array", sample_type = "float", filterable = false)]
    pub heights: Handle<Image>,
    /// 3 × 512² `Rgba8Uint`: four layer slices per sample.
    #[texture(102, dimension = "2d_array", sample_type = "u_int")]
    pub layer_ids: Handle<Image>,
    /// 3 × 512² `Rgba8Unorm`: their weights.
    #[texture(103, dimension = "2d_array")]
    pub layer_weights: Handle<Image>,
    /// 10 × 512² sRGB macro albedo.
    #[texture(104, dimension = "2d_array")]
    #[sampler(105)]
    pub macro_albedo: Handle<Image>,
    /// Layer texture arrays (bake `terrain.layers`).
    #[texture(106, dimension = "2d_array")]
    #[sampler(107)]
    pub albedo_height: Handle<Image>,
    /// Normal X/Y per layer (BC5).
    #[texture(108, dimension = "2d_array")]
    pub normal: Handle<Image>,
    /// 10 × 512² `Rg8Snorm` normal X and Z, beside the heights (filtered).
    #[texture(109, dimension = "2d_array")]
    #[sampler(110)]
    pub normals: Handle<Image>,
    /// The far shadow map ([`crate::FarShadowMap`]): the march's stand-in
    /// for distant terrain.
    #[texture(111)]
    #[sampler(112)]
    pub far_map: Handle<Image>,
    /// AO and roughness per layer (BC5), sampled with `albedo_height`'s sampler.
    #[texture(113, dimension = "2d_array")]
    pub ao_roughness: Handle<Image>,
    /// Layer 3 ground window (`ground_window.rs`, `shore-sim.md` C3): height change, `R32F` metres, read bilinearly
    /// with `textureLoad` (not filterable on every GPU).
    #[texture(114, sample_type = "float", filterable = false)]
    pub ground_delta: Handle<Image>,
    /// Layer 3 ground window: the sand state (`RGBA16F`: moisture, film, ripple strength, packing) for the sand
    /// look (C4), sampled with the linear clamped sampler.
    #[texture(115)]
    #[sampler(116)]
    pub ground_wet: Handle<Image>,
    /// The sand look's baked maps (`sand_maps.rs`, `src/shaders/sand_bake.wesl`, Swash `SandMaps.ts`): grain
    /// colour/alpha height and shape (slope, id, cavity), 0.5 m tile; detail colour and shape, 2.6 m tile; noise
    /// (clouds, film threshold, smooth clouds, streaks); ripple envelope (wind, waves). Bindings 117-123, def
    /// `SAND_LOOK` (`shore-sim.md` C4).
    #[texture(117)]
    pub sand_grain_color: Handle<Image>,
    #[texture(118)]
    #[sampler(123)]
    pub sand_grain_shape: Handle<Image>,
    #[texture(119)]
    pub sand_detail_color: Handle<Image>,
    #[texture(120)]
    pub sand_detail_shape: Handle<Image>,
    #[texture(121)]
    pub sand_noise: Handle<Image>,
    #[texture(122)]
    pub sand_ripple: Handle<Image>,
    /// The far forest's cover and crowns ([`crate::CanopyLayer`]), def `CANOPY`, both read with `albedo_height`'s
    /// sampler. Optional, so that an absent one binds the fallback image of the right dimension.
    #[texture(124, dimension = "2d_array")]
    pub canopy_cover: Option<Handle<Image>>,
    #[texture(125)]
    pub canopy_crowns: Option<Handle<Image>>,
}

impl Material for TerrainMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER_PATH.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER_PATH.into()
    }

    fn prepass_vertex_shader() -> ShaderRef {
        PREPASS_SHADER_PATH.into()
    }

    fn prepass_fragment_shader() -> ShaderRef {
        PREPASS_SHADER_PATH.into()
    }

    /// The ground reads its own material group, never the view's copy of it (patch "TB"): a view that blends
    /// objects into the ground gives every pipeline the def.
    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        strip_blend(&mut descriptor.vertex.shader_defs);
        if let Some(fragment) = &mut descriptor.fragment {
            strip_blend(&mut fragment.shader_defs);
        }
        // C3: the ground's own pipelines read the ground window (layer 3) at the material's bindings 114-116.
        descriptor.vertex.shader_defs.push("GROUND_WINDOW".into());
        if let Some(fragment) = &mut descriptor.fragment {
            fragment.shader_defs.push("GROUND_WINDOW".into());
        }
        // C4: sand layers take the Swash sand look (bindings 117-123, def `SAND_LOOK`), where the look is in use.
        if key.bind_group_data.sand_look {
            descriptor.vertex.shader_defs.push("SAND_LOOK".into());
            if let Some(fragment) = &mut descriptor.fragment {
                fragment.shader_defs.push("SAND_LOOK".into());
            }
        }
        // The far forest (bindings 124 and 125, def `CANOPY`), in both passes: they raise the ground alike.
        if key.bind_group_data.canopy {
            descriptor.vertex.shader_defs.push("CANOPY".into());
            if let Some(fragment) = &mut descriptor.fragment {
                fragment.shader_defs.push("CANOPY".into());
            }
        }
        Ok(())
    }
}

fn strip_blend(defs: &mut Vec<ShaderDefVal>) {
    defs.retain(|d| !matches!(d, ShaderDefVal::Bool(name, _) if name == "TERRAIN_BLEND"));
}
