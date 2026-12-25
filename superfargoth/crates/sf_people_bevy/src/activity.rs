//! An NPC runs an activity (activity model 2, `docs/roadmaps/life.md` section 3; superfargoth
//! `interaction-activities.md`): the walker host of the life [`Runner`] under a serving `DirectiveKind::Custom(id)` whose
//! `id` is an `sf.interact.activity` record, or a `DirectiveKind::Do` whose brain chose one ([`crate::doing`]). It wants the activity's base (the slot of its slot role, as the base record of that slot's pose family or its kind) and
//! the activity as one `must` rider over it, every role bound. The runner gives jobs; this host carries each out through
//! the paths every other use takes and reports back ([`JobEvent`]).
//!
//! - **Roles** are found once, when it starts ([`fill`]): the slot by `pick_slot` around the actor
//!   (`interact.activity.find_m`), only one this body can play, free to claim, not another activity's, and with every
//!   prop the activity wants near it; a prop by class, nearest to the slot, at rest, held by nobody, not another
//!   activity's or errand's. Near is from home to home, and the prop lies within `find_m` of the actor. A role nobody
//!   fills: the actor goes on with its routine and looks again every `interact.activity.find_every_s`
//!   ([`ActivitySearch`]); after `interact.activity.find_wait_s` it does not start, and its directive is cancelled. An
//!   `own` role (a thing the actor carries) is not hosted yet: such an activity does not start. A prop near no slot is
//!   looked for around the actor, or near another prop.
//!   A `landmark` is the nearest object of the world that is what it says (a lit fire), around the actor or in the area of
//!   its choice; several may have the same.
//! - **The base.** The slot's, when the activity rides on it; else the first of its `bases` that stands at a spot (so a slot
//!   role may only say where the table is).
//! - **The choice of a `Do`** is looked for in its area instead of around the actor, without things that are used up, and
//!   once: what nobody fills does not start and the brain picks again. Its end never ends the directive
//!   ([`ActivityOver::choice`] is the report); it is left politely when the brain chose something else. One with neither
//!   bases nor roles wants nothing of the body: the window's stay and its gestures go on until the brain's stay is over.
//!   Once the body is in its base it says so ([`ActivityInPlace`]), and its stay is counted from there. Not there after
//!   `interact.activity.way_max_s` on the way: it fails.
//! - **What it did before** comes first: while the actor is still in a slot or its hands are at work, it holds the pose
//!   and waits, at most `interact.activity.step_timeout_s`; then it does not start either.
//! - **Claims.** The slot is claimed the moment it is chosen (the slot use then adopts that claim); props are reserved
//!   among activities only (the component).
//! - **Jobs.** [`Job::Enter`] / [`Job::Leave`] of a slot base: the slot use ([`crate::slot_use`], told the one slot and
//!   when to leave it, [`ActivitySlot`]). Of a base at a spot (no slot, nothing claimed): the walk to the activity's `spot` and the turn
//!   ([`Host::spot`]: before a thing, from where its pick-up reaches it or so many metres off it on the side the body comes
//!   from; some metres away, anywhere the body walks straight to within the area of its choice, facing back the way it came; none: where the
//!   body is), then the body stands there on its own feet. Before a landmark and away, `interact.activity.apart_m` from
//!   where others' activities have them stand, and a landmark is in plain view from there. Its hand uses are the standing ones, with
//!   the standing clips, as long as their stand pose is within a step of the spot (`interact.use.stand_max_m`, the most a
//!   use aligns a body); a thing further off is reached from where it stands, as in a slot. A base on the move is not
//!   hosted yet: it holds where the body is. [`Job::Take`]: the walk to
//!   the pick-up's stand pose (`npc_hold::stand_feet`), the turn, then [`HoldProp`]. [`Job::Return`]: the class's
//!   put-down where the prop belongs, else where it was taken ([`TakenFrom`]). [`Job::Play`]: [`UseHeld`] of the move;
//!   its marks fire on the record's timing from the moment the use runs, those left at its end. [`Job::Drop`]: the
//!   hands emptied ([`EmptyHands`]). [`Job::Clip`]: below. [`Job::Abort`]: the hands emptied and the slot left at once.
//! - **Stand-ins** ([`crate::stand_in`], `perform.stand_ins`): a move with no clip for this body, and a take or put-back
//!   with none, run on a stand-in (the runtime's reach on the record's timing, no clip). **In a base** (a slot) a take, a
//!   put-back or a held move does not leave it ([`InPlace`]): when the thing (or where it goes) lies within the arm's reach
//!   (the arm and the trunk's give, `interact.use.trunk_reach_m`, horizontally from the shoulder over where the body is:
//!   its height there is the base's, not the rest pose's), the clip plays if the body has one that plays over the base (an
//!   upper-body one), else the stand-in; out of reach the job fails with the numbers. Stand-ins off: a move with no clip,
//!   and any hand use in a base without an upper-body clip, is not playable (`Failed`).
//!   **A base** with no loop clip for this body is held by a stand-in too, while the slot's family has a base record: the
//!   body stands on the slot's frame ([`crate::slot_use`]), its riders run over it, and a slot it has the clips for is
//!   picked first. Off: such a slot is not offered (the activity does not start, with the reason), a spot whose loop this
//!   body has no clip for fails.
//! - **Clips over a spot** ([`crate::standing`], as the everyday gestures play them). The base's loop plays while the body stands
//!   there; a [`Job::Clip`] plays once in its place, the body turned to its spot's facing again first. Its channels are the
//!   activity's for as long (a clip that looks up has the gaze). A greeting ends it, or comes first. Without the clip a
//!   stand-in: the body stands for its `length_s` (two reaches, `interact.use.reach_s`, when it says none); so it does while a
//!   hand holds a light up, which no full-body clip may move. Stand-ins off: no clip, no play (`Failed`, the others go on).
//!   A base's way in and out (`enter`, `exit`) is not played at a spot.
//! - **Not hosted**, answered `Failed` with the reason: a move on a thing not in the hand, an `own` take.
//! - **Props** (the quantities of things) are the host's: kept in [`LifeProps`] and saved with each placement in the
//!   world overlay (state blob [`PROPS_STATE_OWNER`]).
//! - **Ends.** The rider done: its things returned, the base left, the directive finished. The rider or the base failed
//!   (a timeout too): the same way out, the directive cancelled and [`Outcome::Failed`] reported. The directive gone (its
//!   `until`, a cancel): the polite way out. One pushed above it, a reaction or tier 0: an abort (one job), and the
//!   directive stays on the stack and starts afresh when it serves again. It is over once nothing is held, no use runs
//!   and no claim is left. A body that leaves the walker's hands pre-empts it at once ([`crate::body_lost`]).
//!
//! Log: one info line per job as it starts, one per stand-in (`...: a stand-in plays <use> (<s> s, marks [...])`), one per
//! mark (`...: mark <name> at <s> s`) and one for the outcome (`activity: ...`), which is also an [`ActivityOver`].

use std::sync::Arc;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::system::{StaticSystemParam, SystemParam};
use bevy_log::info;
use bevy_math::Vec3;
use bevy_time::prelude::*;
use sf_ai::errand::PropState;
use sf_ai::slot_use::{SlotPhase, SlotStop};
use sf_ai::{DirectiveId, DirectiveKind, DirectiveSource, DirectiveStack, Doing, ExecConfig, GameTime, ModernPolicy};
use sf_ai_bevy::{AiActor, AiDirectives, AiErrandSettings, AiExecSettings, AiLogicalBody, clear_corridor_goal};
use sf_controller::LocomotionIntent;
use sf_controller_bevy::{Dormant, Mover};
use sf_coords::WorldTransform;
use sf_ids::GameInstant;
use sf_interaction_bevy::sf_interaction::life::{
    Activity, BaseAt, Bound, FactValue, Find, Job, JobEvent, JobId, Leave, LifeTable, Need, Props, Report, RoleKind, Runner, Seen, StandSpot, Thing,
    Part as BasePart, WantBase, WantRider, Wanted,
};
use sf_interaction_bevy::sf_interaction::npc::{PickQuery, pick_slot};
use sf_interaction_bevy::sf_interaction::performer::{Ask as BodyAsk, Channel, Channels, Strength};
use sf_interaction_bevy::sf_interaction::{
    InteractParams, Op, Request, SlotRef, SlotUser, TagFilter, TagId, UserKey, data::clip_kind,
};
use sf_interaction_bevy::object_use::RIGHT;
use sf_interaction_bevy::sf_interaction::object_use::UseLayer;
use sf_interaction_bevy::{
    ActiveUse, ClaimRequest, InterruptUse, InteractionClaims, HeldProp, Homes, InteractionDefs, InteractionFrames, InteractionSettings, PICK_UP_USE, PUT_DOWN_USE,
};
use sf_nav_bevy::{NavCorridor, NavQueries};
use sf_physics_bevy::Holder;
use sf_physics_bevy::body_block::BodySpace;
use sf_physics_bevy::sf_physics::BodyId;
use sf_records::RecordId;
use sf_ids::GameClock;
use sf_world::PlacementId;
use sf_world_bevy::WorldOverlay;

use crate::body_lost::EmptyHands;
use crate::doing::{LifePlaces, middle, used_up, wants_the_body};
use crate::errand::{ErrandWorld, WalkerErrand, walk};
use crate::lead_in::wrap;
use crate::npc_hold::{HoldProp, HoldRefused, LetGo, PendingHeldUse, PendingHold, ReachRefused, TakenFrom, UseHeld, playable};
use crate::performer::{HostSystems, Part, WalkerBody, ask_for, displace};
use crate::held_host::{carrying_side, reach_body};
use crate::slot_use::{ActivitySlot, BodySeats, Routine, Shell, SlotOrder, WalkerSlotUse, goes_to, npc_tags, priority_of};
use crate::standing::{Once, SpotClips};
use crate::stand_in::{InPlace, Reach, StandIn, StandInSettings, timeline as stand_in_timeline};

/// A prop slower than this rests, m/s.
// tunables: const (solver noise on a settled body, not a feel value)
const REST_MPS: f32 = 0.05;

/// The world overlay's state blob of a placement's quantities ([`LifeProps`]).
pub const PROPS_STATE_OWNER: &str = "props";

/// What fills a role.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filled {
    Slot(SlotRef),
    /// The item's pivot entity.
    Prop(Entity),
    /// An object that only says where.
    Landmark(PlacementId),
}

/// How an activity ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Its goal holds.
    Done,
    /// Its directive is over (its `until`, a cancel).
    Ended,
    /// Something came first (a directive above it, a reaction, tier 0, the body taken).
    Preempted,
    /// The rider or the base failed (a move, a job's timeout, the way in), and why.
    Failed(String),
}

/// How an activity ends its directive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// It failed or did not start.
    Cancelled,
    /// It is done.
    Finished,
}

/// What a game keeps beside its people's stacks (which rules repeat a directive, what rides on one by its id, what its
/// scripts read of the last one): told to take a directive off when the activity it names is over. `()`: nothing.
pub trait DirectiveEnds: SystemParam + 'static {
    /// Ends directive `id` of `body` on its `stack`.
    fn end(param: &mut Self::Item<'_, '_>, body: Entity, stack: &mut DirectiveStack, how: (DirectiveId, End), now: GameTime);
}

/// Takes directive `id` off `stack` under `policy`, into `events`.
pub fn end_directive<P: sf_ai::StackPolicy>(stack: &mut DirectiveStack, (id, how): (DirectiveId, End), now: GameTime, policy: &P, events: &mut Vec<sf_ai::DirectiveDone>) {
    match how {
        End::Cancelled => {
            stack.cancel_where(now, policy, events, |d| d.id == id);
        }
        End::Finished => {
            stack.finish(id, now, policy, events);
        }
    }
}

