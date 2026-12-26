//! Which parts of a model are cloth, and their meshes, on made-up names and shapes.
#![allow(clippy::many_single_char_names, clippy::cast_precision_loss)] // made-up shapes of a few corners

use std::collections::HashMap;

use glam::Vec3;
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};

use crate::{BendSettings, ClothKind, ClothMesh, ClothPart, Edge, Geometry, Held, PartsLibrary, register_kinds, sheets};

const SMALLEST: f32 = 0.1;

fn rules(library: &mut PartsLibrary, text: &str) -> Vec<String> {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let source = db.add_source("made_up", &[]);
    let applied = apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap();
    assert!(applied.errors.is_empty(), "{:?}", applied.errors);
    library.refill(&db)
}

fn rule(id: &str, value: &str) -> String {
    format!("define(kind: \"sf.cloth.parts\", id: \"{id}\", value: ({value})),")
}

#[test]
fn names_choose_the_rule_and_the_part() {
    let mut library = PartsLibrary::default();
    let text = [
        rule("pennons", r#"models: (words: ["Pennon"]), parts: [(materials: (words: ["weave"]), cloth: "a"), (materials: (starts: ["rag_"]), cloth: "b")]"#),
        rule("stone", r#"models: (starts: ["zz_pennon_stone"]), parts: [], order: -1"#),
        rule("whole", r#"models: (words: ["drape", "pennon"]), parts: [(cloth: "c")], order: 1"#),
    ]
    .concat();
    assert_eq!(rules(&mut library, &format!("[{text}]")), Vec::<String>::new());
    let kind = |model: &str, name: &str, texture: Option<&str>| Some(library.of(model)?.part(name, texture)?.cloth.as_str().to_owned());
    assert_eq!(kind("x/ZZ_Pennon_02.sfm", "weave", None).as_deref(), Some("a"));
    assert_eq!(kind("zz_pennon_02.sfm", "m1", Some("tex\\Rag_Red.dds")).as_deref(), Some("b"));
    assert_eq!(kind("zz_pennon_02.sfm", "pole", Some("tex/wood_weaver.dds")), None, "whole words; and the first rule alone counts");
    assert_eq!(kind("zz_drape.sfm", "anything", None).as_deref(), Some("c"));
    assert_eq!(kind("zz_pennon_stone_1.sfm", "weave", None), None, "a rule that says it has none");
    assert_eq!(kind("zz_pennons.sfm", "weave", None), None);
    assert_eq!(kind("zz/pennon/barrel.sfm", "weave", None), None, "the folder does not count");
}

#[test]
fn a_bad_rule_says_why_and_the_last_good_one_stays() {
    let mut library = PartsLibrary::default();
    let good = rule("r", r#"models: (words: ["drape"]), parts: [(cloth: "c")]"#);
    assert!(rules(&mut library, &format!("[{good}]")).is_empty());
    for (bad, says) in [
        ("models: (), parts: []", "fits nothing"),
        (r#"models: (words: ["a_b"]), parts: []"#, "several words"),
        (r#"models: (words: ["a"]), parts: [(cloth: "c", front: (0, 0, 0))]"#, "no direction"),
    ] {
        let refused = rules(&mut library, &format!("[{}]", rule("r", bad)));
        assert!(refused.len() == 1 && refused[0].contains(says) && refused[0].contains("last good"), "{refused:?}");
        assert!(library.of("drape.x").is_some());
    }
    assert!(rules(&mut library, "[]").is_empty());
    assert!(library.is_empty(), "one the records no longer hold is gone");
}

/// Two triangles from `corner` (its upper left seen from +Z), as a model has them: a vertex per corner, uv, colour.
fn quad(corner: [f32; 3], (w, h): (f32, f32), behind: bool) -> Geometry {
    let [x, y, z] = corner;
    let side = if behind { -1.0 } else { 1.0 };
    Geometry {
        positions: vec![[x, y, z], [x + w, y, z], [x + w, y - h, z], [x, y - h, z]],
        normals: vec![[0.0, 0.0, side]; 4],
        uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        colors: vec![[side.max(0.0), 0.0, 0.0, 1.0]; 4],
        indices: if behind { vec![0, 1, 2, 0, 2, 3] } else { vec![0, 2, 1, 0, 3, 2] },
    }
}

fn with(mut to: Geometry, more: Geometry) -> Geometry {
    let from = u32::try_from(to.positions.len()).unwrap();
    to.positions.extend(more.positions);
    to.normals.extend(more.normals);
    to.uvs.extend(more.uvs);
    to.colors.extend(more.colors);
    to.indices.extend(more.indices.iter().map(|i| i + from));
    to
}

fn kind(edge: Edge) -> ClothKind {
    ClothKind {
        size_m: None,
        held: Held { edges: vec![edge], points: Vec::new() },
        weight_kg_m2: 0.2,
        stiffness: 0.1,
        air_grip: 0.5,
        flutter_deg: 30.0,
        billow: 0.0,
        light_through: 0.0,
        gaps: 0.0,
        glow: 0.0,
        glow_deg: 30.0,
        sheen: 0.0,
        sheen_roughness: 0.5,
        sheen_tint: 0.0,
        touch: false,
        wind_height_m: 3.0,
    }
}

fn part(front: Option<(f32, f32, f32)>) -> ClothPart {
    ClothPart { materials: None, cloth: RecordId::new("c"), top: (0.0, 1.0, 0.0), front }
}

fn area(mesh: &Geometry) -> f32 {
    mesh.middle().unwrap().1
}

/// Edges that belong to one triangle only, by place: the outline, and any gap.
fn open_edges(mesh: &Geometry) -> f32 {
    let mut edges: HashMap<[[u32; 3]; 2], u32> = HashMap::new();
    for t in mesh.indices.as_chunks::<3>().0 {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let mut key = [a, b].map(|i| mesh.positions[i as usize].map(|x| (x + 0.0).to_bits()));
            key.sort_unstable();
            *edges.entry(key).or_default() += 1;
        }
    }
    edges.iter().filter(|(_, n)| **n == 1).map(|([a, b], _)| Vec3::from(a.map(f32::from_bits)).distance(Vec3::from(b.map(f32::from_bits)))).sum()
}

#[test]
fn a_quad_drawn_from_both_sides_is_one_fine_sheet() {
    let both = with(quad([0.5, 3.0, 0.2], (1.0, 2.0), false), quad([0.5, 3.0, 0.2], (1.0, 2.0), true));
    let settings = BendSettings::default();
    for front in [1.0_f32, -1.0] {
        let found = sheets(&both, &part(Some((0.0, 0.0, front))), &kind(Edge::Top), None, SMALLEST, &settings).unwrap();
        let [sheet] = &found[..] else { panic!("{} pieces", found.len()) };
        assert!((sheet.fit.size.0 - 1.0).abs() < 1e-3 && (sheet.fit.size.1 - 2.0).abs() < 1e-3, "{:?}", sheet.fit);
        assert!((area(&sheet.mesh) - 2.0).abs() < 1e-3, "one side only: {}", area(&sheet.mesh));
        assert!((open_edges(&sheet.mesh) - 6.0).abs() < 1e-3, "no gap: {}", open_edges(&sheet.mesh));
        // The copy that looks to the front, turned nowhere: its colour and its normals.
        assert!(sheet.mesh.colors.iter().all(|c| (c[0] - front.max(0.0)).abs() < 1e-6));
        assert!(sheet.mesh.normals.iter().all(|n| (n[2] - front).abs() < 1e-4));
        for t in sheet.mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| Vec3::from(sheet.mesh.positions[i as usize]));
            assert!((b - a).cross(c - a).z * front > 0.0, "counter-clockwise from the front");
        }
        for ((p, uv), cloth) in sheet.mesh.positions.iter().zip(&sheet.mesh.uvs).zip(&sheet.cloth) {
            assert!((uv[0] - (p[0] - 0.5)).abs() < 1e-4 && (uv[1] - (3.0 - p[1]) / 2.0).abs() < 1e-4, "the texture stays where it was");
            let u = if front > 0.0 { p[0] - 0.5 } else { 1.5 - p[0] };
            assert!((cloth[0] - u).abs() < 1e-3 && (cloth[1] - (3.0 - p[1]) / 2.0).abs() < 1e-3 && cloth[2].abs() < 1e-3, "{cloth:?}");
        }
        // As fine as the made mesh of that size, give or take a halving.
        let made = ClothMesh::new(&ClothKind { size_m: Some((1.0, 2.0)), ..kind(Edge::Top) }, &settings).unwrap();
        let (many, made) = (sheet.mesh.positions.len(), made.positions.len());
        assert!(many * 4 > made && many < made * 5, "{many} vertices, the made one has {made}");
    }
}

#[test]
fn a_seam_does_not_part_it_and_stays_shut() {
    // Two quads side by side, no vertex shared, one place a rounding error off.
    let mut seam = with(quad([0.0, 1.0, 0.0], (1.0, 1.0), false), quad([1.0, 1.0, 0.0], (0.3, 1.0), false));
    seam.positions[4][0] += 3e-5;
    let found = sheets(&seam, &part(None), &kind(Edge::Top), None, SMALLEST, &BendSettings::default()).unwrap();
    assert_eq!(found.len(), 1);
    assert!((open_edges(&found[0].mesh) - 4.6).abs() < 1e-2, "{}", open_edges(&found[0].mesh));
}

#[test]
fn separate_flags_hang_apart_each_with_its_held_side_at_the_rest() {
    let two = with(quad([0.1, 3.0, 0.0], (1.5, 1.0), false), quad([-1.6, 3.0, 0.0], (1.5, 1.0), false));
    let pole = Some(Vec3::ZERO);
    for (edge, held_u) in [(Edge::Left, 0.0), (Edge::Right, 1.0)] {
        let found = sheets(&two, &part(None), &kind(edge), pole, SMALLEST, &BendSettings::default()).unwrap();
        assert_eq!(found.len(), 2);
        for sheet in found {
            let at_pole = sheet.mesh.positions.iter().zip(&sheet.cloth).filter(|(p, _)| p[0].abs() < 0.11);
            assert!(at_pole.clone().count() > 1 && at_pole.clone().all(|(_, c)| (c[0] - held_u).abs() < 1e-3), "{edge:?}");
        }
    }
    let found = sheets(&two, &part(Some((0.0, 0.0, 1.0))), &kind(Edge::Left), pole, SMALLEST, &BendSettings::default()).unwrap();
    assert!(found.iter().all(|s| s.fit.normal.z > 0.99), "a front given is taken as it is");
}

/// A box, as a pole or a beam is modelled.
fn solid((w, h, d): (f32, f32, f32)) -> Geometry {
    let corner = |i: u32| [w * (i & 1) as f32, h * (i >> 1 & 1) as f32, d * (i >> 2) as f32];
    let faces = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    Geometry { positions: (0..8).map(corner).collect(), indices: faces.iter().flat_map(|[a, b, c, d]| [*a, *b, *c, *a, *c, *d]).collect(), ..Geometry::default() }
}

#[test]
fn what_is_no_sheet_refuses_the_whole_part() {
    let settings = BendSettings::default();
    let ask = |g: &Geometry| sheets(g, &part(None), &kind(Edge::Top), None, SMALLEST, &settings);
    let flag = quad([0.0, 3.0, 0.0], (1.5, 1.0), false);
    assert!(ask(&flag).is_ok());
    assert!(ask(&solid((0.2, 3.0, 0.2))).is_err(), "a pole");
    assert!(ask(&with(flag.clone(), quad([5.0, 3.0, 0.0], (0.05, 1.0), false))).is_err(), "one piece too small");
    assert!(ask(&Geometry::default()).is_err());
    // Lying flat it has no top until the rule gives one.
    let mut level = flag;
    level.positions.iter_mut().for_each(|p| p.swap(1, 2));
    assert!(ask(&level).is_err());
    assert!(sheets(&level, &ClothPart { top: (0.0, 0.0, 1.0), ..part(None) }, &kind(Edge::Top), None, SMALLEST, &settings).is_ok());
}
