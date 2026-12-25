//! The medium the view is in, for translucents (water-translucents.md "Rule", WT-2).
//!
//! While the eye is in a participating medium (water), the opaque scene is fogged by its owner's
//! post before the transparent pass, and every translucent fogs itself in its own fragment shader
//! with the same analytic model (Crest's Shader API): per channel `T = exp(−σt·w)` and in-scatter
//! `L∞·(1 − T)` over the length `w` its ray runs in the medium. The medium owner sets the render
//! world's [`ViewMedium`] each frame (its extract system: three texels from [`medium_texels`]);
//! [`upload_view_medium`] writes them in place into the GPU texture of [`TranslucentMedium`], a
//! fixed `Rgba32Float` 3×1 image every translucent material binds once (`textureLoad`, so
//! `filterable = false`). In place, so no material asset changes per frame (the froxel volume's
//! pattern). Shader side: `translucent_fog.wesl` `view_medium_length`, `view_medium_fog`,
//! `view_fog`, `view_fog_apply`. With no medium owner the texels say [`MEDIUM_NONE`]: today's
//! froxel fog, unchanged.

use bevy_app::App;
use bevy_asset::{Assets, Handle, RenderAssetUsages};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_math::{Vec3, Vec4};
use bevy_render::render_asset::RenderAssets;
use bevy_render::render_resource::{Extent3d, TexelCopyBufferLayout, TextureDimension, TextureFormat};
use bevy_render::renderer::RenderQueue;
use bevy_render::texture::GpuImage;
use bevy_render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems};

/// No view medium: translucents take the froxel (air) fog as before.
pub const MEDIUM_NONE: u32 = 0;
/// The view is wholly in the medium: the whole eye-to-fragment distance is fogged.
pub const MEDIUM_WHOLE: u32 = 1;
/// The view is split by the medium's surface, a plane at texel 2's level: fogged up to where the
/// ray leaves through it, from the ray's near-plane point (the post's split path).
pub const MEDIUM_PLANE: u32 = 2;
/// Texels of the medium image (format: `Rgba32Float`, `MEDIUM_TEXELS`×1).
pub const MEDIUM_TEXELS: u32 = 3; // tunables: const (format: the image layout)
/// The texels of no medium (mode [`MEDIUM_NONE`]).
pub const NO_MEDIUM: [Vec4; 3] = [Vec4::ZERO; 3];

/// The medium texture every translucent binds (`#[texture(n, sample_type = "float", filterable = false)]`).
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct TranslucentMedium {
    pub texels: Handle<Image>,
}

/// Render world: this frame's medium texels, set by the medium owner's extract system (keep it
/// [`NO_MEDIUM`] when no view is in the medium); uploaded by the plugin's render-world upload.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ViewMedium(pub [Vec4; 3]);

impl Default for ViewMedium {
    fn default() -> Self {
        Self(NO_MEDIUM)
    }
}

/// The water the eye is in, for what is drawn in it and fogs itself on the CPU's word (particles read no medium texture). The
/// medium's owner inserts it while the eye is under and takes it away when it is not: no such resource, nothing to see in it.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct EyeMedium {
    /// What it takes a metre, a channel each (`σt`).
    pub sigma_t: Vec3,
    /// What it scatters to the eye over a way without end (`L∞`), linear, not exposed.
    pub light: Vec3,
    /// Daylight goes with depth `kd_scale` times as fast as light on its way to the eye.
    pub kd_scale: f32,
    /// How deep the eye is, metres.
    pub depth_m: f32,
}

impl EyeMedium {
    /// How something of `colour` (as daylight at the surface would show it) looks from `way_m` away, itself `depth_m` deep: the CPU twin
    /// of `sf_fx_bevy`'s `water_update.wgsl`.
    #[must_use]
    pub fn seen(&self, colour: Vec3, way_m: f32, depth_m: f32) -> Vec3 {
        let through = (-self.sigma_t * way_m.max(0.0)).exp();
        colour * (-self.sigma_t * (self.kd_scale * depth_m.max(0.0))).exp() * through + self.light * (Vec3::ONE - through)
    }
}

/// The three texels: 0 = (σt rgb per metre, mode), 1 = (in-scatter at full depth `L∞` rgb, linear and
/// not exposed, 0), 2 = (the surface plane's level, render-space y, 0, 0). `translucent_fog.wesl`
/// reads them in this order.
#[must_use]
#[allow(clippy::cast_precision_loss)] // the mode is 0..=2
pub fn medium_texels(sigma_t: Vec3, light: Vec3, mode: u32, level: f32) -> [Vec4; 3] {
    [sigma_t.extend(mode as f32), light.extend(0.0), Vec4::new(level, 0.0, 0.0, 0.0)]
}

/// The texels as the image's bytes (little-endian f32, row-major).
fn texel_bytes(texels: &[Vec4; 3]) -> Vec<u8> {
    texels.iter().flat_map(Vec4::to_array).flat_map(f32::to_le_bytes).collect()
}

/// The 3×1 image of no medium.
fn clear_image() -> Image {
    Image::new(
        Extent3d { width: MEDIUM_TEXELS, height: 1, depth_or_array_layers: 1 },
        TextureDimension::D2,
        texel_bytes(&NO_MEDIUM),
        TextureFormat::Rgba32Float,
        RenderAssetUsages::all(),
    )
}

