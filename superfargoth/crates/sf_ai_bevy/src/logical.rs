//! The tier-0 shell on the fixed tick (slice `AI10c1`; `docs/specs/ai.md` "Tiers and budget"):
//! the store of logical states, the step and promote helpers that run `sf_ai`'s cores
//! ([`LogicalState::step`], [`PromoteQueue`], [`resolve_promotion`]), the hold that keeps a
//! queued actor at tier 0, the `ai.tier.promote_*` tunables and the stats `ai.stats` prints.
//!
//! **Three checks.** Bevy: resources and fixed-tick system sets; nothing native for agent LOD.
//! Crates: none (no Mass-like LOD crate for Bevy; the AI crates are decision libraries). Industry:
//! UE5 Mass (the "Off" LOD keeps the fragments, representation actors spawn under a per-frame
//! budget), KCD2 (LOD-unaware scripts), AC Origins' Meta AI (virtual NPCs become real out of
//! sight).
//!
//! - **Store** ([`AiLogical`]): every tier-0 state by [`ActorKey`]. **An actor is tier 0 in fact
//!   iff its key is in it**, whether or not it has a body. A spawned body of a stored actor
//!   carries [`AiLogicalBody`] (the game's walker stands down on it); the game inserts both
//!   through [`demote_body`] when the allocator gives the actor tier 0.
//! - **Hold** ([`AiLogicalSystems::Hold`], right after the allocator): every held body's
//!   [`AiTier`] reads `{ Logical, None }` (sight, hearing and the planner treat it as tier 0),
//!   and each one the allocator granted tier 1 or 2 becomes a [`PromoteRequest`] with the
//!   allocator's own distance and pin, synced into [`AiPromoteQueue`].
//! - **Step** ([`AiLogicalSystems::Step`], the game's system): [`AiTierZero::step`] (or the plain
//!   [`step_logical`]) steps the states that are new or whose `until` is due, leaders before
//!   followers, each group in key order; O(due states) through a due index. A follower reads its
//!   leader through the store (this tick's state), the game's env only for bodies.
//! - **Promote** ([`AiLogicalSystems::Promote`], the game's system): [`AiTierZero::promote`] (or
//!   [`promote_logical`]) runs the queue; a body already on its state's spot is placed there with
//!   no view test (nothing moves), else [`resolve_promotion`]. A placed actor leaves the store;
//!   the game moves its body to the placement.
//! - **Cleanup** ([`AiLogicalSystems::Cleanup`]): a body whose key left the store loses its
//!   marker and gets the allocated tier back, with a staggered `first_decide_tick`.
//! - **Time skip** (`MA7b`; rest, wait, travel): the host that skips the clock records the span in
//!   [`AiTimeSkips`]; on the next tick the game demotes its awake actors, steps the whole store
//!   over the span with its [`FastForwardRules`] ([`AiTierZero::fast_forward`], or the plain
//!   [`fast_forward_logical`]) and promotes with the screen dark ([`AiTierZero::promote_dark`]:
//!   every queued entry tried at once, the game passing no views).
//! - **Schedules** (`AI11c`): with [`AiSchedules`] inserted, [`AiTierZero::step`] and
//!   [`AiTierZero::fast_forward`] wrap the game's env in [`ScheduledEnv`], so window edges are
//!   tier-0 events (`StoreEnv` wraps through it) and a skip pushes the same pairs as play.
//! - **Free time** (`AI27c`): with [`AiAmbient`] inserted, [`AiTierZero::step_ambient`] and
//!   [`AiTierZero::fast_forward_ambient`] wrap that env in [`sf_ai::AmbientEnv`] too (dusk, dawn
//!   and leave minutes as tier-0 events); the weather's own edges come from `crate::ambient`.
//!
//! Host only (tiers are host-authoritative). The store is plain data: `sf/ai` v2 saves every
//! state with its due instant ([`AiLogical::to_saved`], [`AiLogical::restore`], `MA22b`).

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::{Deref, DerefMut};
use std::time::Instant;

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_time::{Fixed, Time};
use sf_ai::{
    ActivityRef, ActorKey, DirectiveDone, DirectiveSource, DirectiveStack, EnteredFrom, FastForwardRules, GameTime, LogicalCtx, LogicalEnv, LogicalState, Placement,
    PromoteConfig, PromoteEnv, PromoteQueue, PromoteRequest, PromoteTick, Resolve, RouteRef, SavedLogical, ScheduleRules, ScheduledEnv, StackPolicy, Tier,
    Transition, TransitionInput, first_decide_after, resolve_promotion,
};
use sf_calendar::CalendarView;
use sf_controller_bevy::ControllerSystems;
use sf_ids::GameInstant;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Type, Unit, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_world::{Location, PlacementId};

use crate::alloc::{AiAllocSettings, AiAllocStats, AiAllocSystems, AiTier, AllocState};
use crate::ambient::{AiAmbient, AiAmbientSettings, AmbientSeams, TierZeroShelter};
use crate::sight::AiPerceptionSystems;
use crate::{AiActor, AiDirectives};

// --- Tunables ---------------------------------------------------------------------------------

/// Gameplay metadata shared by every promotion tunable (host-authoritative, dev scope, live).
const fn gp<T: Type>(d: Def<T>) -> Def<T> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live)
}

pub const PROMOTE_PER_TICK: Def<u32> = gp(def!(count "ai.tier.promote_per_tick" = 4)
    .range(1, 64)
    .unit(Unit::Count)
    .help("Promotion tries per tick: one navmesh snap plus its view tests each (ai.md Guess 4, MassLOD spawn budget)"));
