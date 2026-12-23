//! The transparent draw order, in one place (water.md "Render order").
//!
//! Bevy sorts `Transparent3d` back to front by the view depth of each draw's
//! mesh AABB centre (plus the material's `depth_bias`). That key means nothing
//! for draws whose geometry is placed in the shader: the water clipmap and the
//! camera-wrapped precipitation boxes both sit at the world origin, so their
//! order flipped with the camera pitch, and the water (drawn second, writing
//! its refracted colour) erased the rain in front of it.
//!
//! Tag such draws with a [`DrawBand`]; [`RenderOrderPlugin`] rewrites their sort
//! keys before Bevy's sort, so `Transparent3d` draws
//! 1. [`DrawBand::Refractive`]: surfaces that refract the opaque scene (water),
//!    right after the opaque pass and its snapshot;
//! 2. [`DrawBand::Sorted`] (the default, untagged): every other translucent,
//!    back to front by Bevy's key;
//! 3. [`DrawBand::Overlay`]: camera-local volumes (precipitation, particles),
//!    last, ranked by `order` (ascending: higher draws on top).
//!
//! The plugin also holds [`TranslucentFog`], the fog every translucent applies
//! to itself (render-order.md rule 1), and its shader module
//! `sf_render_order_bevy::translucent_fog`, the medium the view is in for them
//! ([`TranslucentMedium`], [`ViewMedium`]: water fog on translucents,
//! water-translucents.md), and the shared rain rings
//! `sf_render_order_bevy::rain_rings` (rain on puddles and on water bodies, R1:
//! both import this crate's modules, neither depends on the other). On the CPU, the light that reaches what no lighting pass shades
//! ([`light_pairs`], [`view_ambient`], [`light_of`]).
//!
//! Crates that tag draws, fog translucents or ring rain add the plugin if it is missing.

use std::any::TypeId;
use std::collections::HashSet;

use bevy_app::{App, Plugin};
use bevy_core_pipeline::core_3d::{Transparent3d, TransparentSortingInfo3d};
use bevy_ecs::prelude::*;
use bevy_math::{Vec2, Vec3};
use bevy_render::render_phase::{ViewSortedRenderPhases, sort_phase_system};
use bevy_render::sync_world::{MainEntity, MainEntityHashMap};
use bevy_render::view::ExtractedView;
use bevy_render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems};

/// The plugins [`add_drawing_plugin`] built with no render world.
#[derive(Resource, Default)]
struct BuiltWithoutRenderer(HashSet<TypeId>);

/// Adds `plugin` once, for one whose `finish` needs the render world (`bevy_hanabi`'s panics without). An app with no
/// render backend (a headless test of the whole game) gets its main-world half only: `build` runs, `finish` never does.
/// After `RenderPlugin`, which makes the render world while it is built.
pub fn add_drawing_plugin<P: Plugin>(app: &mut App, plugin: P) {
    if app.is_plugin_added::<P>() {
        return;
    }
    if app.get_sub_app(RenderApp).is_some() {
        app.add_plugins(plugin);
    } else if app.world_mut().get_resource_or_init::<BuiltWithoutRenderer>().0.insert(TypeId::of::<P>()) {
        plugin.build(app);
    }
}

mod fog;
mod light;
mod medium;
mod passes;
mod sky_motion;
pub use fog::{NO_FOG, TranslucentFog, froxel_fog_lookup_text, particle_fog_text};
pub use light::{LightItem, LightTransmittance, light_of, light_pairs, view_ambient};
pub use medium::{MEDIUM_NONE, MEDIUM_PLANE, MEDIUM_TEXELS, MEDIUM_WHOLE, NO_MEDIUM, TranslucentMedium, ViewMedium, medium_texels};
pub use passes::{PassStage, add_pass};
pub use sky_motion::{SkyMotion, SkyMotionPlugin};

/// Where a blended draw goes in the transparent phase.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DrawBand {
    /// Refracts the opaque scene (water): drawn before every other translucent.
    Refractive,
    /// Back to front with the other translucents (Bevy's key; the default).
    #[default]
    Sorted,
    /// Camera-local volume (precipitation, particles): drawn after every
    /// sorted translucent; higher `order` draws later (on top).
    Overlay {
        /// Rank within the band (e.g. the far nested box first).
        order: i16,
    },
}

/// A level surface of a [`DrawBand::Refractive`] draw: its rest level (render-space Y) and, if it
/// has one, its render-space XZ rectangle (min, max).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RefractivePlane {
    pub level: f32,
    pub bounds: Option<[Vec2; 2]>,
}

