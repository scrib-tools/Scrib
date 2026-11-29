//! BY-2: pontoons from a body's collider (`docs/specs/buoyancy.md` "Build rows").

#![allow(clippy::many_single_char_names)]

use std::f32::consts::TAU;
use std::sync::Arc;

use glam::{Affine3A, Vec3};
use sf_controller::{CollisionBuilder, SurfaceId};
use sf_coords::{WorldPos, WorldTransform};

use crate::cook::{BodySource, FitSettings, fit_render};
use crate::pontoons::{Pontoon, PontoonParams};
use crate::{BodyDesc, BodyId, BodyKind, Layer, MeshShape, PhysicsParams, PhysicsWorld, ShapeRef};

const PARAMS: PontoonParams = PontoonParams { min_radius: 0.01, single_below: 0.5, max_count: 8 };

fn world() -> PhysicsWorld {
    PhysicsWorld::new(WorldPos::ORIGIN, PhysicsParams::default())
}

fn at_height(y: f32) -> WorldTransform {
    WorldTransform::from_pos(WorldPos::ORIGIN.offset(Vec3::Y * y))
}

fn dynamic(w: &mut PhysicsWorld, shape: ShapeRef) -> BodyId {
    w.insert(&BodyDesc::new(BodyKind::Dynamic { asleep: false }, at_height(2.0), shape, Layer::PROP))
}

/// Inserts `shape` and checks the shared invariants: volumes sum to the
/// collider's within 0.1 %, the weighted centroid is rapier's COM within
/// 1 mm, every radius is at least the minimum.
fn pontoons_of(shape: ShapeRef) -> Vec<Pontoon> {
    let volume = shape.shared(Vec3::ONE).mass_properties(1.0).mass();
    let mut w = world();
    let id = dynamic(&mut w, shape);
    let p = w.pontoons(id, &PARAMS).expect("a dynamic primitive or hull body has pontoons");
    let sum: f32 = p.iter().map(|p| p.volume).sum();
    assert!((sum - volume).abs() <= 1e-3 * volume, "volumes {sum} vs collider {volume}");
    let centroid = p.iter().map(|p| p.center * p.volume).sum::<Vec3>() / sum;
    let (com, _) = w.mass_center(id).unwrap();
    assert!(centroid.distance(com) < 1e-3, "centroid {centroid} vs COM {com}");
    assert!(p.iter().all(|p| p.radius >= PARAMS.min_radius && p.radius.is_finite()), "{p:?}");
    p
}

#[test]
fn small_box_is_one_pontoon_at_the_com() {
    let p = pontoons_of(ShapeRef::Box(Vec3::splat(0.1)));
    assert_eq!(p.len(), 1);
    assert!(p[0].center.length() < 1e-6);
    // The sphere of the box's 8 L.
    assert!((p[0].radius - (3.0 * 0.008 / (4.0 * std::f32::consts::PI)).cbrt()).abs() < 1e-6);
}

#[test]
fn plank_is_four_along_its_length() {
    let p = pontoons_of(ShapeRef::Box(Vec3::new(1.0, 0.25, 0.25)));
    assert_eq!(p.len(), 4);
    let mut xs: Vec<f32> = p.iter().map(|p| p.center.x).collect();
    xs.sort_by(f32::total_cmp);
    for (x, want) in xs.iter().zip([-0.75, -0.25, 0.25, 0.75]) {
        assert!((x - want).abs() < 1e-4, "{xs:?}");
    }
    assert!(p.iter().all(|p| p.center.y.abs() < 1e-4 && p.center.z.abs() < 1e-4));
    assert!(p.iter().all(|p| (p.volume - 0.125).abs() < 1e-5));
}

#[test]
fn one_meter_crate_is_eight() {
    let p = pontoons_of(ShapeRef::Box(Vec3::splat(0.5)));
    assert_eq!(p.len(), 8);
    assert!(p.iter().all(|p| (p.center.abs() - Vec3::splat(0.25)).length() < 1e-4), "{p:?}");
}

#[test]
fn capsule_bone_is_two_along_y() {
    // r 0.1, cylinder half height 0.4: 1 m tall.
    let p = pontoons_of(ShapeRef::Capsule { r: 0.1, half: 0.4 });
    assert_eq!(p.len(), 2);
    assert!(p.iter().all(|p| p.center.x.abs() < 1e-4 && p.center.z.abs() < 1e-4));
    assert!(p[0].center.y * p[1].center.y < 0.0, "one per half: {p:?}");
    assert!((p[0].center.y.abs() - p[1].center.y.abs()).abs() < 1e-4);
}

