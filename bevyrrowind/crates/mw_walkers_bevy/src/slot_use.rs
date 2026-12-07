//! An NPC uses a chair (`AI14d`, `docs/specs/ai-slots.md` section 4): the walker host of the
//! `sf_ai::slot_use` steps under a serving [`DirectiveKind::UseNear`]. Walkers are not action
//! characters, so this host carries out the steps' goals on the walker's own body: the claim table
//! and slot index are the interaction shell's (`sf_interaction_bevy`), the pose plays on the
//! humanoid graph's full-body montage slot as the player avatar plays its action clips
//! (`mw_player_bevy/src/avatar.rs` `start` / `stop`).
//!
//! **Canonical technique:** UE5 Smart Objects (find, claim, move to the slot, mark occupied, run
//! the behaviour, release on end or abort), the walker's body as the behaviour.
//!
//! - **User.** Each walker serving a `UseNear` gets an `InteractionUser` (`UserKey::Actor`, its
//!   script handle, the NPC user tag [`NPC_USER_TAG`]); its claim priority follows the serving
//!   directive's source ([`ClaimTier::of`]: record ambient, schedule, script and quest).
//! - **Pick.** `sf_interaction::npc::pick_slot` around the directive's place and radius, only
//!   slots whose **own** clip family the body's graph can loop (`SeatClipSets` with no fallback
//!   family: a bed is never "used" with chair clips; `AI14c` counts them on the real content). The
//!   check sits in the `terms` lookup, which sees the slot's reference: the index entry the
//!   `playable` predicate sees carries no clip family.
//! - **Walk.** The entrance nearest the feet whose approach point is on the navmesh, as a
//!   [`NavCorridor`] goal; progress renews the claim's lease; arrival asks `Occupy`. No entrance or
//!   no path: the use releases and seeks again after `ai.slots.repick_s`.
//! - **Pose.** Enter: the feet move from the approach point onto the slot frame over the enter
//!   clip (else `ai.slots.pose_blend_s`, the `PoseBlend` fallback), facing the slot; then the loop
//!   (`LOOP_FOREVER`, restarted if a clip without a loop range ends). While posed the mover is
//!   pinned there (no walk, no avoidance steering) and [`DirectiveDrive`] owns the actor, so the
//!   wander stays paused; the NPC keeps its senses (not `Held`: that would make it `Dormant`).
//!   Exit: the exit clip (none when pre-empted), then the feet move to the exit entrance (the
//!   entry side first, `pick_exit`), and the claim is released.
//! - **End.** The directive's `until`, a schedule edge or its removal ends the use; a reaction
//!   owning the actor or a directive pushed above it pre-empts it (out at once). Demotion to tier
//!   0 drops the use; removing [`WalkerSlotUse`] (demotion, despawn) releases its claim.
//! - **Asleep** (`AI14e`, ai.md "Asleep"). Lying in a bed (the slot's clip family is
//!   [`SLEEP_FAMILY`]) the NPC falls asleep once its pose settles (`Awareness::fall_asleep`: no
//!   sight; only loud noise, touch and damage wake it). It wakes (groggy) when it starts to get
//!   up, and when the use is removed. Woken by a stimulus it stays awake in the bed until the use
//!   ends or a reaction pre-empts it; it does not fall asleep again in the same use.
//!
//! Not saved: claims are not, and the directive re-picks on its first serve after a load.
//! Not built here: the chair's collider is not a contact exception for the seated capsule
//! (physics); in the game a seat's collision may push a seated NPC off its frame.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use bevy_time::prelude::*;
use sf_action::SlotKey;
use sf_ai::slot_use::{BodyEvent, ClaimAnswer, ClaimAsk, PickKind, SlotGoal, SlotInput, SlotPhase, SlotPick, SlotStop, SlotUse};
use sf_ai::{DirectiveId, DirectiveKind, DirectiveSource, FaceTarget};
use sf_ai_bevy::{AiActor, AiAwareness, AiDirectives, AiExecSettings, AiLogicalBody, AiPerceptClock, AiSlotSettings, ClaimTier};
use sf_anim_bevy::Animator;
use sf_anim_graph::slot::LOOP_FOREVER;
use sf_anim_graph::{MontageClip, SlotRequest};
use sf_controller::LocomotionIntent;
use sf_controller_bevy::{Dormant, MoveIntent, Mover};
use sf_coords::WorldPos;
use sf_interaction_bevy::sf_interaction::npc::{PickOp, PickQuery, pick_slot};
use sf_interaction_bevy::sf_interaction::{
    Entrance, Frame, Granted, Hold, Op, Request, Side, SlotDef, SlotRef, SlotTerms, SlotUser, TagFilter, TagId, UserKey,
    pick_entrance, pick_exit, to_local,
};
use sf_interaction_bevy::{
    ClaimAnswered, ClaimRequest, InteractionClaims, InteractionDefs, InteractionFrames, InteractionIndex, InteractionSettings,
    InteractionUser, SeatClipSets,
};
use sf_nav::DEFAULT_EXTENT;
use sf_nav_bevy::{NavCorridor, NavMeshes, NavQueries};
use sf_script::Handle;
use sf_sky_bevy::GameClock;
use sf_records::RecordId;
use sf_world::{Location, PlacementId};

