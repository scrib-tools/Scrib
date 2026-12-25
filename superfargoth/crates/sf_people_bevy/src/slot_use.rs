//! An NPC uses a chair (`AI14d`, `docs/specs/ai-slots.md` section 4): the walker host of the
//! `sf_ai::slot_use` steps under a serving [`DirectiveKind::UseNear`], or of the slot an activity wants
//! ([`SlotOrder`]). Walkers are not action
//! characters, so this host carries out the steps' goals on the walker's own body: the claim table
//! and slot index are the interaction shell's (`sf_interaction_bevy`), the pose plays on the
//! humanoid graph's full-body montage slot as the player avatar plays its action clips
//! (on its own full-body slot).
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
//! - **Walk.** The entrance nearest the feet the body can stand at (on the navmesh and free of colliders; else the free
//!   place nearest to one: [`crate::footing`]), as a [`NavCorridor`] goal; the last steps to a place off the navmesh, or to a
//!   piece that is out, on checked points; progress renews the claim's lease; arrival asks `Occupy`. No entrance or
//!   no path: the use releases and seeks again after `ai.slots.repick_s`.
//! - **Pose.** Enter: the feet move from the approach point onto the slot frame over the enter
//!   clip (else `ai.slots.pose_blend_s`, the `PoseBlend` fallback), facing the slot; then the loop
//!   (`LOOP_FOREVER`, restarted if a clip without a loop range ends). While posed the mover is
//!   pinned there (no walk, no avoidance steering) and [`BodyPart::Slot`] has the pose, so the
//!   wander stays paused; the NPC keeps its senses (not `Held`: that would make it `Dormant`).
//!   Exit: the exit clip (none when pre-empted), then the feet move to the exit entrance (the
//!   entry side first, `pick_exit`) or the free place nearest to it ([`crate::footing`]: never into the table), and the
//!   claim is released.
//! - **End.** The directive's `until`, a schedule edge or its removal ends the use; a reaction
//!   owning the actor or a directive pushed above it pre-empts it (out at once, its lead-in not
//!   undone: a chair stays out). Demotion to tier 0 drops the use, and so does a body that leaves
//!   the walker's hands (a fight, a fall); removing [`WalkerSlotUse`] releases its claim and
//!   stops its pose and its lead.
//! - **Asleep** (`AI14e`, ai.md "Asleep"). In a base that sleeps (its record's `sleeps`: the base data's bed) the
//!   NPC falls asleep once its pose settles (`Awareness::fall_asleep`: no
//!   sight; only loud noise, touch and damage wake it). It wakes (groggy) when it starts to get
//!   up, and when the use is removed. Woken by a stimulus it stays awake in the bed until the use
//!   ends or a reaction pre-empts it; it does not fall asleep again in the same use.
//!
//! - **Settle** (LF-2 C2b; the chair scoot, superfargoth `interaction-activities.md` "The chair scoot"). A base record may
//!   say how the body settles once in and unsettles before it leaves (`settle_in`, `settle_out`: uses of the slot's own
//!   object by name, `scoot_in` → `chair.scoot_in`). Once the enter is over, the first alternative the piece's class has
//!   and the body runs (its clip, else a stand-in while `perform.stand_ins` is on: [`crate::stand_in`], `Reach::Track`)
//!   runs on the piece through the lead-in's path ([`LeadIns::run`]) as far as the piece's home (`home::travel`, at most
//!   the record's slide); the body rides it, pinned to the seat frame carried by what the piece moved, and the slot
//!   reports the body in only once the piece rested, the seat frame re-read where it is (so the activity's reach is
//!   measured from there). Before the exit the way out runs back by what the way in moved; then the exit and the lead-in's
//!   undo as before. No alternative runs (no such use, no clip and stand-ins off, no home, already home): no settle. An
//!   urgent exit, a removal or a body lost stops it where it is (`cut_settle`); the home rule brings the piece back later.
//!
//! **An activity** ([`SlotOrder`]) on the actor says the one slot to use and when to leave it ([`ActivitySlot`]);
//! the directives then don't.
//!
//! **A base with no loop clip for this body** is held by a stand-in for an activity ([`crate::stand_in`], while
//! `perform.stand_ins` is on and the slot's family has a base record): the body goes onto the slot's frame and stands there
//! on its own feet; off, the slot is not offered. The directives' own picks never take such a slot. A missing enter or exit
//! clip is a blend, as long as the base record's `blend_s` says (else `ai.slots.pose_blend_s`).
//!
//! Not saved: claims are not, and the directive re-picks on its first serve after a load.
//! Not built here: the chair's collider is not a contact exception for the seated capsule
//! (physics); in the game a seat's collision may push a seated NPC off its frame.

use std::collections::BTreeMap;

use bevy_app::prelude::*;
use bevy_ecs::component::Mutable;
use bevy_ecs::prelude::*;
use bevy_log::info;
use bevy_math::{Quat, Vec3};
use bevy_time::prelude::*;
use sf_action::SlotKey;
use sf_ai::slot_use::{BodyEvent, ClaimAnswer, ClaimAsk, PickKind, SlotFail, SlotGoal, SlotInput, SlotPhase, SlotPick, SlotStop, SlotUse};
use sf_ai::{DirectiveId, DirectiveKind, DirectiveSource, ExecConfig, SlotWant};
use sf_ai_bevy::{AiActor, AiAwareness, AiDirectives, AiExecSettings, AiLogicalBody, AiPerceptClock, AiSlotSettings, AiThinking, ClaimTier, clear_corridor_goal};
use sf_anim::{RootPose, WarpPlan, WarpProfile};
use sf_anim_bevy::Animator;
use sf_anim_graph::join::JoinSpec;
use sf_anim_graph::slot::LOOP_FOREVER;
use sf_anim_graph::{MontageClip, SlotRequest};
use sf_controller::{LocomotionIntent, MoverParams, PathFollower, PathMode, PathNode};
use sf_controller_bevy::{Dormant, MoveIntent, Mover};
use sf_coords::WorldPos;
use sf_interaction_bevy::sf_interaction::data::PoseSettle;
use sf_interaction_bevy::sf_interaction::data::clip_kind;
use sf_interaction_bevy::sf_interaction::life::{Base, BaseAt, FactValue, LifeTable, Part as BasePart, Settle, slot_clip};
use sf_interaction_bevy::sf_interaction::npc::{PickOp, PickQuery, pick_slot};
use sf_interaction_bevy::sf_interaction::performer::{Ask, Channels};
use sf_interaction_bevy::sf_interaction::{
    Entrance, Frame, Granted, Hold, Op, Request, Side, SlotDef, SlotRef, SlotTerms, SlotUser, TagFilter, TagId, UserKey,
    pick_entrance, pick_exit, to_local,
};
use sf_interaction_bevy::{
    ActiveUse, ClaimAnswered, ClaimRequest, InteractionClaims, InteractionDefs, InteractionFrames, InteractionIndex, InteractionSettings,
    InteractionUser, SeatClipSets, StopUse,
};
use sf_ids::GameClock;
use sf_nav::DEFAULT_EXTENT;
use sf_nav_bevy::{NavCorridor, NavMeshes, NavQueries};
use sf_physics_bevy::body_block::BodySpace;
use sf_physics_bevy::brush::Rooted;
use sf_records::RecordId;
use sf_script::Handle;
use sf_world::{Location, PlacementId};

use crate::footing::{Footing, ring};
use crate::lead_in::{Lead, LeadIns, LeadPlan};
use crate::performer::{HostSystems, Part as BodyPart, WalkerBody, displace};
use crate::stand_in::{Reach, StandIn, StandInSettings, timeline as stand_in_timeline};

/// The user tag of every NPC slot user: the slots' `users` filters (a door only people open) test
/// it. A name in the data, not a tunable.
pub const NPC_USER_TAG: &str = "npc";

/// The humanoid graph's full-body montage slot ([`crate::names::slots::FULL`]).
const POSE_SLOT: &str = crate::names::slots::FULL;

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
    /// The entrance it walks to, then entered by, and where the body stands for it ([`crate::footing`]).
    entry: Option<Entrance>,
    place: Option<Vec3>,
    /// Where the corridor ends and the checked steps to that place begin ([`Beside::gate`]).
    gate: Option<Vec3>,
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
    /// The corridor goal of the claim's approach.
    approach: Option<Vec3>,
    /// What draws the body (its mover may be gone when the use is removed).
    animator: Option<Entity>,
    /// The walk round the moved piece under way ([`Round`]).
    round: Option<Round>,
    /// How far the feet have gone along with the piece of the lead under way ([`LeadIns::stepped`]).
    lead_step: Vec3,
    /// Where the feet stood when that lead started, and the walk along with its piece.
    lead_feet: Option<Vec3>,
    lead_intent: Option<LocomotionIntent>,
    /// Why it last had to look for a slot again.
    failed: Option<SlotFail>,
    /// The base's settle under way (its run in `lead`), and how far the settle-in moved the slot's piece, m: the way out
    /// goes back by it (module docs, "Settle").
    settling: Option<Settling>,
    settled_by: Option<f32>,
}

