//! Falling water (`fall.rs`): its clocks, its place among the water bodies, and one sheet drawn by the real renderer without a
//! window.
#![allow(clippy::float_cmp, deprecated)] // exact: copied levels, a zero; the frustum as gate_tests builds it

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bevy::camera::RenderTarget;
use bevy::camera::visibility::InheritedVisibility;
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{CachedPipelineState, PipelineCache, PipelineDescriptor, TextureFormat, TextureUsages};
use bevy::render::settings::WgpuSettings;
use bevy::render::{RenderApp, RenderPlugin};
use bevy::window::ExitCondition;
use bevy_math::DVec2;
use sf_water::network::{FootPoint, LipEdge, LipPoint};
use sf_water::{Fall, FallSheet, SheetSettings};

use crate::fall::{RUN_MPS, WaterFallSettings, sheet_mesh, slots};
use crate::{WaterCamera, WaterFrame, WaterLook, WaterMeshSurface, WaterPlugin};

const TOP: f64 = 5.0;

/// A river 6 m wide that leaves the edge z = 0 at 1.5 m/s, `flow` m2/s, and falls 5 m.
fn sheet(flow: f64) -> FallSheet {
    let edge = |k: i32| LipEdge { at: DVec2::new(-3.0 + 0.5 * f64::from(k), 0.0), level: TOP };
    let lip = (0..12).map(|k| LipPoint { at: edge(k).at.midpoint(edge(k + 1).at), width: 0.5, level: TOP, depth: flow / 1.5, velocity: DVec2::new(0.0, 1.5), unit_discharge: flow, edge: [edge(k), edge(k + 1)] }).collect();
    let foot = vec![FootPoint { at: DVec2::new(0.0, 1.5), level: 0.0, depth: 1.0 }; 12];
    let ground = |p: DVec2| Some(if p.y < 0.1 { TOP - flow / 1.5 } else { -1.0 });
    let sheets = Fall { lip, foot, drop: TOP, discharge: 6.0 * flow }.sheets(&ground, &|_| None, DVec2::ZERO, &SheetSettings::default());
    assert_eq!(sheets.len(), 1);
    sheets.into_iter().next().unwrap()
}

#[test]
fn the_patterns_fall_with_the_water_and_never_jump() {
    let s = WaterFallSettings::default();
    let [a, b] = slots(10.0, &s, 300.0);
    assert!((a.w - RUN_MPS / s.streak).abs() < 1e-6 && a.x > 0.0 && a.y > 0.0);
    // A drop that left the lip at second 10 lies where one that left at second 11 does a second later.
    let place = |fallen_s: f32, clock: f32, run: f32| fallen_s * run - clock;
    let later = slots(11.0, &s, 300.0);
    assert!((place(0.0, b.x, a.w) - place(1.0, later[1].x, later[0].w)).abs() < 1e-4);
    // After a day both clocks are still whole periods away from a small one, to a millimetre.
    let day = slots(86_400.0, &s, 300.0);
    assert!((0.0..1024.0).contains(&day[1].x) && (0.0..1.0).contains(&day[1].y));
    let step = slots(86_400.01, &s, 300.0);
    assert!((step[1].x - day[1].x - 0.01 * a.w).abs() < 1e-3);
    // No foam texture: no strands to tear it, no division by zero.
    assert_eq!(slots(1.0, &s, 0.0)[0].z, 0.0);
    assert!(slots(1.0, &WaterFallSettings { streak: f32::NAN, strand_m: 0.0, ..s }, 300.0).iter().all(|v| v.is_finite()));
}

