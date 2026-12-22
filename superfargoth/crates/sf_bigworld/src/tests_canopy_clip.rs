//! The cover clipmap: after any flight it holds what a direct measurement of the ground gives, and before that it is
//! empty, never wrong.

use std::collections::VecDeque;

use crate::tunables;
use crate::{
    CanopyCell, CanopySpecies, CanopyTile, ClipSettings, CoverClipmap, InstanceSource, SpeciesDims, SyntheticForest,
    TileKey,
};

const TILE_M: f32 = 256.0;

fn species() -> [CanopySpecies; 1] {
    [CanopySpecies { dims: SpeciesDims { height_m: 12.0, crown_m: 8.0 }, albedo: [0.1, 0.2, 0.05], rho: 1.5 }]
}

fn forest(density_per_ha: f32) -> SyntheticForest {
    SyntheticForest {
        seed: 7,
        density_per_ha,
        species_count: 1,
        scale: [0.7, 1.4],
        relief_m: 0.0,
        relief_wavelength_m: 0.0,
    }
}

fn measure(source: &dyn InstanceSource, key: TileKey, cells: u32) -> CanopyTile {
    CanopyTile::measure(source, &species(), key, TILE_M, cells, &mut Vec::new())
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 2e-5 * b.abs().max(1.0)
}

/// The cell of `level` at world cell index `(x, z)` straight from the trees: the plain mean over its finest cells.
fn direct(source: &dyn InstanceSource, s: &ClipSettings, level: u32, x: i64, z: i64) -> CanopyCell {
    let mut cells = Vec::new();
    let span = 1_i64 << level;
    let per_tile = i64::from(s.cells_per_tile);
    for (fz, fx) in (0..span).flat_map(|dz| (0..span).map(move |dx| (z * span + dz, x * span + dx))) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (key, cx, cz) = (
            TileKey::new(fx.div_euclid(per_tile) as i32, fz.div_euclid(per_tile) as i32),
            fx.rem_euclid(per_tile) as u32,
            fz.rem_euclid(per_tile) as u32,
        );
        cells.push(measure(source, key, s.cells_per_tile).cell(cx, cz));
    }
    CanopyCell::merge(&cells)
}

/// Checks every storage cell around the viewer; returns (measured, empty) counts.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn check(map: &CoverClipmap, source: &dyn InstanceSource, at: [f64; 2]) -> (u32, u32) {
    let (s, mut full, mut empty) = (*map.settings(), 0, 0);
    for level in 0..s.levels {
        let m = f64::from(s.texel_m(level));
        let reach = f64::from(s.reach_m(level));
        let [lo, hi] = [-reach, reach].map(|r| at.map(|v| ((v + r) / m).floor() as i64));
        for (z, x) in (lo[1]..=hi[1]).flat_map(|z| (lo[0]..=hi[0]).map(move |x| (z, x))) {
            let Some(cell) = map.at(level, (x as f64 + 0.5) * m, (z as f64 + 0.5) * m) else {
                empty += 1;
                continue;
            };
            full += 1;
            let want = direct(source, &s, level, x, z);
            let same = near(cell.cover, want.cover)
                && near(cell.height_m, want.height_m)
                && near(cell.rho, want.rho)
                && cell.albedo.iter().zip(want.albedo).all(|(a, b)| near(*a, b));
            assert!(same, "level {level} cell ({x}, {z}): {cell:?}, measured {want:?}");
            assert!(cell.cover * cell.height_m <= map.peak_lift_m());
        }
    }
    (full, empty)
}

/// A small clipmap whose two last levels are coarser than a tile.
fn small() -> ClipSettings {
    let s = ClipSettings { tile_m: TILE_M, cells_per_tile: 2, size: 8, levels: 4 };
    assert!((s.texel_m(3) - 1024.0).abs() < f32::EPSILON);
    s
}

