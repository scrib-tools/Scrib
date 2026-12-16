//! The spray drawn by the real renderer without a window: both effects compile, stand over the foot and nowhere else, are lit by the
//! sun and dark without it, and stay where they are when the world's origin moves. Numbers only; how it looks is the owner's.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{CachedPipelineState, PipelineCache, TextureFormat, TextureUsages};
use bevy::render::settings::WgpuSettings;
use bevy::render::{RenderApp, RenderPlugin};
use bevy::time::TimeUpdateStrategy;
use bevy::window::ExitCondition;
use bevy_hanabi::EffectSpawner;
use sf_render_order_bevy::TranslucentFog;
use sf_water_bevy::WaterCamera;

use crate::effects::Kind;
use crate::{Cards, FallSpray, WaterFxPlugin, WaterSpraySettings, facing};

const SIZE: UVec2 = UVec2::new(320, 180);

struct Shot(Vec<[u8; 4]>);

impl Shot {
    /// Mean of the three channels over a rectangle, display-linear (0-1).
    #[allow(clippy::cast_precision_loss)]
    fn mean(&self, x: std::ops::Range<u32>, y: std::ops::Range<u32>) -> f32 {
        let n = (x.len() * y.len() * 3) as f32;
        let linear = |v: u8| Color::srgb_u8(v, v, v).to_linear().red;
        y.flat_map(|y| x.clone().map(move |x| (y * SIZE.x + x) as usize)).map(|i| self.0[i][..3].iter().map(|v| linear(*v)).sum::<f32>()).sum::<f32>() / n
    }

    /// Where the light is, in pixels.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    fn middle(&self) -> Vec2 {
        let (sum, w) = self.0.iter().enumerate().fold((Vec2::ZERO, 0.0), |(s, w), (i, p)| {
            let v = f32::from(p[1]);
            (s + v * Vec2::new((i as u32 % SIZE.x) as f32, (i as u32 / SIZE.x) as f32), w + v)
        });
        sum / w.max(1.0)
    }

    fn apart(&self, other: &Self) -> (u8, usize) {
        let d: Vec<u8> = self.0.iter().zip(&other.0).map(|(a, b)| (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap_or(0)).collect();
        (d.iter().copied().max().unwrap_or(0), d.iter().filter(|d| **d > 3).count())
    }
}

fn shoot(app: &mut App, target: &Handle<Image>, frames: usize) -> Shot {
    let got: Arc<Mutex<Vec<u8>>> = Arc::default();
    for _ in 0..frames {
        app.update();
    }
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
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
    app.world_mut().resource_mut::<Time<Virtual>>().unpause();
    let bytes = got.lock().unwrap().clone();
    let stride = bytes.len() / SIZE.y as usize;
    Shot(bytes.chunks_exact(stride).flat_map(|row| row.as_chunks::<4>().0[..SIZE.x as usize].to_vec()).collect())
}

/// What the pipelines say: errors, and how many are still on their way.
fn pipelines(app: &App) -> (Vec<String>, usize) {
    let cache = app.sub_app(RenderApp).world().resource::<PipelineCache>();
    let mut failed = Vec::new();
    let mut waiting = 0;
    for p in cache.pipelines() {
        match &p.state {
            CachedPipelineState::Err(e) => failed.push(e.to_string()),
            CachedPipelineState::Ok(_) => {}
            _ => waiting += 1,
        }
    }
    (failed, waiting)
}

fn cards(app: &mut App) -> usize {
    app.world_mut().query::<&Cards>().iter(app.world()).count()
}

/// An even fog of 1 a metre and the colour `FOG`, as the fog's owner would write it from 0.5 m to 200 m: slice `i` holds what lies
/// before `near (reach / near)^((i + 1) / n)`. Read with `near` and `reach` both `k` times as far it is a fog of 1 / `k`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
fn volume() -> Image {
    let texel = |i: u32| {
        let t = (-0.5 * 400_f32.powf((i + 1) as f32 / SLICES as f32)).exp();
        [FOG[0] * (1.0 - t), FOG[1] * (1.0 - t), FOG[2] * (1.0 - t), t].map(|v| (v * 255.0).round() as u8)
    };
    let mut image = Image::new(
        wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: SLICES },
        wgpu::TextureDimension::D3,
        (0..SLICES).flat_map(texel).collect(),
        TextureFormat::Rgba8Unorm,
        bevy::asset::RenderAssetUsages::all(),
    );
    image.sampler = bevy::image::ImageSampler::linear();
    image
}

const SLICES: u32 = 64;
const FOG: [f32; 3] = [0.05, 0.1, 0.2];

