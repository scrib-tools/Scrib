//! M1: the water level map's CPU layout (`water-seams.md` "1. The map"): snapped origins,
//! world <-> texel, toroidal addressing, dirty strips after a move, nesting, footprint level.
#![allow(clippy::float_cmp, clippy::cast_precision_loss)]

use glam::DVec2;
use sf_tunables::{SetBy, Tunables};

use crate::level_map::{Axis, FINEST_M, LEVELS, LevelMapLayout, Strip, TEXEL_BYTES, TEXELS, TUNABLES};

fn layout() -> LevelMapLayout {
    LevelMapLayout::default()
}

/// The defaults give 10 nested levels from 0.05 m to 25.6 m texels (13.1 km at the coarsest),
/// 63 MB of both channels, and the footprint level picks the texel nearest the footprint.
#[test]
fn the_default_layout_spans_the_levels_and_follows_footprints() {
    let l = layout();
    assert_eq!((l.levels, l.texels), (10, 512));
    assert!((l.finest - 0.05).abs() < 1e-9);
    assert!((l.texel_size(0) - 0.05).abs() < 1e-6);
    assert!((l.texel_size(1) - 0.10).abs() < 1e-6);
    assert!((l.texel_size(9) - 25.6).abs() < 1e-6);
    assert!((l.side(0) - 25.6).abs() < 1e-6);
    assert!((l.side(9) - 13_107.2).abs() < 1e-3);
    assert_eq!(l.bytes(), 512 * 512 * 10 * TEXEL_BYTES);
    assert_eq!(l.bytes(), 62_914_560, "63 MB at 512 squared x 10 levels");

    for level in 0..l.levels {
        assert_eq!(l.level_for_footprint(l.texel_size(level)), level);
    }
    assert_eq!(l.level_for_footprint(0.0), 0);
    assert_eq!(l.level_for_footprint(-1.0), 0);
    assert_eq!(l.level_for_footprint(f64::NAN), 0);
    assert_eq!(l.level_for_footprint(l.finest * 0.25), 0);
    assert_eq!(l.level_for_footprint(1.0e6), l.levels - 1);
    assert_eq!(l.level_for_footprint(f64::INFINITY), l.levels - 1);
    // Nearest in ratio: 0.07 is nearer 0.05 (1.4x) than 0.10 (1.43x); 0.08 is nearer 0.10.
    assert_eq!(l.level_for_footprint(0.07), 0);
    assert_eq!(l.level_for_footprint(0.08), 1);
}

/// One finest texel across a boundary shared by every level's grid moves every level by one
/// texel, so each level refreshes exactly one strip of width 1 at the entering side.
#[test]
fn a_move_by_one_texel_refreshes_one_row_per_level() {
    let l = layout();
    let t_max = l.texel_size(l.levels - 1);
    let eps = 1e-6;
    // Just below the shared boundary at 3 × t_max in x and -2 × t_max in z.
    let old_eye = DVec2::new(3.0 * t_max - eps, -2.0 * t_max - eps);
    let new_eye = old_eye + DVec2::new(l.finest, 0.0);
    let strips = l.dirty_strips(old_eye, new_eye);
    assert_eq!(strips.len(), l.levels as usize, "{strips:?}");
    for (i, s) in strips.iter().enumerate() {
        assert_eq!(s.level, u32::try_from(i).expect("level"));
        assert_eq!(s.axis, Axis::X);
        assert_eq!(s.start, l.texels - 1);
        assert_eq!(s.count, 1);
        assert!(!s.covers_whole(l.texels));
        assert_eq!(l.shift(s.level, old_eye, new_eye), [1, 0]);
    }

    // Both axes at once: one row and one column per level, at the high side going forward.
    let new_both = old_eye + DVec2::new(l.finest, l.finest);
    let strips = l.dirty_strips(old_eye, new_both);
    assert_eq!(strips.len(), 2 * l.levels as usize);
    for i in 0..l.levels as usize {
        let (x, z) = (strips[2 * i], strips[2 * i + 1]);
        let level = u32::try_from(i).expect("level");
        assert_eq!((x.level, z.level), (level, level));
        assert_eq!((x.axis, x.start, x.count), (Axis::X, l.texels - 1, 1));
        assert_eq!((z.axis, z.start, z.count), (Axis::Z, l.texels - 1, 1));
    }

    // Going back by one texel across the same boundary (from just above it) enters at the low
    // side: the strip is the first local column, the shift is -1 at every level.
    let above = old_eye + DVec2::new(2.0 * eps, 0.0);
    let back = l.dirty_strips(above, above - DVec2::new(l.finest, 0.0));
    assert_eq!(back.len(), l.levels as usize);
    assert!(back.iter().all(|s| s.axis == Axis::X && s.start == 0 && s.count == 1), "{back:?}");
    assert!(back.iter().all(|s| l.shift(s.level, above, above - DVec2::new(l.finest, 0.0)) == [-1, 0]));

    // A move that stays inside every level's texel refreshes nothing.
    let inside = DVec2::new(50.0 * l.finest + 0.001, -20.0 * l.finest + 0.001);
    assert!(l.dirty_strips(inside, inside + DVec2::splat(0.002)).is_empty());
    assert!(l.dirty_strips(inside, inside).is_empty());

    // A jump past a level's whole side refreshes that level whole (one strip covering it).
    let jump = l.dirty_strips(DVec2::ZERO, DVec2::new(l.side(0) * 1.5, 0.0));
    let l0: Vec<&Strip> = jump.iter().filter(|s| s.level == 0).collect();
    assert_eq!(l0.len(), 1);
    assert_eq!((l0[0].axis, l0[0].start, l0[0].count), (Axis::X, 0, l.texels));
    assert!(l0[0].covers_whole(l.texels));
    // The coarser levels only gained their share of the move, not a full refresh.
    assert!(jump.iter().filter(|s| s.level == 1).all(|s| !s.covers_whole(l.texels) && s.count < l.texels));
}