impl DirectiveEnds for () {
    fn end((): &mut (), _: Entity, stack: &mut DirectiveStack, how: (DirectiveId, End), now: GameTime) {
        end_directive(stack, how, now, &ModernPolicy, &mut Vec::new());
    }
}

/// Activities on the fixed tick, in [`HostSystems::Activity`]: their stages, and the clips they play over a spot. `W`: the
/// person's [`Routine`], `D`: what follows a directive's end. The slot uses take their orders with
/// `slot_use::add::<W, WalkerActivity>`, the hands with [`crate::npc_hold::add`]; a lost body ends them with
/// [`crate::body_lost::add`].
pub fn add<W: Routine, D: DirectiveEnds>(app: &mut App) {
    app.init_resource::<FramesDone>()
        .init_resource::<ActivityBodiesRead>()
        .init_resource::<LifeProps>()
        .init_resource::<LifePlaces>()
        .add_message::<HoldProp>()
        .add_message::<UseHeld>()
        .add_message::<LetGo>()
        .add_message::<InterruptUse>()
        .add_message::<ActivityOver>()
        .add_message::<ActivityInPlace>()
        .add_observer(crate::standing::stop_on_remove)
        .add_systems(Last, count_frames)
        .add_systems(
            FixedUpdate,
            (drive_activities::<W, D>, crate::standing::play_spot_clips.run_if(any_with_component::<WalkerActivity>))
                .chain()
                .run_if(resource_exists::<InteractionClaims>)
                .run_if(resource_exists::<AiDirectives>)
                .in_set(sf_ai_bevy::AiThinkSystems)
                .in_set(HostSystems::Activity),
        );
}

/// The quantities of things (activity model 2's state on things), saved with each placement ([`PROPS_STATE_OWNER`]).
#[derive(Resource, Debug, Default)]
pub struct LifeProps {
    pub props: Props,
    /// The placement of each thing, once loaded from the overlay.
    placements: Vec<(Thing, PlacementId)>,
}

/// A thing's id for a placement.
#[must_use]
pub fn thing_of(id: PlacementId) -> Thing {
    #[expect(clippy::cast_possible_truncation, reason = "the two halves folded into one id")]
    let t = (id.0 as u64) ^ ((id.0 >> 64) as u64).rotate_left(1);
    Thing(t)
}

fn slot_thing(slot: SlotRef) -> Thing {
    Thing(thing_of(slot.placement).0 ^ (u64::from(slot.slot) + 1).rotate_left(56))
}

