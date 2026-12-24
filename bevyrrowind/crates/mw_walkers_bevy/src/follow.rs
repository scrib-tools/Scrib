//! A person told to follow walks with their leader (`docs/specs/ai-adapter.md` "Doors and followers";
//! `followers.md` "Following as built"): what [`crate::directive_drive::drive_directives`] does while a
//! `DirectiveKind::Follow` serves.
//!
//! - **The leader** ([`Leaders`]): the player's body in the active worldspace, else an [`AiActor`] with one. Away, or in
//!   another worldspace: the follower stands where it is and goes on once the leader is back (through a load door
//!   it comes along: [`crate::follow_doors`]).
//! - **The walk**: [`sf_ai::follow`] picks the pace and the speed from the distance; the corridor aims at the leader and
//!   aims again only once they moved on ([`sf_ai::follow::FollowTuning::reaims`]), walking on meanwhile. A leader off
//!   the navmesh (jumping, on a table, swimming) keeps the last aim; a walk without a path tries again after
//!   `mw.ai.travel.retry_s`. The routine is paused as under a `GoTo`; a reaction, a talk or a greeting has the body
//!   first, and the walk starts again from where it hands back. Nobody who follows says Hello ([`crate::greeting`]).
//! - **The stop**: behind a leader who stands it stops early by what its body still glides
//!   ([`crate::door_pass::brake_m`]), and then keeps its place ([`Following::holds`]): the next follower coming up
//!   behind would else push it on into the leader. For a leader who walks it steps aside.
//! - **Beside the leader** it stands and turns to them once it looks more than `ai.follow.face_deg` away
//!   ([`face_leaders`]). The second follower on stands farther out: first is who set off first.
//! - **Setting off** (`OpenMW` `aifollow.cpp` @ 4e718b50, 143-158 `mActive`): a follow of the actor's own record
//!   waits for the leader to come near once. Ours: one a script gave starts at once (`OpenMW` asks for the same
//!   distance and a line of sight; who is told is nearly always beside the player, and a walk lost on a load goes on).
//! - **The end** (:174-191): its hours are the directive's `Limit`; at its end point
//!   ([`mw_ai::packages::PackageExtra::FollowUntil`], a script's in [`FollowEnds`]), within the distance it stands from the leader, it is finished.
//!
//! A follower near a drawn weapon is a fighter ([`AiWalks`]) and follows on as one until it has a fight of its own; a leader
//! may be one as well. A flyer (or any actor without a corridor) does not follow: the routine keeps it.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_math::Vec3;
use mw_game_core::player::{HOST_KEY, PlayerBody};
use sf_action_bevy::ActionBody;
use sf_ai::follow::{EscortTuning, FollowPace, FollowTuning, follow_speed, follow_step};
use sf_ai::{DirectiveId, yaw_toward};
use sf_ai_bevy::body::{AiBody, loco};
use sf_ai_bevy::{AiActor, AiEscortSettings, AiFollowSettings, AiWalks};
use sf_controller::{Gait, LocomotionIntent, wrap_angle};
use sf_controller_bevy::{Avoider, Dormant, Held, MoveIntent, MoverMode};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_interaction_bevy::sf_interaction::performer::Channel;
use sf_nav::DEFAULT_EXTENT;
use sf_nav_bevy::{NavCorridor, NavMeshes, NavQueries};
use sf_world::{Location, WorldspaceId};

use crate::directive_drive::DirectiveDrive;
use crate::follow_ends::FollowEnds;
use sf_people_bevy::performer::{Part, WalkerBody};
use crate::walkers::{ActorSpace, clear_corridor_goal};

/// The follow being served.
#[derive(Debug)]
pub(crate) struct Following {
    pub(crate) id: DirectiveId,
    pace: FollowPace,
    /// Where the leader was when the walk last aimed at them (none: no walk is on).
    aim: Option<WorldPos>,
    retry_left: f32,
    /// The yaw a standing follower turns to.
    facing: Option<f32>,
    /// The follower's walking speed, m/s.
    walk: f32,
    /// Stands beside a leader who stands: the others go round it.
    holds: bool,
}

impl Following {
    pub(crate) fn new(id: DirectiveId, walk: f32) -> Self {
        Self { id, pace: FollowPace::Stand, aim: None, retry_left: 0.0, facing: None, walk, holds: false }
    }

    pub(crate) fn set_walk(&mut self, walk: f32) {
        self.walk = walk;
    }

    /// Whether it keeps its place while it stands (`Avoider::holds`).
    pub(crate) fn holds(&self) -> bool {
        self.holds
    }