pub const PROMOTE_RETRY_S: Def<f32> = gp(def!(float "ai.tier.promote_retry_s" = 0.5)
    .range(0.1, 5.0)
    .unit(Unit::Seconds)
    .help("Seconds before a promotion that found every spot seen is tried again"));
pub const PROMOTE_BACKTRACK_M: Def<f32> = gp(def!(float "ai.tier.promote_backtrack_m" = 40.0)
    .range(0.0, 200.0)
    .unit(Unit::Meters)
    .help("How far back along its route a promoted actor may appear, to walk into view (GTA/RDR on-path spawn)"));
pub const PROMOTE_BACKTRACK_STEP_M: Def<f32> = gp(def!(float "ai.tier.promote_backtrack_step_m" = 4.0)
    .range(1.0, 20.0)
    .unit(Unit::Meters)
    .help("Spacing of the points tried back along the route"));

/// The promotion tunables (`ai.tier.promote_*`), bound by [`add_promote_tunables`].
pub const PROMOTE_TUNABLES: &[&dyn AnyDef] =
    &[&PROMOTE_PER_TICK, &PROMOTE_RETRY_S, &PROMOTE_BACKTRACK_M, &PROMOTE_BACKTRACK_STEP_M];

/// The promotion settings, bound from [`PROMOTE_TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct AiPromoteSettings {
    pub config: PromoteConfig,
}

impl Default for AiPromoteSettings {
    fn default() -> Self {
        Self {
            config: PromoteConfig {
                per_tick: PROMOTE_PER_TICK.default_value(),
                retry_s: PROMOTE_RETRY_S.default_value(),
                backtrack_m: PROMOTE_BACKTRACK_M.default_value(),
                backtrack_step_m: PROMOTE_BACKTRACK_STEP_M.default_value(),
            },
        }
    }
}

/// Registers [`PROMOTE_TUNABLES`] and binds them to [`AiPromoteSettings`] (the caller inserts the
/// resource; [`AiLogicalPlugin`] does).
pub fn add_promote_tunables(app: &mut App) {
    let _ = app.add_tunable(&PROMOTE_PER_TICK).bind_resource(|s: &mut AiPromoteSettings, v| s.config.per_tick = v);
    let _ = app.add_tunable(&PROMOTE_RETRY_S).bind_resource(|s: &mut AiPromoteSettings, v| s.config.retry_s = v);
    let _ = app.add_tunable(&PROMOTE_BACKTRACK_M).bind_resource(|s: &mut AiPromoteSettings, v| s.config.backtrack_m = v);
    let _ = app
        .add_tunable(&PROMOTE_BACKTRACK_STEP_M)
        .bind_resource(|s: &mut AiPromoteSettings, v| s.config.backtrack_step_m = v);
}

// --- Store ------------------------------------------------------------------------------------

/// One stored actor: its state (taken out only while it steps) and its key in the due index.
#[derive(Clone, Debug)]
struct Slot {
    state: Option<LogicalState>,
    due: Option<GameInstant>,
}

/// Every tier-0 state by [`ActorKey`] (like [`AiDirectives`]): an actor is tier 0 in fact iff its
/// key is here. A due index keeps [`step_logical`] O(due states): a state is due when new
/// (serving nothing yet) or at its `until`.
#[derive(Resource, Clone, Debug, Default)]
pub struct AiLogical {
    states: BTreeMap<ActorKey, Slot>,
    /// `(due instant, key)` of every state with something due.
    due: BTreeSet<(GameInstant, ActorKey)>,
    /// [`step_logical`]'s due keys of one call (reused).
    scratch: Vec<ActorKey>,
    /// The actors the last [`step_logical`] or [`fast_forward_logical`] stepped (an arrival, a limit, a
    /// window edge: their schedule edges), in step order; cleared by the next step, taken by concern
    /// discovery (`AI21`).
    edges: Vec<ActorKey>,
    /// Counts every change of who is stored ([`Self::revision`], [`HeldBodies`] looks again then).
    revision: u64,
}

impl AiLogical {
    /// Adds or replaces `key`'s state; returns the old one. A state serving nothing yet is due at
    /// once, any other at its `until`.
    pub fn insert(&mut self, key: ActorKey, state: LogicalState) -> Option<LogicalState> {
        let due = if state.directive.is_none() { Some(GameInstant::ZERO) } else { state.until };
        let old = self.states.insert(key, Slot { state: Some(state), due });
        self.revision += u64::from(old.is_none());
        if let Some(d) = old.as_ref().and_then(|s| s.due) {
            self.due.remove(&(d, key));
        }
        if let Some(d) = due {
            self.due.insert((d, key));
        }
        old.and_then(|s| s.state)
    }

    /// Takes the actors the last step stepped (their schedule edges; `AI21` discovery reads them once).
    pub fn take_edges(&mut self) -> Vec<ActorKey> {
        std::mem::take(&mut self.edges)
    }

    /// A granted demotion ([`sf_ai::demote`]): the body at `body` becomes tier 0 at `now`. Does
    /// nothing (false) when `key` is tier 0 already.
    pub fn demote(&mut self, key: ActorKey, body: Location, now: GameInstant) -> bool {
        if self.contains(key) {
            return false;
        }
        self.insert(key, sf_ai::demote(body, now));
        true
    }

