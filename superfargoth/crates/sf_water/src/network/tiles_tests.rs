//! The cut of the surface, over a lake and a river that leaves it.

use std::collections::HashMap;

use glam::DVec2;

use super::super::{Area, Inflow, Network, NetworkInput, NetworkSettings, Outlet};

fn ground(p: DVec2) -> Option<f64> {
    let lake = (p.length_squared() / 100.0 - 4.0).min(3.0);
    let bed = 0.5 - (p.x - 15.0).max(0.0) * 0.03 + ((p.y - 5.0 * (p.x / 12.0).sin()).abs() - 3.0).max(0.0) * 0.8;
    (p.x.abs() < 100.0 && p.y.abs() < 40.0).then(|| if p.x > 0.0 { lake.min(bed) } else { lake })
}

#[test]
fn every_triangle_lies_in_one_tile_and_shared_vertices_are_the_same() {
    let inflows = [Inflow { area: Area::Disc { centre: DVec2::ZERO, radius: 4.0 }, discharge: 3.0 }];
    let outlets = [Outlet { area: Area::Band { from: DVec2::new(97.0, -30.0), to: DVec2::new(97.0, 30.0), half_width: 3.0 }, level: None }];
    let water = Network::solve(&NetworkInput { ground: &ground, inflows: &inflows, outlets: &outlets, pools: &[] }, &NetworkSettings { cell_m: 1.0, ..NetworkSettings::default() }).expect("a way out");
    let mesh = water.mesh(&ground, DVec2::ZERO);
    let bits = |m: &super::NetworkMesh, v: u32| {
        let v = v as usize;
        let (p, n, c) = (m.positions[v], m.normals[v], m.current[v]);
        [p[0], p[1], p[2], n[0], n[1], n[2], c[0], c[1], m.agitation[v]].map(f32::to_bits)
    };
    let triangles = |m: &super::NetworkMesh| m.indices.as_chunks::<3>().0.iter().map(|t| t.map(|v| bits(m, v))).collect::<Vec<_>>();
    let tiles = mesh.tiles(32.0);
    let (mut whole, mut cut) = (triangles(&mesh), tiles.iter().flat_map(triangles).collect::<Vec<_>>());
    whole.sort_unstable();
    cut.sort_unstable();
    assert!(whole == cut, "each triangle once, bit for bit");
    // By place: what a tile says of a vertex, all that have it say.
    let mut said: HashMap<[u32; 2], (Vec<u32>, u32)> = HashMap::new();
    for t in &tiles {
        for v in 0..u32::try_from(t.positions.len()).expect("few") {
            let b = bits(t, v);
            let (first, count) = said.entry([b[0], b[2]]).or_insert_with(|| (b.to_vec(), 0));
            assert_eq!(*first, b.to_vec());
            *count += 1;
            let p = glam::Vec3::from(t.positions[v as usize]);
            assert!(p.cmpge(t.aabb.min).all() && p.cmple(t.aabb.max).all());
        }
        let size = t.aabb.max - t.aabb.min;
        assert!(size.x < 64.0 && size.z < 64.0, "{size}");
    }
    let shared = said.values().filter(|s| s.1 > 1).count();
    println!("{} triangles in {} tiles, {shared} of {} vertices shared", whole.len(), tiles.len(), said.len());
    assert!(tiles.len() > 6 && shared > 20);
    let levels = water.levels(DVec2::ZERO, 2.0).bounds().expect("water");
    println!("levels {levels:?}");
    assert!(levels[1].y - levels[0].y > 2.0);
}
