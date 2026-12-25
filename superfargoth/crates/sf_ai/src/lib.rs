//! NPC AI core, Bevy-free (`docs/specs/ai.md`). Layers, built slice by slice: directives →
//! utility drives → one shared HTN method library → executors; host-only, on the fixed tick.
//!
//! Built so far:
//! - AI1 (debugger first): [`ids`], the load-time indices every layer names, and [`trace`], the
//!   per-actor decision trace ([`Trace`], [`TraceStore`], JSON dumps, [`format_trace`]).
//! - AI2 (HTN core): [`state`], the typed world state ([`StateKeys`], [`WorldState`]), and
//!   [`htn`], the record-built method [`Library`] and its planner ([`decompose`], [`resume`],
//!   [`replan`] with MTR comparison), every rejected method traced. `AI2b`: full chronological
//!   backtracking, bounded by [`SEARCH_TRIES`].
//! - AI4 (directives): [`directive`], the per-actor [`DirectiveStack`] of content orders, the
//!   adapter's [`StackPolicy`] seam with the modern default [`ModernPolicy`], and the
//!   [`DirectiveDone`] completion events, all on one logical clock.
//! - AI5 (saves): [`save`], the `sf/ai` section's shape ([`AiSave`]: per actor, its
//!   [`SavedStack`]), key and version, and the checks a loaded section must pass.
//! - AI7 (drives): [`drive`], IAUS utility arbitration: record-built [`Drives`] (considerations
//!   with response [`Curve`]s over an adapter [`Inputs`] vocabulary), the pure [`arbitrate`]
//!   (momentum, minimum commit, the `Directive` floor, ties by record id), [`serving_for`] onto
//!   AI4's [`Serving`], and the save-ready [`ArbiterState`].
//! - `AI8a` (awareness core): [`perception`], the per-actor [`AwarenessMeter`] ([`Awareness`]
//!   entries, five [`AwarenessBand`]s with hysteresis, decay and the Alerted hold, the
//!   [`Distraction`] slot, asleep and groggy), fed [`Stimulus`] inputs, and the HUD's
//!   [`player_detection`].
//! - `AI8e` (shared knowledge): a shout's [`Notify`] queued per hearer as a [`PendingNotify`] and
//!   delivered after travel and reaction time, at most to Searching ([`NotifyDelivered`]).
//! - `AI8g` (perception profile): [`profile`], the per-individual [`PerceptionProfile`], its
//!   timed and condition [`PerceptionStates`], and [`resolve`] into the cached [`EffectivePerception`].
//! - `AI8b1` (sight maths): [`sight`], the per-check [`sight_gain`], [`apply_darkness`], the
//!   staggered [`SightTimer`], the shared [`RayQueue`] behind the caller's [`LineOfSight`], and the
//!   [`SightCache`].
//! - `AI8f1` (search core): [`search`], the seeded widening [`SearchState`] at the last known
//!   position, its [`SearchGoal`]s for the move executors, and [`OP_SEARCH`].
//! - `AI8h1` (band reactions core): [`react`], the Curious / Suspicious [`ReactState`] (double
//!   take, held goal, spent placement) and its [`ReactGoal`]s for the move executors.
//! - `AI9a` (tier allocator core): [`alloc`], the [`Allocator`] of tiers 2/1/0 under the fixed
//!   [`CpuTier`] caps (pins, visibility, nearest-player distance, hysteresis, staggered first decide).
//! - `AI10a` (tier-0 core): [`logical`], the event-stepped [`LogicalState`] (route, progress,
//!   activity, until) every logical actor runs, the per-kind [`LogicalTransitions`] (custom kinds
//!   registered, [`LogicalTransitions::validate`] at load), the [`LogicalEnv`] seam and
//!   [`fast_forward`] with the adapter's [`FastForwardRules`].
//! - `AI10b` (promotion core): [`promote`], the nearest-first [`PromoteQueue`] under a fixed count
//!   per tick, [`resolve_promotion`] (unseen placement: spot, back along the route, approaches) on
//!   the [`PlayerViews`] / [`PromoteEnv`] seams, and [`demote`].
//! - `AI11a` (schedules as content): [`schedule`], the `sf.ai.schedule` [`ScheduleDef`] (calendar
//!   day windows), [`resolve`](schedule::resolve) against the calendar, and the
//!   [`ResolvedSchedule`] window and edge queries. `AI11b`: the [`ScheduleRules`] seam,
//!   [`NoSchedules`] and the idempotent [`reconcile`] that pushes a window's directive pair.
//!   `AI11c`: [`ScheduledEnv`], the tier-0 edge hooks over a host [`LogicalEnv`].
//! - `AI14b` (slot use core): [`DirectiveKind::UseNear`] with its [`SlotWant`], the schedule's
//!   [`WindowAct::Use`], and [`slot_use`], the [`SlotUse`] steps (claim, approach, enter, use, exit).
//! - `AI27a` (free time): [`ambient`], the [`AmbientKeys`] (storm and rain with hysteresis, night
//!   edges as times) and the [`AmbientRules`] seam; [`DirectiveSource::Ambient`] ranked by
//!   [`DirectiveSource::modern_rank`] (above schedules).
//! - `AI15a` (combat core): [`combat`], the [`Hostilities`] an actor holds (who it fights and why,
//!   saved), the answer to being hit ([`answer_attack`]) and target choice ([`choose_target`]).
//!
//! - LF-3 (a day that does things): [`place`], kinds of place and their offers, and the choice among them; [`doing`], the
//!   directive of a `Do` window, which carries the choice and chooses again when it is over.
//! - `AI13`, `AI43` (memory core): [`memory`], who knows of which deed, how sure and from whom, and what two people tell each
//!   other when they meet; dialogue reads it through [`memory::Recall`].
//!
//! The console command `ai.trace` and BRP live in `sf_ai_bevy` (AI3): actor references and the
//! console context are the shell's.

