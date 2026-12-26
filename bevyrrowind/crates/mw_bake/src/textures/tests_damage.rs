//! Broken pictures (`sf_damage`): the uncompressed DDS and KTX2 this crate reads itself, and TGA, BMP and PNG.

use ddsfile::{D3DFormat, DxgiFormat};
use image::{ExtendedColorType, ImageFormat};
use sf_damage::Broken;

use super::tests::{dds, dx10, ktx2};
use super::*;

const SIDE: u32 = 16;

fn grey(bytes: usize) -> Vec<u8> {
    (0..=250u8).cycle().step_by(37).take(bytes).collect()
}

/// A palette, then an index a texel, by the raw flag `ddsfile` cannot write.
fn p8() -> Vec<u8> {
    let texels = (SIDE * SIDE) as usize;
    let mut file = dds(D3DFormat::L8, &grey(texels), SIDE, SIDE);
    file[80..84].copy_from_slice(&DDPF_PALETTEINDEXED8.to_le_bytes());
    file.truncate(DDS_DATA);
    file.extend(grey(PALETTE_LEN + texels));
    file
}

fn picture(format: ImageFormat) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::write_buffer_with_format(&mut out, &grey((SIDE * SIDE * 4) as usize), SIDE, SIDE, ExtendedColorType::Rgba8, format).unwrap();
    out.into_inner()
}

fn read(path: &str, bytes: &[u8]) -> Result<(), String> {
    let whole = decode_rgba(path, bytes)?;
    assert_eq!(whole.rgba.len(), whole.width as usize * whole.height as usize * 4);
    let some = decode_texels(path, bytes, |_| 7)?;
    assert_eq!(some.len(), whole.rgba.len().div_ceil(7 * 4) * 4);
    Ok(())
}

fn run(cases: u64, seed: u64) {
    let texels = (SIDE * SIDE) as usize;
    let files = [
        ("mw_bake.dds", "a.dds", dds(D3DFormat::A8R8G8B8, &grey(texels * 4), SIDE, SIDE)),
        ("mw_bake.dds 16 bit", "a.dds", dds(D3DFormat::A1R5G5B5, &grey(texels * 2), SIDE, SIDE)),
        ("mw_bake.dds dx10", "a.dds", dx10(DxgiFormat::R8G8B8A8_UNorm, &grey(texels * 4), SIDE, SIDE)),
        ("mw_bake.dds palette", "a.dds", p8()),
        ("mw_bake.ktx2", "a.ktx2", ktx2(37, SIDE, SIDE, &grey(texels * 4))),
        ("mw_bake.tga", "a.tga", picture(ImageFormat::Tga)),
        ("mw_bake.bmp", "a.bmp", picture(ImageFormat::Bmp)),
        ("mw_bake.png", "a.png", picture(ImageFormat::Png)),
    ];
    for (reader, path, good) in files {
        // A PNG may truly hold 8,256 texels a byte.
        let each = if path == "a.png" { 1032 * 8 * 10 } else { 1024 };
        Broken::new(reader).seed(seed).cases(cases).memory(8 << 20, each).bytes(&good, |bytes| read(path, bytes));
    }
}

#[test]
fn a_broken_picture_is_an_error() {
    run(1000, 1);
}

#[test]
#[ignore = "measurement: the long run over broken pictures, minutes"]
fn long_run() {
    run(50_000, 2);
}

/// A small file that says it is 11,000 texels wide and high: before, half a gigabyte was taken for it.
#[test]
fn a_size_the_file_cannot_hold_is_named() {
    let mut tga = picture(ImageFormat::Tga);
    let side = 11_000u16.to_le_bytes();
    tga[12..16].copy_from_slice(&[side[0], side[1], side[0], side[1]]);
    let refused = decode_rgba("a.tga", &tga).map(|p| p.width).expect_err("a mad size");
    assert!(refused.contains("11000x11000 texels in a file of"), "{refused}");
}