/// A base's settle under way ([`WalkerSlotUse::settling`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Settling {
    way: Settle,
    /// A stand-in runs it: its [`StandIn`] goes with it.
    stand_in: bool,
}

/// The slot an activity wants used, and its way out once asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActivitySlot {
    pub slot: SlotRef,
    pub stop: Option<SlotStop>,
}

/// The routine a person goes on with when no slot has its body (a game's wander): told to let go when the walk to a slot
/// starts, and which way to stand once the use is over. [`crate::Person`] has none.
pub trait Routine: Component<Mutability = Mutable> {
    fn release(&mut self) {}
    fn face(&mut self, _yaw: f32) {}
    /// How fast this body walks (m/s); without one its corridor's speed stands.
    fn walk_speed(&self) -> Option<f32> {
        None
    }
}

impl Routine for crate::Person {}

/// What names one slot for a person to use, before its directives do (module docs, "An activity"). While the component is
/// there and names none, no slot is used.
pub trait SlotOrder: Component {
    fn slot(&self) -> Option<ActivitySlot>;
    fn directive(&self) -> DirectiveId;
    fn source(&self) -> DirectiveSource;
}

/// No such order: people use slots under their directives only.
#[derive(Component, Clone, Copy, Debug)]
pub enum NoOrder {}

impl SlotOrder for NoOrder {
    fn slot(&self) -> Option<ActivitySlot> {
        match *self {}
    }

    fn directive(&self) -> DirectiveId {
        match *self {}
    }

    fn source(&self) -> DirectiveSource {
        match *self {}
    }
}

/// Slot uses on the fixed tick, in [`HostSystems::Slot`] (which the game orders after its directives are served), while the
/// interaction shell's claim table is there; what each has of its body right after; and their end. `W`: the body's
/// [`Routine`], `A`: what orders one slot.
pub fn add<W: Routine, A: SlotOrder>(app: &mut App) {
    sf_ai_bevy::add_slot_tunables(app);
    app.init_resource::<SeatListsRead>().add_observer(release_on_remove).add_systems(
        FixedUpdate,
        (drive_slot_uses::<W, A>, ask_slots.run_if(any_with_component::<WalkerSlotUse>))
            .chain()
            .run_if(resource_exists::<InteractionClaims>)
            .run_if(resource_exists::<AiDirectives>)
            .in_set(HostSystems::Slot),
    );
}

/// What each slot use has of the body ([`BodyPart::Slot`]), right after the uses stepped.
/// A body the slot has is [`Rooted`]: nobody who brushes past moves its feet.
pub fn ask_slots(mut commands: Commands, mut uses: Query<(Entity, &WalkerSlotUse, &mut WalkerBody, Has<Rooted>)>) {
    for (entity, u, mut body, rooted) in &mut uses {
        if u.has_body() && !rooted {
            commands.entity(entity).try_insert(Rooted);
        } else if rooted && !u.has_body() {
            commands.entity(entity).try_remove::<Rooted>();
        }
        let ask = u.ask();
        if body.asked(BodyPart::Slot) != ask {
            body.set(BodyPart::Slot, ask);
        }
    }
}

/// Which slot a use looks for.
enum Seek<'a> {
    /// The best one around the directive's place.
    Near(&'a Location, f32, &'a SlotWant),
    /// This one, free (an activity's).
    This(SlotRef),
}

/// The walk of a body that goes along with the piece it pulls or pushes: the piece's own speed, plus what it lags
/// behind at `gain` (1/s), facing `yaw` (so a pull is a walk backward).
fn along(from: Vec3, stepped: Vec3, by: Vec3, feet: Vec3, yaw: f32, gain: f32, dt: f32) -> LocomotionIntent {
    let lag = (from + stepped - feet).with_y(0.0);
    let v = if stepped == Vec3::ZERO { Vec3::ZERO } else { by / dt.max(1e-4) + lag * gain };
    LocomotionIntent { desired_velocity: if v.length() < 0.05 { Vec3::ZERO } else { v }, desired_facing: Some(yaw), ..LocomotionIntent::IDLE }
}

/// A walk on fixed points round the use's own piece (the pulled-out chair is not in the navmesh, and the corridor runs
/// straight through it).
#[derive(Clone, Debug)]
struct Round {
    follower: PathFollower,
    intent: LocomotionIntent,
    /// The yaw it turns to at the end, before it has arrived.
    facing: f32,
    /// Where it last got closer by the progress distance, and the seconds since.
    at: Vec3,
    still_s: f32,
}

/// How far past its own radius a corner counts as passed, m.
// tunables: const (clears the piece's corner: the points lie a body and its margin outside it)
const CORNER_M: f32 = 0.05;

/// How near a point of a walk round a piece counts as reached, m.
fn passed_m(body: &MoverParams, arrive_m: f32) -> f32 {
    arrive_m.max(body.radius + CORNER_M)
}

impl Round {
    fn new(points: &[Vec3], facing: f32, speed: f32, mover: &Mover, arrive_m: f32) -> Self {
        let mut nodes: Vec<PathNode> = points.iter().map(|p| PathNode::at(world_pos(*p))).collect();
        if let Some(last) = nodes.last_mut() {
            last.facing = Some(facing);
        }
        let mut follower = PathFollower::new(nodes, PathMode::Once, speed).for_mover(&mover.params);
        // A corner is passed, not reached: a walker turns wider than it stops.
        follower.arrival_radius = passed_m(&mover.params, arrive_m);
        Self { follower, intent: LocomotionIntent::IDLE, facing, at: mover.loco.position.to_f64().as_vec3(), still_s: 0.0 }
    }

    /// One tick, turning to the end facing from `turn_in_m` of the end; `Failed` when it made no progress for the
    /// executor's stuck time (something stands in the way).
    fn step(&mut self, feet: Vec3, yaw: f32, dt: f32, turn_in_m: f32, exec: &ExecConfig) -> Walking {
        let out = self.follower.update(world_pos(feet), dt);
        self.intent = out.intent;
        // The last step turns into place (a person backs onto a chair), instead of stopping and then turning.
        let near = self.follower.nodes.last().is_some_and(|n| (n.pos.to_f64().as_vec3() - feet).with_y(0.0).length() < turn_in_m);
        if out.finished || near {
            self.intent.desired_facing = Some(self.facing);
        }
        let turned = crate::lead_in::wrap(self.facing - yaw).abs() <= exec.face_tolerance_rad;
        if (feet - self.at).with_y(0.0).length() >= exec.progress_min_m {
            self.at = feet;
            self.still_s = 0.0;
        } else {
            self.still_s += dt;
        }
        if out.finished && turned {
            Walking::Arrived
        } else if self.still_s > exec.stuck_timeout_s {
            Walking::Failed
        } else {
            Walking::On
        }
    }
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
            place: None,
            gate: None,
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
            approach: None,
            animator: None,
            round: None,
            lead_step: Vec3::ZERO,
            lead_feet: None,
            lead_intent: None,
            failed: None,
            settling: None,
            settled_by: None,
        }
    }

    /// The base a stand-in holds the body in, with no clip for it (dev label).
    #[must_use]
    pub fn stand_in(&self) -> Option<&RecordId> {
        self.pose.as_ref()?.stand_in.as_ref()
    }

    /// Whether its base settles in or out now (the piece moves with the body in it).
    pub fn settling(&self) -> bool {
        self.settling.is_some()
    }

    /// Why it last had to look for a slot again: for an activity, whose one slot it is, the end of it.
    pub fn failed(&self) -> Option<SlotFail> {
        self.failed
    }

    /// Whether the slot has the body: from its lead-in (a chair pulled out) through the pose to the way out.
    pub fn has_body(&self) -> bool {
        matches!(self.state.phase(), SlotPhase::Entering(_) | SlotPhase::Using(_) | SlotPhase::Exiting { .. })
    }

    /// What it has of the body: nothing while it looks for a slot; from its walk there the pose, kept once the slot has it.
    pub fn ask(&self) -> Option<Ask> {
        let walks = matches!(self.state.phase(), SlotPhase::Approaching(_));
        (walks || self.has_body()).then(|| displace(Channels::POSE, Channels::POSE.when(self.has_body())))
    }

    /// The intent of its walk round the piece, restored after the corridor's idle reset.
    pub fn round_intent(&self) -> Option<LocomotionIntent> {
        self.round.as_ref().map(|r| r.intent).or(self.lead_intent)
    }

    /// Where a posed body stands beside its slot: where it got in from, or gets out to.
    #[must_use]
    pub fn beside(&self) -> Option<WorldPos> {
        self.pose.as_ref().map(|p| world_pos(p.to.unwrap_or(p.from)))
    }

    /// Whether `nav` walks where this use sent it.
    pub fn walks(&self, nav: &NavCorridor) -> bool {
        goes_to(nav, self.approach) || goes_to(nav, self.walk)
    }

    /// Ends its walk, if `nav` still is on it (another host may have sent the body elsewhere).
    fn stop_walk(&mut self, nav: Option<&mut NavCorridor>, queries: Option<&mut NavQueries>) {
        if let Some(n) = nav
            && self.walks(n)
        {
            clear_corridor_goal(n, queries);
        }
        self.walk = None;
        self.approach = None;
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
    /// The clip's own root motion bent onto the part's end, as the player's seat rules play it (no root track: the
    /// feet go straight there).
    warp: Option<(WarpPlan, u16)>,
    /// A seat: its top above the floor and the seated clip's hip joint above the feet on this body, m.
    seat: Option<(f32, f32)>,
    /// Which of the family's joins settle.
    settle: PoseSettle,
    /// The base sleeps (its record's `sleeps`).
    sleeps: bool,
    /// How long a part with no clip takes, s (the base record's `blend_s`).
    blend: f32,
    /// This body has no loop clip for the base of this name: it stands in for it (module docs).
    stand_in: Option<RecordId>,
}

