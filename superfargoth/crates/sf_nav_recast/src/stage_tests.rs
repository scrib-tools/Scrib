//! What one tile's stages cost over made-up ground: relief sampled every half meter, houses with
//! two floors and stairs, deep water, a shore, and a plain. [`Kind`] is one sort of ground, 19.2 m
//! tiles at the grain the first agent record has.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "made-up ground in small whole meters"
)]

use std::collections::BTreeSet;
use std::time::Instant;

use glam::{Vec2, Vec3};
use sf_coords::WorldPos;
use sf_nav::{BuildConfig, Goal, LinkReport, NavBackend, PathQuery, PathStatus, TileInput};

use crate::build::{STAGES, build_tile, build_tile_marked};
use crate::tests::{GROUND, H, WATER, class, filter, key, loc, table};
use crate::{BAKE_TAG, RecastBackend, RecastConfig};

/// Swim level: a water sheet lies here where [`Kind::water`] says so.
const SWIM: f32 = 0.0;
const STEP: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Plain,
    Hills,
    Town,
    Shore,
    Deep,
}

const KINDS: [Kind; 5] = [
    Kind::Plain,
    Kind::Hills,
    Kind::Town,
    Kind::Shore,
    Kind::Deep,
];

/// Smooth value noise with one value per `wave` meters, -1..1.
fn noise(x: f32, z: f32, wave: f32, seed: u32) -> f32 {
    let at = |i: i32, j: i32| {
        let mut h =
            seed ^ (i as u32).wrapping_mul(0x9E37_79B1) ^ (j as u32).wrapping_mul(0x85EB_CA77);
        h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
        h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
        ((h ^ (h >> 15)) & 0xffff) as f32 / 32767.5 - 1.0
    };
    let (u, v) = (x / wave, z / wave);
    let (i, j) = (u.floor(), v.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (s, t) = (ease(u - i), ease(v - j));
    let (i, j) = (i as i32, j as i32);
    let a = at(i, j) + (at(i + 1, j) - at(i, j)) * s;
    let b = at(i, j + 1) + (at(i + 1, j + 1) - at(i, j + 1)) * s;
    a + (b - a) * t
}

impl Kind {
    fn height(self, x: f32, z: f32) -> f32 {
        let relief =
            3.0 * noise(x, z, 24.0, 1) + 0.6 * noise(x, z, 7.0, 2) + 0.12 * noise(x, z, 2.0, 3);
        match self {
            Kind::Plain => 1.0,
            Kind::Hills => relief,
            Kind::Town => 0.25 * relief,
            // From 5 m over the swim level down to 7 m under it, over 77 m.
            Kind::Shore => 5.0 - 12.0 * x / 76.8 + 0.3 * relief,
            Kind::Deep => SWIM - 9.0 + relief,
        }
    }

    fn water(self) -> bool {
        matches!(self, Kind::Shore | Kind::Deep)
    }
}

fn cfg() -> BuildConfig {
    BuildConfig {
        class: class(H),
        cell_size: 0.15,
        cell_height: 0.1,
        tile_cells: 128,
        detail_spacing: 0.9,
        detail_error: 0.2,
    }
}

fn push_box(out: &mut Vec<[Vec3; 3]>, lo: Vec3, hi: Vec3) {
    let p = |x: bool, y: bool, z: bool| {
        Vec3::new(
            if x { hi.x } else { lo.x },
            if y { hi.y } else { lo.y },
            if z { hi.z } else { lo.z },
        )
    };
    let (f, t) = (false, true);
    for q in [
        [p(f, t, f), p(f, t, t), p(t, t, t), p(t, t, f)],
        [p(f, f, f), p(t, f, f), p(t, f, t), p(f, f, t)],
        [p(f, f, f), p(f, f, t), p(f, t, t), p(f, t, f)],
        [p(t, f, f), p(t, t, f), p(t, t, t), p(t, f, t)],
        [p(f, f, f), p(f, t, f), p(t, t, f), p(t, f, f)],
        [p(f, f, t), p(t, f, t), p(t, t, t), p(f, t, t)],
    ] {
        out.push([q[0], q[1], q[2]]);
        out.push([q[0], q[2], q[3]]);
    }
}

/// A hollow house of 8 x 8 m on `at`: four walls with a doorway, two floors, 14 steps of stairs
/// through a hole in the upper one, a roof, and a few crates.
fn push_house(out: &mut Vec<[Vec3; 3]>, at: Vec3) {
    let mut b = |lo: [f32; 3], hi: [f32; 3]| {
        push_box(out, at + Vec3::from(lo), at + Vec3::from(hi));
    };
    b([0.0, -1.0, 0.0], [8.0, 0.1, 8.0]);
    b([0.0, 0.1, 0.0], [0.3, 6.0, 8.0]);
    b([7.7, 0.1, 0.0], [8.0, 6.0, 8.0]);
    b([0.3, 0.1, 7.7], [7.7, 6.0, 8.0]);
    b([0.3, 0.1, 0.0], [3.2, 6.0, 0.3]);
    b([4.8, 0.1, 0.0], [7.7, 6.0, 0.3]);
    b([3.2, 2.5, 0.0], [4.8, 6.0, 0.3]);
    b([0.3, 2.8, 0.3], [6.2, 3.0, 7.7]);
    b([6.2, 2.8, 6.2], [7.7, 3.0, 7.7]);
    b([0.0, 6.0, 0.0], [8.0, 6.2, 8.0]);
    for i in 0..14 {
        let (y, z) = (0.1 + 0.207 * (i + 1) as f32, 1.6 + 0.33 * i as f32);
        b([6.3, y - 0.2, z], [7.6, y, z + 0.33]);
    }
    for i in 0..6 {
        let x = 0.6 + 0.9 * i as f32;
        b([x, 0.1, 4.0], [x + 0.6, 0.7, 4.6]);
    }
}

/// The triangles of `kind` over tile `(tx, tz)` and its border, as an adapter hands them in.
fn tile_input(kind: Kind, cfg: &BuildConfig, tx: i32, tz: i32) -> TileInput {
    let size = cfg.tile_size();
    let lo = Vec2::new(tx as f32, tz as f32) * size - cfg.input_margin();
    let hi = Vec2::new((tx + 1) as f32, (tz + 1) as f32) * size + cfg.input_margin();
    let mut input = TileInput {
        tile_x: tx,
        tile_z: tz,
        ..TileInput::default()
    };
    if kind == Kind::Town {
        let mut tris = Vec::new();
        for hx in (lo.x / 13.0).floor() as i32 - 1..=(hi.x / 13.0) as i32 {
            for hz in (lo.y / 13.0).floor() as i32 - 1..=(hi.y / 13.0) as i32 {
                let (x, z) = (hx as f32 * 13.0 + 2.0, hz as f32 * 13.0 + 2.0);
                push_house(&mut tris, Vec3::new(x, kind.height(x + 4.0, z), z));
            }
        }
        for t in tris {
            let min = t[0].min(t[1]).min(t[2]);
            let max = t[0].max(t[1]).max(t[2]);
            if max.x < lo.x || max.z < lo.y || min.x > hi.x || min.z > hi.y {
                continue;
            }
            let n = input.verts.len() as u32;
            input.verts.extend(t);
            input.tris.push([n, n + 1, n + 2]);
            input.tri_areas.push(GROUND);
        }
    }
    let (i0, j0) = ((lo.x / STEP).floor() as i32, (lo.y / STEP).floor() as i32);
    let (i1, j1) = ((hi.x / STEP).ceil() as i32, (hi.y / STEP).ceil() as i32);
    let (base, row) = (input.verts.len() as u32, (i1 - i0 + 1) as u32);
    for j in j0..=j1 {
        for i in i0..=i1 {
            let (x, z) = (i as f32 * STEP, j as f32 * STEP);
            input.verts.push(Vec3::new(x, kind.height(x, z), z));
        }
    }
    // Ground under the water sheet with a body's height between them is nobody's.
    let seabed = if kind.water() {
        SWIM - cfg.class.height
    } else {
        f32::NEG_INFINITY
    };
    for j in 0..(j1 - j0) as u32 {
        for i in 0..row - 1 {
            let a = base + j * row + i;
            for tri in [[a, a + row + 1, a + 1], [a, a + row, a + row + 1]] {
                if tri.iter().any(|&k| input.verts[k as usize].y >= seabed) {
                    input.tris.push(tri);
                    input.tri_areas.push(GROUND);
                }
            }
        }
    }
    if kind.water() {
        let n = input.verts.len() as u32;
        input.verts.extend([
            Vec3::new(lo.x, SWIM, lo.y),
            Vec3::new(hi.x, SWIM, lo.y),
            Vec3::new(hi.x, SWIM, hi.y),
            Vec3::new(lo.x, SWIM, hi.y),
        ]);
        input.tris.extend([[n, n + 2, n + 1], [n, n + 3, n + 2]]);
        input.tri_areas.extend([WATER, WATER]);
    }
    input
}

/// FNV-1a over tile bytes: two builds of the library print the same number for the same tiles.
fn digest(h: u64, bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(h, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3))
}

