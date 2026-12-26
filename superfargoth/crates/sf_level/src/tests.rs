use glam::Vec3;

use crate::{HeatPlace, HumanPlace, Level, LevelCover, LevelError, LevelPrints, LevelShore, Material, Shape, WornItem};

const SAMPLE: &str = r#"
(
    name: "sample",
    description: "every shape once",
    cameras: [(name: "overview", eye: (0.0, 10.0, 20.0), target: (0.0, 0.0, 0.0))],
    spawns: [(name: "start", at: (0.0, 0.0, 5.0))],
    objects: [
        (shape: Ground(size: (40.0, 40.0))),
        (name: "box", shape: Box(size: (1.0, 2.0, 3.0)), at: (5.0, 0.0, 0.0), material: Orange),
        (name: "ramp-30", shape: Ramp(width: 3.0, rise: 2.0, angle: 30.0), yaw: 90.0),
        (name: "stairs", shape: Stairs(width: 2.0, steps: 10, rise: 0.18, run: 0.28), at: (-5.0, 0.0, 0.0)),
        (name: "pole", shape: Cylinder(radius: 0.1, height: 3.0), collide: false),
    ],
)
"#;

fn shapes() -> Vec<Shape> {
    let round = [Shape::Rod { radius: 0.02, height: 3.0 }, Shape::Ball { radius: 0.3 }];
    Level::parse(SAMPLE).expect("sample parses").objects.into_iter().map(|o| o.shape).chain(round).collect()
}

#[test]
fn sample_parses_with_defaults() {
    let level = Level::parse(SAMPLE).expect("sample parses");
    assert_eq!(level.objects.len(), 5);
    assert_eq!(level.objects[0].material, Material::Floor);
    assert!(level.objects[0].collide);
    assert!(!level.objects[4].collide);
    assert!((level.objects[2].rotation() * Vec3::NEG_Z - Vec3::NEG_X).length() < 1e-5, "yaw 90 turns -z to -x");
}

#[test]
fn unknown_fields_are_errors() {
    let bad = SAMPLE.replace("description:", "descripton:");
    assert!(matches!(Level::parse(&bad), Err(LevelError::Parse(_))));
}

#[test]
fn validation_lists_every_problem() {
    let text = r#"(
        name: "bad",
        cameras: [],
        objects: [
            (name: "a", shape: Box(size: (1.0, 0.0, 1.0))),
            (name: "a", shape: Ramp(width: 1.0, rise: 1.0, angle: 90.0)),
            (shape: Stairs(width: 1.0, steps: 0, rise: 0.2, run: 0.3)),
        ],
    )"#;
    let Err(LevelError::Invalid { problems, .. }) = Level::parse(text) else { panic!("invalid level accepted") };
    assert_eq!(problems.len(), 5, "{problems:#?}");
}

/// Any word, on whatever can be touched: a static collider, a prop.
#[test]
fn a_surface_is_an_open_word_of_what_can_be_touched() {
    let with = |words: &str| Level::parse(&SAMPLE.replace("material: Orange", &format!("material: Orange, {words}")));
    assert_eq!(with("surface: \"zorpstuff\"").unwrap().objects[1].surface.as_deref(), Some("zorpstuff"));
    assert_eq!(with("").unwrap().objects[1].surface, None);
    for prop in ["dynamic: 3.0", "dynamic: 3.0, collide: false"] {
        assert_eq!(with(&format!("surface: \"goo\", {prop}")).unwrap().objects[1].surface.as_deref(), Some("goo"), "{prop}");
    }
    for bad in ["surface: \" \"", "surface: \"goo\", collide: false"] {
        assert!(matches!(with(bad), Err(LevelError::Invalid { problems, .. }) if problems.len() == 1), "{bad}");
    }
}

#[test]
fn tags_are_open_words_and_none_is_empty() {
    let with = |words: &str| Level::parse(&SAMPLE.replace("material: Orange", &format!("material: Orange{words}")));
    assert_eq!(with(", tags: [\"zorp.stuff\", \"goo\"]").unwrap().objects[1].tags, ["zorp.stuff", "goo"]);
    assert!(with("").unwrap().objects[1].tags.is_empty());
    assert!(matches!(with(", tags: [\" \"]"), Err(LevelError::Invalid { problems, .. }) if problems.len() == 1));
}

#[test]
fn normals_follow_the_winding() {
    for shape in shapes() {
        let mesh = shape.mesh();
        assert_eq!(mesh.positions.len(), mesh.normals.len());
        assert_eq!(mesh.positions.len(), mesh.uvs.len());
        for tri in mesh.triangles() {
            let [p0, p1, p2] = tri.map(|i| Vec3::from_array(mesh.positions[i as usize]));
            let normal = Vec3::from_array(mesh.normals[tri[0] as usize]);
            assert!((normal.length() - 1.0).abs() < 1e-4);
            assert!((p1 - p0).cross(p2 - p0).dot(normal) > 0.0, "{shape:?}: triangle faces inward");
        }
    }
}

#[test]
fn sizes_match_the_parameters() {
    let stairs = Shape::Stairs { width: 2.0, steps: 10, rise: 0.18, run: 0.28 };
    let (lo, hi) = stairs.mesh().bounds();
    assert!((hi.y - 1.8).abs() < 1e-5 && lo.y.abs() < 1e-6);
    assert!(((hi.z - lo.z) - 2.8).abs() < 1e-5);
    // One tread per step: two up-facing triangles each.
    let m = stairs.mesh();
    let up = m.triangles().iter().filter(|t| m.normals[t[0] as usize][1] > 0.99).count();
    assert_eq!(up, 20);

    let ground = Shape::Ground { size: (40.0, 30.0) };
    let (lo, hi) = ground.mesh().bounds();
    assert_eq!((hi.y, hi.x - lo.x, hi.z - lo.z), (0.0, 40.0, 30.0));

    for angle in [10.0_f32, 20.0, 30.0, 40.0] {
        let ramp = Shape::Ramp { width: 3.0, rise: 2.0, angle };
        let m = ramp.mesh();
        let slope = m.normals.iter().map(|n| Vec3::from_array(*n)).find(|n| n.y > 0.0 && n.y < 0.999).expect("sloped face");
        assert!((slope.y.acos().to_degrees() - angle).abs() < 1e-3, "ramp {angle}°");
        assert!(slope.z > 0.0, "rises toward -z, so the slope faces +z");
        let (lo, hi) = m.bounds();
        assert!(((hi.z - lo.z) - ramp.length()).abs() < 1e-4 && (hi.y - 2.0).abs() < 1e-5);
    }

    let (lo, hi) = Shape::Cylinder { radius: 0.5, height: 3.0 }.mesh().bounds();
    assert!((hi.x - 0.5).abs() < 1e-5 && (lo.x + 0.5).abs() < 1e-5 && (hi.y - 3.0).abs() < 1e-6);
}