/// The hip joint's height above the feet at the start of `clip` (character space, unscaled): the skeleton's joint
/// tagged hips (`sf_anim::tag::HIPS`, the rig's own data).
fn hips_height(animator: &Animator, clip: u16) -> Option<f32> {
    let skeleton = &animator.asset.skeleton;
    let joint = skeleton.joints_with_tag(sf_anim::tag::HIPS).next()?;
    let clip = animator.asset.clips.get(usize::from(clip))?;
    let mut local = sf_anim::LocalPose::rest(skeleton);
    clip.sample(0.0, &mut local, None);
    let mut model = sf_anim::ModelPose::new(skeleton.len());
    sf_anim::local_to_model(skeleton, &local, &mut model, &bevy_math::Affine3A::IDENTITY);
    Some(model.translation(joint).y)
}

impl Pose {
    /// Raises the hips onto the seat by `share` of what the seated clip misses (`hips_m`: the hip joint above the
    /// seat's top), the feet staying on the floor.
    fn sit(&self, animator: Option<&mut Animator>, hips_m: f32, scale: f32, share: f32) {
        let (Some(a), Some((top, hips))) = (animator, self.seat) else { return };
        let s = share.clamp(0.0, 1.0);
        a.drive.body_lift = (top + hips_m - hips) / scale.max(f32::EPSILON) * s * s * (3.0 - 2.0 * s);
    }

    /// Plans the part's root: `clip`'s baked motion from `from` to `to`.
    fn plan(&mut self, animator: Option<&Animator>, clip: Option<u16>, from: RootPose, to: RootPose) {
        self.warp = clip.and_then(|i| {
            let c = animator?.asset.clips.get(usize::from(i))?;
            c.root_motion.as_ref()?;
            Some((WarpPlan::new(&**c, from, to, WarpProfile::Linear), i))
        });
    }

    /// The feet and facing now, between `from` and `to`.
    fn at(&self, animator: Option<&Animator>, to: Vec3, k: f32) -> (Vec3, f32) {
        let yaw = yaw_of(self.frame.rotation);
        self.warp
            .as_ref()
            .filter(|_| k < 1.0)
            .and_then(|(plan, i)| {
                let c = animator?.asset.clips.get(usize::from(*i))?;
                let r = plan.root_at(&**c, self.t.min(c.duration));
                Some((r.position, r.yaw))
            })
            .unwrap_or_else(|| (self.from.lerp(to, k), yaw))
    }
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
pub struct BodySeats {
    sets: SeatClipSets,
    clips: Vec<(SlotKey, u16, f32)>,
}

impl BodySeats {
    pub fn of(animator: &Animator) -> Self {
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

    /// Whether the body can use `def` in `base` (the pick's playability check, `AI14h`'s verb).
    pub fn plays(&self, def: &SlotDef, base: Option<&Base>) -> bool {
        self.pose(def, Side::Front, base, 0.0).is_some()
    }

    /// The clips of `base`'s parts in the slot, when its loop has one (module docs, "Pick"); `roll` (`0..1`) picks
    /// among a part's alternatives this body has. No base record: the slot's own family for every part.
    fn pose(&self, def: &SlotDef, side: Side, base: Option<&Base>, roll: f64) -> Option<PoseClips> {
        let seated = self.part(def, side, base, BasePart::Loop, roll)?.0;
        Some(PoseClips {
            enter: self.part(def, side, base, BasePart::Enter, roll),
            seated: Some(seated),
            exit: self.part(def, side, base, BasePart::Exit, roll),
        })
    }

    /// `part`'s clip: an alternative of the base's part, its [`slot_clip`] word read as the slot's family.
    fn part(&self, def: &SlotDef, side: Side, base: Option<&Base>, part: BasePart, roll: f64) -> Option<(u16, f32)> {
        let (family, band) = (def.clips.0.as_str(), band_cm(def.band));
        let Some(base) = base else { return self.resolve(family, band, side, part) };
        let mut usable = |clip: &str| self.resolve(&slot_clip(clip, family), band, side, part).is_some();
        let clip = base.parts.pick_where(part, &mut |_| FactValue::Missing, roll, &mut usable)?;
        self.resolve(&slot_clip(clip, family), band, side, part)
    }

    /// A part's clip named `name`: a clip family's set at the band (the nearest band that kept its enter and exit
    /// first, as the player's seat rules bind it: the cook drops clips, BG-220, and the nearest band alone can be a
    /// bare loop) and its clip for `part` and `side`; else the clip of that name.
    fn resolve(&self, name: &str, band: u16, side: Side, part: BasePart) -> Option<(u16, f32)> {
        let Some(set) = self.sets.resolve_chain(name, band) else { return self.clip(Some(SlotKey::of(name))) };
        self.clip(match part {
            BasePart::Enter => set.enter(side),
            BasePart::Exit | BasePart::FastExit => set.exit(side),
            _ => set.seated(),
        })
    }
}

/// A roll in `0..1` for `entity` in `slot`: the same alternatives each time it takes that slot.
fn roll_of(entity: Entity, slot: SlotRef) -> f64 {
    #[allow(clippy::cast_possible_truncation, reason = "a hash: the placement's two halves folded")]
    let placement = (slot.placement.0 ^ (slot.placement.0 >> 64)) as u64;
    let mut x = entity.to_bits() ^ placement.rotate_left(17) ^ u64::from(slot.slot).rotate_left(41);
    // splitmix64's finaliser. tunables: const (maths: a hash's constants)
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^= x >> 31;
    #[allow(clippy::cast_precision_loss, reason = "53 bits into an f64 mantissa: exact")]
    let r = (x >> 11) as f64 / (1u64 << 53) as f64;
    r
}

/// The seat lists of the bodies' graphs, built once per animation asset (not per actor and tick).
#[derive(Default)]
pub struct SeatLists(Vec<(std::sync::Weak<sf_anim_bevy::AnimAsset>, std::sync::Arc<BodySeats>)>);

impl SeatLists {
    pub fn of(&mut self, animator: &Animator) -> std::sync::Arc<BodySeats> {
        self.0.retain(|(w, _)| w.strong_count() > 0);
        if let Some((_, seats)) = self.0.iter().find(|(w, _)| w.upgrade().is_some_and(|a| std::sync::Arc::ptr_eq(&a, &animator.asset))) {
            return seats.clone();
        }
        let seats = std::sync::Arc::new(BodySeats::of(animator));
        self.0.push((std::sync::Arc::downgrade(&animator.asset), seats.clone()));
        seats
    }
}

/// No family carries this name: `resolve` answers from the slot's own family only.
const NO_FALLBACK: &str = "";

/// `sf_interaction_bevy/src/seat.rs` `band_cm` (private there): a band in metres as whole cm.
pub fn band_cm(band: f32) -> u16 {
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

pub fn point_in(object: &Frame, local: Vec3) -> Vec3 {
    object.translation + object.rotation * local
}

/// The claim priority of a directive from `source`.
pub fn priority_of(source: DirectiveSource, settings: &InteractionSettings) -> u8 {
    let p = &settings.0;
    match ClaimTier::of(source) {
        ClaimTier::Ambient => p.priority_ambient,
        ClaimTier::Schedule => p.priority_schedule,
        ClaimTier::Quest => p.priority_quest,
    }
}

pub fn npc_tags() -> impl Iterator<Item = TagId> {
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
pub struct Shell<'a> {
    pub claims: &'a InteractionClaims,
    pub index: &'a InteractionIndex,
    pub defs: &'a InteractionDefs,
    pub frames: &'a InteractionFrames,
    pub meshes: Option<&'a NavMeshes>,
    /// The bases (`sf.interact.clip_family` records with a `base`): what a slot's body is in.
    pub life: Option<&'a LifeTable>,
}

/// The base a slot of clip family `family` is in: its family's record, else its kind's (`seat.chair`, else `seat`).
pub fn base_of<'a>(life: Option<&'a LifeTable>, family: &str) -> Option<&'a std::sync::Arc<Base>> {
    let life = life?;
    [family, clip_kind(family)].into_iter().find_map(|id| life.bases.get(&RecordId::new(id)))
}

impl Shell<'_> {
    /// Whether a body with `seats` can use `def`, in its base.
    pub fn plays(&self, seats: &BodySeats, def: &SlotDef) -> bool {
        seats.plays(def, base_of(self.life, &def.clips.0).map(|b| &**b))
    }

