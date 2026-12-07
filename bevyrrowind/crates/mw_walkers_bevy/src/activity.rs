//! An NPC runs an activity (superfargoth `interaction-activities.md`, ACT2): the walker host of the activity [`Runner`]
//! under a serving `DirectiveKind::Custom(id)` whose `id` is an `sf.interact.activity` record. The runner says what is
//! wanted next ([`Ask`]); this host gets it done through the paths every other use takes and reports back.
//!
//! - **Roles** are found once, when it starts ([`fill`]): the slot by `pick_slot` around the actor
//!   (`interact.activity.find_m`), only one this body can play, free to claim, not another activity's, and with every
//!   prop the activity wants near it; a prop by class, nearest to the slot, at rest, held by nobody, not another
//!   activity's or errand's. Near is from home to home (a chair left out, a cup on the floor: still that table's), and the
//!   prop lies within `find_m` of the actor. A role nobody fills (a prop still loading or settling): the actor goes on with its routine and
//!   looks again every `interact.activity.find_every_s` ([`ActivitySearch`]); after `interact.activity.find_wait_s` it does
//!   not start, and its directive is cancelled.
//! - **What it did before** comes first: while the actor is still in a slot or its hands are at work, the activity holds the
//!   pose (no new walk begins) and waits, at most `interact.activity.step_timeout_s`; then it does not start either. It never
//!   waits for what only borrows a hand.
//! - **Claims.** The claim table gives a body one slot at a time, when it goes there: `Enter` claims. Until then, and for
//!   props, a role is reserved among activities only (the component); whoever else takes it first makes the step fail.
//! - **`Enter` / `Leave`**: the slot use ([`crate::slot_use`]), told the one slot and when to leave it ([`ActivitySlot`]).
//! - **`Take`**: the walk to the pick-up's stand pose (`npc_hold::stand_feet`, as an errand's), all the way, and the turn to
//!   its facing; then [`HoldProp`]. A prop no stand pose reaches is walked to and taken from `ai.errand.reach_m`.
//! - **`PutBack`**: the class's put-down where the prop belongs (`sf_interaction_bevy::home`), walked to first when that is
//!   farther than a body aligns (`interact.use.stand_max_m`); no clip for it: set there at once ([`LetGo`]). Its home taken
//!   by another prop, without a surface, with no way there or out of an arm's reach from anywhere: where
//!   it was taken ([`TakenFrom`]); its home stays what it was.
//! - **`Use`**: [`UseHeld`] with the class's use of that name, done when the carry takes over again.
//! - **Not hosted**, answered `Failed` with the reason: a prop in the hand while in a slot, a use of the slot itself, an undo.
//! - **Ends.** The directive gone from the stack (its `until`, a cancel) ends it the normal way; one pushed above it, a
//!   reaction that owns the actor or tier 0 pre-empt it: [`Ask::Abort`] empties the hands ([`EmptyHands`]: the running use's
//!   `on_interrupt`, then what is still held) and leaves the slot at once. It is over once nothing is held, no use runs and no claim is
//!   left; then the directive is finished. A pre-empted one's directive is still wanted: it stays on the stack and starts
//!   afresh when it serves again, as a `UseNear` does. Ended while it still walks to a slot or a prop, it stops there. A body
//!   that leaves the walker's hands (a fight, a death, a knockdown) pre-empts it at once ([`crate::body_lost`]).
//!
//! The actor stays the host's ([`DirectiveDrive`]) until it is over, the way out included. Log: one info line per ask as it
//! starts and one for the outcome (`activity: ...`), which is also an [`ActivityOver`]. Not saved, as slot uses are not.

use bevy_ecs::prelude::*;
use bevy_log::info;
use bevy_math::Vec3;
use bevy_time::prelude::*;
use sf_ai::errand::PropState;
use sf_ai::slot_use::{SlotPhase, SlotStop};
use sf_ai::{DirectiveId, DirectiveKind, DirectiveSource, ExecConfig, FaceTarget, GameTime};
use sf_ai_bevy::{AiActor, AiDirectives, AiErrandSettings, AiExecSettings, AiLogicalBody};
use sf_controller::LocomotionIntent;
use sf_controller_bevy::{Dormant, Mover};
use sf_coords::WorldTransform;
use sf_interaction_bevy::sf_interaction::activity::{Activity, Ask, Event, Outcome, Role, Runner, Seen, Stop};
use sf_interaction_bevy::sf_interaction::npc::{PickQuery, pick_slot};
use sf_interaction_bevy::sf_interaction::performer::{Ask as BodyAsk, Channel, Channels, Strength};
use sf_interaction_bevy::sf_interaction::{InteractParams, SlotRef, SlotUser, TagFilter, TagId, UserKey};
use sf_interaction_bevy::{
    ActiveUse, HeldProp, Homes, InteractionDefs, InteractionFrames, InteractionSettings, PICK_UP_USE, PUT_DOWN_USE,
};
use sf_nav_bevy::{NavCorridor, NavQueries};
use sf_physics_bevy::Holder;
use sf_records::RecordId;
use sf_sky_bevy::GameClock;