    /// Steps `key` on the next [`step_logical`] (call it after changing a tier-0 actor's stack
    /// from outside the step: a push, a cancel). False when `key` is not stored.
    pub fn wake(&mut self, key: ActorKey) -> bool {
        let Some(slot) = self.states.get_mut(&key) else { return false };
        if let Some(d) = slot.due {
            self.due.remove(&(d, key));
        }
        slot.due = Some(GameInstant::ZERO);
        self.due.insert((GameInstant::ZERO, key));
        true
    }

    pub fn get(&self, key: ActorKey) -> Option<&LogicalState> {
        self.states.get(&key).and_then(|s| s.state.as_ref())
    }

    /// Drops `key` from tier 0 (promoted, or deleted from the world).
    pub fn remove(&mut self, key: ActorKey) -> Option<LogicalState> {
        let slot = self.states.remove(&key)?;
        self.revision += 1;
        if let Some(d) = slot.due {
            self.due.remove(&(d, key));
        }
        slot.state
    }

    /// The count of changes of who is stored: the same twice = nobody entered or left tier 0.
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    pub fn contains(&self, key: ActorKey) -> bool {
        self.states.contains_key(&key)
    }

    pub fn len(&self) -> usize {
        self.states.len()
    }

    pub fn is_empty(&self) -> bool {
        self.states.is_empty()
    }

    /// In key order.
    pub fn iter(&self) -> impl Iterator<Item = (ActorKey, &LogicalState)> {
        self.states.iter().filter_map(|(k, s)| s.state.as_ref().map(|s| (*k, s)))
    }

    /// The `sf/ai` form of every state, in key order, each with its due instant as the index
    /// holds it (a woken state is due at once whatever its `until`).
    pub fn to_saved(&self) -> impl Iterator<Item = (ActorKey, SavedLogical)> + '_ {
        self.states
            .iter()
            .filter_map(|(k, s)| s.state.as_ref().map(|state| (*k, SavedLogical { state: state.clone(), due: s.due })))
    }

    /// Replaces the whole store with loaded states (load is a full replace, like
    /// [`AiDirectives::restore`]); each keeps its saved due instant, so the next
    /// [`step_logical`] steps the same actors in the same order as before the save.
    pub fn restore(&mut self, states: impl IntoIterator<Item = (ActorKey, SavedLogical)>) {
        self.states.clear();
        self.revision += 1;
        self.due.clear();
        self.scratch.clear();
        for (key, SavedLogical { state, due }) in states {
            if let Some(d) = due {
                self.due.insert((d, key));
            }
            if let Some(old) = self.states.insert(key, Slot { state: Some(state), due }).and_then(|s| s.due) {
                // A repeated key (never from a section's map): the last one wins, index included.
                if Some(old) != due {
                    self.due.remove(&(old, key));
                }
            }
        }
    }

    /// Where `key` is at `t` ([`LogicalState::position_at`]), a follower reading its leader's
    /// state from this store (`env` only for actors not stored: bodies at tiers 1-2).
    pub fn position_at(&self, key: ActorKey, t: GameInstant, env: &dyn LogicalEnv, time_scale: f64) -> Option<Location> {
        let store_env = StoreEnv::new(env, &self.states, time_scale);
        self.get(key).map(|s| s.position_at(key, t, &store_env, time_scale))
    }
}

// tunables: const (capacity: follow chains read through the store, deeper ones read the host env)
const MAX_FOLLOW_DEPTH: u8 = 8;

/// The host's [`LogicalEnv`] with other actors' positions read from the store first, so a
/// follower stands where its leader's state (this tick's, once stepped) puts it. A cycle or a
/// chain past [`MAX_FOLLOW_DEPTH`] falls back to the host.
struct StoreEnv<'a> {
    inner: &'a dyn LogicalEnv,
    states: &'a BTreeMap<ActorKey, Slot>,
    time_scale: f64,
    depth: Cell<u8>,
}

impl<'a> StoreEnv<'a> {
    fn new(inner: &'a dyn LogicalEnv, states: &'a BTreeMap<ActorKey, Slot>, time_scale: f64) -> Self {
        Self { inner, states, time_scale, depth: Cell::new(0) }
    }
}

impl LogicalEnv for StoreEnv<'_> {
    fn route(&self, actor: ActorKey, from: &Location, to: &Location) -> Option<RouteRef> {
        self.inner.route(actor, from, to)
    }

    fn point_on(&self, actor: ActorKey, route: &RouteRef, progress_m: f32) -> Location {
        self.inner.point_on(actor, route, progress_m)
    }

    fn placement(&self, id: PlacementId) -> Option<Location> {
        self.inner.placement(id)
    }

    fn use_arrived(&self, actor: ActorKey, id: PlacementId, source: DirectiveSource) -> bool {
        self.inner.use_arrived(actor, id, source)
    }

    fn actor_position(&self, actor: ActorKey, at: GameInstant) -> Option<Location> {
        let depth = self.depth.get();
        if depth < MAX_FOLLOW_DEPTH
            && let Some(state) = self.states.get(&actor).and_then(|s| s.state.as_ref())
        {
            self.depth.set(depth + 1);
            let p = state.position_at(actor, at, self, self.time_scale);
            self.depth.set(depth);
            return Some(p);
        }
        self.inner.actor_position(actor, at)
    }

    fn next_window_edge(&self, actor: ActorKey, after: GameInstant) -> Option<GameInstant> {
        self.inner.next_window_edge(actor, after)
    }

    fn on_window_edge(
        &self,
        actor: ActorKey,
        at: GameTime,
        pos: &Location,
        stack: &mut DirectiveStack,
        policy: &dyn StackPolicy,
        events: &mut Vec<DirectiveDone>,
    ) {
        self.inner.on_window_edge(actor, at, pos, stack, policy, events);
    }
}

