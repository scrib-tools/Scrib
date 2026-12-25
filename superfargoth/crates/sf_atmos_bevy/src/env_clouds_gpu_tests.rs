//! The sky's environment cube on a real device: with the switch on, the deck is in it; off, or without clouds, the clear sky.

use bevy::app::PluginGroup;
use bevy::camera::RenderTarget;
use bevy::pbr::AtmosphereEnvironmentMap;
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{CachedPipelineState, PipelineCache, PipelineDescriptor, TextureFormat, TextureUsages};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;

use crate::{CloudCamera, Clouds, CloudsPlugin, CLOUDS_ENV};

/// What was read last, and whether the clouds are to be on: the filtered cube a surface lights itself from.
#[derive(Resource, Default)]
struct Read(Option<Vec<u8>>);

/// Mean light of the cube face that looks up (rgba16f), nits.
fn mean_up(bytes: &[u8]) -> [f32; 3] {
    let face = bytes.len() / 6;
    let half = |b: &[u8]| {
        let h = u16::from_le_bytes([b[0], b[1]]);
        let (e, m) = (i32::from((h >> 10) & 31), f32::from(h & 1023));
        if e == 0 { m / 1024.0 * 2f32.powi(-14) } else { (1.0 + m / 1024.0) * 2f32.powi(e - 15) }
    };
    let up = &bytes[2 * face..3 * face];
    let mut sum = [0.0; 3];
    for texel in up.as_chunks::<8>().0 {
        for c in 0..3 {
            sum[c] += half(&texel[2 * c..]);
        }
    }
    #[allow(clippy::cast_precision_loss)]
    sum.map(|s| s / (up.len() / 8) as f32)
}

/// The filtered cube can be read back (Bevy makes it for the shaders only): before it first goes to the GPU.
fn let_it_be_read(lights: Query<&EnvironmentMapLight, Added<EnvironmentMapLight>>, mut images: ResMut<Assets<Image>>) {
    for light in &lights {
        if let Some(mut image) = images.get_mut(&light.diffuse_map) {
            image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        }
    }
}

fn switch(app: &mut App, on: bool) {
    let store = &mut app.world_mut().resource_mut::<sf_tunables_bevy::Tunables>().0;
    let id = store.id(CLOUDS_ENV.name()).expect("registered");
    store.set(id, sf_tunables::Value::Bool(on)).expect("a switch");
}

fn up_with(app: &mut App, camera: Entity, on: bool, coverage: f32) -> [f32; 3] {
    switch(app, on);
    app.world_mut().resource_mut::<Clouds>().settings.weather.coverage = coverage;
    // Six faces, then at least one filtering of the cube with them (every eighth frame).
    for _ in 0..20 {
        app.update();
    }
    let light = app.world().get::<EnvironmentMapLight>(camera).expect("filtered").diffuse_map.clone();
    println!("clouds {on}, cover {coverage}");
    app.world_mut().resource_mut::<Read>().0 = None;
    let reader = app.world_mut().spawn(Readback::texture(light)).id();
    for _ in 0..200 {
        app.update();
        if let Some(bytes) = app.world_mut().resource_mut::<Read>().0.take() {
            app.world_mut().despawn(reader);
            return mean_up(&bytes);
        }
    }
    panic!("the cube was never read back");
}

