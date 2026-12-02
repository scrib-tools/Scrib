//! `PhysicsWorld::static_triangles`: the fixed collision near a point as triangles (an active ragdoll's ground).

#![allow(clippy::cast_precision_loss)]

use glam::{IVec3, Quat, Vec3};
use sf_controller::{CollisionMesh, SurfaceId};
use sf_coords::{WorldPos, WorldTransform};

use crate::tests::at;
use crate::{BodyDesc, BodyKind, HeightShape, Layer, MeshShape, PhysicsParams, PhysicsWorld, ShapeRef};

/// A flat grid of 1 m quads, `n` by `n`, centred on the origin at y 0, wound to face up.
fn grid(n: u32) -> CollisionMesh {
    let half = n as f32 / 2.0;
    let mut mesh = CollisionMesh::default();
    for z in 0..=n {
        for x in 0..=n {
            mesh.positions.push([x as f32 - half, 0.0, z as f32 - half]);
        }
    }
    for z in 0..n {
        for x in 0..n {
            let k = z * (n + 1) + x;
            // Counter-clockwise seen from +Y: (x, z) -> (x, z+1) -> (x+1, z+1).
            mesh.triangles.push([k, k + n + 1, k + n + 2]);
            mesh.triangles.push([k, k + n + 2, k + 1]);
        }
    }
    mesh.surfaces = vec![SurfaceId::default(); mesh.triangles.len()];
    mesh
}

fn normal(t: &[Vec3; 3]) -> Vec3 {
    (t[1] - t[0]).cross(t[2] - t[0]).normalize()
}

fn world() -> (PhysicsWorld, WorldPos) {
    let base = WorldPos::new(IVec3::new(3, 0, -2), Vec3::new(10.0, 4.0, 10.0));
    (PhysicsWorld::new(base, PhysicsParams::default()), base)
}

#[test]
fn a_mesh_gives_only_its_triangles_in_the_box_relative_to_the_centre() {
    let (mut w, base) = world();
    let mesh = MeshShape::new(&grid(40)).unwrap();
    w.insert(&BodyDesc::fixed(at(base), ShapeRef::Mesh(mesh), Layer::STATIC));
    w.refresh_queries();
    let centre = base.offset(Vec3::new(1.5, 0.9, -2.5));
    let mut out = Vec::new();
    let n = w.static_triangles(centre, Vec3::splat(2.0), Layer::WORLD, &mut out);
    assert_eq!((n.colliders, n.skipped, n.triangles), (1, 0, out.len()));
    // 3200 triangles in the mesh; the 4 m box meets 4-6 quads each way (the BVH's leaves are conservative).
    assert!((32..=72).contains(&out.len()), "{} triangles", out.len());
    for t in &out {
        assert!(t.iter().all(|v| (v.y + 0.9).abs() < 1e-4), "floor at -0.9 from the centre: {t:?}");
        assert!(t.iter().all(|v| v.x.abs() <= 3.5 && v.z.abs() <= 3.5), "near the centre: {t:?}");
        assert!(normal(t).dot(Vec3::Y) > 0.99, "wound to face up");
    }
}

#[test]
fn a_heightfield_gives_its_triangles_in_the_box() {
    let (mut w, base) = world();
    let (n, spacing) = (33, 0.5);
    let heights: Vec<f32> = (0..n * n).map(|i| (i % n) as f32 * 0.05).collect();
    let shape = HeightShape::new(n, spacing, &heights).unwrap();
    w.insert(&BodyDesc::fixed(at(base), ShapeRef::Heightfield(shape), Layer::TERRAIN));
    w.refresh_queries();
    let mut out = Vec::new();
    let found = w.static_triangles(base, Vec3::new(1.0, 5.0, 1.0), Layer::WORLD, &mut out);
    assert_eq!(found.triangles, out.len());
    // A 2 m box over 0.5 m cells: 4 to 6 cells each way, two triangles each.
    assert!((32..=72).contains(&out.len()), "{} triangles", out.len());
    for t in &out {
        assert!(normal(t).y > 0.99, "terrain faces up: {t:?}");
        // The slope: 0.05 m per sample along x = 0.1 per metre, absolute heights over the centre's y (4 m).
        let mid = (t[0] + t[1] + t[2]) / 3.0;
        assert!(mid.x.abs() < 2.0 && mid.z.abs() < 2.0, "{mid}");
    }
}

