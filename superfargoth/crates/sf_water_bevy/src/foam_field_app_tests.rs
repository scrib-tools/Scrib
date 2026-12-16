//! The carried foam in a real app without a window (FO-2): the plugin, a camera that sees the sea, a pool and a flowing mesh; the
//! tick's and the water's pipelines compile, and the texture the material reads holds foam where the water churns, none on land.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{CachedPipelineState, PipelineCache, PipelineDescriptor, TextureFormat};
use bevy::render::settings::WgpuSettings;
use bevy::render::{RenderApp, RenderPlugin};
use bevy::window::ExitCondition;
use bevy_math::DVec2;
use sf_coords::WorldPos;
use sf_water::{BedHeights, RiverPoint, WaterBody, WaterKind, WaterShape, WaveTerms, WorldspaceWater};

use crate::foam_field::{FoamField, FoamSource, WaterFoamSources, FIELD_PX};
use crate::water_map::WaterCoverInput;
use crate::{OceanSurface, WaterCamera, WaterFrame, WaterImages, WaterLook, WaterMeshSurface, WaterPlugin};

/// Sea bed 6 m down west of x = 20, land 5 m up east of it.
struct Coast;
impl BedHeights for Coast {
    fn bed_height(&self, at: WorldPos) -> Option<f32> {
        Some(if at.to_f64().x < 20.0 { -6.0 } else { 5.0 })
    }
}

/// The sea, and over it a steep river 4 m wide along Z at x = -10.
fn water() -> WorldspaceWater {
    let body = |id: &str, kind, shape, priority| WaterBody { id: id.into(), worldspace: "w".into(), kind, shape, level: 0.0, priority, optics: None, waves: WaveTerms::for_kind(kind), flow: None };
    let point = |z: f64, height: f64| RiverPoint { center: DVec2::new(-10.0, z), height, width: 4.0, flow_speed: 2.0, river_ness: 1.0 };
    let river = WaterShape::Ribbon { spline: vec![point(-50.0, 20.0), point(50.0, 0.5)] };
    let mut w = WorldspaceWater::new(vec![body("sea", WaterKind::Ocean, WaterShape::Infinite, 0), body("river", WaterKind::River, river, 5)]);
    w.set_bed(Some(Arc::new(Coast)));
    w
}