/// The library may get faster and `build.rs` may be rewritten, but a bake's tiles are found again by
/// [`BAKE_TAG`]: the same tag, the same bytes.
#[test]
fn tile_bytes_are_the_ones_the_tag_names() {
    let (cfg, areas) = (cfg(), table());
    let mut hash = 0xcbf2_9ce4_8422_2325;
    for kind in KINDS {
        for tx in 0..2 {
            let input = tile_input(kind, &cfg, tx, 0);
            let blob = build_tile(&input, &cfg, &areas, &mut LinkReport::default()).unwrap();
            hash = digest(hash, &blob);
        }
    }
    assert_eq!(
        (BAKE_TAG, format!("{hash:016x}").as_str()),
        (
            "navmesh-rs 0.2.6 dnav7 poly64; sf_nav_recast build 3",
            "c318e3330ef9506e"
        ),
        "tiles hold other bytes than before: raise the tag, then write both here"
    );
}

/// The tiles `0..n` squared of `kind`, loaded, with a surface that follows the ground within `error`.
fn loaded(kind: Kind, n: i32, error: f32) -> RecastBackend {
    let cfg = BuildConfig {
        detail_error: error,
        ..cfg()
    };
    let mut b = RecastBackend::new(RecastConfig::new(vec![cfg.clone()])).unwrap();
    for (x, z) in (0..n).flat_map(|z| (0..n).map(move |x| (x, z))) {
        let blob = b
            .build_tile(&tile_input(kind, &cfg, x, z), &cfg, &table())
            .unwrap();
        b.add_tile(key(x, z), &blob).unwrap();
    }
    b
}

