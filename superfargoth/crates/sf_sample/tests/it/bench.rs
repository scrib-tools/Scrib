//! The benchmark (`--bench <name>`), without a window: made-up ones from a mod's folder, and the shipped one for a few frames.

use std::path::Path;

use bevy::app::AppExit;
use bevy::ecs::schedule::{Schedules, SystemSet};
use bevy::window::{PresentMode, PrimaryWindow};
use sf_camera_bevy::PlayerCamera;
use sf_combat_bevy::Combatant;
use sf_diag_bevy::{DiagReport, DiagScenario, DiagSystems, FramePhasePlugin, SfDiagPlugin};
use sf_interaction_bevy::Lights;
use sf_records::RecordId;
use sf_sample::{Creature, Feel, Item, Person, Standing};
use tempfile::TempDir;

use super::save::files;
use super::*;

/// A hall of `count` columns and rows of posts, with a stone and a person beside each.
fn level(count: u32) -> String {
    format!(
        r#"(name: "hall", cameras: [(name: "c", eye: (0, 5, 9), target: (0, 0, 0))], spawns: [(name: "start", at: (0, 0.2, 8))],
        objects: [(name: "floor", shape: Ground(size: (60, 60)), at: (0, 0, 0))],
        repeat: [(name: "post", count: ({count}, {count}), spacing: (6, 6), stray: 1, turned: true, seed: 3,
            objects: [(name: "wood", shape: Cylinder(radius: 0.2, height: 2), at: (0, 0, 0))],
            placed: [(id: "sample/stone", at: (1, 0, 0)), (id: "sample/ann", at: (-1, 0, 0))])])"#
    )
}

/// Half a second of warm-up, then one second along 10 m.
pub(super) const WAY: &str = r#"(level: "hall", warmup: (seconds: 0.5, frames: 10),
    measure: (kind: "path", speed: 10, keyframes: [(position: (0, 2, 20)), (position: (0, 2, 15)), (position: (0, 2, 10))]))"#;

/// A mod with that level and these benchmarks.
pub(super) fn hall(benchmarks: &[(&str, &str)]) -> TempDir {
    let folder = TempDir::new().expect("a folder");
    let put = |path: &str, text: &str| {
        let path = folder.path().join(path);
        std::fs::create_dir_all(path.parent().expect("it is in a folder")).expect("folders");
        std::fs::write(path, text).expect("it is written");
    };
    put("mod.toml", "id = \"hall\"\nname = \"Hall\"\nversion = \"0.1.0\"\n\n[content]\nassets = [\"assets\"]\n");
    put("assets/levels/hall.ron", &level(3));
    for (name, text) in benchmarks {
        put(&format!("assets/benchmarks/{name}.ron"), text);
    }
    folder
}

fn load(folder: &Path, name: &str) -> Result<Content, String> {
    Content::load_benchmark(Some(folder), name).map_err(|e| e.to_string())
}

impl Run {
    /// Runs until the game ends itself, at most `most` frames; the frames it took.
    pub(super) fn play_out(&mut self, most: u32) -> (AppExit, u32) {
        for n in 1..=most {
            self.app.update();
            if let Some(exit) = self.app.should_exit() {
                return (exit, n);
            }
        }
        panic!("it does not end within {most} frames");
    }

    fn camera(&mut self) -> Vec3 {
        let world = self.app.world_mut();
        world.query_filtered::<&Transform, With<PlayerCamera>>().single(world).expect("one camera").translation
    }

    fn count<C: Component>(&mut self) -> usize {
        let world = self.app.world_mut();
        world.query::<&C>().iter(world).count()
    }

    /// The systems that measure and fly the camera, in every schedule.
    fn systems_of_diag(&self) -> usize {
        let sets = [DiagSystems::Boundary.intern(), DiagSystems::ApplyPose.intern()];
        let schedules = self.app.world().resource::<Schedules>();
        schedules.iter().flat_map(|(_, s)| sets.iter().filter_map(|set| s.graph().systems_in_set(*set).ok())).flatten().count()
    }
}