/// Inserts [`TranslucentMedium`] unless present and the render-world upload.
pub(crate) fn init(app: &mut App) {
    if !app.world().contains_resource::<TranslucentMedium>() {
        let texels = app.world_mut().get_resource_mut::<Assets<Image>>().map(|mut images| images.add(clear_image())).unwrap_or_default();
        app.insert_resource(TranslucentMedium { texels });
    }
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    render_app
        .init_resource::<ViewMedium>()
        .init_resource::<ExtractedMedium>()
        .add_systems(ExtractSchedule, extract_medium)
        .add_systems(Render, upload_view_medium.in_set(RenderSystems::PrepareResources));
}

/// Render world: the medium image's handle.
#[derive(Resource, Default)]
struct ExtractedMedium(Option<Handle<Image>>);

#[allow(clippy::needless_pass_by_value)] // a system's parameters
fn extract_medium(mut out: ResMut<ExtractedMedium>, medium: Extract<Option<Res<TranslucentMedium>>>) {
    let wanted = medium.as_ref().map(|m| m.texels.clone());
    if out.0 != wanted {
        out.0 = wanted;
    }
}

/// Writes [`ViewMedium`] into the medium image's GPU texture, every frame (48 bytes: cheaper than
/// tracking changes); the texture and its view stay the same objects, so the bind groups of the
/// materials holding them stay valid. Skipped while the image isn't prepared yet.
#[allow(clippy::needless_pass_by_value)] // a system's parameters
fn upload_view_medium(medium: Res<ExtractedMedium>, view: Res<ViewMedium>, images: Res<RenderAssets<GpuImage>>, queue: Res<RenderQueue>) {
    let Some(gpu) = medium.0.as_ref().and_then(|h| images.get(h)) else { return };
    queue.write_texture(
        gpu.texture.as_image_copy(),
        &texel_bytes(&view.0),
        TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(MEDIUM_TEXELS * 16), rows_per_image: Some(1) },
        Extent3d { width: MEDIUM_TEXELS, height: 1, depth_or_array_layers: 1 },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHADER: &str = include_str!("translucent_fog.wesl");

    #[test]
    fn texels_carry_the_medium_in_the_shaders_order() {
        let t = medium_texels(Vec3::new(0.1, 0.2, 0.3), Vec3::new(4.0, 5.0, 6.0), MEDIUM_PLANE, -1.5);
        assert_eq!(t[0], Vec4::new(0.1, 0.2, 0.3, 2.0));
        assert_eq!(t[1], Vec4::new(4.0, 5.0, 6.0, 0.0));
        assert_eq!(t[2], Vec4::new(-1.5, 0.0, 0.0, 0.0));
        assert_eq!(medium_texels(Vec3::ZERO, Vec3::ZERO, MEDIUM_NONE, 0.0), NO_MEDIUM);
        assert_eq!(ViewMedium::default().0, NO_MEDIUM);
    }

    #[test]
    fn the_clear_image_is_no_medium() {
        let image = clear_image();
        assert_eq!(image.texture_descriptor.format, TextureFormat::Rgba32Float);
        assert_eq!(image.width(), MEDIUM_TEXELS);
        assert_eq!(image.height(), 1);
        let bytes = image.data.expect("the clear image has data");
        assert_eq!(bytes.len(), MEDIUM_TEXELS as usize * 16);
        assert!(bytes.iter().all(|b| *b == 0), "every texel zero: mode NONE");
        let t = medium_texels(Vec3::ONE, Vec3::splat(2.0), MEDIUM_WHOLE, 3.0);
        let b = texel_bytes(&t);
        assert_eq!(b[12..16], 1.0f32.to_le_bytes(), "texel 0 .w = mode");
        assert_eq!(b[32..36], 3.0f32.to_le_bytes(), "texel 2 .x = level");
    }

    #[test]
    fn the_shader_reads_the_same_layout_and_modes() {
        for (name, value) in [("MEDIUM_NONE", MEDIUM_NONE), ("MEDIUM_WHOLE", MEDIUM_WHOLE), ("MEDIUM_PLANE", MEDIUM_PLANE)] {
            let line = format!("const {name}: u32 = {value}u;");
            assert!(SHADER.contains(&line), "translucent_fog.wesl lacks `{line}`");
        }
        for texel in 0..MEDIUM_TEXELS {
            let load = format!("textureLoad(medium, vec2<i32>({texel}, 0), 0)");
            assert!(SHADER.contains(&load), "translucent_fog.wesl never reads texel {texel} (`{load}`)");
        }
        // The twin of sf_water::underwater::EXIT_MIN_RISE (this crate does not depend on sf_water).
        assert!(SHADER.contains("const MEDIUM_EXIT_MIN_RISE: f32 = 1e-6;"));
    }

    #[test]
    fn a_headless_app_gets_the_clear_medium() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>();
        init(&mut app);
        let medium = app.world().resource::<TranslucentMedium>().clone();
        let images = app.world().resource::<Assets<Image>>();
        let image = images.get(&medium.texels).expect("the medium image is an asset");
        assert_eq!(image.texture_descriptor.format, TextureFormat::Rgba32Float);
    }
}
