//! Broken DDS and KTX2 files (`sf_damage`): the cap, the rewrap and the decode of what is read.

use sf_damage::Broken;

use super::*;
use crate::cook::{AlphaUse, Role};
use crate::ktx2_out::{BlockFormat, level_len, mip_count, write_ktx2};
use crate::rewrap::tests::{Pf, dds, noise};
use crate::rewrap::{Rewrap, decode_every, decode_level, read_source, rewrap};

const SIDE: u32 = 16;

fn levels(format: BlockFormat, count: u32) -> Vec<Vec<u8>> {
    (0..count).map(|l| noise(level_len(format, level_size(SIDE, l), level_size(SIDE, l)), l)).collect()
}

fn ktx2(format: BlockFormat) -> Vec<u8> {
    write_ktx2(format, SIDE, SIDE, &levels(format, mip_count(SIDE, SIDE)))
}

fn cap(bytes: &[u8]) -> Result<(), String> {
    for side in [None, Some(8), Some(1)] {
        let (kept, plan) = cap_ktx2(bytes, side).map_err(|e| e.to_string())?;
        // Read again: what is kept must be readable as far as the whole file was.
        assert!(plan.skip == 0 || Layout::parse(&kept).is_ok(), "a trimmed file nobody can read");
    }
    Ok(())
}

fn blocks(bytes: &[u8]) -> Result<(), String> {
    if let Some(source) = read_source(bytes).map_err(|e| format!("{e:?}"))? {
        let (width, height) = (source.width, source.height);
        let whole = decode_level(source.format, source.levels[0], width, height);
        assert_eq!(whole.len(), width as usize * height as usize * 4);
        for stride in [1, 7, 64] {
            let some = decode_every(source.format, source.levels[0], width, height, stride);
            assert_eq!(some.len(), whole.len().div_ceil(stride * 4) * 4);
        }
    }
    match rewrap(bytes, Role::Color { alpha: AlphaUse::None }) {
        Rewrap::Rewrapped(_) => Ok(()),
        other => Err(format!("{other:?}")),
    }
}

fn run(cases: u64, seed: u64) {
    let broken = |reader| Broken::new(reader).seed(seed).cases(cases);
    let dxt1 = levels(BlockFormat::Bc1, 3).concat();
    broken("sf_texture.level_cap").bytes(&ktx2(BlockFormat::Bc1), cap);
    broken("sf_texture.ktx2").bytes(&ktx2(BlockFormat::Bc1), blocks);
    broken("sf_texture.ktx2 bc7").bytes(&ktx2(BlockFormat::Bc7), blocks);
    broken("sf_texture.dds").bytes(&dds(Pf::FourCc(b"DXT1"), SIDE, SIDE, 3, true, 0, &dxt1), blocks);
    broken("sf_texture.dds dx10").bytes(&dds(Pf::Dxgi(71), SIDE, SIDE, 3, true, 0, &dxt1), blocks);
}

#[test]
fn a_broken_texture_is_an_error() {
    run(1500, 1);
}

#[test]
#[ignore = "measurement: the long run over broken textures, minutes"]
fn long_run() {
    run(50_000, 2);
}

/// `file` with the little-endian number at `at` set to `value`.
fn with<const N: usize>(file: &[u8], at: usize, value: [u8; N]) -> Vec<u8> {
    let mut file = file.to_vec();
    file[at..at + N].copy_from_slice(&value);
    file
}

#[test]
fn numbers_near_the_end_of_64_bits_are_errors() {
    let good = ktx2(BlockFormat::Bc1);
    assert_eq!(cap(&good), Ok(()));
    let most = u64::MAX.to_le_bytes();
    // The count of levels, then offset and length of the global data, then of the second level.
    assert!(cap(&with(&good, 40, u32::MAX.to_le_bytes())).is_err());
    assert!(cap(&with(&with(&good, 64, most), 72, most)).is_err());
    let second = HEADER_LEN + LevelIndex::LENGTH;
    assert!(cap(&with(&with(&good, second, most), second + 8, most)).is_err());
    // What it says of its size in memory is only counted.
    let (_, plan) = cap_ktx2(&with(&with(&good, second + 16, most), second + 40, most), Some(8)).map_err(|e| e.to_string()).expect("fits");
    assert_eq!(plan.bytes_kept, u64::MAX);
    // The sides of a texel block, counted from 0.
    let descriptor = u32::from_le_bytes([good[48], good[49], good[50], good[51]]) as usize;
    assert!(blocks(&with(&good, descriptor + 16, [u8::MAX])).expect_err("a mad block").contains("256 texels"));
    // Both sides at the end of 32 bits: more bytes than there are numbers for.
    let large = with(&dds(Pf::FourCc(b"DXT5"), SIDE, SIDE, 1, true, 0, &[0; 256]), 12, [u8::MAX; 8]);
    assert!(blocks(&large).expect_err("a mad size").contains("level 0 truncated"));
}