/// Toroidal addresses wrap into `0..texels` on both sides, linear addressing is `z * texels + x`,
/// and a carried texel lands at its new toroidal coordinate on a move.
#[test]
fn addresses_wrap_and_carry_across_a_move() {
    let l = layout();
    let n = i64::from(l.texels);
    assert_eq!(l.toroidal([-1, n]), [l.texels - 1, 0]);
    assert_eq!(l.toroidal([n + 3, -n - 2]), [3, l.texels - 2]);
    assert_eq!(l.toroidal([n / 2, 7]), [l.texels / 2, 7]);
    assert_eq!(l.toroidal([-3 * n, -1]), [0, l.texels - 1]);
    assert_eq!(l.texel_index([0, 0]), 0);
    assert_eq!(l.texel_index([l.texels - 1, l.texels - 1]), (l.texels as usize).pow(2) - 1);
    assert_eq!(l.texel_index(l.toroidal([5, 2])), 2 * l.texels as usize + 5);

    // A world point inside both windows keeps its world texel: the old stored texel moves to the
    // new local address through the toroidal shift, and the new address reads the same place.
    let t_max = l.texel_size(l.levels - 1);
    let old_eye = DVec2::new(3.0 * t_max - 1e-6, -2.0 * t_max - 1e-6);
    let new_eye = old_eye + DVec2::new(l.finest, 0.0);
    let delta = l.shift(0, old_eye, new_eye);
    assert_eq!(delta, [1, 0]);
    assert_eq!(l.shift(9, old_eye, new_eye), [1, 0]);
    let p = DVec2::new(70.0, -45.0);
    let old_at = l.toroidal(l.texel_at(0, old_eye, p));
    let new_at = l.toroidal(l.texel_at(0, new_eye, p));
    assert_ne!(old_at[0], new_at[0], "the strip moved under the point");
    assert_eq!(l.toroidal_shift(old_at, delta), new_at);
    assert_eq!(l.toroidal_shift(old_at, [0, 0]), old_at);
    // The centres of the same world texel before and after the move agree.
    let world_before = l.texel_centre(0, old_eye, l.texel_at(0, old_eye, p));
    let world_after = l.texel_centre(0, new_eye, l.texel_at(0, new_eye, p));
    assert!((world_before - world_after).length() < 1e-9);
    assert_eq!(l.toroidal_shift(old_at, [i64::from(l.texels), 0]), old_at);
}

/// Each level's texel is double the last: the eye is in the centre texel of every level, every
/// fine texel lies inside one coarse texel, and the world <-> texel maps invert each other.
#[test]
fn levels_nest_with_each_other() {
    let l = layout();
    let eye = DVec2::new(-12.3, 47.9);
    let centre = [i64::from(l.texels / 2), i64::from(l.texels / 2)];
    let points = [DVec2::new(-11.7, 47.2), DVec2::new(-12.9, 48.1), DVec2::new(-30.0, 20.0), DVec2::new(5.0, 90.0)];
    for level in 0..l.levels - 1 {
        assert_eq!(l.texel_size(level + 1), l.texel_size(level) * 2.0);
        assert_eq!(l.side(level + 1), l.side(level) * 2.0);
        let fine_size = l.texel_size(level);
        let coarse_size = l.texel_size(level + 1);
        let fine_low = l.low_corner(level, eye);
        let coarse_low = l.low_corner(level + 1, eye);
        assert!((fine_low - DVec2::new(l.origin(level, eye)[0] as f64, l.origin(level, eye)[1] as f64) * fine_size).length() < 1e-9);
        assert_eq!(l.texel_at(level, eye, eye), centre, "level {level}");
        assert_eq!(l.texel_at(level + 1, eye, eye), centre, "level {}", level + 1);
        for p in points {
            let fine = l.texel_at(level, eye, p);
            let coarse = l.texel_at(level + 1, eye, p);
            let fine_corner = fine_low + DVec2::new(fine[0] as f64, fine[1] as f64) * fine_size;
            let coarse_corner = coarse_low + DVec2::new(coarse[0] as f64, coarse[1] as f64) * coarse_size;
            assert!(fine_corner.x >= coarse_corner.x - 1e-9 && fine_corner.y >= coarse_corner.y - 1e-9, "level {level} {p:?}");
            assert!(fine_corner.x + fine_size <= coarse_corner.x + coarse_size + 1e-9, "level {level} {p:?}");
            assert!(fine_corner.y + fine_size <= coarse_corner.y + coarse_size + 1e-9, "level {level} {p:?}");
            // The fine texel's centre falls in the same coarse texel, and the cell centre is in the cell.
            let fine_centre = l.texel_centre(level, eye, fine);
            assert_eq!(l.texel_at(level + 1, eye, fine_centre), coarse);
            assert_eq!(l.texel_at(level, eye, fine_centre), fine);
            let local = l.world_to_texel(level, eye, p);
            assert!(local.x >= fine[0] as f64 && local.x < (fine[0] + 1) as f64);
            let back = l.texel_to_world(level, eye, local);
            assert!((back - p).length() < 1e-9, "{back:?} vs {p:?}");
        }
    }
    // The coarsest level reaches about 13 km (finest x 2^9 x 512).
    assert!(l.side(l.levels - 1) > 12_000.0 && l.side(l.levels - 1) < 14_000.0);
}

