//! Particle effects from text files, drawn on the GPU (`docs/specs/particles.md`): what [`sf_fx`] reads, [`bevy_hanabi`] simulates.
//!
//! The host fills [`FxLibrary`] from its records and sends [`PlayFx`] and [`StopFx`]. Each emitter of an effect gets an instance from
//! a pool, in the worldspace the eye is in; what does not fit the budget gives way. Presentation only: gameplay never reads it.
//!
//! Particles count from a still anchor in the world, so the origin of the render space may move under them; the instance itself stands
//! where the emitter is now, which is what it is sorted by among the other translucents.
//!
//! Lit on the CPU, an emitter at a time, with what [`sf_render_order_bevy`] shares with the other surfaces no lighting pass shades;
//! nothing casts a shadow on them. Fogged like every translucent.

mod effects;
mod pool;
mod ready;
mod settings;

#[cfg(test)]
mod app_tests;

use bevy_app::{App, Plugin, PostUpdate};
use bevy_camera::visibility::VisibilitySystems;
use bevy_ecs::prelude::*;
use bevy_hanabi::{EffectSystems, HanabiPlugin};
use bevy_math::Vec3;
use bevy_transform::TransformSystems;
use sf_coords::WorldPos;
use sf_fx::Library;
use sf_records::RecordId;
use sf_render_order_bevy::RenderOrderPlugin;
use sf_world_bevy::big_space::plugin::BigSpaceSystems;

pub use pool::FxStats;
pub use settings::FxSettings;
pub use sf_fx;

/// The effects that can be asked for. The host refills it ([`Library::refill`]) when its records change: what runs then takes the
/// new numbers, what is no longer there stops.
#[derive(Resource, Clone, Debug, Default)]
pub struct FxLibrary(pub Library);

/// Names something that runs, so that it can be stopped: the caller's own number, unique among all callers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FxKey(pub u64);

/// Where an effect plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FxPlace {
    /// Here, in the worldspace the eye is in.
    World(WorldPos),
    /// Where `entity` goes, `offset` metres from it (the world's axes). Gone or in another worldspace, it stops.
    Follow { entity: Entity, offset: Vec3 },
}

/// Start the effect `effect`. One that does not end by itself needs a `key`, unless it follows something.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct PlayFx {
    pub effect: RecordId,
    pub at: FxPlace,
    /// Where its +Y points.
    pub dir: Vec3,
    /// Times the colours of the emitters that take it.
    pub tint: Vec3,
    /// Times the size of the emitters that take it: cards, shape and speeds.
    pub size: f32,
    /// What already runs under this key stops.
    pub key: Option<FxKey>,
}

impl PlayFx {
    /// `effect` as its file says, upward.
    #[must_use]
    pub fn new(effect: RecordId, at: FxPlace) -> Self {
        Self { effect, at, dir: Vec3::Y, tint: Vec3::ONE, size: 1.0, key: None }
    }
}

/// Nothing more is born under this key; what is there lives on to its end. Within a frame all [`PlayFx`] come first.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct StopFx(pub FxKey);

/// Order within `PostUpdate`. Requests written before [`FxSystems::Run`] play in the same frame.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FxSystems {
    /// Takes the requests, moves and feeds what runs.
    Run,
}

/// Plays effects (see the crate). Adds `bevy_hanabi` and the render order if nobody has; the world must be on `big_space` grids.
pub struct FxPlugin;

impl Plugin for FxPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<HanabiPlugin>() {
            app.add_plugins(HanabiPlugin);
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
        .add_message::<PlayFx>()
        .add_message::<StopFx>()
        .configure_sets(
            PostUpdate,
            FxSystems::Run
                .before(TransformSystems::Propagate)
                .before(BigSpaceSystems::RecenterLargeTransforms)
                .before(VisibilitySystems::VisibilityPropagate)
                .before(EffectSystems::CompileEffects),
        )
        .add_systems(PostUpdate, ((pool::take, pool::show).chain().in_set(FxSystems::Run), pool::births.after(EffectSystems::TickSpawners)));
}