use crate::body_lost::EmptyHands;
use crate::directive_drive::{DirectiveDrive, follow_renewals};
use crate::directives::{AiPackageExtras, Renewing};
use crate::errand::{ErrandWorld, WalkerErrand, walk};
use crate::lead_in::wrap;
use crate::npc_hold::{HoldProp, HoldRefused, LetGo, PendingHeldUse, PendingHold, ReachRefused, TakenFrom, UseHeld, playable};
use crate::performer::{Part, WalkerBody, displace};
use crate::script_ai::{AiRuns, Served, record_runs};
use crate::slot_use::{ActivitySlot, BodySeats, Shell, WalkerSlotUse, goes_to, npc_tags, priority_of};
use crate::walkers::{ActorSpace, Walker, clear_corridor_goal};

/// A prop slower than this rests, m/s.
// tunables: const (solver noise on a settled body, not a feel value)
const REST_MPS: f32 = 0.05;

/// What fills a role.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filled {
    Slot(SlotRef),
    /// The item's pivot entity.
    Prop(Entity),
}

/// The activity an actor runs (module docs).
#[derive(Component, Debug)]
pub struct WalkerActivity {
    directive: DirectiveId,
    source: DirectiveSource,
    runner: Runner,
    /// By role.
    filled: Vec<Filled>,
    /// The slot it has the body in, or on its way in or out.
    slot: Option<ActivitySlot>,
    work: Work,
    /// The frame it last wrote a message in ([`FramesDone`]): the links read it before the next one.
    sent: Option<u64>,
    /// The step it was at when its end was asked for.
    stopped_at: Option<String>,
    rng: u64,
}

/// An activity that has not started yet (module docs, "Roles" and "What it did before").
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(crate) struct ActivitySearch {
    directive: DirectiveId,
    /// Seconds it waited for what the actor did before.
    busy: f32,
    /// Seconds it looked for its roles (`None`: not yet), and since the last look.
    looked: Option<f32>,
    since: f32,
}

/// An activity is over, or did not start (`Err`: why).
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ActivityOver {
    pub actor: Entity,
    pub directive: DirectiveId,
    pub activity: RecordId,
    pub result: Result<Outcome, String>,
}

/// How far the ask under way is.
#[derive(Debug, Default)]
#[allow(clippy::struct_excessive_bools, reason = "one latch per part of an ask")]
struct Work {
    stand: Option<Stand>,
    /// The corridor goal of its walk.
    walk: Option<Vec3>,
    /// How near its goal it got.
    nearest: Option<f32>,
    arrived: bool,
    /// The facing it turns to.
    turn: Option<f32>,
    asked: bool,
    started: bool,
    /// A put-back that found no way to the prop's home.
    not_home: bool,
}

/// Where to stand for an ask, chosen once while its target stays where it is.
#[derive(Clone, Copy, Debug)]
struct Stand {
    target: Vec3,
    feet: Vec3,
    /// `None`: the target itself, from as far as a hand use is asked.
    yaw: Option<f32>,
    /// So near that the link aligns the body: no steps.
    near: bool,
}

