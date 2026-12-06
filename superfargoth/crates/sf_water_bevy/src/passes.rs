//! Switches on how the water's screen passes run (water.md "Water pass, refraction, reflections";
//! cost only, the picture is the same): the velocity redraw's hardware depth test, and the
//! snapshot and SSPR targets sized at the view's render resolution. In the crate's `TUNABLES`; the
//! host binds them live.

use std::sync::{Arc, Mutex};

use bevy_camera::{MainPassResolutionOverride, Viewport};
use bevy_ecs::prelude::*;
use bevy_math::UVec2;
use sf_tunables::{def, Def, Group, Lifetime, Scope, Source};

/// `water.velocity.depth_test`: [`WaterPassSettings::velocity_depth_test`].
pub const WATER_VELOCITY_DEPTH_TEST: Def<bool> = def!(bool "water.velocity.depth_test" = true)
    .help("Water motion vectors: the redraw tests the scene depth in hardware (read-only), so water hidden behind the scene is never shaded; off = every water fragment is shaded and rejected in the shader. Same picture")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// `water.targets.render_resolution`: [`WaterPassSettings::targets_render_resolution`].
pub const WATER_TARGETS_RENDER_RESOLUTION: Def<bool> = def!(bool "water.targets.render_resolution" = true)
    .help("Water snapshot and SSPR targets at the view's render resolution (an upscaler's input, e.g. DLSS Quality renders 1707x960 for 1440p); off = the window's size (the SSPR then works on texels the view never draws). Same picture")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// The passes' switches (main world, bound live by the host; the render world gets a copy each
/// frame).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaterPassSettings {
    /// [`WATER_VELOCITY_DEPTH_TEST`].
    pub velocity_depth_test: bool,
    /// [`WATER_TARGETS_RENDER_RESOLUTION`].
    pub targets_render_resolution: bool,
}

impl Default for WaterPassSettings {
    fn default() -> Self {
        Self { velocity_depth_test: WATER_VELOCITY_DEPTH_TEST.default_value(), targets_render_resolution: WATER_TARGETS_RENDER_RESOLUTION.default_value() }
    }
}

/// The pixels a view's main pass covers in its target: its viewport's far corner (position +
/// size) with the upscaler's `MainPassResolutionOverride` applied, within the target; the whole
/// target without either. The same rule in both worlds (Bevy's `Viewport::from_viewport_and_override`).
#[must_use]
pub fn main_pass_extent(viewport: Option<&Viewport>, resolution: Option<&MainPassResolutionOverride>, target: UVec2) -> UVec2 {
    Viewport::from_viewport_and_override(viewport, resolution).map_or(target, |v| (v.physical_position + v.physical_size).min(target)).max(UVec2::ONE)
}

/// What the render world measured of the first water view this frame: its main-world camera, its
/// target size and its main pass extent (with the upscaler's override, which exists only there).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MainPassSize {
    pub camera: Entity,
    pub target: UVec2,
    pub extent: UVec2,
}

/// The render world → main world report of [`MainPassSize`] per water view (shared, written each
/// frame in `Render` for the views drawn, read by the main world's target sizing on a later frame).
/// A view keeps its last entry while it draws no water, so the targets do not resize back and forth.
#[derive(Resource, Clone, Default)]
pub struct MainPassReport(pub Arc<Mutex<Vec<MainPassSize>>>);

impl MainPassReport {
    /// The last report for `camera`.
    #[must_use]
    pub fn get(&self, camera: Entity) -> Option<MainPassSize> {
        self.0.lock().ok().and_then(|g| g.iter().find(|s| s.camera == camera).copied())
    }

    /// Records `size` for its camera.
    pub fn set(&self, size: MainPassSize) {
        if let Ok(mut g) = self.0.lock() {
            match g.iter_mut().find(|s| s.camera == size.camera) {
                Some(s) => *s = size,
                None => g.push(size),
            }
        }
    }
}

/// The snapshot's and SSPR's size for `camera`: with the switch on, the render world's reported
/// extent when it is for this camera at this target size (the upscaler's render resolution, which
/// the main world cannot see); else, or before a report, `own` (what the main world sees: the
/// target, or its own viewport and override). A report for another target size (a resize not yet
/// rendered) is ignored, so the targets never shrink under a larger view.
#[must_use]
pub fn snapshot_size(enabled: bool, camera: Entity, target: UVec2, own: UVec2, report: Option<MainPassSize>) -> UVec2 {
    match report {
        Some(r) if enabled && r.camera == camera && r.target == target => r.extent.min(target).max(UVec2::ONE),
        _ => own,
    }
}