// --- Helpers ----------------------------------------------------------------------------------

/// One [`step_logical`] call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LogicalStepStats {
    /// States stored.
    pub states: usize,
    /// States stepped (due ones with a stack).
    pub stepped: usize,
    /// Events the cores stepped through ([`LogicalState::step`]'s count).
    pub events: usize,
}

/// Steps every due state to `now`: new ones (serving nothing yet) and those whose `until <=
/// now`; actors that follow nobody first, then followers (so a leader's position is this
/// tick's), each group in key order. An actor without a stack is skipped (it stays due).
/// `ctx.env` serves routes and bodies; other stored actors' positions come from the store.
pub fn step_logical(
    store: &mut AiLogical,
    directives: &mut AiDirectives,
    now: GameInstant,
    ctx: &LogicalCtx<'_>,
    events: &mut Vec<DirectiveDone>,
) -> LogicalStepStats {
    let AiLogical { states, due, scratch, edges, .. } = store;
    let mut out = LogicalStepStats { states: states.len(), ..LogicalStepStats::default() };
    scratch.clear();
    edges.clear();
    while let Some(&(at, key)) = due.first() {
        if at > now {
            break;
        }
        due.pop_first();
        scratch.push(key);
    }
    scratch.sort_unstable_by_key(|k| (follows(states, directives, ctx, *k), *k));

    for &key in scratch.iter() {
        let Some(slot) = states.get_mut(&key) else { continue };
        let Some(stack) = directives.get_mut(key) else {
            if let Some(d) = slot.due {
                due.insert((d, key));
            }
            continue;
        };
        let Some(mut state) = slot.state.take() else { continue };
        let n = {
            let env = StoreEnv::new(ctx.env, states, ctx.time_scale);
            state.step(stack, now, &LogicalCtx { env: &env, ..*ctx }, events)
        };
        out.stepped += 1;
        out.events += n;
        edges.push(key);
        let next = state.until;
        if let Some(slot) = states.get_mut(&key) {
            slot.state = Some(state);
            slot.due = next;
        }
        if let Some(d) = next {
            due.insert((d, key));
        }
    }
    scratch.clear();
    out
}

/// A time skip over the whole store (`MA7b`; rest, wait, travel): every stored state with a stack
/// steps to `span.1` ([`LogicalState::step`], every event in order) and then goes through the
/// adapter's `rules` ([`FastForwardRules::after_fast_forward`]), as [`sf_ai::fast_forward`] does
/// for one actor; leaders before followers, each group in key order, whatever the due index says
/// (a state not due still crosses the span). The due index is rebuilt; a state without a stack
/// keeps its due instant. `events` gets every directive end of the span.
pub fn fast_forward_logical(
    store: &mut AiLogical,
    directives: &mut AiDirectives,
    span: (GameInstant, GameInstant),
    ctx: &LogicalCtx<'_>,
    rules: &dyn FastForwardRules,
    events: &mut Vec<DirectiveDone>,
) -> LogicalStepStats {
    let AiLogical { states, due, scratch, edges, .. } = store;
    let mut out = LogicalStepStats { states: states.len(), ..LogicalStepStats::default() };
    scratch.clear();
    edges.clear();
    scratch.extend(states.keys().copied());
    scratch.sort_unstable_by_key(|k| (follows(states, directives, ctx, *k), *k));
    for &key in scratch.iter() {
        let Some(stack) = directives.get_mut(key) else { continue };
        let Some(mut state) = states.get_mut(&key).and_then(|s| s.state.take()) else { continue };
        let n = {
            let env = StoreEnv::new(ctx.env, states, ctx.time_scale);
            let ctx = LogicalCtx { env: &env, ..*ctx };
            let n = state.step(stack, span.1, &ctx, events);
            rules.after_fast_forward(&mut state, stack, span, &ctx, events);
            n
        };
        out.stepped += 1;
        out.events += n;
        edges.push(key);
        if let Some(slot) = states.get_mut(&key) {
            slot.due = state.until;
            slot.state = Some(state);
        }
    }
    scratch.clear();
    due.clear();
    due.extend(states.iter().filter_map(|(k, s)| s.due.map(|d| (d, *k))));
    out
}

/// Whether `key` steps as a follower: it follows someone, or the directive its next step takes
/// up (served, not yet served by the state: a new state, a changed stack) transitions to
/// `Follow`.
fn follows(states: &BTreeMap<ActorKey, Slot>, directives: &AiDirectives, ctx: &LogicalCtx<'_>, key: ActorKey) -> bool {
    let Some(state) = states.get(&key).and_then(|s| s.state.as_ref()) else { return false };
    match directives.get(key).and_then(DirectiveStack::serving) {
        Some(d) if Some(d.id) != state.directive => matches!(
            ctx.transitions.transition(&TransitionInput { actor: key, kind: &d.spec.kind, pos: &state.pos, env: ctx.env }),
            Transition::Follow(_)
        ),
        _ => state.follow.is_some(),
    }
}

/// A body already standing on its state's spot (same worldspace, within its body radius): placed
/// there with no view test, since nothing moves and nothing pops in.
fn on_body(
    actor: ActorKey,
    state: &LogicalState,
    now: GameInstant,
    time_scale: f64,
    env: &dyn LogicalEnv,
    world: &dyn PromoteEnv,
    body: Location,
) -> Option<Placement> {
    let spot = state.position_at(actor, now, env, time_scale);
    let radius = f64::from(world.body_radius_m(actor));
    if spot.worldspace != body.worldspace || spot.pos.delta(body.pos).length() > radius {
        return None;
    }
    let activity = match state.activity {
        Some(ActivityRef::Use(id)) if !world.claim(actor, id) => Some(ActivityRef::Wait),
        other => other,
    };
    Some(Placement { at: body, progress_m: state.progress_at(now, time_scale), activity, entered_from: EnteredFrom::Spot })
}