fn encode(props: &Props, thing: Thing) -> Vec<u8> {
    let mut out = Vec::new();
    for (q, v) in props.of(thing) {
        let name = q.as_bytes();
        out.push(u8::try_from(name.len()).unwrap_or(u8::MAX));
        out.extend_from_slice(&name[..name.len().min(usize::from(u8::MAX))]);
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn decode(bytes: &[u8]) -> Vec<(String, f32)> {
    let (mut out, mut at) = (Vec::new(), 0);
    while let Some(&len) = bytes.get(at) {
        let (start, end) = (at + 1, at + 1 + usize::from(len));
        let (Some(name), Some(v)) = (bytes.get(start..end), bytes.get(end..end + 4)) else { break };
        let v = f32::from_le_bytes(v.try_into().unwrap_or_default());
        out.push((String::from_utf8_lossy(name).into_owned(), v));
        at = end + 4;
    }
    out
}

impl LifeProps {
    /// Binds `thing` to its placement and reads its saved quantities, once.
    pub fn load(&mut self, overlay: Option<&WorldOverlay>, thing: Thing, id: PlacementId) {
        if self.placements.iter().any(|(t, _)| *t == thing) {
            return;
        }
        self.placements.push((thing, id));
        let Some(overlay) = overlay else { return };
        let o = overlay.0.read().unwrap_or_else(std::sync::PoisonError::into_inner);
        for (q, v) in o.state(id, PROPS_STATE_OWNER).map(decode).unwrap_or_default() {
            self.props.set(thing, &q, v);
        }
    }

    /// Writes `thing`'s quantities to its placement's blob.
    fn save(&self, overlay: Option<&WorldOverlay>, thing: Thing) {
        let (Some(overlay), Some((_, id))) = (overlay, self.placements.iter().find(|(t, _)| *t == thing)) else { return };
        overlay.0.write().unwrap_or_else(std::sync::PoisonError::into_inner).set_state(*id, PROPS_STATE_OWNER, encode(&self.props, thing));
    }

    /// The placement's quantities are gone (a prop refilled, replaced): the next start gives it its start values.
    pub fn forget(&mut self, overlay: Option<&WorldOverlay>, id: PlacementId) {
        let thing = thing_of(id);
        self.props.forget(thing);
        if let Some(overlay) = overlay {
            overlay.0.write().unwrap_or_else(std::sync::PoisonError::into_inner).clear_state(id, PROPS_STATE_OWNER);
        }
    }
}

/// A job the host carries out.
#[derive(Debug)]
struct Running {
    id: JobId,
    job: Job,
    label: String,
    work: Work,
}

/// The activity an actor runs (module docs).
#[derive(Component, Debug)]
#[allow(clippy::struct_excessive_bools, reason = "one latch each")]
pub struct WalkerActivity {
    directive: DirectiveId,
    source: DirectiveSource,
    /// What a `Do` directive chose (`None`: the directive names the activity itself).
    choice: Option<Doing>,
    activity: Arc<Activity>,
    /// The table it started with (a reload applies to the next start).
    lib: Arc<LifeTable>,
    runner: Runner,
    /// By role.
    filled: Vec<Filled>,
    /// By role: what the runner knows it as.
    things: Vec<Bound>,
    base: Option<WantBase>,
    /// The slot it has the body in, or on its way in or out.
    slot: Option<ActivitySlot>,
    /// Where a base at a spot has the body stand (its feet), and which way that faces.
    spot: Option<(Vec3, Option<f32>)>,
    /// This body has none of that base's loop clips: a stand-in for it.
    spot_stand_in: bool,
    /// What plays there.
    pub clips: SpotClips,
    jobs: Vec<Running>,
    events: Vec<(JobId, JobEvent)>,
    /// Why it ends, once it does.
    end: Option<Outcome>,
    /// The abort was asked for.
    aborted: bool,
    /// The frame it last wrote a message in ([`FramesDone`]): the links read it before the next one.
    sent: Option<u64>,
    /// How fast its body walked when it started: what a body without a [`Routine::walk_speed`] goes back to.
    pub(crate) walk_mps: f32,
    /// What it was doing when its end was asked for.
    stopped_at: Option<String>,
    /// The base holds the body (or none is wanted): between jobs it waits there.
    ready: bool,
    /// It was said that it does ([`ActivityInPlace`]).
    placed: bool,
}

/// An activity that has not started yet (module docs, "Roles" and "What it did before").
#[derive(Component, Clone, Debug, PartialEq)]
pub struct ActivitySearch {
    directive: DirectiveId,
    choice: Option<Doing>,
    /// Seconds it waited for what the actor did before.
    busy: f32,
    /// Seconds it looked for its roles (`None`: not yet), and since the last look.
    looked: Option<f32>,
    since: f32,
}

/// The body of an activity a `Do` directive chose is in place: in its slot, at its spot (at once for one without a base).
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ActivityInPlace {
    pub actor: Entity,
    pub directive: DirectiveId,
    pub choice: Doing,
    /// Since when.
    pub at: GameInstant,
}

/// An activity is over, or did not start (`Err`: why).
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ActivityOver {
    pub actor: Entity,
    pub directive: DirectiveId,
    pub activity: RecordId,
    /// What a `Do` directive had chosen ([`crate::doing`]).
    pub choice: Option<Doing>,
    pub result: Result<Outcome, String>,
}

/// How far a job is.
#[derive(Debug, Default)]
#[allow(clippy::struct_excessive_bools, reason = "one latch per part of a job")]
struct Work {
    stand: Option<Stand>,
    /// The corridor goal of its walk.
    walk: Option<Vec3>,
    /// How near its goal it got.
    nearest: Option<f32>,
    /// Seconds on the way into its base (a greeting on the way does not count).
    way: f32,
    arrived: bool,
    /// The facing it turns to.
    turn: Option<f32>,
    asked: bool,
    started: bool,
    /// A put-back that found no way to the prop's home.
    not_home: bool,
    /// A move: seconds since its use runs, and how many of its marks fired.
    t: f32,
    marks: usize,
    /// The held use it asked for (a move's, a take's or a put-back's).
    use_id: Option<RecordId>,
    /// It runs a stand-in or a hand use in place ([`StandIn`], [`InPlace`]): removed when no job does.
    stand_in: bool,
}

/// Where to stand for a job, chosen once while its target stays where it is.
#[derive(Clone, Copy, Debug)]
struct Stand {
    target: Vec3,
    feet: Vec3,
    /// `None`: the target itself, from as far as a hand use is asked (or, for a spot, as the body faces).
    yaw: Option<f32>,
    /// So near that the link aligns the body: no steps.
    near: bool,
}

impl SlotOrder for WalkerActivity {
    fn slot(&self) -> Option<ActivitySlot> {
        self.slot
    }

    fn directive(&self) -> DirectiveId {
        self.directive
    }

    fn source(&self) -> DirectiveSource {
        self.source
    }
}

impl WalkerActivity {
    /// The activity record it runs.
    #[must_use]
    pub fn activity(&self) -> &Arc<Activity> {
        &self.activity
    }

    /// What fills each role, in the record's order.
    #[must_use]
    pub fn filled(&self) -> &[Filled] {
        &self.filled
    }

    #[must_use]
    pub fn directive(&self) -> DirectiveId {
        self.directive
    }

    /// The choice of the `Do` directive it performs, if it is one's.
    #[must_use]
    pub fn choice(&self) -> Option<&Doing> {
        self.choice.as_ref()
    }

    /// What it does now, in the record's words (`enter seat`, `take drink`, `use drink drink`, `put back drink`,
    /// `play <clip>`, `leave seat`, `abort`), `wait` between jobs in its base, `seek` before.
    #[must_use]
    pub fn doing(&self) -> String {
        let between = if self.ready { "wait" } else { "seek" };
        self.jobs.last().map_or_else(|| between.to_owned(), |j| j.label.clone())
    }

    /// Whether it has the body in its slot, or on the way in or out.
    #[must_use]
    pub fn in_slot(&self) -> bool {
        self.slot.is_some_and(|s| s.stop.is_none())
    }

    /// The base at a spot a stand-in holds the body in (dev label).
    #[must_use]
    pub fn stand_in(&self) -> Option<&RecordId> {
        self.base.as_ref().filter(|_| self.spot.is_some() && self.spot_stand_in).map(|b| &b.base)
    }

    /// The clip over its spot that a stand-in stands for (dev label).
    #[must_use]
    pub fn stand_in_clip(&self) -> Option<&str> {
        self.jobs.iter().filter(|r| r.work.asked && self.clips.once.is_none()).find_map(|r| match &r.job {
            Job::Clip { clip, .. } => Some(clip.as_str()),
            _ => None,
        })
    }

    /// The clip that plays over its base at a spot (the base's loop too), and whether it is played once.
    #[must_use]
    pub fn clip(&self) -> Option<(&str, bool)> {
        self.clips.playing()
    }

    /// What it has of the body: the pose and the hands, and what else the clip it plays moves.
    fn ask(&self) -> BodyAsk {
        let plays = self.clips.playing().is_some_and(|(_, once)| once);
        let clip = self.jobs.iter().filter(|_| plays).find_map(|r| if let Job::Clip { channels, .. } = r.job { Some(channels) } else { None });
        BodyAsk { needs: RUNNING.needs.and(clip.unwrap_or(Channels::NONE)), ..RUNNING }
    }

    /// Where its spot is, or the one it walks to.
    pub fn stands(&self) -> Option<Vec3> {
        let goes = self.jobs.iter().filter(|r| matches!(r.job, Job::Enter { slot: None, .. })).find_map(|r| Some(r.work.stand?.feet));
        self.spot.map(|s| s.0).or(goes)
    }

    /// Its turn before a use, restored after the corridor's idle reset.
    pub fn intent(&self) -> Option<LocomotionIntent> {
        let yaw = self.jobs.iter().find_map(|j| j.work.turn)?;
        Some(LocomotionIntent { desired_facing: Some(yaw), ..LocomotionIntent::IDLE })
    }

    /// Whether `nav` walks where this activity sent it.
    pub fn walks(&self, nav: &NavCorridor) -> bool {
        self.jobs.iter().any(|j| goes_to(nav, j.work.walk))
    }

    fn role_of(&self, thing: &Bound) -> Option<usize> {
        self.things.iter().position(|b| b.thing == thing.thing)
    }

    fn prop(&self, role: usize) -> Option<Entity> {
        match self.filled.get(role) {
            Some(Filled::Prop(e)) => Some(*e),
            _ => None,
        }
    }

    fn slot_of(&self, role: usize) -> Option<SlotRef> {
        match self.filled.get(role) {
            Some(Filled::Slot(s)) => Some(*s),
            _ => None,
        }
    }

    /// The links have read what it last wrote.
    fn answered(&self, frames: u64) -> bool {
        self.sent.is_none_or(|f| frames > f)
    }

    fn role_name(&self, thing: &Bound) -> &str {
        self.role_of(thing).and_then(|r| self.activity.roles.get(r)).map_or("?", |r| r.name.as_str())
    }

    /// `job` in the record's words.
    fn label(&self, job: &Job) -> String {
        let place = |base: &RecordId, s: &Option<Bound>| s.as_ref().map_or_else(|| base.as_str().to_owned(), |b| self.role_name(b).to_owned());
        match job {
            Job::Enter { base, slot, .. } => format!("enter {}", place(base, slot)),
            Job::Leave { base, slot, .. } => format!("leave {}", place(base, slot)),
            Job::Take { thing, .. } => format!("take {}", self.role_name(thing)),
            Job::Return { thing, .. } => format!("put back {}", self.role_name(thing)),
            Job::Play { use_id, thing, .. } => {
                let name = use_id.as_str().strip_prefix(thing.class.as_str()).map_or(use_id.as_str(), |n| n.trim_start_matches('.'));
                format!("use {} {name}", self.role_name(thing))
            }
            Job::Clip { clip, .. } => format!("play {clip}"),
            Job::Drop { thing } => format!("drop {}", self.role_name(thing)),
            Job::Abort { .. } => "abort".to_owned(),
        }
    }

    /// What the brain wants of the runner now (module docs).
    fn wanted(&self) -> Wanted {
        if let Some(end) = &self.end {
            let leave = if *end == Outcome::Preempted { Leave::Urgent } else { Leave::Polite };
            return Wanted { base: None, riders: Vec::new(), leave };
        }
        let roles = self.activity.roles.iter().zip(&self.things).map(|(r, b)| (r.name.clone(), b.clone())).collect();
        Wanted {
            base: self.base.clone(),
            riders: vec![WantRider { activity: self.activity.id.clone(), need: Need::Must, roles }],
            leave: Leave::Polite,
        }
    }
}

/// A free prop at rest.
pub struct Loose {
    pub entity: Entity,
    /// Its quantities' key.
    pub thing: Thing,
    pub class: RecordId,
    pub at: Vec3,
    /// Where it belongs.
    home: Vec3,
}

/// Where the roles are looked for.
#[derive(Clone, Copy)]
struct Look {
    feet: Vec3,
    /// Around the actor, `interact.activity.find_m`.
    find_m: f32,
    /// A `Do`'s choice: in its area instead (its middle and reach).
    area: Option<(Vec3, f32)>,
}

impl Look {
    fn covers(&self, p: Vec3) -> bool {
        let (at, m) = self.area.unwrap_or((self.feet, self.find_m));
        p.distance(at) <= m
    }

    /// How far round the actor that reaches.
    fn radius(&self) -> f32 {
        self.area.map_or(self.find_m, |(at, m)| at.distance(self.feet) + m)
    }
}

/// Frames whose `Update` is over.
#[derive(Resource, Default)]
pub struct FramesDone(u64);

pub fn count_frames(mut frames: ResMut<FramesDone>) {
    frames.0 += 1;
}

/// Fills `activity`'s roles for the body at `look.feet` (module docs); `homes`: the pieces'. `Err`: the role nobody fills.
fn fill(
    activity: &Activity,
    (look, key, priority, seats): (Look, UserKey, u8, &BodySeats),
    shell: &Shell<'_>,
    stand_ins: bool,
    (props, homes): (&[Loose], &Homes<'_>),
    landmarks: &dyn Fn(&str) -> Vec<(PlacementId, Vec3)>,
    reserved: &[Filled],
) -> Result<Vec<Filled>, String> {
    let feet = look.feet;
    let mut filled: Vec<Option<Filled>> = vec![None; activity.roles.len()];
    let tags: Vec<TagId> = npc_tags().collect();
    if let Some(own) = activity.roles.iter().find(|r| r.kind == RoleKind::Own) {
        return Err(format!("the role {:?} is a thing the actor carries: not hosted yet", own.name));
    }
    for (i, role) in activity.roles.iter().enumerate() {
        let Find::Slot { all } = &role.find else { continue };
        // The props the activity wants near `slot`, each the nearest one left.
        let near = |slot: SlotRef| -> Option<Vec<(usize, Entity)>> {
            let mut at = shell.index.0.get(slot)?.world.translation;
            if let Some((home, now)) = homes.stored(slot.placement).zip(shell.object(slot)) {
                at = home.pos.to_f64().as_vec3() + home.rotation * now.rotation.inverse() * (at - now.translation);
            }
            let mut got: Vec<(usize, Entity)> = Vec::new();
            for (j, role) in activity.roles.iter().enumerate() {
                let Find::Near { role: near, within_m } = role.find else { continue };
                if near != Some(i) || role.kind != RoleKind::Prop {
                    continue;
                }
                let best = props
                    .iter()
                    .filter(|p| role.classes.contains(&p.class) && p.home.distance(at) <= within_m && look.covers(p.at))
                    .filter(|p| !got.iter().any(|g| g.1 == p.entity) && !filled.contains(&Some(Filled::Prop(p.entity))))
                    .min_by(|a, b| a.home.distance(at).total_cmp(&b.home.distance(at)))?;
                got.push((j, best.entity));
            }
            Some(got)
        };
        // A slot this body has no clips for, and no stand-in: why none is found.
        let unplayable = std::cell::RefCell::new(None);
        let terms = |slot: SlotRef, stand_ins: bool| {
            let this = Filled::Slot(slot);
            let covered = shell.index.0.get(slot).is_some_and(|s| look.covers(s.world.translation));
            if !covered || reserved.contains(&this) || filled.contains(&Some(this)) {
                return None;
            }
            let def = shell.def_slot(slot)?;
            if !shell.performs(seats, def, stand_ins) {
                unplayable.borrow_mut().get_or_insert_with(|| def.clips.0.clone());
                return None;
            }
            let terms = shell.terms(slot)?;
            shell.claims.0.would_claim(slot, &terms, key, &tags, priority).ok()?;
            near(slot).map(|_| terms)
        };
        let want = TagFilter { all: all.iter().copied().collect(), ..TagFilter::default() };
        let q = PickQuery { near: feet, radius: look.radius(), want: &want, user: SlotUser { tags: &tags, need: None }, key, priority };
        // One it has the clips for first, then one a stand-in holds it in.
        let pick = |stand_ins: bool| pick_slot(&shell.index.0, &shell.claims.0, &q, |s| terms(s, stand_ins), |_| true);
        let picked = pick(false).or_else(|| stand_ins.then(|| pick(true)).flatten());
        let Some((slot, props)) = picked.and_then(|p| Some((p.slot, near(p.slot)?))) else {
            let why = unplayable.into_inner().map_or_else(String::new, |family| {
                let off = if stand_ins { "no base record for it" } else { "stand-ins are off (perform.stand_ins)" };
                format!("; not playable: this body has no loop clip for {family:?} and {off}")
            });
            return Err(format!("no free slot for {:?} (with what goes near it) within {} m{why}", role.name, look.radius()));
        };
        filled[i] = Some(Filled::Slot(slot));
        for (j, e) in props {
            filled[j] = Some(Filled::Prop(e));
        }
    }
    let mut marks: Vec<(PlacementId, Vec3)> = Vec::new();
    for (i, role) in activity.roles.iter().enumerate() {
        let Find::Landmark { is, within_m } = &role.find else { continue };
        // As a prop: in the whole chosen area, else within its own distance.
        let within = if look.area.is_some() { look.radius() } else { *within_m };
        let near = landmarks(is).into_iter().filter(|(_, at)| look.covers(*at) && at.distance(feet) <= within);
        let Some(best) = near.min_by(|a, b| a.1.distance(feet).total_cmp(&b.1.distance(feet))) else {
            return Err(format!("no {is:?} for {:?} within {within} m", role.name));
        };
        marks.push(best);
        filled[i] = Some(Filled::Landmark(best.0));
    }
    // The props near no slot: around the actor, or near a prop or landmark already found.
    while let Some((j, at, within_m)) = activity.roles.iter().enumerate().find_map(|(j, role)| {
        let Find::Near { role: near, mut within_m } = role.find else { return None };
        if near.is_none() && look.area.is_some() {
            // Around the actor is the whole chosen area, the nearest first.
            within_m = look.radius();
        }
        let at = match near.map(|r| filled[r]) {
            None => feet,
            Some(Some(Filled::Prop(e))) => props.iter().find(|p| p.entity == e)?.home,
            Some(Some(Filled::Landmark(id))) => marks.iter().find(|m| m.0 == id)?.1,
            Some(_) => return None,
        };
        filled[j].is_none().then_some((j, at, within_m))
    }) {
        let role = &activity.roles[j];
        let off = |p: &Loose| if at == feet { p.at.distance(at) } else { p.home.distance(at) };
        let best = props
            .iter()
            .filter(|p| role.classes.contains(&p.class) && off(p) <= within_m && look.covers(p.at))
            .filter(|p| !filled.contains(&Some(Filled::Prop(p.entity))))
            .min_by(|a, b| off(a).total_cmp(&off(b)));
        let Some(best) = best else { return Err(format!("no free thing for {:?} within {within_m} m", role.name)) };
        filled[j] = Some(Filled::Prop(best.entity));
    }
    filled.into_iter().collect::<Option<Vec<_>>>().ok_or_else(|| "a role is near nothing that was found".to_owned())
}

/// What the host writes.
#[derive(SystemParam)]
pub struct Asks<'w> {
    hold: MessageWriter<'w, HoldProp>,
    use_held: MessageWriter<'w, UseHeld>,
    let_go: MessageWriter<'w, LetGo>,
    claim: MessageWriter<'w, ClaimRequest>,
}

/// What the host reads of one actor.
#[allow(clippy::struct_excessive_bools, reason = "one observation each")]
struct Body<'a> {
    entity: Entity,
    space: &'a BodySpace,
    mover: &'a Mover,
    /// Has the routine the held-prop link asks for.
    walker: bool,
    walk_mps: f32,
    held: Option<&'a HeldProp>,
    holds: bool,
    active: Option<&'a ActiveUse>,
    slot_use: Option<&'a WalkerSlotUse>,
    claims_slot: bool,
    pending_hold: bool,
    emptying: bool,
    refused: Option<&'a HoldRefused>,
    taken: Option<&'a TakenFrom>,
    greets: bool,
    reacts: bool,
    /// A hand holds a light up.
    light: bool,
    /// Has a [`StandIn`] or [`InPlace`] of its jobs.
    stood_in: bool,
}

impl Body<'_> {
    /// In no slot, and on no way in or out of one.
    fn out_of_slots(&self) -> bool {
        self.slot_use.is_none() && !self.claims_slot
    }

    fn feet(&self) -> Vec3 {
        self.mover.loco.position.to_f64().as_vec3()
    }
}

