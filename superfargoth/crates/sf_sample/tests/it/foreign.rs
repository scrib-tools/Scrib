//! Another game's level, as it is, in the sample: from its file, on the command line's way and from a benchmark's.

use std::path::{Path, PathBuf};

use sf_level_bevy::place::LevelProp;
use tempfile::TempDir;

use super::*;

/// The other game's river level: formed ground, a spring's water, loose boxes, and four things only that game has.
fn river() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../bevyrrowind/base/levels/river-lab.ron")
}

fn utf8(path: &Path) -> &str {
    path.to_str().expect("a plain path")
}

/// A mod with these files.
fn folder(files: &[(&str, &str)]) -> TempDir {
    let folder = TempDir::new().expect("a folder");
    for (path, text) in [("mod.toml", "id = \"visit\"\nname = \"Visit\"\nversion = \"0.1.0\"\n\n[content]\nassets = [\"assets\"]\n")].iter().chain(files) {
        let path = folder.path().join(path);
        std::fs::create_dir_all(path.parent().expect("it is in a folder")).expect("folders");
        std::fs::write(path, text).expect("it is written");
    }
    folder
}

fn walk(level: &str) -> String {
    format!(r#"(level: {level:?}, warmup: (seconds: 0.1, frames: 2), measure: (kind: "path", speed: 10, keyframes: [(position: (0, 9, 20)), (position: (0, 9, 15))]))"#)
}

#[test]
fn another_game_s_level_is_stood_on_and_what_is_missing_is_named_once() {
    let content = Content::load(utf8(&river())).expect("it loads");
    let says = |what: &str| content.left_out.iter().filter(|l| l.contains(what)).count();
    for what in ["`land: water`", "`misc_com_redware_cup`", "`misc_com_bottle_01`", "`misc_com_bucket_01`", "`bk_briefhistoryempire1`"] {
        assert_eq!(says(what), 1, "{what}: {:#?}", content.left_out);
    }
    assert_eq!(content.left_out.len(), 5, "{:#?}", content.left_out);
    assert!(content.level.placed.is_empty());
    let land = content.level.land.clone().expect("it has a land");
    let mut run = Run::new(content);
    run.frames(240);
    let ground = |feet: Vec3| land.ground(feet.as_dvec3().xz()).expect("the land is there");
    let start = run.feet();
    assert!(run.grounded() && (f64::from(start.y) - ground(start)).abs() < 0.1, "it stands at {start}");
    assert!(run.until(&[KeyCode::KeyW], 120, |r| r.feet().xz().distance(start.xz()) > 4.0), "it gets no further than {}", run.feet());
    let feet = run.feet();
    assert!(run.grounded() && (f64::from(feet.y) - ground(feet)).abs() < 0.2, "it walked to {feet}, the ground there is at {}", ground(feet));
    let world = run.app.world_mut();
    let fallen: Vec<_> = world.query_filtered::<(&Name, &GlobalTransform), With<LevelProp>>().iter(world).map(|(n, at)| (n.to_string(), at.translation())).collect();
    assert_eq!(fallen.len(), 4);
    for (name, at) in fallen {
        assert!(f64::from(at.y) > ground(at) - 0.1 && f64::from(at.y) < ground(at) + 1.0, "{name} is at {at}, not on the ground");
    }
}

#[test]
fn a_benchmark_names_a_level_s_file_from_its_mod_or_absolute() {
    let small = r#"(name: "small", cameras: [(name: "c", eye: (0, 5, 9), target: (0, 0, 0))], spawns: [(name: "start", at: (0, 0.2, 8))],
        objects: [(name: "floor", shape: Ground(size: (60, 60)), at: (0, 0, 0), interact: Some("other/bell"))], placed: [(id: "other/cup", at: (0, 0, 0)), (id: "other/cup", at: (1, 0, 0)), (id: "sample/stone", at: (2, 0, 0))])"#;
    let (near, far) = (walk("elsewhere/small.ron"), walk(utf8(&river())));
    let visit = folder(&[("elsewhere/small.ron", small), ("assets/benchmarks/near.ron", &near), ("assets/benchmarks/far.ron", &far)]);
    let content = Content::load_benchmark(Some(visit.path()), "near").expect("it loads");
    assert_eq!((content.level.name.as_str(), content.level.placed.len(), content.left_out.len()), ("small", 1, 2), "{:#?}", content.left_out);
    Run::new(content).frames(10);
    assert_eq!(Content::load_benchmark(Some(visit.path()), "far").expect("it loads").level.name, "river-lab");
    // On the command line the same: from the mod's folder.
    assert_eq!(Content::load_mod(visit.path(), "elsewhere/small.ron").expect("it loads").level.name, "small");
}

/// By name it is the mods' own level: what is not there is a mistake, as before.
#[test]
fn a_named_level_is_as_strict_as_ever() {
    let text = std::fs::read_to_string(river()).expect("it is read");
    let visit = folder(&[("assets/levels/river.ron", &text)]);
    let content = Content::load_mod(visit.path(), "river").expect("the files are sound");
    let why = SamplePlugin::new(content).err().expect("it names things that are not there");
    assert!(why.contains("no item, container, table, person or creature `misc_com_redware_cup`"), "{why}");
    for name in ["start", "duel", "town", "fling"] {
        assert_eq!(Content::load(name).expect("it loads").left_out, [""; 0], "{name}");
    }
    let why = Content::load("nowhere/at-all.ron").err().expect("there is none").to_string();
    assert!(why.contains("at-all.ron: no such file"), "{why}");
}