/// Flights with turns, a teleport, a return and tiles that arrive late, out of order and after the viewer left.
#[test]
fn after_any_flight_the_clipmap_is_a_direct_measurement_and_never_wrong_before() {
    let trees = forest(4.0);
    let mut map = CoverClipmap::new(small());
    let mut late: VecDeque<TileKey> = VecDeque::new();
    let path =
        [[0.0, 0.0], [300.0, -200.0], [900.0, -1100.0], [40_000.0, 7.0], [-130.0, 90.0], [-5000.0, 90.0], [0.0, 0.0]];
    let mut saw_holes = false;
    for (step, at) in path.into_iter().enumerate() {
        assert!(map.recenter(at[0], at[1]), "every hop is over a tile long");
        assert!(!map.recenter(at[0] + 1.0, at[1]), "a step inside the tile moves nothing");
        for _ in 0..9 + step {
            late.extend(map.next_tile());
        }
        // Some arrive, the newest first; the rest wait for a later place.
        for _ in 0..late.len() / 2 {
            let key = late.pop_back().expect("half of them");
            map.apply(&measure(&trees, key, 2).pyramid());
        }
        saw_holes |= check(&map, &trees, at).1 > 0;
    }
    assert!(saw_holes, "the flight outran the fill");
    while let Some(key) = late.pop_front().or_else(|| map.next_tile()) {
        map.apply(&measure(&trees, key, 2).pyramid());
    }
    assert!(map.is_complete());
    let (full, empty) = check(&map, &trees, [0.0, 0.0]);
    assert!(full > 100 && empty == 0, "{empty} cells stayed empty, {full} are right");
}

/// A move looks only at the strips that entered. On a random walk with a fill that never catches up, the queue is after
/// every step exactly what a look at every cell asks for, and the fill then ends complete.
#[test]
fn a_move_asks_for_exactly_the_missing_tiles() {
    let empty = CanopyTile::from_instances(&[], &species(), TileKey::default(), TILE_M, 2).pyramid();
    let mut map = CoverClipmap::new(small());
    let mut state = 11_u64;
    let mut roll = move |n: u64| {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) % n
    };
    let (mut at, mut late, mut partly) = ([0.0_f64; 2], Vec::new(), 0);
    for step in 0..400 {
        for v in &mut at {
            #[allow(clippy::cast_precision_loss)]
            let hop = roll(1400) as f64 - 700.0;
            *v += if roll(40) == 0 { 30.0 * hop } else { hop };
        }
        map.recenter(at[0], at[1]);
        let (queue, wanted) = map.queue_and_wanted();
        assert_eq!(queue.len(), map.waiting(), "a tile is queued twice at step {step}");
        assert_eq!(queue, wanted, "step {step} at {at:?}");
        partly += u32::from(!queue.is_empty() && map.waiting() < 700);
        for _ in 0..roll(160) {
            late.extend(map.next_tile());
        }
        for _ in 0..roll(160).min(late.len() as u64) {
            let key = late.swap_remove(usize::try_from(roll(late.len() as u64)).expect("an index"));
            map.apply(&crate::CanopyPyramid { key, ..empty.clone() });
        }
    }
    assert!(partly > 100, "the walk moved a partly filled clipmap {partly} times");
    while let Some(key) = late.pop().or_else(|| map.next_tile()) {
        map.apply(&crate::CanopyPyramid { key, ..empty.clone() });
    }
    let s = *map.settings();
    let cells = (0..s.levels).flat_map(|l| (0..s.size * s.size).map(move |i| (l, i % s.size, i / s.size)));
    assert!(map.is_complete() && cells.into_iter().all(|(l, x, z)| map.cell(l, x, z).is_some()));
}

#[test]
fn tiles_come_nearest_first() {
    let mut map = CoverClipmap::new(small());
    map.recenter(1000.0, -700.0);
    let mut last = 0.0;
    while let Some(key) = map.next_tile() {
        let d = key.distance_to(1000.0, -700.0, TILE_M);
        assert!(d >= last, "{key:?} at {d} m after one at {last} m");
        last = d;
    }
}