/// The values the host works with.
struct Rules<'a> {
    params: &'a InteractParams,
    exec: &'a ExecConfig,
    reach_m: f32,
    frames: u64,
    dt: f32,
    /// `perform.stand_ins`.
    stand_ins: bool,
}

/// Why a use is not played with stand-ins off.
fn not_playable(use_id: &str, seated: bool) -> String {
    let clip = if seated { "no clip that plays over its base" } else { "no clip" };
    format!("not playable: this body has {clip} for {use_id:?} and stand-ins are off (perform.stand_ins)")
}

/// One actor's jobs, over this tick's world.
struct Host<'a, 'w, 's, 'm> {
    world: &'a mut ErrandWorld<'w, 's>,
    asks: &'a mut Asks<'m>,
    nav: Option<&'a mut NavCorridor>,
    queries: Option<&'a mut NavQueries>,
    body: Body<'a>,
    rules: Rules<'a>,
    /// The area of its choice: its middle and reach.
    area: Option<(Vec3, f32)>,
    /// Where activities have their bodies stand, this one's too.
    standing: &'a [(Entity, BodySpace, Vec3)],
}

/// What one tick of a job gives.
enum Step {
    /// Still at it.
    On,
    Events(Vec<JobEvent>),
}

fn one(e: JobEvent) -> Step {
    Step::Events(vec![e])
}

fn failed(why: impl Into<String>) -> Step {
    one(JobEvent::Failed(why.into()))
}

impl Host<'_, '_, '_, '_> {
    /// Stops the walk of `work`, if one is under way (a reaction's own walk is not ours to stop).
    fn stand_still(&mut self, work: &mut Work) {
        if work.walk.take().is_some()
            && !self.body.reacts
            && let Some(n) = self.nav.as_deref_mut()
        {
            clear_corridor_goal(n, self.queries.as_deref_mut());
            n.follower.speed = self.body.walk_mps;
        }
    }

    /// Walks to `stand`, then turns to its facing. `None`: there.
    fn go(&mut self, work: &mut Work, stand: &Stand) -> Option<Step> {
        if stand.near {
            return None;
        }
        if !work.arrived {
            let Some(n) = self.nav.as_deref() else { return Some(failed("this body has no way to walk")) };
            let goal = self.world.floor(n, self.body.space, stand.feet).unwrap_or(stand.feet);
            let off = (goal - self.body.feet()).with_y(0.0).length();
            if self.body.greets {
                // It faces the player for now: the walk goes on after.
                self.stand_still(work);
                return Some(one(JobEvent::Progressed));
            }
            if work.walk.is_some() && n.failed.is_some() {
                self.stand_still(work);
                return Some(failed(format!("no path to where it is reached from ({:.2}, {off:.2} m away)", stand.feet)));
            }
            let within = if stand.yaw.is_some() { self.rules.exec.arrive_dist_m } else { self.rules.reach_m };
            if let Some(short) = n.falls_short().filter(|short| work.walk.is_some() && *short > within && !n.awaits_tiles()) {
                self.stand_still(work);
                return Some(failed(format!("no way to where it is reached from ({:.2}, {off:.2} m away): the way ends {short:.2} m before it", stand.feet)));
            }
            if off > within && !(work.walk.is_some() && n.is_arrived()) {
                // The way there may still be built: it waits, no longer than its time on the way (`interact.activity.way_max_s`).
                let waits = work.walk.is_some() && n.stands_for_tiles();
                let speed = self.body.walk_mps * self.body.held.map_or(1.0, |h| h.gates.speed_mul);
                if let Some(n) = self.nav.as_deref_mut() {
                    walk(n, self.queries.as_deref_mut(), self.body.space, &mut work.walk, goal, speed, self.rules.exec.arrive_dist_m);
                }
                return Some(if waits { one(JobEvent::Progressed) } else { progress(work, off, self.rules.exec.progress_min_m) });
            }
            self.stand_still(work);
            work.arrived = true;
        }
        let yaw = stand.yaw?;
        (!self.turned(work, yaw)).then_some(Step::On)
    }

    /// Carries out `job`, one tick on.
    fn step(&mut self, commands: &mut Commands, w: &mut WalkerActivity, job: &Job, work: &mut Work) -> Step {
        let seated = !self.body.out_of_slots() || w.in_slot();
        if matches!(job, Job::Enter { .. }) && !self.body.greets {
            work.way += self.rules.dt;
            if work.way > self.rules.params.activity_way_max_s {
                self.stand_still(work);
                return failed(format!("not there after {:.0} s on the way", self.rules.params.activity_way_max_s));
            }
        }
        match job {
            Job::Enter { base, slot: None, hold, .. } if w.lib.bases.get(base).is_some_and(|b| b.at == BaseAt::Spot) => self.stand_at(w, work, base, hold),
            Job::Enter { slot: None, .. } => one(JobEvent::Done),
            Job::Clip { clip, length_s, .. } => self.clip(w, work, clip, *length_s),
            Job::Leave { slot: None, .. } => {
                w.spot = None;
                one(JobEvent::Done)
            }
            Job::Enter { slot: Some(b), .. } => match w.role_of(b).and_then(|r| w.slot_of(r)) {
                Some(slot) => self.enter(w, work, slot),
                None => failed("no slot fills the role"),
            },
            Job::Leave { .. } => self.leave(w),
            Job::Take { own: true, .. } | Job::Return { own: true, .. } => failed("a thing the actor carries is not hosted yet"),
            Job::Take { thing, .. } => match w.role_of(thing).and_then(|r| w.prop(r)) {
                Some(prop) => self.take(commands, (w, job), work, prop, seated),
                None => failed("no prop fills the role"),
            },
            Job::Return { thing, .. } => match w.role_of(thing).and_then(|r| w.prop(r)) {
                Some(prop) => self.put_back(commands, (w, job), work, prop, seated),
                None => failed("no prop fills the role"),
            },
            Job::Play { use_id, thing, .. } => self.play(commands, (w, job), work, (use_id, thing), seated),
            Job::Drop { .. } => self.empty_hands(commands, work, false),
            Job::Abort { .. } => {
                w.spot = None;
                if let Some(s) = w.slot.as_mut() {
                    s.stop = Some(SlotStop::Preempted);
                }
                self.empty_hands(commands, work, true)
            }
        }
    }

    /// Into a base at a spot: the walk there, the turn, then the body stands on its own feet (module docs, "Jobs").
    fn stand_at(&mut self, w: &mut WalkerActivity, work: &mut Work, base: &RecordId, hold: &str) -> Step {
        // The loop it drew, else another one this body has.
        let loops = if self.has_clip(hold) {
            Some(hold.to_owned())
        } else {
            let parts = w.lib.bases.get(base).map(|b| &b.parts);
            parts.and_then(|p| p.pick_where(BasePart::Loop, &mut |_| FactValue::Missing, self.roll(0), &mut |c| self.has_clip(c))).map(str::to_owned)
        };
        w.spot_stand_in = loops.is_none() && !hold.is_empty();
        if w.spot_stand_in && !self.rules.stand_ins {
            return failed(format!("not playable: this body has no loop clip for {:?} and stand-ins are off (perform.stand_ins)", base.as_str()));
        }
        let stand = match (work.stand, w.activity.spot) {
            (Some(s), _) => s,
            (None, None) => {
                let feet = self.body.feet();
                Stand { target: feet, feet, yaw: None, near: true }
            }
            (None, Some(spot)) => match self.spot(w, spot) {
                Ok(s) => s,
                Err(why) => return failed(why),
            },
        };
        if work.stand.is_none() && !stand.near {
            let (feet, off) = (self.body.feet(), (stand.feet - self.body.feet()).length());
            info!("activity: {} walks from {feet:.2} to its spot {:.2}, {off:.1} m", self.body.entity, stand.feet);
        }
        work.stand = Some(stand);
        if let Some(e) = self.go(work, &stand) {
            return e;
        }
        let off = (stand.feet - self.body.feet()).with_y(0.0).length();
        info!("activity: {} stands at its spot {:.2} ({off:.2} m off)", self.body.entity, stand.feet);
        if w.spot_stand_in {
            info!("activity: {}: a stand-in holds the base {}", self.body.entity, base.as_str());
        }
        w.spot = Some((stand.feet, stand.yaw));
        w.clips.hold = loops;
        one(JobEvent::Done)
    }

    /// A clip over the spot, played once (module docs, "Clips over a spot").
    fn clip(&mut self, w: &mut WalkerActivity, work: &mut Work, clip: &str, length_s: Option<f32>) -> Step {
        if self.body.greets {
            return one(if work.asked { JobEvent::Done } else { JobEvent::Progressed });
        }
        if !work.asked {
            if let Some(yaw) = w.spot.and_then(|s| s.1)
                && !self.turned(work, yaw)
            {
                return Step::On;
            }
            let has = self.has_clip(clip);
            if !has && !self.rules.stand_ins {
                return failed(not_playable(clip, false));
            }
            work.asked = true;
            if has && !self.body.light {
                w.clips.once = Some((clip.to_owned(), Once::Asked));
            } else {
                let why = if has { "a hand holds a light up" } else { "no clip" };
                info!("activity: {} {}: a stand-in stands for {clip} ({why})", self.body.entity, w.activity.id.as_str());
            }
            return one(JobEvent::Progressed);
        }
        // A light came into the hand before it began.
        w.clips.once.take_if(|o| self.body.light && o.1 == Once::Asked);
        match &w.clips.once {
            Some((_, Once::Over)) => one(JobEvent::Done),
            Some((_, Once::Failed(why))) => failed(why.clone()),
            Some((_, Once::Plays)) => one(JobEvent::Progressed),
            // (Till the body stands: the job's own patience.)
            Some((_, Once::Asked)) => Step::On,
            None => {
                work.t += self.rules.dt;
                // As long as a stand-in of a hand use: out and back.
                let length = length_s.unwrap_or(2.0 * self.rules.params.use_reach_s);
                one(if work.t >= length { JobEvent::Done } else { JobEvent::Progressed })
            }
        }
    }

    fn has_clip(&self, clip: &str) -> bool {
        self.body.mover.animator.and_then(|a| self.world.animators.get(a).ok()).is_some_and(|a| crate::standing::has(a, clip))
    }

