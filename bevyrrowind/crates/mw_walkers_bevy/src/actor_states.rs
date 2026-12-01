//! The player's lasting states as concerns NPCs notice (`AI28b`; `sf_ai_bevy::actor_concerns`): each fixed tick,
//! the player body's [`AiActorStates`] lists [`ACTOR_WEAPON_DRAWN`] while its avatar shows the weapon out (the
//! avatar's `CharacterReadiness`, a child of the body, set by the combat stance) and [`ACTOR_SNEAKING`] while its
//! action mode is sneak (as [`crate::visibility`] reads it). The framework raises, follows and ends the concerns
//! from the data rows `actor.weapon_drawn` / `actor.sneaking`.
//!
//! **Loitering** (`AI28c`, `sf_ai_bevy::loiter`): each fixed tick the player body's [`AiOwnedNear`] lists the owned
//! places within `ai.concern.loiter_r_m`: the resident doors (and lidded containers) of `sf_interaction_bevy`'s
//! [`Doors`] and the indexed furniture (beds, seats, breakables) of its [`InteractionIndex`], each with its owner from
//! [`ChangeOwners`] (the CELL refs' `ANAM` owner or `CNAM` faction, `mw_interaction_bevy::owner`). A faction owner is
//! the same group key the relation hook reads ([`group_key`]). The framework runs the clock and raises the concern.
//!
//! **Crowding and tailing** (`AI50`, `sf_ai_bevy::personal_space`): the player body carries [`AiPersonalSpace`], so
//! the framework runs its clocks against every NPC ([`sf_ai_bevy::AiActor`] with a mover) and raises the concern the
//! NPC it is about answers by temperament.
//!
//! Only the player is a sight target in the game today ([`crate::sight`]); an NPC's states join when NPCs become
//! [`sf_ai_bevy::Perceivable`] (AI15).

use std::collections::BTreeMap;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use mw_game_core::player::PlayerBody;
use sf_action::Mode;
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems};
use sf_ai_bevy::{
    ACTOR_SNEAKING, ACTOR_WEAPON_DRAWN, AiActorStates, AiPersonalSpace, AiConcernSystems, AiLoiterConfig, AiOwnedNear, OwnedPlace, group_key,
};
use sf_character::Readiness;
use sf_character_bevy::CharacterReadiness;
use sf_coords::WorldPos;
use sf_interaction_bevy::sf_interaction::{ChangeOwner, SlotUser, TagFilter};
use sf_interaction_bevy::{ChangeOwners, Doors, InteractionIndex};
use sf_world::PlacementId;

/// Adds the player's state report (called by [`crate::sight::add`]).
pub fn add(app: &mut App) {
    app.add_systems(FixedUpdate, (player_states, player_owned_near).after(ActionSystems::Move).before(AiConcernSystems));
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

/// `FixedUpdate`: the player body's states this tick (inserted with [`AiPersonalSpace`], then set only when they
/// change).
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
                commands.entity(entity).try_insert((want, AiPersonalSpace));
            }
        }
    }
}

/// The owned places within `radius_m` of `at` (module docs): resident doors and indexed furniture with an owner, one
/// per placement, in placement order.
#[must_use]
pub fn owned_near(
    at: Vec3,
    radius_m: f32,
    doors: Option<&Doors>,
    index: Option<&InteractionIndex>,
    owners: &ChangeOwners,
) -> Vec<OwnedPlace> {
    let mut found: BTreeMap<PlacementId, Vec3> = BTreeMap::new();
    for (placement, door) in doors.into_iter().flat_map(Doors::iter) {
        if door.object.translation.distance(at) <= radius_m {
            found.entry(placement).or_insert(door.object.translation);
        }
    }
    if let Some(index) = index {
        let anyone = SlotUser { tags: &[], need: None };
        for (slot, _) in index.0.find_slots(at, radius_m, &TagFilter::default(), anyone, |_| 1.0) {
            if let Some(e) = index.0.get(slot) {
                found.entry(slot.placement).or_insert(e.world.translation);
            }
        }
    }
    found
        .into_iter()
        .filter_map(|(placement, p)| {
            let owner = owners.get(placement).owner?;
            Some(OwnedPlace {
                at: WorldPos::from_f64(p.as_dvec3()),
                owner: match owner {
                    ChangeOwner::Actor(a) => Some(a),
                    ChangeOwner::Group(_) => None,
                },
                owner_group: match owner {
                    ChangeOwner::Group(tag) => Some(group_key(tag)),
                    ChangeOwner::Actor(_) => None,
                },
            })
        })
        .collect()
}

/// `FixedUpdate`: the owned places near the player body this tick (inserted, then set only when they change).
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn player_owned_near(
    mut commands: Commands,
    cfg: Option<Res<AiLoiterConfig>>,
    doors: Option<Res<Doors>>,
    index: Option<Res<InteractionIndex>>,
    owners: Option<Res<ChangeOwners>>,
    mut bodies: Query<(Entity, &ActionBody, Option<&mut AiOwnedNear>), With<PlayerBody>>,
) {
    let (Some(cfg), Some(owners)) = (cfg, owners) else { return };
    for (entity, body, current) in &mut bodies {
        let at = body.loco.position.to_f64().as_vec3();
        let want = AiOwnedNear(owned_near(at, cfg.radius_m, doors.as_deref(), index.as_deref(), &owners));
        match current {
            Some(mut n) => {
                n.set_if_neq(want);
            }
            None => {
                commands.entity(entity).try_insert(want);
            }
        }
    }
}