/// Seen and gated like any water, but nothing mirrors in its plane: the SSPR and the sky visibility keep to the pool below.
#[test]
fn a_falling_sheet_is_no_mirror() {
    let (mut world, mut schedule) = crate::mesh_body_tests::world();
    let mesh = world.resource_mut::<Assets<Mesh>>().add(sheet_mesh(&sheet(0.5)));
    let fall = world.spawn((WaterMeshSurface::falling(mesh, WaterLook::default()), Transform::IDENTITY, GlobalTransform::IDENTITY, InheritedVisibility::VISIBLE)).id();
    let eye = Vec3::new(0.0, 8.0, 4.0);
    let view = Mat4::look_to_rh(eye, Vec3::new(0.0, -1.0, -0.6), Vec3::Z);
    let clip = Mat4::perspective_infinite_reverse_rh(1.2, 1.5, 0.1) * view;
    let frustum = bevy::camera::primitives::Frustum(<<bevy::camera::primitives::Frustum as std::ops::Deref>::Target>::from_clip_from_world(&clip));
    let camera = world.spawn((WaterCamera, GlobalTransform::from_translation(eye), frustum)).id();
    schedule.run(&mut world);
    assert!(world.get::<crate::WaterGate>(camera).expect("gated").in_frustum(), "the fall counts as water in view");
    assert!(world.resource::<crate::render::WaterRender>().sspr.is_none() && world.resource::<sf_render_order_bevy::RefractivePlanes>().0.is_empty());
    let pool = world.resource_mut::<Assets<Mesh>>().add(Plane3d::default().mesh().size(6.0, 6.0).build());
    world.spawn((WaterMeshSurface::still(pool, WaterLook::default()), Transform::IDENTITY, GlobalTransform::IDENTITY, InheritedVisibility::VISIBLE));
    schedule.run(&mut world);
    assert_eq!(world.resource::<crate::render::WaterRender>().sspr.map(|s| s.level), Some(0.0), "the pool's plane");
    let handle = world.get::<MeshMaterial3d<crate::WaterMaterial>>(fall).expect("the water's material").0.clone();
    let p = world.resource::<Assets<crate::WaterMaterial>>().get(&handle).expect("material").extension.params;
    assert!(p.fall.x > 0.0 && p.fall.w > 0.0, "the look reaches the sheet");
}

const SIZE: UVec2 = UVec2::new(320, 180);

struct Shot(Vec<[u8; 4]>);

impl Shot {
    /// Mean over the pixels of rows `y` inside the sheet's middle (share of a pixel 0-1, linear enough for "more than").
    #[allow(clippy::cast_precision_loss)]
    fn mean(&self, x: std::ops::Range<u32>, y: std::ops::Range<u32>) -> Vec3 {
        let n = (x.len() * y.len()) as f32;
        y.flat_map(|y| x.clone().map(move |x| (x, y))).map(|(x, y)| self.0[(y * SIZE.x + x) as usize]).map(|p| Vec3::new(p[0].into(), p[1].into(), p[2].into()) / 255.0).sum::<Vec3>() / n
    }
}

