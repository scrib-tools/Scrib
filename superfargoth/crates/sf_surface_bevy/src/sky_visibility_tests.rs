//! Sky visibility (gi.md O1): the switch and the tunables headless, the picture's brightness on a GPU.

use std::sync::{Arc, Mutex};

use bevy::camera::{Exposure, RenderTarget};
use bevy::core_pipeline::prepass::DepthPrepass;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{TextureFormat, TextureUsages};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use sf_tunables::{AnyDef, SetBy, Value};
use sf_tunables_bevy::{Tunables, TunablesPlugin};

use crate::sky_visibility::{PARAM_SLOTS, SKY_BLUR_TOLERANCE, SKY_ENABLED, SKY_FLOOR, SKY_LIFT_TEXELS, SKY_NEAR_SHARE, SKY_TERRAIN_FIRST_M, params};
use crate::{NoSurfaceShelter, SkyVisibilitySettings, SkyVisibilityWanted, SurfaceStats, SurfaceUniform, SurfaceWeatherCamera, SurfaceWeatherPlugin};

fn set(app: &mut App, def: &dyn AnyDef, value: Value) {
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let id = tunables.id(def.name()).expect("registered by the plugin");
    tunables.set_by(id, value, SetBy::Console).expect("in range");
}

/// In clear weather the switch alone turns the shelter maps on and off, the weather flags stay 0, and an
/// override of a tunable reaches the uniform.
#[test]
fn switch_and_override_change_the_uniform_in_clear_weather() {
    let mut app = crate::tests::app();
    app.add_plugins(TunablesPlugin);
    app.world_mut().spawn((Camera::default(), SurfaceWeatherCamera, GlobalTransform::default(), DepthPrepass, Msaa::Off));
    app.finish();
    set(&mut app, &SKY_ENABLED, Value::Bool(true));
    app.update();
    app.update();
    let u = *app.world().resource::<SurfaceUniform>();
    assert!(app.world().resource::<SkyVisibilityWanted>().0 && u.sky.x > 0.0 && u.flags == 0, "{u:?}");
    assert!(app.world().resource::<SurfaceStats>().shelter_redraws > 0, "the maps run in clear weather");
    set(&mut app, &SKY_FLOOR, Value::Float(0.5));
    app.update();
    app.update();
    assert!((app.world().resource::<SurfaceUniform>().sky.y - 0.5).abs() < 1e-6, "the override reaches the shader");
    set(&mut app, &SKY_ENABLED, Value::Bool(false));
    app.update();
    app.update();
    let u = *app.world().resource::<SurfaceUniform>();
    assert!(u.sky == Vec4::ZERO && u.shelter.x == 0.0, "off: no pass and no maps: {u:?}");
}

/// The march's and the blur's own tunables reach the passes' parameters.
#[test]
fn overrides_reach_the_pass_parameters() {
    let mut app = crate::tests::app();
    app.add_plugins(TunablesPlugin);
    app.finish();
    for (def, v) in [(&SKY_NEAR_SHARE, 0.5), (&SKY_TERRAIN_FIRST_M, 3.0), (&SKY_LIFT_TEXELS, 2.5), (&SKY_BLUR_TOLERANCE, 0.25)] {
        set(&mut app, def, Value::Float(v));
    }
    app.update();
    app.update();
    let bytes = params(app.world().resource::<SkyVisibilitySettings>(), app.world().resource::<SurfaceUniform>(), false);
    assert_eq!(bytes.len(), PARAM_SLOTS * 16);
    let floats: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
    assert_eq!(floats[46..50], [0.5, 3.0, 2.5, 0.25]);
}

/// Flat ambient only, seen from above: open ground is as bright as with the switch off, the bottom of an
/// alley is darker.
#[test]
#[ignore = "needs a GPU adapter"]
fn the_alley_is_darker_than_open_ground() {
    const SIZE: u32 = 256;
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .disable::<WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins((TunablesPlugin, SurfaceWeatherPlugin))
    .insert_resource(GlobalAmbientLight { brightness: 1000.0, ..default() });
    let world = app.world_mut();
    let mut image = Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let target = world.resource_mut::<Assets<Image>>().add(image);
    let mut meshes = world.resource_mut::<Assets<Mesh>>();
    let (ground, wall) = (meshes.add(Plane3d::default().mesh().size(60.0, 60.0)), meshes.add(Cuboid::new(6.0, 8.0, 14.0)));
    let material = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: Color::srgb(0.5, 0.5, 0.5), ..default() });
    world.spawn((Mesh3d(ground), MeshMaterial3d(material.clone()), NoSurfaceShelter));
    // A 2 m wide alley at x = -8 (two blocks 8 m high).
    for x in [-12.0, -4.0] {
        world.spawn((Mesh3d(wall.clone()), MeshMaterial3d(material.clone()), Transform::from_xyz(x, 4.0, 0.0)));
    }
    world.spawn((
        Camera3d::default(),
        RenderTarget::Image(target.clone().into()),
        Projection::Perspective(PerspectiveProjection { fov: 0.8, ..default() }),
        Transform::from_xyz(-8.0, 50.0, 0.0).looking_to(Vec3::NEG_Y, Vec3::NEG_Z),
        (Msaa::Off, DepthPrepass, Tonemapping::None, Exposure { ev100: 9.0 }, SurfaceWeatherCamera),
    ));
    let pixels = Arc::new(Mutex::new(Vec::<u8>::new()));
    let out = pixels.clone();
    world.spawn(Readback::texture(target)).observe(move |read: On<ReadbackComplete>| out.lock().unwrap().clone_from(&read.data));
    app.finish();
    app.cleanup();
    let run = |app: &mut App, on: bool| {
        set(app, &SKY_ENABLED, Value::Bool(on));
        for _ in 0..400 {
            app.update();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let data = pixels.lock().unwrap();
        // 256 px over 2 x 50 m x tan(0.4) = 42 m at the ground: 6 px per m, the alley in the centre.
        let at = |x: u32, y: u32| data[((y * SIZE + x) * 4) as usize];
        (at(SIZE / 2, SIZE / 2), at(SIZE - 12, SIZE / 2))
    };
    let (alley_off, open_off) = run(&mut app, false);
    let (alley, open) = run(&mut app, true);
    println!("alley {alley_off} -> {alley}, open {open_off} -> {open}");
    assert!(open_off > 40 && alley_off.abs_diff(open_off) <= 2, "flat ambient alone");
    assert!(open.abs_diff(open_off) <= 12, "open ground sees the sky");
    assert!(f32::from(alley) < 0.8 * f32::from(open), "the alley is darker");
}