/// The ground as its triangles have it, half a meter each way.
fn ground(kind: Kind, x: f32, z: f32) -> f32 {
    let (i, j) = ((x / STEP).floor(), (z / STEP).floor());
    let (u, v) = (x / STEP - i, z / STEP - j);
    let h = |di: f32, dj: f32| kind.height((i + di) * STEP, (j + dj) * STEP);
    let (a, c) = (h(0.0, 0.0), h(1.0, 1.0));
    if v >= u {
        let d = h(0.0, 1.0);
        a + (c - d) * u + (d - a) * v
    } else {
        let b = h(1.0, 0.0);
        a + (b - a) * u + (c - b) * v
    }
}

/// The height of triangle `t` at `p`, if it lies over it.
fn over(t: [Vec3; 3], p: Vec2) -> Option<f32> {
    let [a, b, c] = t.map(|v| Vec2::new(v.x, v.z));
    let (u, v, w) = (b - a, c - a, p - a);
    let d = u.perp_dot(v);
    let (s, r) = (w.perp_dot(v) / d, u.perp_dot(w) / d);
    (s >= -1e-4 && r >= -1e-4 && s + r <= 1.0 + 1e-4)
        .then(|| t[0].y + s * (t[1].y - t[0].y) + r * (t[2].y - t[0].y))
}

/// The surface under a path is measured every `detail_spacing` and is off by `detail_error` there at most, but for what
/// the voxels round: up to the next cell, one cell on top (Recast), and as much as steep ground rises inside a cell.
#[test]
fn the_walked_surface_follows_the_ground_as_closely_as_the_agent_says() {
    /// Points of one polygon, corners included, that the library can hold.
    const FULL: usize = 127;
    let (cfg, side) = (cfg(), 3);
    let rounding = 2.0 * cfg.cell_height + cfg.cell_size;
    let mut worst = Vec::new();
    for error in [0.1, 0.2, 0.5] {
        let b = loaded(Kind::Hills, side, error);
        let (mut lo, mut hi, mut full, mut points) = (f32::MAX, f32::MIN, 0, 0);
        for (tx, tz) in (0..side).flat_map(|z| (0..side).map(move |x| (x, z))) {
            let geo = b.tile_geometry(&key(tx, tz)).unwrap();
            let min = Vec2::new(tx as f32, tz as f32) * cfg.tile_size();
            for poly in &geo.polys {
                let used: BTreeSet<u32> = poly.detail.iter().flat_map(|t| t.verts).collect();
                full += usize::from(used.len() >= FULL);
                if used.len() >= FULL {
                    continue;
                }
                let corners: Vec<Vec2> = poly
                    .verts
                    .iter()
                    .map(|&i| geo.verts[i as usize])
                    .map(|v| Vec2::new(v.x, v.z))
                    .collect();
                // Nearer an edge than half the spacing the edge's own points count.
                let inside = |p: Vec2| {
                    let edges = (0..corners.len()).map(|i| (corners[i], corners[(i + 1) % corners.len()]));
                    let far = edges.map(|(a, b)| (b - a).normalize().perp_dot(p - a));
                    let (n, x) = far.fold((f32::MAX, f32::MIN), |(n, x), d| (n.min(d), x.max(d)));
                    n.max(-x) > 0.51 * cfg.detail_spacing
                };
                let steps = (cfg.tile_size() / cfg.detail_spacing) as i32;
                for (i, j) in (0..=steps).flat_map(|j| (0..=steps).map(move |i| (i, j))) {
                    let p = min + Vec2::new(i as f32, j as f32) * cfg.detail_spacing;
                    if !inside(p) {
                        continue;
                    }
                    let mut tris = poly.detail.iter().map(|t| t.verts.map(|i| geo.verts[i as usize]));
                    let y = tris.find_map(|t| over(t, p)).expect("the detail mesh covers its polygon");
                    let off = y - ground(Kind::Hills, p.x, p.y);
                    assert!((-error..=error + rounding).contains(&off), "{off} m off at {p}, asked for {error}");
                    (lo, hi, points) = (lo.min(off), hi.max(off), points + 1);
                }
            }
        }
        println!("within {error} m: {lo:.3} to {hi:.3} m over the ground at {points} points, {full} full polygons");
        assert!(points > 500, "{points}");
        worst.push(hi - lo);
    }
    assert!(worst[0] < worst[1] && worst[1] < worst[2], "the setting does nothing: {worst:?}");
}

