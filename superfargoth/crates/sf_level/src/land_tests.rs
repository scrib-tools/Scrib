#![allow(clippy::float_cmp, clippy::many_single_char_names)] // exact heights, short maths

use glam::{DVec2, Vec3};

use crate::{Level, MeshData};

fn level(land: &str) -> Result<Level, crate::LevelError> {
    Level::parse(&format!("(name: \"wet\", cameras: [(name: \"c\", eye: (0.0, 2.0, 5.0), target: (0.0, 0.0, 0.0))], land: (size: (60, 40), height: 3, cell: 0.5, {land}))"))
}

const SHAPED: &str = "shapes: [
        Hollow(at: (-15, 0), radius: 8, floor: -2, bank: 0.5),
        Course(points: [(at: (-15, 0), bed: 0, half: 2), (at: (25, 0), bed: -1, half: 3)], bank: 0.5),
        Mound(at: (10, 0), radius: 2, top: 1, bank: 1),
    ], rocks: [(at: (20, 1), up: 0.8, half: (1.2, 0.7), yaw: 30)]";

/// Height of the triangles over (x, z).
fn over(mesh: &MeshData, p: DVec2) -> Option<f32> {
    let at = p.as_vec2();
    mesh.triangles()
        .iter()
        .filter_map(|t| {
            let [a, b, c] = t.map(|i| Vec3::from(mesh.positions[i as usize]));
            let flat = |v: Vec3| glam::Vec2::new(v.x, v.z);
            let (u, v, q) = (flat(b) - flat(a), flat(c) - flat(a), at - flat(a));
            let area = u.perp_dot(v);
            let (s, t) = (q.perp_dot(v) / area, u.perp_dot(q) / area);
            (area.abs() > 1e-9 && s >= -1e-4 && t >= -1e-4 && s + t <= 1.0 + 1e-4).then_some(a.y + s * (b.y - a.y) + t * (c.y - a.y))
        })
        .reduce(f32::max)
}

#[test]
fn shapes_change_the_land_in_order() {
    let land = level(SHAPED).expect("parses").land.expect("land");
    let at = |x: f64, z: f64| land.ground(DVec2::new(x, z)).expect("on the land");
    assert_eq!(at(-15.0, 0.0), -2.0, "the hollow's floor, under the course's bed");
    assert!((at(5.0, 0.0) + 0.5).abs() < 1e-9, "half-way down the course");
    assert_eq!(at(10.0, 0.0), 1.0, "the mound stands in the course");
    assert_eq!(at(0.0, 18.0), 3.0, "the plain is untouched");
    assert!(at(20.0, 1.0) > -0.875 + 0.6, "the rock stands on the bed: {}", at(20.0, 1.0));
    assert_eq!(land.ground(DVec2::new(31.0, 0.0)), None, "no ground beyond the plain");
}

/// The drawn ground and rock are the function the water is solved on.
#[test]
fn the_meshes_are_the_ground() {
    let land = level(&format!("{SHAPED}, rough: (0.1, 3)")).expect("parses").land.expect("land");
    let (ground, rock) = (land.mesh(), land.rock_mesh(&land.rocks[0]));
    for mesh in [&ground, &rock] {
        for t in mesh.triangles() {
            let [a, b, c] = t.map(|i| Vec3::from(mesh.positions[i as usize]));
            let normal = (b - a).cross(c - a);
            assert!(normal.y >= -1e-6 && normal.dot(Vec3::from(mesh.normals[t[0] as usize])) > -1e-6, "faces up and out");
        }
    }
    for (x, z) in (-58_i8..58).step_by(5).flat_map(|x| (-38_i8..38).step_by(7).map(move |z| (f64::from(x) * 0.5 + 0.13, f64::from(z) * 0.5 + 0.21))) {
        let p = DVec2::new(x, z);
        let (drawn, real) = (over(&ground, p).expect("covered"), land.height(p));
        assert!((f64::from(drawn) - real).abs() < 0.06, "{p}: drawn {drawn}, ground {real}");
    }
    for k in -4_i8..=4 {
        let p = land.rocks[0].at + DVec2::new(f64::from(k) * 0.15, 0.05);
        let (drawn, real) = (over(&rock, p).expect("over the rock"), land.ground(p).expect("on the land"));
        assert!((f64::from(drawn) - real).abs() < 0.1, "{p}: drawn {drawn}, rock {real}");
    }
}