/// Runs one tick of the promotion queue: for each try, a body on its state's spot is placed there
/// ([`EnteredFrom::Spot`], no view test), else [`resolve_promotion`] decides. Placed actors leave
/// the store; the caller moves their bodies, and [`AiLogicalSystems::Cleanup`] gives them their
/// allocated tier. `env` serves routes and bodies (stored actors read through the store);
/// `body_at` is where an actor's spawned body stands (`None`: no body).
#[expect(clippy::too_many_arguments, reason = "the queue's tick inputs plus the host's three seams")]
pub fn promote_logical(
    queue: &mut PromoteQueue,
    store: &mut AiLogical,
    tick: u64,
    tick_s: f32,
    config: &PromoteConfig,
    now: GameInstant,
    time_scale: f64,
    env: &dyn LogicalEnv,
    world: &dyn PromoteEnv,
    body_at: &dyn Fn(ActorKey) -> Option<Location>,
) -> PromoteTick {
    let out = {
        let store_env = StoreEnv::new(env, &store.states, time_scale);
        let states = &store.states;
        queue.run(tick, tick_s, config, |req| {
            let Some(state) = states.get(&req.actor).and_then(|s| s.state.as_ref()) else { return Resolve::Wait };
            if let Some(p) =
                body_at(req.actor).and_then(|body| on_body(req.actor, state, now, time_scale, &store_env, world, body))
            {
                return Resolve::Place(p);
            }
            resolve_promotion(req.actor, state, now, time_scale, &store_env, world, config)
        })
    };
    for (key, ..) in &out.placed {
        store.remove(*key);
    }
    out
}

/// Inserts `key`'s tier-0 state at its body's spot ([`AiLogical::demote`]) and marks the body
/// ([`AiLogicalBody`]): the game calls it when the allocator gives a body tier 0. Returns whether
/// the state was new.
pub fn demote_body(
    commands: &mut Commands,
    store: &mut AiLogical,
    entity: Entity,
    key: ActorKey,
    body: Location,
    now: GameInstant,
) -> bool {
    commands.entity(entity).insert(AiLogicalBody);
    store.demote(key, body, now)
}

// --- Components and resources -----------------------------------------------------------------

/// Clock skips (rest, wait, travel) not yet fast-forwarded (`MA7b`): the host that calls
/// `GameClock::skip` records the span here, the game's tier-0 systems take it on the next fixed
/// tick. Skips recorded before that tick merge into one span (earliest start, latest end). A
/// resource, not a message: a frame may run no fixed tick.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AiTimeSkips {
    pending: Option<(GameInstant, GameInstant)>,
}

impl AiTimeSkips {
    /// The clock went from `from` to `to` at once (nothing when `to <= from`).
    pub fn record(&mut self, from: GameInstant, to: GameInstant) {
        if to <= from {
            return;
        }
        self.pending = Some(self.pending.map_or((from, to), |(a, b)| (a.min(from), b.max(to))));
    }

    /// The span waiting for the next tick.
    pub fn pending(&self) -> Option<(GameInstant, GameInstant)> {
        self.pending
    }

    /// Takes the span (the tick fast-forwarding it).
    pub fn take(&mut self) -> Option<(GameInstant, GameInstant)> {
        self.pending.take()
    }
}

/// On an [`AiActor`] body whose key is in [`AiLogical`]: tier 0 in fact, the game's walker stands
/// down. Added by [`demote_body`], removed in [`AiLogicalSystems::Cleanup`] once the key left the
/// store.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AiLogicalBody;

/// When a body's marker or key came, counted: with the store's own count, whether the held bodies must be looked at again.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub(crate) struct HeldBodies(u64);

impl HeldBodies {
    /// What the bodies' places in the store depend on; the same twice = nobody entered or left it.
    fn seen(self, store: &AiLogical) -> (u64, u64) {
        (self.0, store.revision)
    }
}

fn body_marked(_: On<Insert<AiLogicalBody>>, mut held: ResMut<HeldBodies>) {
    held.0 += 1;
}

fn body_keyed(_: On<Insert<AiActor>>, mut held: ResMut<HeldBodies>) {
    held.0 += 1;
}

/// The promotion queue ([`PromoteQueue`]) and the hold's request buffer, reused every tick.
#[derive(Resource, Debug, Default)]
pub struct AiPromoteQueue {
    queue: PromoteQueue,
    requests: Vec<PromoteRequest>,
    timings: bool,
}

impl Deref for AiPromoteQueue {
    type Target = PromoteQueue;

    fn deref(&self) -> &PromoteQueue {
        &self.queue
    }
}

impl DerefMut for AiPromoteQueue {
    fn deref_mut(&mut self) -> &mut PromoteQueue {
        &mut self.queue
    }
}

/// This tick's tier-0 counts, for `ai.stats`.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct AiLogicalStats {
    /// States stored.
    pub states: usize,
    /// States stepped and core events this tick.
    pub stepped: usize,
    pub events: usize,
    /// Promotion queue entries after the tick, those waiting on a retry, tries, placements.
    pub queued: usize,
    pub waiting: usize,
    pub tried: u32,
    pub placed: usize,
    /// Whether the held bodies were looked at this tick (at rest they are not).
    pub walked: bool,
    /// Microseconds of the promote call (`None` with timings off).
    pub promote_us: Option<f32>,
}

