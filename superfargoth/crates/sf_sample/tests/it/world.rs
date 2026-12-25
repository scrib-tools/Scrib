//! A generated world in the sample: a small one is made, opened from its folder, stood on and walked across.

use std::path::{Path, PathBuf};

use bevy::render::RenderPlugin;
use bevy::render::settings::{RenderCreation, WgpuSettings};
use bevy::window::ExitCondition;
use sf_action_bevy::AwaitingGround;
use sf_world::Level;
use sf_world_bevy::big_space::prelude::{CellCoord, FloatingOrigin};
use sf_world_bevy::{ActiveWorldspace, Streaming};
use sf_worldgen::world::{WorldRequest, run_world};

use super::*;

/// As `sf_world_host_bevy`'s own test, but low hills: with 200 m of relief slopes of 45 degrees stop a straight walk.
const RECIPE: &str = "format = 1\nname = \"Small Walk\"\nseed = 5\nextent_m = [1600, 1600]\nspacing_m = 16\nsea_level_m = 0\n\
    geology = \"rocks.toml\"\nspecies = \"plants.toml\"\nstart_m = [300, 0]\n[values]\n\"world.margin_m\" = 300\n\"world.young_steps\" = 80\n\
    [ground]\nrelief_m = 40\n[coast]\nsea = [[[-3000, -3000], [-500, -3000], [-500, 3000], [-3000, 3000]]]\n";

/// Frames until the ground has to be there: other threads make it, so each also waits a little.
const PATIENCE: u32 = 6000;

fn made(tmp: &Path) -> PathBuf {
    let worlds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../base/framework/worldgen/worlds");
    std::fs::write(tmp.join("small.toml"), RECIPE).expect("written");
    for (from, to) in [("skerry_sound.geology.toml", "rocks.toml"), ("skerry_sound.species.toml", "plants.toml")] {
        std::fs::copy(worlds.join(from), tmp.join(to)).expect("copied");
    }
    let dir = tmp.join("small-walk");
    run_world(&WorldRequest { recipe: tmp.join("small.toml"), seed: None, out: dir.clone(), sets: Vec::new(), bare: false }).expect("a world");
    dir
}

/// The sample in `content`'s world, with the render plugins but no graphics card: the drawn terrain feeds the solid one.
fn open(content: Content) -> Run {
    let mut app = App::new();
    let render = RenderPlugin { render_creation: RenderCreation::Automatic(Box::new(WgpuSettings { backends: None, ..WgpuSettings::default() })), ..RenderPlugin::default() };
    let window = WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..WindowPlugin::default() };
    app.add_plugins(content.styles())
        .add_plugins(DefaultPlugins.set(render).set(window).disable::<bevy::winit::WinitPlugin>().disable::<TransformPlugin>().disable::<bevy::log::LogPlugin>())
        .add_plugins((SamplePlugin::new(content).expect("the files are sound"), HudPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / f64::from(TICK_HZ))));
    app.finish();
    app.cleanup();
    app.update();
    let (player, hud) = (Run::find_player(&mut app), Run::find_hud(&mut app));
    Run { app, player, hud }
}

impl Run {
    fn held_back(&self) -> bool {
        self.app.world().get::<AwaitingGround>(self.player).is_some()
    }

    /// The cells near enough to be solid; those further off are only drawn.
    fn cells(&self) -> std::collections::BTreeSet<[i32; 3]> {
        let ws = self.app.world().resource::<ActiveWorldspace>().0.clone().expect("a world");
        self.app.world().resource::<Streaming>().scheduler().resident(&ws).filter(|(_, level)| *level >= Level::Active).map(|(cell, _)| cell.to_array()).collect()
    }
}

#[test]
fn a_generated_world_is_stood_on_and_walked_across() {
    let tmp = tempfile::tempdir().expect("a folder");
    let content = Content::load(made(tmp.path()).to_str().expect("a plain path")).expect("it opens");
    let world = content.world.clone().expect("it is a world");
    assert_eq!(content.level.name, "small-walk");
    let off = |feet: Vec3| feet.y - world.tiles.height(f64::from(feet.x), f64::from(feet.z), 0);

    let mut run = open(content);
    assert!(run.held_back(), "it falls before there is ground");
    for _ in 0..PATIENCE {
        run.frames(1);
        if !run.held_back() {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(!run.held_back(), "no ground came");
    run.frames(120);
    let start = run.feet();
    assert!(run.grounded() && off(start).abs() < 1.0, "stands at {start}, {} m off the ground", off(start));

    // Far enough for the origin to move along and for cells to come and go.
    let (cells, origin) = (run.cells(), camera_cell(&mut run));
    run.key(KeyCode::KeyW, true);
    run.key(KeyCode::ShiftLeft, true);
    let mut worst = 0.0f32;
    for _ in 0..PATIENCE {
        run.frames(1);
        worst = worst.min(off(run.feet()));
        if run.feet().distance(start) > 300.0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let end = run.feet();
    assert!(end.distance(start) > 300.0, "got from {start} only to {end}");
    assert!(worst > -1.5, "{worst} m under the ground on the way");
    assert_ne!(origin, camera_cell(&mut run), "the origin floats with the camera");
    let now = run.cells();
    assert!(cells.difference(&now).next().is_some() && now.difference(&cells).next().is_some(), "solid ground comes and goes: {cells:?}, then {now:?}");
    // Drawn where it is: the body's own cell and place are the mover's.
    let of = run.app.world().entity(run.player);
    let (cell, at) = (of.get::<CellCoord>().expect("a cell"), of.get::<Transform>().expect("a place"));
    let drawn = WorldPos::ORIGIN.delta_f32(sf_world_bevy::from_grid(cell, at));
    assert!(drawn.distance(end) < 1.0, "drawn at {drawn}, stands at {end}");
}

fn camera_cell(run: &mut Run) -> [i32; 3] {
    let cell = *run.app.world_mut().query_filtered::<&CellCoord, With<FloatingOrigin>>().single(run.app.world()).expect("one origin");
    [cell.x, cell.y, cell.z]
}

#[test]
fn a_folder_that_is_no_world_says_so() {
    let tmp = tempfile::tempdir().expect("a folder");
    let error = |level: &Path| Content::load(level.to_str().expect("a plain path")).err().expect("nothing to open").to_string();
    assert!(error(tmp.path()).contains("no such file"));
    std::fs::write(tmp.path().join("world.json"), "{}").expect("written");
    assert!(error(tmp.path()).contains(&tmp.path().display().to_string()));
}
