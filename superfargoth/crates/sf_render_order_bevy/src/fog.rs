//! The fog every translucent applies to itself (render-order.md rule 1).
//!
//! The opaque fog is a composite over the depth buffer, which blended and
//! additive surfaces don't write; so each translucent material fetches the fog
//! owner's media volume at its own screen position and distance: the near
//! volumetric fog, the far fog layers and the aerial perspective to the horizon
//! (UE Volumetric Fog and Sky Atmosphere's aerial perspective volume; Hillaire
//! 2020, EGSR, section 5.4): `translucent_fog.wesl`'s `froxel_fog_lookup`
//! then `froxel_fog_apply` (additive and multiplicative: transmittance only).
//! The fog owner (`sf_atmos_bevy`) writes [`TranslucentFog`]; a translucent
//! material binds it (texture, sampler, params) and keeps it current. With no
//! fog owner the resource holds a 1³ clear volume and `params.w == 0`.

use bevy_app::App;
use bevy_asset::{Assets, Handle, RenderAssetUsages};
use bevy_ecs::prelude::*;
use bevy_image::{Image, ImageSampler, ImageSamplerDescriptor};
use bevy_math::Vec4;
use bevy_render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// The media volume translucents sample (rgb in-scatter, pre-exposed;
/// a transmittance) and its lookup params (near, reach, slices, 1 when written
/// this frame else 0: a reader must then skip it).
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct TranslucentFog {
    pub volume: Handle<Image>,
    pub params: Vec4,
}

/// `params` of a fogless view: the lookup returns clear.
pub const NO_FOG: Vec4 = Vec4::new(0.5, 1.0, 1.0, 0.0);

/// The text of `froxel_fog_lookup`, cut out of `translucent_fog.wesl`: for a shader that is put together from text and cannot
/// import the module (`bevy_hanabi`'s modifiers). Such a shader binds [`TranslucentFog::volume`] with its own sampler.
///
/// # Panics
/// When the module no longer holds the function (a test of this crate says so first).
#[must_use]
pub fn froxel_fog_lookup_text() -> &'static str {
    let module = include_str!("translucent_fog.wesl");
    let from = module.find("fn froxel_fog_lookup(").expect("translucent_fog.wesl holds froxel_fog_lookup");
    let rest = &module[from..];
    // The function's own closing brace is the first at the start of a line.
    &rest[..rest.find("\n}").expect("froxel_fog_lookup ends") + 2]
}

/// The fog of a GPU particle effect (`bevy_hanabi`), as functions for its render stage: `particle_fog_point` (one look for a small
/// card) and `particle_fog_pixel` (each pixel of a wide one), with the lookup they call. The effect's texture slot 0 is
/// [`TranslucentFog::volume`]; the params come with each particle.
#[must_use]
pub fn particle_fog_text() -> String {
    format!("{}\n{}", froxel_fog_lookup_text(), include_str!("particle_fog.wgsl"))
}

/// Inserts [`TranslucentFog`] (a clear 1³ volume) unless present, and loads the
/// `sf_render_order_bevy::translucent_fog` shader module.
pub(crate) fn init(app: &mut App) {
    if app.world().contains_resource::<bevy_asset::io::embedded::EmbeddedAssetRegistry>() {
        bevy_shader::load_shader_library!(app, "translucent_fog.wesl");
    }
    if app.world().contains_resource::<TranslucentFog>() {
        return;
    }
    let volume = app.world_mut().get_resource_mut::<Assets<Image>>().map(|mut images| images.add(clear_volume())).unwrap_or_default();
    app.insert_resource(TranslucentFog { volume, params: NO_FOG });
}

/// One texel of no fog: no in-scatter, transmittance 1 (`Rgba16Float`).
fn clear_volume() -> Image {
    // f16 1.0 = 0x3C00, little-endian.
    let mut image = Image::new_fill(
        Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        TextureDimension::D3,
        &[0, 0, 0, 0, 0, 0, 0x00, 0x3C],
        TextureFormat::Rgba16Float,
        RenderAssetUsages::all(),
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
    image
}