    /// [`Self::plays`], or (`stand_ins`) the slot's family has a base record: a stand-in holds the body in it.
    pub fn performs(&self, seats: &BodySeats, def: &SlotDef, stand_ins: bool) -> bool {
        self.plays(seats, def) || (stand_ins && base_of(self.life, &def.clips.0).is_some_and(|b| b.at == BaseAt::Slot))
    }

    pub fn def_slot(&self, slot: SlotRef) -> Option<&SlotDef> {
        self.defs.get(slot.placement)?.slots.get(usize::from(slot.slot))
    }

    pub fn terms(&self, slot: SlotRef) -> Option<SlotTerms> {
        let def = self.def_slot(slot)?;
        let mut terms = SlotTerms::of(def, self.claims.0.params());
        terms.enabled = self.index.0.get(slot).is_some();
        Some(terms)
    }

    pub fn object(&self, slot: SlotRef) -> Option<&Frame> {
        self.frames.current(slot.placement)
    }

    /// Whether a world point is on the walker's navmesh (no navmesh resource: yes).
    fn on_navmesh(&self, nav: Option<&NavCorridor>, ws: &BodySpace, p: Vec3) -> bool {
        let (Some(meshes), Some(nav)) = (self.meshes, nav) else { return self.meshes.is_none() };
        meshes.0.nearest(&Location::new(ws.0.clone(), world_pos(p)), nav.class, DEFAULT_EXTENT, &nav.filter).is_some()
    }

    /// Whether a body can stand within `slack` of `p` ([`Self::on_navmesh`] accepts a point metres off it).
    fn standable(&self, nav: &NavCorridor, ws: &BodySpace, p: Vec3, slack: f32) -> bool {
        let Some(meshes) = self.meshes else { return true };
        meshes
            .0
            .nearest(&Location::new(ws.0.clone(), world_pos(p)), nav.class, DEFAULT_EXTENT, &nav.filter)
            .is_some_and(|n| (n.loc.pos.to_f64().as_vec3() - p).with_y(0.0).length() <= slack)
    }
}

/// A slot and the body beside it: what finding a way in or out of it reads ([`crate::footing`]).
struct Beside<'a, 'w, 's> {
    shell: &'a Shell<'a>,
    leads: &'a LeadIns<'w, 's>,
    space: &'a BodySpace,
    nav: Option<&'a NavCorridor>,
    body: &'a MoverParams,
    arrive_m: f32,
    slot: SlotRef,
    def: &'a SlotDef,
    /// The object and the slot on it, where they are now (world).
    object: &'a Frame,
    seat: &'a Frame,
}

impl<'a> Beside<'a, '_, '_> {
    fn footing(&self) -> Footing<'a, impl Fn(Vec3) -> bool + 'a> {
        let (shell, space, nav, slack) = (self.shell, self.space, self.nav, self.arrive_m);
        let (physics, world) = self.leads.physics(&space.0);
        Footing::new(physics, world, self.body, move |p| nav.is_some_and(|n| shell.standable(n, space, p, slack)))
    }

    /// Whether the navmesh takes the body to `p`.
    fn meshed(&self, p: Vec3) -> bool {
        self.nav.is_some_and(|n| self.shell.standable(n, self.space, p, self.arrive_m))
    }

    /// The way round the slot's piece from `from` to `to`, and whether the body walks all of it. No points: the piece is not
    /// between them, and the corridor goes there.
    fn round(&self, from: Vec3, to: Vec3) -> (Vec<Vec3>, bool) {
        let footing = self.footing();
        let clear = |a, b| footing.walks(a, b) && (b == to || footing.free(b));
        let (way, all) = self.leads.round(self.slot.placement, self.seat.rotation, from, to, (self.body.radius, self.arrive_m), clear);
        if !way.is_empty() || (self.meshed(from) && self.meshed(to)) {
            return (way, all);
        }
        if footing.walks(from, to) { (vec![to], true) } else { (way, false) }
    }

    /// Where the corridor goes for the last steps to `place` (module docs of [`crate::footing`]): the nearest place round
    /// the slot with a clear way on. `None`: the corridor goes all the way (`place` is on the navmesh, its piece not `out`),
    /// or there is none.
    fn gate(&self, place: Vec3, feet: Vec3, out: bool) -> Option<Vec3> {
        if !out && self.meshed(place) {
            return None;
        }
        let footing = self.footing();
        ring(self.seat.translation, place, self.body.radius, feet).into_iter().find(|p| self.meshed(*p) && footing.free(*p) && self.round(*p, place).1)
    }

    /// Where the body stands for the entrance `e`, on its way from or to `other`; `None`: nowhere near it.
    fn stand(&self, e: &Entrance, other: Option<Vec3>) -> Option<Vec3> {
        let piece = self.leads.piece(&self.space.0, self.slot.placement);
        let way = |p| other.is_none_or(|o| self.round(p, o).1);
        self.footing().beside(self.seat.translation, point_in(self.object, e.approach), piece, way)
    }

    fn on_navmesh(&self, e: &Entrance) -> bool {
        self.shell.on_navmesh(self.nav, self.space, point_in(self.object, e.approach))
    }

    fn free(&self, e: &Entrance) -> bool {
        self.on_navmesh(e) && self.footing().free(point_in(self.object, e.approach))
    }

    /// The entrance to go in by from `feet` and where to stand for it: one the body can stand at first.
    fn way_in(&self, feet: Vec3, other: Option<Vec3>) -> Option<(Entrance, Vec3)> {
        let from = to_local(self.object, feet);
        let e = pick_entrance(self.def, from, |e| self.free(e)).or_else(|| pick_entrance(self.def, from, |e| self.on_navmesh(e)))?;
        Some((e, self.stand(&e, other).unwrap_or_else(|| point_in(self.object, e.approach))))
    }

    /// Where to get out to, entered by `side` from `came`, to go on to `other`: beside a free entrance (the entry side first),
    /// beside any, where it came in from, the nearest navmesh.
    fn way_out(&self, side: Side, came: Vec3, other: Option<Vec3>) -> Option<Vec3> {
        let e = pick_exit(self.def, side, |e| self.free(e)).or_else(|| pick_exit(self.def, side, |e| self.on_navmesh(e)));
        e.and_then(|e| self.stand(&e, other)).or_else(|| self.footing().free(came).then_some(came)).or_else(|| {
            let (meshes, nav) = (self.shell.meshes?, self.nav?);
            let at = Location::new(self.space.0.clone(), world_pos(self.seat.translation));
            Some(meshes.0.nearest(&at, nav.class, DEFAULT_EXTENT, &nav.filter)?.loc.pos.to_f64().as_vec3())
        })
    }
}

