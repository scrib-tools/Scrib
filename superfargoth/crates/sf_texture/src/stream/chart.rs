//! Synthetic streaming test textures: a full BC1 chain whose every level shows its level number
//! in big digits on a checker, so the resident level reads off the screen (the texture-stream
//! lab and the streamer's headless tests). Each block is one solid colour, so encoding is a
//! table write, fast at 4096².

use crate::ktx2_out::{BlockFormat, mip_count, write_ktx2};

/// Per level, the tinted background (level 0 red, 1 orange, 2 yellow, 3 green, 4 cyan, 5 blue,
/// 6 purple, 7 magenta, then white and greys): a debug palette, not a tunable.
const TINTS: [[u8; 3]; 13] = [
    [230, 40, 40],
    [240, 140, 30],
    [235, 220, 40],
    [60, 200, 70],
    [40, 200, 210],
    [50, 90, 230],
    [140, 60, 220],
    [220, 60, 200],
    [240, 240, 240],
    [180, 180, 180],
    [130, 130, 130],
    [90, 90, 90],
    [60, 60, 60],
];

/// 3×5 digit glyphs, rows top to bottom, bit 2 = left column.
const GLYPHS: [[u8; 5]; 10] = [
    [7, 5, 5, 5, 7],
    [2, 6, 2, 2, 7],
    [7, 1, 7, 4, 7],
    [7, 1, 7, 1, 7],
    [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7],
    [7, 4, 7, 5, 7],
    [7, 1, 1, 1, 1],
    [7, 5, 7, 5, 7],
    [7, 5, 7, 1, 7],
];

fn rgb565(c: [u8; 3]) -> u16 {
    (u16::from(c[0] >> 3) << 11) | (u16::from(c[1] >> 2) << 5) | u16::from(c[2] >> 3)
}

fn scale(c: [u8; 3], num: u16, den: u16) -> [u8; 3] {
    c.map(|v| u8::try_from(u16::from(v) * num / den).unwrap_or(u8::MAX))
}

/// One level of `side`² texels: a 8×8 checker of `bg` / darker `bg`, and the level number in
/// black, centred, as tall as half the level (levels under 16 texels are plain `bg`).
fn level(side: u32, level_no: u32, bg: [u8; 3]) -> Vec<u8> {
    let blocks = side.div_ceil(4).max(1);
    let light = rgb565(bg);
    let dark = rgb565(scale(bg, 3, 4));
    let ink = rgb565([10, 10, 10]);
    let digits: Vec<usize> = level_no.to_string().bytes().map(|b| usize::from(b - b'0')).collect();
    // Glyph cell size in blocks: 5 rows over half the level.
    let cell = (blocks / 10).max(1);
    let text_w = u32::try_from(digits.len()).unwrap_or(1) * 4 * cell;
    let (x0, y0) = (blocks.saturating_sub(text_w) / 2, blocks.saturating_sub(5 * cell) / 2);
    let mut out = Vec::with_capacity(blocks as usize * blocks as usize * 8);
    for by in 0..blocks {
        for bx in 0..blocks {
            let checker = blocks >= 8 && ((bx * 8 / blocks) + (by * 8 / blocks)) % 2 == 1;
            let mut c = if checker { dark } else { light };
            if blocks >= 4 && bx >= x0 && by >= y0 {
                let (cx, cy) = ((bx - x0) / cell, (by - y0) / cell);
                let (d, col) = ((cx / 4) as usize, cx % 4);
                if cy < 5 && col < 3 && d < digits.len() && GLYPHS[digits[d]][cy as usize] & (4 >> col) != 0 {
                    c = ink;
                }
            }
            out.extend_from_slice(&c.to_le_bytes());
            out.extend_from_slice(&c.to_le_bytes());
            out.extend_from_slice(&[0; 4]);
        }
    }
    out
}

/// A KTX2 (BC1 sRGB) of `side`² texels with a full chain. `tinted`: each level in its
/// [`TINTS`] colour; else every level in `base` (a per-texture colour). Both show the level digit.
pub fn level_chart(side: u32, tinted: bool, base: [u8; 3]) -> Vec<u8> {
    let levels: Vec<Vec<u8>> = (0..mip_count(side, side))
        .map(|l| level((side >> l).max(1), l, if tinted { TINTS[(l as usize).min(TINTS.len() - 1)] } else { base }))
        .collect();
    write_ktx2(BlockFormat::Bc1Srgb, side, side, &levels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level_cap::Layout;

    #[test]
    fn a_chart_is_a_full_bc1_chain() {
        let file = level_chart(256, true, [128, 128, 128]);
        let layout = Layout::parse(&file).unwrap();
        assert_eq!(layout.levels.len(), 9);
        assert_eq!(layout.levels[0].uncompressed_byte_length, 64 * 64 * 8);
        // Level 0 is red, level 3 green: the first block's colour.
        let at = |l: usize| {
            let off = usize::try_from(layout.levels[l].byte_offset).unwrap();
            u16::from_le_bytes([file[off], file[off + 1]])
        };
        assert_eq!(at(0), rgb565(TINTS[0]));
        assert_eq!(at(3), rgb565(TINTS[3]));
    }
}
