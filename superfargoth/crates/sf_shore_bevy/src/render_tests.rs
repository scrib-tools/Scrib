//! The shore in a real Bevy app without a window (as `sf_water_bevy`'s foam field app test): the plugin, the three
//! pipelines compiled in Bevy's `PipelineCache`, the pass run in the `RenderGraph`, and the ledger readback arriving in
//! the main world and feeding the planner.

use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{CachedPipelineState, PipelineCache, PipelineDescriptor};
use bevy::render::settings::WgpuSettings;
use bevy::render::{RenderApp, RenderPlugin};
use bevy::window::ExitCondition;
use glam::Vec2;
use sf_shore::{ShoreFrame, ShorePlacement, ShoreSetup, SolidMap};
use sf_tunables::SetBy;
use sf_tunables_bevy::Tunables;

use crate::{ShoreLevel, ShoreMeasured, ShorePlugin, ShoreSectors, ShoreSpray, ShoreSquare};

const CELLS: u32 = 64;
const DOMAIN: f32 = 72.0;

fn setup() -> ShoreSetup {
    let frame = ShoreFrame::new(Vec2::ZERO, DOMAIN, Vec2::new(0.0, -1.0));
    let placement = ShorePlacement { shelf: 2.4, far: 9.9 };
    let dx = DOMAIN / CELLS as f32;
    let n = CELLS as usize;
    let mut bed = vec![0.0f32; n * n];
    for j in 0..n {
        let z = (j as f32 + 0.5 - 0.5 * CELLS as f32) * dx;
        for i in 0..n {
            bed[j * n + i] = -2.4 + (z + 0.5 * DOMAIN) / 20.0;
        }
    }
    let clear: Vec<u16> = sf_shore::CLEAR.iter().map(|v| sf_shore::solids::f16_bits(*v)).collect();
    let solids = SolidMap { cells: CELLS, pixels: clear.iter().copied().cycle().take(n * n * 4).collect() };
    let mut setup = ShoreSetup {
        frame,
        placement,
        sea_level: 0.0,
        toward: Vec2::X,
        cells: CELLS,
        dx,
        bed,
        solids,
        sand_cells: 0,
        sand_scene: Vec::new(),
        sand_under: Vec::new(),
        sand_fixed: Vec::new(),
    };
    setup.fill_sand_from_bed();
    setup
}

