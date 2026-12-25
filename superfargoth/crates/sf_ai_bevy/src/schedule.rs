//! Schedule window edges for actors with a body (tiers 1-2; slice `AI11d`, ai-schedules.md
//! "Tiers and fast-forward"). Tier 0 takes its edges as events of its own step
//! ([`sf_ai::ScheduledEnv`], `AI11c`); every other stack gets them here, once per fixed tick in
//! [`AiScheduleSystems::Edges`], after [`AiLogicalSystems::Promote`].
//!
//! **Three checks.** Bevy: a resource and a fixed-tick set; nothing native for routines. Crates:
//! none. Industry: Skyrim's package stack re-evaluated on schedule changes, Gothic's routine
//! switch at the window's minute (ai-schedules.md "Industry comparison").
//!
//! - **The game's system** calls [`AiScheduleTick::apply`] with its own [`StackPolicy`] and event
//!   sink (as Step calls [`crate::AiTierZero::step`]): a push may end or renew record directives,
//!   and what rides on them by id is the game's.
//! - **Per actor, a cached next edge** ([`AiScheduleEdges`]): a stack first seen gets
//!   `next_edge(now)` (edges up to `now` were the seed's, the load's or tier 0's); while the cached
//!   edge is `<= now` it [`reconcile`]s at that edge and caches the next one, so a forward jump
//!   walks every edge in order. An edge before the stack's own clock is skipped (the stack ignores
//!   the past).
//! - **Demote catch-up:** a cached actor found in the tier-0 store was demoted this tick, after
//!   which its state's edges start strictly after `now`: it is reconciled at `now`, its state woken
//!   ([`AiLogical::wake`]) and its cache entry dropped. Tier-0 actors are otherwise left to tier 0.
//! - **Rules change** ([`AiSchedules`] inserted, replaced or removed): every stack is reconciled at
//!   `now` (removed: every `Schedule` directive cancelled), tier-0 states woken, the cache rebuilt.
//! - **Clock moved back** (`GameClock::set_hour` back, a load of an earlier save): nothing is
//!   pushed and the cache is rebuilt from the new `now`; edges before each stack's clock stay
//!   skipped, so schedules resume when the clock passes the old instant.
//!
//! - **At rest** nothing is looked at: the stacks are walked only when one came, went or was replaced, somebody entered
//!   or left tier 0, the rules changed, the clock moved back, or the earliest cached edge has come.
//!
//! Nothing here is saved: the cache is derived.

use std::collections::BTreeMap;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use sf_ai::{ActorKey, DirectiveDone, DirectiveSource, DirectiveStack, GameTime, NoSchedules, ScheduleRules, StackPolicy, reconcile};
use sf_controller_bevy::ControllerSystems;
use sf_ids::GameInstant;

use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::AiDirectives;
use crate::logical::{AiLogical, AiLogicalSystems, AiSchedules};

/// `ai.schedule.offset_max_s` (AIX-1, ai-schedules.md "Stagger"): each scheduled actor's windows move by its own
/// seeded offset within this many game seconds either way ([`sf_ai::stagger_minutes`], applied by the game when it
/// builds its rules), so the shops of a town don't all open and close on the same tick.
pub const OFFSET_MAX_S: Def<f32> = def!(float "ai.schedule.offset_max_s" = 1200.0)
    .range(0.0, 3600.0)
    .unit(Unit::Seconds)
    .help("Game seconds either way by which each NPC's schedule hours move, seeded per NPC (20 game min = 40 s at 30x); 0 = everyone on the pattern's minute")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The schedule tunables (the game registers them where it builds its rules).
pub const SCHEDULE_TUNABLES: &[&dyn AnyDef] = &[&OFFSET_MAX_S];

/// [`OFFSET_MAX_S`] as whole minutes (rounded; negative and NaN read as 0).
#[must_use]
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "finite, >= 0, an hour at most")]
pub fn offset_max_min(seconds: f32) -> u32 {
    // tunables: const (maths: seconds per minute)
    const S_PER_MIN: f32 = 60.0;
    if seconds.is_finite() && seconds > 0.0 { (seconds / S_PER_MIN).round() as u32 } else { 0 }
}