/// Neighbours of a rod's side and of a ball share their normals, so the light takes them for round; a cylinder's do not. Both stand on their place.
#[test]
fn rods_and_balls_are_shaded_round() {
    let sides = |shape: Shape| {
        let m = shape.mesh();
        let side = |i: u32| Vec3::from_array(m.normals[i as usize]);
        m.triangles().into_iter().map(|t| t.map(side)).filter(|n| n.iter().all(|n| n.y.abs() < 0.9)).all(|[a, b, c]| a.distance(b) + b.distance(c) > 0.05)
    };
    assert!(sides(Shape::Rod { radius: 0.01, height: 2.0 }) && sides(Shape::Ball { radius: 0.5 }));
    assert!(!sides(Shape::Cylinder { radius: 0.01, height: 2.0 }));
    let (lo, hi) = Shape::Ball { radius: 0.5 }.mesh().bounds();
    assert!((lo + Vec3::new(0.5, 0.0, 0.5)).length() < 1e-5 && (hi - Vec3::new(0.5, 1.0, 0.5)).length() < 1e-5, "{lo} {hi}");
    assert!(Shape::Ball { radius: 0.0 }.problem().is_some() && Shape::Rod { radius: 0.1, height: -1.0 }.problem().is_some());
}

#[test]
fn uvs_are_meters() {
    // A 4 m box face spans 4 texture tiles.
    let m = Shape::Box { size: Vec3::new(4.0, 1.0, 1.0) }.mesh();
    let top: Vec<[f32; 2]> = m.normals.iter().zip(&m.uvs).filter(|(n, _)| n[1] > 0.99).map(|(_, uv)| *uv).collect();
    let span = |k: usize| top.iter().map(|uv| uv[k]).fold(f32::MIN, f32::max) - top.iter().map(|uv| uv[k]).fold(f32::MAX, f32::min);
    assert!(((span(0).max(span(1))) - 4.0).abs() < 1e-5);
}

const ACTORS: &str = r#"
(
    name: "actors",
    cameras: [(name: "overview", eye: (0.0, 10.0, 20.0), target: (0.0, 0.0, 0.0))],
    spawns: [(name: "a", at: (0.0, 0.0, 5.0), yaw: 90.0), (name: "b", at: (2.0, 0.0, 5.0))],
    objects: [
        (shape: Ground(size: (40.0, 40.0))),
        (name: "crate", shape: Box(size: (0.6, 0.6, 0.6)), at: (3.0, 0.0, 0.0), dynamic: Some(20.0), interact: Some("open")),
    ],
    actors: [
        (id: "walker", spawn: "a", outfit: Some(["robe", "shoes"]),
         path: Some((points: [(0.0, 0.0, 5.0), (0.0, 0.0, -5.0)], mode: PingPong, speed: 1.2, wait: 2.0))),
        (id: "idler", spawn: "B", action: Some((trigger: "fidget", params: [("variant", 3.0)]))),
    ],
)
"#;

#[test]
fn actors_and_props_parse_with_defaults() {
    let level = Level::parse(ACTORS).expect("actors parse");
    assert_eq!(level.actors.len(), 2);
    let walker = &level.actors[0];
    let path = walker.path.as_ref().expect("path");
    assert_eq!((path.mode, path.run, path.points.len()), (crate::PathMode::PingPong, false, 2));
    assert_eq!(walker.outfit.as_deref().map(<[String]>::len), Some(2));
    let action = level.actors[1].action.as_ref().expect("action");
    assert!((action.every - 6.0).abs() < 1e-6, "default period");
    assert_eq!(level.spawn("b").map(|s| s.at.x), Some(2.0), "spawn names are case-insensitive");
    assert_eq!(level.objects[1].dynamic, Some(20.0));
    assert_eq!(level.objects[1].interact.as_deref(), Some("open"));
    let (lo, hi) = level.bounds().expect("bounds");
    assert!(lo.x <= -20.0 && hi.x >= 20.0 && lo.z <= -20.0 && hi.z >= 20.0);
}

#[test]
fn actor_and_prop_problems_are_listed() {
    let bad = ACTORS
        .replace("spawn: \"B\"", "spawn: \"nowhere\"")
        .replace("speed: 1.2", "speed: 0.0")
        .replace("Box(size: (0.6, 0.6, 0.6))", "Cylinder(radius: 0.3, height: 0.6)")
        .replace("trigger: \"fidget\"", "trigger: \"\"");
    let Err(LevelError::Invalid { problems, .. }) = Level::parse(&bad) else { panic!("invalid level accepted") };
    assert_eq!(problems.len(), 4, "{problems:#?}");
}

#[test]
fn light_rig_lays_out_grid_and_ring() {
    use crate::{LightLayout, LightRig};
    let mut rig = LightRig { count: 5, layout: LightLayout::Grid { spacing: 2.0 }, at: Vec3::new(0.0, 4.0, 0.0), radius: 3.0, color: Vec3::ONE, orbit: 0.0 };
    let grid = rig.positions(0.0);
    assert_eq!(grid.len(), 5);
    // 3 columns, 2 rows, centered: x in {-2, 0, 2}, z in {-1, 1}.
    assert!(grid.iter().all(|p| (p.y - 4.0).abs() < 1e-6 && p.x.abs() <= 2.0 + 1e-6 && (p.z.abs() - 1.0).abs() < 1e-6));
    rig.layout = LightLayout::Ring { radius: 5.0 };
    rig.orbit = 90.0;
    for p in rig.positions(1.0) {
        assert!((p.x.hypot(p.z) - 5.0).abs() < 1e-4);
    }
    // A quarter turn after 1 s: the first light moves from +x to -z (rotation about +y).
    assert!((rig.positions(1.0)[0] - Vec3::new(0.0, 4.0, -5.0)).length() < 1e-4);
    rig.count = 0;
    assert!(rig.positions(0.0).is_empty());
}