/// Before a wall lost in the same fog, what is left of the spray against it is the fog's transmittance at the fall: as of anything
/// opaque there. Nothing is left in dense fog, and clear air changes no pixel.
fn fog(app: &mut App, target: &Handle<Image>, sun: Entity, hide: &dyn Fn(&mut App, Kind, bool)) {
    app.world_mut().get_mut::<DirectionalLight>(sun).unwrap().illuminance = 2_000.0;
    app.insert_resource(ClearColor(Color::linear_rgb(FOG[0], FOG[1], FOG[2])));
    let unfogged = app.world().resource::<TranslucentFog>().clone();
    let volume = app.world_mut().resource_mut::<Assets<Image>>().add(volume());
    let set = |app: &mut App, fog: f32| {
        #[allow(clippy::cast_precision_loss)]
        let params = if fog > 0.0 { Vec4::new(0.5 / fog, 200.0 / fog, SLICES as f32, 1.0) } else { sf_render_order_bevy::NO_FOG };
        app.insert_resource(TranslucentFog { volume: volume.clone(), params });
    };
    // Another volume: the effects start again, and fill up again.
    set(app, 0.0);
    shoot(app, target, 360);
    let mut in_fog = |fog: f32| {
        set(app, fog);
        app.world_mut().resource_mut::<Time<Virtual>>().pause();
        for _ in 0..4 {
            app.update();
        }
        let all = shoot(app, target, 0);
        hide(app, Kind::Mist, true);
        app.world_mut().resource_mut::<Time<Virtual>>().pause();
        for _ in 0..4 {
            app.update();
        }
        let drops = shoot(app, target, 0);
        hide(app, Kind::Mist, false);
        app.world_mut().resource_mut::<Time<Virtual>>().pause();
        (all, drops)
    };
    let (first, none, clear, some, dense) = (in_fog(0.0), in_fog(0.0), in_fog(1e-6), in_fog(0.1), in_fog(1.0));
    app.insert_resource(unfogged);
    app.insert_resource(ClearColor(Color::BLACK));
    let against = |s: &Shot| s.mean(110..210, 60..145) - s.mean(0..20, 0..180);
    let left = |s: &(Shot, Shot)| [against(&s.0) / against(&none.0), against(&s.1) / against(&none.1)];
    // The foot is 12.4 m away, its mist and droplets a metre or two to both sides.
    let opaque = (-1.24_f32).exp();
    let (clear_by, again) = ([none.0.apart(&clear.0), none.1.apart(&clear.1)], first.0.apart(&none.0));
    let gone = (0..SIZE.x * SIZE.y).map(|i| dense.0.0[i as usize][0].abs_diff(dense.0.0[0][0])).max();
    let ([all, drops], lost) = (left(&some), left(&dense));
    eprintln!("fog: stands out by {:.3} (droplets {:.4}) without; in fog that leaves {opaque:.2} of an opaque thing there: {all:.2} (droplets {drops:.2}); in dense fog {lost:.3?}, {gone:?}/255 in a pixel; clear air changes {clear_by:?}, the same once more {again:?}", against(&none.0), against(&none.1));
    assert!(against(&none.0) > 0.05 && (all - opaque).abs() < 0.06 && (drops - opaque).abs() < 0.08, "{all} {drops} for {opaque}");
    assert!(lost.iter().all(|l| l.abs() < 0.03) && gone <= Some(2), "{lost:?} {gone:?}");
    // Two pictures of the same moment differ by a few 1/255 themselves.
    assert!(left(&clear).iter().all(|l| (l - 1.0).abs() < 0.02) && clear_by.iter().all(|s| s.0 <= again.0 + 6), "{clear_by:?} {again:?}");
}

