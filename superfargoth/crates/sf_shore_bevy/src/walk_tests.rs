//! The 40 m walk (audit 2026-12-20 "moving window", brief item 2): in the real renderer, the camera walks 40 m along
//! a straight beach shaped as the Swash test level (1:10 underwater, 1:8.5 foreshore, sea from -x) in 5 m steps. The
//! window moves several times; after each move the new strips carry the land (GPU bed, sand scene map, CPU bed and rim
//! targets equal a fresh build of the moved grid), the readback surface of the moved grid holds water at the sea level
//! with no NaN, the map weight stays 1, the warm-up does not restart and the wet edge keeps moving. Then a floating
//! origin shift (eye unchanged in world space) moves nothing.
//!
//! The readback surface stands in for the composed water map: `motion_tests` proves the map equals it (98 % of wet
//! texels within 1 cm). The level here is drawn without a terrain (the CPU strip path, sand scene included); the
//! terrain path's CPU share (`strip_fill_objects`) is timed on the same moves.
//!
//! This test needs a real GPU: without one it FAILS (set `CI` to skip it on a runner without a GPU).

#![allow(clippy::too_many_lines)]

use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::settings::WgpuSettings;
use bevy::render::{RenderApp, RenderPlugin};
use bevy::window::ExitCondition;
use glam::{DVec2, IVec3};
use sf_level::Level;
use sf_shore::window::WindowState;
use sf_shore::{LevelCoast, RimTargets, ShoreSettings, ShoreSetup, StripFill, entering_rects};
use sf_tunables::SetBy;
use sf_tunables_bevy::Tunables;
use sf_water_bevy::foam_swash::WaterFoamLook;
use sf_water_bevy::{WaterFrame, WaterLocalSwell};

use crate::render::{ShoreFrameOut, test_read_bed, test_rim, test_shift_count, test_solver_alive, test_window};
use crate::{ShoreLevel, ShorePlugin};

/// The Swash test level's beach (`swash-lab.ron` land, the same course points), drawn without a terrain.
const BEACH: &str = r#"
(
    name: "walk-beach",
    cameras: [(name: "c", eye: (3, 1.7, 0), target: (-8, 0, 0))],
    sea: Some((level: 0, wind: 5, toward: (1, 0), cell: 1)),
    land: (
        at: (-60, 0), size: (360, 320), height: 2, cell: 0.5,
        shapes: [
            Course(bank: 0.002, points: [
                (at: (-240, 0), bed: -11.2, half: 200), (at: (-183, 0), bed: -11.2, half: 200),
                (at: (-140, 0), bed: -9.0, half: 200), (at: (-100, 0), bed: -6.2, half: 200),
                (at: (-70, 0), bed: -4.0, half: 200), (at: (-50, 0), bed: -2.8, half: 200),
                (at: (-40, 0), bed: -2.35, half: 200), (at: (-33, 0), bed: -2.2, half: 200),
                (at: (-30, 0), bed: -2.17, half: 200), (at: (-26, 0), bed: -2.06, half: 200),
                (at: (-22, 0), bed: -1.90, half: 200), (at: (-18, 0), bed: -1.66, half: 200),
                (at: (-14, 0), bed: -1.37, half: 200), (at: (-10, 0), bed: -1.03, half: 200),
                (at: (-6, 0), bed: -0.62, half: 200), (at: (-4, 0), bed: -0.42, half: 200),
                (at: (-2, 0), bed: -0.22, half: 200), (at: (0, 0), bed: 0, half: 200),
                (at: (2, 0), bed: 0.21, half: 200), (at: (4, 0), bed: 0.38, half: 200),
                (at: (6, 0), bed: 0.52, half: 200), (at: (8.5, 0), bed: 0.65, half: 200),
                (at: (12, 0), bed: 0.78, half: 200), (at: (20, 0), bed: 1.3, half: 200),
                (at: (40, 0), bed: 1.7, half: 200), (at: (60, 0), bed: 2.0, half: 200),
            ]),
        ],
    ),
)
"#;