#[test]
fn lights_and_interior_parse() {
    let text = r#"(name: "lab", cameras: [(name: "a", eye: (0.0, 2.0, 5.0), target: (0.0, 1.0, 0.0))],
        objects: [(shape: Ground(size: (4.0, 4.0)))],
        lights: Some((count: 4, layout: Ring(radius: 3.0), at: (0.0, 3.0, 0.0), radius: 2.5, orbit: 30.0)),
        interior: Some((ambient: (0.2, 0.2, 0.2))))"#;
    let level = Level::parse(text).unwrap();
    assert_eq!(level.lights.as_ref().map(|l| l.count), Some(4));
    assert!(level.interior.is_some());
    assert!(Level::parse(&text.replace("radius: 2.5", "radius: 0.0")).is_err());
}

#[test]
fn placed_records_parse_and_are_checked() {
    let with = |placed: &str| {
        format!("(name: \"p\", cameras: [(name: \"c\", eye: (0.0, 2.0, 5.0), target: (0.0, 0.0, 0.0))], objects: [(shape: Ground(size: (10.0, 10.0)))], placed: [{placed}])")
    };
    let level = Level::parse(&with("(id: \"lamp\", at: (1.0, 0.0, -2.0)), (id: \"post\", at: (0.0, 0.0, 0.0), yaw: 90.0)")).expect("placed parse");
    assert_eq!(level.placed.len(), 2);
    assert_eq!((level.placed[0].id.as_str(), level.placed[0].yaw, level.placed[1].yaw), ("lamp", 0.0, 90.0));
    let Err(LevelError::Invalid { problems, .. }) = Level::parse(&with("(id: \" \", at: (0.0, 0.0, 0.0))")) else { panic!("empty id accepted") };
    assert_eq!(problems.len(), 1, "{problems:#?}");
}

/// WL-1: `water` carries one still plane's height; absent, the level is dry; a non-finite level
/// is a problem.
#[test]
fn water_parses_defaults_dry_and_is_checked() {
    let with = |water: &str| {
        format!("(name: \"w\", cameras: [(name: \"c\", eye: (0.0, 2.0, 5.0), target: (0.0, 0.0, 0.0))], objects: [(shape: Ground(size: (10.0, 10.0)))]{water})")
    };
    assert_eq!(Level::parse(&with("")).expect("dry parses").water, None);
    let wet = Level::parse(&with(", water: Some((level: -0.5))")).expect("wet parses");
    assert_eq!(wet.water.map(|w| w.level), Some(-0.5));
    let Err(LevelError::Invalid { problems, .. }) = Level::parse(&with(", water: Some((level: inf))")) else { panic!("an infinite level accepted") };
    assert_eq!(problems, ["water: level not finite"], "{problems:#?}");
}

/// A level's `sea` carries its level, wind, way and shore grid; absent, no sea; a sea beside a still water, a zero way or
/// a bad number is a problem.
#[test]
fn sea_parses_and_is_checked() {
    let with = |sea: &str| {
        format!("(name: \"s\", cameras: [(name: \"c\", eye: (0.0, 2.0, 5.0), target: (0.0, 0.0, 0.0))], objects: [(shape: Ground(size: (10.0, 10.0)))]{sea})")
    };
    assert_eq!(Level::parse(&with("")).expect("no sea parses").sea, None);
    let sea = Level::parse(&with(", sea: Some((level: 0.5, wind: 12, toward: (1, 0), cell: 1))")).expect("a sea parses").sea.expect("the sea");
    assert_eq!((sea.level, sea.wind, sea.toward, sea.cell), (0.5, 12.0, glam::Vec2::X, 1.0));
    let problems = |extra: &str| match Level::parse(&with(extra)) {
        Err(LevelError::Invalid { problems, .. }) => problems,
        other => panic!("{extra} accepted: {other:?}"),
    };
    assert_eq!(problems(", sea: Some((level: 0, wind: 5, toward: (0, 0), cell: 1))"), ["sea: needs a finite level, a wind >= 0, a way it blows and a cell > 0"]);
    assert_eq!(problems(", sea: Some((level: 0, wind: -1, toward: (1, 0), cell: 1))"), ["sea: needs a finite level, a wind >= 0, a way it blows and a cell > 0"]);
    assert_eq!(problems(", water: Some((level: 0)), sea: Some((level: 0, wind: 5, toward: (1, 0), cell: 1))"), ["sea: a level has a sea or a still water, not both"]);
}

/// AIL-2a: an `ai` actor (the host's AI drives it) takes no path or action; named `placed`
/// records are unique and found by name.
#[test]
fn ai_actors_and_named_placed_records_are_checked() {
    let with = |actors: &str, placed: &str| {
        format!(
            "(name: \"lab\", cameras: [(name: \"c\", eye: (0.0, 2.0, 5.0), target: (0.0, 0.0, 0.0))], objects: [(shape: Ground(size: (10.0, 10.0)))], \
             spawns: [(name: \"s\", at: (0.0, 0.0, 0.0))], actors: [{actors}], placed: [{placed}])"
        )
    };
    let level = Level::parse(&with(
        "(id: \"npc\", spawn: \"s\", ai: true), (id: \"guard\", spawn: \"s\")",
        "(name: \"bed 1\", id: \"bed\", at: (1.0, 0.0, 0.0)), (id: \"lamp\", at: (2.0, 0.0, 0.0))",
    ))
    .expect("ai lab parses");
    assert_eq!((level.actors[0].ai, level.actors[1].ai), (true, false));
    assert_eq!(level.placed_named("BED 1").map(|(i, p)| (i, p.id.as_str())), Some((0, "bed")));
    assert_eq!(level.placed_named("lamp"), None);

    let path = "path: (points: [(0.0, 0.0, 0.0), (1.0, 0.0, 0.0)])";
    let action = "action: (trigger: \"wave\", every: 2.0)";
    let actors = format!("(id: \"a\", spawn: \"s\", ai: true, {path}), (id: \"b\", spawn: \"s\", ai: true, {action})");
    let placed = "(name: \"door\", id: \"d\", at: (0.0, 0.0, 0.0)), (name: \"Door\", id: \"d\", at: (1.0, 0.0, 0.0))";
    let Err(LevelError::Invalid { problems, .. }) = Level::parse(&with(&actors, placed)) else { panic!("bad ai lab accepted") };
    assert_eq!(
        problems,
        [
            "actor #0 \"a\": an ai actor takes no path or action",
            "actor #1 \"b\": an ai actor takes no path or action",
            "placed \"Door\" defined twice",
        ],
        "{problems:#?}"
    );
}

