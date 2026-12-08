//! A flat background that follows the exposure (exposure-tonemap.md "2d, what did not follow the eye"). Bevy clears to a
//! colour as it is, so behind a room whose camera adapts it would brighten or darken against the room.
//!
//! Scaled in the render world: only there is the exposure the frame is drawn with known. The main world's is a
//! frame older, and after a cut a frame would show the background off by all the eye adapted. Where the view
//! isn't pre-exposed (the ray-traced path) that is the reference, and tonemapping corrects the whole image.

use bevy_app::App;
use bevy_camera::{ClearColorConfig, Exposure};
use bevy_color::LinearRgba;
use bevy_ecs::prelude::*;
use bevy_ecs::query::QueryItem;
use bevy_render::camera::ExtractedCamera;
use bevy_render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy_render::sync_component::SyncComponent;
use bevy_render::view::prepare_view_targets;
use bevy_render::{Render, RenderApp, RenderSystems};

/// What a camera clears to, exposed like the scene; replaces its `Camera::clear_color`.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct ExposedBackground {
    /// As it shows on screen (before tonemapping) at `ev100`.
    pub color: LinearRgba,
    pub ev100: f32,
}

impl ExposedBackground {
    /// The clear colour of a view drawn with `exposure` (`Exposure::exposure`).
    #[must_use]
    pub fn at(&self, exposure: f32) -> LinearRgba {
        let ratio = exposure / Exposure { ev100: self.ev100 }.exposure();
        let c = self.color;
        LinearRgba { red: c.red * ratio, green: c.green * ratio, blue: c.blue * ratio, alpha: c.alpha }
    }
}

impl SyncComponent<RenderApp> for ExposedBackground {
    type Target = Self;
}

impl ExtractComponent<RenderApp> for ExposedBackground {
    type QueryData = &'static Self;
    type QueryFilter = ();
    type Out = Self;

    fn extract_component(item: QueryItem<'_, '_, Self::QueryData>) -> Option<Self> {
        Some(*item)
    }
}

pub(crate) fn build(app: &mut App) {
    app.add_plugins(ExtractComponentPlugin::<ExposedBackground>::default());
    if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
        // The adapted exposure is on the camera since `CreateViews`.
        render_app.add_systems(Render, expose_backgrounds.in_set(RenderSystems::PrepareViews).before(prepare_view_targets));
    }
}

pub(crate) fn expose_backgrounds(mut cameras: Query<(&mut ExtractedCamera, &ExposedBackground)>) {
    for (mut camera, background) in &mut cameras {
        camera.clear_color = ClearColorConfig::Custom(background.at(camera.exposure).into());
    }
}