/// Warm-up, the way, the report and its table of frames, and out, all by itself: no key, no menu though one was asked for, no save.
#[test]
fn a_benchmark_measures_its_way_writes_its_report_and_ends() {
    let (hall, user) = (hall(&[("walk", WAY)]), TempDir::new().expect("a folder"));
    let content = load(hall.path(), "walk").expect("it is sound");
    assert_eq!(content.level.objects.len(), 1 + 9);
    let mut run = Run::built(content, Some(user.path()), true, |_| {});
    run.frames(5);
    assert!((run.camera() - Vec3::new(0.0, 2.0, 20.0)).length() < 1e-3, "it waits at the start of the way");
    let (exit, _) = run.play_out(600);
    assert_eq!(exit, AppExit::Success);
    assert!((run.camera().z - 10.0).abs() < 0.2, "the camera is at the end of the way: {}", run.camera());

    let report = run.app.world().resource::<DiagReport>();
    let frames = report.report.frames.as_ref().expect("it was measured").stats.count;
    // One second at the test's 60 frames a second; the frame that shows the end is measured too.
    assert!((60..=63).contains(&frames), "{frames} frames");
    for (key, value) in [("level", "hall"), ("game", "hall")] {
        assert_eq!(report.report.meta.get(key).map(String::as_str), Some(value));
    }
    let place = user.path().join("mods/hall/benchmarks");
    let csv = std::fs::read_to_string(place.join("walk.csv")).expect("the frames are written");
    assert_eq!(csv.lines().filter(|l| l.starts_with(|c: char| c.is_ascii_digit())).count(), frames as usize);
    assert_eq!(files(user.path()), ["walk.csv", "walk.json", "walk.md", "walk.warmup.csv"].map(|f| place.join(f)), "nothing else is written");
}

/// Its window has the size of the file and does not wait for the screen; closed before the end, the run has failed and left nothing.
#[test]
fn a_benchmark_closed_before_its_end_has_failed() {
    let (hall, user) = (hall(&[("walk", &WAY.replace("(level", "(resolution: Some((640, 360)), level"))]), TempDir::new().expect("a folder"));
    let mut run = Run::saving(load(hall.path(), "walk").expect("it is sound"), Some(user.path()));
    let world = run.app.world_mut();
    let (id, window) = world.query_filtered::<(Entity, &Window), With<PrimaryWindow>>().single(world).expect("a window");
    assert_eq!((window.physical_width(), window.physical_height(), window.present_mode), (640, 360, PresentMode::AutoNoVsync));
    run.frames(10);
    run.app.world_mut().despawn(id);
    let (exit, frames) = run.play_out(5);
    assert!(exit.is_error() && frames <= 2, "{exit:?} after {frames} frames");
    assert!(files(user.path()).is_empty());
}

/// What the player chose in the options, kept beside the saves, is not there while it measures, and is still there afterwards.
#[test]
fn kept_options_do_not_touch_a_benchmark() {
    const DISTANCE: &str = "sample.camera.distance_m";
    let far = |run: &Run| run.app.world().resource::<Feel>().distance;
    let (hall, user) = (hall(&[("walk", WAY)]), TempDir::new().expect("a folder"));
    let play = || Run::saving(Content::load_mod(hall.path(), "hall").expect("it is sound"), Some(user.path()));
    let mut run = play();
    run.frames(60);
    let own = far(&run);
    run.open_options(3);
    run.step_row(DISTANCE, KeyCode::ArrowRight);
    run.close_all();
    let chosen = far(&run);
    assert!((chosen - own).abs() > 0.1, "the row moved it");
    drop(run);
    let kept: Vec<_> = files(user.path()).into_iter().map(|f| (std::fs::read(&f).expect("a file"), f)).collect();
    assert!((far(&play()) - chosen).abs() < 1e-6, "played, it is as the player chose");

    let mut run = Run::saving(load(hall.path(), "walk").expect("it is sound"), Some(user.path()));
    assert!((far(&run) - own).abs() < 1e-6, "measured, it is as the game has it");
    assert_eq!(run.play_out(600).0, AppExit::Success);
    for (bytes, file) in kept {
        assert_eq!(std::fs::read(&file).expect("still there"), bytes, "{}", file.display());
    }
}

