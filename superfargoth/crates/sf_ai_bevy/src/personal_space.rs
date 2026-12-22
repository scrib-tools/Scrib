//! Personal space and tailing as actor states (`AI50`; world-reactions.md "Pipeline" 3, ai.md "Temperament"): an
//! actor that stands too close to an NPC, or follows one too long, shows [`ACTOR_CROWDING`] / [`ACTOR_TAILING`],
//! raised by [`crate::actor_concerns`] as one concern about the actor that carries **that NPC as its owner**, so only
//! the NPC it is about answers (the shipped rows: it turns and speaks). Pressing on `ai.concern.press_s` longer
//! shows [`ACTOR_CROWDING_PRESSED`] / [`ACTOR_TAILING_PRESSED`] instead (the rows: it confronts), and the NPC's
//! temperament bends both (a `flee` NPC leaves when pressed, a `freeze` one only watches).
//!
//! - **Who** ([`AiPersonalSpace`]): the host marks the actors whose closeness NPCs mind (the game: the player).
//!   NPCs are the [`AiActor`]s with a [`Mover`] (not the marked actor itself, nor whoever its directive has follow or
//!   escort that actor: they walk together).
//! - **Crowding clock** ([`AiSpace::crowd`]): the nearest NPC within `ai.concern.personal_r_m`; the same NPC still
//!   within it keeps the clock, another restarts it, none clears it. Due after `ai.concern.crowd_s`.
//! - **Tailing clock** ([`AiSpace::tail`]): the same, within `ai.concern.tail_r_m`, and it also keeps how far the
//!   NPC has walked from where the clock started (the farthest so far): standing near someone who stands still is
//!   crowding or nothing, never tailing. Due after `ai.concern.tail_s` once the NPC walked `ai.concern.tail_travel_m`.
//! - **Stages**: due = the first state; due for `press_s` more = the pressed state, which replaces the first (the
//!   first concern ends, the pressed one is raised). A restart ends the concern; it comes back with the new NPC
//!   once its clock is due.
//!
//! Not saved (per-tick memory, as the board). Bevy glue; the steps are [`step_crowd`] and [`step_tail`].

use bevy_ecs::prelude::*;
use sf_ai::{DirectiveKind, PerceptClock};
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_interaction::TagId;
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::{AiActor, AiDirectives};
use crate::loiter::actor_key;
use crate::perception::{Perceivable, PerceivablePose};
use crate::sight::AiPerceptClock;

/// An actor stands too close to an NPC (feed row `actor.crowding`).
pub const ACTOR_CROWDING: TagId = TagId::of("actor.crowding");
/// An actor still stands too close `press_s` after the NPC reacted (feed row `actor.crowding_pressed`).
pub const ACTOR_CROWDING_PRESSED: TagId = TagId::of("actor.crowding_pressed");
/// An actor follows an NPC (feed row `actor.tailing`).
pub const ACTOR_TAILING: TagId = TagId::of("actor.tailing");
/// An actor still follows `press_s` after the NPC reacted (feed row `actor.tailing_pressed`).
pub const ACTOR_TAILING_PRESSED: TagId = TagId::of("actor.tailing_pressed");

// All listed in [`crate::concerns::CONCERN_TUNABLES`] and bound by [`crate::AiConcernPlugin`]. Guess values: the
// first stage after a few seconds face to face (GTA 6 via IGN: standing too close draws "can I help you?"), tailing
// once someone walked a fair way with you on their heels.
pub const PERSONAL_R_M: Def<f32> = def!(float "ai.concern.personal_r_m" = 1.2)
    .range(0.3, 5.0)
    .unit(Unit::Meters)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("How near an NPC another actor stands before it counts as crowding it (AI50)");
pub const CROWD_S: Def<f32> = def!(float "ai.concern.crowd_s" = 3.0)
    .range(0.1, 120.0)
    .unit(Unit::Seconds)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Seconds an actor stands that near one NPC before it reacts (AI50)");
