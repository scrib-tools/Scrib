//! The haze drawn by the real renderer without a window, on whatever adapter there is, a CPU one too. Numbers only (how far the
//! picture moved, where, by which sign); how it looks is the owner's.
//!
//! Everything in the scene is painted with its own place on the screen, so a pixel says where it was read from.
//! Ignored on the server, whose software adapter gives no picture back in time (`sf_fx_bevy`'s are too). Run them on a card or on
//! lavapipe: `test -p sf_heat_bevy --lib -- --ignored app_tests`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bevy::asset::RenderAssetUsages;
use bevy::camera::{Hdr, RenderTarget};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{CachedPipelineState, PipelineCache, TextureFormat, TextureUsages};
use bevy::render::settings::WgpuSettings;
use bevy::render::{RenderApp, RenderPlugin};
use bevy::shader::ShaderCacheError;
use bevy::time::TimeUpdateStrategy;
use bevy::window::ExitCondition;
use sf_records::RecordId;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use crate::tests::{FIRE, LAVA, library};
use crate::{HeatPicture, HeatPlugin, HeatSource, HotGround};

const SIZE: UVec2 = UVec2::new(240, 160);
/// Pixels per radian in the middle: a metre at 10 m is 20 pixels.
const FOCAL: f32 = 200.0;

/// The picture, and the bits it came as.
struct Shot(Vec<[u16; 4]>);

fn half(bits: u16) -> f32 {
    let (sign, exponent, rest) = (if bits >> 15 == 1 { -1.0 } else { 1.0 }, i32::from(bits >> 10 & 31), f32::from(bits & 1023));
    match exponent {
        0 => sign * rest * 2.0_f32.powi(-24),
        31 => f32::NAN,
        e => sign * (1.0 + rest / 1024.0) * 2.0_f32.powi(e - 15),
    }
}

impl Shot {
    fn at(&self, x: u32, y: u32) -> [f32; 3] {
        let p = self.0[(y * SIZE.x + x) as usize];
        [half(p[0]), half(p[1]), half(p[2])]
    }

    /// Where the pixel's paint belongs less where it is, pixels right and down.
    #[allow(clippy::cast_precision_loss)]
    fn moved(&self, plain: &Self, x: u32, y: u32) -> Vec2 {
        let (a, b) = (self.at(x, y), plain.at(x, y));
        Vec2::new((a[0] - b[0]) * SIZE.x as f32, (a[1] - b[1]) * SIZE.y as f32)
    }

    fn changed<'a>(&'a self, plain: &'a Self) -> impl Iterator<Item = (u32, u32)> + 'a {
        (0..SIZE.y).flat_map(|y| (0..SIZE.x).map(move |x| (x, y))).filter(|&(x, y)| self.0[(y * SIZE.x + x) as usize] != plain.0[(y * SIZE.x + x) as usize])
    }

    fn is_sound(&self) -> bool {
        self.0.iter().all(|p| p[..3].iter().all(|v| half(*v).is_finite()))
    }
}

struct Stage {
    app: App,
    target: Handle<Image>,
    camera: Entity,
}

/// The paint of a place: where on the screen it is.
#[allow(clippy::cast_precision_loss)]
fn paint(p: Vec3, blue: f32) -> [f32; 4] {
    [0.5 + p.x / -p.z * FOCAL / SIZE.x as f32, 0.5 - p.y / -p.z * FOCAL / SIZE.y as f32, blue, 1.0]
}