/// Bodies a game's shell spawned for stored actors without one, straight into loaded cells, and
/// the moves of those actors' kept placements between cells, since start (`ai.stats` prints them
/// when the resource exists; the game inserts and writes it, `AI10c3c2b2`).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AiBodilessStats {
    /// Bodies spawned into loaded cells.
    pub spawned: u32,
    /// Kept placements moved into another cell.
    pub moved: u32,
}

/// Fixed-tick tier-0 sets, chained after [`AiAllocSystems::Allocate`] and before
/// [`AiPerceptionSystems::Sight`] and `ControllerSystems::Drive`.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AiLogicalSystems {
    /// Held bodies read tier 0; the allocator's grants become promotion requests.
    Hold,
    /// The game's system calling [`AiTierZero::step`].
    Step,
    /// The game's system calling [`AiTierZero::promote`] and moving the placed bodies.
    Promote,
    /// Bodies whose key left the store get their allocated tier back.
    Cleanup,
}

/// The tier-0 shell: [`AiLogical`], [`AiPromoteQueue`], [`AiPromoteSettings`] (bound to
/// [`PROMOTE_TUNABLES`]), [`AiLogicalStats`], the sets and the hold and cleanup systems.
/// [`crate::AiPlugin`] adds it.
#[derive(Clone, Copy, Debug)]
pub struct AiLogicalPlugin {
    /// Whether [`AiLogicalStats::promote_us`] is measured.
    pub timings: bool,
}

impl Default for AiLogicalPlugin {
    fn default() -> Self {
        // tunables: const (switch the host passes, like AiPlugin::timings)
        Self { timings: true }
    }
}

impl Plugin for AiLogicalPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AiLogical>()
            .init_resource::<AiTimeSkips>()
            .init_resource::<AiDirectives>()
            .init_resource::<AiLogicalStats>()
            .init_resource::<AiPromoteSettings>()
            .init_resource::<HeldBodies>()
            .add_observer(body_marked)
            .add_observer(body_keyed)
            .insert_resource(AiPromoteQueue { timings: self.timings, ..AiPromoteQueue::default() })
            .configure_sets(
                FixedUpdate,
                (AiLogicalSystems::Hold, AiLogicalSystems::Step, AiLogicalSystems::Promote, AiLogicalSystems::Cleanup)
                    .chain()
                    .in_set(crate::AiThinkSystems)
                    .after(AiAllocSystems::Allocate)
                    .before(AiPerceptionSystems::Sight)
                    .before(ControllerSystems::Drive),
            )
            .add_systems(
                FixedUpdate,
                (hold_logical.in_set(AiLogicalSystems::Hold), release_bodies.in_set(AiLogicalSystems::Cleanup).run_if(bodies_moved)),
            );
        add_promote_tunables(app);
        crate::schedule::add(app);
        crate::ambient::add(app);
    }
}

/// Which actor runs which schedule, and the calendar the rules were resolved against
/// (ai-schedules.md "Tiers and fast-forward", `AI11c`). The game inserts it (its adapter's
/// [`ScheduleRules`]); absent, nobody is scheduled. Replacing it is a rules change.
#[derive(Resource)]
pub struct AiSchedules {
    rules: Box<dyn ScheduleRules>,
    cal: CalendarView,
}

impl AiSchedules {
    pub fn new(rules: impl ScheduleRules + 'static, cal: CalendarView) -> Self {
        Self { rules: Box::new(rules), cal }
    }

    pub fn rules(&self) -> &dyn ScheduleRules {
        self.rules.as_ref()
    }

    pub fn calendar(&self) -> &CalendarView {
        &self.cal
    }

    /// `inner` with the schedule edges as tier-0 events ([`ScheduledEnv`]).
    pub fn env<'a>(&'a self, inner: &'a dyn LogicalEnv) -> ScheduledEnv<'a> {
        ScheduledEnv { inner, rules: self.rules.as_ref(), cal: &self.cal }
    }
}

/// What the game's Step and Promote systems take: the store, the stacks, the queue and its
/// settings, and the stats they fill. Step and fast-forward run through [`AiSchedules`] when it
/// exists, so the game's env needs no schedule code.
#[derive(SystemParam)]
pub struct AiTierZero<'w> {
    store: ResMut<'w, AiLogical>,
    directives: ResMut<'w, AiDirectives>,
    queue: ResMut<'w, AiPromoteQueue>,
    settings: Res<'w, AiPromoteSettings>,
    stats: ResMut<'w, AiLogicalStats>,
    alloc: Option<Res<'w, AiAllocStats>>,
    fixed: Option<Res<'w, Time<Fixed>>>,
    schedules: Option<Res<'w, AiSchedules>>,
    ambient: Option<Res<'w, AiAmbient>>,
    ambient_settings: Option<Res<'w, AiAmbientSettings>>,
}