    /// The body's own draw number `n`, in `0..1`: the same on the same frame.
    fn roll(&self, n: u32) -> f64 {
        let seed = (self.body.entity.to_bits() ^ self.rules.frames.rotate_left(32)).wrapping_add(u64::from(n + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut x = (seed ^ (seed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        #[expect(clippy::cast_precision_loss, reason = "a hash as a share")]
        let share = (x >> 11) as f64 / (1u64 << 53) as f64;
        share
    }

    /// Whether the body faces `yaw`; else it turns there.
    fn turned(&self, work: &mut Work, yaw: f32) -> bool {
        let turned = wrap(yaw - self.body.mover.loco.motion.yaw).abs() <= self.rules.params.use_stand_turn_deg.to_radians();
        work.turn = (!turned).then_some(yaw);
        turned
    }

    /// Whether `feet` leaves the others' activities room.
    fn apart(&self, feet: Vec3) -> bool {
        let others = self.standing.iter().filter(|(e, space, _)| *e != self.body.entity && space.0 == self.body.space.0);
        !others.into_iter().any(|(_, _, at)| at.distance(feet) < self.rules.params.activity_apart_m)
    }

    /// The floor at `want`, if there is some.
    fn floor_at(&self, want: Vec3) -> Option<Vec3> {
        let feet = self.world.floor(self.nav.as_deref()?, self.body.space, want)?;
        ((feet - want).with_y(0.0).length() <= self.rules.exec.arrive_dist_m).then_some(feet)
    }

    /// Whether the body walks straight from `from` to `to`. Floor near a place is not yet floor one gets to from there: the
    /// navmesh has ledges, roofs and yards without a way in.
    fn straight(&self, from: Vec3, to: Vec3) -> bool {
        self.nav.as_deref().is_some_and(|n| self.world.straight(n, self.body.space, from, to))
    }

    /// Some place `range` m from where the body is, straight there over the floor, within the area of its choice (from
    /// outside: round its middle). None is free: where it is.
    fn away(&self, range: [f32; 2]) -> Stand {
        use std::f32::consts::TAU;
        let feet = self.body.feet();
        let inside = |p: Vec3| self.area.is_none_or(|(at, m)| p.distance(at) <= m);
        let from = self.area.filter(|_| !inside(feet)).map_or(feet, |a| a.0);
        #[expect(clippy::cast_possible_truncation, clippy::cast_precision_loss, reason = "a small count, a share")]
        let place = (0..AROUND).find_map(|k| {
            let turn = (self.roll(0) as f32 + k as f32 / AROUND as f32) * TAU;
            let off = (self.roll(k + 1) as f32).mul_add(range[1] - range[0], range[0]);
            self.floor_at(from + bevy_math::Quat::from_rotation_y(turn) * Vec3::Z * off).filter(|p| inside(*p) && self.apart(*p) && self.straight(from, *p))
        });
        let Some(to) = place else { return Stand { target: feet, feet, yaw: None, near: true } };
        let back = feet - to;
        Stand { target: to, feet: to, yaw: Some(back.x.atan2(back.z)), near: false }
    }

    /// Where the activity's spot is for this body, and its facing. `Err`: why there is none.
    fn spot(&mut self, w: &WalkerActivity, spot: StandSpot) -> Result<Stand, String> {
        let (role, off_m) = match spot {
            StandSpot::Away(range) => return Ok(self.away(range)),
            StandSpot::Before { role, off_m } => (role, off_m),
        };
        let name = w.activity.roles.get(role).map_or("?", |r| r.name.as_str());
        let prop = w.prop(role);
        let pose = prop.and_then(|p| self.world.prop_pose(p));
        let mark = match (w.filled.get(role), w.activity.roles.get(role).map(|r| &r.find)) {
            (Some(Filled::Landmark(id)), Some(Find::Landmark { is, .. })) => self.world.landmarks(is).find(|(l, _)| l == id).map(|l| l.1),
            _ => None,
        };
        let target = match w.slot_of(role) {
            Some(s) => self.world.index.as_deref().and_then(|i| i.0.get(s)).map(|s| s.world.translation),
            None => mark.or_else(|| pose.map(|(_, at)| at.pos.to_f64().as_vec3())),
        };
        let target = target.ok_or_else(|| format!("{name:?} is gone"))?;
        let Some(off_m) = off_m else {
            let at = prop.zip(pose).and_then(|(prop, (body, at))| {
                self.world.stand(self.body.entity, self.body.mover, self.body.held, prop, body, &at, PICK_UP_USE, false)
            });
            let (feet, yaw) = at.ok_or_else(|| format!("no place to stand reaches {name:?}"))?;
            return Ok(Stand { target, feet, yaw: Some(yaw), near: false });
        };
        if self.nav.is_none() {
            return Err("this body has no way to walk".to_owned());
        }
        // A landmark stands on its own floor; from a place by it nothing is in the way and nobody stands there.
        let floor_y = mark.map_or(self.body.feet().y, |m| m.y);
        let (up, short_m) = (Vec3::Y * self.body.mover.params.height / 2.0, self.body.mover.params.radius);
        let good = |feet: Vec3| mark.is_none_or(|m| self.apart(feet) && self.world.clear(feet + up, m, short_m));
        let from = (self.body.feet() - target).with_y(0.0).normalize_or(Vec3::Z);
        // The side it comes from first, then further round, alternating.
        (0..AROUND)
            .find_map(|k| {
                #[expect(clippy::cast_precision_loss, reason = "a small count")]
                let turn = k.div_ceil(2) as f32 * std::f32::consts::TAU / AROUND as f32 * if k % 2 == 0 { 1.0 } else { -1.0 };
                let want = (target + bevy_math::Quat::from_rotation_y(turn) * from * off_m).with_y(floor_y);
                let feet = self.floor_at(want).filter(|f| good(*f))?;
                let ahead = target - feet;
                Some(Stand { target, feet, yaw: Some(ahead.x.atan2(ahead.z)), near: false })
            })
            .ok_or_else(|| format!("no free floor {off_m} m from {name:?}"))
    }

    /// Whether `feet` is further from the spot that has the body than a use aligns it (module docs, "Jobs").
    fn off_spot(&self, w: &WalkerActivity, feet: Vec3) -> bool {
        w.spot.is_some_and(|(at, _)| (feet - at).with_y(0.0).length() > self.rules.params.use_stand_max_m)
    }

    fn enter(&mut self, w: &mut WalkerActivity, work: &mut Work, slot: SlotRef) -> Step {
        if !work.asked {
            // The way out of an earlier one first.
            if self.body.slot_use.is_none() {
                w.slot = Some(ActivitySlot { slot, stop: None });
                work.asked = true;
            }
            return Step::On;
        }
        let Some(u) = self.body.slot_use else { return Step::On };
        if u.phase() == SlotPhase::Using(slot) {
            return one(JobEvent::Done);
        }
        if let Some(why) = u.failed() {
            return failed(format!("the slot use gave up ({why:?})"));
        }
        let off = self.world.index.as_deref().and_then(|i| i.0.get(slot)).map(|s| (s.world.translation - self.body.feet()).with_y(0.0).length());
        match off {
            Some(off) => progress(work, off, self.rules.exec.progress_min_m),
            None => failed("the slot is gone"),
        }
    }

    fn leave(&mut self, w: &mut WalkerActivity) -> Step {
        if let Some(s) = w.slot.as_mut() {
            s.stop.get_or_insert(SlotStop::Ended);
        }
        if self.body.out_of_slots() && self.body.active.is_none() { one(JobEvent::Done) } else { Step::On }
    }

    fn take(&mut self, commands: &mut Commands, (w, job): (&mut WalkerActivity, &Job), work: &mut Work, prop: Entity, seated: bool) -> Step {
        if !self.body.walker {
            return failed("this body has no routine, so nothing holds a prop for it");
        }
        let pose = self.world.prop_pose(prop);
        if matches!(self.world.prop_state(self.body.entity, pose.map(|(b, _)| b)), PropState::Gone | PropState::HeldByOther) {
            return failed("the prop is gone");
        }
        if work.asked {
            return if self.body.holds {
                if self.world.carrying(self.body.held, self.body.active) { one(JobEvent::Done) } else { Step::On }
            } else if w.answered(self.rules.frames) && self.body.refused.is_some_and(|r| r.prop == prop) {
                failed("the pick-up was refused")
            } else {
                Step::On
            };
        }
        let Some((body, at)) = pose else { return Step::On };
        let target = at.pos.to_f64().as_vec3();
        let class = self.world.class(prop);
        if seated {
            return self.take_in_place(commands, (w, job), work, (prop, class), target);
        }
        let known = work.stand.filter(|s| s.target.distance(target) <= self.rules.params.use_stand_within_m);
        let stand = if let Some(s) = known {
            s
        } else {
            let at = self.world.stand(self.body.entity, self.body.mover, self.body.held, prop, body, &at, PICK_UP_USE, false);
            let s = Stand { target, feet: at.map_or(target, |s| s.0), yaw: at.map(|s| s.1), near: false };
            *work = Work { stand: Some(s), walk: work.walk, ..Work::default() };
            s
        };
        if self.off_spot(w, stand.feet) {
            self.stand_still(work);
            return self.take_in_place(commands, (w, job), work, (prop, class), target);
        }
        if let Some(e) = self.go(work, &stand) {
            return e;
        }
        let off = (stand.feet - self.body.feet()).with_y(0.0).length();
        if let Some(class) = class.filter(|c| self.clip_here(c, PICK_UP_USE, false).is_none()) {
            // No pick-up clip: a stand-in reaches (else, stand-ins off, the carry takes it at once).
            self.stand_in(commands, (&*w, job), work, &class, PICK_UP_USE, Reach::Take);
        }
        info!("activity: {} stands {off:.2} m from the pick-up's place and reaches for {prop}", self.body.entity);
        self.asks.hold.write(HoldProp { holder: self.body.entity, prop });
        w.sent = Some(self.rules.frames);
        work.asked = true;
        one(JobEvent::Progressed)
    }

    /// A take from the base: the same reach, without leaving it (module docs, "Stand-ins").
    fn take_in_place(&mut self, commands: &mut Commands, (w, job): (&mut WalkerActivity, &Job), work: &mut Work, (prop, class): (Entity, Option<RecordId>), target: Vec3) -> Step {
        let Some(class) = class else { return failed("the prop has no class") };
        if let Some(why) = self.out_of_reach(w, target, &class, PICK_UP_USE) {
            return failed(why);
        }
        if self.clip_here(&class, PICK_UP_USE, true).is_none() && !self.stand_in(commands, (&*w, job), work, &class, PICK_UP_USE, Reach::Take) {
            return failed(not_playable(PICK_UP_USE, true));
        }
        commands.entity(self.body.entity).insert(InPlace);
        work.stand_in = true;
        info!("activity: {} reaches for {prop} from its base", self.body.entity);
        self.asks.hold.write(HoldProp { holder: self.body.entity, prop });
        w.sent = Some(self.rules.frames);
        work.asked = true;
        one(JobEvent::Progressed)
    }

    fn put_back(&mut self, commands: &mut Commands, (w, job): (&mut WalkerActivity, &Job), work: &mut Work, prop: Entity, seated: bool) -> Step {
        if work.asked {
            let over = w.answered(self.rules.frames) && !self.body.holds && self.body.active.is_none();
            return if over { one(JobEvent::Done) } else { Step::On };
        }
        let Some(held) = self.body.held else { return one(JobEvent::Done) };
        let Some((body, _)) = self.world.prop_pose(prop) else { return Step::On };
        if seated {
            return self.put_back_in_place(commands, (w, job), work, prop, body);
        }
        let home = self.world.home(prop).filter(|h| !work.not_home && self.world.can_lie(body, h));
        let Some(place) = home.or(self.body.taken.map(|t| t.0)) else {
            return failed("where it was taken from is not known");
        };
        let target = place.pos.to_f64().as_vec3();
        let stand = if let Some(s) = work.stand.filter(|s| s.target == target) {
            s
        } else {
            // Its home was taken on the way there: a new walk.
            work.arrived = false;
            work.nearest = None;
            let at = self.world.stand(self.body.entity, self.body.mover, Some(held), prop, body, &place, PUT_DOWN_USE, false);
            if at.is_none() && home.is_some() {
                // The link would set it there with no hand.
                return self.not_home(work, prop, "no place to stand reaches it");
            }
            let feet = at.map_or(target, |s| s.0);
            let near = (feet - self.body.feet()).with_y(0.0).length() <= self.rules.params.use_stand_max_m;
            *work.stand.insert(Stand { target, feet, yaw: at.map(|s| s.1), near })
        };
        if self.off_spot(w, stand.feet) {
            self.stand_still(work);
            return self.put_back_in_place(commands, (w, job), work, prop, body);
        }
        match self.go(work, &stand) {
            Some(Step::Events(e)) if home.is_some() && matches!(e.as_slice(), [JobEvent::Failed(_)]) => {
                let JobEvent::Failed(why) = &e[0] else { unreachable!() };
                return self.not_home(work, prop, &why.clone());
            }
            Some(e) => return e,
            None => {}
        }
        let holder = self.body.entity;
        // The link puts it down where it was taken from: here.
        commands.entity(holder).insert(TakenFrom(place));
        let class = held.class.clone();
        let mut use_id = class.as_ref().and_then(|c| self.clip_here(c, PUT_DOWN_USE, false));
        if use_id.is_none()
            && let Some(c) = class.as_ref()
            && self.stand_in(commands, (&*w, job), work, c, PUT_DOWN_USE, Reach::Place)
        {
            use_id.clone_from(&work.use_id);
        }
        if let Some(use_id) = use_id {
            self.asks.use_held.write(UseHeld { holder, use_id });
        } else {
            // A spot is where the prop's bottom goes.
            let world = self.world.physics.as_deref().and_then(|ph| ph.worlds.active_world());
            let low = world.and_then(|p| p.local_bounds(body)).map_or(0.0, |(min, _)| min.y);
            let at = WorldTransform { pos: place.pos.offset(Vec3::Y * low), ..place };
            self.asks.let_go.write(LetGo { holder, at: Some(at) });
        }
        w.sent = Some(self.rules.frames);
        work.asked = true;
        one(JobEvent::Progressed)
    }

    /// `prop` cannot be put on its home: back where it was taken, else the job fails (it is let go of where the body stands).
    fn not_home(&mut self, work: &mut Work, prop: Entity, why: &str) -> Step {
        if self.body.taken.is_none() {
            return failed(format!("{why}, and where it was taken from is not known"));
        }
        info!("activity: {} cannot bring {prop} home ({why}): back where it was taken", self.body.entity);
        self.stand_still(work);
        *work = Work { not_home: true, ..Work::default() };
        Step::On
    }

    /// A move on the thing in the hand: its use, its marks on the record's timing (module docs, "Jobs").
    fn play(&mut self, commands: &mut Commands, (w, job): (&mut WalkerActivity, &Job), work: &mut Work, (use_id, thing): (&RecordId, &Bound), seated: bool) -> Step {
        let prop = w.role_of(thing).and_then(|r| w.prop(r));
        let in_hand = prop.and_then(|p| self.world.prop_pose(p)).is_some_and(|(b, _)| self.world.prop_state(self.body.entity, Some(b)) == PropState::Held);
        let Some(held) = self.body.held.filter(|_| in_hand) else { return failed("it is not in the hand (a move on a thing where it lies is not hosted yet)") };
        if !work.asked {
            let name = use_id.as_str().strip_prefix(thing.class.as_str()).map_or("", |n| n.trim_start_matches('.'));
            let Some(class) = held.class.clone() else { return failed("the held thing has no class") };
            let clip_use = match self.clip_here(&class, name, seated) {
                Some(id) => id,
                None if self.stand_in(commands, (&*w, job), work, &class, name, Reach::Hold) => work.use_id.clone().unwrap_or_else(|| use_id.clone()),
                None => return failed(not_playable(use_id.as_str(), seated)),
            };
            work.use_id = Some(clip_use.clone());
            self.asks.use_held.write(UseHeld { holder: self.body.entity, use_id: clip_use });
            w.sent = Some(self.rules.frames);
            work.asked = true;
            return Step::On;
        }
        let Some(clip_use) = work.use_id.clone() else { return failed("no use was asked") };
        let marks = w.lib.moves.get(use_id).map(|m| m.marks.clone()).unwrap_or_default();
        work.started |= self.body.active.is_some_and(|a| a.use_id == clip_use);
        let mut events = Vec::new();
        if work.started {
            work.t += self.rules.dt;
            let over = self.world.carrying(Some(held), self.body.active);
            while let Some(m) = marks.get(work.marks).filter(|m| over || m.at_s <= work.t) {
                info!("activity: {}: {}: mark {} at {:.2} s", self.body.entity, use_id.as_str(), m.name, work.t);
                events.push(JobEvent::Mark(m.name.clone()));
                work.marks += 1;
            }
            if over {
                events.push(JobEvent::Done);
            }
        }
        if events.is_empty() { Step::On } else { Step::Events(events) }
    }

    /// The hands emptied (the running use's `on_interrupt`, then what is still held); `abort`: and no slot left.
    fn empty_hands(&mut self, commands: &mut Commands, work: &mut Work, abort: bool) -> Step {
        let e = self.body.entity;
        if !work.asked {
            commands.entity(e).insert(EmptyHands::default());
            work.asked = true;
            return Step::On;
        }
        if self.body.emptying || self.body.holds {
            return Step::On;
        }
        commands.entity(e).remove::<TakenFrom>();
        let over = !self.body.pending_hold && (!abort || self.body.out_of_slots()) && self.body.active.is_none();
        if over { one(JobEvent::Done) } else { Step::On }
    }

    /// The use `name` of `class` when this body plays its clip here: in a base (`in_place`) only an upper-body clip,
    /// which plays on the hands over the base's loop.
    fn clip_here(&self, class: &RecordId, name: &str, in_place: bool) -> Option<RecordId> {
        let animator = self.world.animators.get(self.body.mover.animator?).ok()?;
        let table = self.world.uses.as_deref()?.table();
        let id = playable(table, class, name, animator)?;
        (!in_place || table.get(&id).is_some_and(|u| matches!(u.layer, UseLayer::Upper))).then_some(id)
    }

    /// Starts a stand-in for the use `name` of `class` (module docs, "Stand-ins"): its timeline from the move's record
    /// (when the use is one), the [`StandIn`] on the body, `work.use_id` the use. False when stand-ins are off or the
    /// class has no such use.
    fn stand_in(&mut self, commands: &mut Commands, (w, job): (&WalkerActivity, &Job), work: &mut Work, class: &RecordId, name: &str, reach: Reach) -> bool {
        if !self.rules.stand_ins {
            return false;
        }
        let Some(use_id) = self.world.uses.as_deref().and_then(|u| u.table().use_of(class, name)).map(|u| u.id.clone()) else { return false };
        let m = w.lib.moves.get(&use_id);
        let t = stand_in_timeline(reach, self.rules.params.use_reach_s, m.and_then(|m| m.length_s), m.map_or(&[][..], |m| &m.marks));
        let label = w.label(job);
        let marks: Vec<_> = t.marks.iter().map(|m| format!("{} {:.2}", m.name, m.time)).collect();
        info!("activity: {} {}: {label}: a stand-in plays {} ({:.2} s, marks {marks:?})", self.body.entity, w.activity.id.as_str(), use_id.as_str(), t.duration);
        commands.entity(self.body.entity).insert(StandIn { use_id: use_id.clone(), label, timeline: Arc::new(t) });
        work.use_id = Some(use_id);
        work.stand_in = true;
        true
    }

    /// Why `target` (world) is out of the arm's reach from where the body is in its base (seated: its shoulder over the
    /// slot's seat point), for the use `name` of `class` (module docs, "Stand-ins"); `None`: within it.
    fn out_of_reach(&self, w: &WalkerActivity, target: Vec3, class: &RecordId, name: &str) -> Option<String> {
        let table = self.world.uses.as_deref().map(|u| u.table().clone());
        let side = table.as_ref().and_then(|t| t.use_of(class, name).map(|u| carrying_side(u, true))).unwrap_or(RIGHT);
        let animator = self.body.mover.animator.and_then(|a| self.world.animators.get(a).ok());
        let Some(r) = animator.and_then(|anim| reach_body(anim, side == RIGHT, self.body.mover.body_scale, self.rules.params.use_trunk_reach_m)) else {
            return Some("this body has no arm to reach with".to_owned());
        };
        let slot = w.slot.and_then(|s| self.world.index.as_deref()?.0.get(s.slot));
        let shoulder = match (slot, animator) {
            // Seated: the hips are at the slot's seat point (its frame, the top at its band), the shoulder where the
            // rest pose has it from the hips; the way the slot faces. (The live joint is not read: the graph's arm
            // names no shoulder tag, and a headless body has no evaluated pose.)
            (Some(seat), Some(anim)) => {
                let ahead = seat.world.rotation * Vec3::Z;
                let yaw = ahead.x.atan2(ahead.z);
                let skeleton = &anim.asset.skeleton;
                let hips = skeleton.joints_with_tag(sf_anim::tag::HIPS).next().and_then(|j| skeleton.rest_model().get(j).map(|m| Vec3::from(m.translation)));
                match hips {
                    Some(hips) => {
                        let at = seat.world.translation.with_y(seat.world.translation.y + seat.band);
                        at + bevy_math::Quat::from_rotation_y(yaw) * (r.shoulder - hips * self.body.mover.body_scale)
                    }
                    None => r.shoulder_at(seat.world.translation, yaw),
                }
            }
            (Some(seat), None) => {
                let ahead = seat.world.rotation * Vec3::Z;
                r.shoulder_at(seat.world.translation, ahead.x.atan2(ahead.z))
            }
            (None, _) => r.shoulder_at(self.body.feet(), self.body.mover.loco.motion.yaw),
        };
        let off = (target - shoulder).with_y(0.0).length();
        let reach = r.reach(1.0);
        (off > reach).then(|| format!("out of reach from its base: {off:.2} m from the shoulder, the arm reaches {reach:.2} m"))
    }

    /// A put-back from the base (module docs, "Stand-ins"): onto its home when it may lie there, else where it was taken.
    fn put_back_in_place(&mut self, commands: &mut Commands, (w, job): (&mut WalkerActivity, &Job), work: &mut Work, prop: Entity, body: BodyId) -> Step {
        let Some(class) = self.body.held.and_then(|h| h.class.clone()) else { return failed("the held thing has no class") };
        let home = self.world.home(prop).filter(|h| self.world.can_lie(body, h));
        let Some(place) = home.or(self.body.taken.map(|t| t.0)) else {
            return failed("where it was taken from is not known");
        };
        if let Some(why) = self.out_of_reach(w, place.pos.to_f64().as_vec3(), &class, PUT_DOWN_USE) {
            return failed(why);
        }
        let mut use_id = self.clip_here(&class, PUT_DOWN_USE, true);
        if use_id.is_none() {
            if !self.stand_in(commands, (&*w, job), work, &class, PUT_DOWN_USE, Reach::Place) {
                return failed(not_playable(PUT_DOWN_USE, true));
            }
            use_id.clone_from(&work.use_id);
        }
        let Some(use_id) = use_id else { return failed("no put-down use") };
        let holder = self.body.entity;
        commands.entity(holder).insert((TakenFrom(place), InPlace));
        work.stand_in = true;
        info!("activity: {holder} puts {prop} back from its base");
        self.asks.use_held.write(UseHeld { holder, use_id });
        w.sent = Some(self.rules.frames);
        work.asked = true;
        one(JobEvent::Progressed)
    }
}

/// Whether `off` m from the goal is nearer than it got by `least`.
fn progress(work: &mut Work, off: f32, least: f32) -> Step {
    if work.nearest.is_none_or(|n| off + least <= n) {
        work.nearest = Some(off);
        one(JobEvent::Progressed)
    } else {
        Step::On
    }
}

/// How many sides of a thing are tried for a spot before it ([`Host::spot`]).
// tunables: const (sampling of a circle, every 30 degrees)
const AROUND: u32 = 12;

/// What a running activity has of the body: the pose and the hands, for its length.
const RUNNING: BodyAsk = displace(Channels::POSE.and(Channels::HANDS), Channels::HANDS);

/// The base the brain wants for a slot: the base record of its pose family, else of the family's kind.
fn base_of(lib: &LifeTable, shell: &Shell<'_>, slot: SlotRef, bound: Bound) -> Option<WantBase> {
    let family = shell.def_slot(slot)?.clips.0.clone();
    let id = [family.as_str(), clip_kind(&family)].into_iter().map(RecordId::new).find(|id| lib.bases.contains_key(id))?;
    Some(WantBase { base: id, slot: Some(bound) })
}

type ActivityBody<'a, W> = (
    (Entity, &'a AiActor, &'a BodySpace, &'a Mover),
    (Option<&'a mut WalkerActivity>, Option<&'a mut NavCorridor>, Option<&'a mut W>, Option<&'a WalkerSlotUse>),
    (Option<&'a HeldProp>, Option<&'a Holder>, Option<&'a ActiveUse>, (Has<PendingHold>, Has<EmptyHands>), Option<&'a HoldRefused>, Option<&'a TakenFrom>),
    (&'a mut WalkerBody, Has<AiLogicalBody>, Has<Dormant>, Option<&'a ActivitySearch>),
    (Has<StandIn>, Has<InPlace>),
);

/// Those of [`ActivityBody`] that run an activity (a lent body keeps its activity, but is no walker meanwhile).
type RunningActivity<'a> = (Entity, &'a BodySpace, &'a WalkerActivity);
type OnWalker = (With<AiActor>, With<Mover>, With<WalkerBody>);

/// Bodies [`drive_activities`] read whole since the start: those that run an activity or are to start one.
#[derive(Resource, Default)]
pub struct ActivityBodiesRead(pub u64);

/// `FixedUpdate`, after the directives serve and before the slot uses and the wander: starts, runs and ends the
/// activities (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::too_many_lines, clippy::type_complexity)] // system parameters
pub fn drive_activities<W: Routine, D: DirectiveEnds>(
    time: Res<Time>,
    (clock, frames, mut bodies_read): (Option<Res<GameClock>>, Res<FramesDone>, ResMut<ActivityBodiesRead>),
    (mut store, mut ends): (ResMut<AiDirectives>, StaticSystemParam<D>),
    (exec, errand, interact): (Option<Res<AiExecSettings>>, Option<Res<AiErrandSettings>>, Res<InteractionSettings>),
    (defs, slot_frames, stand_ins): (Res<InteractionDefs>, Res<InteractionFrames>, Option<Res<StandInSettings>>),
    (mut life, overlay, places): (ResMut<LifeProps>, Option<Res<WorldOverlay>>, Option<Res<LifePlaces>>),
    mut world: ErrandWorld,
    mut queries: Option<ResMut<NavQueries>>,
    mut commands: Commands,
    mut asks: Asks,
    errands: Query<&WalkerErrand>,
    mut actors: ParamSet<(Query<RunningActivity, OnWalker>, Query<ActivityBody<W>>)>,
    (mut over, mut in_place_now): (MessageWriter<ActivityOver>, MessageWriter<ActivityInPlace>),
) {
    let instant = clock.map_or(GameInstant::ZERO, |c| c.now);
    let now = GameTime::from(instant);
    let exec = exec.map_or_else(ExecConfig::default, |e| e.config);
    let reach_m = errand.map_or_else(|| AiErrandSettings::default().reach_m, |s| s.reach_m);
    let params = interact.0;
    let stand_ins = stand_ins.as_deref().map_or_else(|| StandInSettings::default().on, |s| s.on);
    let overlay = overlay.as_deref();
    let Some(lib) = world.uses.as_deref().map(|u| u.life().clone()) else { return };
    let mut reserved: Vec<Filled> = errands.iter().map(|e| Filled::Prop(e.prop())).collect();
    reserved.extend(actors.p0().iter().flat_map(|(.., w)| w.filled.iter().copied()));
    // Where each activity has its body stand, kept current below.
    let mut standing: Vec<(Entity, BodySpace, Vec3)> =
        actors.p0().iter().filter_map(|(e, space, w)| Some((e, space.clone(), w.stands()?))).collect();
    for (
        (entity, actor, space, mover),
        (w, mut nav, mut routine, slot_use),
        (held, holder, active, (pending_hold, emptying), refused, taken),
        (mut parts, logical, dormant, search),
        (stood_in, in_place),
    ) in &mut actors.p1()
    {
        let stack = store.get(actor.0);
        let reacts = parts.aborts(Part::Activity);
        // Most run none and are asked for none: they leave here.
        let start = if w.is_some() {
            if dormant && !logical {
                continue;
            }
            None
        } else {
            ask_for(&mut parts, Part::Activity, None);
            let serving = stack.filter(|_| !logical && !dormant && !reacts).and_then(|s| s.serving()).and_then(|d| match &d.spec.kind {
                DirectiveKind::Custom(id) => Some((d.id, d.spec.source, lib.activities.get(id)?.clone(), None)),
                // LF-3: what its brain chose ([`crate::doing`]).
                DirectiveKind::Do(x) => {
                    let choice = x.doing.as_ref()?;
                    let activity = lib.activities.get(&choice.activity)?;
                    // One that wants nothing of the body leaves it to the routine (module docs).
                    wants_the_body(activity).then(|| (d.id, d.spec.source, activity.clone(), Some(choice.clone())))
                }
                _ => None,
            });
            let search = search.filter(|s| {
                let on = serving.as_ref().is_some_and(|(id, _, _, choice)| *id == s.directive && *choice == s.choice);
                if !on {
                    commands.entity(entity).remove::<ActivitySearch>();
                }
                on
            });
            let Some(serving) = serving else { continue };
            Some((serving, search))
        };
        bodies_read.0 += 1;
        let key = UserKey::Actor(actor.0);
        let body = Body {
            entity,
            space,
            mover,
            walker: routine.is_some(),
            walk_mps: (routine.as_deref().and_then(Routine::walk_speed))
                .or(w.as_deref().map(|w| w.walk_mps))
                .unwrap_or_else(|| nav.as_deref().map_or(1.0, |n| n.follower.speed)),
            held,
            holds: holder.is_some_and(|h| h.carrier.held().is_some()),
            active,
            slot_use,
            claims_slot: world.claims.as_deref().is_some_and(|c| c.0.hold(key).is_some()),
            pending_hold,
            emptying,
            refused,
            taken,
            greets: parts.taken(Part::Activity, Channel::Pose) == Some(Strength::Borrow),
            reacts,
            light: parts.asked(Part::Light).is_some(),
            stood_in: stood_in || in_place,
        };
        let Some(mut w) = w else {
            let Some(((id, source, activity, choice), search)) = start else { continue };
            let mut search =
                search.cloned().unwrap_or_else(|| ActivitySearch { directive: id, choice: choice.clone(), busy: 0.0, looked: None, since: 0.0 });
            let busy = if body.out_of_slots() {
                parts.below(Part::Activity, Channels::HANDS).then_some("its hands are still at what they did before")
            } else {
                Some("it is still in the slot it was in before")
            };
            let priority = priority_of(source, &interact);
            let found = if let Some(why) = busy {
                if search.busy < params.activity_step_timeout_s {
                    // What it did before is on its way out.
                    if let Some(w) = routine.as_deref_mut() {
                        w.release();
                    }
                    parts.set(Part::Activity, Some(displace(Channels::POSE, Channels::NONE)));
                    search.busy += time.delta_secs();
                    commands.entity(entity).insert(search);
                    continue;
                }
                Err(why.to_owned())
            } else {
                if let Some(looked) = search.looked.as_mut() {
                    *looked += time.delta_secs();
                    search.since += time.delta_secs();
                    if search.since < params.activity_find_every_s {
                        commands.entity(entity).insert(search);
                        continue;
                    }
                    search.since = 0.0;
                }
                let area = choice.as_ref().and_then(|c| places.as_deref()?.areas.get(&c.area));
                let look = Look { feet: body.feet(), find_m: params.activity_find_m, area: area.map(|a| (middle(a), a.reach_m)) };
                find_roles(&activity, &body, (key, priority), &world, (&defs, &slot_frames), (look, stand_ins), (&lib, &life.props), &reserved)
            };
            let name = activity.id.as_str().to_owned();
            match found {
                Ok(filled) => {
                    let (Some(claims), Some(index)) = (world.claims.as_deref(), world.index.as_deref()) else { continue };
                    let shell = Shell { claims, index, defs: &defs, frames: &slot_frames, meshes: None, life: Some(&lib) };
                    let mut things = Vec::with_capacity(filled.len());
                    let mut base = None;
                    for (role, f) in activity.roles.iter().zip(&filled) {
                        let (thing, class) = match *f {
                            Filled::Landmark(id) => (thing_of(id), RecordId::new(if let Find::Landmark { is, .. } = &role.find { is } else { "" })),
                            Filled::Slot(s) => (slot_thing(s), RecordId::new(&shell.def_slot(s).map(|d| d.clips.0.clone()).unwrap_or_default())),
                            Filled::Prop(e) => {
                                let id = world.pivots.get(e).map(|(_, p)| p.id).ok();
                                let thing = id.map_or(Thing(e.to_bits()), thing_of);
                                if let Some(id) = id {
                                    life.load(overlay, thing, id);
                                }
                                (thing, world.class(e).unwrap_or_else(|| role.classes[0].clone()))
                            }
                        };
                        let bound = Bound { thing, class };
                        if let Filled::Slot(s) = *f
                            && base.is_none()
                            && !activity.bases.is_empty()
                        {
                            base = base_of(&lib, &shell, s, bound.clone()).filter(|b| activity.rides_on(Some(&b.base)));
                            // The base's slot is claimed the moment it is chosen; the slot use adopts the claim.
                            if base.is_some()
                                && let Some(terms) = shell.terms(s)
                            {
                                let op = Op::Claim { slot: s, terms, tags: npc_tags().collect() };
                                asks.claim.write(ClaimRequest(Request { user: key, priority, op }));
                            }
                        }
                        things.push(bound);
                    }
                    if base.is_none() {
                        let spot = activity.bases.iter().find(|b| lib.bases.get(*b).is_some_and(|b| b.at == BaseAt::Spot));
                        base = spot.map(|b| WantBase { base: b.clone(), slot: None });
                    }
                    if base.is_none() && !activity.bases.is_empty() {
                        info!("activity: {entity} {name}: none of its bases is its slot's or stands at a spot (the rider will fail)");
                    }
                    info!("activity: {entity} {name} starts with {filled:?}");
                    if let Some(w) = routine.as_deref_mut() {
                        w.release();
                    }
                    parts.set(Part::Activity, Some(RUNNING));
                    reserved.extend(filled.iter().copied());
                    commands.entity(entity).remove::<ActivitySearch>().insert(WalkerActivity {
                        directive: id,
                        source,
                        choice,
                        activity,
                        lib: lib.clone(),
                        runner: Runner::new(entity.to_bits() ^ frames.0, params.activity_step_timeout_s),
                        filled,
                        things,
                        base,
                        slot: None,
                        spot: None,
                        spot_stand_in: false,
                        clips: SpotClips::default(),
                        jobs: Vec::new(),
                        events: Vec::new(),
                        end: None,
                        aborted: false,
                        sent: None,
                        walk_mps: body.walk_mps,
                        stopped_at: None,
                        ready: false,
                        placed: false,
                    });
                }
                // (A brain that chose it picks something else instead of waiting.)
                Err(why) if busy.is_none() && choice.is_none() && search.looked.unwrap_or(0.0) < params.activity_find_wait_s => {
                    if search.looked.is_none() {
                        info!("activity: {entity} {name} waits to start: {why}");
                        search.looked = Some(0.0);
                    }
                    commands.entity(entity).insert(search);
                }
                Err(why) => {
                    info!("activity: {entity} {name} does not start: {why}");
                    commands.entity(entity).remove::<ActivitySearch>();
                    over.write(ActivityOver { actor: entity, directive: id, activity: activity.id.clone(), choice: choice.clone(), result: Err(why) });
                    // A `Do` goes on: its brain picks again.
                    if let Some(stack) = store.get_mut(actor.0).filter(|_| choice.is_none()) {
                        D::end(&mut ends, entity, stack, (id, End::Cancelled), now);
                    }
                }
            }
            continue;
        };
        let w = &mut *w;
        ask_for(&mut parts, Part::Activity, Some(w.ask()));
        if let Some(r) = routine.as_deref_mut() {
            r.release();
        }
        let preempt = logical
            || body.reacts
            || stack.is_some_and(|s| s.serving().is_none_or(|d| d.id != w.directive) && s.get(w.directive).is_some());
        // Its directive is gone, or a `Do`'s brain chose something else.
        let goes_on = |d: &sf_ai::Directive| match &d.spec.kind {
            DirectiveKind::Do(x) => same_choice(x.doing.as_ref(), w.choice.as_ref()),
            _ => true,
        };
        let ended = !preempt && !stack.and_then(|s| s.get(w.directive)).is_some_and(goes_on);
        let name = w.activity.id.as_str().to_owned();
        let mut cut = None;
        if (preempt || ended) && w.stopped_at.is_none() {
            let why = match () {
                () if logical => "pre-empted (out of range)",
                () if body.reacts => "pre-empted (a reaction)",
                () if preempt => "pre-empted (a directive above it)",
                () => "its directive is over",
            };
            let left = w.jobs.iter().find_map(|r| r.work.walk).map_or_else(String::new, |to| format!(", {:.1} m before {to:.2}", to.distance(body.feet())));
            info!("activity: {entity} {name}: {why}, during {}{left}", w.doing());
            w.stopped_at = Some(w.doing());
        }
        if preempt && !w.aborted {
            w.aborted = true;
            w.end = Some(Outcome::Preempted);
            cut = Some((Strength::Abort, Channels::POSE.and(Channels::HANDS)));
        } else if ended && w.end.is_none() {
            w.end = Some(Outcome::Ended);
        }
        let rules = Rules { params: &params, exec: &exec, reach_m, frames: frames.0, dt: time.delta_secs(), stand_ins };
        let area = w.choice.as_ref().and_then(|c| places.as_deref()?.areas.get(&c.area)).map(|a| (middle(a), a.reach_m));
        let (nav, queries) = (nav.as_deref_mut(), queries.as_deref_mut());
        let mut host = Host { world: &mut world, asks: &mut asks, nav, queries, body, rules, area, standing: &standing };
        if host.body.out_of_slots() {
            w.slot.take_if(|s| s.stop.is_some());
        }
        // The jobs, one tick on (nothing new is done on the tick that pre-empts it).
        let mut jobs = std::mem::take(&mut w.jobs);
        if cut.is_none() {
            jobs.retain_mut(|r| match host.step(&mut commands, w, &r.job, &mut r.work) {
                Step::On => true,
                Step::Events(list) => {
                    let end = list.iter().any(|e| matches!(e, JobEvent::Done | JobEvent::Failed(_)));
                    for e in &list {
                        if let JobEvent::Failed(why) = e {
                            info!("activity: {entity} {name}: {} failed: {why}", r.label);
                        }
                    }
                    w.events.extend(list.into_iter().map(|e| (r.id, e)));
                    if end {
                        host.stand_still(&mut r.work);
                    }
                    !end
                }
            });
        }
        w.jobs = jobs;
        if host.body.stood_in && !w.jobs.iter().any(|r| r.work.stand_in) && !host.body.slot_use.is_some_and(WalkerSlotUse::settling) {
            // The job that ran a stand-in or stayed in its base is over (the base's own settle keeps its stand-in).
            commands.entity(entity).remove::<(StandIn, InPlace)>();
        }
        let wanted = w.wanted();
        let job_events = std::mem::take(&mut w.events);
        // The body's own time (timeouts and rests are seconds of play, not of the game clock).
        let now_ms = u64::try_from(time.elapsed().as_millis()).unwrap_or(u64::MAX);
        let seen = Seen { now_ms, events: &job_events, cut };
        let out = w.runner.tick(&w.lib, &wanted, &seen, &mut life.props, &mut |_| FactValue::Missing);
        for id in &out.stops {
            if let Some(i) = w.jobs.iter().position(|r| r.id == *id) {
                let mut r = w.jobs.remove(i);
                host.stand_still(&mut r.work);
            }
        }
        for f in &out.fired {
            life.save(overlay, f.thing.thing);
            if let sf_interaction_bevy::sf_interaction::life::Effect::Host { name: effect, .. } = &f.effect {
                info!("activity: {entity} {name}: host effect {effect:?} is not hosted yet");
            }
        }
        for (id, job) in out.jobs {
            if matches!(job, Job::Abort { .. }) {
                // One job ends everything.
                for mut r in w.jobs.drain(..) {
                    host.stand_still(&mut r.work);
                }
            }
            if matches!(job, Job::Take { .. }) {
                commands.entity(entity).remove::<(HoldRefused, ReachRefused, PendingHeldUse)>();
            }
            let label = w.label(&job);
            info!("activity: {entity} {name}: {label}");
            w.jobs.push(Running { id, job, label, work: Work::default() });
        }
        if !w.jobs.iter().any(|r| matches!(r.job, Job::Clip { .. }) && r.work.asked) {
            w.clips.once = None;
        }
        if w.spot.is_none() {
            w.clips.hold = None;
        }
        w.clips.off = w.spot.is_none() || host.body.greets || host.body.reacts || host.body.light || w.jobs.iter().any(|r| r.work.walk.is_some());
        w.ready = w.end.is_none() && (w.base.is_none() || out.base == Some(Report::Running));
        if w.ready && !w.placed {
            w.placed = true;
            if let Some(choice) = w.choice.clone() {
                in_place_now.write(ActivityInPlace { actor: entity, directive: w.directive, choice, at: instant });
            }
        }
        if w.end.is_none() {
            let rider = out.riders.iter().find(|(a, _)| *a == w.activity.id).map(|(_, r)| r);
            w.end = match (&out.base, rider) {
                (_, Some(Report::Done)) => Some(Outcome::Done),
                (_, Some(Report::Failed(why))) => Some(Outcome::Failed(format!("{why:?}"))),
                (Some(Report::Failed(why)), _) => Some(Outcome::Failed(format!("the base: {why:?}"))),
                _ => None,
            };
        }
        // A slot it no longer goes to or is in is left without the runner asking.
        let base_busy = w.jobs.iter().any(|r| matches!(r.job, Job::Enter { .. } | Job::Leave { .. } | Job::Abort { .. }));
        if matches!(out.base, None | Some(Report::Failed(_) | Report::Unwound)) && !base_busy
            && let Some(s) = w.slot.as_mut()
        {
            s.stop.get_or_insert(SlotStop::Ended);
        }
        let idle = w.jobs.is_empty() && out.base.is_none() && out.riders.is_empty();
        if w.end.is_some() && idle && host.body.slot_use.is_none() && host.body.claims_slot {
            // The claim taken at the choice, never used by a slot use.
            host.asks.claim.write(ClaimRequest(Request { user: key, priority: priority_of(w.source, &interact), op: Op::Release }));
        }
        let clean = host.body.out_of_slots()
            && host.body.active.is_none()
            && !host.body.holds
            && !host.body.emptying
            && !parts.below(Part::Activity, Channels::HANDS);
        standing.retain(|s| s.0 != entity);
        standing.extend(w.stands().map(|at| (entity, space.clone(), at)));
        let Some(outcome) = w.end.clone().filter(|_| idle && clean) else { continue };
        let at = w.stopped_at.as_ref().map_or_else(String::new, |s| format!(" at {s}"));
        info!("activity: {entity} {name} is over: {outcome:?}{at}");
        over.write(ActivityOver { actor: entity, directive: w.directive, activity: w.activity.id.clone(), choice: w.choice.clone(), result: Ok(outcome.clone()) });
        if let Some(r) = routine.as_deref_mut() {
            r.face(mover.loco.motion.yaw);
        }
        parts.set(Part::Activity, None);
        commands.entity(entity).remove::<(WalkerActivity, StandIn, InPlace)>();
        if let Some(stack) = store.get_mut(actor.0)
            && stack.get(w.directive).is_some()
            && w.choice.is_none()
        {
            let end = match outcome {
                Outcome::Preempted => continue,
                Outcome::Failed(_) => End::Cancelled,
                Outcome::Done | Outcome::Ended => End::Finished,
            };
            D::end(&mut ends, entity, stack, (w.directive, end), now);
        }
    }
}

/// Whether a `Do`'s choice `now` is the one of `then` (its stay may have been made longer).
pub fn same_choice(now: Option<&Doing>, then: Option<&Doing>) -> bool {
    now.zip(then).is_some_and(|(a, b)| a.since == b.since && a.area == b.area && a.offer == b.offer && a.activity == b.activity)
}

/// The free props at rest in `space`, but `reserved`.
pub fn loose_props(world: &ErrandWorld<'_, '_>, space: &BodySpace, reserved: &[Filled]) -> Vec<Loose> {
    let Some(physics) = world.physics.as_deref().and_then(|ph| ph.worlds.get(&space.0)) else { return Vec::new() };
    let held: Vec<BodyId> = world.holders.iter().filter_map(|(_, h)| h.carrier.held()).collect();
    world
        .pivots
        .iter()
        .filter(|(e, p)| p.worldspace == space.0 && !reserved.contains(&Filled::Prop(*e)))
        .filter_map(|(e, p)| {
            let class = world.class(e)?;
            let (b, pose) = world.prop_pose(e)?;
            let rests = physics.velocity(b).is_none_or(|(v, _)| v.length() <= REST_MPS);
            let at = pose.pos.to_f64().as_vec3();
            let home = || world.home(e).map_or(at, |h| h.pos.to_f64().as_vec3());
            (rests && !held.contains(&b)).then(|| Loose { entity: e, thing: thing_of(p.id), class, at, home: home() })
        })
        .collect()
}

/// The roles of `activity` for `body`, from what is around it or in the area of its choice ([`fill`]), there without the
/// things that have nothing left to do ([`used_up`]).
#[allow(clippy::too_many_arguments)] // the activity, the body, the world and what is taken
fn find_roles(
    activity: &Activity,
    body: &Body<'_>,
    (key, priority): (UserKey, u8),
    world: &ErrandWorld<'_, '_>,
    (defs, frames): (&InteractionDefs, &InteractionFrames),
    (look, stand_ins): (Look, bool),
    (lib, quantities): (&LifeTable, &Props),
    reserved: &[Filled],
) -> Result<Vec<Filled>, String> {
    if body.holds {
        return Err("it holds something already".to_owned());
    }
    let (Some(claims), Some(index)) = (world.claims.as_deref(), world.index.as_deref()) else { return Err("no slots here".to_owned()) };
    let Some(animator) = body.mover.animator.and_then(|a| world.animators.get(a).ok()) else { return Err("the body has no animations".to_owned()) };
    let mut props = loose_props(world, body.space, reserved);
    if look.area.is_some() {
        props.retain(|p| !used_up(lib, activity, quantities, (p.thing, &p.class)));
    }
    let shell = Shell { claims, index, defs, frames, meshes: None, life: world.uses.as_deref().map(|u| &**u.life()) };
    fill(activity, (look, key, priority, &BodySeats::of(animator)), &shell, stand_ins, (&props, &world.homes), &|is| world.landmarks(is).collect(), reserved)
}

#[cfg(test)]
#[path = "activity_tests.rs"]
mod tests;
