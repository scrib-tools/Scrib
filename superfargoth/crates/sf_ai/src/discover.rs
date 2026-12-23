//! Discovery by tier (`AI21`; world-reactions.md "Pipeline" 4): which concerns an actor finds at its
//! decision, so [`crate::notice`] can choose what it does about them. NPCs test the bounded board, never the
//! object population.
//!
//! - **Tier 2** (full): the concerns within [`DiscoverConfig::sight_radius_m`] of the actor's feet in its
//!   worldspace, nearest first (id on ties), at most [`DiscoverConfig::max_checks`] per decision
//!   ([`sight_checks`]), each tested by one queued line-of-sight request ([`concern_ray`], `RayKind::Concern`):
//!   the eye to a point just above the concern, then, only if that ray is blocked, one more to a higher point.
//!   So a check casts at most 2 rays and a decision at most `2 × max_checks`. A clear result
//!   ([`concern_seen`]) discovers the concern for the actor's next decision. No view cone: a concern is a lasting
//!   change in the room (a dark lamp, an open door), seen on any turn of the head within a decision or two;
//!   the cone stays with the perception of moving targets.
//! - **Tier 1** (reduced, ~1 Hz): the concerns within [`DiscoverConfig::room_radius_m`] ([`room_pass`]) and, when
//!   the host knows the actor's room, in that same room (a concern of another room is behind a wall). No ray.
//! - **Tier 0** (logical): at a schedule edge where the actor stands at its place (arrived home, on shift),
//!   every concern within [`DiscoverConfig::place_radius_m`] of that place, in one step ([`schedule_edge`]):
//!   the owner coming home finds the snuffed lamp and the open chest at once. The host serves at most
//!   [`DiscoverConfig::edges_per_tick`] such edges per tick and carries the rest to the next ticks (a whole town
//!   changing shift on the hour is a burst; BG-143).
//!
//! **Tier invariance** (the co-op rule): what a discovered concern leads to is [`crate::notice`]'s, the same on
//! every tier (rules, relation, the per-concern due chain); the tiers differ only in when and how precisely the
//! concern is found, as everywhere else in the tiers ("how often and how precisely, never which rules").
//!
//! Bevy-free, never names a game; the host runs it (`sf_ai_bevy::discovery`).

use glam::Vec3;
use serde::{Deserialize, Serialize};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_world::{Location, WorldspaceId};

use crate::concern::{Concern, ConcernBoard, ConcernId};
use crate::sight::{PARTIAL_POINTS, RayKind, RayRequest, RayResult, RaySubject};

/// Discovery tunables (`ai.discover.*`, bound in `sf_ai_bevy`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DiscoverConfig {
    /// Tier 2: how far a concern may be seen (m).
    pub sight_radius_m: f32,
    /// Tier 1: how far a concern counts as "in the actor's room" (m).
    pub room_radius_m: f32,
    /// Tier 0: how far from the place it arrived at an actor finds its place's concerns (m).
    pub place_radius_m: f32,
    /// Tier 2: concerns tested per decision (each at most 2 rays).
    pub max_checks: u16,
    /// Height of the first ray's end above the concern's point (m).
    pub ray_low_m: f32,
    /// Height of the fallback ray's end (m).
    pub ray_high_m: f32,
    /// Tier 0: schedule edges served per tick; the rest wait for the next ticks, oldest first.
    #[serde(default = "default_edges_per_tick")]
    pub edges_per_tick: u16,
}

fn default_edges_per_tick() -> u16 {
    DiscoverConfig::default().edges_per_tick
}

impl Default for DiscoverConfig {
    fn default() -> Self {
        // tunables: const (defaults of ai.discover.* declared in sf_ai_bevy::discovery)
        Self { sight_radius_m: 15.0, room_radius_m: 8.0, place_radius_m: 12.0, max_checks: 4, ray_low_m: 0.3, ray_high_m: 1.2, edges_per_tick: 64 }
    }
}

/// Tier 2: the concerns to test from `feet` this decision (module docs), nearest first, at most `max_checks`.
#[must_use]
pub fn sight_checks<'b>(board: &'b ConcernBoard, space: &WorldspaceId, feet: WorldPos, cfg: &DiscoverConfig) -> Vec<&'b Concern> {
    let mut near = board.near(space, feet, cfg.sight_radius_m);
    near.truncate(usize::from(cfg.max_checks));
    near
}

/// Tier 2: the line-of-sight request testing `concern` from `eye` (module docs): two rays at most.
#[must_use]
pub fn concern_ray(observer: ActorKey, concern: &Concern, eye: WorldPos, cfg: &DiscoverConfig) -> RayRequest {
    RayRequest {
        owner: observer,
        kind: RayKind::Concern,
        subject: RaySubject::Id(u64::from(concern.id.0)),
        from: eye,
        to: concern.at.offset(Vec3::Y * cfg.ray_low_m),
        fallback: Some(concern.at.offset(Vec3::Y * cfg.ray_high_m)),
        partial: [None; PARTIAL_POINTS],
    }
}

/// The concern a finished request saw, if it is a concern ray that reached it.
#[must_use]
pub fn concern_seen(result: &RayResult) -> Option<ConcernId> {
    match (result.kind, result.subject) {
        (RayKind::Concern, RaySubject::Id(id)) if result.outcome.visible() => u32::try_from(id).ok().map(ConcernId),
        _ => None,
    }
}

/// Tier 1: the concerns in the actor's room (module docs): within `room_radius_m` of `feet`, and in `room`
/// when both the actor's and the concern's rooms are known. Nearest first.
#[must_use]
pub fn room_pass<'b>(
    board: &'b ConcernBoard,
    space: &WorldspaceId,
    feet: WorldPos,
    room: Option<u64>,
    cfg: &DiscoverConfig,
) -> Vec<&'b Concern> {
    let mut near = board.near(space, feet, cfg.room_radius_m);
    if let Some(room) = room {
        near.retain(|c| c.room.is_none_or(|r| r == room));
    }
    near
}

/// Tier 0: every concern of the place an actor arrived at (module docs). Nearest first.
#[must_use]
pub fn schedule_edge<'b>(board: &'b ConcernBoard, place: &Location, cfg: &DiscoverConfig) -> Vec<&'b Concern> {
    board.near(&place.worldspace, place.pos, cfg.place_radius_m)
}