#[test]
#[allow(clippy::cast_possible_truncation, clippy::too_many_lines)] // one app for everything that needs the renderer
fn the_field_runs_in_the_renderer_and_every_water_draws_with_it() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let Some(info) = crate::foam_gpu_tests::adapter(&instance).map(|a| a.get_info()).filter(|i| i.device_type != wgpu::DeviceType::Cpu) else {
        eprintln!("no GPU; skipping the foam field's app");
        return;
    };
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { render_creation: WgpuSettings { backends: Some(info.backend.into()), ..default() }.into(), ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins(WaterPlugin);
    app.add_systems(PostUpdate, crate::fall_foot::feed_feet.before(crate::WaterSystems::Drive));
    app.insert_resource(WaterCoverInput { place: 1, revision: 1, cover: Some(water().cover()) });
    let world = app.world_mut();
    let target = world.resource_mut::<Assets<Image>>().add(Image::new_target_texture(320, 180, TextureFormat::Rgba8UnormSrgb, None));
    world.spawn((Camera3d::default(), WaterCamera, RenderTarget::Image(target.into()), Transform::from_xyz(0.0, 12.0, 25.0).looking_at(Vec3::ZERO, Vec3::Y)));
    world.spawn((DirectionalLight::default(), Transform::from_xyz(3.0, 5.0, 2.0).looking_at(Vec3::ZERO, Vec3::Y)));
    world.spawn((OceanSurface, Transform::IDENTITY, Visibility::Visible));
    // A flowing mesh, and a pool without a current.
    let (flowing, still) = {
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        (meshes.add(crate::mesh_body_tests::ribbon(16.0, 4.0, 1.0, 0.5)), meshes.add(Plane3d::default().mesh().size(6.0, 6.0).build()))
    };
    world.spawn((WaterMeshSurface::still(flowing, WaterLook::default()), Transform::from_xyz(-8.0, 0.5, 5.0), Visibility::Visible));
    world.spawn((WaterMeshSurface::still(still, WaterLook::default()), Transform::from_xyz(5.0, 1.0, 5.0), Visibility::Visible));
    app.finish();
    app.cleanup();

    let begin = Instant::now();
    let mut ticked = 0;
    let mut settled = 0;
    let mut time: f64 = 0.0;
    let wader = bevy_math::DVec3::new(5.0, 0.0, -5.0);
    // Until every pipeline is there and the field had a second of ticks.
    while (ticked < 40 || settled < 5) && begin.elapsed() < Duration::from_secs(180) {
        time += 1.0 / 30.0;
        app.insert_resource(WaterFrame { enabled: true, time, ..WaterFrame::default() });
        // A fall's foot on the calm sea, east of the river.
        let foot = bevy_math::DVec3::new(5.0, 0.0, -20.0);
        app.world_mut().resource_mut::<WaterFoamSources>().0.push(FoamSource { from: foot, to: foot, radius_m: 2.0, rate: 5.0, reach_m: 1.0, freshness: 1.0 });
        // Someone wades in circles off the beach; then the water is left alone.
        let (sin, cos) = (time * 0.8).sin_cos();
        app.insert_resource(crate::reactive::WaterBodies {
            focus: Some(wader),
            bodies: vec![crate::reactive::WaterBody { key: 7, at: wader + bevy_math::DVec3::new(cos, 0.0, sin) * 2.0, axis: Vec2::ZERO, half: Vec2::splat(0.4), draft: 1.0, velocity: Vec3::new(-sin as f32, 0.0, cos as f32) * 1.6 }],
        });
        app.update();
        assert!(app.world().resource::<WaterFoamSources>().0.is_empty(), "the list is used up every frame");
        let render = app.sub_app(RenderApp).world();
        let cache = render.resource::<PipelineCache>();
        let waiting = cache.pipelines().filter(|p| !matches!(p.state, CachedPipelineState::Ok(_))).count();
        settled = if waiting == 0 { settled + 1 } else { 0 };
        let ready = render.resource::<crate::foam_field_pass::FoamGpu>().pipeline.is_some_and(|id| cache.get_compute_pipeline(id).is_some());
        ticked += usize::from(ready && app.world().resource::<FoamField>().frame.is_some());
        std::thread::sleep(Duration::from_millis(5));
    }
    let cache = app.sub_app(RenderApp).world().resource::<PipelineCache>();
    let mut drawn = [0; 3];
    for p in cache.pipelines() {
        let label = match &p.descriptor {
            PipelineDescriptor::RenderPipelineDescriptor(d) => format!("{:?}", d.label),
            PipelineDescriptor::ComputePipelineDescriptor(d) => format!("{:?}", d.label),
            PipelineDescriptor::MeshPipelineDescriptor(_) => String::from("mesh shader"),
        };
        if let CachedPipelineState::Err(e) = &p.state {
            panic!("{label}: {e}");
        }
        // The water's draws: the fragment entry binds group 3's carried foam under these defs.
        if let PipelineDescriptor::RenderPipelineDescriptor(d) = &p.descriptor
            && let Some(f) = &d.fragment
            && f.shader.path().is_some_and(|p| p.to_string().contains("water_material"))
        {
            let has = |def: &'static str| f.shader_defs.iter().any(|d| *d == bevy::shader::ShaderDefVal::Bool(def.into(), true));
            drawn[if has("WATER_FLOW") { 2 } else { usize::from(has("WATER_MESH")) }] += usize::from(matches!(p.state, CachedPipelineState::Ok(_)));
        }
    }
    eprintln!("{} on {:?}: {ticked} ticks in {:.1} s; water pipelines: sea {}, pool {}, river {}", info.name, info.backend, begin.elapsed().as_secs_f32(), drawn[0], drawn[1], drawn[2]);
    assert!(drawn.iter().all(|n| *n > 0) && ticked >= 40, "sea, pool, river: {drawn:?}, ticks {ticked}");

    // Read the texture the material samples.
    let field = app.world().resource::<WaterImages>().foam_field.clone();
    let got: Arc<Mutex<Vec<u8>>> = Arc::default();
    let sink = got.clone();
    app.world_mut().spawn(Readback::texture(field)).observe(move |e: On<ReadbackComplete>| e.data.clone_into(&mut sink.lock().unwrap()));
    for _ in 0..200 {
        app.update();
        if !got.lock().unwrap().is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let bytes = got.lock().unwrap().clone();
    let values: Vec<f32> = bytes.as_chunks::<2>().0.iter().map(|b| crate::f16_to_f32(u16::from_le_bytes(*b))).collect();
    let shown = app.world().resource::<FoamField>().shown;
    let layer = (FIELD_PX * FIELD_PX * 4) as usize;
    assert!(values.len() >= layer, "read back {} values", values.len());
    for (k, name) in ["near", "far"].iter().enumerate().filter(|(k, _)| values.len() >= (k + 1) * layer) {
        let w = shown[k].expect("both tiers run").window;
        let at = |x: f64, z: f64| {
            let t = ((DVec2::new(x, z) - w.low()) / w.texel).as_uvec2();
            let i = k * layer + ((t.y * FIELD_PX + t.x) * 4) as usize;
            [values[i], values[i + 1], values[i + 2], values[i + 3]]
        };
        let (river, foot, land) = (at(-10.0, 5.0), at(5.0, -20.0), at(30.0, 5.0));
        eprintln!("{name}: (all, fresh, level, depth) on the steep river {river:?}, at the source {foot:?}, on land {land:?}");
        assert!(river[0] > 0.5 && river[3] > 0.0, "{name}: no foam where the river churns: {river:?}");
        assert!(foot[0] > 0.5, "{name}: no foam at an outside source: {foot:?}");
        assert!(land[0] < 1e-6 && land[3] < 0.0, "{name}: foam on land: {land:?}");
    }
    reacts_then_sleeps(&mut app, time, wader);
    a_fall_wakes_the_window_and_out_of_reach_it_sleeps(&mut app, time, wader);
}

/// What the wader left is in the texture every water reads; once nobody wades it goes to sleep, and a new push wakes it.
fn reacts_then_sleeps(app: &mut App, mut time: f64, wader: bevy_math::DVec3) {
    use crate::reactive::{ReactiveWater, WaterBodies, WaterBody, REACTIVE_PX};
    let ticked = |app: &App| app.sub_app(RenderApp).world().resource::<crate::reactive_pass::ReactiveGpu>().ticked;
    assert!(ticked(app) > 30 && !app.world().resource::<ReactiveWater>().asleep(), "{} ticks", ticked(app));
    let got: Arc<Mutex<Vec<u8>>> = Arc::default();
    let sink = got.clone();
    let image = app.world().resource::<WaterImages>().reactive.clone();
    let reader = app.world_mut().spawn(Readback::texture(image)).observe(move |e: On<ReadbackComplete>| e.data.clone_into(&mut sink.lock().unwrap())).id();
    for _ in 0..200 {
        app.update();
        if !got.lock().unwrap().is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    app.world_mut().despawn(reader);
    let values: Vec<f32> = got.lock().unwrap().as_chunks::<2>().0.iter().map(|b| crate::f16_to_f32(u16::from_le_bytes(*b))).collect();
    assert_eq!(values.len(), (REACTIVE_PX * REACTIVE_PX * 4) as usize);
    let slope = values.as_chunks::<4>().0.iter().fold(0.0f32, |a, t| a.max(t[1].abs()).max(t[2].abs()));
    eprintln!("steepest ripple in the drawn texture: {slope:.3}");
    assert!(slope > 0.01, "the wader left no ripple: {slope}");
    let mut step = |app: &mut App, bodies: Vec<WaterBody>| {
        time += 0.05;
        app.insert_resource(WaterFrame { enabled: true, time, ..WaterFrame::default() });
        app.insert_resource(WaterBodies { focus: Some(wader), bodies });
        app.update();
    };
    // A thing at rest in still water is none of the simulation's business.
    let resting = WaterBody { key: 9, at: wader, axis: Vec2::X, half: Vec2::new(1.0, 0.2), draft: 0.2, velocity: Vec3::ZERO };
    for _ in 0..340 {
        step(app, vec![resting]);
    }
    assert!(app.world().resource::<ReactiveWater>().asleep() && app.world().resource::<ReactiveWater>().pushing.is_empty());
    let before = ticked(app);
    for _ in 0..10 {
        step(app, vec![resting]);
    }
    assert_eq!(ticked(app), before, "asleep: no tick");
    step(app, vec![WaterBody { velocity: Vec3::X, ..resting }]);
    assert!(ticked(app) > before, "a push wakes it");
}

#[test]
#[ignore = "measurement: the time a map of the water takes, per tier"]
fn how_long_a_map_takes() {
    let cover = water().cover();
    for (name, texel) in [("near", 0.5), ("far", 4.0)] {
        let t = Instant::now();
        let map = cover.map(sf_water::Window::around(DVec2::ZERO, texel, crate::water_map::MAP_PX));
        eprintln!("{name}: {} texels in {:.1} ms (off the frame)", map.layers[0].len() / 4, t.elapsed().as_secs_f64() * 1e3);
    }
}

/// A fall's foot on the sea beside the wader's window: its plunges wake the reacting water and it rings; the fall taken out of the
/// window's reach (still inside the foam's), the window goes to sleep again.
fn a_fall_wakes_the_window_and_out_of_reach_it_sleeps(app: &mut App, mut time: f64, wader: bevy_math::DVec3) {
    use crate::fall_foot::WaterFallFeet;
    use crate::reactive::{ReactiveWater, WaterBodies};
    use sf_water::network::foot::Foot;
    let ticked = |app: &App| app.sub_app(RenderApp).world().resource::<crate::reactive_pass::ReactiveGpu>().ticked;
    let foot = |x: f64| Foot { from: bevy_math::DVec3::new(x, 0.0, wader.z - 1.0), to: bevy_math::DVec3::new(x, 0.0, wader.z + 1.0), width: 2.0, unit: 1.0, drop: 4.0, speed: 8.0, thickness: 0.12, depth: 6.0 };
    let mut step = |app: &mut App, feet: Vec<Vec<Foot>>| {
        time += 0.05;
        app.insert_resource(WaterFrame { enabled: true, time, ..WaterFrame::default() });
        app.insert_resource(WaterBodies { focus: Some(wader), bodies: Vec::new() });
        app.insert_resource(WaterFallFeet(feet));
        app.update();
    };
    // (The wader's own rings are gone by now: the window sleeps.)
    for _ in 0..340 {
        step(app, Vec::new());
    }
    assert!(app.world().resource::<ReactiveWater>().asleep(), "nothing pushes: asleep");
    let before = ticked(app);
    for _ in 0..60 {
        step(app, vec![vec![foot(wader.x + 5.0)]]);
    }
    let pushing = app.world().resource::<ReactiveWater>().pushing.len();
    eprintln!("a fall 5 m off: {} ticks in 3 s, {pushing} bodies push", ticked(app) - before);
    assert!(ticked(app) > before + 20 && pushing > 0 && !app.world().resource::<ReactiveWater>().asleep(), "the fall wakes the window");
    // Out of the window's reach (16 m), still in the foam's: no rings, and after the calm the window sleeps.
    for _ in 0..340 {
        step(app, vec![vec![foot(wader.x + 60.0)]]);
    }
    assert!(app.world().resource::<ReactiveWater>().asleep() && app.world().resource::<ReactiveWater>().pushing.is_empty(), "out of reach: asleep");
}