/// The fixed-tick set of the game's edge system, after [`AiLogicalSystems::Promote`] and before
/// `ControllerSystems::Drive` (the game orders its directive drive after it).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AiScheduleSystems {
    /// The game's system calling [`AiScheduleTick::apply`].
    Edges,
}

/// The edge cache (module docs): each tier 1-2 stack's next window edge (`None`: none to come),
/// the last tick's `now` and whether [`AiSchedules`] existed then.
#[derive(Resource, Clone, Debug, Default)]
pub struct AiScheduleEdges {
    next: BTreeMap<ActorKey, Option<GameInstant>>,
    last: Option<GameInstant>,
    had_rules: bool,
    /// Who was stored where at the last walk (`None`: walk).
    members: Option<Members>,
    /// The earliest edge of `next`.
    soonest: Option<GameInstant>,
    walks: u64,
}

/// Who has a stack and who is tier 0, as counts of their changes: equal ones = the same actors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Members(u64, u64);

impl Members {
    pub(crate) fn of(directives: &AiDirectives, store: &AiLogical) -> Self {
        Self(directives.revision, store.revision())
    }
}

impl AiScheduleEdges {
    /// The cached next edge of `key` (`None` outside: not cached; `Some(None)`: no edge to come).
    pub fn next_of(&self, key: ActorKey) -> Option<Option<GameInstant>> {
        self.next.get(&key).copied()
    }

    /// Drops the cache: every stack gets `next_edge(now)` on the next tick.
    pub fn clear(&mut self) {
        self.next.clear();
        self.members = None;
    }

    /// How many ticks walked the stacks so far (at rest none does).
    #[must_use]
    pub fn walks(&self) -> u64 {
        self.walks
    }
}

/// What one [`apply_schedule_edges`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScheduleEdgeStats {
    /// [`reconcile`] calls (edges walked, catch-ups, rules-change passes).
    pub reconciled: usize,
    /// Window pairs pushed.
    pub pushed: usize,
    /// `Schedule` directives cancelled.
    pub cancelled: usize,
    /// Tier-0 states woken.
    pub woken: usize,
}

/// One tick of schedule edges over `directives` (module docs). `rules_changed`: [`AiSchedules`]
/// was inserted or replaced since the last call (its removal is seen from `schedules` alone).
#[allow(clippy::too_many_arguments)]
pub fn apply_schedule_edges(
    edges: &mut AiScheduleEdges,
    directives: &mut AiDirectives,
    store: &mut AiLogical,
    schedules: Option<&AiSchedules>,
    rules_changed: bool,
    now: GameInstant,
    policy: &dyn StackPolicy,
    events: &mut Vec<DirectiveDone>,
) -> ScheduleEdgeStats {
    apply_schedule_edges_noting(edges, directives, store, schedules, rules_changed, now, policy, events, &mut |_| {})
}

