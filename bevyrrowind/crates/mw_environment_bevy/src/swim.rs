//! The game's side of swimming (FL-5c2): the systems and the rule's tunables are the engine's (`sf_swim_bevy::swim`), this tells them
//! what is Morrowind's.
//!
//! - **The water** is [`Water`], in the exterior while no worldspace is active; the swim systems run after its step.
//! - **The effects** ([`effects`]): `SwiftSwim` (SW-12), `WaterWalking` (WW-2) and `WaterBreathing` (SW-8) of `mw_effects`.
//! - **Whose sheet:** the player's is on the [`PlayerCharacter`] ([`HOST_KEY`]), which their body names ([`SheetElsewhere`]), linked when
//!   either of the two comes; anyone else's is on the body or a child.
//! - **`fSwimHeightScale`** sets `swim.enter_fraction` on the `Mod` layer (the game data's
//!   layer, below presets, the user and the command line): `OpenMW` has an actor swim once the water
//!   reaches that share of its height, the same setting the nav bake's swim level uses
//!   (`mw_bake/src/nav.rs`).

use bevy_app::{App, FixedUpdate};
use bevy_ecs::entity_disabling::Disabled;
use bevy_ecs::prelude::*;
use mw_game_core::player::{HOST_KEY, PlayerBody, PlayerCharacter};
use mw_world::ids;
use sf_effects_bevy::sf_effects::EffectKey;
use sf_swim_bevy::{HomeWorldspace, SheetElsewhere, SwimEffects, SwimPlugin, SwimSystems};
/// The swim systems' settings and tunables lists, for the app's tunables catalog, and who is in the water.
pub use sf_swim_bevy::swim::{InWater, SPEED_TUNABLES, STROKE_TUNABLES, SwimSettings, TUNABLES};
use sf_tunables_bevy::{SetBy, Tunables};
use sf_water::swim::ENTER_FRACTION;
use sf_world::WorldspaceId;
use sf_world_bevy::ActiveWorldspace;

use crate::water::Water;

#[cfg(test)]
#[path = "swim_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "swim_link_tests.rs"]
mod link_tests;

#[cfg(test)]
#[path = "swift_swim_tests.rs"]
mod swift_swim_tests;

#[cfg(test)]
#[path = "water_walk_tests.rs"]
mod water_walk_tests;

#[cfg(test)]
#[path = "wading_tests.rs"]
mod wading_tests;

/// The key of the effect `name` of the game's table.
fn key(name: &str) -> EffectKey {
    mw_effects::effect_index(name).and_then(mw_effects::effect_key).unwrap_or_else(|| panic!("{name} is in the MGEF table"))
}

/// `SwiftSwim`'s effect key.
#[must_use]
pub fn swift_swim() -> EffectKey {
    key("SwiftSwim")
}

/// `WaterWalking`'s effect key (EF-WW).
#[must_use]
pub fn water_walking() -> EffectKey {
    key("WaterWalking")
}

/// `WaterBreathing`'s effect key.
#[must_use]
pub fn water_breathing() -> EffectKey {
    key("WaterBreathing")
}

/// The game's effects that change what a body does in water.
#[must_use]
pub fn effects() -> SwimEffects {
    SwimEffects { swims_faster: Some(swift_swim()), walks_on_water: Some(water_walking()), breathes_water: Some(water_breathing()) }
}

/// Adds the engine's swim systems over [`Water`], after its step, and applies `fSwimHeightScale` (when the records have it)
/// to `swim.enter_fraction`.
pub(crate) fn add(app: &mut App, swim_height_scale: Option<f32>) {
    app.insert_resource(effects())
        .insert_resource(HomeWorldspace(ids::exterior()))
        .add_plugins(SwimPlugin::<Water>::default())
        .configure_sets(FixedUpdate, SwimSystems::Swim.after(crate::water::step))
        .add_observer(link_body)
        .add_observer(link_character);
    set_game_settings(&mut app.world_mut().resource_mut::<Tunables>(), swim_height_scale);
}

/// `fSwimHeightScale` as what the content says of `swim.enter_fraction`: a mod's line stands above it.
pub(crate) fn set_game_settings(tunables: &mut Tunables, swim_height_scale: Option<f32>) {
    if let Some(scale) = swim_height_scale {
        crate::shadow_tunables::set_layer(tunables, &ENTER_FRACTION, scale.clamp(0.0, 1.0), SetBy::Content, "fSwimHeightScale");
    }
}

/// A new player's body: its sheet is the host character's.
fn link_body(body: On<Insert<PlayerBody>>, characters: Query<(Entity, &PlayerCharacter)>, mut commands: Commands) {
    if let Some((character, _)) = characters.iter().find(|(_, p)| p.key == HOST_KEY) {
        commands.entity(body.entity).try_insert(SheetElsewhere(character));
    }
}

/// The host's character came after the body, or anew.
fn link_character(
    character: On<Insert<PlayerCharacter>>,
    characters: Query<&PlayerCharacter>,
    bodies: Query<Entity, (With<PlayerBody>, Allow<Disabled>)>,
    mut commands: Commands,
) {
    if characters.get(character.entity).is_ok_and(|p| p.key == HOST_KEY) {
        for body in &bodies {
            commands.entity(body).try_insert(SheetElsewhere(character.entity));
        }
    }
}

/// The worldspace whose water the movers are in: the active one, the exterior when none is set.
pub(crate) fn worldspace<'a>(active: &'a ActiveWorldspace, exterior: &'a mut Option<WorldspaceId>) -> &'a WorldspaceId {
    match &active.0 {
        Some(ws) => ws,
        None => exterior.get_or_insert_with(ids::exterior),
    }
}