impl Stage {
    /// The eye in the origin, looking along -Z, with a painted wall 30 m away.
    fn new() -> Self {
        let mut app = App::new();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let info = bevy::tasks::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).expect("an adapter, llvmpipe will do").get_info();
        eprintln!("adapter: {} ({:?}, {:?})", info.name, info.backend, info.device_type);
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
                .set(RenderPlugin { render_creation: WgpuSettings { backends: Some(info.backend.into()), ..default() }.into(), ..default() })
                .disable::<bevy::winit::WinitPlugin>()
                .disable::<PipelinedRenderingPlugin>(),
        )
        .add_plugins((TunablesPlugin, HeatPlugin))
        .insert_resource(library(&[("fire", FIRE), ("lava", LAVA)]))
        .insert_resource(ClearColor(Color::BLACK))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)));
        let world = app.world_mut();
        let mut image = Image::new_target_texture(SIZE.x, SIZE.y, TextureFormat::Rgba16Float, None);
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let target = world.resource_mut::<Assets<Image>>().add(image);
        #[allow(clippy::cast_precision_loss)]
        let fov = 2.0 * (SIZE.y as f32 * 0.5 / FOCAL).atan();
        let camera = world
            .spawn((Camera3d::default(), Hdr, Projection::from(PerspectiveProjection { fov, ..default() }), Tonemapping::None, DebandDither::Disabled, Msaa::Off, RenderTarget::Image(target.clone().into())))
            .id();
        app.finish();
        app.cleanup();
        let mut stage = Self { app, target, camera };
        stage.wall(30.0, -20.0, 20.0, 0.0);
        stage
    }

    /// A surface over `at(0..=1, 0..=1)`, painted; fine enough that the paint is straight on screen.
    fn surface(&mut self, at: impl Fn(f32, f32) -> Vec3, steps: u32, blue: f32) {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        #[allow(clippy::cast_precision_loss)]
        let places: Vec<Vec3> = (0..=steps).flat_map(|v| (0..=steps).map(move |u| (u, v))).map(|(u, v)| at(u as f32 / steps as f32, v as f32 / steps as f32)).collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, places.iter().map(|p| paint(*p, blue)).collect::<Vec<_>>());
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; places.len()]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, places);
        let row = steps + 1;
        mesh.insert_indices(Indices::U32((0..steps).flat_map(|v| (0..steps).flat_map(move |u| { let i = v * row + u; [i, i + 1, i + row, i + 1, i + row + 1, i + row] })).collect()));
        let world = self.app.world_mut();
        let mesh = world.resource_mut::<Assets<Mesh>>().add(mesh);
        let material = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { unlit: true, cull_mode: None, double_sided: true, ..default() });
        world.spawn((Mesh3d(mesh), MeshMaterial3d(material)));
    }

    /// Upright, `far` metres away, between `left` and `right`.
    fn wall(&mut self, far: f32, left: f32, right: f32, blue: f32) {
        self.surface(|u, v| Vec3::new(left + (right - left) * u, -20.0 + 40.0 * v, -far), 1, blue);
    }

    fn heat(&mut self, id: &str, at: Vec3, area: Vec2) -> Entity {
        self.app.world_mut().spawn((HeatSource { area, ..HeatSource::new(RecordId::new(id)) }, Transform::from_translation(at))).id()
    }

    fn tune(&mut self, name: &str, value: &str) {
        self.app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
        self.run(3);
    }

    fn run(&mut self, frames: usize) {
        for _ in 0..frames {
            self.app.update();
        }
    }

    /// The picture once every pipeline is there; none may fail. Time stands still.
    fn shoot(&mut self) -> Shot {
        self.app.world_mut().resource_mut::<Time<Virtual>>().pause();
        self.run(3);
        let begin = Instant::now();
        while !ready(&self.app) {
            self.app.update();
            assert!(begin.elapsed() < Duration::from_secs(120), "a pipeline that never came");
            std::thread::sleep(Duration::from_millis(2));
        }
        self.run(3);
        let got: Arc<Mutex<Vec<u8>>> = Arc::default();
        let sink = got.clone();
        let reader = self.app.world_mut().spawn(Readback::texture(self.target.clone())).observe(move |e: On<ReadbackComplete>| e.data.clone_into(&mut sink.lock().unwrap())).id();
        for _ in 0..200 {
            self.app.update();
            if !got.lock().unwrap().is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        self.app.world_mut().despawn(reader);
        self.app.world_mut().resource_mut::<Time<Virtual>>().unpause();
        let bytes = got.lock().unwrap().clone();
        let stride = bytes.len() / SIZE.y as usize;
        let shot = Shot(
            bytes
                .chunks_exact(stride)
                .flat_map(|row| row.as_chunks::<8>().0[..SIZE.x as usize].iter().map(|p| std::array::from_fn(|c| u16::from_le_bytes([p[c * 2], p[c * 2 + 1]]))).collect::<Vec<_>>())
                .collect(),
        );
        assert_eq!(shot.0.len(), (SIZE.x * SIZE.y) as usize);
        assert!(shot.is_sound(), "a pixel that is no number");
        shot
    }

    /// The picture without the haze and with it.
    fn both(&mut self) -> (Shot, Shot) {
        let plain = self.shoot();
        self.tune("heat.enabled", "true");
        (plain, self.shoot())
    }

    fn picture(&self) -> Option<HeatPicture> {
        self.app.world().get::<HeatPicture>(self.camera).copied()
    }
}

