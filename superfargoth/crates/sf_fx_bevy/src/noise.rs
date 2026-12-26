//! What flames with depth are made of ([`sf_fx::Volume`]): one small picture with depth, smooth noise that goes on over its sides.

use bevy_asset::{Assets, RenderAssetUsages};
use bevy_ecs::prelude::*;
use bevy_image::{Image, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy_render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::pool::Pool;

/// Blobs to a side (`volume_lib.wgsl` divides by it), and texels to a blob.
const BLOBS: usize = 16; // tunables: const (format: the shader's)
const FINE: usize = 4; // tunables: const (format: smooth enough between the blobs)
const SIDE: usize = BLOBS * FINE;

pub(crate) fn make(mut pool: ResMut<Pool>, mut images: ResMut<Assets<Image>>) {
    pool.noise = images.add(image());
}

fn image() -> Image {
    let texels_a_side = u32::try_from(SIDE).unwrap_or(1);
    let size = Extent3d { width: texels_a_side, height: texels_a_side, depth_or_array_layers: texels_a_side };
    let mut image = Image::new(size, TextureDimension::D3, texels(), TextureFormat::R8Unorm, RenderAssetUsages::RENDER_WORLD);
    let round = ImageAddressMode::Repeat;
    let linear = ImageFilterMode::Linear;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { address_mode_u: round, address_mode_v: round, address_mode_w: round, mag_filter: linear, min_filter: linear, ..ImageSamplerDescriptor::default() });
    image
}

/// A number, 0 to 1, of a blob's corner: a hash of whole numbers.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // 4 bits a side, 16 bits out
fn corner(x: usize, y: usize, z: usize) -> f32 {
    let at = ((x % BLOBS) + BLOBS * ((y % BLOBS) + BLOBS * (z % BLOBS))) as u32;
    let mut h = at.wrapping_add(1).wrapping_mul(0x9E37_79B1);
    h = (h ^ (h >> 15)).wrapping_mul(0x85EB_CA77);
    h = (h ^ (h >> 13)).wrapping_mul(0xC2B2_AE3D);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // 64 a side, a byte each
fn texels() -> Vec<u8> {
    let smooth: [f32; FINE] = std::array::from_fn(|i| {
        let t = i as f32 / FINE as f32;
        t * t * (3.0 - 2.0 * t)
    });
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let mut all = Vec::with_capacity(SIDE * SIDE * SIDE);
    for i in 0..SIDE * SIDE * SIDE {
        let at = [i % SIDE, i / SIDE % SIDE, i / (SIDE * SIDE)];
        let (cell, way) = (at.map(|a| a / FINE), at.map(|a| smooth[a % FINE]));
        let line = |up, deep| mix(corner(cell[0], up, deep), corner(cell[0] + 1, up, deep), way[0]);
        let plane = |deep| mix(line(cell[1], deep), line(cell[1] + 1, deep), way[1]);
        all.push((mix(plane(cell[2]), plane(cell[2] + 1), way[2]) * 255.0).round() as u8);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    /// It uses most of its range, has no steps, also not over its sides.
    #[test]
    fn it_is_smooth_and_goes_on_over_its_sides() {
        let all = texels();
        let at = |x: usize, y: usize, z: usize| f32::from(all[x % SIDE + SIDE * (y % SIDE + SIDE * (z % SIDE))]) / 255.0;
        let (least, most) = all.iter().fold((255, 0), |(a, b), v| (a.min(*v), b.max(*v)));
        assert!(all.len() == SIDE.pow(3) && least < 25 && most > 230, "{least} {most}");
        let steepest = (0..SIDE.pow(3)).map(|i| {
            let (x, y, z) = (i % SIDE, i / SIDE % SIDE, i / (SIDE * SIDE));
            let here = at(x, y, z);
            [at(x + 1, y, z), at(x, y + 1, z), at(x, y, z + 1)].into_iter().map(|v| (v - here).abs()).fold(0.0, f32::max)
        }).fold(0.0, f32::max);
        // The steepest a smoothstep between 0 and 1 over four texels gets is 0.34 a texel.
        assert!(steepest < 0.36, "{steepest}");
    }
}
