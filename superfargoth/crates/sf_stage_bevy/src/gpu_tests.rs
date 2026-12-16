//! The stage drawn on the GPU: its shader compiles, the body is opaque, the place around it clear, the edges soft. Run by
//! hand: `cargo test -p sf_stage_bevy gpu -- --ignored --nocapture`. How good it looks is the owner's to judge.

use std::time::{Duration, Instant};

use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy::window::ExitCondition;
use sf_character_bevy::StageCopy;
use sf_picture_bevy::{LightSet, PicturePlugin};
use sf_tunables::{Tunables, Value};
use sf_view_bevy::{Offscreen, stage_layers};

use crate::{StagePicture, StagePlugin, StageShot, StageView, tunables};

/// The screen; its width is a multiple of 64: rows without padding.
const SCREEN: UVec2 = UVec2::new(640, 384);

#[derive(Component, Default)]
struct Pixels(Vec<u8>);

/// Reads `image` back each frame into an entity's [`Pixels`].
fn read_back(app: &mut App, image: Handle<Image>) -> Entity {
    let keep = |read: On<ReadbackComplete>, mut pixels: Query<&mut Pixels>| pixels.get_mut(read.entity).unwrap().0.clone_from(&read.data);
    app.world_mut().spawn((Readback::texture(image), Pixels::default())).observe(keep).id()
}

