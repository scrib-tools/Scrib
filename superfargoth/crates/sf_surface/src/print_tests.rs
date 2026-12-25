//! Shaped prints on the CPU, with a made-up foot.
#![allow(clippy::float_cmp, clippy::float_cmp_const, clippy::cast_precision_loss, clippy::cast_possible_truncation)] // small grids, exact zeros

use super::*;
use crate::trail::RING_SIZE;

const DEPTH: f32 = 0.15;

/// A made-up foot: a pad and two toes, the outer one longer.
fn trident() -> PrintShape {
    let toe = |across, along| Part::Capsule { from: [0.1, across * 0.5], to: [along, across], radius: 0.2, press: 1.0 };
    PrintShape {
        half_m: [0.12, 0.08],
        relief_m: 0.02,
        melt: 0.5,
        parts: vec![Part::Ellipse { at: [-0.4, 0.0], half: [0.5, 0.7], turn: 0.0, press: 1.0 }, toe(0.7, 0.9), toe(-0.7, 0.6)],
    }
}

fn mark(center: Vec2) -> Mark {
    Mark {
        center,
        axis: Vec2::Y,
        half: Vec2::new(0.12, 0.08),
        zone: zone_of(crate::trail::FOOT_HALF_M),
        relief_m: 0.02,
        depth: 1.0,
        filled_m: 0.0,
        picture: 0,
        left: false,
        again: false,
    }
}

fn at(marks: &[Mark], q: Vec2) -> [f32; 4] {
    print_texel_update([0.0; 4], true, q, marks, &[Picture::of(&trident()).unwrap()], 0.0, DEPTH)
}

/// The world point at (along, across) of the right foot's frame for [`mark`] (facing +Z: its right is -X).
fn foot(along: f32, across: f32) -> Vec2 {
    Vec2::new(-across * 0.08, along * 0.12)
}

#[test]
fn a_picture_holds_the_outline_and_the_pattern() {
    let p = Picture::of(&trident()).unwrap();
    let uv = |along: f32, across: f32| (Vec2::new(along * 0.12, across * 0.08) / picture_reach(p.half_m) + 1.0) * 0.5;
    let pad = p.at(uv(-0.4, 0.0));
    assert!(pad[0] < -0.2 && pad[1] > 0.99, "{pad:?}");
    let gap = p.at(uv(0.28, 0.0));
    assert!(gap[1] < 0.2, "between the toes nothing presses: {gap:?}");
    let border = (0..PICTURE_SIZE).flat_map(|i| [i, i * PICTURE_SIZE, PICTURE_SIZE * PICTURE_SIZE - 1 - i]).map(|i| p.texels[i][0]).min().unwrap();
    // The lip ends 0.9 half widths out: the picture's border is past it but for the longest toe.
    assert!(border > 220, "{border}");
    assert!(Picture::of(&PrintShape { parts: vec![], ..trident() }).is_none());
    assert!(Picture::of(&PrintShape { half_m: [0.1, 0.0], ..trident() }).is_none());
}

#[test]
fn a_print_presses_its_parts_and_keeps_the_cover_between_them() {
    let m = [mark(Vec2::ZERO)];
    let pad = at(&m, foot(-0.4, 0.0));
    assert!((pad[0] + DEPTH).abs() < 1e-4 && pad[2] < 1e-3 && (pad[3] - 1.0).abs() < 1e-6, "{pad:?}");
    let gap = at(&m, foot(0.28, 0.0));
    assert!(gap[2] > 0.01 && gap[2] <= 0.02, "{gap:?}");
    // Past the outline, still over the coarse print's rim: flat cover, the zone set.
    let rim = at(&m, Vec2::new(0.0, 0.25));
    assert!(rim[0] > -1e-6 && rim[3] > 0.99, "{rim:?}");
    assert_eq!(at(&m, Vec2::new(0.0, 0.5)), [0.0; 4]);
    // A lip stands somewhere beside it, never over the depression's share.
    let lip = (0..100).map(|i| at(&m, foot(-0.4, i as f32 * 0.02))[1]).fold(0.0, f32::max);
    assert!(lip > 0.01 && lip <= LIP_HEIGHT * DEPTH + 1e-6, "{lip}");
}

