#![allow(clippy::float_cmp)]

use glam::{DVec2, IVec2};
use sf_weather::{ClimateIx, ClimateRaster};

use super::*;
use crate::cover::{CoverChannel, DrawnLook, SurfaceLayer};
use crate::view::{CellSites, TexelRect, fill_moss};
use crate::{CellGrid, Worldspace};

const NORTH: [f32; 2] = [0.0, -1.0];
const LOOK: MossLook = MossLook { amount: 1.0, threshold: 0.2, side_share: 0.7, leaf_gain: 0.5 };

fn at(normal: [f32; 3]) -> MossPoint {
    MossPoint { place: 0.9, normal, open: 1.0, leaves: 0.0, patch: 0.5, age: 1.0, share: 1.0 }
}

#[test]
fn it_grows_on_top_and_on_the_shady_side_only() {
    let of = |n| amount(&at(n), NORTH, &LOOK);
    let (top, shady, sunny, east) = (of([0.0, 1.0, 0.0]), of([0.0, 0.0, -1.0]), of([0.0, 0.0, 1.0]), of([1.0, 0.0, 0.0]));
    assert!(top > shady && shady > 0.2, "{top} {shady}");
    assert_eq!((sunny, east), (0.0, 0.0));
    // Nothing under an overhang, whichever way it looks.
    assert_eq!(of([0.0, -1.0, 0.0]), 0.0);
    assert_eq!(of([0.0, -0.6, -0.8]), 0.0);
}

#[test]
fn it_follows_the_damp() {
    let up = [0.0, 1.0, 0.0];
    let of = |p: MossPoint| amount(&p, NORTH, &LOOK);
    // A dry place is bare whatever the noise says.
    assert_eq!(of(MossPoint { place: 0.0, patch: 1.0, leaves: 1.0, ..at(up) }), 0.0);
    assert_eq!(of(MossPoint { open: 0.0, ..at(up) }), 0.0);
    assert!(of(MossPoint { place: 0.5, leaves: 1.0, ..at(up) }) > of(MossPoint { place: 0.5, ..at(up) }));
    assert!(of(MossPoint { patch: 0.0, ..at(up) }) < of(MossPoint { patch: 1.0, ..at(up) }));
}

/// The same place and normal: a stone and the ground beside it agree at a share of 1, the ground has less below it.
#[test]
fn stone_and_ground_agree() {
    let stone = at([0.1, 0.99, 0.0]);
    let share = SurfaceLayer::new(CoverChannel::Moss, "x").ground_share;
    assert_eq!(amount(&stone, NORTH, &LOOK), amount(&MossPoint { share, ..stone }, NORTH, &LOOK));
    assert!(amount(&MossPoint { share: 0.5, ..stone }, NORTH, &LOOK) < amount(&stone, NORTH, &LOOK));
}

/// A mossy climate west, a dry one east: the cells go over from one to the other.
#[test]
fn a_border_blends() {
    let (mossy, dry) = (ClimateIx(0), ClimateIx(1));
    let raster = ClimateRaster::new(DVec2::splat(-256.0), 256.0, 2, 2, &[Some(mossy), Some(dry), Some(mossy), Some(dry)], 256.0).unwrap();
    let grid = CellGrid::new(Worldspace::new("made-up"), &raster);
    let r = TexelRect { first_cell: IVec2::new(-8, 0), size: glam::UVec2::new(16, 1), texel: glam::UVec2::ZERO };
    let moss = |c: ClimateIx| if c == mossy { 0.8 } else { 0.0 };
    let mut row = Vec::new();
    assert_eq!(fill_moss(moss, CellSites::Grid(&grid), r, &mut row), 204);
    assert_eq!((row.len(), row[0], row[15]), (16, 204, 0));
    assert!(row.windows(2).all(|w| w[1] <= w[0]), "{row:?}");
    assert!(row.iter().any(|v| (20..180).contains(v)), "no step: {row:?}");
    // No grid: the camera's climates everywhere.
    row.clear();
    assert_eq!(fill_moss(moss, CellSites::Uniform(&[(mossy, 0.5), (dry, 0.5)]), r, &mut row), 102);
}

#[test]
fn a_drawn_look_tiles_and_has_heights() {
    let look = DrawnLook { low: [20, 30, 10], high: [110, 130, 50], tufts: 8, seed: 4 };
    let n = 64;
    let picture = look.picture(n);
    assert_eq!(picture.len(), (n * n * 4) as usize);
    let height = |x: u32, y: u32| i32::from(picture[((y * n + x) * 4 + 3) as usize]);
    let step = |a: i32, b: i32| (a - b).abs();
    // The steps over the edge are no larger than those inside.
    let inside = (0..n).flat_map(|y| (1..n).map(move |x| (x, y))).map(|(x, y)| step(height(x, y), height(x - 1, y))).max().unwrap();
    assert!((0..n).all(|y| step(height(0, y), height(n - 1, y)) <= inside && step(height(y, 0), height(y, n - 1)) <= inside + 8));
    let (lo, hi) = (picture.iter().skip(3).step_by(4).min().unwrap(), picture.iter().skip(3).step_by(4).max().unwrap());
    assert!(hi - lo > 120 && *hi < 255, "{lo}..{hi}");
    assert_ne!(picture, DrawnLook { seed: 5, ..look }.picture(n));
}
