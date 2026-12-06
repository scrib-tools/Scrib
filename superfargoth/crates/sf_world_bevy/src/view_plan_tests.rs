//! `ViewPipelinePlan`'s rules and the render-world system that feeds it (BG-233).

use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy_material::descriptor::{CachedComputePipelineId, CachedRenderPipelineId};

use crate::{PlannedView, ViewPipelineId, ViewPipelinePlan};

const HDR: PlannedView = PlannedView { msaa_samples: 4, main_texture_format: TextureFormat::Rgba16Float };
const SDR: PlannedView = PlannedView { msaa_samples: 1, main_texture_format: TextureFormat::Rgba8UnormSrgb };

#[test]
fn an_inactive_plan_is_inert() {
    let mut plan = ViewPipelinePlan::default();
    plan.set_views([HDR]);
    assert!(plan.views().is_empty(), "no planned view while inactive");
    plan.note("sky", CachedRenderPipelineId::new(1));
    assert!(plan.pipelines().is_empty(), "nothing is counted while inactive");
    plan.set_active(true);
    assert_eq!(plan.views(), [HDR], "the views learnt meanwhile are kept");
}

#[test]
fn an_empty_view_list_keeps_the_last_views_and_duplicates_collapse() {
    let mut plan = ViewPipelinePlan::default();
    plan.set_active(true);
    plan.set_views([HDR, SDR, HDR]);
    assert_eq!(plan.views(), [HDR, SDR]);
    plan.set_views([]);
    assert_eq!(plan.views(), [HDR, SDR], "no live camera: the last views stay");
    plan.set_views([SDR]);
    assert_eq!(plan.views(), [SDR]);
}

#[test]
fn each_pipeline_id_is_counted_once() {
    let mut plan = ViewPipelinePlan::default();
    plan.set_active(true);
    let (a, b) = (CachedRenderPipelineId::new(1), CachedRenderPipelineId::new(2));
    plan.note("sky", a);
    plan.note("clouds", a);
    plan.note("clouds", b);
    plan.note("clouds", b);
    plan.note("fog", CachedComputePipelineId::new(1));
    let sources: Vec<_> = plan.pipelines().iter().map(|(s, _)| *s).collect();
    assert_eq!(sources, ["sky", "clouds", "fog"], "the first source keeps an id; a compute id is its own");
    assert_eq!(plan.pipelines()[0].1, ViewPipelineId::Render(a));
}

#[test]
fn the_light_shaft_switch_is_off_until_set() {
    let mut plan = ViewPipelinePlan::default();
    assert!(!plan.light_shafts());
    plan.set_light_shafts(true);
    assert!(plan.light_shafts());
}

/// The render world's `plan_view_targets` takes a `Camera3d`'s MSAA and main texture format. Needs a
/// GPU adapter (a `ViewTarget` is made from real textures): `cargo test -p sf_world_bevy --lib
/// view_plan_tests -- --ignored`.
#[test]
#[ignore = "needs a GPU adapter"]
fn plan_view_targets_learns_a_cameras_msaa_and_format() {
    use bevy::camera::RenderTarget;
    use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
    use bevy::render::settings::WgpuSettings;
    use bevy::render::view::{Msaa, ViewTarget};
    use bevy::render::{RenderApp, RenderPlugin, RenderSystems};
    use bevy::window::ExitCondition;
    use bevy::winit::WinitPlugin;

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { render_creation: WgpuSettings::default().into(), ..default() })
            .disable::<WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    );
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(Image::new_target_texture(64, 64, TextureFormat::Rgba8UnormSrgb, None));
    app.world_mut().spawn((Camera3d::default(), Msaa::Sample4, RenderTarget::Image(target.into())));
    {
        let render = app.sub_app_mut(RenderApp);
        render.init_resource::<ViewPipelinePlan>();
        render.world_mut().resource_mut::<ViewPipelinePlan>().set_active(true);
        render.add_systems(bevy::render::Render, bevy::pbr::precache::plan_view_targets.in_set(RenderSystems::Queue));
    }
    app.finish();
    app.cleanup();
    for _ in 0..10 {
        app.update();
    }
    let render = app.sub_app_mut(RenderApp).world_mut();
    let expected = render
        .query::<(&Msaa, &ViewTarget)>()
        .iter(render)
        .map(|(m, t)| PlannedView { msaa_samples: m.samples(), main_texture_format: t.main_texture_format() })
        .collect::<Vec<_>>();
    assert_eq!(expected.len(), 1, "the camera's view target is prepared");
    assert_eq!(expected[0].msaa_samples, 4);
    assert_eq!(render.resource::<ViewPipelinePlan>().views(), expected);
}