use crate::directive_drive::DirectiveDrive;
use crate::lead_in::{Lead, LeadIns, LeadPlan};
use crate::reaction::Reaction;
use crate::walkers::{ActorSpace, Walker, clear_corridor_goal};

/// The user tag of every NPC slot user: the slots' `users` filters (Morrowind's swing doors) test
/// it. The same string as `mw_interaction::defs::USER_NPC` (a data name, not a tunable).
pub const NPC_USER_TAG: &str = "npc";

/// The clip family of lying in a bed: its user sleeps (module docs, "Asleep"). The same string as
/// the Morrowind bed def's lie slot (`mw_interaction::defs`; a data name, not a tunable).
pub const SLEEP_FAMILY: &str = "bed.lie";

/// The humanoid graph's full-body montage slot (`mw_graphs::build::slots::FULL`).
const POSE_SLOT: &str = mw_graphs::build::slots::FULL;

/// A walker's slot use under its serving `UseNear` (module docs). Not saved.
#[derive(Component, Debug)]
#[allow(clippy::struct_excessive_bools, reason = "independent flags of one use's steps (sleep, lead-in, undo, re-approach)")]
pub struct WalkerSlotUse {
    directive: DirectiveId,
    key: UserKey,
    priority: u8,
    state: SlotUse<SlotRef>,
    /// What the body reports at the next step.
    event: BodyEvent,
    /// The entrance it walks to, then entered by.
    entry: Option<Entrance>,
    /// Where the last lease renewal stood (approach progress).
    renewed_at: Option<WorldPos>,
    pose: Option<Pose>,
    /// This use put its user to sleep (a bed): getting up or the use's removal wakes it.
    asleep: bool,
    /// `IN9b` ([`crate::lead_in`]): the lead-in (or its undo) under way, whether this entry looked for one, the
    /// undo to run after the exit, and whether the lead under way is that undo.
    lead: Option<Lead>,
    lead_checked: bool,
    undo: Option<(PlacementId, RecordId)>,
    undoing: bool,
    /// `IN9b2`: the lead-in found on the approach (started on arrival), the stand spot it runs from (feet, yaw),
    /// the corridor goal of a walk outside the claim's approach (to the spot, or back to the moved entrance), and
    /// whether the walker still has to walk to the moved entrance after its lead-in.
    plan: Option<LeadPlan>,
    stand: Option<(Vec3, f32)>,
    walk: Option<Vec3>,
    reapproach: bool,
}

impl WalkerSlotUse {
    fn new(directive: DirectiveId, key: UserKey, priority: u8, now_s: f64) -> Self {
        Self {
            directive,
            key,
            priority,
            state: SlotUse::new(now_s),
            event: BodyEvent::None,
            entry: None,
            renewed_at: None,
            pose: None,
            asleep: false,
            lead: None,
            lead_checked: false,
            undo: None,
            undoing: false,
            plan: None,
            stand: None,
            walk: None,
            reapproach: false,
        }
    }

    /// Wakes the user this use put to sleep (a no-op otherwise, or when a stimulus woke it).
    fn wake(&mut self, awareness: Option<&mut AiAwareness>, tick: u64) {
        if std::mem::take(&mut self.asleep)
            && let Some(a) = awareness
        {
            a.0.wake(tick);
        }
    }

    /// Where the use is.
    #[must_use]
    pub fn phase(&self) -> SlotPhase<SlotRef> {
        self.state.phase()
    }

    /// The directive it serves.
    #[must_use]
    pub fn directive(&self) -> DirectiveId {
        self.directive
    }
}

/// The body's pose while it enters, holds or leaves a slot.
#[derive(Clone, Debug)]
struct Pose {
    slot: SlotRef,
    /// The slot frame (world).
    frame: Frame,
    side: Side,
    clips: PoseClips,
    /// Where the feet started this part (enter: the approach point; exit: the slot frame).
    from: Vec3,
    /// The exit point (set when the exit starts).
    to: Option<Vec3>,
    /// Seconds into this part, and its length.
    t: f32,
    len: f32,
    part: Part,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Enter,
    Hold,
    Exit,
}