#[test]
fn a_broken_land_is_refused() {
    assert!(level("shapes: []").is_ok(), "a plain is enough");
    for bad in [
        "shapes: [Course(points: [(at: (0, 0), bed: 0, half: 2)], bank: 0.5)]",
        "shapes: [Hollow(at: (0, 0), radius: 0, floor: 0, bank: 1)]",
        "rocks: [(at: (0, 0), up: -1, half: (1, 1))]",
        "water: (springs: [], drains: [(at: (0, 0), radius: 2)])",
        "water: (springs: [(at: (90, 0), radius: 2, discharge: 1)], drains: [(at: (0, 0), radius: 2)])",
    ] {
        assert!(level(bad).is_err(), "{bad}");
    }
}

#[test]
fn the_land_names_a_layer_for_each_region() {
    use crate::LandDraw;
    let text = "(name: \"layers\", cameras: [(name: \"c\", eye: (0, 2, 5), target: (0, 0, 0))], land_draw: Terrain, land: (size: (60, 40), height: 3, cell: 0.5, ground_layer: \"ex_grass\", rock_layer: \"ex_rock\", shapes: [
        Hollow(at: (-15, 0), radius: 8, floor: -2, bank: 0.5, layer: \"ex_mud\"),
        Course(points: [(at: (-15, 0), bed: 0, half: 2), (at: (25, 0), bed: -1, half: 3)], bank: 0.5, layer: \"ex_sand\"),
        Mound(at: (10, 0), radius: 2, top: 1, bank: 1, layer: \"ex_gravel\"),
    ], rocks: [(at: (20, 1), up: 0.8, half: (1.2, 0.7), yaw: 30)]))";
    let level = Level::parse(text).expect("parses");
    assert_eq!(level.land_draw, LandDraw::Terrain);
    let land = level.land.expect("land");
    let at = |x: f64, z: f64| land.layer_name(DVec2::new(x, z));
    assert_eq!(at(0.0, 18.0), Some("ex_grass"), "the untouched plain");
    assert_eq!(at(-15.0, 0.0), Some("ex_mud"), "the hollow");
    assert_eq!(at(5.0, 0.0), Some("ex_sand"), "the course");
    assert_eq!(at(10.0, 0.0), Some("ex_gravel"), "the mound");
    assert_eq!(at(20.0, 1.0), Some("ex_rock"), "the rock");
    assert_eq!(at(31.0, 0.0), None, "beyond the plain");
    // Without a rock layer the rock draws the layer of the ground under it.
    let no_rock = text.replace(", rock_layer: \"ex_rock\"", "");
    let bare = Level::parse(&no_rock).expect("parses").land.expect("land");
    assert_eq!(bare.layer_name(DVec2::new(20.0, 1.0)), Some("ex_sand"), "no rock layer: the ground's under the rock");
    // A Mesh level stays the default and needs no layer names.
    let mesh = text.replace("land_draw: Terrain, ", "").replace(", ground_layer: \"ex_grass\", rock_layer: \"ex_rock\"", "");
    let parsed = Level::parse(&mesh).expect("parses");
    assert_eq!(parsed.land_draw, LandDraw::Mesh);
    assert!(parsed.land.expect("land").ground_layer.is_none());
    // Terrain needs a named ground layer and a land; empty names are refused.
    assert!(Level::parse(&text.replace("ground_layer: \"ex_grass\", ", "")).is_err(), "Terrain without a ground layer");
    assert!(Level::parse(&text.replace("ex_grass", " ")).is_err(), "empty ground layer");
    assert!(Level::parse(&text.replace("layer: \"ex_sand\"", "layer: \"\"")).is_err(), "empty shape layer");
    assert!(Level::parse("(name: \"dry\", cameras: [(name: \"c\", eye: (0, 2, 5), target: (0, 0, 0))], objects: [(shape: Ground(size: (4, 4)))], land_draw: Terrain)").is_err(), "Terrain without a land");
}
