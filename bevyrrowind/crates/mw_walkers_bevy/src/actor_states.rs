//! The player's lasting states as concerns NPCs notice (`AI28b`; `sf_ai_bevy::actor_concerns`): each fixed tick,
//! the player body's [`AiActorStates`] lists [`ACTOR_WEAPON_DRAWN`] while its avatar shows the weapon out (the
//! avatar's `CharacterReadiness`, a child of the body, set by the combat stance) and [`ACTOR_SNEAKING`] while its
//! action mode is sneak (as [`crate::visibility`] reads it). The framework raises, follows and ends the concerns
//! from the data rows `actor.weapon_drawn` / `actor.sneaking`.
//!
//! Only the player is a sight target in the game today ([`crate::sight`]); an NPC's states join when NPCs become
//! [`sf_ai_bevy::Perceivable`] (AI15).

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use mw_game_core::player::PlayerBody;
use sf_action::Mode;
use sf_action_bevy::{ActionCharacter, ActionSystems};
use sf_ai_bevy::{ACTOR_SNEAKING, ACTOR_WEAPON_DRAWN, AiActorStates, AiConcernSystems};
use sf_character::Readiness;
use sf_character_bevy::CharacterReadiness;

/// Adds the player's state report (called by [`crate::sight::add`]).
pub fn add(app: &mut App) {
    app.add_systems(FixedUpdate, player_states.after(ActionSystems::Move).before(AiConcernSystems));
}

/// The states a body shows (module docs).
#[must_use]
pub fn states(mode: Mode, readiness: Readiness) -> AiActorStates {
    let mut s = Vec::new();
    if readiness == Readiness::Drawn {
        s.push(ACTOR_WEAPON_DRAWN);
    }
    if mode == Mode::Sneak {
        s.push(ACTOR_SNEAKING);
    }
    AiActorStates(s)
}

/// A player body, its children (the avatar) and its states so far.
type BodyData = (Entity, &'static ActionCharacter, Option<&'static Children>, Option<&'static mut AiActorStates>);

/// `FixedUpdate`: the player body's states this tick (inserted, then set only when they change).
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn player_states(
    mut commands: Commands,
    mut bodies: Query<BodyData, With<PlayerBody>>,
    avatars: Query<&CharacterReadiness>,
) {
    for (entity, character, children, current) in &mut bodies {
        let readiness = children.into_iter().flatten().find_map(|c| avatars.get(*c).ok()).map_or(Readiness::default(), |r| r.0);
        let want = states(character.state.mode.mode, readiness);
        match current {
            Some(mut s) => {
                s.set_if_neq(want);
            }
            None => {
                commands.entity(entity).try_insert(want);
            }
        }
    }
}
