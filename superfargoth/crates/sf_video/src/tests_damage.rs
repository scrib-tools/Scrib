//! Damaged Bink files (`sf_damage`). No good one may be in the repo, so the small one here is written by hand, from what
//! the decoder reads: a header, the tables of the tracks and the frames, and frames of blocks that need no pixels.

use std::io::Cursor;

use sf_damage::Broken;

use super::BinkFormat;
use crate::{Frame, VideoFormat};

const BLOCKS: u32 = 4;

/// Bits, the lowest first.
#[derive(Default)]
struct Bits(Vec<u8>, usize);

impl Bits {
    fn put(&mut self, value: u32, bits: u32) {
        for bit in 0..bits {
            if self.1.is_multiple_of(8) {
                self.0.push(0);
            }
            *self.0.last_mut().expect("just pushed") |= u8::from(value >> bit & 1 == 1) << (self.1 % 8);
            self.1 += 1;
        }
    }

    fn word(&mut self) {
        while !self.1.is_multiple_of(32) {
            self.put(0, 1);
        }
    }

    /// A plane of one kind of block: the trees, then everything its rows ask for, read before the first row.
    fn plane(&mut self, blocks: u32, kind: u32) {
        // 7 trees and the 16 of the colours, each the plain one.
        for _ in 0..23 {
            self.put(0, 4);
        }
        let width = |values: u32| 32 - (values + 511).leading_zeros();
        // The kinds, and those of the big blocks (fill): how many, "one value for all", and which.
        for kind in [kind, 6] {
            self.put(blocks * blocks, 10);
            self.put(1, 1);
            self.put(kind, 4);
        }
        // Colours: how many, one for all, its two halves.
        self.put(blocks * blocks, width(blocks * 64));
        for (value, bits) in [(1, 1), (7, 4), (3, 4)] {
            self.put(value, bits);
        }
        // Patterns, moves, brightness and runs: none.
        for bits in [width(blocks * 8), 10, 10, 10, 10, width(blocks * 48)] {
            self.put(0, bits);
        }
        self.word();
    }
}

fn frame(kind: u32) -> Vec<u8> {
    // The audio of one track: its length, then what it unpacks to, then silence.
    let mut packet = 204u32.to_le_bytes().to_vec();
    packet.extend(4096u32.to_le_bytes());
    packet.resize(4 + 204, 0);
    let mut video = Bits::default();
    video.put(0, 32);
    video.plane(BLOCKS, kind);
    video.plane(BLOCKS / 2, kind);
    video.plane(BLOCKS / 2, kind);
    packet.extend(video.0);
    packet
}

/// 32 x 32 pixels, one stereo track, and frames of filled, unchanged, big and again unchanged blocks.
fn good(version: u8) -> Vec<u8> {
    let mut frames = [frame(6), frame(0), frame(1), frame(0)];
    if version != b'i' {
        // The other versions lay their streams out otherwise; nothing but zeros is an unchanged picture in each.
        for frame in &mut frames {
            frame[208..].fill(0);
        }
    }
    let tables = 44 + 12 + 4 * (frames.len() + 1);
    let length = tables + frames.iter().map(Vec::len).sum::<usize>();
    let word = |n: usize| u32::try_from(n).expect("small").to_le_bytes();
    let mut out = vec![b'B', b'I', b'K', version];
    let largest = frames.iter().map(Vec::len).max().expect("some");
    let side = BLOCKS as usize * 8;
    for n in [length - 8, frames.len(), largest, frames.len(), side, side, 15, 1, 0, 1, 8192] {
        out.extend(word(n));
    }
    out.extend(22050u16.to_le_bytes());
    out.extend(0x7000u16.to_le_bytes());
    out.extend(word(0));
    let mut at = tables;
    for frame in &frames {
        out.extend(word(at | usize::from(at == tables)));
        at += frame.len();
    }
    out.extend(word(at));
    out.extend(frames.concat());
    out
}

fn play(bytes: &[u8]) -> Result<u32, String> {
    let mut source = BinkFormat.open(Box::new(Cursor::new(bytes.to_vec()))).map_err(|e| e.to_string())?;
    let (mut frame, mut sound, mut played) = (Frame::default(), Vec::new(), 0);
    while played < 8 && source.next_frame(&mut frame).map_err(|e| e.to_string())?.is_some() {
        source.next_audio(&mut sound).map_err(|e| e.to_string())?;
        played += 1;
    }
    source.seek_start().map_err(|e| e.to_string())?;
    Ok(played)
}

fn changed(at: usize, value: u32) -> Vec<u8> {
    let mut file = good(b'i');
    file[at..at + 4].copy_from_slice(&value.to_le_bytes());
    file
}

#[test]
fn the_small_video_plays() {
    for version in *b"ibfk" {
        assert_eq!(play(&good(version)), Ok(4));
    }
}

#[test]
fn counts_and_sizes_are_held_against_the_file() {
    let error = |at, value| play(&changed(at, value)).expect_err("a broken header");
    assert!(error(40, u32::MAX).contains("audio tracks"));
    assert!(error(8, 1_000_000).contains("1000000 frames"));
    let mut large = changed(20, 32_768);
    large[24..28].copy_from_slice(&32_768u32.to_le_bytes());
    assert!(play(&large).expect_err("a broken header").contains("32768x32768"));
    // The first frame begins behind the end of the file.
    let mut away = changed(56, 0x7000_0000);
    away[60..64].copy_from_slice(&0x7000_1000u32.to_le_bytes());
    assert!(play(&away).is_err());
    assert!(error(32, u32::MAX).contains("seconds for one frame"));
    // A promise of large frames costs nothing.
    let mut vain = changed(4, u32::MAX);
    vain[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(play(&vain), Ok(4));
}

fn run(cases: u64, seed: u64) {
    for version in *b"ibfk" {
        // A picture within the limit takes its room however short the file is.
        Broken::new("sf_video.bink").seed(seed).cases(cases).memory(2 << 30, 256).bytes(&good(version), |bytes| play(bytes).map(drop));
    }
}

#[test]
fn a_broken_video_is_an_error() {
    run(3000, 1);
}

#[test]
#[ignore = "measurement: the long run over broken videos, minutes"]
fn long_run() {
    run(100_000, 2);
}
