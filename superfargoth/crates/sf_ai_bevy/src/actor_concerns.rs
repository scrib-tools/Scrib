//! An actor's lasting states as concerns (`AI28b`; world-reactions.md "Pipeline" 3): a drawn weapon, a sneaking
//! stance, anything the host reports, become one concern about the actor ([`sf_ai::ConcernObject::Actor`]) that
//! follows it while the state holds and is gone when it ends.
//!
//! - **In** ([`AiActorStates`]): the host writes, each fixed tick before [`crate::AiConcernSystems`], the states a
//!   [`Perceivable`] shows, as state tags ([`ACTOR_WEAPON_DRAWN`], [`ACTOR_SNEAKING`]; a game adds its own). Level,
//!   not edge: a state the host stops listing has ended.
//! - **Feed**: the same data table as world changes ([`crate::AiConcernFeeds`]): a state tag's `sf.ai.concern_feed`
//!   row (`actor.weapon_drawn`) names the concern it raises with its severity and ttl; a tag with no row raises
//!   nothing. `owned_only` does not apply (an actor's state has no owner); `witnessed_only` raises only once a
//!   witness saw the actor (retried each tick until one does).
//! - **Raise**: a state without its concern on the board asks [`crate::AiWitnesses`] once; whoever saw the actor
//!   knows who it is (`known_by`), the culprit is the actor itself. The concern is in the board's active worldspace,
//!   at the actor's feet (its `Mover`, else its [`PerceivablePose`]).
//! - **Hold**: while the state holds, the concern follows the actor and is refreshed each tick
//!   ([`sf_ai::ConcernBoard::follow`]: no rays, no merge count), so its ttl only matters if the host vanishes.
//! - **End**: a state the actor no longer lists removes its concern (a sheathed weapon is no concern any more).
//! - **Loitering** (`AI28c`, [`crate::loiter`]): an actor whose [`AiLoiter`] clock is due also shows
//!   [`crate::ACTOR_LOITERING`]; that concern carries the clock's owner (actor or group), so the observers' relation
//!   to the place's owner picks their rung.
//! - **Crowding and tailing** (`AI50`, [`crate::personal_space`]): an actor whose [`AiSpace`] clocks are due shows
//!   [`crate::ACTOR_CROWDING`] / [`crate::ACTOR_TAILING`] (or their pressed stage); that concern carries the NPC it is
//!   about as its owner, so only that NPC answers.
//!
//! Not saved (as the board). Bevy glue over `sf_ai::concern`.

use std::collections::BTreeSet;

use bevy_ecs::prelude::*;
use sf_ai::{ConcernIn, ConcernKindId, ConcernObject, PerceptTarget};
use sf_controller::GroundProbe;
use sf_controller_bevy::Mover;
use sf_interaction::TagId;

use crate::concerns::{AiConcernBoard, AiConcernFeeds};
use crate::loiter::{ACTOR_LOITERING, AiLoiter, AiLoiterConfig};
use crate::perception::{Perceivable, PerceivablePose};
use crate::personal_space::{AiPersonalSpaceConfig, AiSpace};
use crate::sight::AiPerceptClock;
use crate::witness::AiWitnesses;

/// An actor's weapon is out (the framework's state tag; its feed row is `actor.weapon_drawn`).
pub const ACTOR_WEAPON_DRAWN: TagId = TagId::of("actor.weapon_drawn");
/// An actor moves in a sneaking stance (feed row `actor.sneaking`).
pub const ACTOR_SNEAKING: TagId = TagId::of("actor.sneaking");

/// The lasting states a [`Perceivable`] shows this tick (module docs), written by the host.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct AiActorStates(pub Vec<TagId>);

/// The actor concerns raised and held as of the last tick: (actor, concern kind).
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct AiActorConcerns(pub BTreeSet<(PerceptTarget, ConcernKindId)>);

/// An actor's identity, states, feet, loiter clock and personal-space clocks.
type ActorData = (
    &'static Perceivable,
    &'static AiActorStates,
    Option<&'static Mover>,
    Option<&'static PerceivablePose>,
    Option<&'static AiLoiter>,
    Option<&'static AiSpace>,
);

/// The bound clock settings the raise reads.
#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct ClockConfigs<'w> {
    loiter: Res<'w, AiLoiterConfig>,
    space: Res<'w, AiPersonalSpaceConfig>,
}

/// `FixedUpdate`, in [`crate::AiConcernSystems`] after the world changes: raise, follow, end (module docs).
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn raise_actor_concerns<G: GroundProbe + Resource>(
    clock: Res<AiPerceptClock>,
    feeds: Res<AiConcernFeeds>,
    mut board: ResMut<AiConcernBoard>,
    mut held: ResMut<AiActorConcerns>,
    witnesses: AiWitnesses<G>,
    cfgs: ClockConfigs,
    actors: Query<ActorData>,
) {
    let now = clock.clock();
    let AiConcernBoard { board, active } = &mut *board;
    let mut holding = BTreeSet::new();
    for (p, states, mover, pose, loiter, space) in &actors {
        let Some(at) = mover.map(|m| m.loco.position).or(pose.map(|q| q.feet)) else { continue };
        let object = ConcernObject::Actor(p.target);
        // Each state with the owner its concern carries: the place's owner (loitering), the NPC (crowding, tailing).
        let loitering = loiter.and_then(|l| l.0).filter(|c| c.due(now, cfgs.loiter.after_s));
        let owned = loitering
            .map(|c| (ACTOR_LOITERING, c.owner, c.owner_group))
            .into_iter()
            .chain(space.map(|s| crate::personal_space::states(s, now, &cfgs.space)).into_iter().flatten().map(|(t, npc)| (t, Some(npc), None)));
        for (tag, owner, owner_group) in states.0.iter().map(|&t| (t, None, None)).chain(owned) {
            let Some(raise) = feeds.feed(tag).and_then(|f| f.raise.map(|r| (r, f.witnessed_only))) else { continue };
            let (raise, witnessed_only) = raise;
            if board.follow(raise.kind, object, at, now).is_none() {
                let known_by: Vec<_> =
                    witnesses.witnesses(at, Some(p.target), None).into_iter().filter(|w| w.saw).map(|w| w.actor).collect();
                if witnessed_only && known_by.is_empty() {
                    continue;
                }
                let input = ConcernIn {
                    kind: raise.kind,
                    object: Some(object),
                    room: None,
                    owner,
                    owner_group,
                    space: active.clone(),
                    at,
                    culprit: (!known_by.is_empty()).then_some(p.target),
                    known_by,
                    severity: raise.severity,
                    ttl_s: raise.ttl_s,
                    merge_by_room: false,
                };
                if !matches!(board.raise(&input, now), sf_ai::RaiseOutcome::New { .. } | sf_ai::RaiseOutcome::Merged(_)) {
                    continue;
                }
            }
            holding.insert((p.target, raise.kind));
        }
    }
    for &(target, kind) in held.0.difference(&holding) {
        if let Some(id) = board.find(kind, ConcernObject::Actor(target)) {
            let _ = board.remove(id);
        }
    }
    held.0 = holding;
}
