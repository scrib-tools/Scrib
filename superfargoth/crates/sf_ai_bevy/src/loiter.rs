//! Loitering as an actor state (`AI28c`; world-reactions.md "Pipeline" 3): an actor that stays within
//! `ai.concern.loiter_r_m` of a place someone else owns for `ai.concern.loiter_s` shows [`ACTOR_LOITERING`], raised
//! by [`crate::actor_concerns`] as one concern about the actor that carries the **place's owner**, so the observer's
//! relation to that owner picks the rung (the shipped rows: the owner who sees it barks, kin, employer and guards
//! glance, strangers ignore it).
//!
//! - **In** ([`AiOwnedNear`]): the host lists, each fixed tick before [`crate::AiConcernSystems`], the owned places
//!   near an actor it tracks (a door, a container, a bed: whatever its ownership data names), with their owner. Any
//!   within the radius will do: the framework measures from the actor's feet (its `Mover`, else its
//!   [`PerceivablePose`]). Inserting it adds [`AiLoiter`].
//! - **Clock** ([`AiLoiter`]): kept per owner, not per place: walking along one owner's counter keeps it running,
//!   reaching another owner's place restarts it, and leaving every owned place (or standing only by the actor's own)
//!   clears it. The state holds from `loiter_s` after the clock started until it clears or restarts; a restart ends
//!   the concern, which is raised again with the new owner once its clock is due.
//!
//! Not saved (per-tick memory, as the board). Bevy glue; the step is [`step`].

use bevy_ecs::prelude::*;
use sf_ai::{PerceptClock, PerceptTarget};
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_interaction::TagId;
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::perception::{Perceivable, PerceivablePose};
use crate::sight::AiPerceptClock;

/// An actor stays near a place someone else owns (feed row `actor.loitering`).
pub const ACTOR_LOITERING: TagId = TagId::of("actor.loitering");

// Both listed in [`crate::concerns::CONCERN_TUNABLES`] and bound by [`crate::AiConcernPlugin`].
pub const LOITER_R_M: Def<f32> = def!(float "ai.concern.loiter_r_m" = 3.0)
    .range(0.5, 20.0)
    .unit(Unit::Meters)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("How near an owned place (a door, a container, a bed) an actor counts as hanging around it (AI28c)");
pub const LOITER_S: Def<f32> = def!(float "ai.concern.loiter_s" = 30.0)
    .range(1.0, 600.0)
    .unit(Unit::Seconds)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Seconds an actor stays near one owner's places before NPCs see it as loitering (AI28c)");

/// The bound loiter tunables (module docs).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct AiLoiterConfig {
    pub radius_m: f32,
    pub after_s: f32,
}

impl Default for AiLoiterConfig {
    fn default() -> Self {
        Self { radius_m: LOITER_R_M.default_value(), after_s: LOITER_S.default_value() }
    }
}

/// One owned place near an actor, as the host reports it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OwnedPlace {
    pub at: WorldPos,
    /// The owning actor, if one owns it.
    pub owner: Option<ActorKey>,
    /// The owning group (the same opaque key as `sf_ai::Concern::owner_group`), if one owns it.
    pub owner_group: Option<u64>,
}

impl OwnedPlace {
    fn key(&self) -> (Option<ActorKey>, Option<u64>) {
        (self.owner, self.owner_group)
    }
}

/// The owned places near an actor this tick (module docs), written by the host.
#[derive(Component, Clone, Debug, Default, PartialEq)]
#[require(AiLoiter)]
pub struct AiOwnedNear(pub Vec<OwnedPlace>);

/// Whose places an actor has stayed near, and since when (module docs).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AiLoiter(pub Option<LoiterClock>);

/// A running loiter clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoiterClock {
    pub owner: Option<ActorKey>,
    pub owner_group: Option<u64>,
    /// The percept tick it started on.
    pub since_tick: u64,
}

impl LoiterClock {
    /// Whether the actor has stayed `after_s` by `now`.
    #[must_use]
    #[allow(clippy::cast_precision_loss)] // tick deltas are small; f32 seconds suffice
    pub fn due(&self, now: PerceptClock, after_s: f32) -> bool {
        now.tick.saturating_sub(self.since_tick) as f32 * now.tick_s >= after_s
    }
}

/// The actor key a perceived target owns things under.
#[must_use]
pub fn actor_key(target: PerceptTarget) -> ActorKey {
    match target {
        PerceptTarget::Player(p) => ActorKey::player(p),
        PerceptTarget::Actor(a) => a,
    }
}

/// One tick of an actor's loiter clock (module docs): `me` stands at `at` among `places`.
#[must_use]
pub fn step(prev: Option<LoiterClock>, me: ActorKey, at: WorldPos, places: &[OwnedPlace], radius_m: f32, now_tick: u64) -> Option<LoiterClock> {
    let near = |p: &&OwnedPlace| {
        (p.owner.is_some() || p.owner_group.is_some()) && p.owner != Some(me) && at.delta_f32(p.at).length() <= radius_m
    };
    if let Some(c) = prev
        && places.iter().filter(near).any(|p| p.key() == (c.owner, c.owner_group))
    {
        return Some(c);
    }
    places
        .iter()
        .filter(near)
        .min_by(|a, b| at.delta_f32(a.at).length().total_cmp(&at.delta_f32(b.at).length()))
        .map(|p| LoiterClock { owner: p.owner, owner_group: p.owner_group, since_tick: now_tick })
}

/// A tracked actor's identity, owned places, clock and feet.
type TrackedData = (
    &'static Perceivable,
    &'static AiOwnedNear,
    &'static mut AiLoiter,
    Option<&'static Mover>,
    Option<&'static PerceivablePose>,
);

/// `FixedUpdate`, in [`crate::AiConcernSystems`] before the actor concerns: each tracked actor's clock.
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn track_loiter(
    clock: Res<AiPerceptClock>,
    cfg: Res<AiLoiterConfig>,
    mut actors: Query<TrackedData>,
) {
    for (p, near, mut loiter, mover, pose) in &mut actors {
        let Some(at) = mover.map(|m| m.loco.position).or(pose.map(|q| q.feet)) else { continue };
        let next = step(loiter.0, actor_key(p.target), at, &near.0, cfg.radius_m, clock.tick);
        loiter.set_if_neq(AiLoiter(next));
    }
}