/// The montage clip indices of one slot's set on the body's graph.
#[derive(Clone, Copy, Debug, Default)]
struct PoseClips {
    enter: Option<(u16, f32)>,
    seated: Option<u16>,
    exit: Option<(u16, f32)>,
}

/// The seat clips a body's graph holds: its clip sets with no fallback family, and each seat
/// clip's index and length.
pub(crate) struct BodySeats {
    sets: SeatClipSets,
    clips: Vec<(SlotKey, u16, f32)>,
}

impl BodySeats {
    pub(crate) fn of(animator: &Animator) -> Self {
        let asset = &animator.asset;
        // The clip sets index only names under the naming contract (`seat.<family>.b<band>.<part>`,
        // and beds and counters once theirs are baked); every other slot clip is skipped there.
        let names = &asset.graph.slot_clips;
        let sets = SeatClipSets::from_names(names.iter().map(|(name, _)| name.as_str()), NO_FALLBACK);
        let clips = names
            .iter()
            .map(|(name, index)| {
                let len = asset.clips.get(usize::from(*index)).map_or(0.0, |c| c.duration);
                (SlotKey::of(name), *index, len)
            })
            .collect();
        Self { sets, clips }
    }

    fn clip(&self, key: Option<SlotKey>) -> Option<(u16, f32)> {
        let key = key?;
        self.clips.iter().find(|(k, _, _)| *k == key).map(|(_, i, len)| (*i, *len))
    }

    /// Whether the body can use `def` (the pick's playability check, `AI14h`'s verb).
    pub(crate) fn plays(&self, def: &SlotDef) -> bool {
        self.pose(def, Side::Front).is_some()
    }

    /// The slot's own family's set at its band, when it has a loop (module docs, "Pick").
    fn pose(&self, def: &SlotDef, side: Side) -> Option<PoseClips> {
        let set = self.sets.resolve(&def.clips.0, band_cm(def.band))?;
        let seated = self.clip(set.seated())?.0;
        Some(PoseClips { enter: self.clip(set.enter(side)), seated: Some(seated), exit: self.clip(set.exit(side)) })
    }
}

/// No family carries this name: `resolve` answers from the slot's own family only.
const NO_FALLBACK: &str = "";

/// `sf_interaction_bevy/src/seat.rs` `band_cm` (private there): a band in metres as whole cm.
pub(crate) fn band_cm(band: f32) -> u16 {
    let cm = (band * 100.0).round();
    if cm.is_nan() || cm <= 0.0 {
        0
    } else if cm >= f32::from(u16::MAX) {
        u16::MAX
    } else {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "in range and whole")]
        let v = cm as u16;
        v
    }
}

/// `sf_interaction_bevy/src/seat.rs` `yaw_of`: facing of a world rotation (yaw 0 faces +Z).
fn yaw_of(rotation: Quat) -> f32 {
    let f = rotation * Vec3::Z;
    f.x.atan2(f.z)
}

fn world_pos(p: Vec3) -> WorldPos {
    WorldPos::from_f64(p.as_dvec3())
}

pub(crate) fn point_in(object: &Frame, local: Vec3) -> Vec3 {
    object.translation + object.rotation * local
}

/// The claim priority of a directive from `source`.
pub(crate) fn priority_of(source: DirectiveSource, settings: &InteractionSettings) -> u8 {
    let p = &settings.0;
    match ClaimTier::of(source) {
        ClaimTier::Ambient => p.priority_ambient,
        ClaimTier::Schedule => p.priority_schedule,
        ClaimTier::Quest => p.priority_quest,
    }
}

pub(crate) fn npc_tags() -> impl Iterator<Item = TagId> {
    std::iter::once(TagId::of(NPC_USER_TAG))
}

/// The answers to this tick's `Claim` / `Enqueue` requests, by user.
fn claim_answers(answered: &mut MessageReader<ClaimAnswered>) -> BTreeMap<UserKey, ClaimAnswer> {
    let mut answers = BTreeMap::new();
    for a in answered.read() {
        if !matches!(a.request.op, Op::Claim { .. } | Op::Enqueue { .. }) {
            continue;
        }
        let answer = match a.result {
            Ok(Granted::Claimed) => ClaimAnswer::Claimed,
            Ok(Granted::Queued { .. }) => ClaimAnswer::Queued,
            Ok(Granted::Done) => continue,
            Err(_) => ClaimAnswer::Refused,
        };
        answers.insert(a.request.user, answer);
    }
    answers
}

/// The interaction shell's state a use reads.
struct Shell<'a> {
    claims: &'a InteractionClaims,
    index: &'a InteractionIndex,
    defs: &'a InteractionDefs,
    frames: &'a InteractionFrames,
    meshes: Option<&'a NavMeshes>,
}