/// Whether `nav`'s goal is `to`.
pub fn goes_to(nav: &NavCorridor, to: Option<Vec3>) -> bool {
    nav.goal.as_ref().zip(to).is_some_and(|(g, to)| g.pos == world_pos(to))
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
fn walk(nav: &mut NavCorridor, queries: Option<&mut NavQueries>, space: &BodySpace, goal: &mut Option<Vec3>, to: Vec3, feet: Vec3, arrive_m: f32) -> Walking {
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

/// Pins the feet at `at` facing `yaw`, still for the legs (the way there is drawn).
fn pin(mover: &mut Mover, intent: &mut MoveIntent, at: Vec3, yaw: f32) {
    mover.loco.position = world_pos(at);
    mover.loco.motion.yaw = yaw;
    mover.loco.motion.facing_goal = yaw;
    mover.loco.motion.velocity = Vec3::ZERO;
    mover.loco.motion.acceleration = Vec3::ZERO;
    mover.loco.motion.angular_velocity = 0.0;
    mover.carry();
    intent.0 = LocomotionIntent { desired_facing: Some(yaw), ..LocomotionIntent::IDLE };
}

/// `settle`: whether the joins into the clip and out of it when it has played out take the time their distance needs.
fn play(animator: &mut Animator, clip: u16, loops: u32, blend: f32, settle: (bool, bool)) {
    let asset = animator.asset.clone();
    let Some(slot) = asset.graph.slot(POSE_SLOT) else { return };
    let req = SlotRequest { loops, blend_in: blend, blend_out: blend, settle_in: settle.0, settle_out: settle.1, ..SlotRequest::new(MontageClip::Bound(clip)) };
    if let Err(e) = animator.instance.play_slot(&asset.binding(), slot, req) {
        bevy_log::warn_once!("slot use: a pose clip did not start ({e})");
    }
}

fn stop(animator: &mut Animator, blend: impl Into<JoinSpec>) {
    let asset = animator.asset.clone();
    if let Some(slot) = asset.graph.slot(POSE_SLOT) {
        animator.instance.stop_slot(&asset.binding(), slot, blend);
    }
}

/// Whether the pose slot plays nothing (a loop without a loop range played out).
fn idle(animator: &Animator) -> bool {
    animator.asset.graph.slot(POSE_SLOT).is_some_and(|slot| animator.instance.montage(slot).is_none())
}

/// Times [`drive_slot_uses`] looked up what seats a body has clips for since the start: at a pick and on the way in.
#[derive(Resource, Default)]
pub struct SeatListsRead(pub u64);

/// `FixedUpdate`, after the directives are served and before the routine's drive: steps each walker's slot use
/// and carries out its goal (module docs). Runs only with the interaction shell's claim table.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::too_many_lines, clippy::type_complexity)]
pub fn drive_slot_uses<W: Routine, A: SlotOrder>(
    time: Res<Time>,
    (clock, percept): (Option<Res<GameClock>>, Option<Res<AiPerceptClock>>),
    store: Res<AiDirectives>,
    (slots, exec, stand_ins, thinking): (Option<Res<AiSlotSettings>>, Option<Res<AiExecSettings>>, Option<Res<StandInSettings>>, Option<Res<AiThinking>>),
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
        (Entity, &AiActor, &BodySpace, &mut Mover, &mut MoveIntent),
        (Option<&mut NavCorridor>, Option<&mut WalkerSlotUse>, Option<&InteractionUser>, Option<&mut W>, &WalkerBody),
        (Has<AiLogicalBody>, Has<Dormant>, Option<&mut AiAwareness>, Option<&A>),
    )>,
    mut animators: Query<&mut Animator>,
    mut leads: LeadIns,
    (mut seat_lists, mut lists_read): (Local<SeatLists>, ResMut<SeatListsRead>),
) {
    let refused = leads.refused();
    // Nobody walks while nobody thinks (`ai.run off`): a walk round a piece stands still with its clock, and goes on after.
    let thinks = thinking.is_none_or(|t| t.0);
    let tick = percept.map_or(0, |c| c.tick);
    let now_s = clock.map_or(0.0, |c| {
        #[allow(clippy::cast_precision_loss, reason = "game milliseconds: exact below 2^53")]
        let s = c.now.0 as f64 / 1000.0;
        s
    });
    let slots = slots.map_or_else(AiSlotSettings::default, |s| *s);
    let exec = exec.map_or_else(ExecConfig::default, |e| e.config);
    let (arrive_m, progress_m) = (exec.arrive_dist_m, exec.progress_min_m);
    let (params, dt) = (&interact.0, time.delta_secs());
    let answers = claim_answers(&mut answered);
    let life = leads.life();
    let shell = Shell { claims: &claims, index: &index, defs: &defs, frames: &frames, meshes: meshes.as_deref(), life: life.as_deref() };
    let settle_cx = SettleCx { stand_ins: stand_ins.map_or_else(|| StandInSettings::default().on, |s| s.on), reach_s: params.use_reach_s, life: life.as_deref() };
    for ((entity, actor, space, mut mover, mut intent), (mut nav, use_, user, mut walker, body), (logical, dormant, mut awareness, activity)) in
        &mut actors
    {
        let key = UserKey::Actor(actor.0);
        if logical {
            // Tier 0 holds no claims: the use ends; removing it releases the claim ([`release_on_remove`]).
            if use_.is_some() {
                commands.entity(entity).remove::<WalkerSlotUse>();
            }
            continue;
        }
        if dormant {
            continue;
        }
        let stack = store.get(actor.0);
        let wanted = activity.and_then(A::slot);
        let serving = match activity {
            Some(a) => wanted.filter(|w| w.stop.is_none()).map(|w| (a.directive(), Seek::This(w.slot), a.source())),
            None => stack.and_then(|s| s.serving()).and_then(|d| match &d.spec.kind {
                DirectiveKind::UseNear { place, radius, want } => Some((d.id, Seek::Near(place, *radius, want), d.spec.source)),
                _ => None,
            }),
        };
        let owned = body.aborts(BodyPart::Slot);
        let Some(mut u) = use_ else {
            if let Some((id, _, source)) = &serving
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
        u.animator = mover.animator;
        let stop_now = match &serving {
            _ if activity.is_some() && owned => Some(SlotStop::Preempted),
            _ if activity.is_some() => wanted.map_or(Some(SlotStop::Ended), |w| w.stop),
            Some((id, ..)) if *id == u.directive => owned.then_some(SlotStop::Preempted),
            // Pushed over (still on the stack): out at once; gone: its end.
            _ if stack.is_some_and(|s| s.get(u.directive).is_some()) => Some(SlotStop::Preempted),
            _ => Some(SlotStop::Ended),
        };
        let held = claims.0.hold(key).is_some();
        let mut answer = answers.get(&key).copied();
        if let SlotPhase::Queued { slot, .. } | SlotPhase::Claiming { slot, .. } = u.state.phase()
            && claims.0.hold(key) == Some(Hold::Claim(slot))
        {
            // A ticket promoted to the claim (the queue's head when the holder left), or the claim an activity took when
            // it chose the slot (then the request's own refusal, the user already holding it, is not the answer).
            answer = Some(ClaimAnswer::Claimed);
        }
        let input = SlotInput { now_s, stop: stop_now, answer, held, body: std::mem::take(&mut u.event) };
        let animator = mover.animator;
        // Looked up when it picks a slot or enters one, not while it sits.
        let mut seats = None;
        let priority = u.priority;
        let pick = || {
            let (_, seek, _) = serving.as_ref()?;
            if seats.is_none() {
                seats = animator.and_then(|a| animators.get(a).ok()).map(|a| {
                    lists_read.0 += 1;
                    seat_lists.of(a)
                });
            }
            let seats = seats.as_deref()?;
            let (place, radius, want) = match seek {
                Seek::Near(place, radius, want) => (place, radius, want),
                Seek::This(slot) => {
                    let terms = shell.def_slot(*slot).filter(|d| shell.performs(seats, d, settle_cx.stand_ins)).and_then(|_| shell.terms(*slot))?;
                    let tags: Vec<TagId> = npc_tags().collect();
                    let ours = shell.claims.0.hold(key) == Some(Hold::Claim(*slot));
                    let free = ours || shell.claims.0.would_claim(*slot, &terms, key, &tags, priority).is_ok();
                    return free.then_some(SlotPick { slot: *slot, kind: PickKind::Claim });
                }
            };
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
            let terms = |r: SlotRef| shell.def_slot(r).filter(|d| shell.plays(seats, d)).and_then(|_| shell.terms(r));
            let p = pick_slot(&shell.index.0, &shell.claims.0, &q, terms, |_| true)?;
            let kind = match p.op {
                PickOp::Claim => PickKind::Claim,
                PickOp::Enqueue => PickKind::Enqueue,
            };
            Some(SlotPick { slot: p.slot, kind })
        };
        let leaving = matches!(u.state.phase(), SlotPhase::Exiting { .. });
        let outs = u.state.step(&input, f64::from(slots.repick_s), pick);
        if !leaving && matches!(outs.goal, SlotGoal::Exit { .. }) {
            // The walk in is not the way out.
            u.round = None;
            u.reapproach = false;
            u.stop_walk(nav.as_deref_mut(), queries.as_deref_mut());
        }
        u.failed = outs.failed.or(u.failed);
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
                u.entry = None;
                u.place = None;
                u.renewed_at = None;
                u.approach = None;
            }
            SlotGoal::Approach(slot) => {
                if let Some(w) = walker.as_deref_mut() {
                    w.release();
                }
                let seat = shell.index.0.get(slot).map(|r| r.world);
                let (Some(def), Some(object), Some(nav)) = (shell.def_slot(slot), shell.object(slot), nav.as_deref_mut()) else {
                    u.event = BodyEvent::NoEntrance;
                    continue;
                };
                if u.entry.is_none() {
                    let at = seat.unwrap_or(*object);
                    let beside = Beside { shell: &shell, leads: &leads, space, nav: Some(nav), body: &mover.params, arrive_m, slot, def, object, seat: &at };
                    let Some((e, place)) = beside.way_in(feet, None) else {
                        u.event = BodyEvent::NoEntrance;
                        continue;
                    };
                    (u.entry, u.place) = (Some(e), Some(place));
                    // `IN9b2`: a lead-in with a stand spot (on the navmesh) is walked to instead of the entrance.
                    u.plan = seat.and_then(|s| leads.plan(anim.as_deref(), slot, def.verb.verb, s.rotation));
                    u.lead_checked = false;
                    u.stand = u.plan.as_ref().filter(|p| !p.out).and_then(|p| p.approach).zip(seat).map(|(a, s)| a.in_frame(&s)).filter(|(p, _)| shell.on_navmesh(Some(nav), space, *p));
                    u.gate = if u.stand.is_none() { beside.gate(place, feet, u.plan.as_ref().is_some_and(|p| p.out)) } else { None };
                    let to = u.stand.map(|(p, _)| p).or(u.gate).unwrap_or(place);
                    nav.set_goal(Location::new(space.0.clone(), world_pos(to)));
                    u.approach = Some(to);
                    u.renewed_at = Some(mover.loco.position);
                }
                let target = u.stand.map(|(p, _)| p).or(u.gate).or(u.place).expect("set with the entry");
                if nav.failed.is_some() {
                    clear_corridor_goal(nav, queries.as_deref_mut());
                    u.entry = None;
                    u.place = None;
                    u.event = BodyEvent::NoEntrance;
                } else if nav.is_arrived() || (target - feet).with_y(0.0).length() <= arrive_m {
                    clear_corridor_goal(nav, queries.as_deref_mut());
                    u.event = BodyEvent::Arrived;
                } else if nav.stands_for_tiles() || u.renewed_at.is_none_or(|r| r.delta_f32(mover.loco.position).with_y(0.0).length() >= progress_m) {
                    // Standing at a tile being built is no lapse: the claim on the seat stays.
                    u.renewed_at = Some(mover.loco.position);
                    u.event = BodyEvent::Progressed;
                }
            }
            SlotGoal::Enter(slot) => {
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
                        if mover.turning() {
                            // The rest of a turn from before the use: no hand on the piece from a body still turned away.
                            continue;
                        }
                        u.lead_checked = true;
                        u.place = None;
                        let plan = u.plan.take().or_else(|| leads.plan(anim.as_deref(), slot, def.verb.verb, world.rotation));
                        u.undo = plan.as_ref().filter(|p| p.out).and_then(|p| Some((slot.placement, p.on_leave.clone()?)));
                        if u.undo.is_some() {
                            info!("slot use: {entity} finds the piece already out");
                        }
                        u.lead = plan.filter(|p| !p.out).and_then(|p| {
                            let mut lead = leads.start(&mut commands, entity, anim.as_deref(), slot.placement, p.use_id, world.rotation)?;
                            lead.on_leave = p.on_leave;
                            Some(lead)
                        });
                        // Walked to the stand spot: back to the (moved) entrance after the lead, whatever it did; to the gate:
                        // on to the entrance.
                        u.reapproach = u.stand.take().is_some() | u.gate.take().is_some();
                        u.lead_step = Vec3::ZERO;
                        if let Some(l) = &u.lead {
                            info!("slot use: {entity} runs {} at {feet:.2}", l.use_id().as_str());
                        }
                    }
                    if let Some(lead) = u.lead.as_mut() {
                        if !leads.poll(&mut commands, entity, lead, &refused, shell.frames) {
                            let yaw = if u.reapproach {
                                leads.approach(lead.use_id()).map_or(mover.loco.motion.yaw, |a| a.in_frame(&world).1)
                            } else {
                                let toward = shell.object(slot).map_or(Vec3::Z, |o| o.translation - feet);
                                toward.x.atan2(toward.z)
                            };
                            // Along with the piece, on top of wherever its collider pushed the body.
                            let stepped = leads.stepped(lead);
                            let by = stepped - std::mem::replace(&mut u.lead_step, stepped);
                            let from = *u.lead_feet.get_or_insert(feet);
                            intent.0 = along(from, stepped, by, feet, yaw, params.use_follow_gain, dt);
                            u.lead_intent = Some(intent.0);
                            continue;
                        }
                        if lead.ran() {
                            u.undo = lead.on_leave.clone().map(|id| (lead.placement(), id));
                        }
                        // Over once the piece rested where the index has it: `world` is the moved slot frame.
                        u.lead = None;
                        u.lead_feet = None;
                        u.lead_intent = None;
                        // Its last step along with the piece is over; nobody else clears it while nobody thinks (`ai.run off`).
                        intent.0 = LocomotionIntent::IDLE;
                    }
                    // `IN9b2`: from the stand spot, to the moved chair's entrance (picked again on its frame).
                    if u.reapproach {
                        let (Some(object), Some(n)) = (shell.object(slot).copied(), nav.as_deref_mut()) else {
                            u.reapproach = false;
                            continue;
                        };
                        let beside = Beside { shell: &shell, leads: &leads, space, nav: Some(n), body: &mover.params, arrive_m, slot, def, object: &object, seat: &world };
                        if u.place.is_none() {
                            let Some((e, to)) = beside.way_in(feet, Some(feet)) else {
                                u.reapproach = false;
                                continue;
                            };
                            (u.entry, u.place) = (Some(e), Some(to));
                        }
                        let to = u.place.expect("set above");
                        if u.round.is_none() && u.walk.is_none() {
                            let (way, _) = beside.round(feet, to);
                            if !way.is_empty() {
                                info!("slot use: {entity} walks round the piece from {feet:.2} by {way:.2?}");
                                u.round = Some(Round::new(&way, yaw_of(world.rotation), n.follower.speed.min(params.use_round_mps), &mover, arrive_m));
                            }
                        }
                        let state = match u.round.as_mut() {
                            Some(_) if !thinks => Walking::On,
                            Some(r) => r.step(feet, mover.loco.motion.yaw, dt, params.use_turn_in_m, &exec),
                            None => walk(n, queries.as_deref_mut(), space, &mut u.walk, to, feet, arrive_m),
                        };
                        if state == Walking::On {
                            continue;
                        }
                        u.round = None;
                        u.reapproach = false;
                        info!("slot use: {entity} at the seat's entrance, {state:?}: {:.2} m off it", (to - feet).with_y(0.0).length());
                    }
                    let Some(entry) = u.entry.filter(|_| !mover.turning()) else { continue };
                    let base = base_of(shell.life, &def.clips.0);
                    let seats = seats.or_else(|| {
                        let a = anim.as_deref()?;
                        lists_read.0 += 1;
                        Some(seat_lists.of(a))
                    });
                    let clips = seats.as_ref().and_then(|s| s.pose(def, entry.side, base.map(|b| &**b), roll_of(entity, slot))).unwrap_or_default();
                    let blend = base.and_then(|b| b.blend_s).unwrap_or(slots.pose_blend_s);
                    let len = clips.enter.map_or(blend, |(_, len)| len.max(slots.pose_blend_s));
                    let stand_in = base.filter(|_| clips.seated.is_none()).map(|b| b.id.clone());
                    if let Some(base) = &stand_in {
                        info!("slot use: {entity}: a stand-in holds the base {} ({}, no loop clip): in over {blend:.2} s", base.as_str(), def.clips.0);
                    }
                    let settle = leads.settle(&def.clips.0);
                    if let Some(a) = anim.as_deref_mut() {
                        match (clips.enter, clips.seated) {
                            (Some((clip, _)), _) => play(a, clip, 0, slots.pose_blend_s, (settle.enter, settle.hold)),
                            // The feet go to the seat over this blend: the pose comes with them.
                            (None, Some(clip)) => play(a, clip, LOOP_FOREVER, blend, (false, settle.hold)),
                            (None, None) => {}
                        }
                    }
                    let sleeps = base.as_ref().is_some_and(|b| b.sleeps);
                    let mut pose = Pose { slot, frame: world, side: entry.side, clips, from: feet, to: None, t: 0.0, len, part: Part::Enter, warp: None, seat: None, settle, sleeps, blend, stand_in };
                    pose.seat = clips.seated.filter(|_| base.as_ref().is_some_and(|b| b.hips_on_top)).and_then(|c| Some((def.band, hips_height(anim.as_deref()?, c)? * mover.body_scale.y)));
                    let clip = clips.enter.map(|(c, _)| c);
                    pose.plan(anim.as_deref(), clip, RootPose::new(feet, mover.loco.motion.yaw), RootPose::new(world.translation, yaw_of(world.rotation)));
                    info!("slot use: {entity} enters the pose from {feet:.2} to {:.2}: clip {}, {len:.2} s, root motion {}, seat top and clip hips {:.3?}", world.translation, clip.is_some(), pose.warp.is_some(), pose.seat);
                    u.pose = Some(pose);
                }
                if u.pose.as_ref().is_some_and(|p| p.part == Part::Hold) {
                    // In: the base settles before the slot reports the body in (module docs, "Settle").
                    if ride(u, &mut leads, &mut commands, entity, &refused, &shell, (&mut mover, &mut intent), anim.as_deref_mut(), slots.seat_hips_m) {
                        u.event = BodyEvent::Entered;
                    }
                    continue;
                }
                let pose = u.pose.as_mut().expect("set above");
                pose.t += dt;
                let k = (pose.t / pose.len.max(f32::EPSILON)).min(1.0);
                let (at, yaw) = pose.at(anim.as_deref(), pose.frame.translation, k);
                pin(&mut mover, &mut intent, at, yaw);
                pose.sit(anim.as_deref_mut(), slots.seat_hips_m, mover.body_scale.y, k);
                if k >= 1.0 {
                    pose.part = Part::Hold;
                    if pose.sleeps
                        && let Some(a) = awareness.as_deref_mut()
                    {
                        a.0.fall_asleep();
                        u.asleep = true;
                    }
                    if pose.clips.enter.is_some()
                        && let (Some(a), Some(clip)) = (anim.as_deref_mut(), pose.clips.seated)
                    {
                        play(a, clip, LOOP_FOREVER, slots.pose_blend_s, (pose.settle.hold, pose.settle.hold));
                    }
                    let seat = pose.frame.rotation;
                    let base = base_of(shell.life, &def.clips.0);
                    let settles = base.is_some_and(|b| start_settle(u, &mut leads, &mut commands, entity, anim.as_deref(), &settle_cx, (Settle::In, b, seat, None)));
                    if !settles {
                        u.event = BodyEvent::Entered;
                    }
                }
            }
            SlotGoal::Hold(_) => {
                if let Some(pose) = u.pose.as_ref() {
                    pin(&mut mover, &mut intent, pose.frame.translation, yaw_of(pose.frame.rotation));
                    pose.sit(anim.as_deref_mut(), slots.seat_hips_m, mover.body_scale.y, 1.0);
                    if let (Some(a), Some(clip)) = (anim.as_deref_mut(), pose.clips.seated)
                        && idle(a)
                    {
                        play(a, clip, LOOP_FOREVER, slots.pose_blend_s, (pose.settle.hold, pose.settle.hold));
                    }
                }
            }
            SlotGoal::Exit { slot, urgent } => {
                // Getting up wakes a sleeper (a no-op after its first exit tick).
                u.wake(awareness.as_deref_mut(), tick);
                if urgent {
                    u.undo = None;
                    u.undoing = false;
                }
                if u.pose.as_ref().is_some_and(|p| p.part == Part::Hold) {
                    if urgent {
                        // Out at once: a settle under way stops where it is; the piece goes home by the home rule later.
                        cut_settle(u, &mut leads, &mut commands, entity);
                    } else {
                        // A settle-in under way runs out, then the base unsettles by what it moved (module docs, "Settle").
                        if u.settling.is_none()
                            && let Some(by) = u.settled_by.take()
                            && let Some(base) = shell.def_slot(slot).and_then(|d| base_of(shell.life, &d.clips.0))
                        {
                            let seat = u.pose.as_ref().map_or(Quat::IDENTITY, |p| p.frame.rotation);
                            start_settle(u, &mut leads, &mut commands, entity, anim.as_deref(), &settle_cx, (Settle::Out, base, seat, Some(by)));
                        }
                        if u.settling.is_some() {
                            ride(u, &mut leads, &mut commands, entity, &refused, &shell, (&mut mover, &mut intent), anim.as_deref_mut(), slots.seat_hips_m);
                            continue;
                        }
                    }
                }
                let Some(pose) = u.pose.as_mut() else {
                    // `IN9b`: the lead-in's undo (the chair pushed back) before the exit is reported; `IN9b2`: from
                    // its stand spot in the moved seat's frame, walked to first (off the navmesh, no path: from here).
                    if let Some((placement, undo)) = u.undo.clone() {
                        let seat = shell.index.0.get(slot).map(|e| e.world);
                        let stand = leads.approach(&undo);
                        let spot = seat.zip(stand).map(|(w, a)| a.in_frame(&w)).filter(|(p, _)| shell.on_navmesh(nav.as_deref(), space, *p));
                        // A use with no stand spot runs from where the body is.
                        let mut there = stand.is_none();
                        if let (Some((to, yaw)), Some(n)) = (spot, nav.as_deref_mut()) {
                            if u.round.is_none() && u.walk.is_none() {
                                let found = shell.def_slot(slot).zip(shell.object(slot)).zip(seat.as_ref());
                                let way = found.map_or_else(Vec::new, |((def, object), seat)| {
                                    Beside { shell: &shell, leads: &leads, space, nav: Some(n), body: &mover.params, arrive_m, slot, def, object, seat }.round(feet, to).0
                                });
                                if !way.is_empty() {
                                    info!("slot use: {entity} walks round the piece from {feet:.2} by {way:.2?}");
                                    u.round = Some(Round::new(&way, yaw, n.follower.speed.min(params.use_round_mps), &mover, arrive_m));
                                }
                            }
                            let state = match u.round.as_mut() {
                                Some(_) if !thinks => Walking::On,
                                Some(r) => r.step(feet, mover.loco.motion.yaw, dt, params.use_turn_in_m, &exec),
                                None => walk(n, queries.as_deref_mut(), space, &mut u.walk, to, feet, arrive_m),
                            };
                            if state == Walking::On {
                                continue;
                            }
                            let off = (to - feet).with_y(0.0).length();
                            info!("slot use: {entity} at the stand spot for {}, {state:?}: {off:.2} m off it", undo.as_str());
                            there = state == Walking::Arrived || off <= passed_m(&mover.params, arrive_m);
                        }
                        u.round = None;
                        u.undo = None;
                        if there {
                            let rotation = seat.map_or(Quat::IDENTITY, |w| w.rotation);
                            u.lead = leads.start(&mut commands, entity, anim.as_deref(), placement, undo, rotation);
                        } else {
                            // From anywhere else the piece would go through the body: it stays out (the next user, or the home
                            // rule, brings it back).
                            info!("slot use: {entity} leaves the piece out: no way to the stand spot for {}", undo.as_str());
                        }
                        u.undoing = u.lead.is_some();
                        u.lead_step = Vec3::ZERO;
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
                            // Along with the piece, on top of wherever its collider pushed the body.
                            let stepped = leads.stepped(lead);
                            let by = stepped - std::mem::replace(&mut u.lead_step, stepped);
                            let from = *u.lead_feet.get_or_insert(feet);
                            intent.0 = along(from, stepped, by, feet, yaw, params.use_follow_gain, dt);
                            u.lead_intent = Some(intent.0);
                            continue;
                        }
                        u.lead = None;
                        u.lead_feet = None;
                        u.lead_intent = None;
                        // Its last step along with the piece is over; nobody else clears it while nobody thinks (`ai.run off`).
                        intent.0 = LocomotionIntent::IDLE;
                        u.undoing = false;
                    }
                    u.stand = None;
                    u.reapproach = false;
                    u.round = None;
                    u.plan = None;
                    u.stop_walk(nav.as_deref_mut(), queries.as_deref_mut());
                    u.lead_checked = false;
                    u.event = BodyEvent::Exited;
                    continue;
                };
                if pose.part != Part::Exit {
                    let def = shell.def_slot(slot);
                    let object = shell.object(slot).copied();
                    // On to the spot its piece is pushed back from.
                    let next = u.undo.as_ref().and_then(|(_, id)| leads.approach(id)).map(|a| a.in_frame(&pose.frame).0);
                    let exit = def.zip(object.as_ref()).and_then(|(def, object)| {
                        Beside { shell: &shell, leads: &leads, space, nav: nav.as_deref(), body: &mover.params, arrive_m, slot, def, object, seat: &pose.frame }.way_out(pose.side, pose.from, next)
                    });
                    let clip = if urgent { None } else { pose.clips.exit };
                    if let Some(a) = anim.as_deref_mut() {
                        match clip {
                            Some((clip, _)) => play(a, clip, 0, slots.pose_blend_s, (pose.settle.exit, pose.settle.leave)),
                            // The feet leave over this blend, or at once: on time.
                            None => stop(a, if urgent { slots.pose_blend_s } else { pose.blend }),
                        }
                    }
                    pose.part = Part::Exit;
                    pose.from = pose.frame.translation;
                    pose.to = Some(exit.unwrap_or(pose.frame.translation));
                    pose.t = 0.0;
                    pose.len = if urgent { 0.0 } else { clip.map_or(pose.blend, |(_, len)| len.max(slots.pose_blend_s)) };
                    let yaw = yaw_of(pose.frame.rotation);
                    let end = RootPose::new(pose.to.unwrap_or(pose.from), yaw);
                    pose.plan(anim.as_deref(), clip.map(|(c, _)| c), RootPose::new(pose.from, yaw), end);
                    info!("slot use: {entity} leaves the pose for {:.2}: clip {}, {:.2} s", end.position, clip.is_some(), pose.len);
                }
                pose.t += dt;
                let k = if pose.len > 0.0 { (pose.t / pose.len).min(1.0) } else { 1.0 };
                let (at, yaw) = pose.at(anim.as_deref(), pose.to.unwrap_or(pose.from), k);
                pin(&mut mover, &mut intent, at, yaw);
                pose.sit(anim.as_deref_mut(), slots.seat_hips_m, mover.body_scale.y, 1.0 - k);
                if k >= 1.0 {
                    if let Some(a) = anim.as_deref_mut() {
                        stop(a, JoinSpec::new(slots.pose_blend_s, pose.settle.leave));
                    }
                    u.pose = None;
                    u.entry = None;
                    u.place = None;
                    u.lead_checked = false;
                    // `IN9b`: the lead-in's undo (the chair pushed back) runs before the exit is reported (above).
                    if u.undo.is_some() {
                        continue;
                    }
                    u.event = BodyEvent::Exited;
                    if let Some(w) = walker.as_deref_mut() {
                        w.face(mover.loco.motion.yaw);
                    }
                }
            }
            SlotGoal::None => {
                // Ended on its way there: it stops where it is.
                u.stop_walk(nav.as_deref_mut(), queries.as_deref_mut());
                commands.entity(entity).remove::<WalkerSlotUse>();
                if let Some(w) = walker.as_deref_mut() {
                    w.face(mover.loco.motion.yaw);
                }
            }
        }
    }
}

