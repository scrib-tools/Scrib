//! A benchmark (`benchmarks/<name>.ron`): the camera flies a fixed way through a level while `sf_diag` measures, writes its report
//! and ends the game. The game itself runs as always, but knows nothing of who plays it: no saves, no kept options, one seed.
//! One without a way can compare two values of a number in one run ([`Benchmark::compare`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy::render::diagnostic::RenderDiagnosticsPlugin;
use bevy::render::renderer::RenderAdapterInfo;
use bevy::window::{ExitCondition, PresentMode, PrimaryWindow, WindowResolution};
use bevy::winit::{UpdateMode, WinitSettings};
use serde::Deserialize;
use sf_camera_bevy::{CameraSystems, PlayerCamera};
use sf_coords::WorldPos;
use sf_devpanel_bevy::flip_ab;
use sf_diag::flip_ab::AbSchedule;
use sf_diag::{Gate, Measure, Scenario, ScenarioRun, Tolerance, Warmup};
use sf_diag_bevy::{DiagReport, DiagSettings, DiagSystems, FlyThroughPose, FramePhasePlugin, SfDiagPlugin};
use sf_mods::ModId;
use sf_vfs::{Vfs, VfsPath};
use sf_world_bevy::big_space::prelude::CellCoord;
use sf_world_bevy::to_grid;

/// Every file here is a benchmark.
const FOLDER: &str = "benchmarks/";
/// Where the reports go, below the saves' folder.
const REPORTS: &str = "benchmarks"; // content: code (a folder this module writes)

/// A benchmark's file.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    /// `levels/<level>.ron`; with `.ron` at its end a file anywhere (`Content::load_benchmark`).
    level: String,
    /// The window, in pixels; without it, the one the game opens.
    #[serde(default)]
    resolution: Option<(u32, u32)>,
    #[serde(default)]
    warmup: Warmup,
    measure: Measure,
    /// What a run has to keep to pass; without any, every run that writes its report does.
    #[serde(default)]
    gates: Vec<Gate>,
    /// A frame this many times as long as the middle one is a spike.
    #[serde(default = "spike")]
    spike_factor: f64,
}

fn spike() -> f64 {
    1.5 // tunables: const (`sf_diag`'s own default; the file can say another)
}

/// A benchmark that was read and checked.
#[derive(Clone, Debug)]
pub struct Benchmark {
    pub(crate) level: String,
    resolution: Option<(u32, u32)>,
    scenario: Scenario,
    ab: Vec<AbSchedule>,
}

/// The benchmarks there are, by name.
fn names(vfs: &Vfs) -> Vec<String> {
    let mut all: Vec<_> = vfs.paths().filter_map(|p| Some(p.as_str().strip_prefix(FOLDER)?.strip_suffix(".ron")?.to_owned())).collect();
    all.sort();
    all
}

impl Benchmark {
    /// # Errors
    /// There is none of that name (it says which there are), or its file is wrong.
    pub(crate) fn read(vfs: &Vfs, name: &str) -> Result<Self, String> {
        let there = names(vfs);
        if !there.iter().any(|n| n == name) {
            return Err(format!("no benchmark named `{name}`; there are: {}", there.join(", ")));
        }
        let path = format!("{FOLDER}{name}.ron");
        let wrong = |e: &dyn std::fmt::Display| format!("{path}: {e}");
        let bytes = VfsPath::new(&path).map_err(|e| wrong(&e)).and_then(|p| vfs.read(&p).map_err(|e| wrong(&e)))?;
        let file: File = ron::de::from_bytes(&bytes).map_err(|e| wrong(&e))?;
        if file.resolution.is_some_and(|(w, h)| w == 0 || h == 0) {
            return Err(wrong(&"resolution must be > 0"));
        }
        let scenario = Scenario {
            name: name.to_owned(),
            warmup: file.warmup,
            measure: file.measure,
            gates: file.gates,
            spike_factor: file.spike_factor,
            tolerance: Tolerance::default(),
            ab: None,
            // The sample has no quality levels to give a budget to.
            budgets: BTreeMap::new(),
            level_gates: BTreeMap::new(),
        };
        ScenarioRun::new(scenario.clone()).map_err(|e| wrong(&e))?;
        Ok(Self { level: file.level, resolution: file.resolution, scenario, ab: Vec::new() })
    }

    /// Goes back and forth between two values while it measures, instead of the time or the frames of its file: `ab` is
    /// `name=A,B` each, one after another. `set` is what the command line sets, which can change how long each value lasts.
    ///
    /// # Errors
    /// Something that is no `name=A,B`, or a benchmark with a way: the two would be measured at different places.
    fn compare(&mut self, ab: &[String], set: &[String]) -> Result<(), String> {
        let specs = flip_ab::specs(None, ab, None, None, None)?;
        self.ab = flip_ab::schedules(&specs, set)?;
        if self.ab.is_empty() {
            return Ok(());
        }
        flip_ab::fit_scenario(&mut self.scenario, &self.ab, false)
    }

