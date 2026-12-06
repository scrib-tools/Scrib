//! BG-230: Solari's lighting pipelines compile only once a view ray traces (vendored `bevy_solari`
//! patch `own, BG-230: lazy Solari pipelines`). The sky adds `SolariPlugins` for a later switch to the
//! ray-traced path; on the raster path (every preset but Ultra) those 11 compute pipelines used to
//! compile at startup (owner run 2026-12-06: 1.3 s and 2.7 s in the driver for the two largest).
//!
//! Needs a GPU device; on one without ray queries (CI's software adapter) the plugin does not load
//! and the test checks only that nothing Solari compiles.

use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{PipelineCache, PipelineDescriptor, TextureFormat};
use bevy::render::renderer::RenderDevice;
use bevy::render::RenderApp;
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use bevy_solari::SolariPlugins;

fn solari_pipelines(app: &App) -> usize {
    app.sub_app(RenderApp)
        .world()
        .resource::<PipelineCache>()
        .pipelines()
        .filter(|p| match &p.descriptor {
            PipelineDescriptor::ComputePipelineDescriptor(d) => d.label.as_deref().is_some_and(|l| l.starts_with("solari_lighting")),
            _ => false,
        })
        .count()
}

#[test]
fn solari_lighting_pipelines_wait_for_a_ray_traced_view() {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .disable::<WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins(SolariPlugins);
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(Image::new_target_texture(64, 64, TextureFormat::Rgba16Float, None));
    let camera = app.world_mut().spawn((Camera3d::default(), RenderTarget::Image(target.into()), Msaa::Off)).id();
    app.finish();
    app.cleanup();
    for _ in 0..20 {
        app.update();
    }
    assert_eq!(solari_pipelines(&app), 0, "a raster view queues no Solari lighting pipeline");

    let supported = app
        .sub_app(RenderApp)
        .world()
        .get_resource::<RenderDevice>()
        .is_some_and(|d| d.features().contains(SolariPlugins::required_wgpu_features()));
    if !supported {
        eprintln!("solari_lazy: no ray queries on this adapter; only the raster half is checked");
        return;
    }
    app.world_mut().entity_mut(camera).insert(bevy_solari::prelude::SolariLighting::default());
    for _ in 0..5 {
        app.update();
    }
    assert!(solari_pipelines(&app) > 0, "a ray-traced view queues the lighting pipelines");
}