impl AiTierZero<'_> {
    pub fn store(&self) -> &AiLogical {
        &self.store
    }

    pub fn store_mut(&mut self) -> &mut AiLogical {
        &mut self.store
    }

    /// The store and the stacks together: a host that edits tier-0 stacks outside the step
    /// (`AI27e`: a lamp that left the index) finishes the directive, then wakes the actor.
    pub fn parts_mut(&mut self) -> (&mut AiLogical, &mut AiDirectives) {
        (&mut self.store, &mut self.directives)
    }

    /// [`step_logical`] over the store and [`AiDirectives`] (through [`AiSchedules`] when it
    /// exists), counted into [`AiLogicalStats`].
    pub fn step(&mut self, now: GameInstant, ctx: &LogicalCtx<'_>, events: &mut Vec<DirectiveDone>) -> LogicalStepStats {
        let scheduled = self.schedules.as_deref().map(|s| s.env(ctx.env));
        let ctx = scheduled.as_ref().map_or(*ctx, |env| LogicalCtx { env, ..*ctx });
        let s = step_logical(&mut self.store, &mut self.directives, now, &ctx, events);
        self.stats.states = s.states;
        self.stats.stepped += s.stepped;
        self.stats.events += s.events;
        s
    }

    /// [`AiTierZero::step`] with the free-time edges too (`AI27c`): with [`AiAmbient`] inserted,
    /// the env (through [`AiSchedules`] when it exists) is wrapped in its [`sf_ai::AmbientEnv`], so
    /// a lamplighter's dusk and dawn and a shelterer's leave minute are tier-0 events. `seams`:
    /// the game's lamps and shelters (tier 0 casts no rays: [`TierZeroShelter`]).
    pub fn step_ambient(
        &mut self,
        now: GameInstant,
        ctx: &LogicalCtx<'_>,
        seams: AmbientSeams<'_>,
        events: &mut Vec<DirectiveDone>,
    ) -> LogicalStepStats {
        let scheduled = self.schedules.as_deref().map(|s| s.env(ctx.env));
        let inner: &dyn LogicalEnv = scheduled.as_ref().map_or(ctx.env, |e| e);
        let cfg = self.ambient_settings.as_deref().map_or_else(|| AiAmbientSettings::default().free, |s| s.free);
        let shelter = TierZeroShelter(seams.shelter);
        let ambient = self.ambient.as_deref().map(|a| a.env(inner, a.free(&shelter, seams.lamps, cfg)));
        let ctx = LogicalCtx { env: ambient.as_ref().map_or(inner, |e| e), ..*ctx };
        let s = step_logical(&mut self.store, &mut self.directives, now, &ctx, events);
        self.stats.states = s.states;
        self.stats.stepped += s.stepped;
        self.stats.events += s.events;
        s
    }

    /// [`AiTierZero::fast_forward`] with the free-time edges too (as [`AiTierZero::step_ambient`]):
    /// a skip over dusk pushes the same rounds as playing it. Weather is not stepped: the host
    /// reads it after the skip and the edge system applies it.
    pub fn fast_forward_ambient(
        &mut self,
        span: (GameInstant, GameInstant),
        ctx: &LogicalCtx<'_>,
        seams: AmbientSeams<'_>,
        rules: &dyn FastForwardRules,
        events: &mut Vec<DirectiveDone>,
    ) -> LogicalStepStats {
        let scheduled = self.schedules.as_deref().map(|s| s.env(ctx.env));
        let inner: &dyn LogicalEnv = scheduled.as_ref().map_or(ctx.env, |e| e);
        let cfg = self.ambient_settings.as_deref().map_or_else(|| AiAmbientSettings::default().free, |s| s.free);
        let shelter = TierZeroShelter(seams.shelter);
        let ambient = self.ambient.as_deref().map(|a| a.env(inner, a.free(&shelter, seams.lamps, cfg)));
        let ctx = LogicalCtx { env: ambient.as_ref().map_or(inner, |e| e), ..*ctx };
        let s = fast_forward_logical(&mut self.store, &mut self.directives, span, &ctx, rules, events);
        self.stats.states = s.states;
        self.stats.stepped += s.stepped;
        self.stats.events += s.events;
        s
    }

    /// [`fast_forward_logical`] over the store and [`AiDirectives`] (through [`AiSchedules`] when
    /// it exists), counted into [`AiLogicalStats`].
    pub fn fast_forward(
        &mut self,
        span: (GameInstant, GameInstant),
        ctx: &LogicalCtx<'_>,
        rules: &dyn FastForwardRules,
        events: &mut Vec<DirectiveDone>,
    ) -> LogicalStepStats {
        let scheduled = self.schedules.as_deref().map(|s| s.env(ctx.env));
        let ctx = scheduled.as_ref().map_or(*ctx, |env| LogicalCtx { env, ..*ctx });
        let s = fast_forward_logical(&mut self.store, &mut self.directives, span, &ctx, rules, events);
        self.stats.states = s.states;
        self.stats.stepped += s.stepped;
        self.stats.events += s.events;
        s
    }

    /// [`AiTierZero::promote`] on the tick after a time skip, the screen dark: every queued
    /// entry is tried this tick (pending retries cleared, no per-tick cap). The game passes a
    /// `world` that sees nothing, so each one is placed where its state stands.
    pub fn promote_dark(
        &mut self,
        now: GameInstant,
        time_scale: f64,
        env: &dyn LogicalEnv,
        world: &dyn PromoteEnv,
        body_at: &dyn Fn(ActorKey) -> Option<Location>,
    ) -> PromoteTick {
        self.queue.queue.retry_all();
        let all = u32::try_from(self.queue.queue.len()).unwrap_or(u32::MAX).max(1);
        let config = PromoteConfig { per_tick: all, ..self.settings.config };
        self.promote_with(now, time_scale, env, world, body_at, &config)
    }

    /// [`promote_logical`] on the allocator's tick with [`AiPromoteSettings`], counted (and timed
    /// with timings on) into [`AiLogicalStats`].
    pub fn promote(
        &mut self,
        now: GameInstant,
        time_scale: f64,
        env: &dyn LogicalEnv,
        world: &dyn PromoteEnv,
        body_at: &dyn Fn(ActorKey) -> Option<Location>,
    ) -> PromoteTick {
        let config = self.settings.config;
        self.promote_with(now, time_scale, env, world, body_at, &config)
    }

    fn promote_with(
        &mut self,
        now: GameInstant,
        time_scale: f64,
        env: &dyn LogicalEnv,
        world: &dyn PromoteEnv,
        body_at: &dyn Fn(ActorKey) -> Option<Location>,
        config: &PromoteConfig,
    ) -> PromoteTick {
        let tick = self.alloc.as_deref().map_or(0, |a| a.tick);
        let tick_s = tick_seconds(self.fixed.as_deref());
        let AiPromoteQueue { queue, timings, .. } = &mut *self.queue;
        let started = (*timings).then(Instant::now);
        let out = promote_logical(queue, &mut self.store, tick, tick_s, config, now, time_scale, env, world, body_at);
        let s = &mut *self.stats;
        s.promote_us = started.map(|t| t.elapsed().as_secs_f32() * MICROS_PER_S);
        s.states = self.store.len();
        s.tried += out.tried;
        s.placed += out.placed.len();
        s.waiting = out.waiting;
        s.queued = out.queued;
        out
    }
}

