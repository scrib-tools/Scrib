//! The convex pieces `body.cook` cuts a concave thing into, on made-up closed meshes: nothing of the
//! thing is missing, hollows stay open, at most [`FitSettings::max_hulls`] pieces.
#![allow(clippy::many_single_char_names, clippy::cast_precision_loss)]

use std::f32::consts::{PI, TAU};
use std::time::Instant;

use glam::{EulerRot, Quat, Vec3};
use parry3d::math::Pose;
use parry3d::query::PointQuery;
use parry3d::shape::{SharedShape, TriMesh, Triangle};
use parry3d::transformation::vhacd::{VHACD, VHACDParameters};

use crate::cook::{BodyShape, BodySource, FitSettings, fit_render};

/// The farthest a point of the mesh may lie outside the pieces, and a corner of a piece outside the
/// mesh, as a share of the thing's longest side: one voxel at resolution 32 (a 31st), 3 mm on a cup.
const WITHIN: f32 = 0.033;

#[derive(Clone, Default)]
struct Mesh {
    p: Vec<Vec3>,
    t: Vec<[u32; 3]>,
}

impl Mesh {
    /// Adds a closed shell (shells of one thing may overlap, as in game models).
    fn with(mut self, other: &Mesh) -> Self {
        let base = u32::try_from(self.p.len()).unwrap();
        self.p.extend(&other.p);
        self.t.extend(other.t.iter().map(|t| t.map(|i| i + base)));
        self
    }

    fn map(mut self, f: impl Fn(Vec3) -> Vec3) -> Self {
        self.p.iter_mut().for_each(|p| *p = f(*p));
        self
    }

    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.t.extend([[a, b, c], [a, c, d]]);
    }

    /// The same surface with each triangle cut into four.
    fn subdivided(&self) -> Self {
        let mut out = Mesh::default();
        for t in &self.t {
            let [a, b, c] = t.map(|i| self.p[i as usize]);
            let base = u32::try_from(out.p.len()).unwrap();
            out.p.extend([a, b, c, (a + b) * 0.5, (b + c) * 0.5, (c + a) * 0.5]);
            out.t.extend([[0, 3, 5], [3, 1, 4], [5, 4, 2], [3, 4, 5]].map(|t: [u32; 3]| t.map(|i| i + base)));
        }
        out
    }

    fn bounds(&self) -> (Vec3, Vec3) {
        self.p.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)))
    }

    /// The longest side of the bounds.
    fn size(&self) -> f32 {
        let (lo, hi) = self.bounds();
        (hi - lo).max_element()
    }

    /// Points spread over every triangle, at most `step` apart.
    fn surface(&self, step: f32) -> Vec<Vec3> {
        let mut out = Vec::new();
        for t in &self.t {
            let [a, b, c] = t.map(|i| self.p[i as usize]);
            let longest = a.distance(b).max(b.distance(c)).max(c.distance(a));
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let n = (longest / step).ceil().max(1.0) as u32;
            for i in 0..=n {
                for j in 0..=n - i {
                    let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
                    out.push(a + (b - a) * u + (c - a) * v);
                }
            }
        }
        out
    }

    fn distance(&self, q: Vec3) -> f32 {
        let to = |t: &[u32; 3]| {
            let [a, b, c] = t.map(|i| self.p[i as usize]);
            Triangle::new(a, b, c).distance_to_local_point(q, false)
        };
        self.t.iter().map(to).fold(f32::MAX, f32::min)
    }

    /// Whether `q` lies in the solid (winding number, so overlapping shells count once).
    fn contains(&self, q: Vec3) -> bool {
        winding(self.t.iter().map(|t| t.map(|i| self.p[i as usize])), q) > TAU
    }
}

/// The solid angle of closed shells seen from `q`: a full sphere (4 pi) per shell around it, else 0.
fn winding(triangles: impl Iterator<Item = [Vec3; 3]>, q: Vec3) -> f32 {
    let angle = |t: [Vec3; 3]| {
        let [a, b, c] = t.map(|p| p - q);
        let (la, lb, lc) = (a.length(), b.length(), c.length());
        let den = la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb;
        2.0 * a.dot(b.cross(c)).atan2(den)
    };
    triangles.map(angle).sum::<f32>().abs()
}