/// A name that is not there, and a file that is wrong, stop it by name; the message says what there is, a mod's own too.
#[test]
fn a_wrong_benchmark_is_named() {
    let broken = [
        ("walk", WAY.to_owned()),
        ("nowhere", WAY.replace("\"hall\"", "\"attic\"")),
        ("still", WAY.replace("speed: 10", "speed: 0")),
        ("odd", WAY.replace("level:", "pace: 3, level:")),
    ];
    let hall = hall(&broken.each_ref().map(|(name, text)| (*name, text.as_str())));
    let wrong = |name: &str| load(hall.path(), name).err().expect("it is refused");
    assert_eq!(wrong("wlak"), "no benchmark named `wlak`; there are: nowhere, odd, still, street, town, walk");
    assert!(wrong("nowhere").contains("levels/attic.ron: no such file"), "{}", wrong("nowhere"));
    assert!(wrong("still").starts_with("benchmarks/still.ron: ") && wrong("still").contains("speed"), "{}", wrong("still"));
    assert!(wrong("odd").contains("benchmarks/odd.ron") && wrong("odd").contains("pace"), "{}", wrong("odd"));
    assert!(Content::load_benchmark(None, "walk").is_err(), "the sample has none of the mod's");
}

/// A game that is not measured has nothing of it: no plugin, no system, no resource.
#[test]
fn without_a_benchmark_nothing_measures() {
    let hall = hall(&[("walk", WAY)]);
    let played = Run::new(Content::load_mod(hall.path(), "hall").expect("it is sound"));
    assert_eq!(played.systems_of_diag(), 0);
    assert!(!played.app.is_plugin_added::<SfDiagPlugin>() && !played.app.is_plugin_added::<FramePhasePlugin>());
    assert!(!played.app.world().contains_resource::<DiagScenario>());
    let measured = Run::new(load(hall.path(), "walk").expect("it is sound"));
    assert_eq!(measured.systems_of_diag(), 3, "the count finds them when they are there");
}

/// The shipped one from start to end: what its level says is in the world, the lanterns are lit, and the player is left alone.
#[test]
fn the_shipped_benchmark_runs() {
    let content = Content::load_benchmark(None, "town").expect("the sample's files load");
    assert!(content.warnings.is_empty(), "{:?}", content.warnings);
    let of = |kind: fn(&Content, &str) -> bool| content.level.placed.iter().filter(|p| kind(&content, &p.id)).count();
    let people = of(|c, p| c.records.get::<Person>(&RecordId::new(p)).is_some());
    let creatures = of(|c, p| c.records.get::<Creature>(&RecordId::new(p)).is_some());
    let items = of(|c, p| c.records.get::<Item>(&RecordId::new(p)).is_some());
    assert_eq!((content.level.objects.len(), items, people, creatures), (1976, 208, 72, 52), "sample.md, \"Benchmark\", has the numbers");
    let user = TempDir::new().expect("a folder");
    let mut run = Run::saving(content, Some(user.path()));
    let (exit, frames) = run.play_out(20_000);
    println!("the shipped benchmark, without a window: {frames} frames");
    assert_eq!(exit, AppExit::Success);
    assert!(run.grounded());
    let health = run.app.world().get::<Combatant>(run.player).expect("the player fights").fighter.vitals.health;
    assert!(health.cur >= health.max, "something found the player: {health:?}");
    assert_eq!((run.count::<Standing>(), run.count::<Creature>()), (72, 52));
    let lights = run.app.world().resource::<Lights>();
    assert_eq!((lights.len(), lights.iter().filter(|(_, l)| l.state.lit).count()), (64 + 49, 49));
}