/// A closed prism over the polygon `poly` (XZ), from Y 0 to `h`.
fn prism(poly: &[(f32, f32)], h: f32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let n = u32::try_from(poly.len()).unwrap();
    let mut p: Vec<Vec3> = poly.iter().map(|&(x, z)| Vec3::new(x, h, z)).collect();
    p.extend(poly.iter().map(|&(x, z)| Vec3::new(x, 0.0, z)));
    let mut t = Vec::new();
    for i in 1..n - 1 {
        t.push([0, i, i + 1]);
        t.push([n, n + i + 1, n + i]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        t.push([j, i, n + i]);
        t.push([j, n + i, n + j]);
    }
    (p, t)
}

#[test]
fn body_shape_hull_gets_a_grid() {
    // An open cone, 0.8 m across and 1 m tall: one capped hull (no primitive fits).
    #[allow(clippy::cast_precision_loss)]
    let mut pts: Vec<Vec3> = (0..48_u32).map(|i| (i as f32 / 48.0 * TAU).sin_cos()).map(|(s, c)| Vec3::new(0.4 * c, 0.0, 0.4 * s)).collect();
    pts.push(Vec3::new(0.0, 1.0, 0.0));
    let tris: Vec<[u32; 3]> = (0..48).map(|i| [48, i, (i + 1) % 48]).collect();
    let body = fit_render(&pts, &tris, &FitSettings::default()).unwrap();
    assert_eq!(body.source, BodySource::Hull);
    let p = pontoons_of(ShapeRef::Body(Arc::new(body)));
    // 0.8 x 1 x 0.8: Y, then X, then Z halve to 0.5 or less; the cone's tip leaves no cell empty.
    assert_eq!(p.len(), 8, "{p:?}");
}

#[test]
fn decomposed_l_drops_its_empty_cell() {
    // A thin L (0.9 m x 0.9 m, arms 0.1 m, off the 0.5 m split boundary): a compound of hulls;
    // the 2 x 1 x 2 grid's far corner cell is empty.
    let l = [(0.0, 0.0), (0.9, 0.0), (0.9, 0.1), (0.1, 0.1), (0.1, 0.9), (0.0, 0.9)];
    let (pts, tris) = prism(&l, 0.1);
    let body = fit_render(&pts, &tris, &FitSettings::default()).unwrap();
    assert_eq!(body.source, BodySource::Decomposition);
    let p = pontoons_of(ShapeRef::Body(Arc::new(body)));
    assert_eq!(p.len(), 3, "{p:?}");
}

#[test]
fn meshes_and_non_dynamic_bodies_have_none() {
    let mut b = CollisionBuilder::new(1e-4);
    b.add(&[[-0.5, 0.0, -0.5], [-0.5, 0.0, 0.5], [0.5, 0.0, 0.5], [0.5, 0.0, -0.5]], &[0, 1, 2, 0, 2, 3], Affine3A::IDENTITY, SurfaceId(1));
    let mesh = MeshShape::new(&b.finish()).unwrap();
    let mut w = world();
    let meshed = w.insert(&BodyDesc::item(at_height(1.0), ShapeRef::Mesh(mesh), Layer::PROP, Some(1.0)));
    assert_eq!(w.pontoons(meshed, &PARAMS), None);
    let fixed = w.insert(&BodyDesc::fixed(at_height(0.0), ShapeRef::Box(Vec3::splat(0.5)), Layer::STATIC));
    assert_eq!(w.pontoons(fixed, &PARAMS), None);
    let kinematic = w.insert(&BodyDesc::new(BodyKind::Kinematic, at_height(3.0), ShapeRef::Sphere(0.3), Layer::CHARACTER));
    assert_eq!(w.pontoons(kinematic, &PARAMS), None);
    // A placed item inserted asleep is still dynamic: it has pontoons.
    let item = w.insert(&BodyDesc::item(at_height(4.0), ShapeRef::Box(Vec3::splat(0.1)), Layer::DEBRIS, Some(1.0)));
    assert_eq!(w.pontoons(item, &PARAMS).map(|p| p.len()), Some(1));
}