/// A closed bar through `rings` of four corners each.
fn bar(rings: &[[Vec3; 4]]) -> Mesh {
    let mut m = Mesh { p: rings.concat(), t: Vec::new() };
    let n = u32::try_from(rings.len()).unwrap();
    for r in 0..n - 1 {
        for k in 0..4 {
            let (a, b) = (r * 4 + k, r * 4 + (k + 1) % 4);
            m.quad(a, b, b + 4, a + 4);
        }
    }
    m.quad(3, 2, 1, 0);
    let e = (n - 1) * 4;
    m.quad(e, e + 1, e + 2, e + 3);
    m
}

fn block(lo: Vec3, hi: Vec3) -> Mesh {
    let ring = |z: f32| [Vec3::new(lo.x, lo.y, z), Vec3::new(hi.x, lo.y, z), Vec3::new(hi.x, hi.y, z), Vec3::new(lo.x, hi.y, z)];
    bar(&[ring(lo.z), ring(hi.z)])
}

/// A solid of revolution about Y: `profile` runs (radius, height) from the axis back to the axis.
fn lathe(profile: &[(f32, f32)], segments: u32) -> Mesh {
    let mut m = Mesh::default();
    let (first, last) = (profile[0], profile[profile.len() - 1]);
    let rings = &profile[1..profile.len() - 1];
    for &(r, y) in rings {
        for s in 0..segments {
            let (sin, cos) = (s as f32 / segments as f32 * TAU).sin_cos();
            m.p.push(Vec3::new(r * cos, y, r * sin));
        }
    }
    let n = u32::try_from(rings.len()).unwrap();
    let (a, b) = (n * segments, n * segments + 1);
    m.p.extend([Vec3::new(0.0, first.1, 0.0), Vec3::new(0.0, last.1, 0.0)]);
    for s in 0..segments {
        let q = (s + 1) % segments;
        m.t.push([a, s, q]);
        m.t.push([b, (n - 1) * segments + q, (n - 1) * segments + s]);
        for r in 0..n - 1 {
            m.quad(r * segments + s, (r + 1) * segments + s, (r + 1) * segments + q, r * segments + q);
        }
    }
    m
}

/// An open cup, wider at the rim (radius `r`) than at the foot, with walls `wall` thick. (A straight one is
/// covered by a cylinder primitive, never cut into pieces.)
fn cup(r: f32, h: f32, wall: f32, segments: u32) -> Mesh {
    let foot = r * 0.65;
    lathe(&[(0.0, 0.0), (foot, 0.0), (r, h), (r - wall, h), (foot - wall, wall), (0.0, wall)], segments)
}

/// A square seat on four legs that stand apart at the floor. (With straight legs a box primitive
/// covers it, never cut into pieces.)
fn stool(side: f32, height: f32, leg: f32) -> Mesh {
    let (s, top) = (side * 0.5, height * 0.88);
    let mut m = block(Vec3::new(-s, top, -s), Vec3::new(s, height, s));
    for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let c = Vec3::new(x, 0.0, z) * (s - leg);
        // The leg ends inside the seat.
        m = m.with(&block(c - Vec3::new(leg, 0.0, leg) * 0.5, c + Vec3::new(leg * 0.5, height * 0.94, leg * 0.5)));
    }
    m.map(|p| Vec3::new(p.x, 0.0, p.z) * (1.0 + 0.6 * (1.0 - p.y / height)) + Vec3::Y * p.y)
}

/// Two posts and a half ring over them.
fn arch(inner: f32, outer: f32, post: f32, depth: f32, segments: u32) -> Mesh {
    let d = depth * 0.5;
    let ring = |i: Vec3, o: Vec3| [i - Vec3::Z * d, o - Vec3::Z * d, o + Vec3::Z * d, i + Vec3::Z * d];
    let mut rings = vec![ring(Vec3::X * inner, Vec3::X * outer)];
    for s in 0..=segments {
        let (sin, cos) = (s as f32 / segments as f32 * PI).sin_cos();
        let dir = Vec3::new(cos, sin, 0.0);
        rings.push(ring(Vec3::Y * post + dir * inner, Vec3::Y * post + dir * outer));
    }
    rings.push(ring(-Vec3::X * inner, -Vec3::X * outer));
    bar(&rings)
}

