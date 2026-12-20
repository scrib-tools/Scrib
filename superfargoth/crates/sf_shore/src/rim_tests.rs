//! J2 (`water-seams.md` "Slices"): the rim targets of a square and the sea's share `S`, on the CPU.

use glam::Vec2;
use sf_tunables::{SetBy, Tunables};

use crate::rim::{DRY, HELD, Outside, RimTargets, SEA, SHARE_TEXELS};
use crate::{ShoreFrame, ShorePlacement, ShoreSettings, ShoreSetup, SolidMap, tunables};

const CELLS: u32 = 64;
const DOMAIN: f32 = 72.0;

/// A square at the origin with local +X = world +X and local +Z = world +Z (open sea towards -Z): land at +1 m
/// except a straight channel along Z at |x| < 6 m, bed -0.2 m.
fn channel_setup() -> ShoreSetup {
    let frame = ShoreFrame::new(Vec2::ZERO, DOMAIN, Vec2::new(0.0, -1.0));
    let cells = CELLS;
    let dx = DOMAIN / cells as f32;
    let n = cells as usize;
    let mut bed = vec![1.0f32; n * n];
    for j in 0..cells {
        for i in 0..cells {
            let x = (i as f32 + 0.5 - 0.5 * cells as f32) * dx;
            if x.abs() < 6.0 {
                bed[j as usize * n + i as usize] = -0.2;
            }
        }
    }
    let clear: Vec<u16> = crate::CLEAR.iter().map(|v| crate::solids::f16_bits(*v)).collect();
    let solids = SolidMap { cells, pixels: clear.iter().copied().cycle().take(n * n * 4).collect() };
    ShoreSetup {
        frame,
        placement: ShorePlacement { shelf: 2.4, far: 9.9 },
        sea_level: 0.0,
        toward: Vec2::X,
        cells,
        dx,
        bed,
        solids,
        sand_cells: 0,
        sand_scene: Vec::new(),
        sand_under: Vec::new(),
        sand_fixed: Vec::new(),
    }
}

/// The straight channel's outside: held water across the inland rim (+Z) at |x| < 6 m with level +0.4 m and flow
/// (0.3, -1.2) m/s, the sea across the seaward rim (-Z), dry land between.
fn channel_outside(p: Vec2) -> Outside {
    if p.y > 24.0 && p.x.abs() < 6.0 {
        Outside::Held { level: 0.4, current: Vec2::new(0.3, -1.2) }
    } else if p.y < -24.0 {
        Outside::Sea
    } else {
        Outside::Dry
    }
}

/// Cell index of a local position: nearest cell centre.
fn cell_of(setup: &ShoreSetup, local: Vec2) -> (u32, u32) {
    let n = setup.cells as f32;
    let i = (local.x / setup.dx + 0.5 * n - 0.5).round() as i32;
    let j = (local.y / setup.dx + 0.5 * n - 0.5).round() as i32;
    (i.clamp(0, setup.cells as i32 - 1) as u32, j.clamp(0, setup.cells as i32 - 1) as u32)
}

#[test]
fn rim_targets_take_the_river_at_the_inland_rim_the_sea_at_the_seaward_rim_and_land_between() {
    let setup = channel_setup();
    let targets = RimTargets::build(&setup, 6.0, 12.0, channel_outside);
    assert_eq!(targets.cells, CELLS);
    // Inland rim, inside the channel: kind 2 with the network's level and its current in the local frame to 1e-4.
    for local in [Vec2::new(-0.5, 35.0), Vec2::new(0.5, 35.0), Vec2::new(-3.0, 30.0)] {
        let (i, j) = cell_of(&setup, local);
        let t = targets.texel(i, j);
        assert_eq!(targets.kind(i, j), HELD, "held water at {local:?}: {t:?}");
        assert!((t[0] - 0.4).abs() < 1e-4, "level {} at {local:?}", t[0]);
        // The frame is the identity here: local (u, v) = world (x, z).
        assert!((t[1] - 0.3).abs() < 1e-4 && (t[2] + 1.2).abs() < 1e-4, "current ({}, {}) at {local:?}", t[1], t[2]);
    }
    // Open sea rim: kind 1 (the swell relaxation in the kernel).
    for local in [Vec2::new(-20.0, -35.0), Vec2::new(0.0, -35.0), Vec2::new(25.0, -25.0)] {
        let (i, j) = cell_of(&setup, local);
        assert_eq!(targets.kind(i, j), SEA, "sea at {local:?}");
        assert_eq!(targets.texel(i, j)[..3], [0.0; 3], "no held target of a sea cell");
    }
    // Dry land on the inland rim away from the channel: kind 0 (the wall).
    for local in [Vec2::new(-20.0, 33.0), Vec2::new(25.0, 25.0)] {
        let (i, j) = cell_of(&setup, local);
        assert_eq!(targets.kind(i, j), DRY, "land at {local:?}");
    }
    // Cells inside the band only: the middle of the square has no target, and the texels outside the band are zero.
    let (ci, cj) = cell_of(&setup, Vec2::new(0.5, 0.5));
    assert_eq!(targets.kind(ci, cj), DRY, "a cell deep inside the square");
    let band = 12.0f32;
    let half = 0.5 * DOMAIN;
    let mut banded = 0usize;
    for j in 0..CELLS {
        for i in 0..CELLS {
            let p = Vec2::new((i as f32 + 0.5 - 0.5 * CELLS as f32) * setup.dx, (j as f32 + 0.5 - 0.5 * CELLS as f32) * setup.dx);
            let e = half - p.x.abs().max(p.y.abs());
            if e < band {
                banded += 1;
            } else {
                assert_eq!(targets.texel(i, j), [0.0; 4], "no target outside the band at ({i}, {j})");
            }
        }
    }
    assert!(banded > 0);
    // The river's width at the rim: the 12 m channel's cells on the outermost ring, ~11 m at this cell size.
    assert!((10.0..=13.0).contains(&targets.river_width), "river width {} m", targets.river_width);
    assert!((targets.river_level - 0.4).abs() < 1e-4, "highest held level {}", targets.river_level);
    // The GPU texels: 16 bytes per cell.
    assert_eq!(targets.to_bytes().len(), (CELLS * CELLS * 16) as usize);
}

