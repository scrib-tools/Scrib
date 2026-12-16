//! From the studio's large raw image to the finished picture, and its file. No Bevy, no GPU; runs on a task.

use std::io::Cursor;
use std::path::Path;

use bevy_math::UVec2;

/// A finished picture: straight-alpha sRGB, 4 bytes a pixel, no padding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pixels {
    pub size: UVec2,
    pub rgba: Vec<u8>,
}

fn decode(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn encode(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    unit(if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 })
}

fn unit(c: f32) -> u8 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..=255 after the clamp
    let byte = (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    byte
}

/// Averages `by` x `by` drawn pixels into one. `raw` is what the GPU gives back: sRGB, drawn over nothing (so its
/// colours are already multiplied by their alpha), rows padded to any length. The mean is taken in linear light, then
/// the alpha divided out, which is what UI blends. `None` when the size is wrong or every pixel is transparent.
pub(crate) fn pack(raw: &[u8], size: UVec2, by: u32) -> Option<Pixels> {
    let (width, height, by) = (size.x as usize, size.y as usize, by as usize);
    let stride = raw.len() / (height * by).max(1);
    if width == 0 || stride < width * by * 4 {
        return None;
    }
    let linear: Vec<f32> = (0..=255).map(decode).collect();
    #[allow(clippy::cast_precision_loss)] // at most 8 x 8
    let share = 1.0 / (by * by) as f32;
    let mut rgba = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0.0f32; 4];
            for row in 0..by {
                let start = (y * by + row) * stride + x * by * 4;
                for p in raw[start..start + by * 4].as_chunks::<4>().0 {
                    for c in 0..3 {
                        sum[c] += linear[usize::from(p[c])];
                    }
                    sum[3] += f32::from(p[3]) / 255.0;
                }
            }
            if sum[3] > 0.0 {
                rgba.extend([encode(sum[0] / sum[3]), encode(sum[1] / sum[3]), encode(sum[2] / sum[3]), unit(sum[3] * share)]);
            } else {
                rgba.extend([0; 4]);
            }
        }
    }
    rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 0).then_some(Pixels { size, rgba })
}

/// Writes the picture as PNG under a temporary name, then renames it: no reader ever sees half a file.
pub(crate) fn write(file: &Path, pixels: &Pixels) -> std::io::Result<()> {
    let mut bytes = Vec::new();
    {
        let mut png = png::Encoder::new(&mut bytes, pixels.size.x, pixels.size.y);
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        png.write_header().and_then(|mut w| w.write_image_data(&pixels.rgba)).map_err(std::io::Error::other)?;
    }
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let temporary = file.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&temporary, bytes)?;
    std::fs::rename(&temporary, file).inspect_err(|_| {
        let _ = std::fs::remove_file(&temporary);
    })
}

/// The picture in `file`, `None` when there is none, or a broken one, or one of another size.
pub(crate) fn read(file: &Path, size: UVec2) -> Option<Pixels> {
    let bytes = std::fs::read(file).ok()?;
    let mut png = png::Decoder::new(Cursor::new(bytes)).read_info().ok()?;
    let info = png.info();
    if (info.width, info.height, info.color_type, info.bit_depth) != (size.x, size.y, png::ColorType::Rgba, png::BitDepth::Eight) {
        return None;
    }
    let mut rgba = vec![0; png.output_buffer_size()?];
    png.next_frame(&mut rgba).ok()?;
    Some(Pixels { size, rgba })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_are_averaged_in_light_and_keep_their_colour() {
        // Two drawn pixels a side, rows padded to 12 bytes: three quarters white, one quarter nothing.
        let raw = [[255, 255, 255, 255, 255, 255, 255, 255, 9, 9, 9, 9], [255, 255, 255, 255, 0, 0, 0, 0, 9, 9, 9, 9]].concat();
        let p = pack(&raw, UVec2::ONE, 2).expect("seen");
        assert_eq!(p.rgba, [255, 255, 255, 191]);
        // Opaque black beside opaque white: half the light, not half the number.
        let raw = [[0, 0, 0, 255, 255, 255, 255, 255], [0, 0, 0, 255, 255, 255, 255, 255]].concat();
        assert_eq!(pack(&raw, UVec2::ONE, 2).expect("seen").rgba, [188, 188, 188, 255]);
    }

    #[test]
    fn nothing_drawn_is_no_picture() {
        assert_eq!(pack(&[0; 64], UVec2::splat(4), 1), None);
        assert_eq!(pack(&[255; 60], UVec2::splat(4), 1), None, "too few bytes");
        assert_eq!(pack(&[], UVec2::ZERO, 1), None);
    }

    #[test]
    fn a_file_gives_the_same_picture_back_and_a_broken_one_none() {
        let dir = tempfile::tempdir().expect("folder");
        let file = dir.path().join("deeper").join("a.png");
        let size = UVec2::new(3, 2);
        let pixels = Pixels { size, rgba: (0..24).collect() };
        assert_eq!(read(&file, size), None);
        write(&file, &pixels).expect("written");
        assert_eq!(read(&file, size), Some(pixels.clone()));
        assert_eq!(read(&file, UVec2::new(2, 3)), None, "another size");
        assert_eq!(std::fs::read_dir(file.parent().expect("folder")).expect("listed").count(), 1, "no temporary file left");
        let whole = std::fs::read(&file).expect("bytes");
        for broken in [&whole[..whole.len() / 2], b"not a picture", b""] {
            std::fs::write(&file, broken).expect("broken");
            assert_eq!(read(&file, size), None);
        }
        write(&file, &pixels).expect("written over the broken one");
        assert_eq!(read(&file, size), Some(pixels));
    }
}