#[test]
fn a_shore_parses_with_its_defaults_and_needs_a_sea() {
    let with = |extra: &str| {
        format!("(name: \"s\", cameras: [(name: \"c\", eye: (0.0, 2.0, 5.0), target: (0.0, 0.0, 0.0))], objects: [(shape: Ground(size: (10.0, 10.0)))]{extra})")
    };
    let problems = |extra: &str| match Level::parse(&with(extra)) {
        Err(LevelError::Invalid { problems, .. }) => problems,
        other => panic!("{extra} accepted: {other:?}"),
    };
    let sea = ", sea: Some((level: 0, wind: 12, toward: (1, 0), cell: 1))";
    let level = Level::parse(&with(&format!("{sea}, shore: Some((at: (-12, 46)))"))).expect("a shore parses");
    let shore = level.shore.expect("the shore");
    assert!((shore.size - LevelShore::DEFAULT_SIZE).abs() < f32::EPSILON);
    assert_eq!(shore.seaward_of(&level.sea.expect("the sea")), glam::Vec2::new(-1.0, 0.0));
    let turned = Level::parse(&with(&format!("{sea}, shore: Some((at: (0, 0), size: 40, seaward: (0, 2)))"))).expect("parses");
    assert_eq!(turned.shore.expect("the shore").seaward_of(&turned.sea.expect("the sea")), glam::Vec2::new(0.0, 1.0));
    assert_eq!(problems(", shore: Some((at: (0, 0)))"), ["shore: needs a sea"]);
    assert_eq!(problems(&format!("{sea}, shore: Some((at: (0, 0), size: 0))")), ["shore: needs a finite middle, a size > 0 and a way to the sea that is not 0"]);
}

/// MQ19: a step list parses with its defaults (walk speed, once clips, no anchor), is checked (spawns,
/// times, exclusive with path/action/ai), and repeats: `next_step` wraps, `play_done` ends a once clip at
/// its end and a held one after its hold, both `lead` early.
#[test]
fn step_lists_parse_are_checked_and_repeat() {
    use crate::{Step, next_step};
    let with = |actors: &str| {
        format!(
            "(name: \"life\", cameras: [(name: \"c\", eye: (0.0, 2.0, 5.0), target: (0.0, 0.0, 0.0))], objects: [(shape: Ground(size: (10.0, 10.0)))], \
             spawns: [(name: \"bed-stand\", at: (1.0, 0.0, 0.0), yaw: 180.0), (name: \"s\", at: (0.0, 0.0, 0.0))], actors: [{actors}])"
        )
    };
    let steps = "steps: [Walk(to: \"bed-stand\", wait: 1.0), Play(clip: \"bed.enter\", at: \"bed-stand\"), \
                 Play(clip: \"bed.loop\", hold: 4.0), Wait(seconds: 2.0), Walk(to: \"s\", run: true, speed: 3.0)]";
    let level = Level::parse(&with(&format!("(id: \"npc\", spawn: \"s\", {steps})"))).expect("a step list parses");
    let list = level.actors[0].steps.as_ref().expect("steps");
    assert_eq!(
        list.as_slice(),
        [
            Step::Walk { to: "bed-stand".into(), speed: 1.4, run: false, wait: 1.0 },
            Step::Play { clip: "bed.enter".into(), at: Some("bed-stand".into()), hold: None },
            Step::Play { clip: "bed.loop".into(), at: None, hold: Some(4.0) },
            Step::Wait { seconds: 2.0 },
            Step::Walk { to: "s".into(), speed: 3.0, run: true, wait: 0.0 },
        ]
    );
    assert_eq!(list.iter().map(Step::label).collect::<Vec<_>>(), ["walk to bed-stand", "bed.enter", "bed.loop", "wait 2 s", "walk to s"]);
    assert_eq!(list.iter().map(Step::spawn).collect::<Vec<_>>(), [Some("bed-stand"), Some("bed-stand"), None, None, Some("s")]);
    // The list repeats: the last step's next is the first.
    let order: Vec<usize> = std::iter::successors(Some(0), |&i| Some(next_step(i, list.len()))).take(7).collect();
    assert_eq!(order, [0, 1, 2, 3, 4, 0, 1]);
    assert_eq!(next_step(0, 0), 0);
    // A once clip ends at its end, a held one after its hold (a lead starts the next piece early).
    assert!(!Step::play_done(None, 3.0, 2.9, 0.0) && Step::play_done(None, 3.0, 3.0, 0.0));
    assert!(Step::play_done(None, 3.0, 2.99, 1.0 / 60.0), "the lead starts the next piece one tick early");
    assert!(!Step::play_done(Some(4.0), 1.0, 3.5, 0.0) && Step::play_done(Some(4.0), 1.0, 4.0, 0.0), "a hold outlasts its clip");
    assert!(!Step::play_done(Some(6.0), 4.0, 7.9, 0.0) && Step::play_done(Some(6.0), 4.0, 8.0, 0.0), "a hold ends on a whole pass");

    let bad = "(id: \"a\", spawn: \"s\", ai: true, steps: []), \
               (id: \"b\", spawn: \"s\", steps: [Walk(to: \"nowhere\", speed: 0.0), Play(clip: \" \", at: \"gone\", hold: -1.0), Wait(seconds: 0.0)])";
    let Err(LevelError::Invalid { problems, .. }) = Level::parse(&with(bad)) else { panic!("bad step lists accepted") };
    assert_eq!(
        problems,
        [
            "actor #0 \"a\": a step list takes no path, action or ai",
            "actor #0 \"a\": empty step list",
            "actor #1 \"b\" step 0: no spawn \"nowhere\"",
            "actor #1 \"b\" step 0: walk speed must be > 0 and wait >= 0",
            "actor #1 \"b\" step 1: no spawn \"gone\"",
            "actor #1 \"b\" step 1: empty clip",
            "actor #1 \"b\" step 1: hold must be > 0",
            "actor #1 \"b\" step 2: wait must be > 0",
        ],
        "{problems:#?}"
    );
    assert!(Level::parse(&with("(id: \"c\", spawn: \"s\", steps: [Jump(to: \"s\")])")).is_err(), "an unknown step is an error");
}