/// What a settle's start reads: the stand-ins' switch, the runtime's reach time and the moves' records.
struct SettleCx<'a> {
    stand_ins: bool,
    reach_s: f32,
    life: Option<&'a LifeTable>,
}

/// Starts `base`'s settle `way` on the posed slot's own piece (module docs, "Settle"): an alternative the piece's class has
/// and the body runs (its clip, else a stand-in while they are on), as far as `by` (m), else toward the piece's home; the
/// slot frame faces `seat`. False: no settle (none of it runs here, the piece has no home, or is where it would bring it).
fn start_settle(
    u: &mut WalkerSlotUse,
    leads: &mut LeadIns,
    commands: &mut Commands,
    entity: Entity,
    anim: Option<&Animator>,
    cx: &SettleCx,
    (way, base, seat, by): (Settle, &Base, Quat, Option<f32>),
) -> bool {
    let Some(slot) = u.pose.as_ref().map(|p| p.slot) else { return false };
    let mut usable = |name: &str| leads.piece_use(slot.placement, name).is_some_and(|id| cx.stand_ins || leads.has_clip(anim, &id));
    let Some(name) = base.settle(way, &mut |_| FactValue::Missing, roll_of(entity, slot), &mut usable).map(str::to_owned) else { return false };
    let Some(use_id) = leads.piece_use(slot.placement, &name) else { return false };
    let Some(by) = by.or_else(|| leads.home_travel(slot.placement, &use_id, seat)).filter(|m| *m > leads.near_m()) else { return false };
    let stand_in = !leads.has_clip(anim, &use_id);
    if stand_in {
        let m = cx.life.and_then(|l| l.moves.get(&use_id));
        let t = stand_in_timeline(Reach::Track, cx.reach_s, m.and_then(|m| m.length_s), m.map_or(&[][..], |m| &m.marks));
        info!("slot use: {entity}: a stand-in plays {} ({:.2} s, {by:.2} m)", use_id.as_str(), t.duration);
        commands.entity(entity).insert(StandIn { use_id: use_id.clone(), label: name, timeline: std::sync::Arc::new(t) });
    }
    let Some(lead) = leads.run(commands, entity, slot.placement, use_id, seat, Some(by)) else {
        if stand_in {
            commands.entity(entity).remove::<StandIn>();
        }
        return false;
    };
    u.lead = Some(lead);
    u.settling = Some(Settling { way, stand_in });
    true
}