pub const TAIL_R_M: Def<f32> = def!(float "ai.concern.tail_r_m" = 5.0)
    .range(0.5, 30.0)
    .unit(Unit::Meters)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("How near a walking NPC an actor stays to count as following it (AI50)");
pub const TAIL_S: Def<f32> = def!(float "ai.concern.tail_s" = 12.0)
    .range(0.1, 600.0)
    .unit(Unit::Seconds)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Seconds an actor follows one NPC before it reacts (AI50)");
pub const TAIL_TRAVEL_M: Def<f32> = def!(float "ai.concern.tail_travel_m" = 8.0)
    .range(0.0, 200.0)
    .unit(Unit::Meters)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("How far the followed NPC must have walked for following to count as tailing (AI50)");
pub const PRESS_S: Def<f32> = def!(float "ai.concern.press_s" = 8.0)
    .range(0.1, 600.0)
    .unit(Unit::Seconds)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Seconds an actor keeps crowding or following after the NPC reacted before it escalates (AI50)");

/// The bound personal-space tunables (module docs).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct AiPersonalSpaceConfig {
    pub personal_r_m: f32,
    pub crowd_s: f32,
    pub tail_r_m: f32,
    pub tail_s: f32,
    pub tail_travel_m: f32,
    pub press_s: f32,
}

impl Default for AiPersonalSpaceConfig {
    fn default() -> Self {
        Self {
            personal_r_m: PERSONAL_R_M.default_value(),
            crowd_s: CROWD_S.default_value(),
            tail_r_m: TAIL_R_M.default_value(),
            tail_s: TAIL_S.default_value(),
            tail_travel_m: TAIL_TRAVEL_M.default_value(),
            press_s: PRESS_S.default_value(),
        }
    }
}

/// An actor whose closeness NPCs mind (module docs), inserted by the host.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(AiSpace)]
pub struct AiPersonalSpace;

/// The NPC an actor crowds and the one it follows, and since when (module docs).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct AiSpace {
    pub crowd: Option<SpaceClock>,
    pub tail: Option<SpaceClock>,
}

/// A running crowding or tailing clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpaceClock {
    /// The NPC it is about (the concern's owner).
    pub npc: ActorKey,
    /// The percept tick it started on.
    pub since_tick: u64,
    /// Where the NPC stood when it started.
    pub from: WorldPos,
    /// The farthest the NPC has been from `from` since, meters.
    pub walked_m: f32,
}

/// How far along a clock is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SpaceStage {
    /// Not due yet.
    Waiting,
    /// Due: the first reaction.
    First,
    /// Due for `press_s` more: the escalation.
    Pressed,
}

impl SpaceClock {
    /// The stage at `now` for a clock due after `after_s` (module docs).
    #[must_use]
    #[allow(clippy::cast_precision_loss)] // tick deltas are small; f32 seconds suffice
    pub fn stage(&self, now: PerceptClock, after_s: f32, press_s: f32) -> SpaceStage {
        let held = now.tick.saturating_sub(self.since_tick) as f32 * now.tick_s;
        if held >= after_s + press_s {
            SpaceStage::Pressed
        } else if held >= after_s {
            SpaceStage::First
        } else {
            SpaceStage::Waiting
        }
    }
}

/// The NPC nearest `at` within `radius_m`, or the clock's NPC while it is still within it.
fn step_near(prev: Option<SpaceClock>, at: WorldPos, npcs: &[(ActorKey, WorldPos)], radius_m: f32, now_tick: u64) -> Option<SpaceClock> {
    let near = |n: &&(ActorKey, WorldPos)| at.delta_f32(n.1).length() <= radius_m;
    if let Some(c) = prev
        && let Some(&(_, pos)) = npcs.iter().filter(near).find(|n| n.0 == c.npc)
    {
        return Some(SpaceClock { walked_m: c.walked_m.max(c.from.delta_f32(pos).length()), ..c });
    }
    npcs.iter()
        .filter(near)
        .min_by(|a, b| at.delta_f32(a.1).length().total_cmp(&at.delta_f32(b.1).length()))
        .map(|&(npc, from)| SpaceClock { npc, since_tick: now_tick, from, walked_m: 0.0 })
}