fn ready(app: &App) -> bool {
    app.sub_app(RenderApp).world().resource::<PipelineCache>().pipelines().all(|p| match &p.state {
        CachedPipelineState::Ok(_) => true,
        CachedPipelineState::Err(ShaderCacheError::ShaderNotLoaded(_) | ShaderCacheError::ShaderImportNotYetAvailable) | CachedPipelineState::Queued | CachedPipelineState::Creating(_) => false,
        CachedPipelineState::Err(e) => panic!("{e} {e:?}"),
    })
}

/// The fire stands 10 m away with its foot 3 m under the middle: its haze is from 2.5 m under to 1.5 m over it.
const FOOT: Vec3 = Vec3::new(0.0, -3.0, -10.0);

#[test]
#[ignore = "needs a GPU adapter"]
fn a_plume_pushes_the_picture_outward_inside_its_box_alone() {
    let mut stage = Stage::new();
    stage.heat("fire", FOOT, Vec2::ZERO);
    let (plain, hazy) = stage.both();
    let picture = stage.picture().unwrap();
    let box_ = picture.bounds();
    let mut inside = 0;
    for (x, y) in hazy.changed(&plain) {
        #[allow(clippy::cast_precision_loss)]
        let at = Vec2::new((x as f32 + 0.5) / SIZE.x as f32 * 2.0 - 1.0, 1.0 - (y as f32 + 0.5) / SIZE.y as f32 * 2.0);
        assert!(at.x >= box_.x && at.x <= box_.z && at.y >= box_.y && at.y <= box_.w, "{x} {y} changed outside {box_}");
        inside += 1;
    }
    // Under the flame's tip, where the near side of the plume begins (2.5 m under the eye, 8.5 m away at its edge: 59 pixels), nothing.
    let under = hazy.changed(&plain).filter(|c| c.1 >= 139).count();
    // At the profile's peak (0.7 m = 14 pixels), half way up, over 20 rows: what is seen comes from nearer the axis.
    #[allow(clippy::cast_precision_loss)]
    let mean = |x: u32| (80..100).map(|y| hazy.moved(&plain, x, y).x).sum::<f32>() / 20.0;
    let (left, right) = (mean(106), mean(134));
    eprintln!("{inside} pixels changed, {under} under the flame, moved {left} left, {right} right");
    assert!(inside > 2000 && under == 0, "{inside} {under}");
    // 0.4 of a radius of 20 pixels, less what the height takes, give or take the noise.
    assert!((2.0..9.0).contains(&left) && (-9.0..-2.0).contains(&right), "{left} {right}");
    // It shimmers, and does not at speed 0.
    stage.run(30);
    let later = stage.shoot();
    assert!(later.changed(&hazy).count() > 1000);
    stage.tune("heat.speed", "0");
    let (one, two) = (stage.shoot(), { stage.run(30); stage.shoot() });
    assert_eq!(one.changed(&two).count(), 0);
}