    /// Something else has the body: the walk starts again from where it hands back.
    pub(crate) fn pause(&mut self) {
        *self = Self::new(self.id, self.walk);
    }

    /// Ends the walk and gives the corridor its walking speed back.
    pub(crate) fn end(&self, nav: &mut NavCorridor, queries: Option<&mut NavQueries>) {
        clear_corridor_goal(nav, queries);
        nav.follower.speed = self.walk;
        nav.follower.gait = Gait::Walk;
    }

    fn stand(&mut self, nav: &mut NavCorridor, queries: Option<&mut NavQueries>) {
        self.pace = FollowPace::Stand;
        if self.aim.take().is_some() {
            clear_corridor_goal(nav, queries);
        }
    }
}

/// Whether an actor in `mode` follows on its corridor.
pub(crate) fn follows(mode: MoverMode, nav: Option<&NavCorridor>) -> bool {
    nav.is_some() && !matches!(mode, MoverMode::Fly { .. })
}

/// The leader of a follow this tick.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Leader {
    pub at: Location,
    /// Over the ground, m/s.
    pub speed: f32,
}

/// Who the followers walk after.
#[derive(SystemParam)]
pub(crate) struct Leaders<'w, 's> {
    settings: Option<Res<'w, AiFollowSettings>>,
    escort: Option<Res<'w, AiEscortSettings>>,
    players: Query<'w, 's, &'static ActionBody, With<PlayerBody>>,
    others: Query<'w, 's, (&'static AiActor, AiBody, &'static ActorSpace)>,
    ends: Option<Res<'w, FollowEnds>>,
    /// How many followers have set off.
    set_off: Local<'s, u64>,
}

impl Leaders<'_, '_> {
    pub(crate) fn tuning(&self) -> FollowTuning {
        self.settings.as_ref().map_or_else(|| AiFollowSettings::default().0, |s| s.0)
    }

    /// Whether an escort at `at`, `half_size` m big, waits (`waiting`: it did) for `who`, whom it leads to `to`: they are
    /// away or behind, or the place is in another worldspace, where only they can go on.
    pub(crate) fn escort_waits(
        &self,
        (at, half_size): (&Location, f32),
        (who, to): (ActorKey, &Location),
        active: Option<&WorldspaceId>,
        waiting: bool,
    ) -> bool {
        let tuning: EscortTuning = self.escort.as_deref().copied().unwrap_or_default().0;
        let led = self.find(who, active).filter(|l| l.at.worldspace == at.worldspace);
        to.worldspace != at.worldspace || tuning.waits(led.map(|l| at.pos.delta_f32(l.at.pos).length()), waiting, half_size)
    }

    /// `who` as a leader; the player stands in `active` (none known: outside).
    pub(crate) fn find(&self, who: ActorKey, active: Option<&WorldspaceId>) -> Option<Leader> {
        let of = |ws: WorldspaceId, at: WorldPos, v: Vec3| Leader { at: Location::new(ws, at), speed: v.with_y(0.0).length() };
        if who == ActorKey::player(HOST_KEY) {
            let body = self.players.iter().next()?;
            return Some(of(active.cloned().unwrap_or_else(mw_world::ids::exterior), body.loco.position, body.loco.motion.velocity));
        }
        let (_, body, space) = self.others.iter().find(|(a, ..)| a.0 == who)?;
        let l = loco(body);
        Some(of(space.0.clone(), l.position, l.motion.velocity))
    }

    /// The end point a script gave the follow `id` of `follower`.
    pub(crate) fn end(&self, follower: ActorKey, id: DirectiveId) -> Option<&Location> {
        self.ends.as_deref()?.get(follower, id)
    }

    /// The number of a follower that sets off now.
    pub(crate) fn set_off(&mut self) -> u64 {
        *self.set_off += 1;
        *self.set_off
    }
}

/// The first follower of each leader: who set off first (`followers`: leader, when it set off, follower).
pub(crate) fn firsts(followers: impl Iterator<Item = (ActorKey, Option<u64>, ActorKey)>) -> BTreeMap<ActorKey, ActorKey> {
    let mut first: BTreeMap<ActorKey, (u64, ActorKey)> = BTreeMap::new();
    for (leader, since, follower) in followers {
        let place = (since.unwrap_or(u64::MAX), follower);
        first.entry(leader).and_modify(|f| *f = (*f).min(place)).or_insert(place);
    }
    first.into_iter().map(|(leader, (_, follower))| (leader, follower)).collect()
}