#[test]
#[allow(clippy::too_many_lines)]
fn the_shore_runs_in_the_renderer_and_its_ledger_comes_back() {
    let Some(adapter) = crate::gpu_tests::adapter() else { return };
    let info = adapter.get_info();
    if info.device_type == wgpu::DeviceType::Cpu || !adapter.features().contains(wgpu::Features::FLOAT32_FILTERABLE) {
        eprintln!("no GPU with FLOAT32_FILTERABLE; skipping the shore's app test");
        return;
    }
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { render_creation: WgpuSettings { backends: Some(info.backend.into()), ..default() }.into(), ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins(ShorePlugin);
    // The plugin registered the shore's tunables.
    {
        let store = app.world().resource::<Tunables>();
        for name in ["shore.cells", "shore.swell.height", "shore.rim", "shore.max_steps"] {
            assert!(store.id(name).is_some(), "{name} registered");
        }
    }
    app.insert_resource(ShoreSquare::new(setup()));
    // The warm-up frames are their own test; here the reset frame's ledger is measured directly.
    {
        let mut store = app.world_mut().resource_mut::<Tunables>();
        let id = store.id_of(&sf_shore::tunables::WARMUP).expect("registered");
        store.write(id, 0.0_f32, SetBy::User).expect("in range");
    }
    app.finish();
    app.cleanup();
    // M3: the shore window is registered as a water level map input in the render world.
    {
        let render = app.sub_app(RenderApp).world();
        let inputs = render.resource::<sf_water_bevy::LevelMapInputs>();
        assert!(inputs.inputs.iter().any(|i| i.name == "shore" && i.entry_point == "compose_shore"), "the shore window is not a map input");
    }

    let begin = Instant::now();
    let mut settled = 0usize;
    let mut frames = 0u32;
    while settled < 8 && begin.elapsed() < Duration::from_secs(120) {
        app.update();
        frames += 1;
        let render = app.sub_app(RenderApp).world();
        let cache = render.resource::<PipelineCache>();
        let mine: Vec<_> = cache
            .pipelines()
            .filter(|p| match &p.descriptor {
                PipelineDescriptor::ComputePipelineDescriptor(d) => d.label.as_deref().is_some_and(|l| l.starts_with("shore_")),
                _ => false,
            })
            .collect();
        let waiting = mine.iter().filter(|p| !matches!(p.state, CachedPipelineState::Ok(_))).count();
        settled = if !mine.is_empty()
            && waiting == 0
            && app.world().resource::<ShoreMeasured>().reads > 0
            && app.world().resource::<ShoreSectors>().reads > 0
        {
            settled + 1
        } else {
            0
        };
        std::thread::sleep(Duration::from_millis(5));
    }
    let cache = app.sub_app(RenderApp).world().resource::<PipelineCache>();
    let ok = cache
        .pipelines()
        .filter(|p| matches!(&p.descriptor, PipelineDescriptor::ComputePipelineDescriptor(d) if d.label.as_deref().is_some_and(|l| l.starts_with("shore_"))))
        .filter(|p| matches!(p.state, CachedPipelineState::Ok(_)))
        .count();
    assert_eq!(ok, 27, "the water, surf, flow-reduce, surf-sense, sand and window strip passes compiled (3 + 7 + 1 + 2 + 8 + 6)");
    // With no warm-up (the owner's run 2026-12-20 started that way), the square's first step still waits for the sand
    // and surf pipelines: it never starts on the water alone.
    assert_eq!(crate::render::test_first_step(app.sub_app(RenderApp).world()), Some((true, true)), "first step: (sand on, surf on)");
    let measured = *app.world().resource::<ShoreMeasured>();
    assert!(frames > 0 && measured.reads > 0, "ledger readback arrived: {measured:?} after {frames} frames");
    assert!((measured.measured - 2.4).abs() < 0.05, "the ledger's deepest is the shelf depth: {measured:?}");
    assert!(measured.fastest.is_finite() && measured.fastest >= 0.0, "{measured:?}");
    let sectors = app.world().resource::<ShoreSectors>();
    assert!(sectors.reads > 0, "SurfSense readback arrived");
    for s in &sectors.sectors {
        assert!(s.breaking.is_finite() && s.swash.is_finite() && s.foam.is_finite() && s.distance.is_finite(), "sector: {s:?}");
    }
    // S3c: the coarse surface mip reaches the main world as the CPU water query field (`ShoreLevel`).
    let level = app.world().resource::<ShoreLevel>();
    assert!(level.reads > 0, "the surface readback arrived");
    let surface = level.surface.as_ref().expect("a decoded surface");
    assert_eq!((surface.mip, surface.side), (0, CELLS), "64 cells at the default 128 texels: mip 0");
    // Seaward is local -Z (world -Z); bed -2.4 + (z + 36) / 20 m: 2.1 m deep 6 m in from the seaward rim.
    let sea = surface.at(glam::DVec2::new(0.0, -30.0)).expect("inside the square");
    assert!((sea.depth - 2.1).abs() < 0.15, "depth at the seaward side: {sea:?}");
    assert!(sea.height.abs() < 0.6, "near the still sea level: {sea:?}");
    assert!(sea.normal.y > 0.9, "flat water normal: {sea:?}");
    let dry = surface.at(glam::DVec2::new(0.0, 30.0)).expect("inside the square");
    assert_eq!(dry.depth, 0.0, "dry beach: {dry:?}");
    assert!(surface.at(glam::DVec2::new(40.0, 0.0)).is_none(), "outside the square");
    // The `shore.readback_texels` override resizes the readback: 32 texels reads mip 1 of 64 cells (side 32).
    {
        let mut store = app.world_mut().resource_mut::<Tunables>();
        let id = store.id_of(&sf_shore::tunables::READBACK_TEXELS).expect("registered");
        store.write(id, 32_u32, SetBy::User).expect("in range");
    }
    let mut resized = false;
    let begin_resize = Instant::now();
    while begin_resize.elapsed() < Duration::from_secs(60) {
        app.update();
        if app.world().resource::<ShoreLevel>().surface.as_ref().is_some_and(|s| s.side == 32 && s.mip == 1) {
            resized = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(resized, "the texel override resized the surface readback to 32 texels");

    // Wiring: an override of `shore.rim` changes the next frame's plan.
    {
        let mut store = app.world_mut().resource_mut::<Tunables>();
        let id = store.id_of(&sf_shore::tunables::RIM).expect("registered");
        store.write(id, 2.0_f32, SetBy::User).expect("in range");
    }
    app.update();
    let out = app.world().resource::<crate::render::ShoreFrameOut>();
    let plan = out.plan.as_ref().expect("planned");
    assert!(plan.params.iter().all(|p| (p.rim - 2.0).abs() < 1e-6), "the override reached WaterParams.rim");
    // S4a: the `shore.sand` switch reaches the render frame, and toggling it off and on again runs without error
    // (the sand resets again when it comes back).
    for (on, label) in [(false, "off"), (true, "on")] {
        {
            let mut store = app.world_mut().resource_mut::<Tunables>();
            let id = store.id_of(&sf_shore::tunables::SAND).expect("registered");
            store.write(id, on, SetBy::User).expect("in range");
        }
        for _ in 0..4 {
            app.update();
        }
        let out = app.world().resource::<crate::render::ShoreFrameOut>();
        assert_eq!(out.sand, on, "shore.sand {label} reached the render frame");
    }
    // A replaced square starts with every pipeline compiled, so its water and its sand reset on the same frame: the
    // water must read the sand's reset heights as its bed (not the zero-filled texture), and the shelf stays 2.4 m deep.
    let square = ShoreSquare::new(setup());
    let key = square.0.clone();
    app.insert_resource(square);
    let progress = app.world().resource::<crate::render::ShoreProgress>().clone();
    let mut first_read = None;
    for _ in 0..600 {
        app.update();
        let reads = app.world().resource::<ShoreMeasured>().reads;
        if progress.stepped(&key) && reads >= *first_read.get_or_insert(reads) + 4 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(progress.stepped(&key), "the replaced square's solver never stepped");
    let measured = *app.world().resource::<ShoreMeasured>();
    assert!((measured.measured - 2.4).abs() < 0.05, "the replaced square's deepest is the shelf depth: {measured:?}");
}

/// S3: the pinned square's warm-up (Swash `App.ts:71`) runs on the GPU once its solver has stepped, spread over frames
/// at `shore.window.warmup_per_frame` (no single-frame stall), with the map at weight 0 until it is done. Before the
/// fix the batch was appended in extract and cleared in prepare as a new square: zero warm-up frames ever ran.
#[test]
fn shore_warmup_runs_on_the_gpu_spread_over_frames() {
    let Some(adapter) = crate::gpu_tests::adapter() else { return };
    let info = adapter.get_info();
    if info.device_type == wgpu::DeviceType::Cpu || !adapter.features().contains(wgpu::Features::FLOAT32_FILTERABLE) {
        eprintln!("no GPU with FLOAT32_FILTERABLE; skipping the shore's warm-up test");
        return;
    }
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { render_creation: WgpuSettings { backends: Some(info.backend.into()), ..default() }.into(), ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins(ShorePlugin);
    let square = ShoreSquare::new(setup());
    let key = square.0.clone();
    app.insert_resource(square);
    // 1 s of warm-up in 0.25 s chunks: 4 frames of 15 steps each.
    {
        let mut store = app.world_mut().resource_mut::<Tunables>();
        let id = store.id_of(&sf_shore::tunables::WARMUP).expect("registered");
        store.write(id, 1.0_f32, SetBy::User).expect("in range");
        let id = store.id_of(&sf_shore::tunables::WINDOW_WARMUP_PER_FRAME).expect("registered");
        store.write(id, 0.25_f32, SetBy::User).expect("in range");
    }
    app.finish();
    app.cleanup();
    let progress = app.world().resource::<crate::render::ShoreProgress>().clone();
    let begin = Instant::now();
    let mut weights = Vec::new();
    loop {
        app.update();
        let out = app.world().resource::<crate::render::ShoreFrameOut>();
        if progress.stepped(&key) {
            weights.push(out.weight);
        }
        if weights.last() == Some(&1.0) && app.world().resource::<ShoreMeasured>().reads > 0 {
            break;
        }
        assert!(begin.elapsed() < Duration::from_secs(60), "the warm-up never finished: weights {weights:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
    let (total, most) = crate::render::test_warmup_ran(app.sub_app(RenderApp).world());
    println!("warm-up on the GPU: {total} frames, at most {most} in one frame; map weights after the first step {weights:?}");
    assert_eq!(total, 60, "1 s of warm-up at 1/60 s ran on the GPU");
    assert_eq!(most, 15, "one 0.25 s chunk per frame, never the batch");
    assert!(weights.iter().filter(|&&w| w == 0.0).count() >= 3, "the open sea while it warms: {weights:?}");
    let plan = app.world().resource::<crate::render::ShoreFrameOut>().plan.clone().expect("planned");
    assert!(plan.params[0].time >= 1.0 - 1e-3, "the planner advanced the warm-up: {}", plan.params[0].time);
}

/// The spray's compute and draw pipelines compile in Bevy's `PipelineCache` (WESL linking, layouts, entry points),
/// and the main-world burst queue accepts a burst through [`ShoreSpray::burst`].
#[test]
fn the_spray_pipelines_compile_in_the_renderer() {
    let Some(adapter) = crate::gpu_tests::adapter() else { return };
    let info = adapter.get_info();
    if info.device_type == wgpu::DeviceType::Cpu || !adapter.features().contains(wgpu::Features::FLOAT32_FILTERABLE) {
        eprintln!("no GPU with FLOAT32_FILTERABLE; skipping the spray pipeline test");
        return;
    }
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { render_creation: WgpuSettings { backends: Some(info.backend.into()), ..default() }.into(), ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins(ShorePlugin);
    app.insert_resource(ShoreSquare::new(setup()));
    {
        let mut store = app.world_mut().resource_mut::<Tunables>();
        let id = store.id_of(&sf_shore::tunables::WARMUP).expect("registered");
        store.write(id, 0.0_f32, SetBy::User).expect("in range");
    }
    {
        let mut spray = app.world_mut().resource_mut::<ShoreSpray>();
        spray.burst(sf_shore::splash::SprayBurst::new(sf_shore::splash::BurstKind::Heap, [0.0, 0.2, 0.0], [0.0, 1.0, 0.0], 0.0, 0.0, 16.0, 0.05, 0.05));
    }
    app.finish();
    app.cleanup();
    let begin = Instant::now();
    let mut compute_ok = 0usize;
    let mut render_ok = 0usize;
    let mut failed: Vec<String> = Vec::new();
    while (compute_ok < 7 || render_ok < 7) && begin.elapsed() < Duration::from_secs(120) {
        app.update();
        let render = app.sub_app(RenderApp).world();
        let cache = render.resource::<PipelineCache>();
        compute_ok = 0;
        render_ok = 0;
        failed.clear();
        for p in cache.pipelines() {
            let label = if let PipelineDescriptor::ComputePipelineDescriptor(d) = &p.descriptor {
                d.label.as_deref()
            } else if let PipelineDescriptor::RenderPipelineDescriptor(d) = &p.descriptor {
                d.label.as_deref()
            } else {
                None
            };
            let Some(label) = label.filter(|l| l.starts_with("spray_")) else { continue };
            match &p.state {
                CachedPipelineState::Ok(_) => {
                    if matches!(&p.descriptor, PipelineDescriptor::ComputePipelineDescriptor(_)) {
                        compute_ok += 1;
                    } else {
                        render_ok += 1;
                    }
                }
                CachedPipelineState::Err(e) => failed.push(format!("{label}: {e:?}")),
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(failed.is_empty(), "spray pipelines failed: {failed:?}");
    assert_eq!(compute_ok, 7, "the 5 sim kernels and 2 veil bakes compiled");
    assert_eq!(render_ok, 7, "the 2 landing marks and 5 draw passes compiled for the HDR format");
    let spray = app.world().resource::<ShoreSpray>();
    assert_eq!(spray.bursts.len(), 1, "a burst waits for a camera frame");
}

/// S3b: `drive_shore` publishes the swell around the square for the ocean material and the CPU query, in world XZ,
/// stepping with the planner's frame, and takes it away with the square.
#[test]
fn the_shore_publishes_the_local_swell_and_removes_it_with_the_square() {
    use std::sync::Arc;
    use sf_shore::ShoreSettings;
    use sf_tunables::Tunables as Store;
    use sf_water_bevy::WaterLocalSwell;
    let setup = Arc::new(crate::gpu_tests::beach_setup());
    let mut store = Tunables(Store::default());
    for d in sf_shore::TUNABLES {
        store.0.register_any(*d).expect("registers");
    }
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<ShoreMeasured>()
        .init_resource::<ShoreLevel>()
        .init_resource::<crate::render::ShoreFrameOut>()
        .init_resource::<crate::render::ShoreWindowState>()
        .insert_resource(Assets::<bevy::render::storage::ShaderBuffer>::default())
        .insert_resource(store)
        .insert_resource(ShoreSquare(Arc::clone(&setup)))
        .add_systems(Update, crate::render::drive_shore);
    // The render world's solver has stepped (S3: the warm-up waits for that): 24 s in 2 s chunks, 12 frames.
    let progress = crate::render::ShoreProgress::default();
    progress.set_stepped(Some(&setup));
    app.insert_resource(progress);
    for _ in 0..12 {
        app.update();
    }
    let swell_settings = {
        let mut s = Store::default();
        ShoreSettings::read(&mut s).expect("registers")
    };
    let sw = sf_shore::swell_for(&swell_settings, &setup.frame, setup.toward);
    let base_amp = (sw.height / 4.0 * (2.0 * sw.regular).sqrt()) as f32;
    let phase_before;
    {
        let swell = app.world().resource::<WaterLocalSwell>();
        assert_eq!(swell.swell.at, setup.frame.at, "world XZ of the square");
        assert_eq!(swell.swell.ex, setup.frame.ex);
        assert_eq!(swell.swell.ez, setup.frame.ez);
        assert_eq!(swell.swell.domain, setup.frame.size);
        assert!((swell.swell.shelf - setup.placement.shelf).abs() < 1e-6);
        assert!((swell.swell.far - setup.placement.far).abs() < 1e-6);
        // The planner warmed up behind the loading screen (24 s, `shore.warmup`), so the swell is at full gain:
        // component 0's amplitude is height/4 * sqrt(2 * regular) (`LongWaves::pack`), with its wavenumber and phase.
        assert!(swell.swell.wave[0][2] > 0.0 && swell.swell.wave[0][0].abs() + swell.swell.wave[0][1].abs() > 0.0);
        assert!((swell.swell.amp[0][0] - base_amp).abs() < 1e-4 * base_amp, "amp {} vs {base_amp}", swell.swell.amp[0][0]);
        assert!(swell.swell.amp[1..].iter().all(|a| a[0] > 0.0 && a[0] < base_amp));
        // Time is held until the solver's first ledger readback lands (`World.ts:35`).
        assert_eq!(swell.dt, 0.0);
        phase_before = swell.swell.wave[0][3];
    }
    // A ledger readback has landed: the clock steps and the phases move (`phase = phase0 - omega * t`).
    app.world_mut().insert_resource(ShoreMeasured { measured: 2.0, fastest: 0.0, reads: 1 });
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(50));
    app.update();
    {
        let swell = app.world().resource::<WaterLocalSwell>();
        assert!((swell.dt - 0.05).abs() < 1e-4, "the frame step: {}", swell.dt);
        let omega = swell.swell.wave[0][2];
        // Wrapped to [-PI, PI): the phase moved by -omega * dt.
        let moved = phase_before - omega * 0.05;
        let wrap = |x: f32| x - 2.0 * std::f32::consts::PI * (x / (2.0 * std::f32::consts::PI) + 0.5).floor();
        assert!((wrap(moved) - swell.swell.wave[0][3]).abs() < 1e-3, "phase {} -> {} (want {})", phase_before, swell.swell.wave[0][3], wrap(moved));
    }
    // Removing the square takes the swell away: the old sea returns.
    app.world_mut().remove_resource::<ShoreSquare>();
    app.update();
    assert!(app.world().get_resource::<WaterLocalSwell>().is_none(), "the local swell left with the square");
}

/// D3: a synthetic coast for the moving window: a plain at +1 m with a basin (floor -3 m) centred 30 m along -x, so
/// dry land and water deeper than 0.5 m lie within reach of an eye at the origin. One post for the solids raster.
const COAST_LEVEL: &str = r#"
(
    name: "coast-d3",
    cameras: [(name: "c", eye: (0.0, 1.7, 0.0), target: (0.0, 0.0, 10.0))],
    sea: Some((level: 0, wind: 5, toward: (1, 0), cell: 1)),
    objects: [
        (name: "post", shape: Box(size: (0.6, 2.0, 0.6)), at: (8, 2.0, -8)),
    ],
    land: (at: (0, 0), size: (200, 200), height: 1.0, cell: 1.0,
        shapes: [Hollow(at: (-30, 0), radius: 25, floor: -3, bank: 0.5)]),
)
"#;

/// A main-world app with only `drive_shore` and a moving window hosted by `COAST_LEVEL`.
fn moving_window_app() -> (App, Entity) {
    use sf_level::Level;
    use sf_shore::{LevelCoast, ShoreSettings};
    use sf_tunables::Tunables as Store;
    let level = Level::parse(COAST_LEVEL).expect("the synthetic coast parses");
    let host = LevelCoast::from_level(&level).expect("it has a sea");
    let mut store = Tunables(Store::default());
    for d in sf_shore::TUNABLES {
        store.0.register_any(*d).expect("registers");
    }
    let _ = ShoreSettings::read(&mut Store::default()).expect("registers");
    {
        let id = store.id_of(&sf_shore::tunables::WARMUP).expect("registered");
        store.write(id, 0.5_f32, SetBy::User).expect("in range");
        let id = store.id_of(&sf_shore::tunables::WINDOW_WARMUP_PER_FRAME).expect("registered");
        store.write(id, 0.25_f32, SetBy::User).expect("in range");
        let id = store.id_of(&sf_shore::tunables::WINDOW_FADE_S).expect("registered");
        store.write(id, 1.0_f32, SetBy::User).expect("in range");
    }
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<ShoreMeasured>()
        .init_resource::<ShoreLevel>()
        .init_resource::<crate::render::ShoreFrameOut>()
        .init_resource::<crate::render::ShoreWindowState>()
        .insert_resource(Assets::<bevy::render::storage::ShaderBuffer>::default())
        .insert_resource(store)
        .insert_resource(crate::ShoreCoast::new(host))
        .add_systems(Update, crate::render::drive_shore);
    let cam = app.world_mut().spawn((Camera::default(), Camera3d::default(), GlobalTransform::from_translation(Vec3::new(0.0, 1.7, 0.0)))).id();
    (app, cam)
}

fn tick(app: &mut App, dt: f32) {
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs_f32(dt));
    app.update();
}

/// D3: the moving window engages, keeps weight 0 through a warm-up spread over frames (`warmup_per_frame` sim
/// seconds each), fades in over `fade_s`, follows the eye by a whole shift quantum with its anchored swell origin,
/// and fades out and frees its runtime away from the coast.
#[test]
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn the_moving_window_warms_up_fades_follows_and_releases() {
    let (mut app, cam) = moving_window_app();
    app.world_mut().insert_resource(ShoreMeasured { measured: 2.0, fastest: 0.0, reads: 1 });
    // Frame 1: the coast within reach engages; weight 0, no warm-up advance yet.
    tick(&mut app, 0.016);
    {
        let out = app.world().resource::<crate::render::ShoreFrameOut>();
        assert!(out.plan.is_some() && out.setup.is_some(), "the window engaged");
        assert_eq!(out.weight, 0.0, "weight 0 on the engage frame");
        assert!(out.warmup.is_none());
        let gf = out.grid_frame.expect("a grid frame");
        assert!((gf.at.x).abs() < 1e-3 && (gf.at.y).abs() < 1e-3, "the anchor snapped to the cell lattice: {:?}", gf.at);
    }
    // Frame 2: the first warm-up chunk (0.25 s simulated at 1/60 s steps), weight still 0.
    tick(&mut app, 0.016);
    {
        let out = app.world().resource::<crate::render::ShoreFrameOut>();
        assert_eq!(out.weight, 0.0, "weight 0 during warm-up");
        let plans = out.warmup.as_ref().expect("the warm-up chunk is spread over frames");
        assert_eq!(plans.len(), 15, "0.25 s at 1/60 s per frame");
        let sim: f64 = plans.iter().map(|p| f64::from(p.dt) * f64::from(p.steps)).sum();
        assert!((sim - 0.25).abs() < 1e-4, "warm-up chunk sim seconds: {sim}");
    }
    // Frame 3: the second chunk completes the 0.5 s warm-up; still weight 0, the state moves to fading.
    tick(&mut app, 0.016);
    {
        let out = app.world().resource::<crate::render::ShoreFrameOut>();
        assert_eq!(out.weight, 0.0, "weight 0 on the last warm-up frame");
        assert!(out.warmup.as_ref().is_some_and(|p| p.len() == 15), "the last chunk runs too");
        let plan = out.plan.as_ref().expect("planned");
        assert!((plan.params.last().unwrap().time - 0.5).abs() < 1e-3, "sim time after warm-up: {}", plan.params[0].time);
    }
    // Frame 4: fade in: 0.25 s of a 1 s fade.
    tick(&mut app, 0.25);
    {
        let out = app.world().resource::<crate::render::ShoreFrameOut>();
        let w = out.weight;
        assert!(w > 0.2 && w < 0.3, "weight ramps over fade_s: {w}");
        assert!(out.warmup.is_none(), "no warm-up chunk while fading");
    }
    // Frame 5: fade completes.
    tick(&mut app, 1.0);
    assert_eq!(app.world().resource::<crate::render::ShoreFrameOut>().weight, 1.0, "live at full weight");
    // The eye walks 12 m along local +X (world -z; local +X is (0, -1)): past recentre_m (9 m) the grid moves by whole
    // quanta (q = 24 cells at 1536 water / 2048 sand, dx = 72 / 1536).
    app.world_mut().entity_mut(cam).insert(GlobalTransform::from_translation(Vec3::new(0.0, 1.7, -12.0)));
    tick(&mut app, 0.016);
    let dx = 72.0f32 / 1536.0;
    {
        let out = app.world().resource::<crate::render::ShoreFrameOut>();
        let shift = out.shift.expect("the grid move is handed to the render world");
        assert_eq!(shift.x, 264, "12 m past 9 m rounded to the 24-cell quantum");
        assert_eq!(shift.y, 0);
        assert!(out.strip.is_some(), "the entering-strip fill comes with the move");
        let gf = out.grid_frame.expect("grid frame");
        assert!(gf.at.x.abs() < 1e-3 && (gf.at.y + 264.0 * dx).abs() < 1e-2, "the grid centre moved along local +X: {:?}", gf.at);
        let plan = out.plan.as_ref().expect("planned");
        let origin = plan.swells.last().expect("a substep").origin;
        assert!((origin[0] - 264.0 * dx).abs() < 1e-2 && origin[1].abs() < 1e-3, "the swell origin follows the grid: {origin:?}");
    }
    tick(&mut app, 0.016);
    assert!(app.world().resource::<crate::render::ShoreFrameOut>().shift.is_none(), "the move is emitted once");
    // Away from the coast: the window fades out over fade_s and frees its runtime.
    app.world_mut().entity_mut(cam).insert(GlobalTransform::from_translation(Vec3::new(500.0, 1.7, 500.0)));
    tick(&mut app, 0.25);
    assert!(app.world().get_resource::<crate::render::ShoreRuntime>().is_some(), "still fading out");
    tick(&mut app, 1.0);
    {
        let out = app.world().resource::<crate::render::ShoreFrameOut>();
        assert!(out.plan.is_none() && out.setup.is_none() && out.grid_frame.is_none(), "off after the fade");
        assert_eq!(out.weight, 0.0);
    }
    assert!(app.world().get_resource::<crate::render::ShoreRuntime>().is_none(), "the runtime is freed on release");
}

/// D3: the moving window in the real renderer: the GPU solver runs under weight 0 during warm-up and at weight 1
/// live, applies a grid move (copy-shift + strip fill + the window strip pipelines), and frees its textures on
/// release.
#[test]
#[allow(clippy::too_many_lines)]
fn the_moving_window_moves_the_gpu_grid_and_frees_it_on_release() {
    use sf_level::Level;
    use sf_shore::LevelCoast;
    let Some(adapter) = crate::gpu_tests::adapter() else { return };
    let info = adapter.get_info();
    if info.device_type == wgpu::DeviceType::Cpu || !adapter.features().contains(wgpu::Features::FLOAT32_FILTERABLE) {
        eprintln!("no GPU with FLOAT32_FILTERABLE; skipping the moving window GPU test");
        return;
    }
    let level = Level::parse(COAST_LEVEL).expect("the synthetic coast parses");
    let host = LevelCoast::from_level(&level).expect("it has a sea");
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
    {
        let mut store = app.world_mut().resource_mut::<Tunables>();
        let id = store.id_of(&sf_shore::tunables::WARMUP).expect("registered");
        store.write(id, 0.5_f32, SetBy::User).expect("in range");
        let id = store.id_of(&sf_shore::tunables::WINDOW_WARMUP_PER_FRAME).expect("registered");
        store.write(id, 0.25_f32, SetBy::User).expect("in range");
        let id = store.id_of(&sf_shore::tunables::WINDOW_FADE_S).expect("registered");
        store.write(id, 0.2_f32, SetBy::User).expect("in range");
        let id = store.id_of(&sf_shore::tunables::SAND).expect("registered");
        store.write(id, false, SetBy::User).expect("in range");
    }
    let cam = app
        .world_mut()
        .spawn((
            Camera::default(),
            Camera3d::default(),
            bevy_camera::RenderTarget::None { size: UVec2::ONE },
            GlobalTransform::from_translation(Vec3::new(0.0, 1.7, 0.0)),
        ))
        .id();
    app.finish();
    app.cleanup();
    let mut saw_zero_weight = false;
    let begin = Instant::now();
    while begin.elapsed() < Duration::from_secs(120) {
        app.update();
        let out = app.world().resource::<crate::render::ShoreFrameOut>();
        if out.setup.is_some() && out.weight == 0.0 {
            saw_zero_weight = true;
        }
        let render = app.sub_app(RenderApp).world();
        let cache = render.resource::<PipelineCache>();
        let window_ok = cache
            .pipelines()
            .filter(|p| matches!(&p.descriptor, PipelineDescriptor::ComputePipelineDescriptor(d) if d.label.as_deref().is_some_and(|l| l.starts_with("shore_window_"))))
            .filter(|p| matches!(p.state, CachedPipelineState::Ok(_)))
            .count();
        if saw_zero_weight
            && out.weight >= 0.999
            && window_ok == 6
            && crate::render::test_solver_alive(render)
            && app.world().resource::<ShoreLevel>().reads > 0
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let render = app.sub_app(RenderApp).world();
    assert!(saw_zero_weight, "the window sat at weight 0 while it warmed up");
    assert_eq!(app.world().resource::<crate::render::ShoreFrameOut>().weight, 1.0, "faded in to weight 1");
    assert!(crate::render::test_solver_alive(render), "the GPU solver runs");
    assert!(app.world().resource::<ShoreLevel>().reads > 0, "the surface readback arrived");
    // Walk 12 m along local +X (world -z): a 264-cell grid move at 1536 cells / 72 m.
    app.world_mut().entity_mut(cam).insert(GlobalTransform::from_translation(Vec3::new(0.0, 1.7, -12.0)));
    let before = app.world().resource::<ShoreLevel>().reads;
    let begin = Instant::now();
    let mut worst = Duration::ZERO;
    let mut moved_frame_seen = false;
    while begin.elapsed() < Duration::from_secs(60) {
        let t0 = Instant::now();
        app.update();
        worst = worst.max(t0.elapsed());
        let out = app.world().resource::<crate::render::ShoreFrameOut>();
        let level = app.world().resource::<ShoreLevel>();
        if crate::render::test_shift_count(app.sub_app(RenderApp).world()) >= 1
            && level.reads > before
            && level.surface.as_ref().is_some_and(|s| out.grid_frame.is_some_and(|f| s.frame == f))
        {
            moved_frame_seen = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    eprintln!("shore D3: slowest frame across the move {:.2} ms", worst.as_secs_f64() * 1000.0);
    assert!(crate::render::test_shift_count(app.sub_app(RenderApp).world()) >= 1, "the grid move was applied on the GPU");
    assert!(app.world().resource::<ShoreLevel>().reads > before, "the surface readback continues in the moved grid frame");
    // B1: the readback carries the frame it was copied in (the moved grid), and its flow map is decoded.
    assert!(moved_frame_seen, "a readback arrived with the moved frame's own frame across the move");
    let level = app.world().resource::<ShoreLevel>();
    let surface = level.surface.as_ref().expect("a decoded surface");
    assert_eq!(surface.flow.len(), (surface.side * surface.side) as usize, "the flow map has one texel per surface texel");
    let centre = surface.frame.at;
    let sample = surface.at(glam::DVec2::new(f64::from(centre.x), f64::from(centre.y))).expect("inside the moved square");
    assert!(sample.velocity.is_finite() && sample.velocity.length() < 5.0, "reasonable flow after the move: {:?}", sample.velocity);
    // Away from the coast: the window releases, the render world frees the solver's textures.
    app.world_mut().entity_mut(cam).insert(GlobalTransform::from_translation(Vec3::new(500.0, 1.7, 500.0)));
    let begin = Instant::now();
    while begin.elapsed() < Duration::from_secs(60) && crate::render::test_solver_alive(app.sub_app(RenderApp).world()) {
        app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!crate::render::test_solver_alive(app.sub_app(RenderApp).world()), "the GPU textures are freed on release");
    assert!(app.world().get_resource::<crate::render::ShoreRuntime>().is_none(), "the main-world runtime is freed");
    assert!(app.world().resource::<crate::render::ShoreFrameOut>().setup.is_none());
}
