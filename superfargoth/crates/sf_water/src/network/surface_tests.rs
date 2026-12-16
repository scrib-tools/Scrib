//! RF-6b: the network's one mesh, on synthetic ground.

use std::collections::{HashMap, HashSet};

use glam::{DVec2, Vec2, Vec3};

use super::{Area, Inflow, Network, NetworkInput, NetworkMesh, NetworkSettings, Outlet};

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// A lake, its outlet into a river with a rock that stands out, level ground round it.
fn ground(p: DVec2) -> Option<f64> {
    let lake = (p.length_squared() / 400.0 - 5.0).min(3.0);
    let bank = |from: f64| 1.0 - (p.x - 35.0).max(0.0) * 0.004 + ((p.y - from).abs() - 5.0).max(0.0) * 0.8;
    let rock = 3.0 - (p - v(90.0, 1.0)).length();
    let course = 6.0 * ((p.x - 40.0) / 25.0).sin();
    (p.x.abs() < 160.0 && p.y.abs() < 80.0).then(|| if p.x > 0.0 { lake.min(bank(course)).max(rock) } else { lake })
}

fn river() -> (Network, NetworkMesh) {
    let inflows = [Inflow { area: Area::Disc { centre: DVec2::ZERO, radius: 5.0 }, discharge: 5.0 }];
    let outlets = [Outlet { area: Area::Band { from: v(157.0, -40.0), to: v(157.0, 40.0), half_width: 3.0 }, level: Some(1.1) }];
    let water = Network::solve(&NetworkInput { ground: &ground, inflows: &inflows, outlets: &outlets, pools: &[] }, &NetworkSettings::default()).expect("a way out");
    println!("{:?}", water.rest);
    let mesh = water.mesh(&ground, DVec2::ZERO);
    println!("{} cells, {} vertices, {} triangles", water.cells().count(), mesh.positions.len(), mesh.indices.len() / 3);
    (water, mesh)
}

fn at(mesh: &NetworkMesh, v: u32) -> Vec3 {
    Vec3::from(mesh.positions[v as usize])
}

/// How often each edge is used, by its two vertices in order.
fn edges(mesh: &NetworkMesh) -> HashMap<(u32, u32), u32> {
    let mut edges = HashMap::new();
    for t in mesh.indices.as_chunks::<3>().0 {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            *edges.entry((a, b)).or_default() += 1;
        }
    }
    edges
}

fn assert_whole(mesh: &NetworkMesh) {
    let places: HashSet<[u32; 2]> = mesh.positions.iter().map(|p| [p[0].to_bits(), p[2].to_bits()]).collect();
    assert_eq!(places.len(), mesh.positions.len(), "one vertex for each place");
    for t in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| at(mesh, i));
        assert!((b - a).cross(c - a).y > 1e-3, "faces up, has an area");
    }
    let edges = edges(mesh);
    assert!(edges.values().all(|&n| n == 1), "no two triangles on one side of an edge");
    // A vertex on an open edge must not lie inside another open edge: that is what a crack or a T-junction is.
    let open: Vec<(u32, u32)> = edges.keys().filter(|(a, b)| !edges.contains_key(&(*b, *a))).copied().collect();
    let ends: HashSet<u32> = open.iter().flat_map(|e| [e.0, e.1]).collect();
    for &(a, b) in &open {
        let (from, to) = (at(mesh, a), at(mesh, b));
        for &v in ends.iter().filter(|&&v| v != a && v != b) {
            let (p, along) = (at(mesh, v), (to - from) * Vec3::new(1.0, 0.0, 1.0));
            let off = (p - from) * Vec3::new(1.0, 0.0, 1.0);
            let t = off.dot(along) / along.length_squared();
            assert!(!(t > 0.0 && t < 1.0 && (off - along * t).length() < 1e-3), "a crack at {p}");
        }
    }
}

/// The vertex a piece of the mesh is named by.
fn root(group: &mut [u32], mut v: u32) -> u32 {
    while group[v as usize] != v {
        group[v as usize] = group[group[v as usize] as usize];
        v = group[v as usize];
    }
    v
}

