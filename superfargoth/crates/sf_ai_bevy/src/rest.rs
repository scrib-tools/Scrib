//! When nobody fights, flees, notices or stands at a link, the systems for it do not run: one condition per group, asked
//! before the group's first system. A message counts for as long as it exists, so a group reads it on the tick it did
//! before. What a group's own first system can start is among its conditions (a blow starts a fight, a request a flight).

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use sf_ai::RayTickStats;

use crate::actor_concerns::AiActorStates;
use crate::chase::AiChase;
use crate::fighter::{AiEngaged, AiFoe, AiWalking, AiWalks, AiWary};
use crate::link_cross::{Crossing, LinkQueue};
use crate::loiter::{AiLoiter, AiOwnedNear};
use crate::personal_space::AiSpace;
use crate::{
    AiActorConcerns, AiAwareness, AiCombat, AiConcernBoard, AiConcernInbox, AiDamaged, AiEffectivePerception, AiFleeRequest, AiFlight,
    AiGlances, AiHostilities, AiNoticed, AiPerceptionProfile, AiPerceptionStates, AiRays,
};
use sf_action_bevy::ActionCharacter;

/// Hits, hostilities, targets and flights ([`combat_awake`]). Hosts' own systems of [`crate::AiCombatSystems`] are not in it.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct CombatStage;

/// What follows a notice: barks and glances ([`notices_awake`]).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct NoticeStage;

/// A message of `M` exists.
pub(crate) fn any<M: Message>(m: Res<Messages<M>>) -> bool {
    !m.is_empty()
}

/// Somebody has a profile or states, or carries what they came to.
#[allow(clippy::type_complexity)]
pub(crate) fn profiles_awake(q: Query<(), Or<(With<AiPerceptionProfile>, With<AiPerceptionStates>, With<AiEffectivePerception>)>>) -> bool {
    !q.is_empty()
}

/// A ray to cast, or the last cast's results, counts and charges to clear.
pub(crate) fn rays_awake(rays: Res<AiRays>) -> bool {
    !(rays.queue.is_empty() && rays.results.is_empty()) || rays.host_cast != 0 || rays.stats != RayTickStats::default()
}

/// A world change to judge, or a concern that may expire.
pub(crate) fn board_awake(inbox: Res<AiConcernInbox>, board: Res<AiConcernBoard>) -> bool {
    !(inbox.0.is_empty() && board.board.is_empty())
}

/// Somebody stands near an owned place, or did.
pub(crate) fn loiter_awake(q: Query<(&AiOwnedNear, &AiLoiter)>) -> bool {
    q.iter().any(|(near, clock)| !near.0.is_empty() || clock.0.is_some())
}

/// Somebody shows a state or has a clock running, or a concern about one is held.
pub(crate) fn states_awake(held: Res<AiActorConcerns>, q: Query<(&AiActorStates, Option<&AiLoiter>, Option<&AiSpace>)>) -> bool {
    !held.0.is_empty()
        || q.iter().any(|(states, loiter, space)| {
            !states.0.is_empty() || loiter.is_some_and(|l| l.0.is_some()) || space.is_some_and(|s| s.crowd.is_some() || s.tail.is_some())
        })
}

#[derive(SystemParam)]
pub(crate) struct Fights<'w, 's> {
    damaged: Res<'w, Messages<AiDamaged>>,
    flee: Res<'w, Messages<AiFleeRequest>>,
    book: Res<'w, AiHostilities>,
    fighting: Query<'w, 's, (), With<AiCombat>>,
    flights: Query<'w, 's, &'static AiFlight>,
}

/// A blow, a call to flee, a list of hostiles (an empty one is dropped), a fight or a flight that is not over.
pub(crate) fn combat_awake(f: Fights) -> bool {
    !(f.damaged.is_empty() && f.flee.is_empty() && f.book.no_lists() && f.fighting.is_empty()) || f.flights.iter().any(|f| !f.over)
}

/// A fighter that perceives (it may turn to what it notices), a fight or what one left behind.
#[allow(clippy::type_complexity)]
pub(crate) fn fighters_awake(
    wary: Query<(), (With<AiAwareness>, Or<(With<ActionCharacter>, With<AiWary>)>)>,
    engaged: Query<(), Or<(With<AiCombat>, With<AiEngaged>, With<AiFlight>, With<AiFoe>)>>,
) -> bool {
    !(wary.is_empty() && engaged.is_empty())
}

/// A fighter its routine walks, or did.
#[allow(clippy::type_complexity)]
pub(crate) fn walks_awake(q: Query<(), Or<(With<AiWalks>, With<AiWalking>)>>) -> bool {
    !q.is_empty()
}

/// A fight or a chase.
#[allow(clippy::type_complexity)]
pub(crate) fn chase_awake(q: Query<(), Or<(With<AiCombat>, With<AiChase>)>>) -> bool {
    !q.is_empty()
}

/// A notice, or a glance that will run out.
pub(crate) fn notices_awake(noticed: Res<Messages<AiNoticed>>, glances: Res<AiGlances>) -> bool {
    !(noticed.is_empty() && glances.is_empty())
}

/// A body at a link, or a claim on one.
pub(crate) fn links_awake(queue: Res<LinkQueue>, q: Query<(), With<Crossing>>) -> bool {
    !(queue.0.is_empty() && q.is_empty())
}