#[test]
#[allow(clippy::too_many_lines, clippy::similar_names)] // one app for everything that needs the renderer
fn the_spray_is_drawn_by_the_real_renderer() {
    let mut app = App::new();
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let options = wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::LowPower, ..wgpu::RequestAdapterOptions::default() };
    let Some(info) = bevy::tasks::block_on(instance.request_adapter(&options)).ok().map(|a| a.get_info()).filter(|i| i.device_type != wgpu::DeviceType::Cpu) else {
        eprintln!("no GPU; skipping the spray's app");
        return;
    };
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { render_creation: WgpuSettings { backends: Some(info.backend.into()), ..default() }.into(), ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins(WaterFxPlugin)
    .insert_resource(ClearColor(Color::BLACK))
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)));
    let world = app.world_mut();
    let target = {
        let mut image = Image::new_target_texture(SIZE.x, SIZE.y, TextureFormat::Rgba8UnormSrgb, None);
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        world.resource_mut::<Assets<Image>>().add(image)
    };
    // 12 m before the foot, level, its line 80 % down the picture: 18 pixels a metre.
    let camera = world
        .spawn((Camera3d::default(), bevy::core_pipeline::tonemapping::Tonemapping::None, WaterCamera, RenderTarget::Image(target.clone().into()), Transform::from_xyz(0.0, 3.0, 12.0)))
        .id();
    let sun = world.spawn((DirectionalLight { illuminance: 10_000.0, ..default() }, Transform::from_xyz(2.0, 4.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y))).id();
    let hide = |app: &mut App, kind: Kind, on: bool| {
        let cards: Vec<Entity> = app.world_mut().query::<(Entity, &Cards)>().iter(app.world()).filter(|(_, c)| c.0 == kind).map(|(e, _)| e).collect();
        for e in cards {
            app.world_mut().entity_mut(e).insert(if on { Visibility::Hidden } else { Visibility::Inherited });
        }
    };
    app.finish();
    app.cleanup();

    // No fall: nothing of ours.
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(cards(&mut app), 0);
    assert_eq!(app.world().resource::<Assets<bevy_hanabi::EffectAsset>>().len(), 0, "no effect without a fall");

    let s = crate::tests::fall();
    let fall = app.world_mut().spawn((FallSpray(s), Transform::from_rotation(facing(s.along)))).id();
    let begin = Instant::now();
    let mut settled = 0;
    let mut failed = Vec::new();
    while settled < 20 && begin.elapsed() < Duration::from_secs(60) {
        app.update();
        let (errors, waiting) = pipelines(&app);
        settled = if waiting == 0 && errors.is_empty() && cards(&mut app) == 2 { settled + 1 } else { 0 };
        failed = errors;
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(settled >= 20, "the spray's pipelines: {failed:?}");

    // Six seconds of it.
    let day = shoot(&mut app, &target, 360);
    let (foot, up, left, right) = (110..210, 0..20, 0..25, 295..320);
    let (over, above, beside) = (day.mean(foot.clone(), 100..145), day.mean(foot.clone(), up), day.mean(left, 0..180).max(day.mean(right, 0..180)));
    let rows: Vec<String> = (0..9).map(|k| format!("{:.2}", day.mean(foot.clone(), k * 20..(k + 1) * 20))).collect();
    eprintln!("{}: over the foot {over:.3}, above {above:.4}, beside {beside:.4}; by rows of 20 px {rows:?}; middle of the light {:.0}", info.name, day.middle());
    assert!(over > 0.03 && beside < 0.02 * over && above < 0.1 * over, "{over} {above} {beside}");

    // The world's origin moves 4 km in one frame, the camera with it; time stands still.
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
    let still = shoot(&mut app, &target, 0);
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
    for e in [camera, fall] {
        app.world_mut().get_mut::<Transform>(e).unwrap().translation += Vec3::new(4096.0, 0.0, -2048.0);
    }
    let moved = shoot(&mut app, &target, 2);
    let (most, changed) = still.apart(&moved);
    eprintln!("origin moved: at most {most}/255 in a pixel, {changed} pixels over 3/255; the light's middle {:.1} then {:.1}", still.middle(), moved.middle());
    assert!(still.middle().distance(moved.middle()) < 1.0 && changed < 200, "the spray stayed behind");

    // The mist alone, the droplets alone, then no sun.
    hide(&mut app, Kind::Drops, true);
    let mist = shoot(&mut app, &target, 5).mean(foot.clone(), 100..145);
    hide(&mut app, Kind::Drops, false);
    hide(&mut app, Kind::Mist, true);
    let drops = shoot(&mut app, &target, 5);
    let (sheet, drops) = (drops.mean(foot.clone(), 60..100), drops.mean(foot.clone(), 100..145));
    hide(&mut app, Kind::Mist, false);
    app.world_mut().get_mut::<DirectionalLight>(sun).unwrap().illuminance = 0.25;
    app.world_mut().insert_resource(GlobalAmbientLight { brightness: 0.05, ..default() });
    let night = shoot(&mut app, &target, 5).mean(foot.clone(), 100..145);
    eprintln!("mist alone {mist:.3} of {over:.3}, droplets alone {drops:.4}, {sheet:.4} higher up; by a full moon {night:.6}: day is {:.0} times as bright", over / night.max(1e-6));
    assert!(mist > 0.02 && drops > 0.002 && night < 0.002, "{mist} {drops} {night}");

    fog(&mut app, &target, sun, &hide);

    // Switched off: gone, picture black; on again and out of reach: none; pipelines still clean.
    app.world_mut().get_mut::<DirectionalLight>(sun).unwrap().illuminance = 10_000.0;
    app.world_mut().resource_mut::<WaterSpraySettings>().on = false;
    let off = shoot(&mut app, &target, 3).mean(0..320, 0..180);
    assert!(cards(&mut app) == 0 && off == 0.0, "{off}");
    app.world_mut().resource_mut::<WaterSpraySettings>().on = true;
    app.update();
    app.update();
    assert_eq!(cards(&mut app), 2);
    let rates: Vec<f32> = app.world_mut().query::<&EffectSpawner>().iter(app.world()).map(|e| e.settings.count().range()[0]).collect();
    assert!(rates.iter().all(|r| *r > 0.0), "{rates:?}");
    app.world_mut().get_mut::<Transform>(camera).unwrap().translation.z += 500.0;
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(cards(&mut app), 0, "out of reach");
    let (errors, _) = pipelines(&app);
    assert!(errors.is_empty(), "{errors:?}");
}