fn frames(app: &mut App, at_least: usize, seconds: f32) {
    let start = Instant::now();
    let mut n = 0;
    while n < at_least || start.elapsed() < Duration::from_secs_f32(seconds) {
        app.update();
        n += 1;
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// A leaf: opaque inside a circle, a hole in alpha around it.
fn leaf() -> Image {
    let px = 64_u32;
    #[allow(clippy::cast_precision_loss)] // a small texture
    let inside = |i: u32| Vec2::new((i % px) as f32 - 31.5, (i / px) as f32 - 31.5).length() < 28.0;
    let data = (0..px * px).flat_map(|i| [60, 160, 60, if inside(i) { 255 } else { 0 }]).collect();
    let size = Extent3d { width: px, height: px, depth_or_array_layers: 1 };
    Image::new(size, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::all())
}

/// A pillar, and beside it a leaf cut out of a square by its texture.
#[test]
#[ignore = "needs a GPU adapter"]
fn gpu_the_stage_is_opaque_on_the_body_clear_around_it_and_soft_on_its_edges() {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins((PicturePlugin { folder: None }, StagePlugin));
    app.finish();
    app.cleanup();
    let set = |app: &mut App, def: &sf_tunables::Def<f32>, value: f64| {
        let mut store = app.world_mut().resource_mut::<sf_tunables_bevy::Tunables>();
        let store: &mut Tunables = &mut store.0;
        let id = store.id_of(def).expect("registered").untyped();
        store.set(id, Value::Float(value)).expect("set");
    };
    set(&mut app, &tunables::GLOW, 0.0);

    let world = app.world_mut();
    let mut add = |mesh: Mesh, material: StandardMaterial| {
        (Mesh3d(world.resource_mut::<Assets<Mesh>>().add(mesh)), MeshMaterial3d(world.resource_mut::<Assets<StandardMaterial>>().add(material)))
    };
    let pillar = add(Cuboid::new(0.6, 1.8, 0.6).into(), StandardMaterial { base_color: Color::srgb(0.8, 0.2, 0.2), ..default() });
    let leaf = world.resource_mut::<Assets<Image>>().add(leaf());
    let mut add = |mesh: Mesh, material: StandardMaterial| {
        (Mesh3d(world.resource_mut::<Assets<Mesh>>().add(mesh)), MeshMaterial3d(world.resource_mut::<Assets<StandardMaterial>>().add(material)))
    };
    let leaf = add(Rectangle::new(0.8, 0.8).into(), StandardMaterial { base_color_texture: Some(leaf), alpha_mode: AlphaMode::Mask(0.5), ..default() });
    let body = world.spawn((Transform::from_xyz(3.0, 5.0, -2.0), Visibility::default())).id();
    let on = || (StageCopy, Offscreen, stage_layers(), Visibility::Visible, ChildOf(body));
    world.spawn((pillar, Transform::from_xyz(0.0, 1.0, 0.0), on()));
    world.spawn((leaf, Transform::from_xyz(1.0, 1.0, 0.0), on()));

    let mut target = Image::new_target_texture(SCREEN.x, SCREEN.y, TextureFormat::Rgba8UnormSrgb, None);
    target.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let target = world.resource_mut::<Assets<Image>>().add(target);
    let clear = Camera { clear_color: Color::NONE.into(), ..default() };
    let ui = world.spawn((Camera2d, clear, RenderTarget::Image(target.clone().into()), RenderLayers::layer(5))).id();
    let full = Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() };
    let shot = StageShot { eye: Vec3::new(0.0, 1.0, 4.0), shown: Vec3::Y, aim: Vec3::Y, fov_deg: 40.0 };
    let lights = LightSet::from_tunables(&Tunables::default());
    let view = StageView { subject: body, shot, blend_s: 0.0, lights, glow: LinearRgba::WHITE, glow_scale: Vec2::ONE, frame: Vec2::ONE };
    let node = world.spawn((full, view, UiTargetCamera(ui))).id();

    let start = Instant::now();
    let mut waited = 0;
    while !app.world().get::<StagePicture>(node).is_some_and(|p| p.ready() && p.shown() >= 1.0) {
        assert!(start.elapsed() < Duration::from_secs(60), "no picture");
        app.update();
        waited += 1;
        std::thread::sleep(Duration::from_millis(1));
    }
    let picture = app.world().get::<StagePicture>(node).unwrap().image().unwrap().clone();
    let size = app.world().resource::<Assets<Image>>().get(&picture).unwrap().size();
    assert_eq!(size, SCREEN * 2);
    let (drawn, screen) = (read_back(&mut app, picture), read_back(&mut app, target));
    frames(&mut app, 30, 2.0);
    let pixels = |app: &App, of: Entity| app.world().get::<Pixels>(of).unwrap().0.as_chunks::<4>().0.to_vec();
    let at = |data: &[[u8; 4]], size: UVec2, x: f32, y: f32| {
        let p = (size.as_vec2() * Vec2::new(x, y)).as_uvec2().min(size - 1);
        data[(p.y * size.x + p.x) as usize]
    };
    let (picture, shown) = (pixels(&app, drawn), pixels(&app, screen));
    println!("ready after {waited} frames; pillar in the picture {:?}, on the screen {:?}", at(&picture, size, 0.5, 0.5), at(&shown, SCREEN, 0.5, 0.5));
    for (what, data, size) in [("picture", &picture, size), ("screen", &shown, SCREEN)] {
        let middle = at(data, size, 0.5, 0.5);
        assert_eq!(middle[3], 255, "{what}: the pillar is opaque");
        assert!(middle[0] > 60 && middle[0] > middle[1] * 2, "{what}: in its own colour: {middle:?}");
        for (x, y) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            assert_eq!(at(data, size, x, y), [0; 4], "{what}: clear at {x} {y}");
        }
    }
    // The leaf stands right of the pillar (the camera looks at the body's front, its left side on the right).
    let soft = |data: &[[u8; 4]], size: UVec2| {
        let right = (0..size.y).flat_map(|y| (size.x * 60 / 100..size.x).map(move |x| (y * size.x + x) as usize));
        right.map(|i| data[i][3]).fold((0, 0), |(soft, full), a| (soft + usize::from(a > 0 && a < 255), full + usize::from(a == 255)))
    };
    let (drawn, seen) = (soft(&picture, size), soft(&shown, SCREEN));
    println!("the leaf, (partly covered, opaque) pixels: in the picture {drawn:?}, on the screen {seen:?}");
    assert!(drawn.1 > 1000, "the leaf is there");
    assert!(seen.0 > 30, "its cut edge is soft on the screen");

    // The glow: behind the body, gone before the corners.
    set(&mut app, &tunables::GLOW, 0.5);
    frames(&mut app, 30, 1.0);
    let glowing = pixels(&app, screen);
    let (beside, corner) = (at(&glowing, SCREEN, 0.38, 0.5), at(&glowing, SCREEN, 0.0, 0.0));
    println!("with a glow: beside the pillar {beside:?}, corner {corner:?}");
    assert!((20..200).contains(&beside[3]) && corner == [0; 4]);
    assert_eq!(at(&glowing, SCREEN, 0.5, 0.5)[3], 255);
}
