//! Particle effects from text files, drawn on the GPU (`docs/specs/particles.md`): what [`sf_fx`] reads, [`bevy_hanabi`] simulates.
//!
//! The host fills [`FxLibrary`] from its records; whoever wants an effect writes an [`FxRequest`] (it is `sf_fx`'s, so asking links no
//! renderer). Each emitter of an effect gets an instance from
//! a pool, in the worldspace the eye is in; what does not fit the budget gives way. Presentation only: gameplay never reads it.
//!
//! What burns on in the world ([`StandingFx`]: a torch, a chimney) shares instances instead, and rests while nobody can see it
//! (`standing.rs`).
//!
//! Particles count from a still anchor in the world, so the origin of the render space may move under them; the instance itself stands
//! where the emitter is now, which is what it is sorted by among the other translucents.
//!
//! Lit on the CPU, an emitter at a time, with what [`sf_render_order_bevy`] shares with the other surfaces no lighting pass shades;
//! nothing casts a shadow on them. Fogged like every translucent.

mod effects;
mod levels;
mod noise;
mod pool;
mod ready;
mod settings;
mod standing;

#[cfg(test)]
mod app_tests;
#[cfg(test)]
mod idle_tests;

use bevy_app::{App, Plugin, PostUpdate, Startup, Update};
use bevy_asset::{AssetEvent, Assets};
use bevy_camera::visibility::VisibilitySystems;
use bevy_ecs::prelude::*;
use bevy_hanabi::{EffectSystems, HanabiPlugin};
use bevy_render::RenderApp;
use bevy_transform::TransformSystems;
use sf_fx::Library;
use sf_render_order_bevy::RenderOrderPlugin;
use sf_world_bevy::big_space::plugin::BigSpaceSystems;

pub use pool::FxStats;
pub use settings::FxSettings;
pub use standing::StandingStats;
pub use sf_fx;
pub use sf_fx::{FxKey, FxPlace, FxRequest, FxSource, PlayFx, StandingFx, StandingFxRuns};

/// The effects that can be asked for. The host refills it ([`Library::refill`]) when its records change: what runs then takes the
/// new numbers, what is no longer there stops.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct FxLibrary(pub Library);

/// Order within `PostUpdate`. Requests written before [`FxSystems::Run`] play in the same frame.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FxSystems {
    /// Takes the requests, moves and feeds what runs, and what stands.
    Run,
}

/// `bevy_hanabi`, also in an app without a renderer (a test player without a window): its `finish` takes the render app for
/// granted. Whoever draws particles adds this one, once.
pub struct ParticlesPlugin;

impl Plugin for ParticlesPlugin {
    fn build(&self, app: &mut App) {
        HanabiPlugin.build(app);
    }

    fn finish(&self, app: &mut App) {
        if app.get_sub_app(RenderApp).is_some() {
            HanabiPlugin.finish(app);
        }
    }
}

/// Plays effects (see the crate). Adds `bevy_hanabi` and the render order if nobody has; the world must be on `big_space` grids.
pub struct FxPlugin;

impl Plugin for FxPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<ParticlesPlugin>() {
            app.add_plugins(ParticlesPlugin);
        }
        // Holds `TranslucentFog`.
        if !app.is_plugin_added::<RenderOrderPlugin>() {
            app.add_plugins(RenderOrderPlugin);
        }
        add(app);
    }
}

/// All but what draws.
fn add(app: &mut App) {
    settings::bind(app);
    ready::add(app);
    app.init_resource::<FxLibrary>()
        .init_resource::<FxStats>()
        .init_resource::<pool::Pool>()
        .init_resource::<standing::Standing>()
        .init_resource::<StandingStats>()
        .init_resource::<StandingFxRuns>()
        .add_message::<FxRequest>()
        .configure_sets(
            PostUpdate,
            FxSystems::Run
                .before(TransformSystems::Propagate)
                .before(BigSpaceSystems::RecenterLargeTransforms)
                .before(VisibilitySystems::VisibilityPropagate)
                .before(EffectSystems::CompileEffects),
        )
        .add_systems(Startup, noise::make.run_if(resource_exists::<Assets<bevy_image::Image>>))
        .add_systems(Update, levels::fill.run_if(on_message::<AssetEvent<bevy_image::Image>>))
        .add_systems(PostUpdate, (
                // The first two rest while nothing is asked for and nothing runs, the third while nothing stands.
                (pool::take.run_if(pool::asked), pool::show.run_if(pool::runs), standing::stand.run_if(standing::any), pool::soft, pool::lands).chain().in_set(FxSystems::Run),
                (pool::births, standing::warm).after(EffectSystems::TickSpawners),
            ));
}