/// Depth over which a readback sample counts as wet, m.
const WET: f32 = 0.005; // tunables: const (test threshold)

/// The GPU this test needs: a real adapter with `FLOAT32_FILTERABLE`. Without one the test fails, unless `CI` is set
/// (a runner without a GPU), where it prints a loud line and skips.
fn real_gpu(what: &str) -> Option<wgpu::AdapterInfo> {
    let adapter = crate::gpu_tests::adapter();
    let ok = adapter.as_ref().filter(|a| a.get_info().device_type != wgpu::DeviceType::Cpu && a.features().contains(wgpu::Features::FLOAT32_FILTERABLE));
    if let Some(a) = ok {
        return Some(a.get_info());
    }
    let found = adapter.map(|a| a.get_info().name);
    assert!(std::env::var_os("CI").is_some(), "{what} needs a GPU with FLOAT32_FILTERABLE; found {found:?} (set CI to skip)");
    eprintln!("!!!!!!!! {what}: NO GPU ({found:?}), SKIPPED because CI is set !!!!!!!!");
    None
}

/// The wet edge along the transect at `z`: the landward end of the wet run that starts at the seaward side.
fn wet_edge(level: &ShoreLevel, z: f64) -> Option<f64> {
    let surface = level.surface.as_ref()?;
    let mut edge = None;
    let mut x = -30.0;
    while x < 20.0 {
        let s = surface.at(DVec2::new(x, z))?;
        if s.depth > WET {
            edge = Some(x);
        } else if edge.is_some() {
            break;
        }
        x += 0.05;
    }
    edge
}