/// The host's surface layer is opt-in per level and the shelter maps skip an object that says so; both default off.
#[test]
fn surface_weather_and_no_shelter_default_off_and_parse() {
    let with = |level: &str, object: &str| {
        format!("(name: \"s\", cameras: [(name: \"c\", eye: (0.0, 2.0, 5.0), target: (0.0, 0.0, 0.0))], objects: [(shape: Ground(size: (10.0, 10.0)){object})]{level})")
    };
    let plain = Level::parse(&with("", "")).expect("plain parses");
    assert!(!plain.surface_weather && !plain.objects[0].no_shelter);
    let set = Level::parse(&with(", surface_weather: true", ", no_shelter: true")).expect("set parses");
    assert!(set.surface_weather && set.objects[0].no_shelter);
}

/// A level may ask for snow or ash that lies from the start; it needs ground of its own to lie on.
#[test]
fn a_level_asks_for_lying_snow_or_ash() {
    let with = |level: &str| {
        Level::parse(&format!("(name: \"s\", cameras: [(name: \"c\", eye: (0.0, 2.0, 5.0), target: (0.0, 0.0, 0.0))], objects: [(shape: Ground(size: (10.0, 10.0)))]{level})"))
    };
    assert_eq!(with("").expect("plain parses").cover, None);
    let level = with(", climates: \"made-up\", cover: (ash: 0.5)").expect("ash parses");
    assert_eq!(level.cover, Some(LevelCover { snow: 0.0, ash: 0.5 }));
    for bad in ["climates: \"made-up\", cover: (snow: 1.5)", "climates: \"made-up\", cover: ()", "cover: (snow: 1.0)"] {
        assert!(matches!(with(&format!(", {bad}")), Err(LevelError::Invalid { problems, .. }) if problems.len() == 1), "{bad}");
    }
}

/// A line of steps: left and right in turn, on their own sides of the way it goes, to the line's end.
#[test]
fn a_line_of_prints_steps_left_and_right() {
    let line = LevelPrints { shape: "flipper".into(), from: glam::Vec2::new(1.0, 3.0), to: glam::Vec2::new(1.0, 1.0), step: 0.5, apart: 0.2, size: 1.0 };
    let steps: Vec<_> = line.steps().collect();
    assert_eq!(steps.len(), 5);
    // It goes north: its left is west.
    assert!(steps.iter().enumerate().all(|(i, s)| s.left == (i % 2 == 0) && s.left == (s.at.x < 1.0) && s.forward.y < -0.99));
    assert!((steps[4].at.y - 1.0).abs() < 1e-5);
    assert_eq!(line.problem(), None);
    for bad in [LevelPrints { step: 0.0, ..line.clone() }, LevelPrints { to: line.from, ..line.clone() }, LevelPrints { shape: " ".into(), ..line.clone() }, LevelPrints { step: 0.001, ..line.clone() }] {
        assert!(bad.problem().is_some(), "{bad:?}");
    }
}

/// A box may name the use that holds it and its holder; anything else is refused.
#[test]
fn a_held_box_parses_and_a_wrong_one_is_refused() {
    let with = |object: &str| {
        format!(
            "(name: \"s\", cameras: [(name: \"c\", eye: (0.0, 2.0, 5.0), target: (0.0, 0.0, 0.0))], spawns: [(name: \"here\", at: (0.0, 0.0, 0.0))], actors: [(id: \"zz\", spawn: \"here\")], objects: [({object})])"
        )
    };
    let boxed = "shape: Box(size: (0.4, 0.01, 0.3)), collide: false";
    let level = Level::parse(&with(&format!("{boxed}, held: Some((use_id: \"plank.show\", by: Some(\"here\")))"))).expect("parses");
    assert_eq!(level.objects[0].held, Some(crate::Held { use_id: "plank.show".into(), by: Some("here".into()) }));
    let level = Level::parse(&with(&format!("{boxed}, held: Some((use_id: \"plank.show\"))"))).expect("the player's");
    assert_eq!(level.objects[0].held.as_ref().unwrap().by, None);
    let wrong = "shape: Ground(size: (1.0, 1.0)), held: Some((use_id: \" \", by: Some(\"there\")))";
    let Err(LevelError::Invalid { problems, .. }) = Level::parse(&with(wrong)) else { panic!("accepted") };
    assert_eq!(
        problems,
        [
            "object #0: empty held use",
            "object #0: only boxes can be held",
            "object #0: a held object has no collider and no mass",
            "object #0: no actor at spawn \"there\" to hold it"
        ]
    );
}

