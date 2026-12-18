//! The edges of the finished picture: a tint by side, a darker and greyer rim and a radial blur, in
//! one fullscreen pass (`docs/specs/first-person-eye.md` "Screen edges"). [`ScreenEdges`] on a
//! camera is plain numbers; who sets them, and when, is the host's.
//!
//! Bevy's own [`FullscreenMaterial`], after tonemapping and the last sharpening: the temporal
//! history never sees it, the tint does not change with the exposure, and a HUD drawn by a later
//! camera stays untouched. With nothing to draw the component is not extracted, so there is no
//! uniform, no bind group and no pass.

use bevy_anti_alias::contrast_adaptive_sharpening::cas;
use bevy_app::{App, Plugin};
use bevy_asset::embedded_asset;
use bevy_camera::Camera;
use bevy_core_pipeline::Core3dSystems;
use bevy_core_pipeline::fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin};
use bevy_core_pipeline::tonemapping::tonemapping;
use bevy_ecs::prelude::*;
use bevy_ecs::query::QueryItem;
use bevy_ecs::schedule::ScheduleConfigs;
use bevy_ecs::system::BoxedSystem;
use bevy_math::{Vec3, Vec4};
use bevy_render::RenderApp;
use bevy_render::extract_component::ExtractComponent;
use bevy_render::render_resource::ShaderType;
use bevy_render::sync_component::SyncComponent;
use bevy_shader::ShaderRef;

#[cfg(test)]
mod tests;

/// What to do to the edges of this camera's picture. A reach is how far an effect comes in from the
/// edge, as a share of the way to the centre; the centre itself is never touched.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct ScreenEdges {
    /// Opacity of the tint at each edge, 0 to 1: left, right, top, bottom. Equal values make a ring.
    pub tint_sides: Vec4,
    /// The tint, linear and display-referred.
    pub tint: Vec3,
    pub tint_reach: f32,
    /// Share of the light taken away at the edge, and of the colour.
    pub darken: f32,
    pub desaturate: f32,
    pub rim_reach: f32,
    /// Length of the blur at the edge, as a share of the distance to the centre.
    pub blur: f32,
    pub blur_reach: f32,
    /// Samples along the blur.
    pub blur_taps: f32,
}

impl ScreenEdges {
    /// Whether anything would change on screen.
    #[must_use]
    pub fn draws(&self) -> bool {
        (self.tint_reach > 0.0 && self.tint_sides.max_element() > 0.0)
            || (self.rim_reach > 0.0 && (self.darken > 0.0 || self.desaturate > 0.0))
            || (self.blur_reach > 0.0 && self.blur > 0.0)
    }
}

impl SyncComponent<RenderApp> for ScreenEdges {
    type Target = Self;
}

impl ExtractComponent<RenderApp> for ScreenEdges {
    type QueryData = &'static Self;
    type QueryFilter = With<Camera>;
    type Out = Self;

    /// `None` takes the last frame's away too: no pass.
    fn extract_component(item: QueryItem<Self::QueryData>) -> Option<Self> {
        item.draws().then_some(*item)
    }
}

impl FullscreenMaterial for ScreenEdges {
    fn fragment_shader() -> ShaderRef {
        "embedded://sf_screen_edges_bevy/screen_edges.wesl".into()
    }

    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system.in_set(Core3dSystems::PostProcess).after(tonemapping).after(cas)
    }
}

/// Draws [`ScreenEdges`].
pub struct ScreenEdgesPlugin;

impl Plugin for ScreenEdgesPlugin {
    fn build(&self, app: &mut App) {
        // Headless: the component is plain data, nothing draws it.
        if app.get_sub_app(RenderApp).is_none() {
            return;
        }
        embedded_asset!(app, "screen_edges.wesl");
        app.add_plugins(FullscreenMaterialPlugin::<ScreenEdges>::default());
    }
}
