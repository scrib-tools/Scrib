//! [`ClothMaterial`]: a `StandardMaterial` drawn from both sides with light through it, whose vertex stages put the vertices where
//! `sf_cloth`'s bend has them (`shaders/`). One material is one kind of cloth in one size and look ([`ClothUniform`]); a cloth's own is its
//! transform and its tag ([`tag`]).

use bevy_asset::{Asset, Handle};
use bevy_color::{Alpha, Color, LinearRgba, Mix};
use bevy_image::Image;
use bevy_material::OpaqueRendererMethod;
use bevy_math::Vec4;
use bevy_mesh::{MeshVertexAttribute, MeshVertexBufferLayoutRef, VertexFormat};
use bevy_pbr::{ExtendedMaterial, MATERIAL_BIND_GROUP_INDEX, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline, StandardMaterial};
use bevy_reflect::TypePath;
use bevy_render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy_render::storage::ShaderBuffer;
use bevy_shader::ShaderRef;
use sf_cloth::{ClothFit, ClothKind, ClothParams};

use crate::ClothSettings;

const MAIN_SHADER: &str = "embedded://sf_cloth_bevy/shaders/cloth.wesl";
const PREPASS_SHADER: &str = "embedded://sf_cloth_bevy/shaders/cloth_prepass.wesl";
/// Material binding of [`ClothWind::wind`] (`SF_WIND_BINDING`).
pub(crate) const WIND_BINDING: u32 = 101;
/// Where the vertex stages take [`ATTRIBUTE_CLOTH`]: past Bevy's own, main pass and prepass alike.
pub(crate) const CLOTH_LOCATION: u32 = 10;

/// A vertex in cloth space: `u`, `v`, and how far off the sheet it is, in the mesh's units. Every mesh drawn as cloth has it.
pub const ATTRIBUTE_CLOTH: MeshVertexAttribute = MeshVertexAttribute::new("Vertex_Cloth", 0x5f_c107_0001, VertexFormat::Float32x3);

/// The extension's uniform (`shaders/cloth_common.wesl` `ClothHung`: same fields, same order).
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct ClothUniform {
    /// [`ClothParams`] for the size it hangs in.
    pub cloth: [Vec4; 12],
    /// The sheet's corner in the mesh's space; w: the uniform scale.
    pub corner: Vec4,
    pub across: Vec4,
    pub down: Vec4,
    pub normal: Vec4,
    /// Where on the cloth the wind is read (`u`, `v`), its height above the ground (m), the strength.
    pub hold: Vec4,
}

impl ClothUniform {
    /// For a cloth of `kind` on the sheet `fit`, `scale` times as large as its mesh.
    pub(crate) fn new(kind: &ClothKind, fit: &ClothFit, scale: f32, settings: &ClothSettings) -> Self {
        let size = (fit.size.0 * scale, fit.size.1 * scale);
        let (u, v) = kind.held.middle();
        Self {
            cloth: ClothParams::new(kind, size, &settings.bend).to_array().map(Vec4::from_array),
            corner: fit.corner.extend(scale),
            across: fit.across.extend(0.0),
            down: fit.down.extend(0.0),
            normal: fit.normal.extend(0.0),
            hold: Vec4::new(u, v, kind.wind_height_m, settings.strength),
        }
    }
}

/// The cloth half of [`ClothMaterial`].
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug, Default)]
pub struct ClothWind {
    #[uniform(100)]
    pub hung: ClothUniform,
    /// `sf_wind_bevy::WindBuffer`, or still air without a wind plugin.
    #[storage(101, read_only)]
    pub wind: Handle<ShaderBuffer>,
    /// The points of the near cloths, one buffer for all.
    #[storage(102, read_only)]
    pub slots: Handle<ShaderBuffer>,
}

/// What cloth is drawn with.
pub type ClothMaterial = ExtendedMaterial<StandardMaterial, ClothWind>;

/// Both sides, light through it and the lights behind seen in it, the kind's soft edge. Forward: a deferred pass has none of these.
pub(crate) fn base(color: Color, texture: Option<Handle<Image>>, kind: &ClothKind, settings: &ClothSettings) -> StandardMaterial {
    let sheen = if settings.sheen { (kind.sheen * settings.sheen_strength).clamp(0.0, 1.0) } else { 0.0 };
    // Both 0 when it is off: then the shader has nothing of it.
    let (gaps, glow) = if settings.through {
        ((kind.gaps * settings.through_sun).clamp(0.0, kind.light_through), (kind.glow * settings.through_glow).clamp(0.0, 1.0))
    } else {
        (0.0, 0.0)
    };
    StandardMaterial {
        // Black when there is none: then the shader has nothing of it.
        sheen_color: (LinearRgba::WHITE.mix(&color.to_linear(), kind.sheen_tint) * sheen).with_alpha(1.0).into(),
        sheen_roughness: kind.sheen_roughness,
        base_color: color,
        base_color_texture: texture,
        perceptual_roughness: settings.roughness,
        diffuse_transmission: kind.light_through,
        through_gaps: gaps,
        through_glow: glow,
        through_glow_angle: (kind.glow_deg * settings.through_width).clamp(2.0, 90.0).to_radians(),
        thickness: settings.thickness_m,
        double_sided: true,
        cull_mode: None,
        opaque_render_method: OpaqueRendererMethod::Forward,
        ..StandardMaterial::default()
    }
}

/// A cloth's `MeshTag`: its seed, and the simulation slot it has (0 = none). The top 8 bits are free.
#[must_use]
pub fn tag(seed: u16, slot: u8) -> u32 {
    u32::from(seed) | u32::from(slot) << 16
}

impl MaterialExtension for ClothWind {
    fn vertex_shader() -> ShaderRef {
        MAIN_SHADER.into()
    }

    fn prepass_vertex_shader() -> ShaderRef {
        PREPASS_SHADER.into()
    }

    fn deferred_vertex_shader() -> ShaderRef {
        PREPASS_SHADER.into()
    }

    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // The material group index is 3.
        #[allow(clippy::cast_possible_truncation)]
        let defs = sf_wind_bevy::wind_shader_defs(MATERIAL_BIND_GROUP_INDEX as u32, WIND_BINDING);
        descriptor.vertex.shader_defs.extend(defs);
        // Bevy's own attributes, and ours from the same buffer.
        let ours = layout.0.get_layout(&[ATTRIBUTE_CLOTH.at_shader_location(CLOTH_LOCATION)])?;
        if let Some(buffer) = descriptor.vertex.buffers.first_mut() {
            buffer.attributes.extend(ours.attributes);
        }
        Ok(())
    }
}