#[test]
fn the_left_foot_is_the_right_ones_mirror() {
    let right = [mark(Vec2::ZERO)];
    let left = [Mark { left: true, ..mark(Vec2::ZERO) }];
    let mut differ = false;
    for i in 0..40 {
        for k in 0..40 {
            let (along, across) = (i as f32 / 16.0 - 1.25, k as f32 / 16.0 - 1.25);
            let (r, l) = (at(&right, foot(along, across)), at(&left, foot(along, -across)));
            assert!(r.iter().zip(l).all(|(a, b)| (a - b).abs() < 1e-5), "{r:?} {l:?}");
            differ |= at(&left, foot(along, across)) != r;
        }
    }
    assert!(differ, "the shape has an outer side");
}

#[test]
fn a_newer_print_replaces_the_pattern_under_it() {
    let q = foot(0.28, 0.0);
    // The second print's pad on the first one's gap.
    let second = Mark { center: q - foot(-0.4, 0.0), ..mark(Vec2::ZERO) };
    assert!(at(&[mark(Vec2::ZERO), second], q)[2] < 1e-3);
    assert!(at(&[second, mark(Vec2::ZERO)], q)[2] > 0.01);
}

#[test]
fn falling_snow_fills_a_print_and_clears_its_texels() {
    let pictures = [Picture::of(&trident()).unwrap()];
    let q = foot(-0.4, 0.0);
    let fresh = at(&[mark(Vec2::ZERO)], q);
    let half = print_texel_update(fresh, false, q, &[], &pictures, 0.5 * DEPTH, DEPTH);
    assert!((half[0] + 0.5 * DEPTH).abs() < 1e-5 && (half[3] - 0.5).abs() < 1e-5, "{half:?}");
    // The same print pressed again after that much fall is the same texel.
    let again = at(&[Mark { filled_m: 0.5 * DEPTH, ..mark(Vec2::ZERO) }], q);
    assert!(half.iter().zip(again).all(|(a, b)| (a - b).abs() < 1e-5), "{half:?} {again:?}");
    assert_eq!(print_texel_update(fresh, false, q, &[], &pictures, DEPTH, DEPTH), [0.0; 4]);
}

#[test]
fn the_shading_keeps_the_pattern_under_the_foot_that_presses_it() {
    let (d, ring) = (DEPTH, DEPTH);
    let open = crate::deform::ceiling(0.0, ring);
    // A foot captured on the ground: the ceiling is 0.
    for ceiling in [open, 0.0] {
        let pressed = print_cut([-ring, 0.0, 0.0], ceiling, d, ring, 1.0);
        let groove = print_cut([-ring, 0.0, 0.02], ceiling, d, ring, 1.0);
        assert!((pressed + d).abs() < 1e-6 && (groove - (0.02 - d)).abs() < 1e-6, "{pressed} {groove}");
    }
    // No pattern: exactly the coarse print's height; more relief than cover: uncut, never raised.
    for v in [[0.0, 0.02, 0.0], [-0.05, 0.0, 0.0], [-0.3, 0.0, 0.0]] {
        assert!((print_cut(v, open, d, ring, 0.7) - crate::deform::shade_height(v, d, ring, 0.7)).abs() < 1e-6);
    }
    assert!(print_cut([-ring, 0.0, 0.5], open, 0.03, ring, 1.0).abs() < 1e-6);
}

#[test]
fn snow_in_a_tread_hides_the_ground_however_deep_the_cover_is() {
    for d in [0.03, 0.15, 0.45] {
        assert!(print_amount(-d, d, 1.0) < 1e-6, "pressed to the ground: bare");
        assert!((print_amount(0.0, d, 0.6) - 0.6).abs() < 1e-6, "uncut: unchanged");
        assert!(print_amount(0.012 - d, d, 1.0) > 0.55, "a tread in {d} m");
    }
}

fn look() -> Look {
    Look { scale: 1.0, relief: 1.0, origin: DVec2::new(1000.0, -2000.0) }
}

fn remember(m: &mut Memory, at: DVec2, limit: usize) {
    m.add(at, Vec2::X, crate::trail::FOOT_HALF_M, 1.0, 1.0, 0, false, limit);
}