#[test]
fn the_mesh_is_whole_between_all_cell_sizes() {
    let (water, mesh) = river();
    let sizes: HashSet<u64> = water.cells().filter(|c| c.water.depth > 0.1).map(|c| c.size.to_bits()).collect();
    assert!(sizes.len() >= 3, "cells of several sizes: {}", sizes.len());
    assert_whole(&mesh);
    // One piece: the lake and its river hang together.
    let mut group: Vec<u32> = (0..u32::try_from(mesh.positions.len()).unwrap()).collect();
    for t in mesh.indices.as_chunks::<3>().0 {
        let (a, b, c) = (root(&mut group, t[0]), root(&mut group, t[1]), root(&mut group, t[2]));
        group[b as usize] = a;
        let c = root(&mut group, c);
        let a = root(&mut group, a);
        group[c as usize] = a;
    }
    let all: HashSet<u32> = (0..u32::try_from(mesh.positions.len()).unwrap()).map(|v| root(&mut group, v)).collect();
    assert_eq!(all.len(), 1, "one piece");
}

#[test]
#[allow(clippy::cast_possible_truncation)]
fn the_mesh_has_the_waters_level_and_current() {
    let (water, mesh) = river();
    for (p, current) in mesh.positions.iter().zip(&mesh.current) {
        if let Some(s) = water.sample(v(f64::from(p[0]), f64::from(p[2]))) {
            assert!((s.level as f32 - p[1]).abs() < 1e-5, "{p:?} {s:?}");
            assert!((s.current.as_vec2() - Vec2::from(*current)).length() < 1e-5, "{p:?} {s:?}");
        }
    }
    // Between the vertices, wherever there is water.
    let mut most = 0.0_f32;
    for c in water.cells().filter(|c| c.water.depth > 0.1) {
        let p = c.centre + v(0.21, -0.13) * c.size;
        let (level, drawn) = (water.sample(p).expect("wet").level as f32, mesh.height_at(p.as_vec2()).expect("drawn"));
        most = most.max((level - drawn).abs());
    }
    println!("between the vertices: {most} m");
    assert!(most < 0.02, "{most}");
}

/// No edge of the mesh can be seen, and nothing hangs over ground that falls away behind a bank.
#[test]
#[allow(clippy::cast_possible_truncation)]
fn the_mesh_ends_under_the_ground() {
    let (_, mesh) = river();
    let open: Vec<(u32, u32)> = { let e = edges(&mesh); e.keys().filter(|(a, b)| !e.contains_key(&(*b, *a))).copied().collect() };
    let mut checked = 0;
    for (a, _) in open {
        let p = at(&mesh, a);
        let Some(bed) = ground(v(f64::from(p.x), f64::from(p.z))) else { continue };
        // The outlet's band goes on to the end of the world.
        if p.x < 150.0 {
            checked += 1;
            assert!(f64::from(p.y) <= bed - 0.049, "{p} over {bed}");
        }
    }
    assert!(checked > 200, "{checked}");

    // A channel on a dam: 5 m of bed, banks 1 m high and 1.5 m wide, 4 m down behind them.
    let dam = |p: DVec2| {
        let side = p.y.abs();
        (p.x > 0.0 && p.x < 80.0 && side < 12.0).then(|| -0.002 * p.x + if side < 2.5 { 0.0 } else if side < 4.0 { 1.0 } else { -4.0 })
    };
    let band = |x: f64| Area::Band { from: v(x, -2.0), to: v(x, 2.0), half_width: 2.0 };
    let water = Network::solve(&NetworkInput { ground: &dam, inflows: &[Inflow { area: band(3.0), discharge: 2.0 }], outlets: &[Outlet { area: band(78.0), level: Some(0.4) }], pools: &[] }, &NetworkSettings::default()).expect("a way out");
    let behind = water.cells().filter(|c| c.centre.y.abs() > 4.0).map(|c| c.water.depth).fold(0.0, f64::max);
    assert!(behind == 0.0, "nothing feeds the ground behind the dam: {behind} m");
    let mesh = water.mesh(&dam, DVec2::ZERO);
    assert_whole(&mesh);
    for t in mesh.indices.as_chunks::<3>().0 {
        let p = (at(&mesh, t[0]) + at(&mesh, t[1]) + at(&mesh, t[2])) / 3.0;
        let over = f64::from(p.y) - dam(v(f64::from(p.x), f64::from(p.z))).unwrap_or(f64::MAX);
        assert!(p.z.abs() < 4.0 || over < 0.0, "hangs {over} m over the ground at {p}");
    }
}

#[test]
fn a_rock_is_an_opening_or_under_the_ground() {
    let (water, mesh) = river();
    assert!(water.sample(v(90.5, 1.5)).is_none(), "the rock stands out");
    let top = mesh.height_at(Vec2::new(90.4, 1.4));
    assert!(top.is_none_or(|y| f64::from(y) < ground(v(90.4, 1.4)).unwrap()), "{top:?}");
}