/// The level surfaces of the refractive draws shown this frame (water bodies), render space. They are
/// drawn after the opaque pass and are in no depth prepass, so a pass that works from the prepass depth
/// (sky visibility, gi.md O1) finds their points by crossing these planes. The crate that draws them
/// writes it every frame (`sf_water_bevy`); readers never assume it is complete beyond the shown bodies.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct RefractivePlanes(pub Vec<RefractivePlane>);

/// The fragment shader def of a refractive draw's pipelines: view-level maps that keep a layer for
/// the [`RefractivePlanes`] (sky visibility, `sf_surface_bevy::view`) give such a draw that layer, not
/// the one of the opaque scene behind it.
pub const REFRACTIVE_DEF: &str = "REFRACTIVE_LAYER";

/// Overlay sort distances start here: past any real view depth (m).
pub const OVERLAY_BASE: f32 = 1.0e6;

impl DrawBand {
    /// The sorting info for a draw in this band, given Bevy's own and the
    /// view's world position.
    #[must_use]
    pub fn sorting_info(self, bevy: TransparentSortingInfo3d, view_position: Vec3) -> TransparentSortingInfo3d {
        match self {
            // Sorts first (`f32::NEG_INFINITY`) despite the name: the sort is ascending.
            Self::Refractive => TransparentSortingInfo3d::AlwaysOnTop,
            Self::Sorted => bevy,
            // The view position has view depth 0; the bias carries band + rank.
            Self::Overlay { order } => {
                TransparentSortingInfo3d::Sorted { mesh_center: view_position, depth_bias: OVERLAY_BASE + f32::from(order) }
            }
        }
    }
}

/// Adds the band policy to the render app.
pub struct RenderOrderPlugin;

impl Plugin for RenderOrderPlugin {
    fn build(&self, app: &mut App) {
        fog::init(app);
        medium::init(app);
        app.init_resource::<RefractivePlanes>();
        // The rain rings module the surface layer and the water import (headless apps have no
        // embedded registry, as `fog::init`).
        if app.world().contains_resource::<bevy_asset::io::embedded::EmbeddedAssetRegistry>() {
            bevy_shader::load_shader_library!(app, "rain_rings.wesl");
        }
        app.add_plugins(SkyMotionPlugin);
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
        render_app.init_resource::<ExtractedBands>().add_systems(ExtractSchedule, extract_bands).add_systems(
            Render,
            apply_bands.in_set(RenderSystems::PhaseSort).before(sort_phase_system::<Transparent3d>),
        );
    }
}

/// The tagged draws (non-default bands only), by main-world entity.
#[derive(Resource, Default)]
struct ExtractedBands(MainEntityHashMap<DrawBand>);

#[allow(clippy::needless_pass_by_value)]
fn extract_bands(mut bands: ResMut<ExtractedBands>, tagged: Extract<Query<(Entity, &DrawBand)>>) {
    bands.0.clear();
    bands.0.extend(tagged.iter().filter(|(_, b)| **b != DrawBand::Sorted).map(|(e, b)| (MainEntity::from(e), *b)));
}

#[allow(clippy::needless_pass_by_value)]
fn apply_bands(bands: Res<ExtractedBands>, views: Query<&ExtractedView>, mut phases: ResMut<ViewSortedRenderPhases<Transparent3d>>) {
    if bands.0.is_empty() {
        return;
    }
    for view in &views {
        let Some(phase) = phases.get_mut(&view.retained_view_entity) else { continue };
        let position = view.world_from_view.translation();
        for item in phase.items.values_mut() {
            if let Some(band) = bands.0.get(&item.entity.1) {
                item.sorting_info = band.sorting_info(item.sorting_info, position);
            }
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod drawing_plugin_tests {
    use super::*;

    #[derive(Resource, Default)]
    struct Built(u32);
    struct NeedsTheRenderer;

    impl Plugin for NeedsTheRenderer {
        fn build(&self, app: &mut App) {
            app.world_mut().get_resource_or_init::<Built>().0 += 1;
        }
        fn finish(&self, app: &mut App) {
            let _ = app.sub_app(RenderApp);
        }
    }

    #[test]
    fn a_plugin_that_needs_the_renderer_is_built_once_without_one() {
        let mut app = App::new();
        add_drawing_plugin(&mut app, NeedsTheRenderer);
        add_drawing_plugin(&mut app, NeedsTheRenderer);
        app.finish();
        assert_eq!(app.world().resource::<Built>().0, 1);
    }

    #[test]
    fn with_a_render_world_it_is_added_as_any_other() {
        let mut app = App::new();
        app.insert_sub_app(RenderApp, bevy_app::SubApp::new());
        add_drawing_plugin(&mut app, NeedsTheRenderer);
        add_drawing_plugin(&mut app, NeedsTheRenderer);
        assert!(app.is_plugin_added::<NeedsTheRenderer>());
        app.finish();
        assert_eq!(app.world().resource::<Built>().0, 1);
    }
}