/// Uploading only the changed rectangles keeps a copy equal to the clipmap, so a strip that enters never shows what
/// stood there before.
#[test]
fn the_changed_rectangles_are_enough_for_a_copy() {
    let trees = forest(4.0);
    let s = small();
    let mut map = CoverClipmap::new(s);
    let mut copy = vec![Some(CanopyCell { cover: 9.0, ..CanopyCell::default() }); (s.levels * s.size * s.size) as usize];
    for at in [[0.0, 0.0], [600.0, -300.0], [-900.0, 2000.0]] {
        map.recenter(at[0], at[1]);
        for _ in 0..20 {
            if let Some(key) = map.next_tile() {
                map.apply(&measure(&trees, key, 2).pyramid());
            }
        }
        let slot = |level: u32, x: u32, z: u32| (level * s.size * s.size + z * s.size + x) as usize;
        for r in map.take_dirty() {
            assert!(r.min[0] + r.size[0] <= s.size && r.min[1] + r.size[1] <= s.size, "{r:?} wraps");
            for (z, x) in (0..r.size[1]).flat_map(|z| (0..r.size[0]).map(move |x| (z + r.min[1], x + r.min[0]))) {
                copy[slot(r.level, x, z)] = map.cell(r.level, x, z);
            }
        }
        for level in 0..s.levels {
            for (z, x) in (0..s.size).flat_map(|z| (0..s.size).map(move |x| (z, x))) {
                assert_eq!(copy[slot(level, x, z)], map.cell(level, x, z));
            }
        }
    }
}

/// The shape follows its tunables: radius gives levels, cells a power of two a tile, and every level reaches as far as
/// it says wherever the viewer stands in a tile.
#[test]
fn the_shape_follows_radius_cell_and_size() {
    let s = ClipSettings::default();
    assert_eq!((s.cells_per_tile, s.size, s.levels), (8, 128, 4));
    assert!(s.reach_m(s.levels - 1) >= tunables::CANOPY_RADIUS_M.default_value());
    assert!(s.reach_m(s.levels - 2) < tunables::CANOPY_RADIUS_M.default_value());
    let wide = ClipSettings::new(TILE_M, 50.0, 100, 1e9);
    assert_eq!((wide.cells_per_tile, wide.size, wide.levels), (4, 128, ClipSettings::MAX_LEVELS));
    assert_eq!(ClipSettings::new(TILE_M, f32::NAN, 0, f32::NAN).levels, 1);
}

#[test]
#[ignore = "measurement: ms per tile and per window move at the default shape"]
#[allow(clippy::cast_precision_loss)]
fn print_the_cost_of_a_fill() {
    use std::time::Instant;
    for density in [30.0, 120.0, 400.0] {
        let trees = forest(density);
        let (start, mut scratch) = (Instant::now(), Vec::new());
        let n = 200;
        for i in 0..n {
            let key = TileKey::new(i, -i);
            std::hint::black_box(CanopyTile::measure(&trees, &species(), key, TILE_M, 8, &mut scratch).pyramid());
        }
        println!("{density} trees/ha: {:.3} ms a tile", start.elapsed().as_secs_f64() * 1e3 / f64::from(n));
    }
    let mut map = CoverClipmap::new(ClipSettings::default());
    let start = Instant::now();
    map.recenter(0.0, 0.0);
    println!("first placement: {:.2} ms", start.elapsed().as_secs_f64() * 1e3);
    let empty = CanopyTile::from_instances(&[], &species(), TileKey::default(), TILE_M, 8).pyramid();
    let (start, mut tiles) = (Instant::now(), 0);
    while let Some(key) = map.next_tile() {
        map.apply(&crate::CanopyPyramid { key, ..empty.clone() });
        tiles += 1;
    }
    println!("{tiles} tiles applied: {:.2} us each", start.elapsed().as_secs_f64() * 1e6 / f64::from(tiles));
    let start = Instant::now();
    map.recenter(300.0, 0.0);
    println!("one tile on: {:.2} ms", start.elapsed().as_secs_f64() * 1e3);
}