/// Whether a follower at `at` reached the end point of its follow.
pub(crate) fn reached(at: &Location, end: Option<&Location>, t: &FollowTuning) -> bool {
    end.is_some_and(|end| end.worldspace == at.worldspace && at.pos.delta_f32(end.pos).length() < t.stand_m)
}

/// What a follow walks with this tick.
pub(crate) struct Step<'a> {
    pub at: &'a Location,
    pub yaw: f32,
    /// How far its body glides on once it stops walking, m.
    pub glide_m: f32,
    pub leader: Option<&'a Leader>,
    /// The tunables for its place behind the leader.
    pub tuning: &'a FollowTuning,
    pub retry_s: f32,
    pub meshes: Option<&'a NavMeshes>,
    pub dt: f32,
}

/// One tick of the walk after the leader (module docs).
pub(crate) fn step(f: &mut Following, s: &Step<'_>, nav: &mut NavCorridor, mut queries: Option<&mut NavQueries>, avoider: Option<&mut Avoider>) {
    f.retry_left = (f.retry_left - s.dt).max(0.0);
    f.holds = false;
    let Some(leader) = s.leader.filter(|l| l.at.worldspace == s.at.worldspace) else {
        f.facing = None;
        f.stand(nav, queries);
        return;
    };
    let distance = s.at.pos.delta_f32(leader.at.pos).length();
    let leader_stands = leader.speed < s.tuning.match_share * f.walk;
    let pace_at = |distance| follow_step(distance, f.pace, leader.speed > f.walk, s.tuning);
    let glides_in = leader_stands && f.pace != FollowPace::Stand && pace_at(distance - s.glide_m) == FollowPace::Stand;
    let pace = if glides_in { FollowPace::Stand } else { pace_at(distance) };
    if nav.failed.is_some() && f.aim.is_some() {
        f.retry_left = s.retry_s;
    }
    if pace == FollowPace::Stand || f.retry_left > 0.0 {
        f.stand(nav, queries);
        f.holds = leader_stands;
        turn(f, s, leader);
        return;
    }
    f.pace = pace;
    f.facing = None;
    let moved = f.aim.map(|aim| aim.delta_f32(leader.at.pos).length());
    // One request at a time: a leader on the move would else replace every path before it is in.
    if moved.is_none_or(|m| nav.pending.is_none() && s.tuning.reaims(m, distance)) {
        let on_navmesh = s.meshes.is_some_and(|m| m.0.nearest(&leader.at, nav.class, DEFAULT_EXTENT, &nav.filter).is_some());
        if on_navmesh {
            if f.aim.is_none() {
                clear_corridor_goal(nav, queries.as_deref_mut());
            }
            nav.move_goal(leader.at.clone());
            f.aim = Some(leader.at.pos);
        } else if f.aim.is_none() {
            // Nowhere to walk to yet.
            f.stand(nav, queries);
            turn(f, s, leader);
            return;
        }
    }
    nav.follower.speed = follow_speed(pace, distance, f.walk, leader.speed, s.tuning);
    nav.follower.gait = if pace == FollowPace::Run { Gait::Run } else { Gait::Walk };
    if let Some(avoider) = avoider {
        let corner = nav.corridor().and_then(|c| c.corners().first());
        avoider.travel = corner.map_or(Vec3::ZERO, |c| s.at.pos.delta_f32(c.pos).with_y(0.0).normalize_or_zero());
    }
}

/// A standing follower turns to its leader, all the way once it looks too far off.
fn turn(f: &mut Following, s: &Step<'_>, leader: &Leader) {
    if let Some(to) = yaw_toward(s.at.pos, leader.at.pos)
        && wrap_angle(to - f.facing.unwrap_or(s.yaw)).abs() > s.tuning.face_deg.to_radians()
    {
        f.facing = Some(to);
    }
}

/// `FixedUpdate`, after the corridor (which writes an idle intent without a goal): the followers that stand turn to their
/// leader.
#[allow(clippy::type_complexity)]
pub(crate) fn face_leaders(mut followers: Query<(&DirectiveDrive, &WalkerBody, Has<AiWalks>, &mut MoveIntent), (Without<Dormant>, Without<Held>)>) {
    for (drive, body, fighter, mut intent) in &mut followers {
        // What a walker was at says nothing of the fighter it became.
        if let Some(yaw) = drive.following().and_then(|f| f.facing).filter(|_| fighter || body.taken(Part::Walk, Channel::Pose).is_none()) {
            intent.0 = LocomotionIntent { desired_facing: Some(yaw), ..LocomotionIntent::IDLE };
        }
    }
}