/// A sky camera under a full deck, its environment clouds marched.
fn overcast() -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .disable::<WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins((sf_tunables_bevy::TunablesPlugin, sf_sky_bevy::SkyPlugin::default(), CloudsPlugin::default()))
    .init_resource::<Read>()
    .add_systems(PostUpdate, let_it_be_read)
    .add_observer(|got: On<ReadbackComplete>, mut read: ResMut<Read>| read.0 = Some(got.data.clone()));
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(Image::new_target_texture(64, 36, TextureFormat::Rgba8UnormSrgb, None));
    app.finish();
    app.cleanup();
    let camera = app.world_mut().spawn((sf_sky_bevy::SkyCamera::default(), CloudCamera, RenderTarget::Image(target.into()), Msaa::Off, Transform::from_xyz(0.0, 30.0, 0.0))).id();
    // Pipelines and noise are built off the thread.
    switch(&mut app, true);
    app.world_mut().resource_mut::<Clouds>().enabled = true;
    app.world_mut().resource_mut::<Clouds>().settings.weather.coverage = 1.0;
    let (mut marched, mut frames) = (false, 0);
    let start = std::time::Instant::now();
    while !marched && start.elapsed().as_secs() < 40 {
        app.update();
        std::thread::sleep(std::time::Duration::from_millis(10));
        frames += 1;
        marched = crate::render::env_marched(app.sub_app_mut(bevy::render::RenderApp).world_mut());
    }
    println!("marched after {:?}", start.elapsed());
    if !marched {
        println!("frames {frames}, noise {}, view {}", app.world().resource::<crate::CloudImages>().noise.is_some(), app.world().get::<AtmosphereEnvironmentMap>(camera).is_some());
        for p in app.sub_app(bevy::render::RenderApp).world().resource::<PipelineCache>().pipelines() {
            if let PipelineDescriptor::RenderPipelineDescriptor(d) = &p.descriptor {
                println!("{:?}: {}", d.label, match &p.state { CachedPipelineState::Ok(_) => "built".into(), CachedPipelineState::Err(e) => format!("{e:?}").chars().take(300).collect::<String>(), _ => "waits".into() });
            }
        }
    }
    assert!(marched, "the clouds were never marched");
    (app, camera)
}

#[test]
#[ignore = "needs a GPU adapter"]
fn an_overcast_sky_is_in_the_light_of_the_sky() {
    let (mut app, camera) = overcast();
    let clear = up_with(&mut app, camera, false, 1.0);
    let deck = up_with(&mut app, camera, true, 1.0);
    let none = up_with(&mut app, camera, true, 0.0);
    let off = up_with(&mut app, camera, false, 1.0);
    println!("light from above, nits: clear {clear:?}, deck {deck:?}, no cover {none:?}, off again {off:?}");
    let blue = |c: [f32; 3]| c[2] / c[0].max(1e-3);
    let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a / b - 1.0).abs() < 0.05);
    assert!(clear.iter().chain(&deck).all(|v| v.is_finite() && *v > 0.0));
    assert!(blue(deck) < 0.8 * blue(clear), "a deck is greyer than the clear sky");
    assert!(near(none, clear), "without cover the sky is clear");
    assert!(near(off, clear), "switched off, nothing of the clouds stays");
}

/// What the deck gives by the marched clouds and by the flat light that stands in for them, over the sun's height.
#[test]
#[ignore = "needs a GPU adapter; prints a measurement"]
fn the_deck_light_by_sun_height_and_once_on_surfaces() {
    let (mut app, camera) = overcast();
    app.world_mut().resource_mut::<sf_sky_bevy::GameClock>().paused = true;
    let grey = |c: [f32; 3]| sf_sky_bevy::sf_sky::luminance(Vec3::from(c));
    for hour in [5.0, 6.0, 7.0, 9.0, 12.0] {
        let day_ms = app.world().resource::<sf_sky_bevy::SkyConfig>().0.calendar.day_ms();
        let mut clock = sf_sky_bevy::GameClock::at(172.0, hour, day_ms);
        clock.paused = true;
        app.insert_resource(clock);
        app.world_mut().resource_mut::<sf_sky_bevy::WeatherState>().0.cloud_cover = 1.0;
        let clear = grey(up_with(&mut app, camera, false, 1.0));
        let deck = grey(up_with(&mut app, camera, true, 1.0));
        // In a real frame the surfaces' ambient is without the deck's part, the camera's own (fog, water, particles) keeps it.
        let own = app.world().get::<AmbientLight>(camera).expect("driven").brightness;
        let render = app.sub_app_mut(bevy::render::RenderApp).world_mut();
        let drawn = render.query::<&AmbientLight>().iter(render).map(|a| a.brightness).fold(f32::INFINITY, f32::min);
        let sky = &app.world().resource::<sf_sky_bevy::CurrentSky>().0;
        assert!((own - sky.flat_ambient()).abs() < 1.0 && (drawn - sky.ambient).abs() < 1.0, "own {own}, drawn {drawn}, floor {}", sky.ambient);
        println!("DECK sun {:.1} deg | clear {clear:.0} | marched deck {deck:.0} | flat {:.0} nits", sky.celestial.sun.elevation_deg(), sky.cloud_ambient);
    }
}