/// The other game's still pool: felt, and its surface is the engine's.
#[test]
fn another_game_s_pool_is_swum_in_and_has_its_surface() {
    let file = river().with_file_name("water-lab.ron");
    let content = Content::load(utf8(&file)).expect("it loads");
    let says = |what: &str| content.left_out.iter().filter(|l| l.contains(what)).count();
    assert_eq!(["`water`", "`weather`", "`active_bubbles00`", "`light_tikitorch00`"].map(says), [0, 1, 1, 1], "{:#?}", content.left_out);
    let mut run = Run::new(content);
    run.frames(60);
    let world = run.app.world_mut();
    let surface = world.query::<&sf_water_bevy::WaterSurface>().single(world).expect("one pool");
    assert!(surface.level.abs() < 1e-6 && surface.look == sf_water_bevy::WaterLook::default());
    assert!(run.until(&[KeyCode::KeyW], 1800, |r| matches!(r.body().loco.mode, sf_controller::MoverMode::Swim { .. })), "at {}", run.feet());
    let visit = folder(&[("assets/benchmarks/pool.ron", &walk(utf8(&file)))]);
    assert_eq!(Content::load_benchmark(Some(visit.path()), "pool").expect("it loads").level.name, "water-lab");
}

/// The other game's beach: its sea has a swell, a shore and the sand for a bed.
#[test]
fn another_game_s_sea_has_its_swell_its_bed_and_its_shore() {
    use sf_water::{WaterKind, WaterQuery};
    use sf_water_host_bevy::Water;
    let file = river().with_file_name("beach-lab.ron");
    let content = Content::load(utf8(&file)).expect("it loads");
    assert!(!content.left_out.iter().any(|l| l.contains("`sea`") || l.contains("`shore`")), "{:#?}", content.left_out);
    let ws = sf_world::WorldspaceId::new(&content.level.name);
    let mut run = Run::new(content);
    let at = |x: f32, z: f32| WorldPos::new(IVec3::ZERO, Vec3::new(x, 0.0, z));
    // Offshore the surface moves with the swell, over the land's bed.
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for _ in 0..40 {
        run.frames(20);
        let sea = run.app.world().resource::<Water>().world.sample(&ws, at(-110.0, 0.0)).expect("sea offshore");
        assert!(sea.kind == WaterKind::Ocean && sea.depth.is_finite() && sea.depth > 8.0, "{sea:?}");
        (lo, hi) = (lo.min(sea.height), hi.max(sea.height));
    }
    assert!(hi - lo > 0.2, "a swell: {lo:.2} .. {hi:.2}");
    // The shore is worked out beside the game (a thread: real time, not frames).
    let has_shore = |run: &Run| run.app.world().resource::<Water>().world.get(&ws).is_some_and(|w| w.shore().is_some());
    for _ in 0..600 {
        if has_shore(&run) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
        run.frames(1);
    }
    assert!(has_shore(&run), "no shore");
    assert!(run.app.world().resource::<Water>().world.sample(&ws, at(20.0, 10.0)).is_none(), "the sand is dry");
    assert!(run.app.world().resource::<Water>().world.get(&ws).is_some_and(|w| w.solids().is_some()), "the pier's posts stand in it");
    let world = run.app.world_mut();
    assert_eq!(world.query::<&sf_water_bevy::OceanSurface>().iter(world).count(), 1, "one sea is drawn");
}

/// Its water stands in shapes: straight on from the start, up the stairs, one is in a pool five metres up; the room on the
/// basin's floor is dry.
#[test]
fn one_climbs_into_a_raised_pool_and_the_room_under_water_is_dry() {
    use sf_water::WaterQuery;
    use sf_water_host_bevy::Water;
    let level = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../bevyrrowind/base/levels/raised-water.ron");
    let content = Content::load(utf8(&level)).expect("it loads");
    assert!(!content.left_out.iter().any(|l| l.contains("volumes") || l.contains("dry")), "{:#?}", content.left_out);
    let mut run = Run::new(content);
    run.frames(60);
    assert!(run.until(&[KeyCode::KeyW], 900, |r| r.feet().z < -2.5), "it gets no further than {}", run.feet());
    run.frames(120);
    let feet = run.feet();
    assert!(feet.y > 2.9 && feet.y < 4.5, "it floats in the high pool, not at {feet}");
    let water = run.app.world().resource::<Water>();
    let ws = sf_world::WorldspaceId::new("raised-water");
    let at = |x: f32, y: f32, z: f32| water.world.sample(&ws, WorldPos::new(IVec3::ZERO, Vec3::new(x, y, z)));
    let chute = at(-3.0, 2.0, -6.0).expect("the chute");
    assert!((chute.height - 2.5).abs() < 0.01 && chute.velocity.x > 2.0);
    assert!(at(15.0, -5.0, 0.0).is_none() && at(12.0, -5.0, 0.0).is_none(), "the room and its door");
    assert!(at(10.0, -5.0, 0.0).is_some(), "before the door");
}