    /// Its window: as many pixels as the file says whatever the desktop's scaling, and frames as fast as they come.
    pub(crate) fn window(&self) -> WindowPlugin {
        let mut window = Window { present_mode: PresentMode::AutoNoVsync, ..default() };
        if let Some((w, h)) = self.resolution {
            window.resolution = WindowResolution::new(w, h).with_scale_factor_override(1.0);
        }
        // Closed before the end, it has measured nothing: `given_up` ends it.
        WindowPlugin { primary_window: Some(window), exit_condition: ExitCondition::DontExit, ..default() }
    }
}

impl crate::Content {
    /// The benchmark compares two values of a number, `name=A,B` each. [`crate::DevTools`], given the same `set`, does the changing.
    ///
    /// # Errors
    /// There is no benchmark, it flies a way, or something is no `name=A,B`. A number the game refuses ends its start.
    pub fn compare(&mut self, ab: &[String], set: &[String]) -> Result<(), String> {
        if ab.is_empty() {
            return Ok(());
        }
        self.benchmark.as_mut().ok_or("--ab needs --bench <name>")?.compare(ab, set)
    }
}

/// Runs `benchmark` from the start of the game; its report goes below `folder`.
pub(crate) fn add(app: &mut App, benchmark: Benchmark, folder: Option<&Path>, game: Option<&ModId>) {
    let mut settings = DiagSettings {
        output_dir: folder.map_or_else(|| PathBuf::from(REPORTS), |f| crate::save::place(f, game).join(REPORTS)),
        exit_on_finish: true,
        // `follow` does it, after the player's camera had its say.
        apply_transform: false,
        ..default()
    };
    settings.meta.insert("level".to_owned(), benchmark.level);
    settings.meta.insert("game".to_owned(), game.map_or("sample", ModId::as_str).to_owned());
    settings.meta.insert("build".to_owned(), if cfg!(debug_assertions) { "dev" } else { "release" }.to_owned());
    if !benchmark.ab.is_empty() {
        settings.meta.insert("ab".to_owned(), benchmark.ab.iter().map(AbSchedule::describe).collect::<Vec<_>>().join("; "));
    }
    settings.ab = benchmark.ab;
    let diag = SfDiagPlugin::new(settings).with_scenario(benchmark.scenario).expect("checked when it was read");
    app.add_plugins((diag, FramePhasePlugin))
        .add_systems(PostUpdate, follow.in_set(DiagSystems::ApplyPose).after(CameraSystems::Rig).before(TransformSystems::Propagate))
        .add_systems(Update, (tell.run_if(resource_added::<DiagReport>), given_up));
}

/// What a benchmark needs of the window and the renderer: no waiting while another window is in front, and the graphics card's times.
pub(crate) fn add_view(app: &mut App) {
    app.add_plugins(RenderDiagnosticsPlugin)
        .insert_resource(WinitSettings { focused_mode: UpdateMode::Continuous, unfocused_mode: UpdateMode::Continuous })
        .add_systems(Update, describe);
}

/// The player's camera flies the way of the file. The player stands where the level starts.
fn follow(pose: Res<FlyThroughPose>, mut cameras: Query<(&mut Transform, Option<&mut CellCoord>), With<PlayerCamera>>) {
    let Some(pose) = pose.0 else { return };
    for (mut camera, cell) in &mut cameras {
        *camera = Transform::from_translation(pose.position.as_vec3()).with_rotation(pose.rotation.as_quat());
        // Where the origin floats, its place is counted from its own cell.
        if let Some(mut cell) = cell {
            let (own, at) = to_grid(WorldPos::from_f64(pose.position));
            *cell = own;
            camera.translation = at.translation;
        }
    }
}

/// The graphics card and the window as they came to be, for the report.
fn describe(adapter: Option<Res<RenderAdapterInfo>>, windows: Query<&Window, (With<PrimaryWindow>, Changed<Window>)>, mut settings: ResMut<DiagSettings>) {
    let Ok(window) = windows.single() else { return };
    settings.meta.insert("resolution".to_owned(), format!("{}x{}", window.physical_width(), window.physical_height()));
    settings.meta.insert("present".to_owned(), format!("{:?}", window.present_mode));
    if let Some(gpu) = adapter {
        settings.meta.insert("gpu".to_owned(), format!("{} ({:?}, {})", gpu.name, gpu.backend, gpu.driver_info));
    }
}

/// The window was closed before the end: there is no report, so the run has failed.
fn given_up(mut closed: RemovedComponents<PrimaryWindow>, report: Option<Res<DiagReport>>, mut exit: MessageWriter<AppExit>) {
    if closed.read().count() > 0 && report.is_none() {
        eprintln!("the benchmark was closed before its end: no report");
        exit.write(AppExit::error());
    }
}

fn tell(report: Res<DiagReport>, settings: Res<DiagSettings>) {
    println!("{}", report.report.summary());
    for file in [&report.markdown, &report.json, &report.csv].into_iter().flatten() {
        println!("{}", file.display());
    }
    if !settings.ab.is_empty() {
        println!("{}", settings.output_dir.join("ab.md").display());
    }
    for error in &report.errors {
        eprintln!("{error}");
    }
}