/// [`apply_schedule_edges`]; `note` gets each stack just before its first edit of this tick (what it served, for the
/// game's script reads), and may get one that then stays as it was.
#[allow(clippy::too_many_arguments)]
pub fn apply_schedule_edges_noting(
    edges: &mut AiScheduleEdges,
    directives: &mut AiDirectives,
    store: &mut AiLogical,
    schedules: Option<&AiSchedules>,
    rules_changed: bool,
    now: GameInstant,
    policy: &dyn StackPolicy,
    events: &mut Vec<DirectiveDone>,
    note: &mut dyn FnMut(&DirectiveStack),
) -> ScheduleEdgeStats {
    let mut out = ScheduleEdgeStats::default();
    let back = edges.last.is_some_and(|last| now < last);
    edges.last = Some(now);
    let changed = rules_changed || edges.had_rules != schedules.is_some();
    edges.had_rules = schedules.is_some();
    if back || changed {
        edges.clear();
    }
    if back {
        return out;
    }
    let members = Some(Members::of(directives, store));
    if edges.members == members && edges.soonest.is_none_or(|e| e > now) {
        return out;
    }
    edges.members = members;
    edges.soonest = None;
    edges.walks += 1;
    let minute = GameTime::from_instant(now);
    let rules: &dyn ScheduleRules = schedules.map_or(&NoSchedules, AiSchedules::rules);

    for stack in directives.iter_mut() {
        let key = stack.actor();
        let tier0 = store.contains(key);
        let caught_up = tier0 && edges.next.remove(&key).is_some();
        let mut noted = false;
        if changed || caught_up {
            if stack.clock() <= minute {
                out.reconciled += 1;
                note(stack);
                noted = true;
                if let Some(s) = schedules {
                    let r = reconcile(stack, rules.schedule_of(key), s.calendar(), now, policy, events);
                    out.pushed += usize::from(r.pushed);
                    out.cancelled += r.cancelled;
                } else {
                    // Rules removed: what `reconcile(None)` does, without a calendar.
                    stack.advance(minute, policy, events);
                    out.cancelled += stack.cancel_where(minute, policy, events, |d| d.spec.source == DirectiveSource::Schedule);
                }
            }
            if tier0 && store.wake(key) {
                out.woken += 1;
            }
        }
        let Some(s) = schedules.filter(|_| !tier0) else { continue };
        let sched = rules.schedule_of(key);
        let cal = s.calendar();
        let mut next = match edges.next.get(&key) {
            Some(n) => *n,
            None => sched.and_then(|r| r.next_edge(cal, now)),
        };
        while let Some(e) = next.filter(|e| *e <= now) {
            if GameTime::from_instant(e) >= stack.clock() {
                out.reconciled += 1;
                if !std::mem::replace(&mut noted, true) {
                    note(stack);
                }
                let r = reconcile(stack, sched, cal, e, policy, events);
                out.pushed += usize::from(r.pushed);
                out.cancelled += r.cancelled;
            }
            next = sched.and_then(|r| r.next_edge(cal, e));
        }
        edges.next.insert(key, next);
        edges.soonest = edges.soonest.into_iter().chain(next).min();
    }
    if edges.next.len() > directives.len() {
        edges.next.retain(|k, _| directives.get(*k).is_some());
    }
    out
}

/// What the game's edge system takes (module docs).
#[derive(SystemParam)]
pub struct AiScheduleTick<'w> {
    edges: ResMut<'w, AiScheduleEdges>,
    directives: ResMut<'w, AiDirectives>,
    store: ResMut<'w, AiLogical>,
    schedules: Option<Res<'w, AiSchedules>>,
}

impl AiScheduleTick<'_> {
    /// The stacks, read before [`Self::apply`] (what each serves, for the game's script reads).
    pub fn directives(&self) -> &AiDirectives {
        &self.directives
    }

    /// Whether [`AiSchedules`] exists (without it no edge pushes anything).
    pub fn has_rules(&self) -> bool {
        self.schedules.is_some()
    }

    /// [`apply_schedule_edges`] at `now` with the game's `policy`; directive ends go to `events`.
    pub fn apply(&mut self, now: GameInstant, policy: &dyn StackPolicy, events: &mut Vec<DirectiveDone>) -> ScheduleEdgeStats {
        self.apply_noting(now, policy, events, &mut |_| {})
    }

    /// [`apply_schedule_edges_noting`] at `now`.
    pub fn apply_noting(
        &mut self,
        now: GameInstant,
        policy: &dyn StackPolicy,
        events: &mut Vec<DirectiveDone>,
        note: &mut dyn FnMut(&DirectiveStack),
    ) -> ScheduleEdgeStats {
        let changed = self.schedules.as_ref().is_some_and(DetectChanges::is_changed);
        apply_schedule_edges_noting(
            &mut self.edges,
            &mut self.directives,
            &mut self.store,
            self.schedules.as_deref(),
            changed,
            now,
            policy,
            events,
            note,
        )
    }
}

/// [`AiScheduleEdges`] and the [`AiScheduleSystems::Edges`] set ([`crate::AiLogicalPlugin`]).
pub(crate) fn add(app: &mut App) {
    app.init_resource::<AiScheduleEdges>().configure_sets(
        FixedUpdate,
        AiScheduleSystems::Edges.in_set(crate::AiThinkSystems).after(AiLogicalSystems::Promote).before(ControllerSystems::Drive),
    );
}