impl Shell<'_> {
    fn def_slot(&self, slot: SlotRef) -> Option<&SlotDef> {
        self.defs.get(slot.placement)?.slots.get(usize::from(slot.slot))
    }

    fn terms(&self, slot: SlotRef) -> Option<SlotTerms> {
        let def = self.def_slot(slot)?;
        let mut terms = SlotTerms::of(def, self.claims.0.params());
        terms.enabled = self.index.0.get(slot).is_some();
        Some(terms)
    }

    fn object(&self, slot: SlotRef) -> Option<&Frame> {
        self.frames.current(slot.placement)
    }

    /// Whether a world point is on the walker's navmesh (no navmesh resource: yes).
    fn on_navmesh(&self, nav: Option<&NavCorridor>, ws: &ActorSpace, p: Vec3) -> bool {
        let (Some(meshes), Some(nav)) = (self.meshes, nav) else { return self.meshes.is_none() };
        meshes.0.nearest(&Location::new(ws.0.clone(), world_pos(p)), nav.class, DEFAULT_EXTENT, &nav.filter).is_some()
    }
}

/// Where a [`walk`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Walking {
    On,
    Arrived,
    /// No path: the goal is cleared.
    Failed,
}

/// Walks the corridor to `to` (`IN9b2`: a use's stand spot, the moved entrance), setting the goal once (`goal`).
fn walk(nav: &mut NavCorridor, queries: Option<&mut NavQueries>, space: &ActorSpace, goal: &mut Option<Vec3>, to: Vec3, feet: Vec3, arrive_m: f32) -> Walking {
    if *goal != Some(to) {
        *goal = Some(to);
        nav.set_goal(Location::new(space.0.clone(), world_pos(to)));
        return Walking::On;
    }
    let state = if nav.failed.is_some() {
        Walking::Failed
    } else if nav.is_arrived() || (to - feet).with_y(0.0).length() <= arrive_m {
        Walking::Arrived
    } else {
        return Walking::On;
    };
    clear_corridor_goal(nav, queries);
    *goal = None;
    state
}

/// Pins the feet at `at` facing `yaw`, still (a move outside the tick step: snapped).
fn pin(mover: &mut Mover, intent: &mut MoveIntent, at: Vec3, yaw: f32) {
    mover.loco.position = world_pos(at);
    mover.loco.motion.yaw = yaw;
    mover.loco.motion.facing_goal = yaw;
    mover.loco.motion.velocity = Vec3::ZERO;
    mover.loco.motion.acceleration = Vec3::ZERO;
    mover.loco.motion.angular_velocity = 0.0;
    mover.snap();
    intent.0 = LocomotionIntent { desired_facing: Some(yaw), ..LocomotionIntent::IDLE };
}

fn play(animator: &mut Animator, clip: u16, loops: u32, blend: f32) {
    let asset = animator.asset.clone();
    let Some(slot) = asset.graph.slot(POSE_SLOT) else { return };
    let req = SlotRequest { loops, blend_in: blend, blend_out: blend, ..SlotRequest::new(MontageClip::Bound(clip)) };
    if let Err(e) = animator.instance.play_slot(&asset.binding(), slot, req) {
        bevy_log::warn_once!("slot use: a pose clip did not start ({e})");
    }
}

fn stop(animator: &mut Animator, blend: f32) {
    let asset = animator.asset.clone();
    if let Some(slot) = asset.graph.slot(POSE_SLOT) {
        animator.instance.stop_slot(&asset.binding(), slot, blend);
    }
}

/// Whether the pose slot plays nothing (a loop without a loop range played out).
fn idle(animator: &Animator) -> bool {
    animator.asset.graph.slot(POSE_SLOT).is_some_and(|slot| animator.instance.montage(slot).is_none())
}

