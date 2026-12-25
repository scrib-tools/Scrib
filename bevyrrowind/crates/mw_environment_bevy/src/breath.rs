//! The game's side of breath and drowning (SW-8): the system and the rule's tunables are the engine's (`sf_swim_bevy::breath`), this
//! tells it what is Morrowind's.
//!
//! - **Who drowns:** `OpenMW` runs `updateDrowning` only for `isNpc()` actors (`actors.cpp:1663-1667`;
//!   the player is one): a body drowns when it is the player's or carries (itself or a child, the
//!   dressed character) an `NPC_` record [`Character`]. Creatures and bodies with no record never do. Three observers keep the
//!   mark ([`Drowns`]); nothing changes a character's kind but a new [`Character`].
//! - **The sheet:** as for swimming ([`crate::swim`]).
//! - **Water breathing:** the running `WaterBreathing` magnitude ([`crate::swim::water_breathing`]).
//! - **Game settings:** `fHoldBreathTime` -> `swim.breath.hold_s`, `fSuffocationDamage` ->
//!   `swim.breath.damage_per_s`, `1 / fSwimHeightScale` -> `swim.breath.submerged_fraction`, on the
//!   `Mod` layer when the records have them (the pattern of [`crate::swim`]).

use bevy_app::App;
use bevy_ecs::entity_disabling::Disabled;
use bevy_ecs::prelude::*;
use mw_actors::NPC_KIND;
use mw_game_core::player::PlayerBody;
use sf_character_bevy::Character;
/// The breath rule's settings, what it writes, and its tunables (`swim.breath.*`) for the app's tunables catalog.
pub use sf_swim_bevy::breath::{Breath, BreathSettings, TUNABLES};
use sf_swim_bevy::{BreathPlugin, Drowns, HomeWorldspace};
use sf_tunables_bevy::{SetBy, Tunables};
use sf_water::breath::{DAMAGE_PER_S, HOLD_S, SUBMERGED_FRACTION};

use crate::water::Water;

#[cfg(test)]
#[path = "breath_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "breath_mark_tests.rs"]
mod mark_tests;

/// The breath game settings, when the records have them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct BreathGmsts {
    /// `fHoldBreathTime`, seconds.
    pub hold_s: Option<f32>,
    /// `fSuffocationDamage`, health per second.
    pub damage_per_s: Option<f32>,
    /// `fSwimHeightScale` (the submerged share is its inverse).
    pub swim_height_scale: Option<f32>,
}

/// Adds the engine's breath rule over [`Water`], who drowns, and applies the game settings ([`set_game_settings`]).
pub(crate) fn add(app: &mut App, gmsts: BreathGmsts) {
    app.insert_resource(crate::swim::effects())
        .insert_resource(HomeWorldspace(mw_world::ids::exterior()))
        .add_plugins(BreathPlugin::<Water>::default())
        .add_observer(mark_player)
        .add_observer(mark_character)
        .add_observer(unmark_character);
    set_game_settings(&mut app.world_mut().resource_mut::<Tunables>(), gmsts);
}

/// The game settings as what the content says of the `swim.breath.*` tunables: a mod's line stands above them.
pub(crate) fn set_game_settings(tunables: &mut Tunables, gmsts: BreathGmsts) {
    use crate::shadow_tunables::set_layer;
    // Clamped to each def's range (a modded setting out of range would panic the store).
    if let Some(hold) = gmsts.hold_s {
        set_layer(tunables, &HOLD_S, hold.clamp(1.0, 600.0), SetBy::Content, "fHoldBreathTime");
    }
    if let Some(damage) = gmsts.damage_per_s {
        set_layer(tunables, &DAMAGE_PER_S, damage.clamp(0.0, 100.0), SetBy::Content, "fSuffocationDamage");
    }
    if let Some(scale) = gmsts.swim_height_scale.filter(|s| *s > 0.0) {
        set_layer(tunables, &SUBMERGED_FRACTION, (1.0 / scale).clamp(0.5, 1.5), SetBy::Content, "1 / fSwimHeightScale");
    }
}

/// The player drowns, whoever they look like.
fn mark_player(body: On<Insert<PlayerBody>>, mut commands: Commands) {
    commands.entity(body.entity).try_insert(Drowns);
}

type AnyPlayer = (With<PlayerBody>, Allow<Disabled>);

/// A new or another character: an `NPC_` record drowns, any other does not.
fn mark_character(new: On<Insert<Character>>, characters: Query<&Character, Allow<Disabled>>, players: Query<(), AnyPlayer>, mut commands: Commands) {
    let npc = matches!(characters.get(new.entity), Ok(Character::Record { kind, .. }) if kind.eq_ignore_ascii_case(NPC_KIND));
    if npc {
        commands.entity(new.entity).try_insert(Drowns);
    } else if !players.contains(new.entity) {
        commands.entity(new.entity).try_remove::<Drowns>();
    }
}

/// A body whose character is gone has no record.
fn unmark_character(old: On<Remove<Character>>, players: Query<(), AnyPlayer>, mut commands: Commands) {
    if !players.contains(old.entity) {
        commands.entity(old.entity).try_remove::<Drowns>();
    }
}