/// One tick of the crowding clock: the actor at `at` among `npcs` (module docs).
#[must_use]
pub fn step_crowd(prev: Option<SpaceClock>, at: WorldPos, npcs: &[(ActorKey, WorldPos)], cfg: &AiPersonalSpaceConfig, now_tick: u64) -> Option<SpaceClock> {
    step_near(prev, at, npcs, cfg.personal_r_m, now_tick)
}

/// One tick of the tailing clock: the actor at `at` among `npcs` (module docs).
#[must_use]
pub fn step_tail(prev: Option<SpaceClock>, at: WorldPos, npcs: &[(ActorKey, WorldPos)], cfg: &AiPersonalSpaceConfig, now_tick: u64) -> Option<SpaceClock> {
    step_near(prev, at, npcs, cfg.tail_r_m, now_tick)
}

/// The states an actor's clocks show at `now` (module docs), each with the NPC it is about.
#[must_use]
pub fn states(space: &AiSpace, now: PerceptClock, cfg: &AiPersonalSpaceConfig) -> Vec<(TagId, ActorKey)> {
    let mut out = Vec::new();
    if let Some(c) = space.crowd {
        match c.stage(now, cfg.crowd_s, cfg.press_s) {
            SpaceStage::Waiting => {}
            SpaceStage::First => out.push((ACTOR_CROWDING, c.npc)),
            SpaceStage::Pressed => out.push((ACTOR_CROWDING_PRESSED, c.npc)),
        }
    }
    if let Some(c) = space.tail.filter(|c| c.walked_m >= cfg.tail_travel_m) {
        match c.stage(now, cfg.tail_s, cfg.press_s) {
            SpaceStage::Waiting => {}
            SpaceStage::First => out.push((ACTOR_TAILING, c.npc)),
            SpaceStage::Pressed => out.push((ACTOR_TAILING_PRESSED, c.npc)),
        }
    }
    out
}

/// A marked actor's identity, clocks and feet.
type TrackedData = (Entity, &'static Perceivable, &'static mut AiSpace, Option<&'static Mover>, Option<&'static PerceivablePose>);

/// `FixedUpdate`, in [`crate::AiConcernSystems`] before the actor concerns: each marked actor's clocks.
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn track_personal_space(
    clock: Res<AiPerceptClock>,
    cfg: Res<AiPersonalSpaceConfig>,
    mut actors: Query<TrackedData, With<AiPersonalSpace>>,
    npcs: Query<(Entity, &AiActor, &Mover)>,
    directives: Option<Res<AiDirectives>>,
) {
    let walks_with = |npc: ActorKey| match directives.as_deref()?.get(npc)?.serving()?.spec.kind {
        DirectiveKind::Follow(who) | DirectiveKind::Escort { who, .. } => Some(who),
        _ => None,
    };
    for (entity, p, mut space, mover, pose) in &mut actors {
        let Some(at) = mover.map(|m| m.loco.position).or(pose.map(|q| q.feet)) else { continue };
        let me = actor_key(p.target);
        let near: Vec<(ActorKey, WorldPos)> = npcs
            .iter()
            .filter(|(e, a, _)| *e != entity && a.0 != me)
            .map(|(_, a, m)| (a.0, m.loco.position))
            .filter(|(npc, pos)| at.delta_f32(*pos).length() <= cfg.tail_r_m.max(cfg.personal_r_m) && walks_with(*npc) != Some(me))
            .collect();
        let next = AiSpace {
            crowd: step_crowd(space.crowd, at, &near, &cfg, clock.tick),
            tail: step_tail(space.tail, at, &near, &cfg, clock.tick),
        };
        space.set_if_neq(next);
    }
}