/// `water.level_map.*` defaults read into the layout; writing the store changes its geometry.
#[test]
fn overrides_change_the_layout() {
    let mut store = Tunables::default();
    let base = LevelMapLayout::from_tunables(&mut store).expect("registers");
    assert_eq!(base, LevelMapLayout::default());
    assert_eq!(TUNABLES.iter().map(|d| d.name()).collect::<Vec<_>>(), ["water.level_map.levels", "water.level_map.texels", "water.level_map.finest_m"]);

    let levels = store.id_of(&LEVELS).expect("registered");
    store.write(levels, 6_u32, SetBy::User).expect("in range");
    let texels = store.id_of(&TEXELS).expect("registered");
    store.write(texels, 256_u32, SetBy::User).expect("in range");
    let finest = store.id_of(&FINEST_M).expect("registered");
    store.write(finest, 0.1_f32, SetBy::User).expect("in range");
    let changed = LevelMapLayout::from_tunables(&mut store).expect("reads");
    assert_eq!(changed, LevelMapLayout { levels: 6, texels: 256, finest: f64::from(0.1_f32) });
    assert_eq!(changed.origin(0, DVec2::ZERO), [-128, -128]);
    assert!((changed.texel_size(1) - 2.0 * f64::from(0.1_f32)).abs() < 1e-9);
    assert!((changed.side(0) - 256.0 * f64::from(0.1_f32)).abs() < 1e-9);
    assert_eq!(changed.level_for_footprint(0.4), 2);
    assert_eq!(changed.bytes(), 6 * 256 * 256 * TEXEL_BYTES);

    // The changed grid refreshes one row per level too, now six levels.
    let t_max = changed.texel_size(changed.levels - 1);
    let old_eye = DVec2::new(2.0 * t_max - 1e-6, 0.5 * t_max);
    let strips = changed.dirty_strips(old_eye, old_eye + DVec2::new(changed.finest, 0.0));
    assert_eq!(strips.len(), 6);
    assert!(strips.iter().all(|s| s.axis == Axis::X && s.start == 255 && s.count == 1));
}

/// S4: an input that stops covering texels, or moves off them, gets them recomposed once; one that covers the same
/// world texels after the eye moved (its rectangle carried by the level's shift) gets nothing.
#[test]
fn texels_an_input_leaves_are_recomposed_once() {
    let l = layout();
    let eye = DVec2::new(3.0, -7.0);
    let rect = (2, [100, 120, 140, 150]);
    // Still covered at the same eye: nothing.
    assert!(l.uncovered_strips(eye, eye, &[rect], &[rect]).is_empty());
    // Stopped: one strip across the narrower side (40 wide, 30 tall: a Z strip over z 120..150).
    assert_eq!(l.uncovered_strips(eye, eye, &[rect], &[]), vec![Strip { level: 2, axis: Axis::Z, start: 120, count: 30 }]);
    // The eye moved by a few texels of level 2 and the input covers the same world texels: nothing.
    let moved = eye + DVec2::new(5.0 * l.texel_size(2), 0.0);
    let d = l.shift(2, eye, moved);
    assert_ne!(d, [0, 0], "the level moved");
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let carried = (2, [(100 - d[0]) as u32, (120 - d[1]) as u32, (140 - d[0]) as u32, (150 - d[1]) as u32]);
    assert!(l.uncovered_strips(eye, moved, &[rect], &[carried]).is_empty());
    // The input moved off at the same eye: the old rectangle is recomposed.
    let elsewhere = (2, [300, 300, 340, 330]);
    assert_eq!(l.uncovered_strips(eye, eye, &[rect], &[elsewhere]).len(), 1);
    // Another level's rectangle does not count as cover.
    assert_eq!(l.uncovered_strips(eye, eye, &[rect], &[(3, rect.1)]).len(), 1);
}
