//! What gathering one tile's triangles costs, over made-up ground and models.

use std::time::Instant;

use sf_controller::SurfaceId;
use sf_terrain::HeightTile;

use super::*;

/// A bumpy sheet of `n` x `n` quads, `size` m on a side: a model of that many triangles.
#[allow(clippy::cast_precision_loss, reason = "small counts")]
fn sheet(n: u32, size: f32) -> CollisionMesh {
    let at = |i: u32| i as f32 * size / n as f32;
    let positions = (0..=n).flat_map(|j| (0..=n).map(move |i| [at(i), ((i * 7 + j * 3) % 5) as f32 * 0.1, at(j)])).collect();
    let quad = |j: u32, i: u32| {
        let a = j * (n + 1) + i;
        [[a, a + n + 2, a + 1], [a, a + n + 1, a + n + 2]]
    };
    let triangles: Vec<_> = (0..n).flat_map(|j| (0..n).flat_map(move |i| quad(j, i))).collect();
    let surfaces = vec![SurfaceId::default(); triangles.len()];
    CollisionMesh { positions, triangles, surfaces }
}

fn object(at: Vec3) -> NavObject {
    NavObject {
        id: 1,
        model: "made-up".into(),
        pos: at.to_array(),
        rotation: Quat::from_rotation_y(0.4).to_array(),
        scale: [1.0; 3],
        min: [0.0; 3],
        max: [1.0; 3],
    }
}

/// Without the store's reads and decodes, which tiles share.
#[test]
#[ignore = "measurement: ms of gathering one tile's triangles, per kind of made-up ground"]
fn measure_gathering() {
    const ROUNDS: usize = 200;
    let b = NavTileBounds { region: 0, tile_x: 0, tile_z: 0, min: Vec2::splat(-0.75), max: Vec2::splat(19.95) };
    let ground = HeightTile::flat(TileCoord::new(0, 0, 0), 1.0);
    // Two houses of 1,800 triangles and 30 things of 200, or a castle of 80,000 the tile sees a corner of.
    let house = sheet(30, 9.0);
    let thing = sheet(10, 1.0);
    let castle = sheet(200, 120.0);
    #[allow(clippy::cast_precision_loss, reason = "small counts")]
    let town: Vec<(&CollisionMesh, NavObject)> = [(&house, object(Vec3::ZERO)), (&house, object(Vec3::new(10.0, 0.0, 10.0)))]
        .into_iter()
        .chain((0..30).map(|i| (&thing, object(Vec3::new((i % 6) as f32 * 3.0, 0.0, (i / 6) as f32 * 3.5)))))
        .collect();
    let by_castle = vec![(&castle, object(Vec3::new(-20.0, 0.0, -10.0)))];
    for (name, objects) in [("ground", Vec::new()), ("town", town), ("castle", by_castle)] {
        let mut best = f64::MAX;
        let mut tris = 0;
        for _ in 0..ROUNDS {
            let mut input = TileInput::default();
            let t = Instant::now();
            for (mesh, o) in &objects {
                push_mesh(&mut input, mesh, o, &b);
            }
            push_terrain(&mut input, &ground, &b, f32::NEG_INFINITY);
            best = best.min(t.elapsed().as_secs_f64() * 1e3);
            tris = input.tris.len();
        }
        println!("{name:<8} {best:.3} ms, {tris} triangles");
    }
}