/// `frames` frames on, the picture.
fn shoot(app: &mut App, target: &Handle<Image>, time: &mut f64, frames: usize) -> Shot {
    let got: Arc<Mutex<Vec<u8>>> = Arc::default();
    let step = |app: &mut App, time: &mut f64| {
        *time += 1.0 / 60.0;
        app.insert_resource(WaterFrame { enabled: false, time: *time, ..WaterFrame::default() });
        app.update();
    };
    for _ in 0..frames {
        step(app, time);
    }
    let sink = got.clone();
    let reader = app.world_mut().spawn(Readback::texture(target.clone())).observe(move |e: On<ReadbackComplete>| e.data.clone_into(&mut sink.lock().unwrap())).id();
    for _ in 0..200 {
        app.update();
        if !got.lock().unwrap().is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    app.world_mut().despawn(reader);
    let bytes = got.lock().unwrap().clone();
    let stride = bytes.len() / SIZE.y as usize;
    Shot(bytes.chunks_exact(stride).flat_map(|row| row.as_chunks::<4>().0[..SIZE.x as usize].to_vec()).collect())
}

/// A thin sheet in front of a red wall: its pipelines compile, it is where it should be and nowhere else, its white water follows the
/// setting, and hidden it is gone. Numbers printed; how it looks is the owner's.
#[test]
#[allow(clippy::too_many_lines)] // one app for everything that needs the renderer
fn a_sheet_is_drawn_by_the_real_renderer() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let Some(info) = crate::foam_gpu_tests::adapter(&instance).map(|a| a.get_info()).filter(|i| i.device_type != wgpu::DeviceType::Cpu) else {
        eprintln!("no GPU; skipping the falling sheet's app");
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
    let world = app.world_mut();
    let target = {
        let mut image = Image::new_target_texture(SIZE.x, SIZE.y, TextureFormat::Rgba8UnormSrgb, None);
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        world.resource_mut::<Assets<Image>>().add(image)
    };
    // The fall's middle in the picture's: 5 m of fall fill about two thirds of its height.
    world.spawn((Camera3d::default(), WaterCamera, RenderTarget::Image(target.clone().into()), Transform::from_xyz(0.0, 2.5, 10.0).looking_at(Vec3::new(0.0, 2.5, 0.0), Vec3::Y)));
    world.spawn((DirectionalLight::default(), Transform::from_xyz(2.0, 4.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y)));
    let wall = world.resource_mut::<Assets<Mesh>>().add(Cuboid::new(30.0, 30.0, 0.2));
    let red = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: Color::srgb(0.5, 0.05, 0.05), perceptual_roughness: 1.0, ..default() });
    world.spawn((Mesh3d(wall), MeshMaterial3d(red), Transform::from_xyz(0.0, 0.0, -1.5)));
    let mesh = world.resource_mut::<Assets<Mesh>>().add(sheet_mesh(&sheet(0.15)));
    let fall = world.spawn((WaterMeshSurface::falling(mesh, WaterLook::default()), Transform::IDENTITY, Visibility::Visible)).id();
    app.finish();
    app.cleanup();

    let begin = Instant::now();
    let mut time = 0.0;
    let mut settled = 0;
    let mut failed = String::new();
    while settled < 10 && begin.elapsed() < Duration::from_secs(60) {
        time += 1.0 / 60.0;
        app.insert_resource(WaterFrame { enabled: false, time, ..WaterFrame::default() });
        app.update();
        let cache = app.sub_app(RenderApp).world().resource::<PipelineCache>();
        let mut drawn = 0;
        let mut waiting = 0;
        for p in cache.pipelines() {
            match &p.state {
                // (A shader that has not loaded yet is an error until it has.)
                CachedPipelineState::Err(e) => {
                    failed = e.to_string();
                    waiting += 1;
                }
                CachedPipelineState::Ok(_) => {
                    if let PipelineDescriptor::RenderPipelineDescriptor(d) = &p.descriptor
                        && d.fragment.as_ref().is_some_and(|f| f.shader_defs.contains(&bevy::shader::ShaderDefVal::Bool("WATER_FALL".into(), true)))
                    {
                        drawn += 1;
                    }
                }
                _ => waiting += 1,
            }
        }
        settled = if waiting == 0 && drawn > 0 { settled + 1 } else { 0 };
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(settled >= 10, "the falling sheet's pipeline never came: {failed}");

    let with = shoot(&mut app, &target, &mut time, 5);
    let later = shoot(&mut app, &target, &mut time, 10);
    app.world_mut().resource_mut::<WaterFallSettings>().white = 0.0;
    let clear = shoot(&mut app, &target, &mut time, 5).mean(105..215, 110..135);
    app.world_mut().entity_mut(fall).insert(Visibility::Hidden);
    let without = shoot(&mut app, &target, &mut time, 5);
    let changed = |a: &Shot, b: &Shot, x: std::ops::Range<u32>, y: std::ops::Range<u32>| {
        let n = x.len() * y.len();
        let d = y.flat_map(|y| x.clone().map(move |x| (y * SIZE.x + x) as usize)).filter(|i| (0..3).any(|c| a.0[*i][c].abs_diff(b.0[*i][c]) > 6)).count();
        d * 100 / n
    };
    // 10 m away, 45 degrees up and down: 21.7 pixels a metre at the lip; the sheet is 130 wide, from y 36 to 150.
    let middle = 105..215;
    let (top, low) = (with.mean(middle.clone(), 45..65), with.mean(middle.clone(), 110..135));
    let (wall_top, wall_low) = (without.mean(middle.clone(), 45..65), without.mean(middle.clone(), 110..135));
    let (inside, beside, above) = (changed(&with, &without, middle.clone(), 45..140), changed(&with, &without, 0..60, 0..180), changed(&with, &without, 0..320, 0..25));
    let moved = changed(&with, &later, middle, 70..140);
    eprintln!("{}: the sheet changes {inside} % of its own pixels, {beside} % beside it, {above} % above it; {moved} % move in 10 frames; near the lip {top:.2} (wall {wall_top:.2}), low {low:.2} (without white {clear:.2}, wall {wall_low:.2})", info.name);
    assert!(inside > 40 && beside == 0 && above == 0, "{inside} {beside} {above}");
    assert!(low.y > clear.y + 0.1, "no white water low in the fall: {low} against {clear}");
    assert!(moved > 10, "nothing falls: {moved}");
}
