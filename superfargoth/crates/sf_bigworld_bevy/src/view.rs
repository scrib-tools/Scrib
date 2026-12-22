//! How large things are on the screen of the camera the forest follows.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use bevy_app::App;
use bevy_camera::{Camera, MainPassResolutionOverride, PerspectiveProjection, Projection};
use bevy_ecs::prelude::*;
use bevy_render::camera::ExtractedCamera;
use bevy_render::sync_world::MainEntity;
use bevy_render::{Render, RenderApp, RenderSystems};
use bevy_transform::components::GlobalTransform;
use sf_bigworld::ViewScale;

pub(crate) type ViewData = (Entity, &'static Camera, &'static Projection, &'static GlobalTransform);

/// Height in pixels each camera's main pass really draws at, reported by the render world: an upscaler's render
/// resolution (`MainPassResolutionOverride`) exists only there. Only cameras that have one are listed.
#[derive(Resource, Clone, Default)]
pub(crate) struct MainPassHeights(Arc<Mutex<HashMap<Entity, u32>>>);

#[allow(clippy::needless_pass_by_value)] // system parameters
fn report_heights(
    views: Query<(&MainEntity, &MainPassResolutionOverride), With<ExtractedCamera>>,
    report: Res<MainPassHeights>,
) {
    let mut heights = report.0.lock().unwrap_or_else(PoisonError::into_inner);
    heights.clear();
    heights.extend(views.iter().map(|(main, size)| (main.id(), size.0.y)));
}

impl MainPassHeights {
    /// `None` while the camera has no picture yet.
    pub(crate) fn scale(&self, entity: Entity, camera: &Camera, lens: &PerspectiveProjection) -> Option<ViewScale> {
        let reported = self.0.lock().unwrap_or_else(PoisonError::into_inner).get(&entity).copied();
        let px = reported.or_else(|| camera.physical_viewport_size().map(|s| s.y)).filter(|px| *px > 0)?;
        #[allow(clippy::cast_precision_loss, reason = "a screen height")]
        let px = px as f32;
        Some(ViewScale::new(px, lens.fov))
    }
}

/// Adds [`MainPassHeights`] and its reporter, once however many plugins ask.
pub(crate) fn add(app: &mut App) {
    if app.world().contains_resource::<MainPassHeights>() {
        return;
    }
    let heights = MainPassHeights::default();
    app.insert_resource(heights.clone());
    if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
        render_app
            .insert_resource(heights)
            .add_systems(Render, report_heights.in_set(RenderSystems::PrepareResources));
    }
}