#[test]
fn a_print_is_pressed_once_and_again_where_the_ring_comes_back() {
    let pictures = [Picture::of(&trident()).unwrap()];
    let cam = DVec2::new(1000.0, -2000.0);
    let here = print_window_min(cam);
    let mut mem = Memory::default();
    assert_eq!(mem.pass(Held { min: Some(here), ..Held::default() }, here, DEPTH, &look(), &pictures), None);
    remember(&mut mem, cam + DVec2::new(1.0, 0.0), 8);
    let (pass, held) = mem.pass(Held::default(), here, DEPTH, &look(), &pictures).unwrap();
    assert_eq!((pass.old_min, pass.marks.len(), pass.marks[0].again), (None, 1, false));
    assert_eq!(pass.marks[0].center, Vec2::new(1.0, 0.0));
    assert_eq!(mem.pass(held, here, DEPTH, &look(), &pictures), None, "nothing new: no pass");
    // The window leaves it and comes back while snow falls.
    let step = |x: i32| here + IVec2::new(x, 0);
    let away = 8 * 64 + 64;
    let (pass, held) = mem.pass(held, step(away), DEPTH, &look(), &pictures).unwrap();
    assert!(pass.marks.is_empty(), "it is out of the window");
    mem.fill(0.05, DEPTH);
    let (pass, held) = mem.pass(held, here, DEPTH, &look(), &pictures).unwrap();
    assert!((pass.refill_m - 0.05).abs() < 1e-6);
    assert!(pass.marks[0].again && (pass.marks[0].filled_m - 0.05).abs() < 1e-6);
    // In the texels that entered it stands again, in the others it changes nothing.
    let texel = ((cam + DVec2::new(1.0 - 0.048, 0.0)) / PRINT_TEXEL_M).floor();
    let addr = IVec2::new(texel.x as i32, texel.y as i32).rem_euclid(IVec2::splat(PRINT_RING_SIZE));
    let v = pass.texel(addr, [0.0; 4], &pictures);
    assert!((v[0] + 0.10).abs() < 1e-4, "{v:?}");
    let stay = PrintPass { old_min: Some(here), ..pass };
    assert_eq!(stay.texel(addr, [0.0; 4], &pictures), [0.0; 4]);
    // Filled to the top: forgotten.
    mem.fill(0.2, DEPTH);
    assert!(mem.is_empty() && !mem.near(here, &look(), &pictures));
    assert_eq!(held.next, 1);
}

#[test]
fn the_memory_is_bounded_and_a_jump_presses_all_of_it_in_order() {
    let pictures = [Picture::of(&trident()).unwrap()];
    let cam = DVec2::new(1000.0, -2000.0);
    let here = print_window_min(cam);
    let mut mem = Memory::default();
    for i in 0..200 {
        remember(&mut mem, cam + DVec2::new(f64::from(i) * 0.02, 0.0), 150);
    }
    assert_eq!(mem.len(), 150);
    let mut held = Held::default();
    let mut centers = Vec::new();
    while let Some((pass, next)) = mem.pass(held, here, DEPTH, &look(), &pictures) {
        assert!(pass.marks.len() <= MAX_MARKS && pass.marks.iter().all(|m| !m.again));
        centers.extend(pass.marks.iter().map(|m| m.center.x));
        held = next;
    }
    assert_eq!(centers.len(), 150);
    assert!(centers.is_sorted() && (centers[0] - 1.0).abs() < 1e-4, "the oldest 50 are gone");
}

#[test]
fn the_window_moves_in_whole_steps_and_stays_inside_the_coarse_ring() {
    let a = print_window_min(DVec2::new(10.0, -3.0));
    assert_eq!(a, print_window_min(DVec2::new(10.1, -3.1)));
    assert_eq!(a.rem_euclid(IVec2::splat(PRINT_SNAP)), IVec2::ZERO);
    assert!(f64::from(PRINT_RING_SIZE) * PRINT_TEXEL_M < f64::from(RING_SIZE) * RING_TEXEL_M);
    assert_eq!(PrintPass::default().slots().len(), PRINT_PARAM_SLOTS);
}
