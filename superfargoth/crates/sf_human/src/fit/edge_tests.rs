//! Where a garment ends.

use std::sync::Arc;

use glam::Vec3;

use super::bind::vectors;
use super::surface::{Surface, open_edges};
use super::tests::{dressed, finer, people};
use super::*;
use crate::{HumanModel, HumanShape, evaluate, sample};

/// Of the points on the open edges, how far the farthest is off the skin; and of all points.
fn off(points: &[Vec3], triangles: &[[u32; 3]], body: &Surface<'_>) -> (f32, f32) {
    let height = |p: Vec3| body.closest(p, f32::MAX).unwrap().distance;
    let edge = open_edges(triangles).iter().flatten().map(|&p| height(points[p as usize])).fold(0.0, f32::max);
    (edge, points.iter().map(|&p| height(p)).fold(0.0, f32::max))
}

/// How long the open edges are, and how long after five rounds of taking the middle of the neighbours: 1 is a smooth line.
fn jagged(points: &[Vec3], triangles: &[[u32; 3]]) -> f32 {
    let open = open_edges(triangles);
    let length = |p: &[Vec3]| open.iter().map(|&[a, b]| p[a as usize].distance(p[b as usize])).sum::<f32>();
    let mut smooth = points.to_vec();
    for _ in 0..5 {
        let mut sums = vec![(Vec3::ZERO, 0.0_f32); points.len()];
        for &[a, b] in &open {
            for (a, b) in [(a, b), (b, a)] {
                sums[a as usize].0 += smooth[b as usize];
                sums[a as usize].1 += 1.0;
            }
        }
        for (p, (sum, n)) in smooth.iter_mut().zip(sums) {
            if n > 0.0 {
                *p = p.lerp(sum / n, 0.5);
            }
        }
    }
    length(points) / length(&smooth)
}

/// Cloth over the open edge of what is worn under it, a shirt over a waistband and over hair, on skin as fine as a real model's:
/// it steps down beside that edge and stands off nowhere.
#[test]
fn cloth_lies_still_beside_the_edge_of_what_is_under_it() {
    let model = finer(sample::made_up(), 3);
    for (names, thick) in [(&["shirt", "trousers", "long_hair"][..], 0.018 + 0.012), (&["cuirass", "shirt", "trousers"], 0.030 + 0.012 + 0.010)] {
        let (bound, settings) = dressed(&model, &model, names);
        for (who, shape) in people() {
            let person = evaluate(&model, &shape);
            let worn = wear(&model, &person, &bound, &settings).unwrap();
            let (positions, normals) = vectors(&person);
            for g in &worn.garments {
                let body = Surface::new(&positions, &normals, &g.bound.body).unwrap();
                let far = g.positions.iter().map(|&p| body.closest(p.into(), f32::MAX).unwrap().distance).fold(0.0, f32::max);
                println!("{names:?} {who}: {} {far:.4}", g.bound.garment.name);
                assert!(far < thick + settings.keep, "{names:?} on {who}: {} stands {far} m off the skin", g.bound.garment.name);
            }
        }
    }
}

/// A border that runs aslant through triangles of some 3 cm: the edge follows it with less of their steps, on the skin plus the thickness.
#[test]
fn a_garment_ends_in_a_clean_line() {
    let mut model = finer(sample::made_up(), 3);
    let template = evaluate(&model, &HumanShape::default());
    let (positions, normals) = vectors(&template);
    // How far over the border, m.
    let over = |p: Vec3| (p - Vec3::new(0.0, 1.15, 0.0)).dot(Vec3::new(0.3, 1.0, 0.2).normalize());
    let vertices = model.group("torso").iter().copied().filter(|&v| over(positions[v as usize]) > 0.0).collect();
    model.groups.push(crate::VertexGroup { name: "coat".to_owned(), vertices });
    let row = GarmentRow {
        name: "coat".to_owned(),
        model: None,
        layer: 1,
        kind: String::new(),
        flattens: Vec::new(),
        look: SurfaceLook::default(),
        shell: Shell { over: vec!["coat".to_owned()], off: 0.01, between: None, within: Vec::new(), plate: false },
    };
    let garment = shell::shell(&model, &row).unwrap();
    let (point, places) = bind::points(&garment.positions);
    let triangles: Vec<[u32; 3]> = garment.triangles.iter().map(|t| t.map(|v| point[v as usize])).collect();
    let skin: Vec<[u32; 3]> = model.surfaces.iter().flat_map(|s| &s.triangles).map(|t| t.map(|c| model.corners[c as usize].vertex)).collect();
    let body = Surface::new(&positions, &normals, &skin).unwrap();
    let edge: Vec<Vec3> = open_edges(&triangles).iter().flatten().map(|&p| places[p as usize]).filter(|&p| over(p) < 0.06).collect();
    assert!(edge.len() > 40);
    let far = edge.iter().map(|&p| over(p)).fold(f32::MIN, f32::max);
    let off = edge.iter().map(|&p| (body.closest(p, f32::MAX).unwrap().distance - 0.01).abs()).fold(0.0, f32::max);
    let steps = jagged(&places, &triangles);
    let turned = turned_over(&garment);
    println!("edge at {} points up to {far:.4} m from the border, {off:.4} m from skin plus thickness, jagged {steps:.3}, {turned} triangles turned over, longest edge {:.3}", edge.len(), longest(&places, &triangles));
    // Whole triangles: up to 0.030 m and 1.24.
    assert!(off < 0.003 && far < 0.025 && steps < 1.12 && turned == 0);
}