/// One tick of the settle under way: the body rides its piece (the seat frame carried by what the piece moved). True
/// once over (or none runs): the seat frame is then re-read where the piece rested, and the settle-in's distance kept.
#[allow(clippy::too_many_arguments)]
fn ride(
    u: &mut WalkerSlotUse,
    leads: &mut LeadIns,
    commands: &mut Commands,
    entity: Entity,
    refused: &[Entity],
    shell: &Shell,
    (mover, intent): (&mut Mover, &mut MoveIntent),
    anim: Option<&mut Animator>,
    hips_m: f32,
) -> bool {
    let (Some(s), Some(lead), Some(pose)) = (u.settling, u.lead.as_mut(), u.pose.as_mut()) else {
        u.settling = None;
        return true;
    };
    let over = leads.poll(commands, entity, lead, refused, shell.frames);
    let went = leads.moved(lead);
    if !over {
        pin(mover, intent, pose.frame.translation + went, yaw_of(pose.frame.rotation));
        pose.sit(anim, hips_m, mover.body_scale.y, 1.0);
        return false;
    }
    let by = went.length();
    match shell.index.0.get(pose.slot) {
        Some(e) => pose.frame = e.world,
        None => pose.frame.translation += went,
    }
    pin(mover, intent, pose.frame.translation, yaw_of(pose.frame.rotation));
    pose.sit(anim, hips_m, mover.body_scale.y, 1.0);
    if s.stand_in {
        commands.entity(entity).remove::<StandIn>();
    }
    let what = if s.way == Settle::In { "settles in" } else { "unsettles" };
    info!("slot use: {entity} {what}: {} moved its piece {by:.2} m; the seat is at {:.2}", lead.use_id().as_str(), pose.frame.translation);
    u.settled_by = (s.way == Settle::In && by > leads.near_m()).then_some(by);
    u.settling = None;
    u.lead = None;
    true
}