/// `FixedUpdate`, after `drive_directives` and before the wander drive: steps each walker's slot use
/// and carries out its goal (module docs). Runs only with the interaction shell's claim table.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::too_many_lines, clippy::type_complexity)]
pub(crate) fn drive_slot_uses(
    time: Res<Time>,
    (clock, percept): (Option<Res<GameClock>>, Option<Res<AiPerceptClock>>),
    store: Res<AiDirectives>,
    (slots, exec): (Option<Res<AiSlotSettings>>, Option<Res<AiExecSettings>>),
    (interact, claims, index, defs, frames): (
        Res<InteractionSettings>,
        Res<InteractionClaims>,
        Res<InteractionIndex>,
        Res<InteractionDefs>,
        Res<InteractionFrames>,
    ),
    meshes: Option<Res<NavMeshes>>,
    mut queries: Option<ResMut<NavQueries>>,
    mut answered: MessageReader<ClaimAnswered>,
    mut out: MessageWriter<ClaimRequest>,
    mut commands: Commands,
    mut actors: Query<(
        (Entity, &AiActor, &ActorSpace, &mut Mover, &mut MoveIntent, &mut DirectiveDrive),
        (Option<&mut NavCorridor>, Option<&mut WalkerSlotUse>, Option<&InteractionUser>, Option<&mut Walker>, Option<&Reaction>),
        (Has<AiLogicalBody>, Has<Dormant>, Option<&mut AiAwareness>),
    )>,
    mut animators: Query<&mut Animator>,
    mut leads: LeadIns,
) {
    let refused = leads.refused();
    let tick = percept.map_or(0, |c| c.tick);
    let now_s = clock.map_or(0.0, |c| {
        #[allow(clippy::cast_precision_loss, reason = "game milliseconds: exact below 2^53")]
        let s = c.now.0 as f64 / 1000.0;
        s
    });
    let slots = slots.map_or_else(AiSlotSettings::default, |s| *s);
    let (arrive_m, progress_m) = exec.map_or((0.15, 0.25), |e| (e.config.arrive_dist_m, e.config.progress_min_m));
    let dt = time.delta_secs();
    let answers = claim_answers(&mut answered);
    let shell = Shell { claims: &claims, index: &index, defs: &defs, frames: &frames, meshes: meshes.as_deref() };
    for ((entity, actor, space, mut mover, mut intent, mut drive), (mut nav, use_, user, mut walker, reaction), (logical, dormant, mut awareness)) in
        &mut actors
    {
        let key = UserKey::Actor(actor.0);
        if logical {
            // Tier 0 holds no claims: the use ends; removing it releases the claim.
            if let Some(lead) = use_.as_ref().and_then(|u| u.lead.as_ref()) {
                leads.stop(&mut commands, entity, lead);
            }
            if use_.is_some() {
                if let Some(mut a) = mover.animator.and_then(|a| animators.get_mut(a).ok()) {
                    stop(&mut a, 0.0);
                }
                commands.entity(entity).remove::<WalkerSlotUse>();
            }
            drive.slot_owns = false;
            continue;
        }
        if dormant {
            continue;
        }
        let stack = store.get(actor.0);
        let serving = stack.and_then(|s| s.serving()).and_then(|d| match &d.spec.kind {
            DirectiveKind::UseNear { place, radius, want } => Some((d.id, place.clone(), *radius, want.clone(), d.spec.source)),
            _ => None,
        });
        let owned = reaction.is_some_and(Reaction::owns);
        let Some(mut u) = use_ else {
            drive.slot_owns = false;
            if let Some((id, _, _, _, source)) = &serving
                && !owned
            {
                let priority = priority_of(*source, &interact);
                commands.entity(entity).insert(WalkerSlotUse::new(*id, key, priority, now_s));
                if user.is_none_or(|u| u.priority != priority) {
                    commands.entity(entity).insert(InteractionUser {
                        user: key,
                        actor: Handle(actor.0.0),
                        priority,
                        tags: npc_tags().collect(),
                    });
                }
            }
            continue;
        };
        let u = &mut *u;
        let stop_now = match &serving {
            Some((id, ..)) if *id == u.directive => owned.then_some(SlotStop::Preempted),
            // Pushed over (still on the stack): out at once; gone: its end.
            _ if stack.is_some_and(|s| s.get(u.directive).is_some()) => Some(SlotStop::Preempted),
            _ => Some(SlotStop::Ended),
        };
        let held = claims.0.hold(key).is_some();
        let mut answer = answers.get(&key).copied();
        if answer.is_none()
            && let SlotPhase::Queued { slot, .. } = u.state.phase()
            && claims.0.hold(key) == Some(Hold::Claim(slot))
        {
            // A ticket promoted to the claim (the queue's head when the holder left).
            answer = Some(ClaimAnswer::Claimed);
        }
        let input = SlotInput { now_s, stop: stop_now, answer, held, body: std::mem::take(&mut u.event) };
        let animator = mover.animator;
        let seats = animator.and_then(|a| animators.get(a).ok()).map(BodySeats::of);
        let priority = u.priority;
        let pick = || {
            let (_, place, radius, want, _) = serving.as_ref()?;
            let seats = seats.as_ref()?;
            let filter = TagFilter { all: want.all.iter().map(|t| TagId::of(t)).collect(), ..TagFilter::default() };
            let tags: Vec<TagId> = npc_tags().collect();
            let q = PickQuery {
                near: place.pos.to_f64().as_vec3(),
                radius: *radius,
                want: &filter,
                user: SlotUser { tags: &tags, need: None },
                key,
                priority,
            };
            // Playability sits in the terms lookup (module docs, "Pick").
            let terms = |r: SlotRef| shell.def_slot(r).filter(|d| seats.plays(d)).and_then(|_| shell.terms(r));
            let p = pick_slot(&shell.index.0, &shell.claims.0, &q, terms, |_| true)?;
            let kind = match p.op {
                PickOp::Claim => PickKind::Claim,
                PickOp::Enqueue => PickKind::Enqueue,
            };
            Some(SlotPick { slot: p.slot, kind })
        };
        let outs = u.state.step(&input, f64::from(slots.repick_s), pick);
        if let Some(ask) = outs.ask {
            let op = match ask {
                ClaimAsk::Claim(slot) | ClaimAsk::Enqueue(slot) => shell.terms(slot).map(|terms| {
                    let tags = npc_tags().collect();
                    if matches!(ask, ClaimAsk::Claim(_)) { Op::Claim { slot, terms, tags } } else { Op::Enqueue { slot, terms, tags } }
                }),
                ClaimAsk::Occupy(slot) => Some(Op::Occupy { slot }),
                ClaimAsk::Renew => Some(Op::Renew),
                ClaimAsk::Release => Some(Op::Release),
            };
            if let Some(op) = op {
                out.write(ClaimRequest(Request { user: key, priority: u.priority, op }));
            }
        }
        let feet = mover.loco.position.to_f64().as_vec3();
        let mut anim = animator.and_then(|a| animators.get_mut(a).ok());
        match outs.goal {
            SlotGoal::Routine => {
                drive.slot_owns = false;
                u.entry = None;
                u.renewed_at = None;
            }
            SlotGoal::Approach(slot) => {
                drive.slot_owns = true;
                if let Some(w) = walker.as_deref_mut() {
                    w.release_held_intent();
                }
                let (Some(def), Some(object), Some(nav)) = (shell.def_slot(slot), shell.object(slot), nav.as_deref_mut()) else {
                    u.event = BodyEvent::NoEntrance;
                    continue;
                };
                if u.entry.is_none() {
                    let valid = |e: &Entrance| shell.on_navmesh(Some(nav), space, point_in(object, e.approach));
                    u.entry = pick_entrance(def, to_local(object, feet), valid);
                    let Some(e) = u.entry else {
                        u.event = BodyEvent::NoEntrance;
                        continue;
                    };
                    // `IN9b2`: a lead-in with a stand spot (on the navmesh) is walked to instead of the entrance.
                    u.plan = leads.plan(anim.as_deref(), slot, def.verb.verb);
                    u.lead_checked = false;
                    let seat = shell.index.0.get(slot).map(|r| r.world);
                    u.stand = u.plan.as_ref().and_then(|p| p.approach).zip(seat).map(|(a, s)| a.in_frame(&s)).filter(|(p, _)| shell.on_navmesh(Some(nav), space, *p));
                    let to = u.stand.map_or_else(|| point_in(object, e.approach), |(p, _)| p);
                    nav.set_goal(Location::new(space.0.clone(), world_pos(to)));
                    u.renewed_at = Some(mover.loco.position);
                }
                let target = u.stand.map_or_else(|| point_in(object, u.entry.expect("set above").approach), |(p, _)| p);
                if nav.failed.is_some() {
                    clear_corridor_goal(nav, queries.as_deref_mut());
                    u.entry = None;
                    u.event = BodyEvent::NoEntrance;
                } else if nav.is_arrived() || (target - feet).with_y(0.0).length() <= arrive_m {
                    clear_corridor_goal(nav, queries.as_deref_mut());
                    u.event = BodyEvent::Arrived;
                } else if u.renewed_at.is_none_or(|r| r.delta_f32(mover.loco.position).with_y(0.0).length() >= progress_m) {
                    u.renewed_at = Some(mover.loco.position);
                    u.event = BodyEvent::Progressed;
                }
            }
            SlotGoal::Enter(slot) => {
                drive.slot_owns = true;
                if u.walk.is_none()
                    && let Some(n) = nav.as_deref_mut()
                {
                    clear_corridor_goal(n, queries.as_deref_mut());
                }
                let (Some(def), Some(_), Some(world)) = (shell.def_slot(slot), u.entry, shell.index.0.get(slot).map(|e| e.world)) else {
                    // The slot left the index under us: the claim goes with it.
                    continue;
                };
                if u.pose.as_ref().is_none_or(|p| p.slot != slot) {
                    // `IN9b`: a use leads in first (the chair pulled out), the pose waits for it.
                    if !u.lead_checked {
                        u.lead_checked = true;
                        let plan = u.plan.take().or_else(|| leads.plan(anim.as_deref(), slot, def.verb.verb));
                        u.lead = plan.and_then(|p| {
                            let mut lead = leads.start(&mut commands, entity, anim.as_deref(), slot.placement, p.use_id, world.rotation)?;
                            lead.on_leave = p.on_leave;
                            Some(lead)
                        });
                        // Walked to the stand spot: back to the (moved) entrance after the lead, whatever it did.
                        u.reapproach = u.stand.take().is_some();
                    }
                    if let Some(lead) = u.lead.as_mut() {
                        if !leads.poll(&mut commands, entity, lead, &refused, shell.frames) {
                            let yaw = if u.reapproach {
                                leads.approach(lead.use_id()).map_or(mover.loco.motion.yaw, |a| a.in_frame(&world).1)
                            } else {
                                let toward = shell.object(slot).map_or(Vec3::Z, |o| o.translation - feet);
                                toward.x.atan2(toward.z)
                            };
                            pin(&mut mover, &mut intent, feet, yaw);
                            continue;
                        }
                        if lead.ran() {
                            u.undo = lead.on_leave.clone().map(|id| (lead.placement(), id));
                        }
                        // Over once the piece rested where the index has it: `world` is the moved slot frame.
                        u.lead = None;
                    }
                    // `IN9b2`: from the stand spot, to the moved chair's entrance (picked again on its frame).
                    if u.reapproach {
                        let (Some(object), Some(n)) = (shell.object(slot).copied(), nav.as_deref_mut()) else {
                            u.reapproach = false;
                            continue;
                        };
                        if u.walk.is_none() {
                            let valid = |e: &Entrance| shell.on_navmesh(Some(n), space, point_in(&object, e.approach));
                            let Some(e) = pick_entrance(def, to_local(&object, feet), valid) else {
                                u.reapproach = false;
                                continue;
                            };
                            u.entry = Some(e);
                        }
                        let to = point_in(&object, u.entry.expect("set above").approach);
                        match walk(n, queries.as_deref_mut(), space, &mut u.walk, to, feet, arrive_m) {
                            Walking::On => continue,
                            Walking::Arrived | Walking::Failed => u.reapproach = false,
                        }
                    }
                    let Some(entry) = u.entry else { continue };
                    let clips = seats.as_ref().and_then(|s| s.pose(def, entry.side)).unwrap_or_default();
                    let len = clips.enter.map_or(slots.pose_blend_s, |(_, len)| len.max(slots.pose_blend_s));
                    if let Some(a) = anim.as_deref_mut() {
                        match (clips.enter, clips.seated) {
                            (Some((clip, _)), _) => play(a, clip, 0, slots.pose_blend_s),
                            (None, Some(clip)) => play(a, clip, LOOP_FOREVER, slots.pose_blend_s),
                            (None, None) => {}
                        }
                    }
                    u.pose = Some(Pose { slot, frame: world, side: entry.side, clips, from: feet, to: None, t: 0.0, len, part: Part::Enter });
                }
                let pose = u.pose.as_mut().expect("set above");
                pose.t += dt;
                let k = (pose.t / pose.len.max(f32::EPSILON)).min(1.0);
                pin(&mut mover, &mut intent, pose.from.lerp(pose.frame.translation, k), yaw_of(pose.frame.rotation));
                if k >= 1.0 {
                    pose.part = Part::Hold;
                    if def.clips.0 == SLEEP_FAMILY
                        && let Some(a) = awareness.as_deref_mut()
                    {
                        a.0.fall_asleep();
                        u.asleep = true;
                    }
                    if pose.clips.enter.is_some()
                        && let (Some(a), Some(clip)) = (anim.as_deref_mut(), pose.clips.seated)
                    {
                        play(a, clip, LOOP_FOREVER, slots.pose_blend_s);
                    }
                    u.event = BodyEvent::Entered;
                }
            }
            SlotGoal::Hold(_) => {
                drive.slot_owns = true;
                if let Some(pose) = u.pose.as_ref() {
                    pin(&mut mover, &mut intent, pose.frame.translation, yaw_of(pose.frame.rotation));
                    if let (Some(a), Some(clip)) = (anim.as_deref_mut(), pose.clips.seated)
                        && idle(a)
                    {
                        play(a, clip, LOOP_FOREVER, slots.pose_blend_s);
                    }
                }
            }
            SlotGoal::Exit { slot, urgent } => {
                drive.slot_owns = true;
                // Getting up wakes a sleeper (a no-op after its first exit tick).
                u.wake(awareness.as_deref_mut(), tick);
                let Some(pose) = u.pose.as_mut() else {
                    // `IN9b`: the lead-in's undo (the chair pushed back) before the exit is reported; `IN9b2`: from
                    // its stand spot in the moved seat's frame, walked to first (off the navmesh, no path: from here).
                    if let Some((placement, undo)) = u.undo.clone() {
                        let seat = shell.index.0.get(slot).map(|e| e.world);
                        let spot = seat.zip(leads.approach(&undo)).map(|(w, a)| a.in_frame(&w)).filter(|(p, _)| shell.on_navmesh(nav.as_deref(), space, *p));
                        if let (Some((to, _)), Some(n)) = (spot, nav.as_deref_mut())
                            && walk(n, queries.as_deref_mut(), space, &mut u.walk, to, feet, arrive_m) == Walking::On
                        {
                            continue;
                        }
                        u.undo = None;
                        let rotation = seat.map_or(Quat::IDENTITY, |w| w.rotation);
                        u.lead = leads.start(&mut commands, entity, anim.as_deref(), placement, undo, rotation);
                        u.undoing = u.lead.is_some();
                        u.stand = spot;
                        if u.undoing {
                            continue;
                        }
                    }
                    // `IN9b`: a lead-in cut short stops where it is; an undo runs out before the exit is reported.
                    if let Some(lead) = u.lead.as_mut() {
                        if !u.undoing {
                            leads.stop(&mut commands, entity, lead);
                        } else if !leads.poll(&mut commands, entity, lead, &refused, shell.frames) {
                            let yaw = u.stand.map_or(mover.loco.motion.yaw, |(_, yaw)| yaw);
                            pin(&mut mover, &mut intent, feet, yaw);
                            continue;
                        }
                        u.lead = None;
                        u.undoing = false;
                    }
                    u.stand = None;
                    u.reapproach = false;
                    u.plan = None;
                    if let (Some(n), true) = (nav.as_deref_mut(), u.walk.take().is_some()) {
                        clear_corridor_goal(n, queries.as_deref_mut());
                    }
                    u.lead_checked = false;
                    u.event = BodyEvent::Exited;
                    continue;
                };
                if pose.part != Part::Exit {
                    let def = shell.def_slot(slot);
                    let object = shell.object(slot).copied();
                    let valid = |e: &Entrance| object.is_some_and(|o| shell.on_navmesh(nav.as_deref(), space, point_in(&o, e.approach)));
                    let exit = def.zip(object).and_then(|(d, o)| pick_exit(d, pose.side, valid).map(|e| point_in(&o, e.approach)));
                    let clip = if urgent { None } else { pose.clips.exit };
                    if let Some(a) = anim.as_deref_mut() {
                        match clip {
                            Some((clip, _)) => play(a, clip, 0, slots.pose_blend_s),
                            None => stop(a, slots.pose_blend_s),
                        }
                    }
                    pose.part = Part::Exit;
                    pose.from = pose.frame.translation;
                    pose.to = Some(exit.unwrap_or(pose.frame.translation));
                    pose.t = 0.0;
                    pose.len = if urgent { 0.0 } else { clip.map_or(slots.pose_blend_s, |(_, len)| len.max(slots.pose_blend_s)) };
                }
                pose.t += dt;
                let k = if pose.len > 0.0 { (pose.t / pose.len).min(1.0) } else { 1.0 };
                let to = pose.to.unwrap_or(pose.from);
                pin(&mut mover, &mut intent, pose.from.lerp(to, k), yaw_of(pose.frame.rotation));
                if k >= 1.0 {
                    if let Some(a) = anim.as_deref_mut() {
                        stop(a, slots.pose_blend_s);
                    }
                    u.pose = None;
                    u.entry = None;
                    u.lead_checked = false;
                    // `IN9b`: the lead-in's undo (the chair pushed back) runs before the exit is reported (above).
                    if u.undo.is_some() {
                        continue;
                    }
                    u.event = BodyEvent::Exited;
                    if let Some(w) = walker.as_deref_mut() {
                        w.driver.face(FaceTarget::Yaw(mover.loco.motion.yaw), 0.0);
                    }
                }
            }
            SlotGoal::None => {
                drive.slot_owns = false;
                commands.entity(entity).remove::<WalkerSlotUse>();
                if let Some(w) = walker.as_deref_mut() {
                    w.driver.face(FaceTarget::Yaw(mover.loco.motion.yaw), 0.0);
                }
            }
        }
    }
}

/// A removed use (demotion, despawn, its end) releases whatever its user may still hold.
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn release_on_remove(
    removed: On<Remove<WalkerSlotUse>>,
    mut uses: Query<(&mut WalkerSlotUse, Option<&mut AiAwareness>)>,
    percept: Option<Res<AiPerceptClock>>,
    messages: Option<ResMut<Messages<ClaimRequest>>>,
) {
    let Ok((mut u, awareness)) = uses.get_mut(removed.entity) else { return };
    u.wake(awareness.map(Mut::into_inner), percept.map_or(0, |c| c.tick));
    let Some(mut messages) = messages else { return };
    if matches!(u.state.phase(), SlotPhase::Seeking { .. } | SlotPhase::Done) {
        return;
    }
    messages.write(ClaimRequest(Request { user: u.key, priority: u.priority, op: Op::Release }));
}