#[test]
#[ignore = "needs a GPU adapter"]
fn off_is_the_same_picture() {
    let mut stage = Stage::new();
    stage.heat("fire", FOOT, Vec2::ZERO);
    let (plain, hazy) = stage.both();
    assert!(hazy.changed(&plain).count() > 0);
    stage.tune("heat.enabled", "false");
    let off = stage.shoot();
    assert_eq!(off.changed(&plain).count(), 0);
    let left = stage.app.sub_app_mut(RenderApp).world_mut();
    assert_eq!(left.query::<&HeatPicture>().iter(left).count() + left.query::<&crate::pass::Bindings>().iter(left).count(), 0);
}

#[test]
#[ignore = "needs a GPU adapter"]
fn a_wall_in_front_hides_it() {
    let mut stage = Stage::new();
    stage.heat("fire", FOOT, Vec2::ZERO);
    stage.heat("lava", Vec3::new(0.0, -3.0, -15.0), Vec2::splat(4.0));
    // It hides the left half.
    stage.wall(5.0, -10.0, 0.0, 0.0);
    let (plain, hazy) = stage.both();
    let (left, right) = hazy.changed(&plain).fold((0, 0), |n, (x, _)| if x < 120 { (n.0 + 1, n.1) } else { (n.0, n.1 + 1) });
    eprintln!("{left} pixels changed on the wall, {right} beside it");
    assert!(left == 0 && right > 1000, "{left} {right}");
}

/// A post before the hot air keeps its edges and is not dragged into what is seen beside it.
#[test]
#[ignore = "needs a GPU adapter"]
#[allow(clippy::float_cmp)] // the same paint, untouched
fn a_post_in_front_is_not_smeared() {
    let mut stage = Stage::new();
    stage.heat("fire", FOOT, Vec2::ZERO);
    stage.heat("lava", Vec3::new(0.0, -3.0, -15.0), Vec2::splat(4.0));
    stage.wall(5.0, 0.2, 0.4, 1.0);
    let (plain, hazy) = stage.both();
    let changed = hazy.changed(&plain).count();
    let mut post = 0;
    for (x, y) in (0..SIZE.y).flat_map(|y| (0..SIZE.x).map(move |x| (x, y))) {
        let (was, is) = (plain.at(x, y)[2], hazy.at(x, y)[2]);
        assert_eq!(was, is, "the post's blue at {x} {y}");
        post += u32::from(was > 0.0);
    }
    eprintln!("{changed} pixels changed, {post} on the post");
    assert!(changed > 1000 && post > 1000, "{changed} {post}");
}

/// Air over hot ground: nothing at one's feet, most far away; and a wall that stands in it is moved at its foot more than at its head.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_layer_bends_what_is_far_and_low() {
    let mut stage = Stage::new();
    // The floor 1.7 m under the eye from 3 m to the wall at 30 m, its rows closer the nearer.
    stage.surface(|u, v| { let far = 3.0 * 10.0_f32.powf(v); Vec3::new((u - 0.5) * far * 1.6, -1.7, -far) }, 60, 0.0);
    stage.app.insert_resource(HotGround { source: RecordId::new("lava"), amount: 1.0, height_m: -1.7 });
    let (plain, hazy) = stage.both();
    #[allow(clippy::cast_precision_loss)]
    let mean = |far: f32, height: f32| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let y = (80.0 - (height - 1.7) / far * FOCAL) as u32;
        (4..SIZE.x - 4).map(|x| hazy.moved(&plain, x, y).length()).sum::<f32>() / (SIZE.x - 8) as f32
    };
    let floor = [mean(5.0, 0.0), mean(10.0, 0.0), mean(25.0, 0.0)];
    let (foot, head) = (mean(30.0, 0.5), mean(30.0, 8.0));
    eprintln!("moved: floor at 5, 10, 25 m {floor:?}; the wall's foot {foot}, its head {head}");
    assert!(floor[0] < floor[1] && floor[1] < floor[2] && floor[0] > 0.0, "{floor:?}");
    assert!(foot > 4.0 * head, "{foot} {head}");
}