/// A spine with `teeth` long teeth: more pieces than a body may have.
fn comb(teeth: u32) -> Mesh {
    let mut m = block(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.1, 0.1));
    for i in 0..teeth {
        let x = (i as f32 + 0.25) / teeth as f32;
        m = m.with(&block(Vec3::new(x, 0.05, 0.02), Vec3::new(x + 0.5 / teeth as f32, 0.8, 0.08)));
    }
    m
}

/// A closed ring along X with a round section.
fn ring(major: f32, minor: f32, segments: u32, sides: u32) -> Mesh {
    let mut m = Mesh::default();
    for s in 0..segments {
        let (sin, cos) = (s as f32 / segments as f32 * TAU).sin_cos();
        for k in 0..sides {
            let (ks, kc) = (k as f32 / sides as f32 * TAU).sin_cos();
            m.p.push(Vec3::new(cos, sin, 0.0) * (major + minor * kc) + Vec3::Z * minor * ks);
        }
    }
    for s in 0..segments {
        for k in 0..sides {
            let (q, l) = ((s + 1) % segments, (k + 1) % sides);
            m.quad(s * sides + k, q * sides + k, q * sides + l, s * sides + l);
        }
    }
    m
}

/// The pieces of a body as triangles. Distances are worked out here: parry's projection on a convex
/// polyhedron (GJK) is off by up to a tenth of the size of a thing a few centimeters across.
struct Pieces(Vec<Vec<Triangle>>);

impl Pieces {
    fn of(body: &BodyShape) -> Self {
        let shape = body.shared(Vec3::ONE).unwrap();
        let parts = shape.as_compound().map_or_else(|| vec![(Pose::IDENTITY, shape.clone())], |c| c.shapes().to_vec());
        Self(parts.iter().map(|(pose, s)| Self::triangles(pose, s)).collect())
    }

    fn triangles(pose: &Pose, shape: &SharedShape) -> Vec<Triangle> {
        let (p, t) = match (shape.as_convex_polyhedron(), shape.as_cuboid()) {
            (Some(hull), _) => hull.to_trimesh(),
            (_, Some(cuboid)) => cuboid.to_trimesh(),
            _ => panic!("a piece is a hull or a thin box"),
        };
        t.iter().map(|t| { let [a, b, c] = t.map(|i| *pose * p[i as usize]); Triangle::new(a, b, c) }).collect()
    }

    /// Distance of `q` to the nearest piece, 0 inside one.
    fn distance(&self, q: Vec3) -> f32 {
        let to_piece = |piece: &Vec<Triangle>| {
            // A sliver's normal can be off, so a plane may only say "inside".
            let beyond = |t: &Triangle| t.normal().is_some_and(|n| n.dot(q - t.a) > 0.0);
            if !piece.iter().any(beyond) || winding(piece.iter().map(|t| [t.a, t.b, t.c]), q) > TAU {
                return 0.0;
            }
            piece.iter().map(|t| t.distance_to_local_point(q, true)).fold(f32::MAX, f32::min)
        };
        self.0.iter().map(to_piece).fold(f32::MAX, f32::min)
    }

    /// `body.cook` as it was: resolution 64, the hulls of every fourth voxel, and the first eight of up to
    /// sixteen pieces.
    fn before(mesh: &Mesh) -> Self {
        let params = VHACDParameters { max_convex_hulls: 8, resolution: 64, ..VHACDParameters::default() };
        let hulls = VHACD::decompose(&params, &mesh.p, &mesh.t, false).compute_convex_hulls(4);
        let hulls = hulls.iter().take(8).filter_map(|(p, _)| SharedShape::convex_hull(p));
        Self(hulls.map(|s| Self::triangles(&Pose::IDENTITY, &s)).collect())
    }

    /// The farthest a surface point of `mesh` lies outside every piece, as a share of its size.
    fn uncovered(&self, mesh: &Mesh) -> f32 {
        let size = mesh.size();
        mesh.surface(size / 20.0).iter().map(|q| self.distance(*q)).fold(0.0, f32::max) / size
    }

