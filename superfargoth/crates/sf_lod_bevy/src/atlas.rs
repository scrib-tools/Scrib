//! What any material needs to draw captured impostor atlases ([`ImpostorAtlas`]): the two texture arrays and the shader
//! side of the view mapping. The far field's [`crate::ImpostorMaterial`] uses both; neither needs the far field.

use bevy_app::{App, Plugin};
use bevy_asset::RenderAssetUsages;
use bevy_image::{Image, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy_render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension};
use bevy_shader::load_shader_library;
use sf_lod::{ImpostorAtlas, ShadeAtlas};

/// Loads `sf_lod_bevy::shaders::octa`, the shader twin of `sf_lod::octa`: no bindings, no other plugin needed. Add it
/// unless it is there already.
#[derive(Default)]
pub struct OctaShaderPlugin;

impl Plugin for OctaShaderPlugin {
    fn build(&self, app: &mut App) {
        load_shader_library!(app, "shaders/octa.wesl");
    }
}

/// `atlases` as `[albedo + coverage (sRGB), normal + depth]`, one array layer each in their order, all their mips. They
/// must share one `settings`. `last_mip`: the coarsest mip sampled (past `log2(frame_px)` a texel holds several
/// frames); `None` = all.
#[must_use]
pub fn atlas_arrays(atlases: &[&ImpostorAtlas], last_mip: Option<f32>) -> [Image; 2] {
    let (px, mips) = atlases.first().map_or((1, 1), |a| (a.settings.atlas_px(), a.mip_levels));
    debug_assert!(atlases.iter().all(|a| a.settings == atlases[0].settings), "one array, one shape of atlas");
    let join = |part: fn(&ImpostorAtlas) -> &[u8]| atlases.iter().flat_map(|a| part(a)).copied().collect();
    [
        atlas_array(px, mips, atlases.len(), TextureFormat::Rgba8UnormSrgb, join(|a| &a.albedo), last_mip),
        atlas_array(px, mips, atlases.len(), TextureFormat::Rgba8Unorm, join(|a| &a.normal_depth), last_mip),
    ]
}

/// `atlases` as one array, a layer each, all of one size; `last_mip` as in [`atlas_arrays`], in this array's own mips.
#[must_use]
pub fn shade_array(atlases: &[ShadeAtlas], last_mip: f32) -> Image {
    let (px, mips) = atlases.first().map_or((1, 1), |a| (a.px, a.mip_levels));
    debug_assert!(atlases.iter().all(|a| a.px == px), "one array, one size");
    let data = atlases.iter().flat_map(|a| &a.data).copied().collect();
    atlas_array(px, mips, atlases.len(), TextureFormat::Rgba8Unorm, data, Some(last_mip))
}

fn atlas_array(px: u32, mips: u32, layers: usize, format: TextureFormat, data: Vec<u8>, last_mip: Option<f32>) -> Image {
    let extent = Extent3d { width: px, height: px, depth_or_array_layers: u32::try_from(layers.max(1)).unwrap_or(1) };
    let mut image = Image::new_uninit(extent, TextureDimension::D2, format, RenderAssetUsages::RENDER_WORLD);
    image.texture_descriptor.mip_level_count = mips;
    image.data = Some(data);
    image.texture_view_descriptor =
        Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..TextureViewDescriptor::default() });
    let all_mips = ImageSamplerDescriptor::default();
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        lod_max_clamp: last_mip.unwrap_or(all_mips.lod_max_clamp),
        ..all_mips
    });
    image
}

#[cfg(test)]
mod tests {
    use glam::{Vec2, Vec3, Vec4};
    use sf_lod::impostor::{CaptureMesh, ImpostorSettings, capture};

    use super::*;

    #[test]
    fn two_atlases_become_two_layers_and_the_last_mip_reaches_the_sampler() {
        let mesh = CaptureMesh { positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y], indices: vec![0, 1, 2], ..CaptureMesh::default() };
        let settings = ImpostorSettings { frames: 4, frame_px: 8, ..ImpostorSettings::default() };
        let take = |r: f32| capture(&mesh, Vec3::ZERO, 1.0, &settings, &move |_, _: Vec2, _| Some(Vec4::new(r, 0.0, 0.0, 1.0)));
        let (one, two) = (take(0.2), take(0.9));
        let [albedo, normal_depth] = atlas_arrays(&[&one, &two], Some(3.0));
        assert_eq!(albedo.data.as_deref(), Some(&[one.albedo.clone(), two.albedo.clone()].concat()[..]));
        assert_eq!(normal_depth.data.as_deref(), Some(&[one.normal_depth.clone(), two.normal_depth.clone()].concat()[..]));
        assert_eq!((albedo.texture_descriptor.size.depth_or_array_layers, albedo.texture_descriptor.mip_level_count), (2, 6));
        let last = |image: &Image| match &image.sampler {
            ImageSampler::Descriptor(d) => d.lod_max_clamp,
            ImageSampler::Default => f32::NAN,
        };
        assert!((last(&albedo) - 3.0).abs() < 1e-6);
        // The far field asks for no limit and keeps the sampler it had.
        let [all, _] = atlas_arrays(&[&one], None);
        assert!((last(&all) - ImageSamplerDescriptor::default().lod_max_clamp).abs() < 1e-6);
    }
}