#[test]
fn a_network_over_the_sea_wins_where_both_cover_the_rim() {
    // A drain disc reaching over the sea: the held water owns the place the sea would.
    let setup = channel_setup();
    let outside = |p: Vec2| -> Outside {
        if p.y > 24.0 && p.x.abs() < 6.0 {
            Outside::Held { level: 0.4, current: Vec2::new(0.0, -1.0) }
        } else if p.y < -24.0 {
            if p.x.abs() < 3.0 {
                Outside::Held { level: -0.1, current: Vec2::new(0.5, 0.0) }
            } else {
                Outside::Sea
            }
        } else {
            Outside::Dry
        }
    };
    let targets = RimTargets::build(&setup, 6.0, 12.0, outside);
    let (i, j) = cell_of(&setup, Vec2::new(0.5, -30.0));
    assert_eq!(targets.kind(i, j), HELD, "the network wins over the sea");
    let t = targets.texel(i, j);
    assert!((t[0] + 0.1).abs() < 1e-4, "the held level {}", t[0]);
    assert!((t[1] - 0.5).abs() < 1e-4, "the held current x {}", t[1]);
    let (si, sj) = cell_of(&setup, Vec2::new(20.0, -30.0));
    assert_eq!(targets.kind(si, sj), SEA, "beside it the sea still owns the rim");
}

#[test]
fn sea_share_is_one_at_the_sea_rim_zero_at_the_river_rim_and_monotone_along_the_channel() {
    let setup = channel_setup();
    let targets = RimTargets::build(&setup, 6.0, 12.0, channel_outside);
    let reach = 24.0f32;
    let s = targets.sea_share(&setup.bed, reach);
    let at = |local: Vec2| -> f32 {
        let (i, j) = cell_of(&setup, local);
        s[j as usize * CELLS as usize + i as usize]
    };
    assert_eq!(targets.kind(31, 63), HELD);
    assert_eq!(at(Vec2::new(-0.5, 35.0)), 0.0, "S is 0 at the river rim");
    assert_eq!(targets.kind(32, 0), SEA);
    assert_eq!(at(Vec2::new(0.5, -35.0)), 1.0, "S is 1 at the sea rim");
    // Monotone along the channel from the inland rim to the sea rim (j 62 down to 1 at |x| < 6), rising there.
    let mut prev = 0.0f32;
    let mut rose = 0.0f32;
    for j in (1..63).rev() {
        let (i, jj) = cell_of(&setup, Vec2::new(0.5, (j as f32 + 0.5 - 0.5 * CELLS as f32) * setup.dx));
        assert_eq!(jj, j);
        let v = s[j as usize * CELLS as usize + i as usize];
        assert!(v + 1e-5 >= prev, "S falls going seaward at j {j}: {v} after {prev}");
        rose = rose.max(v - prev);
        prev = v;
    }
    assert!(prev > 0.9, "S reaches the sea at the far end: {prev}");
    assert!(rose > 0.05, "S blends over the reach");
    // Without a channel from the rim the sea's share is 1 everywhere, however far from the sea rim (J5-look: the
    // sea's own reach no longer turns water far from its rim into held water).
    let dry_out = |p: Vec2| if p.y < -24.0 { Outside::Sea } else { Outside::Dry };
    let no_river = RimTargets::build(&setup, 6.0, 12.0, dry_out);
    let s2 = no_river.sea_share(&setup.bed, reach);
    assert!(s2.iter().all(|v| *v == 1.0), "the sea's everywhere without held water");
    assert!(no_river.clone().with_river_share(&setup.bed, 3.0).river_share.is_empty(), "no river share without held water");
    // The river share for the water level map is `1 - S` (a grid of the solver's own size under `SHARE_TEXELS`).
    let shared = targets.clone().with_river_share(&setup.bed, reach / targets.river_width);
    assert_eq!(shared.share_cells, CELLS);
    for (r, v) in shared.river_share.iter().zip(&s) {
        assert!((r - (1.0 - v)).abs() < 1e-5, "river share {r} vs 1 - S {v}");
    }
    // An override reaches the settings and the band width.
    let mut store = Tunables::default();
    let base = ShoreSettings::read(&mut store).expect("registers");
    assert!((base.join.river_rim - 12.0).abs() < 1e-6);
    assert!((base.join.reach_widths - 3.0).abs() < 1e-6);
    assert!((base.join.min_depth - 0.02).abs() < 1e-6);
    let id = store.id_of(&tunables::JOIN_RIVER_RIM).expect("registered");
    store.write(id, 4.0, SetBy::User).expect("in range");
    let narrow = ShoreSettings::read(&mut store).expect("reads");
    assert!((narrow.join.river_rim - 4.0).abs() < 1e-6);
    let wide_targets = RimTargets::build(&setup, base.rim, base.join.river_rim, channel_outside);
    let narrow_targets = RimTargets::build(&setup, narrow.rim, narrow.join.river_rim, channel_outside);
    // A cell 6 m inside the edge (e in 4..12): held with the default 12 m band, outside the band with 4 m.
    let (i, j) = cell_of(&setup, Vec2::new(0.5, 29.0));
    assert_eq!(wide_targets.kind(i, j), HELD, "inside the 12 m band");
    assert_eq!(narrow_targets.kind(i, j), DRY, "outside the narrowed band");
}