/// Streets, stairs and upper floors of the town of [`Kind::Town`], at the agent's own settings.
#[test]
fn paths_over_a_town_are_complete() {
    let b = loaded(Kind::Town, 2, cfg().detail_error);
    let f = filter();
    // In front of the door of house (0, 0), on its upper floor, and the same of the others.
    let house = |i: i32, j: i32, x: f32, y: f32, z: f32| {
        let (hx, hz) = (i as f32 * 13.0 + 2.0, j as f32 * 13.0 + 2.0);
        loc(hx + x, Kind::Town.height(hx + 4.0, hz) + y, hz + z)
    };
    let street = |i, j| house(i, j, 4.0, 0.0, -1.0);
    let upstairs = |i, j| house(i, j, 3.0, 3.0, 6.0);
    for (from, to) in [
        (street(0, 0), street(1, 1)),
        (street(0, 0), upstairs(0, 0)),
        (upstairs(0, 0), upstairs(1, 1)),
        (upstairs(1, 0), street(0, 1)),
    ] {
        let r = b
            .find_path_now(PathQuery::new(H, from.clone(), Goal::Point(to.clone()), f.clone()))
            .unwrap();
        assert_eq!(r.status, PathStatus::Complete, "{from:?} to {to:?}");
        let end = WorldPos::ORIGIN.delta_f32(r.waypoints.last().unwrap().pos);
        let to = WorldPos::ORIGIN.delta_f32(to.pos);
        assert!((end.y - to.y).abs() < 0.6, "ends at {end}, not on the floor of {to}");
    }
}

#[test]
#[ignore = "measurement: ms of each stage of one tile, per kind of made-up ground"]
fn measure_tile_stages() {
    const SIDE: i32 = 4;
    const ROUNDS: usize = 5;
    let (cfg, areas) = (cfg(), table());
    print!("{:<10}", "ms a tile");
    for s in STAGES {
        print!("{s:>10}");
    }
    println!("{:>10}  triangles  bytes  digest", "all");
    for kind in KINDS {
        let inputs: Vec<TileInput> = (0..SIDE * SIDE)
            .map(|i| tile_input(kind, &cfg, i % SIDE, i / SIDE))
            .collect();
        // The fastest round of each tile and stage: this machine is not alone.
        let mut ms = vec![[f64::MAX; STAGES.len()]; inputs.len()];
        for _ in 0..ROUNDS {
            for (input, best) in inputs.iter().zip(&mut ms) {
                let mut last = Instant::now();
                build_tile_marked(input, &cfg, &areas, &mut LinkReport::default(), |name| {
                    let now = Instant::now();
                    let i = STAGES.iter().position(|s| *s == name).unwrap();
                    best[i] = best[i].min((now - last).as_secs_f64() * 1e3);
                    last = now;
                })
                .unwrap();
            }
        }
        let (mut bytes, mut hash) = (0, 0xcbf2_9ce4_8422_2325);
        for input in &inputs {
            let blob = build_tile(input, &cfg, &areas, &mut LinkReport::default()).unwrap();
            bytes += blob.len();
            hash = digest(hash, &blob);
        }
        let n = inputs.len();
        print!("{:<10}", format!("{kind:?}"));
        let mut all = 0.0;
        for i in 0..STAGES.len() {
            let mean = ms.iter().map(|m| m[i]).sum::<f64>() / n as f64;
            all += mean;
            print!("{mean:>10.3}");
        }
        let tris: usize = inputs.iter().map(|i| i.tris.len()).sum();
        println!(
            "{all:>10.3}  {:>9}  {:>5}  {hash:016x}",
            tris / n,
            bytes / n
        );
    }
}