    /// The farthest a corner of a piece stands outside the mesh, as a share of its size.
    fn swollen(&self, mesh: &Mesh) -> f32 {
        let tri = SharedShape::new(TriMesh::new(mesh.p.clone(), mesh.t.clone()).unwrap());
        let corners = self.0.iter().flatten().flat_map(|t| [t.a, t.b, t.c]);
        corners
            .map(|q| (q, tri.distance_to_point(&Pose::IDENTITY, q, false)))
            .fold(0.0f32, |far, (q, d)| if d > far && !mesh.contains(q) { d } else { far })
            / mesh.size()
    }

    /// The share of the room in the mesh's bounds, outside the mesh, that the pieces leave open.
    fn open(&self, mesh: &Mesh) -> f32 {
        let (lo, hi) = mesh.bounds();
        let n = 10;
        let (mut room, mut open) = (0u32, 0u32);
        for i in 0..n * n * n {
            let cell = Vec3::new((i % n) as f32, (i / n % n) as f32, (i / n / n) as f32) + 0.5;
            let q = lo + (hi - lo) * cell / n as f32;
            if !mesh.contains(q) {
                room += 1;
                open += u32::from(self.distance(q) > 0.0);
            }
        }
        open as f32 / room.max(1) as f32
    }
}

fn tilted(mesh: Mesh) -> Mesh {
    let turn = Quat::from_euler(EulerRot::XYZ, 0.5, 0.3, 0.7);
    mesh.map(|p| turn * p)
}

fn fitted(mesh: &Mesh) -> BodyShape {
    let body = fit_render(&mesh.p, &mesh.t, &FitSettings::default()).unwrap();
    assert_eq!(body.source, BodySource::Decomposition, "{:?}", body.parts);
    body
}

/// Every check of a thing's pieces. At each point of `hollow`, in its opening, at least `room` of the
/// distance to the thing itself has to stay free.
fn check(name: &str, mesh: &Mesh, hollow: &[Vec3], room: f32) {
    let body = fitted(mesh);
    let settings = FitSettings::default();
    assert!((2..=settings.max_hulls as usize).contains(&body.parts.len()), "{name}: {} pieces", body.parts.len());
    assert!(body.parts.iter().all(|p| p.hull_vertices() <= settings.max_hull_vertices as usize));
    let pieces = Pieces::of(&body);
    let (uncovered, swollen) = (pieces.uncovered(mesh), pieces.swollen(mesh));
    println!("{name}: {} pieces, uncovered {uncovered:.4}, standing out {swollen:.4}", body.parts.len());
    assert!(uncovered <= WITHIN, "{name}: part of it is missing, {uncovered} of its size from every piece");
    assert!(swollen <= WITHIN, "{name}: a piece stands {swollen} of its size out of it");
    for at in hollow {
        let (free, real) = (pieces.distance(*at), mesh.distance(*at));
        println!("  hollow at {at}: free {free:.3} of {real:.3} m");
        assert!(free >= real * room, "{name}: only {free} of {real} m is free around {at}");
    }
    assert_eq!(body.to_bytes(), fitted(mesh).to_bytes(), "{name}: two cooks differ");
}

/// Eight pieces round a cup's wall cut its corners: a good part of the hollow stays free, not all.
#[test]
fn a_cup_is_whole_and_open() {
    let mesh = cup(0.05, 0.1, 0.008, 24);
    check("cup", &mesh, &[0.03, 0.05, 0.07, 0.095].map(|y| Vec3::Y * y), 0.3);
    check("tilted cup", &tilted(mesh), &[], 0.0);
}

#[test]
fn a_stool_is_whole_and_open() {
    let mesh = stool(0.4, 0.45, 0.04);
    check("stool", &mesh, &[0.1, 0.3].map(|y| Vec3::Y * y), 0.85);
    check("tilted stool", &tilted(mesh), &[], 0.0);
}

#[test]
fn an_arch_is_whole_and_open() {
    let mesh = arch(0.4, 0.6, 0.1, 0.2, 16);
    check("arch", &mesh, &[0.1, 0.3].map(|y| Vec3::Y * y), 0.85);
    check("tilted arch", &tilted(mesh), &[], 0.0);
}