#[test]
fn from_bed_is_the_sea_under_still_sea_level_and_land_above() {
    let setup = channel_setup();
    let targets = RimTargets::from_bed(&setup, 6.0, 12.0);
    let (si, sj) = cell_of(&setup, Vec2::new(0.0, -35.0));
    assert_eq!(targets.kind(si, sj), SEA, "the channel bed under the still sea is sea");
    let (li, lj) = cell_of(&setup, Vec2::new(20.0, -35.0));
    assert_eq!(targets.kind(li, lj), DRY, "the beach above the still sea is dry");
    assert_eq!(targets.river_width, 0.0);
    assert_eq!(targets.river_level, 0.0);
}

/// J5-look: a solver grid finer than `SHARE_TEXELS` keeps its river share on a `SHARE_TEXELS` grid over the same
/// square: 1 at the held rim, 0 at the sea rim, rising monotone toward the river along the channel.
#[test]
fn the_river_share_of_a_fine_grid_is_coarse_and_keeps_the_ramp() {
    let fine = 4 * SHARE_TEXELS;
    let frame = ShoreFrame::new(Vec2::ZERO, DOMAIN, Vec2::new(0.0, -1.0));
    let dx = DOMAIN / fine as f32;
    let n = fine as usize;
    // A channel along +Y (inland) to the sea at -Y, as `channel_setup`: bed under the still sea seaward, a 12 m wide
    // channel 0.4 m deep up to the inland rim, land beside it.
    let mut bed = vec![0.0f32; n * n];
    for j in 0..n {
        for i in 0..n {
            let (x, y) = ((i as f32 + 0.5) * dx - 0.5 * DOMAIN, (j as f32 + 0.5) * dx - 0.5 * DOMAIN);
            bed[j * n + i] = if y < -12.0 { -1.0 } else if x.abs() < 6.0 { 0.1 - 0.4 + 0.005 * y } else { 1.0 };
        }
    }
    let rim = RimTargets::from_grid_bed(&bed, fine, DOMAIN, 6.0, 12.0).with_held(&frame, &bed, 1.0, |w| {
        let local = frame.to_local(w);
        (local.x.abs() < 6.0 && local.y > 0.0).then_some((0.3 + 0.005 * local.y, Vec2::ZERO))
    });
    assert!(rim.river_width > 0.0, "held water at the inland rim");
    let shared = rim.with_river_share(&bed, 3.0);
    assert_eq!(shared.share_cells, SHARE_TEXELS);
    let m = SHARE_TEXELS as usize;
    let at = |i: usize, j: usize| shared.river_share[j * m + i];
    assert!((at(m / 2, m - 1) - 1.0).abs() < 1e-6, "1 at the held rim");
    assert!(at(m / 2, 0).abs() < 1e-6, "0 at the sea rim");
    let mut prev = 0.0f32;
    for j in 0..m {
        let v = at(m / 2, j);
        assert!(v + 1e-5 >= prev, "the river share falls going inland at row {j}: {v} after {prev}");
        prev = v;
    }
}