#[test]
fn a_rotated_box_gives_its_faces_and_moving_bodies_none() {
    let (mut w, base) = world();
    // A 2 x 1 x 2 m step turned 30 degrees, 1 m away.
    let pose = WorldTransform { rotation: Quat::from_rotation_y(0.5), ..at(base.offset(Vec3::new(1.0, 0.5, 0.0))) };
    w.insert(&BodyDesc::fixed(pose, ShapeRef::Box(Vec3::new(1.0, 0.5, 1.0)), Layer::STATIC));
    // A crate (dynamic) and a door (kinematic) right at the centre: never ground.
    let shape = ShapeRef::Box(Vec3::splat(0.3));
    w.insert(&BodyDesc::new(BodyKind::Dynamic { asleep: false }, at(base.offset(Vec3::Y * 0.3)), shape.clone(), Layer::STATIC));
    w.insert(&BodyDesc::new(BodyKind::Kinematic, at(base.offset(Vec3::new(-1.0, 1.0, 0.0))), shape, Layer::STATIC));
    w.refresh_queries();
    let mut out = Vec::new();
    let found = w.static_triangles(base, Vec3::splat(3.0), Layer::WORLD, &mut out);
    assert_eq!((found.colliders, found.triangles), (1, 12), "the box's 12 faces only");
    // Outward winding: each face's normal points away from the box centre.
    let centre = Vec3::new(1.0, 0.5, 0.0);
    for t in &out {
        let mid = (t[0] + t[1] + t[2]) / 3.0;
        assert!(normal(t).dot(mid - centre) > 0.0, "outward: {t:?}");
    }
    // Out of the layers: nothing.
    out.clear();
    assert_eq!(w.static_triangles(base, Vec3::splat(3.0), Layer::TERRAIN, &mut out).triangles, 0);
    // Out of reach: nothing.
    assert_eq!(w.static_triangles(base.offset(Vec3::X * 20.0), Vec3::splat(3.0), Layer::WORLD, &mut out).colliders, 0);
}

/// The query's cost on a dense neighbourhood: a 64 m terrain chunk at 0.5 m (the streamed terrain's size) and a
/// 20 000-triangle mesh of 0.5 m quads over it (a town cell's statics are ~21 000 triangles), a 6 x 6 x 6 m box.
#[test]
#[ignore = "measurement: static_triangles us and triangle count for a 6 m box over terrain + a dense mesh"]
fn static_triangles_cost() {
    let (mut w, base) = world();
    let n = 129;
    let heights: Vec<f32> = (0..n * n).map(|i| ((i % n) as f32 * 0.3).sin() * 0.2).collect();
    w.insert(&BodyDesc::fixed(at(base), ShapeRef::Heightfield(HeightShape::new(n, 0.5, &heights).unwrap()), Layer::TERRAIN));
    let mut mesh = grid(100);
    for p in &mut mesh.positions {
        *p = [p[0] * 0.5, 1.0 + (p[0] * 0.7).sin() * 0.3, p[2] * 0.5];
    }
    w.insert(&BodyDesc::fixed(at(base), ShapeRef::Mesh(MeshShape::new(&mesh).unwrap()), Layer::STATIC));
    w.refresh_queries();
    let mut out = Vec::new();
    let mut times = Vec::new();
    for k in 0..200 {
        out.clear();
        let centre = base.offset(Vec3::new((k % 20) as f32 * 0.37 - 4.0, 1.0, (k / 20) as f32 * 0.41 - 2.0));
        let t0 = std::time::Instant::now();
        w.static_triangles(centre, Vec3::splat(3.0), Layer::WORLD, &mut out);
        times.push(t0.elapsed().as_secs_f64() * 1e6);
    }
    times.sort_by(f64::total_cmp);
    println!("static_triangles 6 m box: {} triangles, {:.0} us median, {:.0} us max", out.len(), times[100], times[199]);
}