#[test]
fn known_abilities_parse_in_order_default_to_none_and_are_checked() {
    assert!(Level::parse(SAMPLE).expect("a level without the field").player_known.is_empty());
    let with = |list: &str| Level::parse(&SAMPLE.replace("objects: [", &format!("player_known: [{list}],\n    objects: [")));
    assert_eq!(with(r#""zz_spark", "zz_leap""#).expect("parses").player_known, ["zz_spark", "zz_leap"]);
    let Err(LevelError::Invalid { problems, .. }) = with(r#""zz_spark", " ""#) else { panic!("an empty id accepted") };
    assert_eq!(problems, ["empty player_known ability"]);
}

#[test]
fn worn_items_parse_in_order_default_to_none_and_are_checked() {
    assert!(Level::parse(SAMPLE).expect("a level without the field").player_worn.is_empty());
    let with = |list: &str| Level::parse(&SAMPLE.replace("objects: [", &format!("player_worn: [{list}],\n    objects: [")));
    let worn = |item: &str, condition| WornItem { item: item.to_owned(), condition };
    let two = with(r#"(item: "zz_blade", condition: Some(5)), (item: "zz_hat")"#).expect("parses").player_worn;
    assert_eq!(two, [worn("zz_blade", Some(5)), worn("zz_hat", None)], "no condition: whole");
    for bad in [r#"(item: " ")"#, r#"(item: "zz_hat", condition: Some(0))"#] {
        let Err(LevelError::Invalid { problems, .. }) = with(bad) else { panic!("{bad} accepted") };
        assert_eq!(problems, ["empty player_worn item or zero condition"]);
    }
}

#[test]
fn equipped_items_parse_default_to_none_and_are_checked() {
    assert!(Level::parse(SAMPLE).expect("a level without the field").player_equipped.is_empty());
    let with = |list: &str| Level::parse(&SAMPLE.replace("objects: [", &format!("player_equipped: [{list}],\n    objects: [")));
    assert_eq!(with(r#"("zz_stick", 1), ("zz_twig", 9)"#).expect("parses").player_equipped, [("zz_stick".to_owned(), 1), ("zz_twig".to_owned(), 9)]);
    for wrong in [r#"("zz_stick", 0)"#, r#"(" ", 1)"#] {
        let Err(LevelError::Invalid { problems, .. }) = with(wrong) else { panic!("{wrong} accepted") };
        assert_eq!(problems, ["empty player_equipped item or zero count"]);
    }
}

/// `effects` needs no list and no number; what would lay stands on each other or never play is refused.
#[test]
fn effect_stands_parse_with_defaults_and_are_checked() {
    let with = |fields: &str| Level::parse(&SAMPLE.replace("objects:", &format!("effects: ({fields}),\n    objects:")));
    assert_eq!(Level::parse(SAMPLE).unwrap().effects, None);
    let stands = with("").expect("all defaults").effects.expect("stands");
    assert_eq!(with("per_row: 5, every_s: 2.5").unwrap().effects, Some(stands), "what the spec says");
    for bad in ["per_row: 0", "every_s: 0.0", "speed: 0.0", "circle: 0.0", "size: (0.8, 0.0, 0.8)", "rise: -1.0", "spacing: (0.8, 3.0)", "spacing: (3.0, 0.5)"] {
        assert!(matches!(with(bad), Err(LevelError::Invalid { .. })), "{bad}");
    }
    assert!(matches!(with("ids: []"), Err(LevelError::Parse(_))), "no list");
}

/// `heat` is a list of places under the host's record ids; what could never show, or nowhere, is refused.
#[test]
fn hot_places_parse_with_defaults_and_are_checked() {
    let with = |list: &str| Level::parse(&SAMPLE.replace("objects:", &format!("heat: [{list}],\n    objects:")));
    assert_eq!(Level::parse(SAMPLE).unwrap().heat, []);
    let heat = with(r#"(source: "zz_fire", at: (1.0, 0.5, -2.0)), (source: "zz_embers", at: (0.0, 0.0, 4.0), yaw: 30.0, size: 2.0, area: (3.0, 1.0))"#).expect("parses").heat;
    assert_eq!(heat, [
        HeatPlace { source: "zz_fire".to_owned(), at: Vec3::new(1.0, 0.5, -2.0), yaw: 0.0, size: 1.0, area: glam::Vec2::ZERO },
        HeatPlace { source: "zz_embers".to_owned(), at: Vec3::new(0.0, 0.0, 4.0), yaw: 30.0, size: 2.0, area: glam::Vec2::new(3.0, 1.0) },
    ]);
    for bad in [r#"source: " ""#, r#"source: "a", size: 0.0"#, r#"source: "a", size: -1.0"#, r#"source: "a", yaw: NaN"#, r#"source: "a", area: (-1.0, 1.0)"#, r#"source: "a", area: (1.0, inf)"#] {
        assert!(matches!(with(&format!("({bad}, at: (0.0, 0.0, 0.0))")), Err(LevelError::Invalid { .. })), "{bad}");
    }
    assert!(matches!(with(r#"(source: "a")"#), Err(LevelError::Parse(_))), "no place");
}

/// `humans` is a list of people under the host's names; one that could not stand anywhere, or a weight that is none, is refused.
#[test]
fn people_parse_with_defaults_and_are_checked() {
    let with = |list: &str| Level::parse(&SAMPLE.replace("objects:", &format!("humans: [{list}],\n    objects:")));
    assert_eq!(Level::parse(SAMPLE).unwrap().humans, []);
    let humans = with(r#"(model: "zz_body", at: (1.0, 0.0, -2.0)), (model: "zz_body", at: (0.0, 0.0, 4.0), yaw: 30.0, does: "zz_dance", head: "zz_old", shape: [("zz_arms", 1.5)], face: [("zz_grin", 0.5)], worn: ["zz_hat"], race: "zz_folk", person: 7)"#).expect("parses").humans;
    assert_eq!(humans, [
        HumanPlace { model: "zz_body".to_owned(), at: Vec3::new(1.0, 0.0, -2.0), yaw: 0.0, does: None, head: None, shape: vec![], face: vec![], worn: vec![], race: None, person: 0 },
        HumanPlace { model: "zz_body".to_owned(), at: Vec3::new(0.0, 0.0, 4.0), yaw: 30.0, does: Some("zz_dance".to_owned()), head: Some("zz_old".to_owned()), shape: vec![("zz_arms".to_owned(), 1.5)], face: vec![("zz_grin".to_owned(), 0.5)], worn: vec!["zz_hat".to_owned()], race: Some("zz_folk".to_owned()), person: 7 },
    ]);
    for bad in [r#"model: " ""#, r#"model: "a", yaw: NaN"#, r#"model: "a", does: " ""#, r#"model: "a", head: """#, r#"model: "a", race: " ""#, r#"model: "a", shape: [("", 1.0)]"#, r#"model: "a", face: [("b", inf)]"#] {
        assert!(matches!(with(&format!("({bad}, at: (0.0, 0.0, 0.0))")), Err(LevelError::Invalid { .. })), "{bad}");
    }
    assert!(matches!(with(r#"(model: "a")"#), Err(LevelError::Parse(_))), "no place");
}

#[test]
fn effect_stands_are_apart_and_every_row_shows_over_the_one_before() {
    let level = Level::parse(&SAMPLE.replace("objects:", "effects: (at: (1.0, 0.0, 2.0)),\n    objects:")).unwrap();
    let stands = level.effects.unwrap();
    let boxes: Vec<(Vec3, Vec3)> = (0..12).map(|i| stands.stand(i)).collect();
    assert_eq!(boxes[2].0, stands.at, "the front row is about its middle");
    for (i, (foot, size)) in boxes.iter().enumerate() {
        for (other, theirs) in &boxes[..i] {
            let (apart, both) = ((*foot - *other).abs(), 0.5 * (*size + *theirs));
            assert!(apart.x > both.x || apart.z > both.z, "{foot} on {other}");
        }
        if let Some((behind, higher)) = boxes.get(i + 5) {
            assert!(behind.z < foot.z && higher.y > size.y);
        }
        assert!(stands.place(i).y > size.y && (stands.place(i) - *foot).x.abs() < 1e-6, "over its stand");
    }
    // The way starts at the place, never dips under it, and goes at the speed asked.
    assert_eq!(stands.way(0.0), Vec3::ZERO);
    for k in 0..200_u8 {
        let (a, b) = (stands.way(f32::from(k) * 0.01), stands.way(f32::from(k) * 0.01 + 0.001));
        assert!(a.y >= 0.0 && ((b - a).length() / 0.001 - stands.speed).abs() < 0.05, "{a} {b}");
    }
}

#[test]
fn standing_effects_have_their_places() {
    let with = |of: &str| Level::parse(&format!("(name: \"l\", cameras: [(name: \"c\", eye: (0, 2, 5), target: (0, 0, 0))], objects: [(shape: Ground(size: (4, 4)))], standing: [(effect: \"fire\", at: (1, 2, 3){of})])"));
    let one = &with("").unwrap().standing[0];
    assert_eq!((one.places().collect::<Vec<_>>(), one.size, one.as_model, one.lamp_m), (vec![Vec3::new(1.0, 2.0, 3.0)], 1.0, false, 0.0));
    let field = &with(", copies: (2, 2), apart: 3").unwrap().standing[0];
    let at = |x: f32, z: f32| Vec3::new(1.0 + x, 2.0, 3.0 - z);
    assert_eq!(field.places().collect::<Vec<_>>(), [at(0.0, 0.0), at(3.0, 0.0), at(0.0, 3.0), at(3.0, 3.0)]);
    for bad in ["size: 0", "apart: 0", "copies: (0, 1)", "copies: (1, 65)", "lamp_m: -1"] {
        assert!(with(&format!(", {bad}")).is_err(), "{bad}");
    }
}

/// Cloth, wind and shelters are lists of plain data: one more is one more line. What cannot hang or blow is refused.
#[test]
fn cloth_wind_and_shelters_parse_with_defaults_and_are_checked() {
    let with = |fields: &str| Level::parse(&SAMPLE.replace("objects:", &format!("{fields},\n    objects:")));
    let plain = Level::parse(SAMPLE).unwrap();
    assert!(plain.cloths.is_empty() && plain.wind.is_none() && plain.shelters.is_empty());
    let level = with("cloths: [(kind: \"rag\", at: (1.0, 2.0, 3.0)), (name: Some(\"old\"), kind: \"rag\", at: (0.0, 2.0, 0.0), yaw: 90.0, color: (1.0, 0.0, 0.0), scale: 2.0)], wind: Some((speed: 5.0, toward: 90.0)), shelters: [(at: (0.0, 1.0, 0.0), size: (2.0, 4.0, 2.0), factor: 0.1)]").unwrap();
    assert_eq!((level.cloths.len(), level.cloths[0].color, level.cloths[0].scale), (2, Vec3::ONE, 1.0));
    assert_eq!(level.shelters[0].middle(), Vec3::new(0.0, 3.0, 0.0));
    for bad in [
        "cloths: [(kind: \" \", at: (0.0, 1.0, 0.0))]",
        "cloths: [(kind: \"rag\", at: (0.0, 1.0, 0.0), scale: 0.0)]",
        "cloths: [(kind: \"rag\", at: (0.0, 1.0, 0.0), color: (2.0, 0.0, 0.0))]",
        "cloths: [(name: Some(\"\"), kind: \"rag\", at: (0.0, 1.0, 0.0))]",
        "wind: Some((speed: -1.0, toward: 0.0))",
        "wind: Some((speed: 1.0, toward: 0.0, gustiness: Some(1.5)))",
        "shelters: [(at: (0.0, 0.0, 0.0), size: (0.0, 1.0, 1.0), factor: 0.1)]",
        "shelters: [(at: (0.0, 0.0, 0.0), size: (1.0, 1.0, 1.0), factor: 1.1)]",
    ] {
        assert!(matches!(with(bad), Err(LevelError::Invalid { .. })), "{bad}");
    }
}

/// `toward` turns as every other `yaw` does (0 = -z, 90 = -x), and back.
#[test]
fn a_levels_wind_blows_the_way_a_spawn_faces() {
    for yaw in [0.0_f32, 45.0, 90.0, 200.0, 355.0] {
        let faces = glam::Quat::from_rotation_y(yaw.to_radians()) * Vec3::NEG_Z;
        let way = crate::LevelWind::way(yaw);
        assert!((Vec3::new(way.x, 0.0, way.y) - faces).length() < 1e-6, "{yaw}");
        let off = (crate::LevelWind::toward(way * 7.0) - yaw).rem_euclid(360.0);
        assert!(off.min(360.0 - off) < 1e-3, "{yaw}");
    }
    assert!(crate::LevelWind::toward(glam::Vec2::ZERO).abs() < 1e-6);
}

/// Movers are plain data, one more is one more line; each kind of nonsense is refused with its reason.
#[test]
fn movers_parse_with_defaults_and_are_checked() {
    use crate::{LevelMover, MoverShape, Points};
    let with = |movers: &str| Level::parse(&SAMPLE.replace("objects:", &format!("movers: [{movers}],\n    objects:")));
    assert!(Level::parse(SAMPLE).unwrap().movers.is_empty());
    let level = with(
        "(name: \"stone\", from: (0.0, 1.0, 0.0), to: (3.0, 1.0, 4.0), speed: 10.0, shape: Ball(radius: 0.1)),
         (name: \"rod\", from: (0.0, 1.0, 0.0), to: (0.0, 1.0, -8.0), speed: 2.0, shape: Capsule(radius: 0.1, length: 1.0), firmness: 0.5, material: Dark),
         (name: \"post\", from: (0.0, 1.0, 0.0), to: (5.0, 1.0, 0.0), speed: 1.0, shape: Capsule(radius: 0.3, length: 1.8, points: Upright))",
    )
    .unwrap();
    let [stone, rod, post]: &[LevelMover; 3] = level.movers.as_slice().try_into().unwrap();
    assert_eq!((stone.shape, stone.firmness, stone.ends()), (MoverShape::Ball { radius: 0.1 }, 1.0, [Vec3::ZERO; 2]));
    // 5 m at 10 m/s, and it stays at the end.
    assert!((stone.seconds() - 0.5).abs() < 1e-6 && (stone.at(0.25) - Vec3::new(1.5, 1.0, 2.0)).length() < 1e-6);
    assert_eq!((stone.at(0.0), stone.at(9.0)), (stone.from, stone.to));
    // Its tips are `length` apart, along its way or upright.
    assert!(matches!(rod.shape, MoverShape::Capsule { points: Points::Along, .. }) && (rod.ends()[1] - Vec3::Z * -0.4).length() < 1e-6);
    assert!((post.ends()[1] - Vec3::Y * 0.6).length() < 1e-6 && (post.ends()[0] + Vec3::Y * 0.6).length() < 1e-6);

    let line = |name: &str, to: &str, speed: &str, shape: &str, more: &str| format!("(name: \"{name}\", from: (0.0, 1.0, 0.0), to: {to}, speed: {speed}, shape: {shape}{more})");
    let (to, ball) = ("(1.0, 1.0, 0.0)", "Ball(radius: 0.1)");
    for (bad, why) in [
        (line(" ", to, "1.0", ball, ""), "empty name"),
        (line("a", "(inf, 1.0, 0.0)", "1.0", ball, ""), "not finite"),
        (line("a", "(0.0, 1.0, 0.0)", "1.0", ball, ""), "same place"),
        (line("a", to, "0.0", ball, ""), "speed"),
        (line("a", to, "NaN", ball, ""), "speed"),
        (line("a", to, "1.0", "Ball(radius: 0.0)", ""), "radius"),
        (line("a", to, "1.0", "Capsule(radius: 0.3, length: 0.5)", ""), "length"),
        (line("a", to, "1.0", ball, ", firmness: 0.0"), "firmness"),
        (line("a", to, "1.0", ball, ", firmness: 1.5"), "firmness"),
        (format!("{}, {}", line("a", to, "1.0", ball, ""), line("A", to, "1.0", ball, "")), "defined twice"),
    ] {
        let Err(LevelError::Invalid { problems, .. }) = with(&bad) else { panic!("{bad} is taken") };
        assert!(problems.len() == 1 && problems[0].starts_with("mover ") && problems[0].contains(why), "{bad}: {problems:?}");
    }
    assert!(matches!(with(&line("a", to, "1.0", ball, ", colour: 1")), Err(LevelError::Parse(_))), "an unknown word");
}

/// A level written out and read again is the same level, whatever it holds.
#[test]
fn a_written_level_reads_back() {
    let text = r#"(name: "yard", description: "say \"hello\"", hour: 7.5, player_items: [("rope", 2)],
        cameras: [(name: "all", eye: (5.0, 5.0, 5.0), target: (0.0, 0.0, 0.0))], spawns: [(name: "start", at: (0.1, 0.0, 2.0), yaw: 30.0)],
        objects: [
            (name: "floor", shape: Ground(size: (20.0, 20.0)), no_shelter: true, surface: "gravel"),
            (shape: Stairs(width: 1.2, steps: 7, rise: 0.17, run: 0.29), at: (0.1, 0.2, -0.3), yaw: 12.34, material: Orange),
            (name: "ghost", shape: Cylinder(radius: 0.3, height: 1.0), collide: false),
            (name: "crate", shape: Box(size: (0.5, 0.5, 0.5)), dynamic: 5.0, interact: "made/bell"),
        ],
        repeat: [(name: "post", count: (2, 2), spacing: (3.0, 3.0), objects: [(name: "p", shape: Box(size: (0.2, 1.0, 0.2)))])])"#;
    let level = Level::parse(text).expect("it parses");
    let written = level.to_text().expect("it is written");
    assert_eq!(Level::parse(&written).expect("what was written parses"), level, "{written}");
    assert!(!written.contains("interact: None") && written.contains("collide: false"), "{written}");
}

#[test]
fn a_scaled_shape_keeps_its_form() {
    let ramp = Shape::Ramp { width: 2.0, rise: 1.0, angle: 30.0 };
    for shape in [ramp, Shape::Stairs { width: 1.0, steps: 5, rise: 0.2, run: 0.3 }, Shape::Cylinder { radius: 0.5, height: 2.0 }, Shape::Rod { radius: 0.5, height: 2.0 }, Shape::Ball { radius: 0.5 }] {
        let twice = shape.scaled(2.0);
        let near = |a: f32, b: f32| (a - 2.0 * b).abs() < 1e-5;
        assert!(near(twice.length(), shape.length()) && near(twice.height(), shape.height()) && near(twice.footprint().0, shape.footprint().0), "{twice:?}");
        assert!(twice.problem().is_none());
    }
}