impl WalkerActivity {
    #[must_use]
    pub fn runner(&self) -> &Runner {
        &self.runner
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

    pub(crate) fn source(&self) -> DirectiveSource {
        self.source
    }

    pub(crate) fn slot(&self) -> Option<ActivitySlot> {
        self.slot
    }

    /// Its turn before a use, restored after the corridor's idle reset.
    pub(crate) fn intent(&self) -> Option<LocomotionIntent> {
        self.work.turn.map(|yaw| LocomotionIntent { desired_facing: Some(yaw), ..LocomotionIntent::IDLE })
    }

    /// Whether `nav` walks where this activity sent it.
    pub(crate) fn walks(&self, nav: &NavCorridor) -> bool {
        goes_to(nav, self.work.walk)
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
}

/// A number in 0..1 (`SplitMix64`).
fn chance(rng: &mut u64) -> f32 {
    *rng = rng.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let z = (*rng ^ (*rng >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    #[allow(clippy::cast_precision_loss, reason = "16 bits")]
    let x = ((z ^ (z >> 31)) >> 48) as f32 / 65536.0;
    x
}

fn role_name(activity: &Activity, role: usize) -> &str {
    activity.roles.get(role).map_or("?", |(n, _)| n.as_str())
}

/// `ask` in the record's words, for the log.
#[must_use]
pub fn label(activity: &Activity, ask: &Ask) -> String {
    let role = |r: &usize| role_name(activity, *r);
    match ask {
        Ask::Enter(r) => format!("enter {}", role(r)),
        Ask::Leave(r) => format!("leave {}", role(r)),
        Ask::Take(r) => format!("take {}", role(r)),
        Ask::PutBack(r) => format!("put back {}", role(r)),
        Ask::Use { role: r, name } => format!("use {} {name}", role(r)),
        Ask::Undo { role: r, use_id } => format!("undo {} {}", role(r), use_id.as_str()),
        Ask::Wait => "wait".to_owned(),
        Ask::Abort => "abort".to_owned(),
    }
}

fn outcome_text(activity: &Activity, outcome: &Outcome) -> String {
    match outcome {
        Outcome::Done => "done".to_owned(),
        Outcome::Ended => "ended".to_owned(),
        Outcome::Preempted => "pre-empted".to_owned(),
        Outcome::Lost(r) => format!("lost {}", role_name(activity, *r)),
        Outcome::Failed(ask, why) => format!("failed at {}: {why}", label(activity, ask)),
        Outcome::TimedOut(ask) => format!("no progress at {}", label(activity, ask)),
    }
}

/// Frames whose `Update` is over.
#[derive(Resource, Default)]
pub(crate) struct FramesDone(u64);

pub(crate) fn count_frames(mut frames: ResMut<FramesDone>) {
    frames.0 += 1;
}

/// A free prop at rest.
struct Loose {
    entity: Entity,
    class: RecordId,
    at: Vec3,
    /// Where it belongs.
    home: Vec3,
}

/// Fills `activity`'s roles for the body at `feet` (module docs); `homes`: the pieces'. `Err`: the role nobody fills.
fn fill(
    activity: &Activity,
    (feet, key, priority, seats): (Vec3, UserKey, u8, &BodySeats),
    shell: &Shell<'_>,
    find_m: f32,
    (props, homes): (&[Loose], &Homes<'_>),
    reserved: &[Filled],
) -> Result<Vec<Filled>, String> {
    let mut filled: Vec<Option<Filled>> = vec![None; activity.roles.len()];
    let tags: Vec<TagId> = npc_tags().collect();
    for (i, (name, role)) in activity.roles.iter().enumerate() {
        let Role::Slot { all } = role else { continue };
        // The props the activity wants near `slot`, each the nearest one left.
        let near = |slot: SlotRef| -> Option<Vec<(usize, Entity)>> {
            let mut at = shell.index.0.get(slot)?.world.translation;
            if let Some((home, now)) = homes.stored(slot.placement).zip(shell.object(slot)) {
                at = home.pos.to_f64().as_vec3() + home.rotation * now.rotation.inverse() * (at - now.translation);
            }
            let mut got: Vec<(usize, Entity)> = Vec::new();
            for (j, (_, role)) in activity.roles.iter().enumerate() {
                let Role::Prop { any, near, within_m } = role else { continue };
                if *near != i {
                    continue;
                }
                let best = props
                    .iter()
                    .filter(|p| any.contains(&p.class) && p.home.distance(at) <= *within_m && p.at.distance(feet) <= find_m)
                    .filter(|p| !got.iter().any(|g| g.1 == p.entity) && !filled.contains(&Some(Filled::Prop(p.entity))))
                    .min_by(|a, b| a.home.distance(at).total_cmp(&b.home.distance(at)))?;
                got.push((j, best.entity));
            }
            Some(got)
        };
        let terms = |slot: SlotRef| {
            let this = Filled::Slot(slot);
            if reserved.contains(&this) || filled.contains(&Some(this)) {
                return None;
            }
            let terms = shell.def_slot(slot).filter(|d| seats.plays(d)).and_then(|_| shell.terms(slot))?;
            shell.claims.0.would_claim(slot, &terms, key, &tags, priority).ok()?;
            near(slot).map(|_| terms)
        };
        let want = TagFilter { all: all.iter().copied().collect(), ..TagFilter::default() };
        let q = PickQuery { near: feet, radius: find_m, want: &want, user: SlotUser { tags: &tags, need: None }, key, priority };
        let picked = pick_slot(&shell.index.0, &shell.claims.0, &q, terms, |_| true);
        let Some((slot, props)) = picked.and_then(|p| Some((p.slot, near(p.slot)?))) else {
            return Err(format!("no free slot for {name:?} (with what goes near it) within {find_m} m"));
        };
        filled[i] = Some(Filled::Slot(slot));
        for (j, e) in props {
            filled[j] = Some(Filled::Prop(e));
        }
    }
    filled.into_iter().collect::<Option<Vec<_>>>().ok_or_else(|| "a role is near no slot".to_owned())
}

/// What the host writes.
#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct Asks<'w> {
    hold: MessageWriter<'w, HoldProp>,
    use_held: MessageWriter<'w, UseHeld>,
    let_go: MessageWriter<'w, LetGo>,
}

/// What the host reads of one actor.
#[allow(clippy::struct_excessive_bools, reason = "one observation each")]
struct Body<'a> {
    entity: Entity,
    space: &'a ActorSpace,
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
}

const IN_A_SLOT: &str = "no host handles a prop while the body is in a slot";

/// One actor's ask, over this tick's world.
struct Host<'a, 'w, 's, 'm> {
    world: &'a mut ErrandWorld<'w, 's>,
    asks: &'a mut Asks<'m>,
    nav: Option<&'a mut NavCorridor>,
    queries: Option<&'a mut NavQueries>,
    body: Body<'a>,
    rules: Rules<'a>,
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
    fn go(&mut self, work: &mut Work, stand: &Stand) -> Option<Event> {
        if stand.near {
            return None;
        }
        if !work.arrived {
            let Some(n) = self.nav.as_deref() else { return Some(Event::Failed("this body has no way to walk".to_owned())) };
            let goal = self.world.floor(n, self.body.space, stand.feet).unwrap_or(stand.feet);
            let off = (goal - self.body.feet()).with_y(0.0).length();
            if self.body.greets {
                // It faces the player for now: the walk goes on after.
                self.stand_still(work);
                return Some(Event::Progressed);
            }
            if work.walk.is_some() && n.failed.is_some() {
                self.stand_still(work);
                return Some(Event::Failed(format!("no path to where it is reached from ({:.2}, {off:.2} m away)", stand.feet)));
            }
            let within = if stand.yaw.is_some() { self.rules.exec.arrive_dist_m } else { self.rules.reach_m };
            if off > within && !(work.walk.is_some() && n.is_arrived()) {
                let speed = self.body.walk_mps * self.body.held.map_or(1.0, |h| h.gates.speed_mul);
                if let Some(n) = self.nav.as_deref_mut() {
                    walk(n, self.queries.as_deref_mut(), self.body.space, &mut work.walk, goal, speed, self.rules.exec.arrive_dist_m);
                }
                return Some(progress(work, off, self.rules.exec.progress_min_m));
            }
            self.stand_still(work);
            work.arrived = true;
        }
        let yaw = stand.yaw?;
        let turned = wrap(yaw - self.body.mover.loco.motion.yaw).abs() <= self.rules.params.use_stand_turn_deg.to_radians();
        work.turn = (!turned).then_some(yaw);
        (!turned).then_some(Event::Running)
    }

    /// Carries out `ask`, one tick on.
    fn step(&mut self, commands: &mut Commands, w: &mut WalkerActivity, ask: &Ask) -> Event {
        let mut work = std::mem::take(&mut w.work);
        let event = match ask {
            Ask::Enter(r) => self.enter(w, &mut work, *r),
            Ask::Leave(_) => self.leave(w),
            Ask::Use { role, .. } if w.slot_of(*role).is_some() => Event::Failed("no host runs a use of the slot itself".to_owned()),
            Ask::Take(_) | Ask::PutBack(_) | Ask::Use { .. } if w.runner.slot().is_some() => Event::Failed(IN_A_SLOT.to_owned()),
            Ask::Take(r) => self.take(w, &mut work, *r),
            Ask::PutBack(r) => self.put_back(commands, w, &mut work, *r),
            Ask::Use { role, name } => self.run_use(w, &mut work, *role, name),
            Ask::Undo { use_id, .. } => Event::Failed(format!("no host runs {} as an undo", use_id.as_str())),
            Ask::Wait => Event::Running,
            Ask::Abort => self.abort(commands, w, &mut work),
        };
        w.work = work;
        event
    }

    fn enter(&mut self, w: &mut WalkerActivity, work: &mut Work, role: usize) -> Event {
        let Some(slot) = w.slot_of(role) else { return Event::Failed("no slot fills the role".to_owned()) };
        if !work.asked {
            // The way out of an earlier one first.
            if self.body.out_of_slots() {
                w.slot = Some(ActivitySlot { slot, stop: None });
                work.asked = true;
            }
            return Event::Running;
        }
        let Some(u) = self.body.slot_use else { return Event::Running };
        if u.phase() == SlotPhase::Using(slot) {
            return Event::Done { undo: None };
        }
        if let Some(why) = u.failed() {
            return Event::Failed(format!("the slot use gave up ({why:?})"));
        }
        let off = self.world.index.as_deref().and_then(|i| i.0.get(slot)).map(|s| (s.world.translation - self.body.feet()).with_y(0.0).length());
        off.map_or(Event::Running, |off| progress(work, off, self.rules.exec.progress_min_m))
    }

    fn leave(&mut self, w: &mut WalkerActivity) -> Event {
        if let Some(s) = w.slot.as_mut() {
            s.stop.get_or_insert(SlotStop::Ended);
        }
        if self.body.out_of_slots() && self.body.active.is_none() { Event::Done { undo: None } } else { Event::Running }
    }

    fn take(&mut self, w: &mut WalkerActivity, work: &mut Work, role: usize) -> Event {
        let Some(prop) = w.prop(role) else { return Event::Failed("no prop fills the role".to_owned()) };
        if !self.body.walker {
            return Event::Failed("this body has no routine, so nothing holds a prop for it".to_owned());
        }
        if work.asked {
            return if self.body.holds {
                if self.world.carrying(self.body.held, self.body.active) { Event::Done { undo: None } } else { Event::Running }
            } else if w.answered(self.rules.frames) && self.body.refused.is_some_and(|r| r.prop == prop) {
                Event::Failed("the pick-up was refused".to_owned())
            } else {
                Event::Running
            };
        }
        // A prop that is gone is `lost`'s.
        let (true, Some((body, at))) = (self.body.out_of_slots(), self.world.prop_pose(prop)) else { return Event::Running };
        let target = at.pos.to_f64().as_vec3();
        let known = work.stand.filter(|s| s.target.distance(target) <= self.rules.params.use_stand_within_m);
        let stand = if let Some(s) = known {
            s
        } else {
            let at = self.world.stand(self.body.entity, self.body.mover, self.body.held, prop, body, &at, PICK_UP_USE, false);
            let s = Stand { target, feet: at.map_or(target, |s| s.0), yaw: at.map(|s| s.1), near: false };
            *work = Work { stand: Some(s), walk: work.walk, ..Work::default() };
            s
        };
        if let Some(e) = self.go(work, &stand) {
            return e;
        }
        let off = (stand.feet - self.body.feet()).with_y(0.0).length();
        info!("activity: {} stands {off:.2} m from the pick-up's place and reaches for {prop}", self.body.entity);
        self.asks.hold.write(HoldProp { holder: self.body.entity, prop });
        w.sent = Some(self.rules.frames);
        work.asked = true;
        Event::Progressed
    }

    fn put_back(&mut self, commands: &mut Commands, w: &mut WalkerActivity, work: &mut Work, role: usize) -> Event {
        if work.asked {
            let over = w.answered(self.rules.frames) && !self.body.holds && self.body.active.is_none();
            return if over { Event::Done { undo: None } } else { Event::Running };
        }
        let (Some(prop), Some(held), true) = (w.prop(role), self.body.held, self.body.out_of_slots()) else { return Event::Running };
        let Some((body, _)) = self.world.prop_pose(prop) else { return Event::Running };
        let home = self.world.home(prop).filter(|h| !work.not_home && self.world.can_lie(body, h));
        let Some(place) = home.or(self.body.taken.map(|t| t.0)) else {
            return Event::Failed("where it was taken from is not known".to_owned());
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
        match self.go(work, &stand) {
            Some(Event::Failed(why)) if home.is_some() => return self.not_home(work, prop, &why),
            Some(e) => return e,
            None => {}
        }
        let holder = self.body.entity;
        // The link puts it down where it was taken from: here.
        commands.entity(holder).insert(TakenFrom(place));
        if let Some(use_id) = self.playable(held, PUT_DOWN_USE) {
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
        Event::Progressed
    }

    /// `prop` cannot be put on its home: back where it was taken, else the step fails (it is let go of where the body stands).
    fn not_home(&mut self, work: &mut Work, prop: Entity, why: &str) -> Event {
        if self.body.taken.is_none() {
            return Event::Failed(format!("{why}, and where it was taken from is not known"));
        }
        info!("activity: {} cannot bring {prop} home ({why}): back where it was taken", self.body.entity);
        self.stand_still(work);
        *work = Work { not_home: true, ..Work::default() };
        Event::Running
    }

    fn run_use(&mut self, w: &mut WalkerActivity, work: &mut Work, role: usize, name: &str) -> Event {
        let Some(held) = self.body.held.filter(|_| w.runner.held() == Some(role)) else { return Event::Failed("it is not in the hand".to_owned()) };
        let Some(use_id) = self.playable(held, name) else {
            return Event::Failed(format!("this body has no clip for {name:?} of {:?}", held.class.as_ref().map(RecordId::as_str)));
        };
        if !work.asked {
            self.asks.use_held.write(UseHeld { holder: self.body.entity, use_id });
            w.sent = Some(self.rules.frames);
            work.asked = true;
            return Event::Running;
        }
        work.started |= self.body.active.is_some_and(|a| a.use_id == use_id);
        if work.started && self.world.carrying(Some(held), self.body.active) {
            let undo = self.world.uses.as_deref().and_then(|u| u.get(&use_id)).and_then(|u| u.on_leave.clone());
            return Event::Done { undo };
        }
        Event::Running
    }

    /// Everything dropped now: done once nothing is held, runs or is claimed (module docs, "Ends").
    fn abort(&mut self, commands: &mut Commands, w: &mut WalkerActivity, work: &mut Work) -> Event {
        if let Some(s) = w.slot.as_mut() {
            s.stop = Some(SlotStop::Preempted);
        }
        let e = self.body.entity;
        if !work.asked {
            commands.entity(e).insert(EmptyHands::default());
            work.asked = true;
            return Event::Running;
        }
        if self.body.emptying || self.body.holds {
            return Event::Running;
        }
        commands.entity(e).remove::<TakenFrom>();
        let over = !self.body.pending_hold && self.body.out_of_slots() && self.body.active.is_none();
        if over { Event::Done { undo: None } } else { Event::Running }
    }

    fn playable(&self, held: &HeldProp, name: &str) -> Option<RecordId> {
        let animator = self.world.animators.get(self.body.mover.animator?).ok()?;
        playable(self.world.uses.as_deref()?.table(), held.class.as_ref()?, name, animator)
    }

    /// A role whose object is gone while it is needed: the prop in the hand or being taken, the slot the body is in or
    /// goes to. One that goes while nothing needs it is found missing when a step does.
    fn lost(&self, w: &WalkerActivity) -> Option<usize> {
        let ask = w.runner.doing()?;
        let state = |role: usize| w.prop(role).map(|p| self.world.prop_state(self.body.entity, self.world.prop_pose(p).map(|(b, _)| b)));
        let in_hand = || w.runner.held().filter(|r| state(*r) != Some(PropState::Held));
        let in_slot = || w.runner.slot().filter(|r| w.slot_of(*r).is_none_or(|s| self.body.slot_use.map(WalkerSlotUse::phase) != Some(SlotPhase::Using(s))));
        match ask {
            Ask::Abort => None,
            Ask::Take(r) => matches!(state(*r), Some(PropState::Gone | PropState::HeldByOther)).then_some(*r),
            Ask::PutBack(_) if w.work.asked => None,
            Ask::Enter(r) => {
                let indexed = w.slot_of(*r).is_some_and(|s| self.world.index.as_deref().is_some_and(|i| i.0.get(s).is_some()));
                if indexed { in_hand() } else { Some(*r) }
            }
            Ask::Leave(_) => in_hand(),
            _ => in_hand().or_else(in_slot),
        }
    }
}

/// Whether `off` m from the goal is nearer than it got by `least`.
fn progress(work: &mut Work, off: f32, least: f32) -> Event {
    if work.nearest.is_none_or(|n| off + least <= n) {
        work.nearest = Some(off);
        Event::Progressed
    } else {
        Event::Running
    }
}

/// What a running activity has of the body: the pose and the hands, for its length.
const RUNNING: BodyAsk = displace(Channels::POSE.and(Channels::HANDS), Channels::HANDS);

type ActivityBody<'a> = (
    (Entity, &'a AiActor, &'a ActorSpace, &'a Mover, &'a mut DirectiveDrive, Option<&'a mut AiPackageExtras>),
    (Option<&'a mut WalkerActivity>, Option<&'a mut NavCorridor>, Option<&'a mut Walker>, Option<&'a WalkerSlotUse>),
    (Option<&'a HeldProp>, Option<&'a Holder>, Option<&'a ActiveUse>, (Has<PendingHold>, Has<EmptyHands>), Option<&'a HoldRefused>, Option<&'a TakenFrom>),
    (&'a mut WalkerBody, Has<AiLogicalBody>, Has<Dormant>, Option<&'a ActivitySearch>),
);

/// `FixedUpdate`, after the directives serve and before the slot uses and the wander: starts, steps and ends the activities
/// (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::too_many_lines)] // system parameters
pub(crate) fn drive_activities(
    time: Res<Time>,
    (clock, frames): (Option<Res<GameClock>>, Res<FramesDone>),
    (mut store, runs): (ResMut<AiDirectives>, Option<ResMut<AiRuns>>),
    (exec, errand, interact): (Option<Res<AiExecSettings>>, Option<Res<AiErrandSettings>>, Res<InteractionSettings>),
    (defs, slot_frames): (Res<InteractionDefs>, Res<InteractionFrames>),
    mut world: ErrandWorld,
    mut queries: Option<ResMut<NavQueries>>,
    mut commands: Commands,
    mut asks: Asks,
    errands: Query<&WalkerErrand>,
    mut actors: Query<ActivityBody>,
    mut over: MessageWriter<ActivityOver>,
) {
    let now = clock.map_or_else(GameTime::default, |c| GameTime::from(c.now));
    let exec = exec.map_or_else(ExecConfig::default, |e| e.config);
    let reach_m = errand.map_or_else(|| AiErrandSettings::default().reach_m, |s| s.reach_m);
    let params = interact.0;
    let Some(activities) = world.uses.as_deref().map(|u| u.activities().clone()) else { return };
    let mut reserved: Vec<Filled> = errands.iter().map(|e| Filled::Prop(e.prop())).collect();
    reserved.extend(actors.iter().filter_map(|(_, (w, ..), ..)| w).flat_map(|w| w.filled.iter().copied()));
    let policy = Renewing::default();
    let (mut events, mut ran) = (Vec::new(), Vec::new());
    for (
        (entity, actor, space, mover, mut drive, mut extras),
        (w, mut nav, mut walker, slot_use),
        (held, holder, active, (pending_hold, emptying), refused, taken),
        (mut parts, logical, dormant, search),
    ) in &mut actors
    {
        let key = UserKey::Actor(actor.0);
        let body = Body {
            entity,
            space,
            mover,
            walker: walker.is_some(),
            walk_mps: walker.as_deref().map_or(nav.as_deref().map_or(1.0, |n| n.follower.speed), |w| w.driver.walk_speed),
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
            reacts: parts.aborts(Part::Activity),
        };
        let stack = store.get(actor.0);
        let Some(mut w) = w else {
            parts.set(Part::Activity, None);
            let serving = stack.and_then(|s| s.serving()).and_then(|d| match &d.spec.kind {
                DirectiveKind::Custom(id) => Some((d.id, d.spec.source, activities.get(id)?.clone())),
                _ => None,
            });
            let serving = serving.filter(|_| !logical && !dormant && !body.reacts);
            let search = search.filter(|s| {
                let on = serving.as_ref().is_some_and(|(id, ..)| *id == s.directive);
                if !on {
                    commands.entity(entity).remove::<ActivitySearch>();
                }
                on
            });
            let Some((id, source, activity)) = serving else { continue };
            let mut search = search.copied().unwrap_or(ActivitySearch { directive: id, busy: 0.0, looked: None, since: 0.0 });
            let busy = if body.out_of_slots() {
                parts.below(Part::Activity, Channels::HANDS).then_some("its hands are still at what they did before")
            } else {
                Some("it is still in the slot it was in before")
            };
            let found = if let Some(why) = busy {
                if search.busy < params.activity_step_timeout_s {
                    // What it did before is on its way out.
                    if let Some(w) = walker.as_deref_mut() {
                        w.release_held_intent();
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
                let priority = priority_of(source, &interact);
                find_roles(&activity, &body, (key, priority), &world, (&defs, &slot_frames), params.activity_find_m, &reserved)
            };
            let name = activity.id.as_str().to_owned();
            match found {
                Ok(filled) => {
                    info!("activity: {entity} {name} starts with {filled:?}");
                    if let Some(w) = walker.as_deref_mut() {
                        w.release_held_intent();
                    }
                    parts.set(Part::Activity, Some(RUNNING));
                    reserved.extend(filled.iter().copied());
                    commands.entity(entity).remove::<ActivitySearch>().insert(WalkerActivity {
                        directive: id,
                        source,
                        runner: Runner::new(activity),
                        filled,
                        slot: None,
                        work: Work::default(),
                        sent: None,
                        stopped_at: None,
                        rng: entity.to_bits() ^ frames.0,
                    });
                }
                Err(why) if busy.is_none() && search.looked.unwrap_or(0.0) < params.activity_find_wait_s => {
                    if search.looked.is_none() {
                        info!("activity: {entity} {name} waits to start: {why}");
                        search.looked = Some(0.0);
                    }
                    commands.entity(entity).insert(search);
                }
                Err(why) => {
                    info!("activity: {entity} {name} does not start: {why}");
                    commands.entity(entity).remove::<ActivitySearch>();
                    over.write(ActivityOver { actor: entity, directive: id, activity: activity.id.clone(), result: Err(why) });
                    if let Some(stack) = store.get_mut(actor.0) {
                        ran.push((actor.0, Served::of(stack)));
                        stack.cancel_where(now, &policy, &mut events, |d| d.id == id);
                        follow_renewals(&policy, Some(&mut drive), extras.as_mut(), stack);
                    }
                }
            }
            continue;
        };
        if dormant && !logical {
            continue;
        }
        let w = &mut *w;
        parts.set(Part::Activity, Some(RUNNING));
        if let Some(walker) = walker.as_deref_mut() {
            walker.release_held_intent();
        }
        let host_reacts = body.reacts;
        let stop = match stack {
            _ if logical || host_reacts => Some(Stop::Preempt),
            Some(s) if s.serving().is_some_and(|d| d.id == w.directive) => None,
            Some(s) if s.get(w.directive).is_some() => Some(Stop::Preempt),
            _ => Some(Stop::End),
        };
        let activity = w.runner.activity().clone();
        let name = activity.id.as_str();
        if stop.is_some() && w.stopped_at.is_none() {
            let at = w.runner.doing().map_or_else(|| "its start".to_owned(), |a| label(&activity, a));
            let why = match stop {
                Some(Stop::Preempt) if logical => "pre-empted (out of range)",
                Some(Stop::Preempt) if host_reacts => "pre-empted (a reaction)",
                Some(Stop::Preempt) => "pre-empted (a directive above it)",
                _ => "its directive is over",
            };
            info!("activity: {entity} {name}: {why}, during {at}");
            w.stopped_at = Some(at);
        }
        let rules = Rules { params: &params, exec: &exec, reach_m, frames: frames.0 };
        let mut host = Host { world: &mut world, asks: &mut asks, nav: nav.as_deref_mut(), queries: queries.as_deref_mut(), body, rules };
        if host.body.out_of_slots() {
            w.slot.take_if(|s| s.stop.is_some());
        }
        let lost = host.lost(w);
        let doing = w.runner.doing().cloned();
        let event = match &doing {
            // Nothing new is begun on the tick that pre-empts it.
            Some(ask) if *ask == Ask::Abort || stop != Some(Stop::Preempt) => host.step(&mut commands, w, ask),
            _ => Event::Running,
        };
        if let (Some(ask), Event::Failed(why)) = (&doing, &event) {
            info!("activity: {entity} {name}: {} failed: {why}", label(&activity, ask));
        }
        let approaching = match &doing {
            Some(Ask::Enter(_)) => slot_use.is_none_or(|u| !u.has_body()),
            Some(Ask::Take(_)) => !w.work.asked,
            _ => false,
        };
        let rng = &mut w.rng;
        let ask = w.runner.step(&Seen { event, stop, lost, approaching }, time.delta_secs(), params.activity_step_timeout_s, &mut || chance(rng));
        // A slot it gave up on, lost or no longer goes to is left without the runner asking.
        if w.runner.slot().is_none()
            && !matches!(w.runner.doing(), Some(Ask::Enter(_) | Ask::Leave(_) | Ask::Abort))
            && let Some(s) = w.slot.as_mut()
        {
            s.stop.get_or_insert(SlotStop::Ended);
        }
        if w.runner.doing() != doing.as_ref() || ask.is_some() {
            let mut work = std::mem::take(&mut w.work);
            host.stand_still(&mut work);
        }
        if let Some(ask) = &ask {
            if matches!(ask, Ask::Take(_)) {
                commands.entity(entity).remove::<(HoldRefused, ReachRefused, PendingHeldUse)>();
            }
            info!("activity: {entity} {name}: {}", label(&activity, ask));
        }
        let Some(outcome) = w.runner.outcome().filter(|_| host.body.out_of_slots()) else { continue };
        let at = w.stopped_at.as_ref().map_or_else(String::new, |s| format!(" at {s}"));
        info!("activity: {entity} {name} is over: {}{at}", outcome_text(&activity, outcome));
        over.write(ActivityOver { actor: entity, directive: w.directive, activity: activity.id.clone(), result: Ok(outcome.clone()) });
        if let Some(walker) = walker.as_deref_mut() {
            walker.driver.face(FaceTarget::Yaw(mover.loco.motion.yaw), 0.0);
        }
        parts.set(Part::Activity, None);
        commands.entity(entity).remove::<WalkerActivity>();
        if *outcome != Outcome::Preempted
            && let Some(stack) = store.get_mut(actor.0)
            && stack.get(w.directive).is_some()
        {
            ran.push((actor.0, Served::of(stack)));
            stack.finish(w.directive, now, &policy, &mut events);
            follow_renewals(&policy, Some(&mut drive), extras.as_mut(), stack);
        }
    }
    if let Some(mut runs) = runs
        && !events.is_empty()
    {
        record_runs(&mut runs, &ran, &events);
    }
}

/// The roles of `activity` for `body`, from what is around it ([`fill`]).
fn find_roles(
    activity: &Activity,
    body: &Body<'_>,
    (key, priority): (UserKey, u8),
    world: &ErrandWorld<'_, '_>,
    (defs, frames): (&InteractionDefs, &InteractionFrames),
    find_m: f32,
    reserved: &[Filled],
) -> Result<Vec<Filled>, String> {
    if body.holds {
        return Err("it holds something already".to_owned());
    }
    let (Some(claims), Some(index)) = (world.claims.as_deref(), world.index.as_deref()) else { return Err("no slots here".to_owned()) };
    let Some(animator) = body.mover.animator.and_then(|a| world.animators.get(a).ok()) else { return Err("the body has no animations".to_owned()) };
    let physics = world.physics.as_deref().and_then(|ph| ph.worlds.get(&body.space.0));
    let props: Vec<Loose> = world
        .pivots
        .iter()
        .filter(|(e, p)| p.worldspace == body.space.0 && !reserved.contains(&Filled::Prop(*e)))
        .filter_map(|(e, _)| {
            let (b, pose) = world.prop_pose(e)?;
            let rests = physics?.velocity(b).is_none_or(|(v, _)| v.length() <= REST_MPS);
            let free = rests && !world.holders.iter().any(|(_, h)| h.carrier.held() == Some(b));
            let class = world.class(e).filter(|_| free)?;
            let at = pose.pos.to_f64().as_vec3();
            Some(Loose { entity: e, class, at, home: world.home(e).map_or(at, |h| h.pos.to_f64().as_vec3()) })
        })
        .collect();
    let shell = Shell { claims, index, defs, frames, meshes: None };
    fill(activity, (body.feet(), key, priority, &BodySeats::of(animator)), &shell, find_m, (&props, &world.homes), reserved)
}
