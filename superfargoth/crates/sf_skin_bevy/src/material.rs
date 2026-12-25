//! [`BodyMaterial`]: a `StandardMaterial` whose surface answers to each light as skin, an eye or hair does (`shaders/`).

use bevy_asset::{Asset, Handle, RenderAssetUsages};
use bevy_color::{Color, ColorToComponents, LinearRgba};
use bevy_image::{Image, ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy_material::OpaqueRendererMethod;
use bevy_math::Vec4;
use bevy_mesh::MeshVertexBufferLayoutRef;
use bevy_pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline, StandardMaterial};
use bevy_reflect::TypePath;
use bevy_render::render_resource::{AsBindGroup, Extent3d, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError, TextureDimension, TextureFormat};
use bevy_shader::ShaderRef;

use crate::look::{Along, BodyLook};
use crate::profile;

const SHADER: &str = "embedded://sf_skin_bevy/shaders/body.wesl";

/// Index of refraction of the fluid behind the cornea, as O3DE's `Eye.materialtype` has it. // tunables: const (physics)
const EYE_WATER: f32 = 1.336;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BodyKind {
    #[default]
    Skin,
    Eye,
    Hair,
}

/// `shaders/body_light.wesl` `BodyUniform`: same fields, same order; `body.wesl` says what each holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct BodyUniform {
    pub a: Vec4,
    pub b: Vec4,
    pub c: Vec4,
    pub d: Vec4,
}

/// The light half of [`BodyMaterial`].
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug, Default)]
#[bind_group_data(BodyKey)]
pub struct BodyLight {
    #[uniform(100)]
    pub uniform: BodyUniform,
    /// Scattered light by angle and roundness ([`table_image`]); skin only.
    #[texture(101)]
    #[sampler(102)]
    pub table: Option<Handle<Image>>,
    pub kind: BodyKind,
    /// The dear arm.
    pub full: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BodyKey {
    kind: BodyKind,
    full: bool,
}

impl From<&BodyLight> for BodyKey {
    fn from(light: &BodyLight) -> Self {
        Self { kind: light.kind, full: light.full }
    }
}

impl MaterialExtension for BodyLight {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(fragment) = &mut descriptor.fragment {
            fragment.shader_defs.extend(defs(key.bind_group_data.kind, key.bind_group_data.full).map(Into::into));
        }
        Ok(())
    }
}

pub(crate) fn defs(kind: BodyKind, full: bool) -> impl Iterator<Item = &'static str> {
    let kind = match kind {
        BodyKind::Skin => "BODY_SKIN",
        BodyKind::Eye => "BODY_EYE",
        BodyKind::Hair => "BODY_HAIR",
    };
    ["BODY_LIGHT", kind].into_iter().chain(full.then_some("BODY_FULL"))
}

pub type BodyMaterial = ExtendedMaterial<StandardMaterial, BodyLight>;

/// `base` (its colour, pictures, sides) as `look`; `table` for skin.
#[must_use]
pub fn material(base: &StandardMaterial, look: &BodyLook, table: Option<Handle<Image>>, full: bool) -> BodyMaterial {
    // The light loop is forward's.
    let mut base = StandardMaterial { opaque_render_method: OpaqueRendererMethod::Forward, metallic: 0.0, ..base.clone() };
    let tone = |base: &mut StandardMaterial, tone: Option<[f32; 3]>| {
        if let Some([r, g, b]) = tone {
            base.base_color = Color::linear_rgb(r, g, b).with_alpha_of(base.base_color);
        }
    };
    let mm = 0.001; // tunables: const (unit)
    let (kind, uniform) = match *look {
        BodyLook::Skin(s) => {
            tone(&mut base, s.tone);
            base.perceptual_roughness = s.roughness;
            let uniform = BodyUniform {
                // The shine takes the square; the table's last row in 1/m.
                a: Vec4::new(s.roundness, s.oil.0 * s.oil.0, s.oil.1, profile::ROUNDEST / mm),
                b: Vec4::new(s.through.0, s.through.1, s.pores.0 * 100.0, s.pores.1),
                ..BodyUniform::default()
            };
            (BodyKind::Skin, uniform)
        }
        BodyLook::Eye(e) => {
            base.perceptual_roughness = 1.0 - e.wetness;
            let [ir, ig, ib] = e.iris;
            let [wr, wg, wb] = e.white;
            let uniform = BodyUniform {
                a: Vec4::new(e.middle.0, e.middle.1, e.radius_mm * mm, e.depth_mm * mm),
                b: Vec4::new(1.0 / EYE_WATER, e.pupil, e.ring, e.bowl),
                c: Vec4::new(ir, ig, ib, e.fibres),
                d: Vec4::new(wr, wg, wb, 0.0),
            };
            (BodyKind::Eye, uniform)
        }
        BodyLook::Hair(h) => {
            tone(&mut base, h.tone);
            base.perceptual_roughness = h.roughness;
            let uniform = BodyUniform {
                a: Vec4::new(if h.along == Along::V { 1.0 } else { 0.0 }, h.shifts.0, h.shifts.1, h.sharpness),
                b: Vec4::new(h.through, h.roughness, h.uneven, 0.0),
                ..BodyUniform::default()
            };
            (BodyKind::Hair, uniform)
        }
    };
    BodyMaterial { base, extension: BodyLight { uniform, table, kind, full } }
}

trait WithAlphaOf {
    fn with_alpha_of(self, other: Color) -> Color;
}

impl WithAlphaOf for Color {
    fn with_alpha_of(self, other: Color) -> Color {
        let ([r, g, b], a) = (self.to_linear().to_f32_array_no_alpha(), other.to_linear().alpha);
        LinearRgba::new(r, g, b, a).into()
    }
}

/// [`profile::table`] as a picture.
#[must_use]
pub fn table_image(scatter: f32) -> Image {
    let size = Extent3d { width: u32::from(profile::SIZE.0), height: u32::from(profile::SIZE.1), depth_or_array_layers: 1 };
    let mut image = Image::new(size, TextureDimension::D2, profile::table(scatter), TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    let edge = ImageAddressMode::ClampToEdge;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { address_mode_u: edge, address_mode_v: edge, ..ImageSamplerDescriptor::linear() });
    image
}
