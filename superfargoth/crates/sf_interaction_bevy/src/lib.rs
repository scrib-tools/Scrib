//! Bevy shell for [`sf_interaction`] (`docs/specs/interaction.md` "Point index and focus", "Claims",
//! "Events", "Tunables"). Slice `IN31a`: the host's claim table and slot index on the fixed tick.
//!
//! - [`InteractionPlugin`]: each `FixedUpdate` run, in [`InteractionSystems::Apply`], advances
//!   [`InteractionTick`], then applies the tick's messages in this order:
//!   1. [`IndexChange`]s (inserts, moves, removals of placed objects; the game's cell loading sends
//!      them, IN32), sorted by placement (send order kept per placement). A removal also ends every
//!      claim on the object with its reason (`OwnerUnloaded` for a cell unload). A re-insert of an
//!      indexed object ends the holds on slots it disables or no longer has (`SlotDisabled`). A
//!      move, or a re-insert elsewhere, of a held object is measured from its anchor in
//!      [`InteractionFrames`] (where it was when its first hold was granted, so a slow drift adds
//!      up) and goes to [`Claims::owner_moved`] (`OwnerMoved` beyond the move tolerances).
//!   2. [`InvalidateClaims`], sorted by subject then reason, so send order never matters.
//!   3. [`ClaimRequest`]s as one [`Claims::apply_batch`] (the core sorts it by priority, `UserKey`,
//!      request index). A `Claim` or `Enqueue` on a slot that isn't in the index is refused with
//!      `Refusal::Disabled` without reaching the core (the object isn't resident).
//!   4. [`Claims::tick`] (lease expiry and queue promotion). Then each object the tick's events
//!      touched is anchored at its current frame if it is newly held, or loses its anchor if it no
//!      longer is.
//!
//!   Out: one [`ClaimAnswered`] per request (in send order) and one [`ClaimChanged`] per core
//!   [`InteractionEvent`] (in the core's order).
//! - [`InteractionSettings`]: [`InteractParams`] bound live from [`TUNABLES`] (`interact.*`,
//!   defaults from the struct; a test keeps the two equal). `tick_hz` comes from `Time<Fixed>`
//!   (the struct's default without one). The claim table takes a changed value on the next fixed
//!   run; running leases keep their deadlines.
//! - Hosts order their request writers `.before(InteractionSystems::Apply)` and their event readers
//!   `.after(...)` in `FixedUpdate`.
//!
//! - Activation (`IN31b1`, [`activate`] module docs): [`ActivateCommand`] validated in
//!   [`InteractionSystems::Activate`] (after `Apply`) into `sf_script_bevy::Activated`; after the
//!   script slot, [`ActivationSystems`] runs the gates and writes [`UseApproved`] / [`UseRefused`].
//!   Needs `sf_script_bevy::ScriptsPlugin` (the scripts answer every `Activated`).
//!
//! - Focus (`IN31b2`, [`focus`] module docs): the host's [`FocusCandidates`] per player per tick
//!   become each player's stable [`FocusState`] (target, offered verbs, hold list) in
//!   [`PlayerFocus`], in [`InteractionSystems::Focus`] (after `Apply`, before `Activate`);
//!   [`FocusState::command`] gives the [`ActivateCommand`] the host writes.
//!
//! - Pose slots (`IN2b2`, [`seat`] module docs): the default for an approved use of a
//!   [`sf_interaction::SlotKind::Pose`] slot by an [`InteractionUser`] character: claim, offer the
//!   claimed slot to the action layer (`sf_action_bevy::SeatAim`), occupy on `SeatEntered`, release
//!   on `SeatExited` / `SeatRefused`, clear the aim when the claim is lost. [`SeatSystems`] orders
//!   it around `sf_action_bevy::ActionSystems::Step`; [`EndPoseFree`] is the host's capsule test.
//!
//! - Swing doors (`IN33`, [`door`] module docs): [`Doors`] registers every resident object with a
//!   [`sf_interaction::SlotKind::Door`] slot from the [`IndexChange`]s; the default
//!   ([`DoorSystems`]) toggles one on an approved `open` / `close` use, writes [`DoorChanged`] and
//!   keeps the [`sf_interaction::DOOR_OPEN`] state tag. Each fixed tick, Plan arms and fires the
//!   close-behind and fills [`DoorSweeps`], the host blocks what its bodies hit, and Commit steps
//!   the rest and writes [`DoorMoved`]. A [`DoorRest`] puts a registered door at rest in a restored
//!   state (one [`DoorMoved`] with `snap: true`). With the `physics` feature the `door_body` module
//!   is that host: it moves the bodies listed in `DoorBodies` and the `DoorPivot`s, and holds a
//!   leaf that would hit a character.
//!
//! - Rest (`IN3a`, [`rest`] module docs): the default ([`RestSystems`]) of an approved
//!   [`sf_interaction::VERB_SLEEP`] use by an [`InteractionUser`] writes one [`RestRequested`];
//!   the rest UI is the host's.
//!
//! - Light as state (`IN19b`, [`light`] module docs): [`Lights`] registers every resident object
//!   with a [`sf_interaction::SlotKind::Light`] slot from the [`IndexChange`]s and keeps its
//!   [`sf_interaction::LIT`] state tag and its [`GameplayLights`] entry (the AI's lights); the
//!   default ([`LightSystems`]) runs an approved snuff / relight and writes [`LightChanged`]. A
//!   [`LightRest`] puts a registered light in its saved state.
//!
//! - Destruction (`IN1b`, [`destroy`] module docs): [`Destructibles`] registers every resident object
//!   whose def has a `destructible` from the [`IndexChange`]s; [`DestroySystems`] (after `Apply`)
//!   applies the tick's [`PropDamage`] (sorted, scaled by [`DestructionRules`]) at once, writes
//!   [`DestructChanged`], queues each crossed stage and releases at most
//!   `interact.debris.breaks_per_tick` [`Destroyed`] per tick; a removing break writes
//!   `IndexChange::Remove` with `OwnerDestroyed`. A [`DestructRest`] restores a saved state.
//! - Debris (`IN1c`, `physics` feature, `debris` module docs): every client spawns a break's
//!   cosmetic pieces from its seed within `interact.debris.lod_m` of `PhysicsFocus`, capped at
//!   `interact.debris.awake_max` (oldest fade first), faded on sleep or after `fade_s`, sunk over
//!   `sink_s` at their full size, despawned. Never saved, never gameplay.
//! - Impacts (`IN4b`, `physics` feature, `impact` module docs): a gated physics contact
//!   (`interact.impact.*`) is a [`PropDamage`] of kind `impact` on each registered side it touches.
//!   Its culprit (`IN4c`) is the user who threw either body, while it flies (`impact::Thrown`). A body that hits a
//!   character is a `CharacterStruck` for the host (`IN36`).
//! - Noise (`IN18b`, [`noise`] module docs): the tick's door toggles, breaks and (`physics`) contacts
//!   thinned by the core's `NoiseMerge` into [`InteractionNoise`] in [`NoiseSystems::Emit`]; door
//!   and break reaches scale by the material's ratio in [`InteractionMaterials`].
//!
//! - Rules (`IN39a2`, [`rules`] module docs): [`RuleCause`]s into the core's `step_rules` in
//!   [`RuleSystems`] (after `Apply`, before [`FireSystems`] and `DestroySystems::Damage`); every
//!   event one [`RuleApplied`], rule tags mirrored into [`InteractionStateTags`], `Lit` routed to the
//!   light registry, damage / stage / change / noise / effect to [`PropDamage`], [`PropStage`],
//!   [`ChangeInbox`], [`NoiseInbox`] and [`RuleEffect`].
//! - Fire (`IN39b`, [`fire`] module docs): the core's `step_fire` in [`FireSystems`] over the resident
//!   flammable placements ([`FireCandidates`]); host wetness, shelter and zones as optional closures,
//!   `Wet` refreshed from wetness, tags mirrored, culprits kept along the spread ([`FireCulprits`]),
//!   `Ignited` / `Burnt` into [`ChangeInbox`].
//! - State save (`IN39d2`, [`states`] module docs): in [`ObjectStateSystems`] (after [`FireSystems`])
//!   one [`ObjectStatesChanged`] blob per placement whose state tags changed, a last one on its
//!   unload (then its states and fire drop); an [`ObjectStatesRest`] restores a saved blob.
//!
//! - Data (`IN48b`, [`data`] module docs): [`InteractionData`] rebuilt from the record db
//!   ([`rebuild_interaction_data`], one [`InteractionDataChanged`] when it changed) resolves a base
//!   object's def over the hook's code default, cached until the next rebuild.
//!
//! - Outcomes (`IN49a`, [`outcome`] module docs): an `sf.interact.outcome` refuses a use by its needs
//!   ([`OutcomeSystems`]), else changes the object's states, makes its noise and writes one [`OutcomeRequested`].
//! - Links (`IN34`, [`link`] module docs): a use of one object runs a verb on others (`sf.interact.link`).
//!
//! Not here: game wiring (`IN32`).

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy_app::{App, FixedUpdate, Plugin, Update};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time};
use sf_interaction::{
    Claims, Frame, Granted, InteractParams, InteractableDef, InteractionEvent, InvalidReason, Op, PointIndex,
    Refusal, Request, SlotRef, Subject, Tick,
};
use sf_script_bevy::{Activated, ActivationOutcome, ScriptSlot};
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_world::PlacementId;
use smallvec::SmallVec;