/// More arms than pieces: some share one, none is lost.
#[test]
fn a_thing_with_more_arms_than_pieces_is_whole() {
    check("comb", &comb(14), &[], 0.0);
    check("tilted comb", &tilted(comb(14)), &[], 0.0);
}

/// The limit is kept by cutting less, never by leaving pieces out.
#[test]
fn any_limit_on_the_pieces_keeps_the_thing_whole() {
    let mesh = tilted(comb(10));
    for max_hulls in [1, 3, 4, 7, 8, 12, 16] {
        let body = fit_render(&mesh.p, &mesh.t, &FitSettings { max_hulls, ..FitSettings::default() }).unwrap();
        let uncovered = Pieces::of(&body).uncovered(&mesh);
        assert!(body.parts.len() <= max_hulls as usize, "{} pieces of {max_hulls}", body.parts.len());
        assert!(uncovered <= WITHIN, "limit {max_hulls}: {uncovered} of the comb's size is missing");
    }
}

/// Made-up things of the kinds that get pieces, `count` of them, 0.08 to 1.6 m and 88 to some 10 000
/// triangles: each as cooked, and the same surface in few triangles, to measure against.
fn assortment(count: u32) -> Vec<(Mesh, Mesh)> {
    let mut seed = 7u32;
    let mut roll = move |lo: f32, hi: f32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        lo + (hi - lo) * (seed >> 8) as f32 / (1 << 24) as f32
    };
    (0..count)
        .map(|i| {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let segments = roll(10.0, 40.0) as u32;
            let mesh = match i % 6 {
                0 => cup(0.5, roll(0.7, 1.2), roll(0.05, 0.12), segments),
                1 => cup(0.5, 0.9, 0.08, segments).with(&ring(0.25, 0.04, segments, 8).map(|p| p + Vec3::new(0.52, 0.5, 0.0))),
                2 => cup(0.5, roll(0.3, 0.4), 0.05, segments),
                3 => stool(0.8, 1.0, roll(0.06, 0.14)),
                4 => arch(0.35, 0.5, roll(0.0, 0.2), roll(0.1, 0.3), segments),
                _ => comb(3 + i % 11),
            };
            let cuts = if mesh.t.len() < 200 { i % 4 } else { i % 3 };
            let size = roll(0.08, 1.6);
            // Half stand along their model's axes, as most models do.
            let turn = if i % 12 < 6 { Quat::IDENTITY } else { Quat::from_euler(EulerRot::XYZ, roll(0.0, 3.0), roll(0.0, 3.0), roll(0.0, 3.0)) };
            let few = mesh.map(|p| turn * p * size);
            ((0..cuts).fold(few.clone(), |m, _| m.subdivided()), few)
        })
        .collect()
}

#[test]
#[ignore = "measurement: seconds and distances of 100 made-up things, before and now"]
fn measure_pieces() {
    let set = assortment(100);
    let triangles: Vec<usize> = set.iter().map(|(m, _)| m.t.len()).collect();
    println!("{} things, {} to {} triangles", set.len(), triangles.iter().min().unwrap(), triangles.iter().max().unwrap());
    let measure = |name: &str, cut: &dyn Fn(&Mesh) -> Pieces| {
        let start = Instant::now();
        let pieces: Vec<Pieces> = set.iter().map(|(m, _)| cut(m)).collect();
        let seconds = start.elapsed().as_secs_f32();
        let (mut far, mut out, mut open, mut lost, mut mean) = (0.0f32, 0.0f32, 0.0, 0, 0.0);
        for (p, (_, m)) in pieces.iter().zip(&set) {
            let uncovered = p.uncovered(m);
            lost += u32::from(uncovered > WITHIN);
            far = far.max(uncovered);
            mean += uncovered / set.len() as f32;
            out = out.max(p.swollen(m));
            open += p.open(m) / set.len() as f32;
        }
        println!("{name}: {seconds:.2} s, uncovered at worst {far:.4}, mean {mean:.4} ({lost} things over {WITHIN}), standing out {out:.4}, room left open {open:.3}");
    };
    measure("before (64, first 8 of 16)", &Pieces::before);
    measure("now", &|m| Pieces::of(&fit_render(&m.p, &m.t, &FitSettings::default()).unwrap()));
}