#[test]
#[ignore = "measurement: the edges of the wardrobe on a converted model, target/human/gnm_body.sfhuman"]
fn edges_on_a_converted_model() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/human/gnm_body.sfhuman");
    let Ok(bytes) = std::fs::read(&path) else {
        println!("{} is not there", path.display());
        return;
    };
    let mut model = HumanModel::from_bytes(&bytes).unwrap();
    model.add_parts(&crate::Parts::framework().unwrap());
    for g in &model.groups {
        println!("group {} {}", g.name, g.vertices.len());
    }
    let wardrobe = Wardrobe::framework().unwrap();
    let heavy = HumanShape([("body_000".to_owned(), 1.5)].into());
    for name in ["shirt", "cuirass", "trousers", "boots", "helmet", "hair", "long_hair"] {
        let start = std::time::Instant::now();
        let garment = Arc::new(wardrobe.garment(&model, name).unwrap().unwrap());
        let bound = Arc::new(bind(&model, &garment, &wardrobe.fit).unwrap());
        let took = start.elapsed();
        let template = evaluate(&model, &HumanShape::default());
        let (positions, normals) = vectors(&template);
        let body = Surface::new(&positions, &normals, &bound.body).unwrap();
        let (_, made) = bind::points(&garment.positions);
        println!("{name}: {} points, {} triangles, {} open edges, {took:?}", made.len(), bound.triangles.len(), open_edges(&bound.triangles).len());
        println!("  made   edge, all off the skin {:?} jagged {:.2}", off(&made, &bound.triangles, &body), jagged(&made, &bound.triangles));
        println!("  turned over {}", turned_over(&garment));
        println!("  bound  edge, all off the skin {:?} jagged {:.2}", off(&bound.rest, &bound.triangles, &body), jagged(&bound.rest, &bound.triangles));
        for (who, shape) in [("as made", HumanShape::default()), ("heavy", heavy.clone())] {
            let person = evaluate(&model, &shape);
            let worn = wear(&model, &person, &[Arc::clone(&bound)], &wardrobe.fit).unwrap();
            let (positions, normals) = vectors(&person);
            let body = Surface::new(&positions, &normals, &bound.body).unwrap();
            let mut now = bound.rest.clone();
            for (p, &at) in worn.garments[0].positions.iter().zip(&bound.point) {
                now[at as usize] = (*p).into();
            }
            println!("  {who} edge, all off the skin {:?} jagged {:.2}", off(&now, &bound.triangles, &body), jagged(&now, &bound.triangles));
        }
    }
    for names in [&["shirt", "trousers", "boots", "long_hair"][..], &["trousers", "boots", "long_hair", "helmet"], &["shirt", "cuirass", "trousers", "boots", "hair"]] {
        let bound: Vec<_> = names.iter().map(|n| Arc::new(bind(&model, &Arc::new(wardrobe.garment(&model, n).unwrap().unwrap()), &wardrobe.fit).unwrap())).collect();
        for (who, shape) in [("as made", HumanShape::default()), ("heavy", heavy.clone())] {
            let person = evaluate(&model, &shape);
            let start = std::time::Instant::now();
            let worn = wear(&model, &person, &bound, &wardrobe.fit).unwrap();
            println!("{names:?} {who}, {:?}", start.elapsed());
            let (positions, normals) = vectors(&person);
            for g in &worn.garments {
                let body = Surface::new(&positions, &normals, &g.bound.body).unwrap();
                let mut now = g.bound.rest.clone();
                for (p, &at) in g.positions.iter().zip(&g.bound.point) {
                    now[at as usize] = (*p).into();
                }
                println!("  {:10} edge, all off the skin {:?}, longest edge {:.3}", g.bound.garment.name, off(&now, &g.bound.triangles, &body), longest(&now, &g.bound.triangles));
                let mut far: Vec<(f32, Vec3)> = now.iter().map(|&p| (body.closest(p, f32::MAX).unwrap().distance, p)).collect();
                far.sort_by(|a, b| b.0.total_cmp(&a.0));
                println!("    {:?}, farther than 4 cm: {}", &far[..3], far.iter().filter(|f| f.0 > 0.04).count());
            }
        }
    }
}

/// Triangles that face against their own vertices' normals.
fn turned_over(g: &Garment) -> usize {
    let faces = |t: &&[u32; 3]| {
        let [a, b, c] = t.map(|v| Vec3::from(g.positions[v as usize]));
        (b - a).cross(c - a).dot(t.iter().map(|&v| Vec3::from(g.normals[v as usize])).sum()) <= 0.0
    };
    g.triangles.iter().filter(faces).count()
}

fn longest(points: &[Vec3], triangles: &[[u32; 3]]) -> f32 {
    triangles.iter().flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]).map(|(a, b)| points[a as usize].distance(points[b as usize])).fold(0.0, f32::max)
}