pub mod activate;
#[cfg(feature = "physics")]
pub mod aim;
pub mod bash;
#[cfg(feature = "physics")]
pub mod blow;
pub mod data;
#[cfg(feature = "physics")]
pub mod debris;
pub mod destroy;
pub mod door;
#[cfg(feature = "physics")]
pub mod door_body;
pub mod fire;
pub mod focus;
pub mod forget;
#[cfg(feature = "physics")]
pub mod furniture;
#[cfg(feature = "physics")]
pub mod home;
#[cfg(feature = "physics")]
pub mod impact;
pub mod held;
pub mod ladder;
pub mod light;
pub mod mannerism;
pub mod noise;
pub mod object_use;
pub mod link;
#[cfg(feature = "physics")]
pub mod motion;
pub mod outcome;
pub mod rest;
pub mod rules;
pub mod seat;
pub mod seat_clips;
pub mod states;
pub mod world_change;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_activate;
#[cfg(all(test, feature = "physics"))]
mod tests_aim;
#[cfg(all(test, feature = "physics"))]
mod tests_at_rest;
#[cfg(test)]
mod tests_bash;
#[cfg(test)]
mod tests_data;
#[cfg(all(test, feature = "physics"))]
mod tests_debris;
#[cfg(test)]
mod tests_destroy;
#[cfg(test)]
mod tests_door;
#[cfg(test)]
mod tests_fire;
#[cfg(test)]
mod tests_focus;
#[cfg(all(test, feature = "physics"))]
mod tests_furniture;
#[cfg(all(test, feature = "physics"))]
mod tests_impact;
#[cfg(test)]
mod tests_held;
#[cfg(all(test, feature = "physics"))]
mod tests_strike;
#[cfg(test)]
mod tests_ladder;
#[cfg(test)]
mod tests_light;
#[cfg(test)]
mod tests_noise;
#[cfg(test)]
mod tests_object_use;
#[cfg(test)]
mod tests_link;
#[cfg(test)]
mod tests_outcome;
#[cfg(all(test, feature = "physics"))]
mod tests_motion;
#[cfg(test)]
mod tests_rest;
#[cfg(test)]
mod tests_rules;
#[cfg(test)]
mod tests_seat;
#[cfg(test)]
mod tests_states;
#[cfg(test)]
mod tests_world_change;

pub use activate::{
    ActivateCommand, ActivationSystems, InteractionDefs, InteractionStateTags, PendingUse, PendingUses, ScriptActivate,
    UseApproved, UseRefused,
};
pub use bash::{BashBlows, BashPending, BashSystems, Bashed, BlowOf, InteractionBashRules, NOISE_BASH, PendingBlow};
pub use data::{InteractionData, InteractionDataChanged, Resolved, rebuild_interaction_data};
pub use object_use::{
    ActiveUse, CARRY_USE, HandPoseMiss, HeldProp, PICK_UP_USE, PUT_DOWN_USE, HolderBody, HolderBones, InterruptCause, InterruptUse, ObjectUseChanged, ObjectUseData,
    ObjectUseSystems, ObjectUser, PropPlacement, StartUse, StopUse, UseClock, UseEnded, UseHands, UseNext, UseOutcome, UseProblem,
    UseProp, UseWarning, hand_pose_rotations, rebuild_object_use_data, use_timeline,
};
pub use held::{HeldEnd, HeldUse, HeldUseEnded, HeldUseSystems, HeldUses, HoldId};
pub use ladder::{LadderPhase, LadderReport, LadderStep, LadderSystems, LadderUse, LadderUses, LetGo, LetGoOfLadder};
pub use link::{LinkNames, LinkPended, LinkPendingRest, LinkProblem, LinkReport, LinkSettled, LinkSystems};
#[cfg(feature = "physics")]
pub use motion::{MotionPivot, MotionPivots, Mover, Movers};
pub use outcome::{OutcomeRequested, OutcomeSystems, meant_verb};
#[cfg(feature = "physics")]
pub use debris::{DebrisFading, DebrisPiece, DebrisPieceDef, DebrisSets, DebrisSystems};
pub use destroy::{
    DestroySystems, Destroyed, DestructChanged, DestructRest, Destructible, Destructibles, DestructionRules,
    PendingBreaks, PropDamage, PropStage,
};
pub use door::{Door, DoorChanged, DoorMoved, DoorRest, DoorSweep, DoorSweeps, DoorSystems, Doors};
#[cfg(feature = "physics")]
pub use door_body::{DoorBodies, DoorBody, DoorPivot, DoorPivots};
pub use fire::{
    BurningObject, BurningObjects, FireCandidate, FireCandidates, FireChanged, FireCulprit, FireCulprits, FireShelter,
    FireWeather, FireWetness, FireZones, InteractionFire, ProbeAt, SampleAt,
};
#[cfg(feature = "physics")]
pub use furniture::{
    Furniture, FurniturePivot, FurnitureProp, FurnitureRefusal, FurnitureRefused, FurnitureRested, FurnitureSystems, LoosenFurniture,
    MoveFurniture, Piece, PieceState, PromoteFurniture,
};
#[cfg(feature = "physics")]
pub use home::{HOME_STATE_OWNER, Homes, KeepsHome};
pub use focus::{FocusCandidates, FocusOwnedSystems, FocusState, InteractInput, InteractionCommits, PlayerFocus, TakeOffences};
pub use forget::forget_world;
#[cfg(feature = "physics")]
pub use blow::{BLOW_LAYERS, Blow, BlowId, BlowLanded, BlowSystems, BlowWay};
#[cfg(feature = "physics")]
pub use impact::{CharacterStruck, ImpactCursor, ImpactSystems, StrikeSystems, Thrown, ThrownBy};
pub use light::{GameplayLight, GameplayLights, Light, LightChanged, LightRest, LightSystems, Lights, SetLight};
pub use noise::{InteractionMaterials, InteractionNoise, NOISE_BREAK, NOISE_DOOR, NoiseInbox, NoiseSystems, source_key};
#[cfg(feature = "physics")]
pub use noise::NoiseCursor;
pub use rest::{RestRequested, RestSystems};
pub use rules::{
    FireSystems, HOST_OWNED, InteractionObjectStates, InteractionRuleQueue, InteractionRules, RULE_SOURCE, RuleApplied,
    RuleCause, RuleEffect, RuleSystems,
};
pub use seat::{
    EndPoseFree, EndPoseTest, InteractionUser, SeatClips, SeatLead, SeatLoss, SeatPhase, SeatReport, SeatStep, SeatSystems, SeatUse, SeatUses,
    seat_target,
};
pub use states::{
    OBJECT_STATES_BLOB_VERSION, ObjectStateSystems, ObjectStatesChanged, ObjectStatesRest, blob_tags, object_blob, restore_blob,
};
pub use world_change::{ChangeInbox, ChangeOwners, ChangeOwnership, WorldChangeSystems, WorldChanged};
pub use seat_clips::{SIT_APPROACH, SIT_ENTER, SIT_EXIT, SIT_LOOP, SeatClipSets, SeatClipSystems, SeatSet, bind_seat_clips, pose_clip_family, sort_pose_clips};
/// The Bevy-free core, for crates that read or write this shell's messages without their own
/// dependency on it (`sf_interaction::DoorChanged`, `UserKey`).
pub use sf_interaction;

// --- Tunables ---------------------------------------------------------------------------------

/// A gameplay tunable (net `Gameplay`, scope `Dev`, source `Guess`, live).
const fn gp(d: Def<f32>) -> Def<f32> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live)
}

/// A gameplay count (as [`gp`], unit `Count`).
const fn gp_count(d: Def<u32>) -> Def<u32> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live).unit(Unit::Count)
}

/// A presentation tunable (net `Presentation`, scope `Dev`, source `Guess`, live).
const fn pres(d: Def<f32>) -> Def<f32> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Presentation).lifetime(Lifetime::Live)
}

/// A presentation count (as [`pres`], unit `Count`).
const fn pres_count(d: Def<u32>) -> Def<u32> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Presentation).lifetime(Lifetime::Live).unit(Unit::Count)
}

pub const PRIORITY_AMBIENT: Def<u32> = gp_count(def!(count "interact.claim.priority_ambient" = 10)
    .range(0, 255)
    .help("Claim priority of ambient uses (order player = quest > schedule > ambient: UE Smart Objects)"));
pub const PRIORITY_SCHEDULE: Def<u32> = gp_count(def!(count "interact.claim.priority_schedule" = 20)
    .range(0, 255)
    .help("Claim priority of schedule uses"));
pub const PRIORITY_QUEST: Def<u32> = gp_count(def!(count "interact.claim.priority_quest" = 30)
    .range(0, 255)
    .help("Claim priority of quest uses (= player, roadmap decision 1)"));
pub const PRIORITY_PLAYER: Def<u32> = gp_count(def!(count "interact.claim.priority_player" = 30)
    .range(0, 255)
    .help("Claim priority of the player's uses"));
pub const LEASE_S: Def<f32> = gp(def!(float "interact.claim.lease_s" = 10.0)
    .range(1.0, 60.0)
    .unit(Unit::Seconds)
    .help("A Reserved claim's lease without progress (renewed by path progress)"));
pub const MOVE_TOLERANCE_M: Def<f32> = gp(def!(float "interact.claim.move_tolerance_m" = 0.25)
    .range(0.05, 2.0)
    .unit(Unit::Meters)
    .help("Owner move beyond which its claims are invalidated (OwnerMoved)"));
pub const MOVE_TOLERANCE_DEG: Def<f32> = gp(def!(float "interact.claim.move_tolerance_deg" = 20.0)
    .range(1.0, 90.0)
    .unit(Unit::Degrees)
    .help("Owner turn beyond which its claims are invalidated (OwnerMoved)"));
pub const QUEUE_CAPACITY: Def<u32> = gp_count(def!(count "interact.queue.capacity" = 3)
    .range(0, 16)
    .help("Queue tickets of the kinds that queue by default (door, workstation)"));
pub const TICKET_LEASE_S: Def<f32> = gp(def!(float "interact.queue.ticket_lease_s" = 30.0)
    .range(5.0, 300.0)
    .unit(Unit::Seconds)
    .help("A queue ticket's lease without renewal"));
pub const FOCUS_HOLD_S: Def<f32> = def!(float "interact.focus.hold_s" = 0.35)
    .range(0.1, 2.0)
    .unit(Unit::Seconds)
    .source(Source::Guess)
    .scope(Scope::Player)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live)
    .help("Hold of interact after which the focus lists every verb (RDR2-style hold prompt)");
pub const FOCUS_COMMIT_HOLD_S: Def<f32> = def!(float "interact.focus.commit_hold_s" = 1.0)
    .range(0.1, 2.0)
    .unit(Unit::Seconds)
    .source(Source::Guess)
    .scope(Scope::Player)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live)
    .help("Hold of a verb that must be committed (taking an owned item) before it runs (Cyberpunk car exit 1 s; under XAG's 3 s barrier)");
