//! Layer 3 of the terrain: a generic ground window input (`shore-sim.md` C3). A writer (the shore's sand solver,
//! `sf_shore_bevy`) publishes two textures over a square of the world: `delta` (`RG32F`: height minus the base ground,
//! and the depth of the water standing on it, metres) and `wet` (`RGBA16F`, the sand state: moisture, film, ripple strength, packing). The terrain vertex adds
//! `delta` (main, prepass, shadow and motion vector passes) and the main fragment tilts its normal by its gradient; the
//! state feeds the sand look (C4).
//!
//! The square is [`GroundWindowFrame`] (world XZ centre, side, local axes), as `sf_shore::ShoreFrame` uses; the
//! shader's weight is Swash's `domain_mask` (`src/render/common.wgsl:7-10` at `339d120`: a smoothstep over the last
//! 3 m of the square) times the window's `fade` (`0` off, the moving window's fade-in, D3). Outside the square, at its
//! faded edge or with `fade` 0 the delta is 0: the shader (`common.wesl` `ground_window_at`) and its CPU twin
//! ([`sample_delta`]) are the same rule.
//!
//! The textures are Bevy `Image`s owned by the terrain (made with the terrain's material in `setup_terrain`), bound
//! by [`crate::TerrainMaterial`] at 114/115 (+ sampler 116), and written by the writer as render attachments.

#![allow(
    clippy::many_single_char_names,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::cast_possible_wrap
)]

use bevy_asset::{Handle, RenderAssetUsages};
use bevy_ecs::prelude::Resource;
use bevy_image::{Image, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy_math::Vec2;
use bevy_render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};

/// Side of the ground window's `delta` and `wet` textures, texels.
// tunables: const (capacity: the largest sand grid, `sf_shore::sand::sand_cells_for` 1024 or 2048; the writer resamples)
pub const GROUND_WINDOW_TEXELS: u32 = 2048;

/// Where the window lies: world XZ centre `at`, side `size` (m), local +X `ex` and +Z `ez` in world XZ (unit).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundWindowFrame {
    pub at: Vec2,
    pub size: f32,
    pub ex: Vec2,
    pub ez: Vec2,
}

impl GroundWindowFrame {
    /// World XZ to the window's local frame (metres from the centre).
    #[must_use]
    pub fn to_local(&self, world: Vec2) -> Vec2 {
        let d = world - self.at;
        Vec2::new(d.dot(self.ex), d.dot(self.ez))
    }

    /// Local metres to world XZ.
    #[must_use]
    pub fn to_world(&self, local: Vec2) -> Vec2 {
        self.at + self.ex * local.x + self.ez * local.y
    }

    /// Swash's `domain_mask` (`src/render/common.wgsl:7-10` at `339d120`): 0 outside the square, smoothstep from
    /// 0.1 m to 3 m inside its edge, 1 inside.
    #[must_use]
    pub fn mask(&self, local: Vec2) -> f32 {
        let e = 0.5 * self.size - local.x.abs().max(local.y.abs());
        smoothstep(0.1, 3.0, e)
    }
}

/// The terrain's ground window input (layer 3): the square and its fade, and the two textures a writer fills.
/// `frame: None` or `fade <= 0` draws nothing; `delta` and `wet` are `GROUND_WINDOW_TEXELS`², zero until written.
#[derive(Resource, Clone, Debug, Default)]
pub struct GroundWindow {
    pub frame: Option<GroundWindowFrame>,
    pub fade: f32,
    pub delta: Handle<Image>,
    pub wet: Handle<Image>,
    /// Sea rest level, world Y metres (the sand look's dry far state and ripple flavour, C4).
    pub sea_level: f32,
    /// Simulated time, seconds (the draining film's pattern creep, C4).
    pub time: f32,
}

impl GroundWindow {
    /// No window: the layer draws nothing.
    pub fn clear(&mut self) {
        self.frame = None;
        self.fade = 0.0;
    }
}

/// The window's `delta` texture (`RG32F`: height change and water depth, metres): zero-filled, renderable (the writer publishes into it as a render
/// attachment) and sampled non-filtered (the shader reads it bilinearly with `textureLoad`).
#[must_use]
pub fn delta_image() -> Image {
    let size = GROUND_WINDOW_TEXELS;
    let extent = Extent3d { width: size, height: size, depth_or_array_layers: 1 };
    let mut image = Image::new_fill(extent, TextureDimension::D2, &[0u8; 8], TextureFormat::Rg32Float, RenderAssetUsages::RENDER_WORLD);
    image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
    image
}

/// The window's `wet` texture (`RGBA16F`: the sand state, moisture, film, ripple strength, packing): zero-filled,
/// renderable, linear clamped (at the window rim the mask fades the value to 0 before the edge is reached).
#[must_use]
pub fn wet_image() -> Image {
    let size = GROUND_WINDOW_TEXELS;
    let extent = Extent3d { width: size, height: size, depth_or_array_layers: 1 };
    let mut image = Image::new_fill(extent, TextureDimension::D2, &[0u8; 8], TextureFormat::Rgba16Float, RenderAssetUsages::RENDER_WORLD);
    image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..ImageSamplerDescriptor::default()
    });
    image
}

/// GLSL/WGSL `smoothstep(edge0, edge1, x)`.
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// CPU twin of `common.wesl` `ground_window_at`: the bilinear `delta` at `world_xz` and its weight (domain mask x
/// fade), both in the frame's space, for a `texels` x `texels` row-major `delta` field. `0` outside the square, at
/// its faded edge and with `fade` 0.
#[must_use]
pub fn sample_delta(frame: &GroundWindowFrame, fade: f32, texels: u32, delta: &[f32], world_xz: Vec2) -> (f32, f32) {
    if fade <= 0.0 || frame.size <= 0.0 || texels == 0 {
        return (0.0, 0.0);
    }
    let local = frame.to_local(world_xz);
    let w = frame.mask(local) * fade.clamp(0.0, 1.0);
    if w <= 0.0 {
        return (0.0, 0.0);
    }
    let n = texels as i32;
    let side = texels as f32;
    let p = (local / frame.size + 0.5) * side - 0.5;
    let i = p.floor();
    let t = p - i;
    let at = |x: i32, y: i32| -> f32 {
        let cx = x.clamp(0, n - 1) as usize;
        let cy = y.clamp(0, n - 1) as usize;
        delta.get(cy * texels as usize + cx).copied().unwrap_or(0.0)
    };
    #[allow(clippy::cast_possible_truncation)]
    let (ix, iy) = (i.x as i32, i.y as i32);
    let lerp = |a: f32, b: f32, f: f32| a + (b - a) * f;
    let d = lerp(lerp(at(ix, iy), at(ix + 1, iy), t.x), lerp(at(ix, iy + 1), at(ix + 1, iy + 1), t.x), t.y);
    (d, w)
}