#[test]
fn a_40_m_walk_along_the_beach_moves_the_window_and_keeps_the_sea() {
    let began = Instant::now();
    let Some(info) = real_gpu("the 40 m walk") else { return };
    eprintln!("walk: on {:?} ({:?}, {:?})", info.name, info.device_type, info.backend);
    let level = Level::parse(BEACH).expect("the walk beach parses");
    let host = LevelCoast::from_level(&level).expect("it has a sea");
    let (sea, toward) = (host.sea_level, host.toward);
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { render_creation: WgpuSettings { backends: Some(info.backend.into()), ..default() }.into(), ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins(ShorePlugin);
    app.insert_resource(crate::ShoreCoast::new(host));
    app.insert_resource(WaterFrame::default());
    {
        let mut store = app.world_mut().resource_mut::<Tunables>();
        let id = store.id_of(&sf_shore::tunables::WINDOW_FADE_S).expect("registered");
        store.write(id, 0.5_f32, SetBy::User).expect("in range");
    }
    let settings = ShoreSettings::read(&mut app.world_mut().resource_mut::<Tunables>().0).expect("reads");
    let eye_at = |z: f32| Vec3::new(3.0, 1.7, z);
    let cam = app
        .world_mut()
        .spawn((Camera::default(), Camera3d::default(), bevy_camera::RenderTarget::None { size: UVec2::ONE }, GlobalTransform::from_translation(eye_at(0.0))))
        .id();
    app.finish();
    app.cleanup();

    // Engage, warm up (Swash's 24 s, spread over frames), fade in to weight 1, first readback.
    let begin = Instant::now();
    while begin.elapsed() < Duration::from_secs(180) {
        app.update();
        let out = app.world().resource::<ShoreFrameOut>();
        if out.weight >= 1.0 && test_solver_alive(app.sub_app(RenderApp).world()) && app.world().resource::<ShoreLevel>().surface.is_some() {
            break;
        }
    }
    assert_eq!(app.world().resource::<ShoreFrameOut>().weight, 1.0, "faded in");
    let (state, warm_done, ..) = test_window(app.world()).expect("a window");
    assert_eq!(state, WindowState::Live);
    let engaged = began.elapsed();
    assert_eq!(test_shift_count(app.sub_app(RenderApp).world()), 0, "no move before the walk");

    let cells = settings.cells;
    let (mut moves, mut worst_frame, mut worst_objects) = (0u32, Duration::ZERO, Duration::ZERO);
    let (mut worst_bed, mut worst_gpu_bed, mut worst_scene) = (0.0f32, 0.0f32, 0.0f32);
    let mut strip_samples = 0usize;
    let mut edges: Vec<f64> = Vec::new();
    let mut gen_seen = app.world().resource::<ShoreFrameOut>().grid_gen;
    for step in 1..=8u32 {
        let z = 5.0 * step as f32;
        app.world_mut().entity_mut(cam).insert(GlobalTransform::from_translation(eye_at(z)));
        // Pending: a move's checks wait for its readback in the moved frame.
        let mut pending: Option<sf_shore::ShoreFrame> = None;
        let step_began = Instant::now();
        while step_began.elapsed() < Duration::from_millis(1500) || pending.is_some() {
            assert!(step_began.elapsed() < Duration::from_secs(30), "step {step}: the moved grid's readback never arrived");
            let t0 = Instant::now();
            app.update();
            let dt = t0.elapsed();
            let out = app.world().resource::<ShoreFrameOut>();
            assert_eq!(out.weight, 1.0, "the map weight stays 1 across the walk (step {step})");
            let (state, warm, ..) = test_window(app.world()).expect("a window");
            assert_eq!(state, WindowState::Live, "the window stays live (step {step})");
            assert!((warm - warm_done).abs() < 1e-6, "the warm-up does not restart: {warm} vs {warm_done}");
            if out.grid_gen != gen_seen {
                gen_seen = out.grid_gen;
                moves += 1;
                worst_frame = worst_frame.max(dt);
                let shift = out.shift.expect("a move publishes its shift");
                let frame = out.grid_frame.expect("a grid frame");
                // CPU: the bed copy and the rim targets equal a fresh build of the moved grid.
                let fresh_bed = StripFill::full_bed(&level, &frame, cells, sea);
                let rt = app.world().resource::<crate::render::ShoreRuntime>();
                let bed_err = rt.grid_bed.iter().zip(&fresh_bed).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
                worst_bed = worst_bed.max(bed_err);
                assert!(bed_err < 1e-3, "move {moves}: the CPU bed differs from the land by {bed_err} m");
                let fresh_rim = RimTargets::from_grid_bed(&fresh_bed, cells, frame.size, settings.rim, settings.join.river_rim);
                assert!(test_rim(app.world()).is_some_and(|r| *r == fresh_rim), "move {moves}: the rim targets equal a fresh build");
                // The terrain path's CPU share on the same move (objects raster + the strip's bed).
                let t = Instant::now();
                let objects = sf_shore::strip_fill_objects(&level, &frame, cells, sea, shift);
                worst_objects = worst_objects.max(t.elapsed());
                assert!(objects.bed.iter().all(|(r, v)| v.len() as u32 == (r[2] - r[0]) * (r[3] - r[1])), "the terrain path's strip carries its bed");
                // GPU: the bed on the entering strips and the sand scene map everywhere equal the moved grid's land.
                let fresh = ShoreSetup::for_frame(&level, frame, sea, toward, cells);
                let read = test_read_bed(app.sub_app_mut(RenderApp).world_mut()).expect("bed readback");
                assert_eq!(read.cells, fresh.cells);
                for rect in entering_rects(read.cells, shift) {
                    for j in rect[1]..rect[3] {
                        for i in rect[0]..rect[2] {
                            let k = (j * read.cells + i) as usize;
                            let e = (read.bed[k] - fresh.bed[k]).abs();
                            worst_gpu_bed = worst_gpu_bed.max(e);
                            strip_samples += 1;
                        }
                    }
                }
                assert!(worst_gpu_bed < 0.01, "move {moves}: the GPU bed on the strip differs from the land by {worst_gpu_bed} m");
                assert_eq!(read.sand_cells, fresh.sand_cells);
                for (k, s) in read.scene.iter().enumerate() {
                    worst_scene = worst_scene.max((s[0] - fresh.sand_scene[2 * k]).abs());
                }
                assert!(worst_scene < 1e-3, "move {moves}: the sand scene map lags the moved grid by {worst_scene} m");
                pending = Some(frame);
            }
            let level_now = app.world().resource::<ShoreLevel>();
            if let (Some(frame), Some(surface)) = (pending, level_now.surface.as_ref())
                && surface.frame == frame
            {
                // The moved grid's readback: water at the sea level on its seaward side, no NaN anywhere.
                let half = f64::from(frame.size) * 0.5;
                let (at, ex, ez) = (frame.at.as_dvec2(), frame.ex.as_dvec2(), frame.ez.as_dvec2());
                let mut sea_samples = 0;
                for a in -15..=15 {
                    for b in -15..=15 {
                        let w = at + ex * (f64::from(a) / 15.0 * half * 0.98) + ez * (f64::from(b) / 15.0 * half * 0.98);
                        let s = surface.at(w).expect("inside the moved square");
                        assert!(s.height.is_finite() && s.depth.is_finite() && s.velocity.is_finite(), "NaN in the moved grid at {w:?}: {s:?}");
                        if w.x < -12.0 {
                            assert!(s.depth > 0.3 && (s.height - f64::from(sea)).abs() < 0.8, "sea at {w:?}: {s:?}");
                            sea_samples += 1;
                        }
                    }
                }
                assert!(sea_samples > 50, "the moved grid reaches the sea: {sea_samples}");
                pending = None;
            }
            if let Some(e) = wet_edge(app.world().resource::<ShoreLevel>(), f64::from(z)) {
                edges.push(e);
            }
        }
    }
    let (_, _, cpu_moves, slowest_cpu) = test_window(app.world()).expect("a window");
    assert_eq!(cpu_moves, moves, "every main-world move reached the renderer's frame out");
    assert!(moves >= 3, "a 40 m walk moves the window several times: {moves}");
    assert_eq!(test_shift_count(app.sub_app(RenderApp).world()), moves, "each move ran on the GPU once");
    let (lo, hi) = edges.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &e| (a.min(e), b.max(e)));
    assert!(hi - lo > 0.3, "the wet edge keeps moving across the walk: {lo:.2}..{hi:.2} m");

    // A floating-origin shift: render space moves by one grid cell, the eye stays put in world space.
    let before = app.world().resource::<ShoreFrameOut>().grid_frame.expect("frame");
    let look = app.world().resource::<WaterFoamLook>().at;
    let swell = app.world().resource::<WaterLocalSwell>().swell.at;
    let cell = sf_coords::GRID_CELL;
    app.world_mut().insert_resource(WaterFrame { origin_cell: IVec3::new(1, 0, -1), ..WaterFrame::default() });
    app.world_mut().entity_mut(cam).insert(GlobalTransform::from_translation(eye_at(40.0) - Vec3::new(cell, 0.0, -cell)));
    for _ in 0..20 {
        app.update();
        let out = app.world().resource::<ShoreFrameOut>();
        assert_eq!(out.grid_frame, Some(before), "the origin shift moved the grid");
        assert_eq!(out.weight, 1.0);
        assert_eq!(app.world().resource::<WaterFoamLook>().at, look, "the foam look frame stays in world space");
        assert_eq!(app.world().resource::<WaterLocalSwell>().swell.at, swell, "the local swell stays in world space");
    }
    assert_eq!(test_shift_count(app.sub_app(RenderApp).world()), moves, "no move on an origin shift");
    eprintln!(
        "walk: {moves} moves over 40 m; CPU per move (greybox: strips + scene + bed + rim) slowest {slowest_cpu:.1} ms, terrain path strip_fill_objects slowest {:.1} ms; slowest move frame {:.1} ms; CPU bed err {worst_bed:.2e} m, GPU strip bed err {worst_gpu_bed:.2e} m over {strip_samples} cells, scene err {worst_scene:.2e} m; wet edge x {lo:.2}..{hi:.2} m; engaged+warm-up {:.1} s, total {:.1} s",
        worst_objects.as_secs_f64() * 1000.0,
        worst_frame.as_secs_f64() * 1000.0,
        engaged.as_secs_f64(),
        began.elapsed().as_secs_f64()
    );
}