pub const LADDER_SPEED_MPS: Def<f32> = gp(def!(float "interact.ladder.speed_mps" = 1.2)
    .range(0.3, 4.0)
    .unit(Unit::None)
    .help("m/s: a ladder is climbed at this speed (IN43)"));
pub const LADDER_DOWN_MUL: Def<f32> = gp(def!(float "interact.ladder.down_mul" = 1.3)
    .range(0.5, 4.0)
    .unit(Unit::Ratio)
    .help("Climbing down a ladder is this many times as fast as up (IN43)"));
pub const LADDER_ENTER_S: Def<f32> = gp(def!(float "interact.ladder.enter_s" = 0.35)
    .range(0.0, 2.0)
    .unit(Unit::Seconds)
    .help("From where the climber stands onto the ladder (IN43)"));
pub const LADDER_EXIT_S: Def<f32> = gp(def!(float "interact.ladder.exit_s" = 0.35)
    .range(0.0, 2.0)
    .unit(Unit::Seconds)
    .help("From a ladder's end to its standing spot (IN43)"));
pub const LADDER_END_M: Def<f32> = gp(def!(float "interact.ladder.end_m" = 0.6)
    .range(0.0, 3.0)
    .unit(Unit::Meters)
    .help("A use this near an end, along the ladder, gets off there (IN43)"));
pub const LINK_MAX_STEPS: Def<u32> = def!(count "interact.link.max_steps" = 8)
    .range(1, 32)
    .unit(Unit::Count)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Links one use may pass on through (a lever that works a lever) before the chain is cut");
pub const MOTION_ENABLED: Def<bool> = def!(bool "interact.motion.enabled" = true)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live)
    .help("Used objects (levers, buttons, bells) move as their record's `motions` say; off: they stand still");
pub const MOTION_MOVE_S: Def<f32> = pres(def!(float "interact.motion.move_s" = 0.35)
    .range(0.0, 5.0)
    .unit(Unit::Seconds)
    .help("Time a used object's motion takes each way when its record gives none"));
pub const FOCUS_LIST_WARN_ROWS: Def<u32> = def!(count "interact.focus.list_warn_rows" = 6)
    .range(2, 32)
    .unit(Unit::Count)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live)
    .help("A def that can list more uses than this is linted (no published cap: interaction-prompts research decision 5)");
pub const FOCUS_POINT_PX_PER_ROW: Def<f32> = def!(float "interact.focus.point_px_per_row" = 40.0)
    .range(5.0, 400.0)
    .unit(Unit::Pixels)
    .source(Source::Guess)
    .scope(Scope::Player)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live)
    .help("Mouse travel that moves the open verb list's cursor one row (Star Citizen's interaction-mode cursor; IN47h)");
pub const FOCUS_POINT_STICK_ROWS_PER_S: Def<f32> = def!(float "interact.focus.point_stick_rows_per_s" = 4.0)
    .range(0.5, 20.0)
    .unit(Unit::None)
    .source(Source::Guess)
    .scope(Scope::Player)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live)
    .help("Rows per second the open verb list's cursor moves at a stick's full tilt (IN47h)");