pub mod alloc;
pub mod ambient;
pub mod callout;
pub mod combat;
pub mod concern;
pub mod concern_feed;
pub mod concern_rules;
pub mod directive;
pub mod discover;
pub mod doing;
pub mod drive;
pub mod errand;
pub mod exec;
pub mod follow;
pub mod free_time;
pub mod htn;
pub mod ids;
pub mod light;
pub mod link_cross;
pub mod logical;
pub mod memory;
pub mod moves;
pub mod notice;
pub mod perception;
pub mod place;
pub mod profile;
pub mod promote;
pub mod react;
pub mod save;
pub mod schedule;
pub mod search;
pub mod sight;
pub mod slot_use;
pub mod state;
pub mod temperament;
pub mod cover;
pub mod trace;
pub mod witness;

pub use alloc::{
    AllocConfig, AllocInput, AllocStats, Allocation, Allocator, CpuTier, Pin, Tier, TierCaps, TierChange,
    decide_due, first_decide_after,
};
pub use callout::{CALLOUT_KIND, CallOn, CalloutDef, Watch};
pub use combat::{
    COMBAT_DRIVE, CombatInputs, CombatMethod, FLEE_DRIVE, combat_method, engageable,
    AttackAnswer, CombatConfig, CombatTarget, Hostile, HostileReason, Hostilities, TargetCandidate, answer_attack,
    choose_target, target_score,
};
pub use ambient::{AmbientChange, AmbientConfig, AmbientInput, AmbientKeys, AmbientRules, NightEdges, NoAmbientRules};
pub use concern::{Concern, ConcernBoard, ConcernConfig, ConcernId, ConcernIn, ConcernObject, RaiseOutcome};
pub use concern_feed::{
    CONCERN_FEED_KIND, CONCERN_KIND_KIND, ConcernFeedDef, ConcernFeeds, ConcernKindDef, DEFAULT_CONCERNS, Feed,
    FeedRaise, apply_default_concerns, register_concern_kinds,
};
pub use concern_rules::{CONCERN_RULE_KIND, ConcernRelation, ConcernRuleDef, ConcernRules, OwnerOrStranger, RelationOf, Rung};
pub use moves::{MOVES_OF_KIND, MovesOf, register_move_kinds};
pub use cover::{
    COVER_KIND, COVER_OF_KIND, CoverAsk, CoverBook, CoverConfig, CoverDef, CoverDesk, CoverOfDef, CoverPhase, CoverRun, CoverSearch, CoverSeen,
    CoverStyleId, CoverStyles, CoverPlace, CoverWorld, Searched,
};
pub use temperament::{RungSwap, TEMPERAMENT_KIND, TEMPERAMENT_OF_KIND, TemperamentDef, TemperamentId, TemperamentOfDef, Temperaments};
pub use discover::{DiscoverConfig, concern_ray, concern_seen, room_pass, schedule_edge, sight_checks};
pub use free_time::{
    AmbientEnv, FreeTime, FreeTimeConfig, FreeTimePick, LampEnv, Shelter, ShelterEnv, ShelterKind, end_round, end_shelter,
    dawn_round_order, find_shelter, is_round, is_shelter, lamp_act, LampAct, leave_at, round_order,
};
pub use directive::{
    Directive, DirectiveDone, DirectiveEnd, DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, DirectiveStatus,
    Limit, MAX_REACTIONS, ModernPolicy, SavedStack, Serving, SlotWant, StackEdit, StackError, StackPolicy, format_directives,
};
pub use doing::{DoNear, DoReport, DoSays, DoStep, DoStop, Doing, doing_of, step_do};
pub use drive::{
    ArbiterState, Arbitration, CONSIDERATION_KIND, Consideration, ConsiderationDef, Curve, DRIVE_KIND, Drive, DriveDef,
    DriveLoadError, DriveLoadReport, Drives, Inputs, SavedArbiter, Scored, arbitrate, register_drive_kinds, serving_for,
};
pub use exec::{
    ExecConfig, ExecContext, ExecGait, ExecOutput, FaceTarget, LinkCross, LinkInput, MoveAction, MoveOperatorIds,
    NavCommand, NavMoveState, OP_FACE, OP_MOVE_TO, OP_TRAVERSE, OP_WAIT, OperatorBindings, OperatorExec, OperatorKind,
    OperatorResolver, PlanRunner, leg_operators, register_move_operators, wrap_angle, yaw_toward,
};
pub use htn::{
    Decomposition, LoadError, LoadReport, Library, METHOD_KIND, MethodDef, NoPlan, Operators, Replan, Resume,
    SEARCH_DEPTH, SEARCH_TRIES, SubtaskDef, TASK_KIND, TaskDef, decompose, mtr_better, register_kinds, replan, resume,
};
pub use ids::{ConsiderationId, DirectiveId, DriveId, InputId, MethodId, NoiseKindId, OperatorId, StatId, TaskId, ConcernKindId};
pub use light::{
    LightConfig, LightSource, MAX_LIGHT_RAYS, Stance, VISIBILITY_MODIFIERS_CAPACITY, VisibilityFactors, is_dark,
    light_exposure, source_contribution,
};
pub use logical::{
    ActivityRef, Arrival, CustomTransition, FastForwardRules, LogicalCtx, LogicalEnv, LogicalState, LogicalTransitions,
    ModernFastForward, RouteRef, Transition, TransitionInput, UnregisteredKind, fast_forward,
};
pub use perception::{
    Awareness, AwarenessBand, AwarenessConfig, AwarenessMeter, Distraction, HeardNoise, LastSeen, Notify,
    Exposure, NotifyDelivered, PendingNotify, PerceptClock, PerceptTarget, PlayerDetection, Stimulus, StimulusOutcome,
    player_detection,
};
pub use place::{
    Area, Areas, Choice, Crowd, GroupSwitches, Here, No, OFFER_GROUP_KIND, Offer, OfferData, OfferGroupData, OfferWorld, PLACE_KIND,
    PlaceIssue, PlaceKindData, PlaceKinds, Rest, Surveyed, Want, choose, survey,
};
pub use profile::{
    EffectivePerception, OutOfRange, PERCEPTION_PROFILE_KIND, PERCEPTION_STATE_KIND, PERCEPTION_STATES_CAPACITY,
    PerceptionField, PerceptionProfile, PerceptionRangeError, PerceptionState, PerceptionStates, PushOutcome,
    SearchConfig, SearchParams, SightConfig, SightParams, StateEntry, register_perception_kinds, resolve,
};
pub use promote::{
    EnteredFrom, Placement, PlayerViews, PromoteConfig, PromoteEnv, PromoteQueue, PromoteRequest, PromoteTick, Resolve,
    demote, resolve_promotion,
};
pub use react::{ReactConfig, ReactGoal, ReactInput, ReactState, investigate_point};
pub use save::{AI_SECTION, AI_VERSION, ActorSave, AiParts, AiSave, AiSaveError, SavedLogical};
pub use schedule::{
    DayMinute, NoSchedules, PlaceRef, Reconciled, ResolvedSchedule, ResolvedWindow, SCHEDULE_KIND, ScheduleDef,
    ScheduleError, ScheduleRules, ScheduledEnv, WindowAct, WindowDef, WindowSpan, reconcile, register_schedule_kinds,
    stagger_minutes,
};
pub use search::{
    OP_SEARCH, SearchGoal, SearchParamError, SearchPatternConfig, SearchState, register_search_operator, search_seed,
};
pub use sight::{
    LineOfSight, LosOutcome, LosRay, PARTIAL_POINTS, RayKind, RayQueue, RayQueueFull, RayRequest, RayResult, RaySubject,
    RayTickStats, SightBudget, SightCache, SightCheck, SightPoint, SightTimer, actor_hash, apply_darkness, due, seconds_to_ticks, sight_gain,
    sight_rate, stagger_phase,
};
pub use slot_use::{
    BodyEvent, ClaimAnswer, ClaimAsk, PickKind, SlotFail, SlotGoal, SlotInput, SlotOutputs, SlotPhase, SlotPick, SlotStop, SlotUse,
};
pub use sf_ids::ActorKey;
pub use sf_rpg::GameTime;
pub use state::{BitKey, IntKey, KeyKind, KeySet, RefKey, StateKey, StateKeyError, StateKeys, Target, WorldState};
pub use trace::{
    Admit, ConsiderationScore, DEFAULT_TRACE_CAP, DriveReason, DriveScore, MethodChoice, OperatorState, OperatorStatus, PathFailure,
    PathState, Plan, PlanOutcome, PlanStep, RejectReason, Rejection, TRACE_LEN, Trace, TraceEntry, TraceNames,
    TraceStore, Trigger, format_trace, format_trace_with,
};
pub use notice::{
    DEFAULT_DRIVES, DIRECTIVE_HAS_INPUT, NOTICE_DRIVE, NOTICE_RUNG_INPUT, NOTICE_SEVERITY_INPUT, NoticeAct,
    NoticeConfig, NoticeInputs, NoticeMemory, Noticed, apply_default_drives, notice, push_investigation,
};
pub use witness::{WitnessCandidate, WitnessConfig, WitnessScratch, WitnessSeen, WitnessTarget, witness_check};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_alloc;
#[cfg(test)]
mod tests_ambient;
#[cfg(test)]
mod tests_callout;
#[cfg(test)]
mod tests_combat;
#[cfg(test)]
mod tests_concern;
#[cfg(test)]
mod tests_concern_feed;
#[cfg(test)]
mod tests_concern_rules;
#[cfg(test)]
mod tests_temperament;
#[cfg(test)]
mod tests_cover;
#[cfg(test)]
mod tests_directive;
#[cfg(test)]
mod tests_discover;
#[cfg(test)]
mod tests_doing;
#[cfg(test)]
mod tests_drive;
#[cfg(test)]
mod tests_errand;
#[cfg(test)]
mod tests_follow;
#[cfg(test)]
mod tests_free_time;
#[cfg(test)]
mod tests_exec;
#[cfg(test)]
mod tests_htn;
#[cfg(test)]
mod tests_light;
#[cfg(test)]
mod tests_logical;
#[cfg(test)]
mod tests_memory;
#[cfg(test)]
mod tests_notify;
#[cfg(test)]
mod tests_notice;
#[cfg(test)]
mod tests_perception;
#[cfg(test)]
mod tests_place;
#[cfg(test)]
mod tests_profile;
#[cfg(test)]
mod tests_promote;
#[cfg(test)]
mod tests_react;
#[cfg(test)]
mod tests_save;
#[cfg(test)]
mod tests_schedule;
#[cfg(test)]
mod tests_search;
#[cfg(test)]
mod tests_sight;
#[cfg(test)]
mod tests_slot_use;
#[cfg(test)]
mod tests_traverse;
#[cfg(test)]
mod tests_witness;