// --- Systems ----------------------------------------------------------------------------------

// tunables: const (maths: seconds to microseconds)
const MICROS_PER_S: f32 = 1e6;

/// A held body's tier.
// tunables: const (state: tier 0 has no decide cadence)
const HELD: AiTier = AiTier { tier: Tier::Logical, first_decide_tick: None };

fn tick_seconds(fixed: Option<&Time<Fixed>>) -> f32 {
    fixed.map_or(Time::<Fixed>::default().timestep(), Time::<Fixed>::timestep).as_secs_f32()
}

#[allow(clippy::needless_pass_by_value, clippy::type_complexity)]
pub(crate) fn hold_logical(
    alloc: Option<Res<AllocState>>,
    (store, held): (Res<AiLogical>, Res<HeldBodies>),
    mut queue: ResMut<AiPromoteQueue>,
    mut stats: ResMut<AiLogicalStats>,
    mut bodies: Query<(Entity, &AiActor, Option<&mut AiTier>), With<AiLogicalBody>>,
    mut commands: Commands,
    mut last: Local<Option<(u64, u64)>>,
) {
    let AiPromoteQueue { queue, requests, .. } = &mut *queue;
    *stats = AiLogicalStats { states: store.len(), queued: queue.len(), ..AiLogicalStats::default() };
    // The bodies are walked only when one came or went, a grant moved, or one waits to be placed (its distance is read
    // each tick).
    let seen = Some(held.seen(&store));
    let same = std::mem::replace(&mut *last, seen) == seen;
    if same && requests.is_empty() && queue.is_empty() && !alloc.as_ref().is_some_and(|a| a.moved()) {
        return;
    }
    stats.walked = true;
    requests.clear();
    for (entity, actor, tier) in &mut bodies {
        let key = actor.0;
        if !store.contains(key) {
            continue;
        }
        match tier {
            Some(mut t) => {
                t.set_if_neq(HELD);
            }
            None => {
                commands.entity(entity).insert(HELD);
            }
        }
        let Some(alloc) = alloc.as_deref() else { continue };
        let to = alloc.allocated(key);
        if to == Tier::Logical {
            continue;
        }
        let (nearest_player_m, pin) = alloc.input(key).map_or((f32::INFINITY, None), |i| (i.nearest_player_m, i.pin));
        requests.push(PromoteRequest { actor: key, to, nearest_player_m, pin });
    }
    queue.sync(requests);
    stats.queued = queue.len();
}

/// Somebody entered or left the store, or a body its marker, since the last tick.
fn bodies_moved(store: Res<AiLogical>, held: Res<HeldBodies>, mut last: Local<Option<(u64, u64)>>) -> bool {
    let seen = Some(held.seen(&store));
    std::mem::replace(&mut *last, seen) != seen
}

#[allow(clippy::needless_pass_by_value, clippy::type_complexity)]
pub(crate) fn release_bodies(
    alloc: (Option<Res<AllocState>>, Option<Res<AiAllocSettings>>, Option<Res<AiAllocStats>>),
    fixed: Option<Res<Time<Fixed>>>,
    store: Res<AiLogical>,
    mut bodies: Query<(Entity, &AiActor, Option<&mut AiTier>), With<AiLogicalBody>>,
    mut commands: Commands,
) {
    let tick_s = tick_seconds(fixed.as_deref());
    for (entity, actor, tier) in &mut bodies {
        let key = actor.0;
        if store.contains(key) {
            continue;
        }
        commands.entity(entity).remove::<AiLogicalBody>();
        let (Some(granted_by), Some(settings), Some(clock)) = (alloc.0.as_deref(), alloc.1.as_deref(), alloc.2.as_deref()) else {
            // No allocator: the hold's tier 0 goes, the actor is untiered again.
            commands.entity(entity).remove::<AiTier>();
            continue;
        };
        let to = granted_by.allocated(key);
        let first_decide_tick = settings.config.decide_period_ticks(to, tick_s).map(|p| first_decide_after(key, clock.tick, p));
        let granted = AiTier { tier: to, first_decide_tick };
        match tier {
            Some(mut t) => {
                t.set_if_neq(granted);
            }
            None => {
                commands.entity(entity).insert(granted);
            }
        }
    }
}