pub const FOCUS_SWITCH_MARGIN: Def<f32> = pres(def!(float "interact.focus.switch_margin" = 0.2)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Score lead, as a fraction of the focused target's, a challenger needs to take focus (hysteresis against prompt flicker, gta6.md 2)"));
pub const FOCUS_SWITCH_S: Def<f32> = pres(def!(float "interact.focus.switch_s" = 0.15)
    .range(0.0, 1.0)
    .unit(Unit::Seconds)
    .help("How long a challenger must keep that lead before focus switches"));
pub const HAND_MAX: Def<u32> = gp_count(def!(count "interact.claim.hand_max" = 2)
    .range(0, 4)
    .help("Hand claims a user may hold while Occupied (two hands)"));
pub const DOOR_SWING_S: Def<f32> = gp(def!(float "interact.door.swing_s" = 0.8)
    .range(0.2, 3.0)
    .unit(Unit::Seconds)
    .help("Time a door leaf takes from closed to open"));
pub const DOOR_CLOSE_BEHIND_S: Def<f32> = gp(def!(float "interact.door.close_behind_s" = 1.0)
    .range(0.0, 10.0)
    .unit(Unit::Seconds)
    .help("Delay before a door closes behind the user that opened it"));
pub const PLACE_CLEARANCE_M: Def<f32> = gp(def!(float "interact.place.clearance_m" = 0.35)
    .range(0.1, 1.5)
    .unit(Unit::Meters)
    .help("A put-down spot within this of a resting prop is taken (a crate's half width; IN46)"));
pub const PLACE_SPREAD_M: Def<f32> = gp(def!(float "interact.place.spread_m" = 0.4)
    .range(0.1, 2.0)
    .unit(Unit::Meters)
    .help("Spacing of the put-down floor spiral: point k at this x sqrt(k) (16 tries reach ~1.5 m)"));
pub const PLACE_FLOOR_TRIES: Def<u32> = gp_count(def!(count "interact.place.floor_tries" = 16)
    .range(1, 64)
    .help("Floor spiral points tried before a prop is put down at the anchor itself"));
pub const DEBRIS_LOD_M: Def<f32> = pres(def!(float "interact.debris.lod_m" = 25.0)
    .range(5.0, 100.0)
    .unit(Unit::Meters)
    .help("Beyond this from the camera a break spawns no debris bodies (Chaos debris removal by distance; IN1)"));
pub const DEBRIS_BREAKS_PER_TICK: Def<u32> = gp_count(def!(count "interact.debris.breaks_per_tick" = 6)
    .range(1, 32)
    .help("Breaks applied per tick; the rest wait for the next tick (IN1)"));
pub const DEBRIS_AWAKE_MAX: Def<u32> = pres_count(def!(count "interact.debris.awake_max" = 48)
    .range(0, 256)
    .help("Debris pieces alive in the active space; past it the oldest start fading (IN1c)"));
pub const DEBRIS_FADE_S: Def<f32> = pres(def!(float "interact.debris.fade_s" = 8.0)
    .range(1.0, 60.0)
    .unit(Unit::Seconds)
    .help("A debris piece fades on sleep or this long after spawning (Chaos sleep removal; IN1c)"));
pub const DEBRIS_SINK_S: Def<f32> = pres(def!(float "interact.debris.sink_s" = 0.5)
    .range(0.1, 3.0)
    .unit(Unit::Seconds)
    .help("A fading debris piece sinks out of sight over this, its size kept, then despawns (BG-155)"));
pub const DEBRIS_SPEED_MPS: Def<f32> = pres(def!(float "interact.debris.speed_mps" = 2.5)
    .range(0.0, 10.0)
    .help("Launch speed of a debris piece away from the hit, m/s (IN1c)"));
pub const DEBRIS_SPREAD: Def<f32> = pres(def!(float "interact.debris.spread" = 0.35)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Seeded jitter of a debris piece's launch direction and speed (IN1c)"));
pub const RULES_EVALS_PER_TICK: Def<u32> = gp_count(def!(count "interact.rules.evals_per_tick" = 64)
    .range(8, 1024)
    .help("Rule causes evaluated per tick; the rest wait, oldest first (IN17b)"));
pub const RULES_WET_THRESHOLD: Def<f32> = gp(def!(float "interact.rules.wet_threshold" = 0.3)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Surface wetness from which a target counts as wet (sf_surface wetness scale; IN17b)"));
pub const RULES_WET_TTL_S: Def<f32> = gp(def!(float "interact.rules.wet_ttl_s" = 120.0)
    .range(5.0, 900.0)
    .unit(Unit::Seconds)
    .help("How long Wet lasts once a target is dry again (IN17b)"));

pub const FIRE_SPREAD_RADIUS_M: Def<f32> = gp(def!(float "interact.fire.spread_radius_m" = 2.5)
    .range(0.5, 10.0)
    .unit(Unit::Meters)
    .help("Reach of a burning body's heat; linear falloff to 0 at it (IN17c1)"));
pub const FIRE_HEAT_PER_S: Def<f32> = gp(def!(float "interact.fire.heat_per_s" = 0.5)
    .range(0.05, 5.0)
    .help("Heat per second a target gains next to one source, before falloff and wind, ratio/s (IN17c1)"));
pub const FIRE_COOL_PER_S: Def<f32> = gp(def!(float "interact.fire.cool_per_s" = 0.2)
    .range(0.0, 5.0)
    .help("Heat per second a target loses with no source in reach, ratio/s (IN17c1)"));
pub const FIRE_JITTER: Def<f32> = gp(def!(float "interact.fire.jitter" = 0.25)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Seeded per-target, per-second spread of the heat gain (IN17c1)"));
pub const FIRE_WIND_BIAS: Def<f32> = gp(def!(float "interact.fire.wind_bias" = 0.6)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("How much wind speeds fire downwind and slows it upwind (Far Cry 2 wind-driven fire; IN17c1)"));
pub const FIRE_WIND_REF_MPS: Def<f32> = gp(def!(float "interact.fire.wind_ref_mps" = 8.0)
    .range(1.0, 30.0)
    .help("Wind speed at which the fire wind bias is full, m/s (IN17c1)"));
pub const FIRE_RAIN_DOUSE: Def<f32> = gp(def!(float "interact.fire.rain_douse" = 0.6)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Surface wetness at which rain puts a burning body out (sf_surface wetness scale; IN17c1)"));
pub const FIRE_REGION_M: Def<f32> = gp(def!(float "interact.fire.region_m" = 64.0)
    .range(16.0, 256.0)
    .unit(Unit::Meters)
    .help("Side of the square fire budget regions on the ground plane (IN17c2)"));
pub const FIRE_BURNING_MAX: Def<u32> = gp_count(def!(count "interact.fire.burning_max" = 24)
    .range(2, 128)
    .help("Burning bodies per fire region; more ignitions queue, oldest first (Far Cry 2 capped fires; IN17c2)"));
pub const FIRE_SPREAD_CHECKS_PER_TICK: Def<u32> = gp_count(def!(count "interact.fire.spread_checks_per_tick" = 48)
    .range(4, 512)
    .help("Fire heat checks per tick, round-robin with the elapsed time: slows fire, never redirects it (IN17c2)"));
pub const FIRE_DAMAGE_PER_S: Def<f32> = gp(def!(float "interact.fire.damage_per_s" = 5.0)
    .range(0.0, 100.0)
    .help("Raw damage a burning destructible takes per second; the (fire, material) factor scales it (IN39c)"));
pub const FIRE_LIGHTS_MAX: Def<u32> = pres_count(def!(count "interact.fire.lights_max" = 4)
    .range(0, 16)
    .help("Fire lights per fire region, earliest-started first, kept until they go out; the rest are flames without a light (IN39c)"));
pub const FIRE_LIGHT_RADIUS_M: Def<f32> = gp(def!(float "interact.fire.light_radius_m" = 6.0)
    .range(1.0, 20.0)
    .unit(Unit::Meters)
    .help("Reach of a burning object's gameplay light, the AI's light exposure (IN39c)"));
pub const IMPACT_SPEED_MIN_MPS: Def<f32> = gp(def!(float "interact.impact.speed_min_mps" = 3.0)
    .range(0.5, 10.0)
    .help("Normal speed change under which a contact deals no impact damage, m/s (Source min speed; IN4a)"));
pub const IMPACT_IMPULSE_MIN_NS: Def<f32> = gp(def!(float "interact.impact.impulse_min_ns" = 0.5)
    .range(0.0, 50.0)
    .help("Impact impulse dead zone: up to it a contact deals nothing, N·s (Source minhealthdmg; IN4a)"));
pub const IMPACT_DAMAGE_PER_NS: Def<f32> = gp(def!(float "interact.impact.damage_per_ns" = 0.5)
    .range(0.0, 10.0)
    .unit(Unit::Ratio)
    .help("Impact damage per N·s of impulse past the dead zone (Source physdamagescale; IN4a)"));
pub const IMPACT_HURTS_PEOPLE: Def<bool> = def!(bool "interact.impact.hurts_people" = false)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("A thrown or falling body costs the character it hits health, blamed on its thrower (IN36)");
pub const IMPACT_BODY_SPEED_MIN_MPS: Def<f32> = gp(def!(float "interact.impact.body_speed_min_mps" = 4.0)
    .range(1.0, 15.0)
    .help("Speed along the hit under which a body does not hurt a character, m/s (IN36)"));
pub const IMPACT_BODY_IMPULSE_MIN_NS: Def<f32> = gp(def!(float "interact.impact.body_impulse_min_ns" = 2.0)
    .range(0.0, 50.0)
    .help("Momentum up to which a body does not hurt a character, N·s (IN36)"));
pub const IMPACT_BODY_DAMAGE_PER_NS: Def<f32> = gp(def!(float "interact.impact.body_damage_per_ns" = 1.0)
    .range(0.0, 10.0)
    .unit(Unit::Ratio)
    .help("Damage to a character per N·s of a body's momentum past the dead zone (IN36)"));
pub const IMPACT_BODY_DAMAGE_MAX: Def<f32> = gp(def!(float "interact.impact.body_damage_max" = 20.0)
    .range(0.0, 200.0)
    .help("Most one hit of a body costs a character, health points (IN36)"));
pub const NOISE_MIN_SPEED_MPS: Def<f32> = gp(def!(float "interact.noise.min_speed_mps" = 1.0)
    .range(0.0, 5.0)
    .help("Impact speed under which a contact makes no noise, m/s (IN18a)"));
pub const NOISE_REF_SPEED_MPS: Def<f32> = gp(def!(float "interact.noise.ref_speed_mps" = 5.0)
    .range(1.0, 20.0)
    .help("Impact speed at which a material is heard at its impact reach, m/s (IN18a)"));
pub const NOISE_SPEED_MUL_MAX: Def<f32> = gp(def!(float "interact.noise.speed_mul_max" = 2.0)
    .range(1.0, 4.0)
    .unit(Unit::Ratio)
    .help("Most an impact's speed multiplies its material's noise reach (IN18a)"));
pub const NOISE_MERGE_S: Def<f32> = gp(def!(float "interact.noise.merge_s" = 0.25)
    .range(0.0, 2.0)
    .unit(Unit::Seconds)
    .help("One object's noise window: inside it only a louder noise is heard (one rattle, one noise; IN18a)"));
pub const NOISE_PER_TICK_MAX: Def<u32> = gp_count(def!(count "interact.noise.per_tick_max" = 16)
    .range(1, 128)
    .help("Noises heard per tick, loudest kept (IN18a)"));
pub const NOISE_REVEAL_M: Def<f32> = gp(def!(float "interact.noise.reveal_m" = 1.5)
    .range(0.0, 5.0)
    .unit(Unit::Meters)
    .help("A dropped prop's landing reveals a dropper within this distance (IN18a)"));
pub const NOISE_DOOR_REACH_M: Def<f32> = gp(def!(float "interact.noise.door_reach_m" = 8.0)
    .range(0.0, 40.0)
    .unit(Unit::Meters)
    .help("Reach of a door opening or closing, before the material's ratio (IN18a)"));
pub const NOISE_BASH_REACH_M: Def<f32> = gp(def!(float "interact.noise.bash_reach_m" = 20.0)
    .range(0.0, 60.0)
    .unit(Unit::Meters)
    .help("Reach of a blow on a lock or door, before the material's ratio (IN18a)"));
pub const NOISE_LOCKPICK_REACH_M: Def<f32> = gp(def!(float "interact.noise.lockpick_reach_m" = 3.0)
    .range(0.0, 20.0)
    .unit(Unit::Meters)
    .help("Reach of a lock pick attempt, before the material's ratio (IN18a)"));
pub const NOISE_MATERIAL_REF_M: Def<f32> = gp(def!(float "interact.noise.material_ref_m" = 10.0)
    .range(1.0, 60.0)
    .unit(Unit::Meters)
    .help("Impact reach of the reference material (wood) the door, bash and pick reaches are set for; a material's ratio is its reach over this (IN18b)"));
pub const BASH_WINDUP_S: Def<f32> = gp(def!(float "interact.bash.windup_s" = 0.45)
    .range(0.1, 1.5)
    .unit(Unit::Seconds)
    .help("A bash's swing from the press to contact; ticks rounded up (IN37b)"));
pub const BASH_RECOVER_S: Def<f32> = gp(def!(float "interact.bash.recover_s" = 1.0)
    .range(0.3, 3.0)
    .unit(Unit::Seconds)
    .help("After a landed blow, the user's next bash press is dropped for this long (IN37b)"));
pub const BASH_REACH_M: Def<f32> = gp(def!(float "interact.bash.reach_m" = 2.0)
    .range(0.5, 4.0)
    .unit(Unit::Meters)
    .help("A pending blow lands only with the user's feet within this of the target point (IN37b)"));
pub const BLOW_LOW_M: Def<f32> = gp(def!(float "interact.blow.low_m" = 1.6)
    .range(0.0, 3.0)
    .unit(Unit::Meters)
    .help("How far below the way of a swing a breakable object is still met; 0 = only on the way itself (C14)"));
pub const USE_GRIP_BLEND_S: Def<f32> = gp(def!(float "interact.use.grip_blend_s" = 0.15)
    .range(0.0, 1.0)
    .unit(Unit::Seconds)
    .help("A use's grip IK and finger pose blend in over this after the clip's attach or contact (OU2)"));
pub const USE_KEEP_MAX_WRIST_DEG: Def<f32> = gp(def!(float "interact.use.keep_max_wrist_deg" = 60.0)
    .range(0.0, 120.0)
    .unit(Unit::Degrees)
    .help("Most a keep rule (cup upright, opening to the mouth) turns the holding hand (OU2)"));
pub const USE_DROP_VELOCITY_MUL: Def<f32> = gp(def!(float "interact.use.drop_velocity_mul" = 1.0)
    .range(0.0, 2.0)
    .unit(Unit::Ratio)
    .help("An interrupted use drops its prop with the hand's velocity times this (OU2)"));
pub const USE_ALIGN_MPS: Def<f32> = gp(def!(float "interact.use.align_mps" = 1.2)
    .range(0.3, 4.0)
    .unit(Unit::None)
    .help("m/s: a seat user moves onto its lead-in use's stand spot (behind the chair) at this speed (IN9b2)"));
pub const USE_ALIGN_TURN_DPS: Def<f32> = gp(def!(float "interact.use.align_turn_dps" = 270.0)
    .range(30.0, 720.0)
    .unit(Unit::None)
    .help("deg/s: a seat user turns to its lead-in use's stand facing at this rate (IN9b2)"));
pub const POSE_BLEND_S: Def<f32> = gp(def!(float "interact.pose.blend_s" = 0.8)
    .range(0.0, 3.0)
    .unit(Unit::Seconds)
    .help("A pose slot (sit, lean, lie) whose enter or exit clip is missing eases between its stand pose and its frame over this, the loop pose blending in or out (procedural enter)"));
pub const CARRY_PRESENT_BLEND_S: Def<f32> = gp(def!(float "interact.carry.present_blend_s" = 0.2)
    .range(0.0, 1.0)
    .unit(Unit::Seconds)
    .help("A held prop moves from where it was into an NPC's hand over this (IN35; the player's carry is the spring)"));
pub const USE_BONES_WAIT_S: Def<f32> = gp(def!(float "interact.use.bones_wait_s" = 0.5)
    .range(0.0, 2.0)
    .unit(Unit::Seconds)
    .help("A started use waits this long for its holder's first bone sample before it ends with NoBone (OU5)"));
pub const USE_REACH_S: Def<f32> = gp(def!(float "interact.use.reach_s" = 0.8)
    .range(0.05, 1.5)
    .unit(Unit::Seconds)
    .help("A use's hand IK rises to its grip (a put-down's to its destination) over this before the grasp, eases out after"));
pub const USE_LET_GO_HALFLIFE_S: Def<f32> = gp(def!(float "interact.use.let_go_halflife_s" = 0.18)
    .range(0.02, 1.0)
    .unit(Unit::Seconds)
    .help("Half-life of a hand letting go of what it put down or held on to"));
pub const USE_STAND_BACK_M: Def<f32> = gp(def!(float "interact.use.stand_back_m" = 0.25)
    .range(0.0, 0.5)
    .unit(Unit::Meters)
    .help("How far behind the spot its clip asks for a body may stand when something is in the way"));
pub const USE_CLIP_BLEND_S: Def<f32> = gp(def!(float "interact.use.clip_blend_s" = 0.35)
    .range(0.05, 1.0)
    .unit(Unit::Seconds)
    .help("A use's clip blends in over the body's pose, and out of it, over this; the shortest one where the use's record lets it settle (anim.join.settle_mps)"));
pub const USE_BODY_REACH_SHARE: Def<f32> = gp(def!(float "interact.use.body_reach_share" = 0.85)
    .range(0.5, 1.0)
    .unit(Unit::Ratio)
    .help("A use's hand target past this share of the arm's length bends the trunk too (full-body IK), fully at arm's length"));
pub const USE_STAND_SHARE: Def<f32> = gp(def!(float "interact.use.stand_share" = 0.8)
    .range(0.5, 0.95)
    .unit(Unit::Ratio)
    .help("A use's stand pose puts its grip (or destination) this share of the arm's length from the shoulder, elbow bent"));
pub const USE_TRUNK_REACH_M: Def<f32> = gp(def!(float "interact.use.trunk_reach_m" = 0.45)
    .range(0.0, 0.8)
    .unit(Unit::Meters)
    .help("How far the trunk may carry a hand past the stand share before a use refuses as out of reach (at body scale 1)"));
pub const USE_STAND_MAX_M: Def<f32> = gp(def!(float "interact.use.stand_max_m" = 1.0)
    .range(0.1, 3.0)
    .unit(Unit::Meters)
    .help("The farthest a body aligns onto a use's stand pose before the use; farther refuses (its mover must walk)"));
pub const USE_STAND_WITHIN_M: Def<f32> = gp(def!(float "interact.use.stand_within_m" = 0.05)
    .range(0.005, 0.3)
    .unit(Unit::Meters)
    .help("A body this near its stand pose (and within stand_turn_deg of its yaw) starts the use"));
pub const USE_STAND_TURN_DEG: Def<f32> = gp(def!(float "interact.use.stand_turn_deg" = 10.0)
    .range(1.0, 45.0)
    .unit(Unit::Degrees)
    .help("A body this near its stand pose's yaw (and within stand_within_m of it) starts the use"));
pub const USE_ROUND_MPS: Def<f32> = gp(def!(float "interact.use.round_mps" = 1.2)
    .range(0.3, 4.0)
    .unit(Unit::None)
    .help("m/s: the pace of the few steps round a moved piece (a pulled-out chair), at most the body's own walk"));
pub const USE_TURN_IN_M: Def<f32> = gp(def!(float "interact.use.turn_in_m" = 0.6)
    .range(0.0, 2.0)
    .unit(Unit::Meters)
    .help("How far from the end of the steps round a moved piece the body starts to turn to its end facing (about a stride)"));
pub const USE_FOLLOW_GAIN: Def<f32> = gp(def!(float "interact.use.follow_gain" = 4.0)
    .range(0.0, 20.0)
    .unit(Unit::None)
    .help("1/s: how fast a body walking along with the piece it pulls or pushes makes up what it lags"));
pub const ACTIVITY_STEP_TIMEOUT_S: Def<f32> = gp(def!(float "interact.activity.step_timeout_s" = 30.0)
    .range(1.0, 600.0)
    .unit(Unit::Seconds)
    .help("A step of an activity that makes no progress for this long ends the activity at once (what is held is dropped, the slot left); one whose actor is still in a seat or its hands still at work from before does not start after this long"));
pub const ACTIVITY_FIND_M: Def<f32> = gp(def!(float "interact.activity.find_m" = 8.0)
    .range(1.0, 100.0)
    .unit(Unit::Meters)
    .help("How far from its actor an activity looks for its slot when it starts (about a room)"));
pub const ACTIVITY_FIND_WAIT_S: Def<f32> = gp(def!(float "interact.activity.find_wait_s" = 10.0)
    .range(0.0, 120.0)
    .unit(Unit::Seconds)
    .help("An activity that finds no free slot or prop looks again for this long (a prop still loading or settling), then gives up"));
pub const ACTIVITY_FIND_EVERY_S: Def<f32> = gp(def!(float "interact.activity.find_every_s" = 0.5)
    .range(0.1, 10.0)
    .unit(Unit::Seconds)
    .help("An activity that found no free slot or prop looks again once every this long"));
pub const ACTIVITY_WAY_MAX_S: Def<f32> = gp(def!(float "interact.activity.way_max_s" = 120.0)
    .range(1.0, 1800.0)
    .unit(Unit::Seconds)
    .help("An activity whose body is not in its seat or at its spot after this long on the way there is given up (about 180 m at a walk); how long somebody stays at it is counted from when it is there"));
pub const ACTIVITY_APART_M: Def<f32> = gp(def!(float "interact.activity.apart_m" = 0.9)
    .range(0.0, 5.0)
    .unit(Unit::Meters)
    .help("People who stand somewhere for an activity (round a fire, on a street) leave at least this between them"));

pub const HOME_NEAR_M: Def<f32> = gp(def!(float "interact.home.near_m" = 0.05)
    .range(0.001, 0.5)
    .unit(Unit::Meters)
    .help("A chair or prop this near where it belongs is there: no pull, push or surface gap shorter than this counts"));

/// The `interact.*` tunables [`InteractParams`] has, bound by [`InteractionPlugin`].
pub const TUNABLES: &[&dyn AnyDef] = &[
    &PRIORITY_AMBIENT,
    &PRIORITY_SCHEDULE,
    &PRIORITY_QUEST,
    &PRIORITY_PLAYER,
    &LEASE_S,
    &MOVE_TOLERANCE_M,
    &MOVE_TOLERANCE_DEG,
    &QUEUE_CAPACITY,
    &TICKET_LEASE_S,
    &FOCUS_HOLD_S,
    &FOCUS_COMMIT_HOLD_S,
    &LINK_MAX_STEPS,
    &LADDER_SPEED_MPS,
    &LADDER_DOWN_MUL,
    &LADDER_ENTER_S,
    &LADDER_EXIT_S,
    &LADDER_END_M,
    &FOCUS_LIST_WARN_ROWS,
    &FOCUS_POINT_PX_PER_ROW,
    &FOCUS_POINT_STICK_ROWS_PER_S,
    &FOCUS_SWITCH_MARGIN,
    &FOCUS_SWITCH_S,
    &HAND_MAX,
    &DOOR_SWING_S,
    &DOOR_CLOSE_BEHIND_S,
    &PLACE_CLEARANCE_M,
    &PLACE_SPREAD_M,
    &PLACE_FLOOR_TRIES,
    &DEBRIS_LOD_M,
    &DEBRIS_BREAKS_PER_TICK,
    &DEBRIS_AWAKE_MAX,
    &DEBRIS_FADE_S,
    &DEBRIS_SINK_S,
    &DEBRIS_SPEED_MPS,
    &DEBRIS_SPREAD,
    &RULES_EVALS_PER_TICK,
    &RULES_WET_THRESHOLD,
    &RULES_WET_TTL_S,
    &FIRE_SPREAD_RADIUS_M,
    &FIRE_HEAT_PER_S,
    &FIRE_COOL_PER_S,
    &FIRE_JITTER,
    &FIRE_WIND_BIAS,
    &FIRE_WIND_REF_MPS,
    &FIRE_RAIN_DOUSE,
    &FIRE_REGION_M,
    &FIRE_BURNING_MAX,
    &FIRE_SPREAD_CHECKS_PER_TICK,
    &FIRE_DAMAGE_PER_S,
    &FIRE_LIGHTS_MAX,
    &FIRE_LIGHT_RADIUS_M,
    &IMPACT_SPEED_MIN_MPS,
    &IMPACT_IMPULSE_MIN_NS,
    &IMPACT_DAMAGE_PER_NS,
    &IMPACT_HURTS_PEOPLE,
    &MOTION_ENABLED,
    &MOTION_MOVE_S,
    &IMPACT_BODY_SPEED_MIN_MPS,
    &IMPACT_BODY_IMPULSE_MIN_NS,
    &IMPACT_BODY_DAMAGE_PER_NS,
    &IMPACT_BODY_DAMAGE_MAX,
    &NOISE_MIN_SPEED_MPS,
    &NOISE_REF_SPEED_MPS,
    &NOISE_SPEED_MUL_MAX,
    &NOISE_MERGE_S,
    &NOISE_PER_TICK_MAX,
    &NOISE_REVEAL_M,
    &NOISE_DOOR_REACH_M,
    &NOISE_BASH_REACH_M,
    &NOISE_LOCKPICK_REACH_M,
    &NOISE_MATERIAL_REF_M,
    &BASH_WINDUP_S,
    &BASH_RECOVER_S,
    &BASH_REACH_M,
    &BLOW_LOW_M,
    &USE_GRIP_BLEND_S,
    &USE_KEEP_MAX_WRIST_DEG,
    &USE_DROP_VELOCITY_MUL,
    &USE_ALIGN_MPS,
    &USE_ALIGN_TURN_DPS,
    &POSE_BLEND_S,
    &CARRY_PRESENT_BLEND_S,
    &USE_BONES_WAIT_S,
    &USE_REACH_S,
    &USE_LET_GO_HALFLIFE_S,
    &USE_STAND_BACK_M,
    &USE_CLIP_BLEND_S,
    &USE_BODY_REACH_SHARE,
    &USE_STAND_SHARE,
    &USE_TRUNK_REACH_M,
    &USE_STAND_MAX_M,
    &USE_STAND_WITHIN_M,
    &USE_STAND_TURN_DEG,
    &USE_ROUND_MPS,
    &USE_TURN_IN_M,
    &USE_FOLLOW_GAIN,
    &ACTIVITY_STEP_TIMEOUT_S,
    &ACTIVITY_FIND_M,
    &ACTIVITY_FIND_WAIT_S,
    &ACTIVITY_FIND_EVERY_S,
    &ACTIVITY_WAY_MAX_S,
    &ACTIVITY_APART_M,
    &HOME_NEAR_M,
];

// --- Resources ----------------------------------------------------------------------------------

/// [`InteractParams`] as bound from [`TUNABLES`]; `tick_hz` here is ignored (the fixed timestep's).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct InteractionSettings(pub InteractParams);

/// The host's claim table.
#[derive(Resource, Clone, Debug, Default)]
pub struct InteractionClaims(pub Claims);

/// The slots of every resident object, owner = the object's entity.
#[derive(Resource, Clone, Debug, Default)]
pub struct InteractionIndex(pub PointIndex<Entity>);

/// Where each indexed object is (world), and where each held one was when its first hold (claim or
/// queue ticket) was granted: `OwnerMoved` is measured from that anchor, not frame to frame.
#[derive(Resource, Clone, Debug, Default)]
pub struct InteractionFrames {
    current: BTreeMap<PlacementId, Frame>,
    anchors: BTreeMap<PlacementId, Frame>,
}

impl InteractionFrames {
    /// The object's frame as last inserted or moved, while it is indexed.
    #[must_use]
    pub fn current(&self, placement: PlacementId) -> Option<&Frame> {
        self.current.get(&placement)
    }

    /// Where the object was when its first current hold was granted, while it has one.
    #[must_use]
    pub fn anchor(&self, placement: PlacementId) -> Option<&Frame> {
        self.anchors.get(&placement)
    }

    /// The object was moved by its own holder's use (`IN9b`: a chair pulled out for the seat its user claimed): the
    /// anchor of its current holds moves to `object`, so `OwnerMoved` measures from there. No hold: nothing.
    pub fn reanchor(&mut self, placement: PlacementId, object: Frame) {
        if let Some(anchor) = self.anchors.get_mut(&placement) {
            *anchor = object;
        }
    }

    /// The object went to `object`: the claims test their tolerances against the anchor, and an
    /// invalidation drops it.
    fn moved(&mut self, claims: &mut Claims, placement: PlacementId, object: &Frame, now: Tick) {
        let Some(slot) = self.current.get_mut(&placement) else { return };
        *slot = *object;
        if let Some(anchor) = self.anchors.get(&placement) {
            let moved_m = anchor.translation.distance(object.translation);
            let turned_deg = anchor.rotation.angle_between(object.rotation).to_degrees();
            if claims.owner_moved(placement, moved_m, turned_deg, now) {
                self.anchors.remove(&placement);
            }
        }
    }

    /// Anchors the objects of this tick's events that are newly held, drops those no longer held.
    fn reconcile(&mut self, claims: &Claims) {
        let mut touched: Vec<PlacementId> = claims.events().iter().map(|e| e.slot.placement).collect();
        touched.sort_unstable();
        touched.dedup();
        for placement in touched {
            if claims.held_slots(placement).next().is_none() {
                self.anchors.remove(&placement);
            } else if let Some(frame) = self.current.get(&placement) {
                self.anchors.entry(placement).or_insert(*frame);
            }
        }
    }
}

/// The fixed tick claims count in: advanced once per `FixedUpdate` run, before the tick's batch.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InteractionTick(pub Tick);

// --- Messages -----------------------------------------------------------------------------------

/// One claim-table request (claim, enqueue, occupy, release, renew, hand claim or release) for this
/// tick's batch.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct ClaimRequest(pub Request);

/// Ends holds for `reason` (a dead or knocked-down user, a destroyed object, a disabled slot).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidateClaims {
    pub subject: Subject,
    pub reason: InvalidReason,
}

/// A change to the slot index, applied before the tick's claims.
#[derive(Message, Clone, Debug, PartialEq)]
pub enum IndexChange {
    /// A resident object (cell load, a spawned or dropped one): its def's slots at `object`
    /// (world), except the `disabled` slot indices. Replaces the placement's earlier entries.
    Insert {
        placement: PlacementId,
        def: Arc<InteractableDef>,
        object: Frame,
        owner: Entity,
        disabled: SmallVec<[u8; 4]>,
    },
    /// A moved owner (a mount, a vehicle, a settled body): its slots follow `object` (world).
    Move { placement: PlacementId, object: Frame },
    /// The object left (cell unload, destroyed): its slots leave the index and its claims end with
    /// `reason`.
    Remove { placement: PlacementId, reason: InvalidReason },
}

impl IndexChange {
    /// The object's cell unloaded.
    #[must_use]
    pub const fn unload(placement: PlacementId) -> Self {
        Self::Remove { placement, reason: InvalidReason::OwnerUnloaded }
    }

    #[must_use]
    pub const fn placement(&self) -> PlacementId {
        match self {
            Self::Insert { placement, .. } | Self::Move { placement, .. } | Self::Remove { placement, .. } => {
                *placement
            }
        }
    }
}

/// One claim-table change from the core (net rule 8): scripts, audio, barks, crime and the AI
/// executor read them.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClaimChanged(pub InteractionEvent);

/// The answer to one [`ClaimRequest`] of the tick (the AI picks another slot on a refusal).
#[derive(Message, Clone, Debug, PartialEq)]
pub struct ClaimAnswered {
    pub tick: Tick,
    pub request: Request,
    pub result: Result<Granted, Refusal>,
}

// --- Plugin -------------------------------------------------------------------------------------

/// Where the claim table steps, in `FixedUpdate`.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InteractionSystems {
    /// Settings sync, index changes, invalidations, the batch, leases; events out.
    Apply,
    /// Each player's [`FocusCandidates`] into [`PlayerFocus`] (target, verbs, hold list).
    Focus,
    /// [`ActivateCommand`]s validated against this tick's claims; `Activated` out.
    Activate,
}

/// Hosts [`InteractionClaims`] and [`InteractionIndex`] on the fixed tick and binds [`TUNABLES`]
/// (module docs). With `sf_tunables_bevy::TunablesPlugin` the values follow the console, files and
/// presets live.
#[derive(Default)]
pub struct InteractionPlugin;

macro_rules! bind {
    ($app:ident, $def:expr, |$p:ident, $v:ident| $body:expr) => {
        let _ = $app.add_tunable(&$def).bind_resource(|s: &mut InteractionSettings, $v| {
            let $p = &mut s.0;
            $body;
        });
    };
}

/// A count tunable as the core's `u8` (the ranges keep it in bounds).
fn to_u8(v: u32) -> u8 {
    u8::try_from(v).unwrap_or(u8::MAX)
}

impl Plugin for InteractionPlugin {
    #[allow(clippy::too_many_lines)] // one registration chain: a few lines per module, nothing to split out
    fn build(&self, app: &mut App) {
        app.init_resource::<InteractionSettings>()
            .init_resource::<InteractionData>()
            .add_message::<InteractionDataChanged>()
            .init_resource::<ObjectUseData>()
            .add_message::<ObjectUseChanged>()
            .add_plugins(object_use::plugin)
            .init_resource::<InteractionClaims>()
            .init_resource::<InteractionIndex>()
            .init_resource::<InteractionFrames>()
            .init_resource::<InteractionTick>()
            .add_message::<ClaimRequest>()
            .add_message::<InvalidateClaims>()
            .add_message::<IndexChange>()
            .add_message::<ClaimChanged>()
            .add_message::<ClaimAnswered>()
            .add_message::<SeatReport>()
            .init_resource::<InteractionDefs>()
            .init_resource::<InteractionStateTags>()
            .init_resource::<PendingUses>()
            .init_resource::<activate::ActivationSlots>()
            .init_resource::<SeatUses>()
            .init_resource::<EndPoseFree>()
            .add_message::<ActivateCommand>()
            .add_message::<ScriptActivate>()
            .add_message::<UseApproved>()
            .add_message::<UseRefused>()
            .add_message::<Activated>()
            .add_message::<ActivationOutcome>()
            .init_resource::<PlayerFocus>()
            .init_resource::<InteractionCommits>()
            .add_message::<FocusCandidates>()
            .add_message::<InteractInput>()
            .configure_sets(
                FixedUpdate,
                (InteractionSystems::Apply, InteractionSystems::Focus, InteractionSystems::Activate).chain(),
            )
            .configure_sets(
                Update,
                (ActivationSystems::Collect, ActivationSystems::Handlers, ActivationSystems::Gates, ActivationSystems::Default)
                    .chain()
                    .after(ScriptSlot::Update),
            )
            .init_resource::<Doors>()
            .add_message::<DoorChanged>()
            .init_resource::<DoorSweeps>()
            .add_message::<DoorMoved>()
            .add_message::<DoorRest>()
            .add_systems(
                FixedUpdate,
                (
                    sync_params,
                    step,
                    // The three registers start only when something came, went, moved or is put at rest.
                    (door::register, light::register, destroy::register).chain().run_if(any_registered),
                    light::set_lights.run_if(on_message::<light::SetLight>),
                )
                    .chain()
                    .in_set(InteractionSystems::Apply),
            )
            .configure_sets(FixedUpdate, door::DoorsRun.run_if(door::any_at_work))
            .configure_sets(
                FixedUpdate,
                (DoorSystems::Plan, DoorSystems::Commit).chain().after(InteractionSystems::Apply),
            )
            .add_systems(FixedUpdate, door::plan.in_set(DoorSystems::Plan).in_set(door::DoorsRun))
            .add_systems(FixedUpdate, door::commit.in_set(DoorSystems::Commit).in_set(door::DoorsRun))
            .configure_sets(FixedUpdate, FocusOwnedSystems.in_set(InteractionSystems::Focus))
            .add_systems(FixedUpdate, focus::focus.in_set(InteractionSystems::Focus).after(FocusOwnedSystems))
            .add_systems(FixedUpdate, activate::activate.in_set(InteractionSystems::Activate))
            .add_systems(Update, activate::collect.in_set(ActivationSystems::Collect))
            .add_systems(Update, activate::finish.in_set(ActivationSystems::Default))
            // Whatever acts on an approved use starts only in a frame with one.
            .configure_sets(Update, UseReaders.run_if(on_message::<UseApproved>))
            .configure_sets(FixedUpdate, SeatedRun.run_if(seat::any_seat_use))
            .configure_sets(Update, SeatSystems::Request.after(ActivationSystems::Default))
            .configure_sets(
                FixedUpdate,
                SeatSystems::Offer.after(InteractionSystems::Apply).before(sf_action_bevy::ActionSystems::Step),
            )
            .configure_sets(FixedUpdate, SeatSystems::Events.after(sf_action_bevy::ActionSystems::Step))
            .add_systems(Update, seat::seat_requests.in_set(SeatSystems::Request).in_set(UseReaders))
            .configure_sets(Update, DoorSystems::Default.after(ActivationSystems::Default))
            .add_systems(Update, door::door_default.in_set(DoorSystems::Default).in_set(UseReaders))
            .add_message::<RestRequested>()
            .configure_sets(Update, RestSystems.after(ActivationSystems::Default).after(SeatSystems::Request))
            .add_systems(Update, rest::rest_default.in_set(RestSystems).in_set(UseReaders))
            .init_resource::<Lights>()
            .init_resource::<GameplayLights>()
            .add_message::<LightChanged>()
            .add_message::<SetLight>()
            .add_message::<LightRest>()
            .configure_sets(Update, LightSystems.after(ActivationSystems::Default))
            .add_systems(Update, light::light_default.in_set(LightSystems).in_set(UseReaders))
            .configure_sets(
                FixedUpdate,
                SeatClipSystems.after(SeatSystems::Offer).before(sf_action_bevy::ActionSystems::Step),
            )
            .add_systems(FixedUpdate, seat::seat_offers.in_set(SeatSystems::Offer).in_set(SeatedRun))
            .add_systems(FixedUpdate, bind_seat_clips.in_set(SeatClipSystems))
            .add_systems(FixedUpdate, seat::seat_events.in_set(SeatSystems::Events).in_set(SeatedRun));
        destroy::build(app);
        build_reports(app);
        outcome::build(app);
        link::build(app);
        ladder::build(app);
        held::build(app);
        bind!(app, PRIORITY_AMBIENT, |p, v| p.priority_ambient = to_u8(v));
        bind!(app, PRIORITY_SCHEDULE, |p, v| p.priority_schedule = to_u8(v));
        bind!(app, PRIORITY_QUEST, |p, v| p.priority_quest = to_u8(v));
        bind!(app, PRIORITY_PLAYER, |p, v| p.priority_player = to_u8(v));
        bind!(app, LEASE_S, |p, v| p.lease_s = v);
        bind!(app, MOVE_TOLERANCE_M, |p, v| p.move_tolerance_m = v);
        bind!(app, MOVE_TOLERANCE_DEG, |p, v| p.move_tolerance_deg = v);
        bind!(app, QUEUE_CAPACITY, |p, v| p.queue_capacity = to_u8(v));
        bind!(app, TICKET_LEASE_S, |p, v| p.ticket_lease_s = v);
        bind_focus(app);
        bind!(app, HAND_MAX, |p, v| p.hand_max = to_u8(v));
        bind!(app, DOOR_SWING_S, |p, v| p.door_swing_s = v);
        bind!(app, DOOR_CLOSE_BEHIND_S, |p, v| p.door_close_behind_s = v);
        bind!(app, PLACE_CLEARANCE_M, |p, v| p.place_clearance_m = v);
        bind!(app, PLACE_SPREAD_M, |p, v| p.place_spread_m = v);
        bind!(app, PLACE_FLOOR_TRIES, |p, v| p.place_floor_tries = to_u8(v));
        bind!(app, DEBRIS_LOD_M, |p, v| p.debris_lod_m = v);
        bind!(app, DEBRIS_BREAKS_PER_TICK, |p, v| p.debris_breaks_per_tick = to_u8(v));
        bind_rules(app);
        bind_debris(app);
    }
}

/// The `interact.rules.*` (`IN17b`), `interact.fire.*` (`IN17c1`, `IN17c2`), `interact.impact.*`
/// (`IN4a`) and `interact.noise.*` (`IN18a`) gameplay tunables.
fn bind_rules(app: &mut App) {
    bind!(app, RULES_EVALS_PER_TICK, |p, v| p.rules_evals_per_tick = u16::try_from(v).unwrap_or(u16::MAX));
    bind!(app, RULES_WET_THRESHOLD, |p, v| p.rules_wet_threshold = v);
    bind!(app, RULES_WET_TTL_S, |p, v| p.rules_wet_ttl_s = v);
    bind!(app, FIRE_SPREAD_RADIUS_M, |p, v| p.fire_spread_radius_m = v);
    bind!(app, FIRE_HEAT_PER_S, |p, v| p.fire_heat_per_s = v);
    bind!(app, FIRE_COOL_PER_S, |p, v| p.fire_cool_per_s = v);
    bind!(app, FIRE_JITTER, |p, v| p.fire_jitter = v);
    bind!(app, FIRE_WIND_BIAS, |p, v| p.fire_wind_bias = v);
    bind!(app, FIRE_WIND_REF_MPS, |p, v| p.fire_wind_ref_mps = v);
    bind!(app, FIRE_RAIN_DOUSE, |p, v| p.fire_rain_douse = v);
    bind!(app, FIRE_REGION_M, |p, v| p.fire_region_m = v);
    bind!(app, FIRE_BURNING_MAX, |p, v| p.fire_burning_max = u16::try_from(v).unwrap_or(u16::MAX));
    bind!(app, FIRE_SPREAD_CHECKS_PER_TICK, |p, v| {
        p.fire_spread_checks_per_tick = u16::try_from(v).unwrap_or(u16::MAX);
    });
    bind!(app, FIRE_DAMAGE_PER_S, |p, v| p.fire_damage_per_s = v);
    bind!(app, FIRE_LIGHTS_MAX, |p, v| p.fire_lights_max = u16::try_from(v).unwrap_or(u16::MAX));
    bind!(app, FIRE_LIGHT_RADIUS_M, |p, v| p.fire_light_radius_m = v);
    bind!(app, IMPACT_SPEED_MIN_MPS, |p, v| p.impact_speed_min_mps = v);
    bind!(app, IMPACT_IMPULSE_MIN_NS, |p, v| p.impact_impulse_min_ns = v);
    bind!(app, IMPACT_DAMAGE_PER_NS, |p, v| p.impact_damage_per_ns = v);
    bind!(app, IMPACT_HURTS_PEOPLE, |p, v| p.impact_hurts_people = v);
    bind!(app, IMPACT_BODY_SPEED_MIN_MPS, |p, v| p.impact_body_speed_min_mps = v);
    bind!(app, IMPACT_BODY_IMPULSE_MIN_NS, |p, v| p.impact_body_impulse_min_ns = v);
    bind!(app, IMPACT_BODY_DAMAGE_PER_NS, |p, v| p.impact_body_damage_per_ns = v);
    bind!(app, IMPACT_BODY_DAMAGE_MAX, |p, v| p.impact_body_damage_max = v);
    bind!(app, NOISE_MIN_SPEED_MPS, |p, v| p.noise_min_speed_mps = v);
    bind!(app, NOISE_REF_SPEED_MPS, |p, v| p.noise_ref_speed_mps = v);
    bind!(app, NOISE_SPEED_MUL_MAX, |p, v| p.noise_speed_mul_max = v);
    bind!(app, NOISE_MERGE_S, |p, v| p.noise_merge_s = v);
    bind!(app, NOISE_PER_TICK_MAX, |p, v| p.noise_per_tick_max = u16::try_from(v).unwrap_or(u16::MAX));
    bind!(app, NOISE_REVEAL_M, |p, v| p.noise_reveal_m = v);
    bind!(app, NOISE_DOOR_REACH_M, |p, v| p.noise_door_reach_m = v);
    bind!(app, NOISE_BASH_REACH_M, |p, v| p.noise_bash_reach_m = v);
    bind!(app, NOISE_LOCKPICK_REACH_M, |p, v| p.noise_lockpick_reach_m = v);
    bind!(app, NOISE_MATERIAL_REF_M, |p, v| p.noise_material_ref_m = v);
    bind!(app, BASH_WINDUP_S, |p, v| p.bash_windup_s = v);
    bind!(app, BASH_RECOVER_S, |p, v| p.bash_recover_s = v);
    bind!(app, BASH_REACH_M, |p, v| p.bash_reach_m = v);
    bind!(app, BLOW_LOW_M, |p, v| p.blow_low_m = v);
    bind!(app, USE_GRIP_BLEND_S, |p, v| p.use_grip_blend_s = v);
    bind!(app, USE_KEEP_MAX_WRIST_DEG, |p, v| p.use_keep_max_wrist_deg = v);
    bind!(app, USE_DROP_VELOCITY_MUL, |p, v| p.use_drop_velocity_mul = v);
    bind!(app, USE_ALIGN_MPS, |p, v| p.use_align_mps = v);
    bind!(app, USE_ALIGN_TURN_DPS, |p, v| p.use_align_turn_dps = v);
    bind!(app, POSE_BLEND_S, |p, v| p.pose_blend_s = v);
    bind!(app, CARRY_PRESENT_BLEND_S, |p, v| p.carry_present_blend_s = v);
    bind!(app, USE_BONES_WAIT_S, |p, v| p.use_bones_wait_s = v);
    bind!(app, USE_REACH_S, |p, v| p.use_reach_s = v);
    bind!(app, USE_LET_GO_HALFLIFE_S, |p, v| p.use_let_go_halflife_s = v);
    bind!(app, USE_STAND_BACK_M, |p, v| p.use_stand_back_m = v);
    bind!(app, USE_CLIP_BLEND_S, |p, v| p.use_clip_blend_s = v);
    bind!(app, USE_BODY_REACH_SHARE, |p, v| p.use_body_reach_share = v);
    bind!(app, USE_STAND_SHARE, |p, v| p.use_stand_share = v);
    bind!(app, USE_TRUNK_REACH_M, |p, v| p.use_trunk_reach_m = v);
    bind!(app, USE_STAND_MAX_M, |p, v| p.use_stand_max_m = v);
    bind!(app, USE_STAND_WITHIN_M, |p, v| p.use_stand_within_m = v);
    bind!(app, USE_STAND_TURN_DEG, |p, v| p.use_stand_turn_deg = v);
    bind!(app, USE_ROUND_MPS, |p, v| p.use_round_mps = v);
    bind!(app, USE_TURN_IN_M, |p, v| p.use_turn_in_m = v);
    bind!(app, USE_FOLLOW_GAIN, |p, v| p.use_follow_gain = v);
    bind!(app, ACTIVITY_STEP_TIMEOUT_S, |p, v| p.activity_step_timeout_s = v);
    bind!(app, ACTIVITY_FIND_M, |p, v| p.activity_find_m = v);
    bind!(app, ACTIVITY_FIND_WAIT_S, |p, v| p.activity_find_wait_s = v);
    bind!(app, ACTIVITY_FIND_EVERY_S, |p, v| p.activity_find_every_s = v);
    bind!(app, ACTIVITY_WAY_MAX_S, |p, v| p.activity_way_max_s = v);
    bind!(app, ACTIVITY_APART_M, |p, v| p.activity_apart_m = v);
    bind!(app, HOME_NEAR_M, |p, v| p.home_near_m = v);
}

/// The `interact.focus.*` tunables (stable focus, hold list, commit hold, list lint).
fn bind_focus(app: &mut App) {
    bind!(app, FOCUS_HOLD_S, |p, v| p.focus_hold_s = v);
    bind!(app, FOCUS_COMMIT_HOLD_S, |p, v| p.focus_commit_hold_s = v);
    bind!(app, LADDER_SPEED_MPS, |p, v| p.ladder_speed_mps = v);
    bind!(app, LADDER_DOWN_MUL, |p, v| p.ladder_down_mul = v);
    bind!(app, LADDER_ENTER_S, |p, v| p.ladder_enter_s = v);
    bind!(app, LADDER_EXIT_S, |p, v| p.ladder_exit_s = v);
    bind!(app, LADDER_END_M, |p, v| p.ladder_end_m = v);
    bind!(app, LINK_MAX_STEPS, |p, v| p.link_max_steps = to_u8(v));
    bind!(app, MOTION_ENABLED, |p, v| p.motion_enabled = v);
    bind!(app, MOTION_MOVE_S, |p, v| p.motion_move_s = v);
    bind!(app, FOCUS_LIST_WARN_ROWS, |p, v| p.focus_list_warn_rows = to_u8(v));
    bind!(app, FOCUS_POINT_PX_PER_ROW, |p, v| p.focus_point_px_per_row = v);
    bind!(app, FOCUS_POINT_STICK_ROWS_PER_S, |p, v| p.focus_point_stick_rows_per_s = v);
    bind!(app, FOCUS_SWITCH_MARGIN, |p, v| p.focus_switch_margin = v);
    bind!(app, FOCUS_SWITCH_S, |p, v| p.focus_switch_s = v);
}

/// What the shell reports to the host's AI and crime: noises ([`noise`]) and lasting changes ([`world_change`]).
fn build_reports(app: &mut App) {
    rules::build(app);
    fire::build(app);
    states::build(app);
    bash::build(app);
    noise::build(app);
    world_change::build(app);
}

/// The `interact.debris.*` presentation tunables and, with the `physics` feature, the debris systems.
fn bind_debris(app: &mut App) {
    bind!(app, DEBRIS_AWAKE_MAX, |p, v| p.debris_awake_max = u16::try_from(v).unwrap_or(u16::MAX));
    bind!(app, DEBRIS_FADE_S, |p, v| p.debris_fade_s = v);
    bind!(app, DEBRIS_SINK_S, |p, v| p.debris_sink_s = v);
    bind!(app, DEBRIS_SPEED_MPS, |p, v| p.debris_speed_mps = v);
    bind!(app, DEBRIS_SPREAD, |p, v| p.debris_spread = v);
    #[cfg(feature = "physics")]
    debris::build(app);
    #[cfg(feature = "physics")]
    door_body::build(app);
    #[cfg(feature = "physics")]
    motion::build(app);
    #[cfg(feature = "physics")]
    furniture::build(app);
    #[cfg(feature = "physics")]
    home::build(app);
}

/// Run condition of the registers: an index change or a rest state none of them has read.
fn any_registered(
    mut changes: MessageReader<IndexChange>,
    mut doors: MessageReader<DoorRest>,
    mut lights: MessageReader<LightRest>,
    mut breaks: MessageReader<DestructRest>,
) -> bool {
    // All four are read to their end, so that none asks twice.
    changes.read().count() + doors.read().count() + lights.read().count() + breaks.read().count() > 0
}

/// The settings with `tick_hz` from the fixed timestep (the settings' own without one).
#[allow(clippy::cast_possible_truncation)]
fn effective_params(settings: &InteractionSettings, fixed: Option<&Time<Fixed>>) -> InteractParams {
    let mut p = settings.0;
    if let Some(step) = fixed.map(|f| f.timestep().as_secs_f64()).filter(|s| *s > 0.0) {
        p.tick_hz = (1.0 / step) as f32;
    }
    p
}

/// The `Update` systems with nothing to do but answer a [`UseApproved`].
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct UseReaders;

/// The seats' two `FixedUpdate` steps, around the action step.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct SeatedRun;

/// Rebinds the claim table when the settings or the fixed rate changed.
fn sync_params(
    settings: Res<InteractionSettings>,
    fixed: Option<Res<Time<Fixed>>>,
    mut claims: ResMut<InteractionClaims>,
) {
    let p = effective_params(&settings, fixed.as_deref());
    if *claims.0.params() != p {
        claims.0.set_params(p);
    }
}

/// Orders invalidations by subject then reason (neither is `Ord` in the core).
fn invalidation_key(m: &InvalidateClaims) -> (u8, u128, u128, u16, u8) {
    let (kind, a, b, c) = match m.subject {
        Subject::User(sf_interaction::UserKey::Actor(k)) => (0, 0, k.0, 0),
        Subject::User(sf_interaction::UserKey::Player(k)) => (0, 1, k.0, 0),
        Subject::Slot(s) => (1, 0, s.placement.0, u16::from(s.slot)),
        Subject::Owner(p) => (2, 0, p.0, 0),
    };
    let reason = match m.reason {
        InvalidReason::Preempted => 0,
        InvalidReason::LeaseExpired => 1,
        InvalidReason::OwnerDestroyed => 2,
        InvalidReason::OwnerMoved => 3,
        InvalidReason::OwnerUnloaded => 4,
        InvalidReason::SlotDisabled => 5,
        InvalidReason::UserDied => 6,
        InvalidReason::UserKnockedDown => 7,
        InvalidReason::UserLeftWorldspace => 8,
    };
    (kind, a, b, c, reason)
}

/// The slot a request needs resident, if any.
fn needs_slot(op: &Op) -> Option<SlotRef> {
    match op {
        Op::Claim { slot, .. } | Op::Enqueue { slot, .. } => Some(*slot),
        _ => None,
    }
}

/// One fixed tick of the claim table (module docs, steps 1-4).
#[allow(clippy::too_many_arguments, clippy::needless_pass_by_value)]
fn step(
    mut tick: ResMut<InteractionTick>,
    mut claims: ResMut<InteractionClaims>,
    mut index: ResMut<InteractionIndex>,
    mut frames: ResMut<InteractionFrames>,
    mut defs: ResMut<InteractionDefs>,
    mut index_in: MessageReader<IndexChange>,
    mut invalidate_in: MessageReader<InvalidateClaims>,
    mut requests_in: MessageReader<ClaimRequest>,
    mut changed: MessageWriter<ClaimChanged>,
    mut answered: MessageWriter<ClaimAnswered>,
) {
    tick.0 = tick.0.plus(1);
    let now = tick.0;
    let claims = &mut claims.0;
    let index = &mut index.0;

    // 1. Index changes, by placement (stable: send order per placement).
    let mut edits: Vec<&IndexChange> = index_in.read().collect();
    edits.sort_by_key(|c| c.placement());
    for change in edits {
        match change {
            IndexChange::Insert { placement, def, object, owner, disabled } => {
                // A re-insert: holds on slots it switches off or drops end, then it counts as a move.
                let off: Vec<SlotRef> = claims
                    .held_slots(*placement)
                    .filter(|s| disabled.contains(&s.slot) || usize::from(s.slot) >= def.slots.len())
                    .collect();
                for slot in off {
                    claims.invalidate(Subject::Slot(slot), InvalidReason::SlotDisabled, now);
                }
                frames.moved(claims, *placement, object, now);
                frames.current.insert(*placement, *object);
                index.insert_placement(*placement, def, object, owner, |i| !disabled.contains(&i));
                defs.0.insert(*placement, Arc::clone(def));
            }
            IndexChange::Move { placement, object } => {
                frames.moved(claims, *placement, object, now);
                index.move_placement(*placement, object);
            }
            IndexChange::Remove { placement, reason } => {
                frames.current.remove(placement);
                frames.anchors.remove(placement);
                index.remove_placement(*placement);
                defs.0.remove(placement);
                claims.invalidate(Subject::Owner(*placement), *reason, now);
            }
        }
    }

    // 2. Invalidations, by subject then reason.
    let mut ends: Vec<InvalidateClaims> = invalidate_in.read().copied().collect();
    ends.sort_by_key(invalidation_key);
    for end in ends {
        claims.invalidate(end.subject, end.reason, now);
    }

    // 3. The batch; claims on slots that aren't resident are refused here.
    let requests: Vec<Request> = requests_in.read().map(|r| r.0.clone()).collect();
    let mut results: Vec<Result<Granted, Refusal>> = vec![Err(Refusal::Disabled); requests.len()];
    let (live, batch): (Vec<usize>, Vec<Request>) = requests
        .iter()
        .enumerate()
        .filter(|(_, r)| needs_slot(&r.op).is_none_or(|s| index.get(s).is_some()))
        .map(|(i, r)| (i, r.clone()))
        .unzip();
    for (i, result) in live.into_iter().zip(claims.apply_batch(&batch, now)) {
        results[i] = result;
    }

    // 4. Leases; then the anchors follow the holds the tick changed.
    claims.tick(now);
    frames.reconcile(claims);

    answered.write_batch(
        requests.into_iter().zip(results).map(|(request, result)| ClaimAnswered { tick: now, request, result }),
    );
    changed.write_batch(claims.drain_events().map(ClaimChanged));
}
