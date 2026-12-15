//! The far weather's march, the translucent media pass and the composite on a real device: their
//! pipelines build and their dispatches validate (wgpu panics on a validation error).

use bevy::app::PluginGroup;
use bevy::prelude::*;
use bevy::camera::RenderTarget;
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{CachedPipelineState, PipelineCache, TextureFormat};
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;

use crate::weather_map::{MapView, WeatherMapGpu};
use crate::{CloudCamera, CloudsPlugin, Fog};

/// A map with far weather in it, whatever the climates say.
fn wet_map(mut map: ResMut<WeatherMapGpu>) {
    map.active = Some(MapView { window: IVec2::ZERO, size: 256, texel_m: 64.0, band_m: 256.0, envelope: [800.0, 3_000.0, 0.0, 1.0], valley: 0.01 });
}

#[test]
#[ignore = "needs a GPU adapter"]
fn far_weather_passes_build_and_run() {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .disable::<WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins((sf_tunables_bevy::TunablesPlugin, sf_sky_bevy::SkyPlugin::default(), CloudsPlugin::default()));
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(Image::new_target_texture(640, 360, TextureFormat::Rgba8UnormSrgb, None));
    app.sub_app_mut(RenderApp).add_systems(Render, wet_map.in_set(RenderSystems::PrepareResources));
    app.finish();
    app.cleanup();
    app.world_mut().resource_mut::<Fog>().settings.height.density = 1e-4;
    app.world_mut().spawn((sf_sky_bevy::SkyCamera::default(), CloudCamera, RenderTarget::Image(target.into()), Msaa::Off, Transform::from_xyz(0.0, 30.0, 0.0)));
    let wanted = ["atmos_far_weather", "atmos_translucent_media", "atmos_fog_map", "atmos_valley_fog", "atmos_froxel_inject", "clouds_trace_1", "clouds_composite_1"];
    let (mut ran, mut last) = (0, Vec::new());
    for _ in 0..3_000 {
        app.update();
        std::thread::sleep(std::time::Duration::from_millis(5));
        let world = app.sub_app(RenderApp).world();
        let mut built = Vec::new();
        for p in world.resource::<PipelineCache>().pipelines() {
            let label = match &p.descriptor {
                bevy::render::render_resource::PipelineDescriptor::ComputePipelineDescriptor(d) => d.label.clone(),
                bevy::render::render_resource::PipelineDescriptor::RenderPipelineDescriptor(d) => d.label.clone(),
                bevy::render::render_resource::PipelineDescriptor::MeshPipelineDescriptor(_) => None,
            };
            let label = label.unwrap_or_default();
            if wanted.contains(&label.as_ref()) {
                match &p.state {
                    CachedPipelineState::Ok(_) => built.push(label.to_string()),
                    CachedPipelineState::Err(e) => assert!(format!("{e:?}").contains("NotLoaded") || format!("{e:?}").contains("NotReady"), "{label}: {e:?}"),
                    _ => {}
                }
            }
        }
        ran += u32::from(wanted.iter().all(|w| built.iter().any(|b| b == w)) && crate::render::far_weather_runs(app.sub_app_mut(RenderApp).world_mut()) && crate::fog_map::valley_runs(app.sub_app_mut(RenderApp).world_mut()));
        last.clone_from(&built);
        if ran > 30 {
            println!("built: {built:?}; the far march ran {ran} frames");
            return;
        }
    }
    let world = app.sub_app_mut(RenderApp).world_mut();
    let (far, valley) = (crate::render::far_weather_runs(world), crate::fog_map::valley_runs(world));
    panic!("ran {ran} frames; built {last:?}; far weather {far}, valley fog {valley}");
}