/// Stops the settle under way where it is (an urgent exit): the seat frame goes where the piece got to.
fn cut_settle(u: &mut WalkerSlotUse, leads: &mut LeadIns, commands: &mut Commands, entity: Entity) {
    u.settled_by = None;
    let Some(s) = u.settling.take() else { return };
    if let Some(lead) = u.lead.take() {
        let moved = leads.moved(&lead);
        leads.stop(commands, entity, &lead);
        if let Some(p) = u.pose.as_mut() {
            p.frame.translation += moved;
        }
    }
    if s.stand_in {
        commands.entity(entity).remove::<StandIn>();
    }
}

/// A removed use (its end, a demotion, a body lost, a despawn) leaves nothing behind: its user awake, the body out of
/// the pose, the lead under way stopped (the piece rests where it is), its claim released.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity, clippy::too_many_arguments)]
pub fn release_on_remove(
    removed: On<Remove<WalkerSlotUse>>,
    mut commands: Commands,
    mut uses: Query<(&mut WalkerSlotUse, Option<&mut AiAwareness>, Option<&ActiveUse>, Option<&mut WalkerBody>, Has<AiLogicalBody>)>,
    mut animators: Query<&mut Animator>,
    (percept, slots): (Option<Res<AiPerceptClock>>, Option<Res<AiSlotSettings>>),
    messages: Option<ResMut<Messages<ClaimRequest>>>,
    stops: Option<ResMut<Messages<StopUse>>>,
) {
    let Ok((mut u, awareness, active, body, logical)) = uses.get_mut(removed.entity) else { return };
    if let Some(mut body) = body {
        body.set(BodyPart::Slot, None);
    }
    commands.entity(removed.entity).try_remove::<Rooted>();
    if let Some(mut a) = u.animator.and_then(|e| animators.get_mut(e).ok()) {
        a.drive.body_lift = 0.0;
        if logical {
            stop(&mut a, 0.0);
        } else if u.pose.is_some() {
            stop(&mut a, slots.map_or_else(AiSlotSettings::default, |s| *s).pose_blend_s);
        }
    }
    if u.settling.take().is_some_and(|s| s.stand_in) {
        commands.entity(removed.entity).try_remove::<StandIn>();
    }
    if let Some(lead) = u.lead.take() {
        if let (Some(mut stops), true) = (stops, active.is_some_and(|a| a.prop == lead.prop())) {
            stops.write(StopUse { holder: removed.entity });
        }
        commands.entity(lead.prop()).try_despawn();
    }
    u.wake(awareness.map(Mut::into_inner), percept.map_or(0, |c| c.tick));
    let Some(mut messages) = messages else { return };
    if matches!(u.state.phase(), SlotPhase::Seeking { .. } | SlotPhase::Done) {
        return;
    }
    messages.write(ClaimRequest(Request { user: u.key, priority: u.priority, op: Op::Release }));
}

#[cfg(test)]
#[path = "slot_use_tests.rs"]
pub(crate) mod tests;
