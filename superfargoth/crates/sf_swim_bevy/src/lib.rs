//! Swimming on the host's water (spec `docs/specs/swimming.md`): the systems that run `sf_water`'s pure rules on the bodies of
//! `sf_controller_bevy` and `sf_action_bevy` each fixed tick.
//!
//! - [`swim`]: who swims, wades, drifts or walks on the water ([`swim::SwimPlugin`]).
//! - [`breath`]: who holds their breath under water, and drowns ([`breath::BreathPlugin`]).
//!
//! **What the host hands in** (nothing here knows a game's records, effects or characters):
//!
//! - Its water, a resource that is [`SwimWater`]; it orders its own water step before [`SwimSystems::Swim`].
//! - Which effects change swimming, [`SwimEffects`]: none by default, and then no sheet is looked at.
//! - Whose sheet: a body's is on the body itself or on a child of it. For a body whose sheet is on some other entity the host puts
//!   [`SheetElsewhere`] on the body.
//! - Who sinks, [`Sinks`] on the body: everybody swims by default.
//! - Who drowns, [`Drowns`] on the body or a child of it: nobody by default. A game without `sf_stats` sheets takes the harm from
//!   [`Drowning`].

use bevy_ecs::prelude::*;
use bevy_ecs::relationship::RelationshipTarget;
use sf_effects_bevy::sf_effects::EffectKey;
use sf_water::{Capsule, Immersion, WaterQuery};
use sf_world::WorldspaceId;
use sf_world_bevy::ActiveWorldspace;

pub mod breath;
pub mod swim;

pub use breath::{BreathPlugin, Drowning, Drowns};
pub use swim::SwimPlugin;

#[cfg(test)]
mod counts;
#[cfg(test)]
mod testing;

/// The host's water: the game owns the resource (it is there before the first fixed tick; no water is a query without any), the
/// systems only read it.
pub trait SwimWater: Resource {
    fn query(&self) -> &dyn WaterQuery;
}

/// The worldspace a game means while none is active. Without it nobody is anywhere then, and everybody is dry.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct HomeWorldspace(pub WorldspaceId);

/// The worldspace the bodies are in.
#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct Place<'w> {
    active: Res<'w, ActiveWorldspace>,
    home: Option<Res<'w, HomeWorldspace>>,
}

impl Place<'_> {
    pub(crate) fn get(&self) -> Option<&WorldspaceId> {
        self.active.0.as_ref().or_else(|| self.home.as_ref().map(|h| &h.0))
    }
}

/// The effects (keys of the host's `sf_effects` table) that change what a body does in water. `None`: the game has no such effect.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct SwimEffects {
    /// Its running magnitude is percent on top of the swim stroke ([`swim`]).
    pub swims_faster: Option<EffectKey>,
    /// Whoever it runs on, whatever its magnitude, walks on the water ([`swim`]).
    pub walks_on_water: Option<EffectKey>,
    /// While its running magnitudes sum to more than 0, nobody it runs on drowns ([`breath`]).
    pub breathes_water: Option<EffectKey>,
}

/// On a body whose sheet (`Stats`, `Effects`) is on this entity, and not on the body or a child of it.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SheetElsewhere(pub Entity);

/// On a body that never swims: water of any depth it wades through on the ground, and where there is none it falls. For who is too heavy,
/// does not know how, or is dead. It holds its breath as any other ([`Drowns`]).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sinks;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SwimSystems {
    /// `FixedUpdate`: what the water makes of every body, before it moves. The host orders its water step before this.
    Swim,
    /// `FixedUpdate`, after [`Self::Swim`] and before the bodies move: who is under water holds their breath, or drowns ([`Drowning`]).
    Breathe,
}

/// Where a body's own things are: on itself, on a child, its sheet perhaps on another entity.
#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct Bodies<'w, 's> {
    elsewhere: Query<'w, 's, &'static SheetElsewhere>,
    children: Query<'w, 's, &'static Children>,
}

impl Bodies<'_, '_> {
    /// `e` itself and its children.
    pub(crate) fn family(&self, e: Entity) -> impl Iterator<Item = Entity> + '_ {
        std::iter::once(e).chain(self.children.get(e).into_iter().flat_map(RelationshipTarget::iter))
    }

    /// What `get` finds on the entity with body `e`'s sheet.
    pub(crate) fn sheet<T>(&self, e: Entity, get: impl Fn(Entity) -> Option<T>) -> Option<T> {
        match self.elsewhere.get(e) {
            Ok(sheet) => get(sheet.0),
            Err(_) => self.family(e).find_map(get),
        }
    }
}

/// How deep `capsule` is in the water of `ws`: dry without one.
pub(crate) fn immersion(water: &dyn WaterQuery, ws: Option<&WorldspaceId>, capsule: Capsule) -> Immersion {
    ws.map_or(Immersion { depth: 0.0, fraction: 0.0, sample: None }, |ws| water.immersion(ws, capsule))
}
