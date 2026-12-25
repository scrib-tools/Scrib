//! When nobody fights, flees, notices or stands at a link, the systems for it do not run: one condition per group, asked
//! before the group's first system. A message counts for as long as it exists, so a group reads it on the tick it did
//! before. What a group's own first system can start is among its conditions (a blow starts a fight, a request a flight).
//! A fight counts where the group's systems would look at it: a dead body keeps its [`AiCombat`] ([`crate::fighter::end_fight`]).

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
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_combat_bevy::npc_shot::Launcher;
use sf_controller_bevy::{Dormant, Held, Mover};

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
    #[allow(clippy::type_complexity)]
    fighting: Query<'w, 's, (), (With<AiCombat>, Or<(With<Mover>, With<ActionBody>)>, Without<Dormant>)>,
    flights: Query<'w, 's, &'static AiFlight>,
}

/// A blow, a call to flee, a list of hostiles (an empty one is dropped), a fight of somebody awake with a body or a flight that is not over.
pub(crate) fn combat_awake(f: Fights) -> bool {
    !(f.damaged.is_empty() && f.flee.is_empty() && f.book.no_lists() && f.fighting.is_empty()) || f.flights.iter().any(|f| !f.over)
}

/// A fighter that perceives (it may turn to what it notices), a fight of somebody with a body or what one left behind.
#[allow(clippy::type_complexity)]
pub(crate) fn fighters_awake(
    wary: Query<(), (With<AiAwareness>, Or<(With<ActionCharacter>, With<AiWary>)>)>,
    engaged: Query<(), Or<(With<AiEngaged>, With<AiFlight>, With<AiFoe>, (With<AiCombat>, Or<(With<Mover>, With<ActionBody>)>))>>,
) -> bool {
    !(wary.is_empty() && engaged.is_empty())
}

/// A fighter its routine walks, or did.
#[allow(clippy::type_complexity)]
pub(crate) fn walks_awake(q: Query<(), Or<(With<AiWalks>, With<AiWalking>)>>) -> bool {
    !q.is_empty()
}

/// A fighter's fight or a chase, of somebody awake whose body nobody holds (a walker's fight is walked elsewhere).
#[allow(clippy::type_complexity)]
pub(crate) fn chase_awake(q: Query<(), (Or<((With<AiCombat>, With<ActionBody>), With<AiChase>)>, Without<Dormant>, Without<Held>)>) -> bool {
    !q.is_empty()
}

/// Somebody shoots at somebody and may use cover, or is in one.
#[allow(clippy::type_complexity)]
pub(crate) fn cover_awake(
    cfg: Res<crate::cover::AiCoverConfig>,
    shooters: Query<(), (With<crate::AiUsesCover>, With<Launcher>, With<AiCombat>, With<ActionBody>, Without<Dormant>, Without<Held>)>,
    covered: Query<(), With<crate::AiCover>>,
) -> bool {
    !covered.is_empty() || (cfg.enabled && !shooters.is_empty())
}

/// A notice, or a glance that will run out.
pub(crate) fn notices_awake(noticed: Res<Messages<AiNoticed>>, glances: Res<AiGlances>) -> bool {
    !(noticed.is_empty() && glances.is_empty())
}

/// A body at a link, or a claim on one.
pub(crate) fn links_awake(queue: Res<LinkQueue>, q: Query<(), With<Crossing>>) -> bool {
    !(queue.0.is_empty() && q.is_empty())
}
