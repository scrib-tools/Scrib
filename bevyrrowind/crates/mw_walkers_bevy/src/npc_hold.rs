//! NPC held props (IN9; superfargoth `interaction-carry.md` "NPC", `interaction-object-use.md`): a walker picks up
//! a loose item for a use and holds it in its hands, through the player's one link and the shared host
//! ([`crate::held_host`]).
//!
//! - **Ask.** [`HoldProp`] `{ holder, prop }` (a plan's `Pick`, AI31; a script): the walker gets a physics
//!   `Holder` on first use (limits from the pack's default Strength until NPC attributes reach physics), then
//!   its carrier grabs the item's body directly (`CarryInput::GrabBody`, no pick ray): one link, as the player's.
//!   A carrier grabs only once it has a view (`sf_physics_bevy::carry`, "Tick"): the walker's eye from its mover
//!   ([`walker_view`]), in a `TickView` given with the `Holder` and written every fixed tick ([`walker_tick_view`]).
//!   A walker is a child of its cell with no `CellCoord` of its own, so the camera's view source never sees it
//!   (BG-216: every NPC grab in the game came back `Nothing`, with no word). A grab the carrier refuses is a
//!   [`HoldRefused`] with a warning, never silence.
//! - **Link.** The carried item gets a `HeldProp` (class from the data layers' bindings, gates from its
//!   `<class>.carry` use) and its carry use starts at once: an NPC is always drawn in third person, so the prop
//!   rides its hand (kinematic on the hand pose, `held_host::place`), never the spring. An NPC holds only *for a
//!   use*: an item whose class has no carry use, or too heavy to carry (a drag), is let go at once with a
//!   warning (dragging furniture is IN6's).
//! - **Refused.** A hold the link lets go of at once (no carry use, a drag, no body) leaves a [`HoldRefused`] on the
//!   walker for whoever asked (an errand ends `Blocked`, AI31); the next ask clears it.
//! - **Stand pose** (interaction-object-use.md "Reach and place"). IK only finishes a reach: before a use that
//!   reaches for a resting prop (the first use asked on a grab: the pick-up) or sets one down (the class's
//!   `put_down`, its destination), the link computes where this body stands to reach it with the elbow bent: the
//!   target is the grip the use's carrying hand takes (its grip point; for a put-down, where it ends with the prop on
//!   its destination), reached with that arm (`use_run::stand_for` from the skeleton's rest-pose arm, never the drawn
//!   pose, so it is the same answer at any animation frame or anim LOD and whether the body is drawn; its scale and
//!   `interact.use.stand_share`, facing along the approach). A body with no skeleton (no animator, or no hand IK for
//!   that arm) has no arm to reach with and is refused like a grip out of reach: it could run no hand use anyway (its
//!   host samples no bones), and the refusal's fallbacks still finish a put-down. It sweeps the body's capsule there
//!   in a straight line and, when the move is longer than `interact.use.stand_within_m` or the turn than
//!   `interact.use.stand_turn_deg`, aligns the walker onto it ([`UseAlign`], [`align_uses`]: `lead_in`'s straight
//!   move) before starting the use; meanwhile a grabbed body rests where it was, a carried one stays in the hand. A grip farther from the shoulder than the stand share plus `interact.use.trunk_reach_m` at the
//!   nearest free stand pose, or a move past `interact.use.stand_max_m`, refuses the reach ([`ReachRefused`], with the
//!   numbers, removed with the link or by the next ask). Function before fidelity (no crouch yet, BG-247): a refused
//!   put-down sets the prop on its destination with no reach (as with no clip), a refused plain hold's pick-up takes it
//!   by the carry's attach (as before the reach) unless the grip lies farther than `ai.errand.reach_m` plus the body's
//!   reach (then, as a refused asked pick-up, the prop rests where it was and a [`HoldRefused`] is left). Nothing waits
//!   on a refusal. An errand walks to the stand pose ([`stand_feet`]) before it asks.
//! - **Pick-up.** A plain [`HoldProp`] of a resting prop (no use asked) runs the class's `pick_up` use (`PICK_UP_USE`)
//!   when the body's graph has its clip, with its stand pose and reach; without one the carry takes it at once. A
//!   prop received through a hand-over is never picked up (it is in a hand, not resting).
//! - **Ends.** [`LetGo`] `{ holder, at }` (a plan's `Place`, AI31) puts it down: where it is (`at: None`), or on
//!   `at` (the errand's spot): the destination is the body upright on the spot, its bottom on it, at the yaw it is
//!   carried with ([`upright_on`]). **One put-down path** (interaction-object-use.md "Reach and place"): a walker
//!   whose prop's class has a `put_down` use its graph has a clip for runs it with that destination
//!   (`StartUse::place`): the hand carries the prop there by the clip's `release`, the use ends `Placed` and
//!   [`place_released`] sets the body exactly on it, at rest. With no such use or clip the body is set there at
//!   once. A `put_down` asked through [`UseHeld`] (no spot) puts the prop back where it was taken from
//!   ([`TakenFrom`], a known valid pose); a prop with none (received through a hand-over) on the first surface below
//!   it. A use ending on its own (a stagger's `on_interrupt`) releases it
//!   (`held_host::ends`); the link goes with the grab.
//! - **Give** (IN45, interaction-carry.md "Give"). [`GiveProp`] `{ giver, receiver }` hands what the giver holds to
//!   the receiver over the same link: the giver's `CarryInput::Release` (at rest) and the receiver's `GrabBody` of the
//!   same body in the same frame, in that order (`apply_inputs` reads them in order), so the prop is never loose.
//!   Any two holders: a walker or the player body. Refused (a warning, nothing moves) unless the giver holds something,
//!   the receiver holds nothing (one holder at a time), it can carry the prop (its `HolderLimits`: carry, not drag),
//!   and their feet are within `ai.errand.reach_m`. A walker with no carrier gets one and the hand-over waits a frame
//!   for its first views ([`PendingGive`]); the giver keeps the prop meanwhile. Each side's link follows its carrier
//!   (the giver's use stops, the receiver's carry use starts). How long a giver waits is the errand's
//!   (`ai.errand.give_wait_s`, `crate::errand`).
//! - **Furniture** (`IN6b`, superfargoth `interaction-carry.md` "As built (IN6b)"): the prop may be a movable
//!   piece's `FurniturePivot` (a chair, a stool: a listed piece whose class has a carry use). The hold first loosens
//!   it (`LoosenFurniture`: a dynamic body, the class's `mass_kg`) and grabs it once it is loose; a refused loosen
//!   refuses the hold. The link takes the piece's class from the furniture registry. Put down, it rests once
//!   asleep (fixed again, slots follow, overlay).
//! - **A sequence of uses** (OU5). [`UseHeld`] `{ holder, use_id }` runs another use of the held prop's class
//!   (`cup.pick_up`, `cup.drink`, `cup.put_down`): it waits as a [`PendingHeldUse`], the running use is stopped and
//!   the link starts the pending one in its place (`held_host::ends`: a held use `Stopped` while the walker still
//!   holds hands the prop back to the link). The running use is stopped by the link, only once the walker stands where
//!   the pending one reaches: a put-down's align runs with the carry still holding the prop in the hand. Asked before the grab, it is the first use (a pick-up: the prop rests
//!   until the clip's `attach`). A one-shot use ends at its clip's end and the carry use takes over again; a use
//!   whose clip `release`s (the put-down) lets go at rest where the hand put it. A use of another class is refused.
//! - Carry gates on walker locomotion (`speed_mul` on the errand's walk) are the errand's (`crate::errand`).

use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use sf_interaction_bevy::{
    ActiveUse, Furniture, FurniturePivot, FurnitureRefused, HeldProp, Homes, InteractionData, KeepsHome, LoosenFurniture, ObjectUseData, ObjectUser, PICK_UP_USE,
    PUT_DOWN_USE, PieceState, StartUse, StopUse,
};
use bevy_time::prelude::Time;
use sf_controller::{MoverParams, ProbeQuery};
use sf_interaction_bevy::InteractionSettings;
use sf_interaction_bevy::sf_interaction::InteractParams;
use sf_interaction_bevy::sf_interaction::object_use::{ObjectUse, ObjectUseTable};
use sf_interaction_bevy::sf_interaction::Frame;
use sf_interaction_bevy::sf_interaction::use_run::{ReachBody, faced_grip, hand_on_grip, stand_for, stand_poses, yaw_about_up};
use sf_physics_bevy::GROUND_LAYERS;
use sf_physics_bevy::sf_physics::PhysicsWorld;
use sf_coords::WorldTransform;
use sf_records::RecordId;
use sf_physics_bevy::sf_physics::{BodyId, GrabMode};
use sf_ai_bevy::AiErrandSettings;
use sf_character::Readiness;
use sf_character_bevy::{CharacterReadiness, HeldProps};
use sf_interaction_bevy::sf_interaction::object_use::{Hands, PropMotion};
use sf_interaction_bevy::sf_interaction::performer::{Ask, Channels};
use sf_interaction_bevy::CARRY_USE;
use sf_controller_bevy::Mover;
use sf_physics_bevy::sf_physics::HolderLimits;
use sf_physics_bevy::{CarryInput, HeldAttach, Holder, ItemBase, ItemPivot, Physics, PhysicsStreaming, TickView};

use crate::footing::{stands_free, swept};
use crate::held_host::{HeldHost, HeldPresent, PendingPlace, Releasing, RestArms, carry_use, carrying_side, class_prop, grip_point, held_prop, reach_of, start_use};
use crate::performer::{Part, WalkerBody, displace};
use crate::walkers::Walker;

/// Gap left under a placed prop, m.
// tunables: const (contact skin: the placed body starts clear of the surface, not inside it)
const PLACE_SKIN_M: f32 = 0.005;

/// A walker picks up `prop` (an item pivot entity) for its carry use (module docs).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoldProp {
    pub holder: Entity,
    pub prop: Entity,
}

/// A walker puts down what it holds: where it is, or on `at` (module docs, "Ends").
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct LetGo {
    pub holder: Entity,
    /// Where the prop's bottom goes (its rotation: the prop's upright facing); `None`: where it is.
    pub at: Option<WorldTransform>,
}

/// Hand what `giver` holds to `receiver` (IN45; a plan's `Give`, AI31): one holder at a time.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct GiveProp {
    pub giver: Entity,
    pub receiver: Entity,
}

/// Run `use_id` on what `holder` holds, in place of its running held use (module docs, "A sequence of uses").
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct UseHeld {
    pub holder: Entity,
    pub use_id: RecordId,
}

/// The held use the link starts next instead of the class's carry use (module docs, "A sequence of uses"), with
/// a put-down's destination (world, the body's pose at rest).
#[derive(Component, Clone, Debug, PartialEq)]
pub struct PendingHeldUse(pub RecordId, pub Option<WorldTransform>);

/// Where the walker's carrier took the held body from (its pose at the grab): a put-down asked with no spot sets
/// it back there (module docs, "Ends").
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct TakenFrom(pub WorldTransform);

/// A hand-over waiting a frame for the receiver's new carrier (module docs, "Give").
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct PendingGive {
    receiver: Entity,
}

/// The link let go of an asked hold at once (module docs, "Refused"): the prop it was asked for.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoldRefused {
    pub prop: Entity,
}

/// A walker aligning onto a held use's stand pose before the use starts (module docs, "Stand pose"): its feet
/// (world, as `lead_in`'s align takes them) and yaw; [`align_uses`] moves it there and marks it `done`, and the link
/// then starts the use from where it stands (one align per use: a stand pose recomputed from the new feet turns
/// with the approach, and for a target almost under the shoulder it circles it, never "there"). A use asked while
/// another runs is checked before that one is stopped: one that needs no move gets a `done` align where the walker
/// stands, so the check holds when it starts. Removed when the use starts or the link ends.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct UseAlign {
    pub to: bevy_math::Vec3,
    pub yaw: f32,
    pub done: bool,
}

/// Why a walker's last held use did not reach (module docs, "Stand pose"): its grip or destination is out of the
/// body's reach from any stand pose it could align onto, and what the link did instead (the reason says). Removed
/// with the link and by the next ask.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct ReachRefused {
    pub use_id: RecordId,
    pub reason: String,
}

/// What a held use's stand pose asks of the walker ([`stand`]).
#[derive(Debug, PartialEq)]
pub enum Stand {
    There,
    Align(UseAlign),
    Out(String),
}

/// The walker's stand pose for reaching `target` (world, as `lead_in`'s align takes it) with `reach` (module docs,
/// "Stand pose"): the pose `use_run::stand_for` gives, as far toward it as the body's capsule sweeps clear in a
/// straight move above its step (the static world, terrain and props; `exclude`: the prop itself), then the grip
/// must lie within the reach (the stand share of the arm plus the trunk's give) and the move within
/// `interact.use.stand_max_m`.
/// `at`, `yaw_now`, `m`: the body's feet, yaw and capsule (a mover's `loco.position`, `loco.motion.yaw`, `params`).
#[allow(clippy::too_many_arguments)] // the body, its reach, the target and the limits
#[must_use]
pub fn stand(w: &PhysicsWorld, at: sf_coords::WorldPos, yaw_now: f32, m: &MoverParams, reach: &ReachBody, target: bevy_math::Vec3, exclude: BodyId, p: &InteractParams) -> Stand {
    let feet = at.to_f64().as_vec3();
    let (want, yaw) = stand_for(target, feet, reach, p.use_stand_share);
    let to = swept(w, at, want, m, Some(exclude));
    let (gap, most) = (reach.shoulder_at(to, yaw).distance(target), reach.reach(p.use_stand_share));
    if gap > most + 1e-3 {
        return Stand::Out(format!(
            "the grip is {gap:.2} m from the shoulder at the nearest free stand pose (feet moved {:.2} m); this body reaches {most:.2} m (shoulder {:.2} m up, {:.2} m aside, {:.2} m ahead; arm {:.2} m)",
            (to - feet).length(),
            reach.shoulder.y,
            reach.shoulder.x,
            reach.shoulder.z,
            reach.arm
        ));
    }
    let travel = (to - feet).length();
    if travel > p.use_stand_max_m {
        return Stand::Out(format!("the stand pose is {travel:.2} m away; a body aligns {:.2} m at most", p.use_stand_max_m));
    }
    let turn = (yaw - yaw_now + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    if travel <= p.use_stand_within_m && turn.abs() <= p.use_stand_turn_deg.to_radians() {
        Stand::There
    } else {
        Stand::Align(UseAlign { to, yaw, done: false })
    }
}

/// A use whose clip does the reach: the clip decides where the body stands (module docs, "Stand pose").
pub(crate) struct ClipReach {
    /// The clip's hand bone at its grasp, in the body's frame, m ([`RestArms::grasp`], scaled).
    hand: Frame,
    /// The prop may be set down turned any way (a spot, not the place it was taken from).
    free_yaw: bool,
}

impl ClipReach {
    /// `u`'s clip on the body drawn by `a` (`scale`: the body's).
    pub(crate) fn of(rest: &mut RestArms, a: &sf_anim_bevy::Animator, table: &ObjectUseTable, u: &ObjectUse, right_handed: bool, scale: bevy_math::Vec3, free_yaw: bool) -> Option<Self> {
        let hands = table.frames.get(crate::held_host::HUMANOID_FAMILY)?;
        let hand = rest.grasp(a, hands, u, carrying_side(u, right_handed))?;
        Some(Self { hand: Frame { translation: hand.translation * scale, rotation: hand.rotation }, free_yaw })
    }

    /// The hand bone on `u`'s grip of `body` at `at`, for a holder facing `yaw`, and the turn about +Y the prop gets (a
    /// prop set down any way: the one that leaves the wrist as the clip has it).
    #[allow(clippy::too_many_arguments)] // the prop, its use and the facing
    fn goal(&self, w: &PhysicsWorld, body: BodyId, at: &WorldTransform, table: &ObjectUseTable, u: &ObjectUse, side: usize, yaw: f32) -> Option<(Frame, f32)> {
        use bevy_math::{Quat, Vec3};
        let (min, max) = w.local_bounds(body)?;
        let bounds = sf_interaction_bevy::sf_interaction::object_use::Bounds { min, max };
        let palm = &table.frames.get(crate::held_host::HUMANOID_FAMILY)?.palm[side];
        let grip = crate::held_host::grip_of(u, side)?;
        let hand = Quat::from_rotation_y(yaw) * self.hand.rotation;
        let toward = at.rotation.inverse() * (hand * palm.rotation * Vec3::NEG_Z);
        let prop = Frame { translation: at.pos.to_f64().as_vec3(), rotation: at.rotation };
        let on = hand_on_grip(&prop, &faced_grip(grip, table.class(&u.class)?, &bounds, toward), palm);
        if !self.free_yaw {
            return Some((on, 0.0));
        }
        let by = yaw_about_up(hand * on.rotation.inverse());
        let turn = Quat::from_rotation_y(by);
        Some((Frame { translation: prop.translation + turn * (on.translation - prop.translation), rotation: (turn * on.rotation).normalize() }, by))
    }

    /// The best place to stand, from `mover`'s feet: free, the grip within the arm's reach `r`, and (`walks`: the mover
    /// still has to walk there) else within a straight, free move. `None`: none, or the prop is far above or below
    /// where the clip reaches.
    #[allow(clippy::too_many_arguments)] // the body, the use, the walker and the limits
    fn stand(&self, w: &PhysicsWorld, body: BodyId, at: &WorldTransform, table: &ObjectUseTable, u: &ObjectUse, side: usize, mover: &Mover, r: &ReachBody, p: &InteractParams, walks: bool) -> Option<(bevy_math::Vec3, f32)> {
        let from = mover.loco.position.to_f64().as_vec3();
        let first = self.goal(w, body, at, table, u, side, 0.0)?.0;
        if (first.translation.y - from.y - self.hand.translation.y).abs() > r.trunk {
            return None;
        }
        let goal = |yaw| self.goal(w, body, at, table, u, side, yaw).map_or(first, |g| g.0);
        stand_poses(&self.hand, from, p.use_stand_back_m, goal)
            .into_iter()
            .find(|s| {
                r.shoulder_at(s.feet, s.yaw).distance(goal(s.yaw).translation) <= r.reach(p.use_stand_share)
                    && (walks || (s.feet - from).length() <= p.use_stand_max_m)
                    && stands_free(w, s.feet, &mover.params, Some(body))
                    && (walks || swept(w, mover.loco.position, s.feet, &mover.params, Some(body)).distance(s.feet) <= p.use_stand_within_m)
            })
            .map(|s| (s.feet, s.yaw))
    }
}

/// `FixedUpdate`, after the walkers' drives and before the movers step: a walker whose put-down clip plays on stands
/// until the hand is back (`held_host`, "Follow-through"); a reaction that owns the body cuts the clip instead.
#[allow(clippy::type_complexity)]
pub(crate) fn follow_through(
    mut walkers: Query<
        (&mut HeldHost, &Mover, &mut sf_controller_bevy::MoveIntent, &WalkerBody, Has<ActiveUse>),
        With<Walker>,
    >,
) {
    for (mut host, mover, mut intent, body, active) in &mut walkers {
        if !host.following() {
            continue;
        }
        if !body.aborts(Part::Hands) {
            intent.0 = sf_controller::LocomotionIntent { desired_facing: Some(mover.loco.motion.yaw), ..sf_controller::LocomotionIntent::IDLE };
        } else if !active {
            host.cut_follow_through();
        }
    }
}

/// What a walker may be at with an object ([`turn_at_once`]).
type AtObject = (
    Option<&'static crate::slot_use::WalkerSlotUse>,
    Option<&'static Holder>,
    (Has<crate::activity::WalkerActivity>, Has<crate::errand::WalkerErrand>),
    (Has<ActiveUse>, Has<UseAlign>, Has<PendingHold>, Has<PendingHeldUse>),
);

/// `FixedUpdate`, after the walkers' drives and before the movers step: a walker at an object (an activity, an errand, a seat
/// or a prop) turns with its mover, never by a turn clip, which takes longer than the mover: its hands or its seat would start
/// from a body still turned away (the round the owner approved 2026-12-07 has no turn clips).
#[allow(clippy::type_complexity)] // system parameters
pub(crate) fn turn_at_once(mut walkers: Query<(&mut Mover, AtObject), Without<sf_controller_bevy::Dormant>>) {
    use sf_ai::slot_use::SlotPhase;
    for (mut mover, (slot, holder, (activity, errand), (used, aligned, hold, next))) in &mut walkers {
        let in_slot = slot.is_some_and(|u| !matches!(u.phase(), SlotPhase::Done | SlotPhase::Seeking { .. }));
        let at_once = in_slot || holder.is_some_and(|h| h.carrier.held().is_some()) || activity || errand || used || aligned || hold || next;
        if mover.turns_at_once != at_once {
            mover.turns_at_once = at_once;
        }
    }
}

/// `FixedUpdate`, before the movers step: each [`UseAlign`] walker moves onto its stand pose (a straight move at
/// `interact.use.align_mps` and `interact.use.align_turn_dps`, `lead_in`'s align), then the link starts its use.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn align_uses(time: Res<Time>, settings: Res<InteractionSettings>, mut bodies: Query<(&mut Mover, &mut UseAlign)>) {
    let p = &settings.0;
    for (mut mover, mut a) in &mut bodies {
        if !a.done && crate::lead_in::align(&mut mover.loco, a.to, a.yaw, p.use_align_mps, p.use_align_turn_dps.to_radians(), time.delta_secs()) {
            a.done = true;
        }
    }
}

/// A body of local bounds minimum `min` set upright on `at` (its bottom `PLACE_SKIN_M` above the spot), turned to
/// the yaw of `rotation` (the yaw it is carried with: the hand sets it down with no wrist turn).
#[must_use]
pub fn upright_on(at: sf_coords::WorldPos, rotation: bevy_math::Quat, min: bevy_math::Vec3) -> WorldTransform {
    let r = bevy_math::Quat::from_rotation_y(Mover::yaw_of(rotation));
    let low = (r * min).y;
    WorldTransform { pos: at.offset(bevy_math::Vec3::new(0.0, PLACE_SKIN_M - low, 0.0)), rotation: r, scale: bevy_math::Vec3::ONE }
}

/// The destination of `body` let go on `spot` (module docs, "Ends"): upright on it at the yaw it is carried with.
#[must_use]
pub fn destination(w: &PhysicsWorld, body: BodyId, spot: &WorldTransform) -> Option<WorldTransform> {
    Some(upright_on(spot.pos, w.pose(body)?.rotation, w.local_bounds(body)?.0))
}

/// How far below a held prop a put-down with no spot looks for the surface it sets the prop on, m.
// tunables: const (search bound, not a feel value: any floor under a held hand lies within it)
const SURFACE_SEARCH_M: f32 = 4.0;

/// Where a put-down with no spot and no [`TakenFrom`] (a prop received through a hand-over) sets `body`: upright on
/// the first surface below it (module docs, "Ends"); `None`: nothing below within the search bound.
fn surface_below(w: &PhysicsWorld, body: BodyId) -> Option<WorldTransform> {
    let pose = w.pose(body)?;
    let (_, hit) = w.probe(GROUND_LAYERS).excluding(body).cast(&ProbeQuery::ray(pose.pos, bevy_math::Vec3::NEG_Y, SURFACE_SEARCH_M))?;
    Some(upright_on(hit.point, pose.rotation, w.local_bounds(body)?.0))
}

/// A point of `body`'s local frame (`local`) with the body at pose `at` (world, as `lead_in`'s align takes it).
fn at_pose(at: &WorldTransform, local: bevy_math::Vec3) -> bevy_math::Vec3 {
    at.pos.offset(at.rotation * local).to_f64().as_vec3()
}

/// A walker as a stand check reads it: its mover, its skeleton's rest-pose arms (`None`: no animator) and whether it
/// is right-handed.
pub(crate) type Reacher<'a> = (&'a Mover, Option<crate::held_host::Arms>, bool);

/// Why a body with no skeleton refuses every reach (module docs, "Stand pose").
const NO_SKELETON: &str = "this body has no skeleton with that hand's arm (no animator, or no hand IK in its graph)";

/// The hand that carries held use `used`'s prop (`right_handed`: the holder's dominant hand; [`carrying_side`]) and
/// the point it grips `body` at pose `at` (world, as `lead_in`'s align takes it; [`grip_point`]): the one target both
/// the errand's approach ([`stand_feet`]) and the link's stand check aim at.
fn use_target(world: &PhysicsWorld, body: BodyId, at: &WorldTransform, table: &ObjectUseTable, used: &ObjectUse, right_handed: bool) -> Option<(usize, bevy_math::Vec3)> {
    let (min, max) = world.local_bounds(body)?;
    let side = carrying_side(used, right_handed);
    Some((side, at_pose(at, grip_point(table, used, side, &sf_interaction_bevy::sf_interaction::object_use::Bounds { min, max }))))
}

/// The stand check of held use `u` on `body` at pose `at` (a resting prop, a put-down's destination; module docs,
/// "Stand pose"): the grip the use's carrying hand (`right_handed`: the holder's dominant hand) takes there, reached
/// with that arm of the skeleton's rest pose (`arms`, [`RestArms`]) scaled by the mover's body: [`stand`]. A body
/// with no such arm is out of reach. Also whether a plain hold is in range (an errand standing `errand_reach` off the
/// stand pose reaches it).
#[allow(clippy::too_many_arguments)] // the body, the use, the walker and the limits
fn reach_check(
    world: &PhysicsWorld,
    body: BodyId,
    at: &WorldTransform,
    table: &ObjectUseTable,
    used: &ObjectUse,
    (mover, arms, right_handed): Reacher,
    params: &InteractParams,
    errand_reach: f32,
    clip: Option<ClipReach>,
) -> Option<(Stand, bool)> {
    let (side, target) = use_target(world, body, at, table, used, right_handed)?;
    let Some(r) = arms.and_then(|a| a[side]).map(|arm| reach_of(arm, mover.body_scale, params.use_trunk_reach_m)) else {
        return Some((Stand::Out(NO_SKELETON.to_owned()), false));
    };
    let in_range = (target - mover.loco.position.to_f64().as_vec3()).with_y(0.0).length() <= errand_reach + r.reach(params.use_stand_share);
    if let Some((to, yaw)) = clip.and_then(|c| c.stand(world, body, at, table, used, side, mover, &r, params, false)) {
        let turn = crate::lead_in::wrap(yaw - mover.loco.motion.yaw).abs();
        let there = (to - mover.loco.position.to_f64().as_vec3()).length() <= params.use_stand_within_m && turn <= params.use_stand_turn_deg.to_radians();
        return Some((if there { Stand::There } else { Stand::Align(UseAlign { to, yaw, done: false }) }, in_range));
    }
    Some((stand(world, mover.loco.position, mover.loco.motion.yaw, &mover.params, &r, target, body, params), in_range))
}

/// Whether `id` is its class's put-down (module docs, "Ends").
fn is_put_down(table: &ObjectUseTable, id: &RecordId) -> bool {
    table.get(id).and_then(|u| table.use_of(&u.class, PUT_DOWN_USE)).is_some_and(|u| &u.id == id)
}

/// A put-down's destination (module docs, "Ends"): the asker's spot, else where the prop was taken from, else (a prop
/// received through a hand-over) the surface below it.
fn put_down_place(w: &PhysicsWorld, body: BodyId, pending: Option<&PendingHeldUse>, taken: Option<&TakenFrom>) -> Option<WorldTransform> {
    pending.and_then(|p| p.1).or(taken.map(|t| t.0)).or_else(|| surface_below(w, body))
}

/// Whether a put-down's prop may be turned any way on its destination: a spot, or the surface below; never the place it
/// was taken from ([`put_down_place`]).
fn set_any_way(pending: Option<&PendingHeldUse>, taken: Option<&TakenFrom>) -> bool {
    pending.is_some_and(|p| p.1.is_some()) || taken.is_none()
}

/// The feet (and the yaw there) a walker walks to before held use `used` reaches `body` at pose `at` (a resting prop, a put-down's
/// destination; module docs, "Stand pose"): `use_run::stand_for` toward the grip of the use's carrying hand, with that
/// arm of the skeleton's rest pose ([`use_target`], the link's own target), swept clear as the link's [`stand`]
/// sweeps it ([`swept`], from at most `interact.use.stand_max_m` back along the approach: the stretch the link sweeps
/// once the walker is in reach, never a wall far behind), so the walker arrives where the link's check accepts it,
/// when the grip lies within its reach from there. `None` (no animator, no such arm, or a target out of reach from any
/// stand pose, as a floor-level prop with no crouch, BG-247): walk to the target itself, as before the reach.
#[must_use]
#[allow(clippy::too_many_arguments)] // the prop, its use, the walker and the limits
pub(crate) fn stand_feet(w: &PhysicsWorld, body: BodyId, at: &WorldTransform, table: &ObjectUseTable, used: &ObjectUse, (mover, arms, right_handed): Reacher, p: &InteractParams, clip: Option<ClipReach>) -> Option<(bevy_math::Vec3, f32)> {
    let (side, target) = use_target(w, body, at, table, used, right_handed)?;
    let r = reach_of(arms?[side]?, mover.body_scale, p.use_trunk_reach_m);
    if let Some(stand) = clip.and_then(|c| c.stand(w, body, at, table, used, side, mover, &r, p, true)) {
        return Some(stand);
    }
    let now = mover.loco.position.to_f64().as_vec3();
    let (want, yaw) = stand_for(target, now, &r, p.use_stand_share);
    let back = (want - now).with_y(0.0);
    let from = want.with_y(now.y) - back.normalize_or_zero() * back.length().min(p.use_stand_max_m);
    let feet = swept(w, sf_coords::WorldPos::ORIGIN.offset(from), want, &mover.params, Some(body));
    (r.shoulder_at(feet, yaw).distance(target) <= r.reach(p.use_stand_share) + 1e-3).then_some((feet, yaw))
}

/// Where the walker `mover`, drawn by `animator`, walks to run `used` on `body` at pose `at`: the use's clip, else the
/// body's own arm, decides ([`stand_feet`]). `any_way`: the prop may be set down turned.
#[must_use]
#[allow(clippy::too_many_arguments)] // the prop, its use, the walker and the limits
pub fn walk_stand(w: &PhysicsWorld, body: BodyId, at: &WorldTransform, table: &ObjectUseTable, used: &ObjectUse, (mover, animator, right_handed): (&Mover, &sf_anim_bevy::Animator, bool), rest: &mut RestArms, p: &InteractParams, any_way: bool) -> Option<(bevy_math::Vec3, f32)> {
    let arms = rest.of(animator);
    let clip = ClipReach::of(rest, animator, table, used, right_handed, mover.body_scale, any_way);
    stand_feet(w, body, at, table, used, (mover, Some(arms), right_handed), p, clip)
}

/// The use `name` of `class` when the body drawn by `animator` has a clip for it (the one pick-up and put-down
/// paths: without the clip the prop is taken or set with no reach).
pub(crate) fn playable(uses: &ObjectUseTable, class: &RecordId, name: &str, animator: &sf_anim_bevy::Animator) -> Option<RecordId> {
    let u = uses.use_of(class, name)?;
    crate::held_host::use_clip(animator, &u.clips.0)?;
    Some(u.id.clone())
}

/// A hold waiting for the walker's carrier (its first view is recorded the frame it is inserted), for a
/// furniture piece to come loose (`loosening`: asked), or for the carrier's answer to the grab (`grabbing`).
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct PendingHold {
    prop: Entity,
    loosening: bool,
    grabbing: bool,
}

/// A walker's eye, as its carrier sees (`sf_physics_bevy::carry`: looking along -Z): its mover's tick position at
/// the sight's eye height, along its facing (module docs, "Ask").
#[must_use]
pub fn walker_view(mover: &Mover) -> WorldTransform {
    let pose = mover.poses().1;
    WorldTransform {
        pos: pose.position.offset(bevy_math::Vec3::Y * (crate::sight::EYE_RATIO * mover.params.height)),
        rotation: pose.rotation * bevy_math::Quat::from_rotation_y(std::f32::consts::PI),
        scale: bevy_math::Vec3::ONE,
    }
}

/// A new walker carrier with its first view (module docs, "Ask"); what it takes keeps its home
/// (`sf_interaction_bevy::home`).
fn walker_holder(mover: Option<&Mover>) -> (Holder, TickView, KeepsHome) {
    (Holder::new(walker_limits()), TickView(mover.map(walker_view)), KeepsHome)
}

/// Every fixed tick, after the movers: each walker carrier's eye, for the next step's hands (module docs, "Ask").
pub(crate) fn walker_tick_view(mut walkers: Query<(&Mover, &mut TickView), With<Walker>>) {
    for (mover, mut view) in &mut walkers {
        view.0 = Some(walker_view(mover));
    }
}

/// What a hold needs of furniture (module docs, "Furniture").
#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct HoldFurniture<'w, 's> {
    registry: Option<Res<'w, Furniture>>,
    pivots: Query<'w, 's, &'static FurniturePivot>,
    loosen: MessageWriter<'w, LoosenFurniture>,
    refused: MessageReader<'w, 's, FurnitureRefused>,
}

/// Where a pending hold on a furniture piece is.
enum PieceHold {
    Grab(BodyId),
    Wait,
    Refused,
}

impl HoldFurniture<'_, '_> {
    /// The pending hold `p` on a piece (`None`: the prop is no furniture pivot); asks the loosen once.
    fn step(&mut self, p: &mut PendingHold, refused: &[sf_world::PlacementId]) -> Option<PieceHold> {
        let pivot = self.pivots.get(p.prop).ok()?;
        let Some(piece) = self.registry.as_deref().and_then(|f| f.get(pivot.id)) else { return Some(PieceHold::Refused) };
        Some(match piece.state {
            PieceState::Loose { body, .. } => PieceHold::Grab(body),
            _ if refused.contains(&pivot.id) => PieceHold::Refused,
            PieceState::Resident | PieceState::Rested { .. } => {
                if !p.loosening {
                    p.loosening = true;
                    self.loosen.write(LoosenFurniture { placement: pivot.id });
                }
                PieceHold::Wait
            }
            // A use moves it (the pull-out).
            PieceState::Promoted { .. } | PieceState::Moving { .. } => PieceHold::Refused,
        })
    }
}

/// [`UseHeld`] in: the use waits as a [`PendingHeldUse`]; the link stops a running held use for it once the walker
/// stands where it reaches (module docs, "A sequence of uses").
pub(crate) fn use_held(mut commands: Commands, mut asks: MessageReader<UseHeld>, walkers: Query<(), With<Walker>>) {
    for ask in asks.read() {
        if !walkers.contains(ask.holder) {
            warn!("npc use: {:?} is not a walker", ask.holder);
            continue;
        }
        commands.entity(ask.holder).remove::<ReachRefused>().insert(PendingHeldUse(ask.use_id.clone(), None));
    }
}

/// A walker as an ask reads it: its carrier, a hold already waiting, its mover (the carrier's first view).
type AskedWalker<'a> = (Option<&'a Holder>, Has<PendingHold>, Option<&'a Mover>);

/// What a let-go needs of the walker: what it holds, its drawn body (a put-down's clip).
type LettingWalker<'a> = (Option<&'a HeldProp>, Option<&'a Mover>);

/// A let-go's view: the walkers, their animators (a put-down's clip), the object uses.
type Letting<'w, 's> = (
    Query<'w, 's, LettingWalker<'static>, With<Walker>>,
    Query<'w, 's, &'static sf_anim_bevy::Animator>,
    Option<Res<'w, ObjectUseData>>,
);

/// Asks in: a carrier for the walker, then the grab of the item's body (module docs, "Ask").
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn hold(
    mut commands: Commands,
    mut asks: MessageReader<HoldProp>,
    mut lets: MessageReader<LetGo>,
    walkers: Query<AskedWalker, With<Walker>>,
    letting: Letting,
    mut pending: Query<(Entity, &mut PendingHold, &Holder)>,
    pivots: Query<&ItemPivot>,
    mut furniture: HoldFurniture,
    physics: Option<Res<Physics>>,
    streaming: Option<Res<PhysicsStreaming>>,
    homes: Homes,
    mut carry: MessageWriter<CarryInput>,
) {
    let refused: Vec<sf_world::PlacementId> = furniture.refused.read().map(|r| r.placement).collect();
    for (e, mut p, holder) in &mut pending {
        if holder.carrier.held().is_some() {
            commands.entity(e).remove::<PendingHold>();
            continue;
        }
        if p.grabbing {
            // The carrier answered the grab (`PhysicsSystems::Carry`, last frame) and holds nothing.
            warn!("npc hold: {e:?}'s carrier did not grab {:?} (no view, no body, or too heavy: see the `carry:` line)", p.prop);
            commands.entity(e).remove::<(PendingHold, TakenFrom)>().insert(HoldRefused { prop: p.prop });
            continue;
        }
        let piece = furniture.step(&mut p, &refused);
        if matches!(piece, Some(PieceHold::Wait)) {
            continue;
        }
        let ws = physics.as_deref().and_then(|ph| ph.worlds.active());
        let body = match piece {
            Some(PieceHold::Grab(body)) => Some(body),
            Some(_) => None,
            None => pivots.get(p.prop).ok().zip(ws).zip(streaming.as_deref()).and_then(|((pivot, ws), s)| s.body(ws, pivot.id)),
        };
        if let Some(body) = body {
            carry.write(CarryInput::GrabBody { holder: e, body });
            p.grabbing = true;
            if let Ok(item) = pivots.get(p.prop) {
                homes.keep(&item.worldspace, item.id);
            }
            if let Some(pose) = physics.as_deref().and_then(|ph| ph.worlds.active_world()).and_then(|w| w.pose(body)) {
                commands.entity(e).insert(TakenFrom(pose));
            }
        } else {
            warn!("npc hold: {:?} is no item with a body in the active world, nor a piece that comes loose", p.prop);
            commands.entity(e).remove::<PendingHold>().insert(HoldRefused { prop: p.prop });
        }
    }
    for ask in asks.read() {
        let Ok((holder, waiting, mover)) = walkers.get(ask.holder) else {
            warn!("npc hold: {:?} is not a walker", ask.holder);
            continue;
        };
        if holder.is_some_and(|h| h.carrier.held().is_some()) || waiting {
            warn!("npc hold: {:?} already holds something (one at a time)", ask.holder);
            continue;
        }
        let mut c = commands.entity(ask.holder);
        c.remove::<(HoldRefused, ReachRefused)>();
        if holder.is_none() {
            c.insert(walker_holder(mover));
        }
        c.insert(PendingHold { prop: ask.prop, loosening: false, grabbing: false });
    }
    let (letting, animators, uses) = letting;
    for l in lets.read() {
        let held = walkers.get(l.holder).ok().and_then(|(h, ..)| h).and_then(|h| h.carrier.held());
        let world = physics.as_deref().and_then(|ph| ph.worlds.active_world());
        let dest = l.at.zip(held).zip(world).and_then(|((at, body), w)| Some((body, destination(w, body, &at)?)));
        let Some((body, dest)) = dest else {
            carry.write(CarryInput::Drop(l.holder));
            continue;
        };
        // The one put-down path: the class's `put_down` use when the body can play it, else set there at once.
        // The link stops the running carry once the walker stands where it reaches the destination.
        let put_down = letting.get(l.holder).ok().and_then(|(prop, mover)| {
            playable(uses.as_deref()?.table(), prop?.class.as_ref()?, PUT_DOWN_USE, animators.get(mover?.animator?).ok()?)
        });
        if let Some(id) = put_down {
            commands.entity(l.holder).insert(PendingHeldUse(id, Some(dest)));
        } else {
            carry.write(CarryInput::Release { holder: l.holder, velocity: bevy_math::Vec3::ZERO });
            commands.entity(l.holder).insert(PendingPlace { body, at: dest });
        }
    }
}

/// Whether a holder with `limits` carries a body of `mass` kg in its hands (not a drag): who may take a hand-over.
#[must_use]
pub fn can_carry(limits: &HolderLimits, mass: f32) -> bool {
    limits.mode_for(mass) == Some(GrabMode::Carry)
}

/// The limits of a walker's carrier (the pack's default Strength until NPC attributes reach physics).
#[must_use]
pub fn walker_limits() -> HolderLimits {
    mw_physics::holder_limits(mw_physics::DEFAULT_STRENGTH)
}

/// The hand-over: release and grab in one frame (module docs, "Give").
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn give(
    mut commands: Commands,
    mut asks: MessageReader<GiveProp>,
    pending: Query<(Entity, &PendingGive)>,
    holders: Query<&Holder>,
    walkers: Query<(), With<Walker>>,
    feet: Query<&Mover>,
    (physics, settings): (Option<Res<Physics>>, Option<Res<AiErrandSettings>>),
    mut carry: MessageWriter<CarryInput>,
) {
    let reach = settings.map_or_else(|| AiErrandSettings::default().reach_m, |s| s.reach_m);
    let mut todo: Vec<GiveProp> = Vec::new();
    for (giver, p) in &pending {
        commands.entity(giver).remove::<PendingGive>();
        todo.push(GiveProp { giver, receiver: p.receiver });
    }
    todo.extend(asks.read().copied());
    for ask in todo {
        let Some(body) = holders.get(ask.giver).ok().and_then(|h| h.carrier.held()) else {
            warn!("give: {:?} holds nothing to give", ask.giver);
            continue;
        };
        let apart = feet.get(ask.giver).ok().zip(feet.get(ask.receiver).ok()).map(|(a, b)| a.loco.position.delta_f32(b.loco.position).with_y(0.0).length());
        if apart.is_none_or(|d| d > reach) {
            warn!("give: {:?} and {:?} are not within reach ({apart:?} m)", ask.giver, ask.receiver);
            continue;
        }
        let mass = physics.as_deref().and_then(|ph| ph.worlds.active_world()).and_then(|w| w.mode_mass(body));
        match holders.get(ask.receiver) {
            Ok(h) if h.carrier.held().is_some() => warn!("give: {:?} already holds something (one at a time)", ask.receiver),
            Ok(h) if mass.is_none_or(|m| !can_carry(&h.carrier.limits, m)) => {
                warn!("give: {:?} can't carry {body:?} ({mass:?} kg)", ask.receiver);
            }
            Ok(_) => {
                carry.write(CarryInput::Release { holder: ask.giver, velocity: bevy_math::Vec3::ZERO });
                carry.write(CarryInput::GrabBody { holder: ask.receiver, body });
            }
            Err(_) if walkers.contains(ask.receiver) => {
                commands.entity(ask.receiver).insert(walker_holder(feet.get(ask.receiver).ok()));
                commands.entity(ask.giver).insert(PendingGive { receiver: ask.receiver });
            }
            Err(_) => warn!("give: {:?} can't hold anything", ask.receiver),
        }
    }
}

/// After the release (`PhysicsSystems::Carry`): the let-go's body set exactly on its destination, at rest, then
/// left to the solver (module docs, "Ends").
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn place_released(
    mut commands: Commands,
    mut physics: Option<ResMut<Physics>>,
    placing: Query<(Entity, &PendingPlace, &Holder)>,
) {
    for (e, p, holder) in &placing {
        if holder.carrier.held() == Some(p.body) {
            continue;
        }
        commands.entity(e).remove::<PendingPlace>();
        let Some(w) = physics.as_deref_mut().and_then(|ph| ph.worlds.active_world_mut()) else { continue };
        w.set_pose(p.body, p.at);
        w.set_velocity(p.body, bevy_math::Vec3::ZERO, bevy_math::Vec3::ZERO);
        w.wake(p.body);
    }
}

type LinkBody<'a> = (
    Entity,
    &'a Holder,
    Option<&'a HeldProp>,
    Option<&'a HeldPresent>,
    (Has<ActiveUse>, Option<&'a ObjectUser>, Has<Releasing>),
    Option<&'a PendingHeldUse>,
    Option<&'a TakenFrom>,
    (Option<&'a Mover>, Option<&'a UseAlign>, Has<ReachRefused>),
    (Option<&'a crate::held_host::StandIn>, Has<crate::stand_in::InPlace>),
);

/// What the link reads to reach: the interaction settings, the walkers' animators (their clips; their arms in the
/// skeleton's rest pose, cached per asset) and the errands' reach (`ai.errand.reach_m`: how far off its stand pose a
/// plain hold still takes a prop with no reach).
type LinkReach<'w, 's> = (
    Res<'w, InteractionSettings>,
    Query<'w, 's, &'static sf_anim_bevy::Animator>,
    Option<Res<'w, AiErrandSettings>>,
    Local<'s, RestArms>,
);

/// Grab → link and use; let-go → the link goes (module docs, "Link").
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::too_many_lines)] // system parameters; one pass per walker
pub(crate) fn link(
    mut commands: Commands,
    defs: Option<Res<InteractionData>>,
    uses: Res<ObjectUseData>,
    reach: LinkReach,
    physics: Option<Res<Physics>>,
    streaming: Option<Res<PhysicsStreaming>>,
    bodies: Query<LinkBody, With<Walker>>,
    items: Query<(Entity, &ItemPivot, Option<&ItemBase>)>,
    pieces: (Query<(Entity, &FurniturePivot)>, Option<Res<Furniture>>),
    mut starts: MessageWriter<StartUse>,
    mut stops: MessageWriter<StopUse>,
    mut carry: MessageWriter<CarryInput>,
) {
    let Some(physics) = physics else { return };
    let table = uses.table();
    let (settings, animators, errands, mut rest) = reach;
    let p = &settings.0;
    let errand_reach = errands.map_or_else(|| AiErrandSettings::default().reach_m, |s| s.reach_m);
    for (e, holder, held, present, (in_use, user, releasing), pending, taken, (mover, align, refused), (stand_in, in_place)) in &bodies {
        let first = held.is_none();
        // A stand-in in a base: the body stays where it is (no stand pose, no align; its reach was decided by the asker).
        let (aligning, aligned) = (align.is_some_and(|a| !a.done), align.is_some_and(|a| a.done));
        let animator = mover.and_then(|m| animators.get(m.animator?).ok());
        // The body's reach is tick state: its mover and its skeleton's rest pose, never the drawn pose.
        let reacher = mover.map(|m| (m, animator.map(|a| rest.of(a)), user.is_none_or(|u| u.right_handed)));
        match (holder.carrier.held(), held) {
            (None, _) if held.is_none() && present.is_none() => {
                // No link and nothing held (the prop went while the walker aligned for its pick-up): its stand pose
                // and last refusal go too (module docs, "Stand pose").
                if align.is_some() || refused {
                    commands.entity(e).remove::<(UseAlign, ReachRefused)>().insert(HeldAttach(None));
                }
            }
            (None, _) => {
                if present.is_some_and(|p| p.use_started) || in_use {
                    stops.write(StopUse { holder: e });
                }
                // Every end of the link (a let-go, a use's own end or interrupt, a hand-over, the prop gone) takes the
                // stand pose and the last refusal with it.
                commands
                    .entity(e)
                    .remove::<(HeldProp, HeldPresent, Releasing, PendingHeldUse, TakenFrom, UseAlign, ReachRefused)>()
                    .insert(HeldAttach(None));
            }
            (Some(body), Some(h)) if in_use && !releasing && !aligning && pending.is_some() => {
                // A held use asked while another runs (module docs, "A sequence of uses"): the running one (the carry)
                // keeps the prop in the hand while the walker aligns onto the put-down's stand pose, and is stopped only
                // where the walker reaches (or at once for a use that reaches for nothing; a refusal is the start's).
                let Some(w) = physics.worlds.active_world() else { continue };
                let next = pending.map(|p| &p.0).filter(|id| is_put_down(table, id)).and_then(|id| table.get(id)).filter(|u| h.class.as_ref() == Some(&u.class));
                let check = next.zip(reacher).filter(|_| !in_place).and_then(|(u, r)| {
                    let at = put_down_place(w, body, pending, taken)?;
                    let clip = animator.and_then(|a| ClipReach::of(&mut rest, a, table, u, r.2, r.0.body_scale, set_any_way(pending, taken)));
                    reach_check(w, body, &at, table, u, r, p, errand_reach, clip)
                });
                match check {
                    Some((Stand::Align(a), _)) if !aligned => {
                        commands.entity(e).insert(a);
                        continue;
                    }
                    Some((Stand::There, _)) if !aligned => {
                        if let Some(m) = mover {
                            commands.entity(e).insert(UseAlign { to: m.loco.position.to_f64().as_vec3(), yaw: m.loco.motion.yaw, done: true });
                        }
                    }
                    _ => {}
                }
                stops.write(StopUse { holder: e });
            }
            (Some(_), _) if present.is_some_and(|p| p.use_started) || releasing || aligning => {}
            (Some(body), _) => {
                let ws = physics.worlds.active();
                let Some(w) = ws.and_then(|ws| physics.worlds.get(ws)) else { continue };
                let item = ws.zip(streaming.as_deref()).and_then(|(ws, s)| {
                    items.iter().find(|(_, p, _)| &p.worldspace == ws && s.body(ws, p.id) == Some(body))
                });
                let piece = || {
                    let (ws, s) = ws.zip(streaming.as_deref())?;
                    let (prop, pivot) = pieces.0.iter().find(|(_, p)| &p.worldspace == ws && s.body(ws, p.id) == Some(body))?;
                    Some((prop, pieces.1.as_deref()?.get(pivot.id)?.class.clone()))
                };
                let held = match item {
                    Some((prop, _, base)) => Some(held_prop(prop, base, defs.as_deref(), table)),
                    None => piece().map(|(prop, class)| class_prop(prop, Some(class), table)),
                };
                let asked = pending.map(|p| &p.0).filter(|id| {
                    let ours = held.as_ref().is_some_and(|h| table.get(id).is_some_and(|u| h.class.as_ref() == Some(&u.class)));
                    if !ours {
                        warn!("npc use: {e:?} was asked for {} on a prop of another class ({:?}); carried instead", id.as_str(), held.as_ref().and_then(|h| h.class.as_ref()));
                    }
                    ours
                });
                // The class's put-down asked puts the prop on its destination: the asker's spot, else where it was
                // taken from, else (a prop received through a hand-over) the surface below it.
                let put_down = asked.is_some_and(|id| is_put_down(table, id));
                let place = if put_down { put_down_place(w, body, pending, taken) } else { None };
                // The one pick-up path: a plain hold of a resting prop (no use asked, taken from where it rested) runs
                // the class's pick-up when the body has its clip, else the carry takes it at once.
                // A stand-in for the class's pick-up runs it with no clip (`crate::stand_in`).
                let stood_in = |c: &RecordId| stand_in.map(|s| &s.use_id).filter(|id| table.use_of(c, PICK_UP_USE).is_some_and(|u| &u.id == *id)).cloned();
                let pick_up = (first && pending.is_none() && taken.is_some())
                    .then(|| held.as_ref().and_then(|h| h.class.as_ref()).and_then(|c| stood_in(c).or_else(|| playable(table, c, PICK_UP_USE, animator?))))
                    .flatten();
                let carry_id = held.as_ref().and_then(|h| carry_use(table, h));
                let use_id = asked.cloned().or_else(|| pick_up.clone()).or_else(|| carry_id.clone());
                let carried = holder.carrier.mode() == Some(GrabMode::Carry);
                let (Some(held), Some(mut use_id), true) = (held, use_id, carried) else {
                    commands.entity(e).remove::<PendingHeldUse>();
                    warn!("npc hold: {e:?} let go of {body:?}: no item with a carry use, or too heavy to carry (NPCs hold for a use)");
                    carry.write(CarryInput::Drop(e));
                    commands.entity(e).insert(HeldPresent::default());
                    if let Some(prop) = item.map(|(prop, ..)| prop).or_else(|| piece().map(|(prop, _)| prop)) {
                        commands.entity(e).insert(HoldRefused { prop });
                    }
                    continue;
                };
                // Stand pose (module docs): a use that reaches for a resting prop (the first asked, or the pick-up) or
                // sets one down first brings the body where the hand reaches it with the elbow bent, or refuses.
                let reach_to = place.or_else(|| (first && (asked.is_some() || pick_up.is_some())).then(|| taken.map(|t| t.0).or_else(|| w.pose(body))).flatten());
                let check = reach_to.zip(reacher).zip(table.get(&use_id)).filter(|_| !in_place).and_then(|((at, r), u)| {
                    let clip = animator.and_then(|a| ClipReach::of(&mut rest, a, table, u, r.2, r.0.body_scale, put_down && set_any_way(pending, taken)));
                    Some((at, reach_check(w, body, &at, table, u, r, p, errand_reach, clip)?))
                });
                if let Some((at, (stand, in_range))) = check {
                    match stand {
                        // Aligned once already: the use starts from where the body stands.
                        Stand::There | Stand::Align(_) if aligned => {}
                        Stand::There => {}
                        Stand::Align(a) => {
                            commands.entity(e).insert(a);
                            if first {
                                // The grabbed body stays where it rests meanwhile (never on the carrier's spring).
                                commands.entity(e).insert(HeldAttach(Some(at)));
                            }
                            continue;
                        }
                        Stand::Out(reason) if put_down => {
                            // Function before fidelity (no crouch yet, BG-247): set on its destination with no reach, as
                            // a put-down with no clip is; never carried on, never let go from the air.
                            warn!("npc use: {e:?} cannot reach for {}: {reason}; set on its destination with no reach", use_id.as_str());
                            carry.write(CarryInput::Release { holder: e, velocity: bevy_math::Vec3::ZERO });
                            commands.entity(e).remove::<PendingHeldUse>().insert((
                                PendingPlace { body, at },
                                HeldPresent { use_started: false },
                                HeldAttach(Some(at)),
                                Releasing,
                                ReachRefused { use_id, reason: format!("{reason}; set on its destination with no reach") },
                            ));
                            continue;
                        }
                        Stand::Out(reason) if pick_up.is_some() && in_range && carry_id.is_some() => {
                            // A plain hold out of the reach (a floor-level prop, BG-247) is taken by the carry's attach,
                            // as before the reach.
                            warn!("npc use: {e:?} cannot reach for {}: {reason}; taken by the carry with no reach", use_id.as_str());
                            commands.entity(e).insert(ReachRefused { use_id: use_id.clone(), reason: format!("{reason}; taken by the carry with no reach") });
                            use_id = carry_id.clone().unwrap_or(use_id);
                        }
                        Stand::Out(reason) => {
                            warn!("npc use: {e:?} cannot reach for {}: {reason}", use_id.as_str());
                            commands.entity(e).remove::<(PendingHeldUse, UseAlign)>().insert(ReachRefused { use_id, reason });
                            if first {
                                // Let go at rest where it was taken from.
                                carry.write(CarryInput::Release { holder: e, velocity: bevy_math::Vec3::ZERO });
                                commands.entity(e).insert((HeldPresent::default(), PendingPlace { body, at }, HoldRefused { prop: held.prop }));
                            }
                            continue;
                        }
                    }
                    if mover.is_some_and(Mover::turning) {
                        // The drawn body still turns behind the mover: the hand reaches once it is there.
                        if first {
                            commands.entity(e).insert(HeldAttach(Some(at)));
                        }
                        continue;
                    }
                }
                if pending.is_some() {
                    commands.entity(e).remove::<PendingHeldUse>();
                }
                if align.is_some() {
                    commands.entity(e).remove::<UseAlign>();
                }
                info!("npc hold: {e:?} holds {:?} for {}", held.prop, use_id.as_str());
                // Set down any way: turned as the clip's wrist has it, from where the body now stands.
                let place = place.map(|at| {
                    let turned = reacher.zip(animator).zip(table.get(&use_id)).filter(|_| set_any_way(pending, taken)).and_then(|(((m, _, right), a), u)| {
                        let clip = ClipReach::of(&mut rest, a, table, u, right, m.body_scale, true)?;
                        Some(clip.goal(w, body, &at, table, u, carrying_side(u, right), m.loco.motion.yaw)?.1)
                    });
                    WorldTransform { rotation: bevy_math::Quat::from_rotation_y(turned.unwrap_or(0.0)) * at.rotation, ..at }
                });
                if start_use(&mut commands, &mut starts, e, &held, use_id, w, body, user.is_some(), place) {
                    commands.entity(e).insert(held);
                }
            }
        }
    }
}

/// How far the use is that a body's hands run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UseStage {
    /// The plain carry of what is held.
    Carry,
    /// Any other use.
    Works,
    /// It ended and let go; its clip plays on, the hand on its way back (`held_host`, "Follow-through").
    PlaysOn,
}

/// What a body's hands are at.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct HandsAt {
    pub run: Option<UseStage>,
    /// Of the use's record: its hands, and whether the prop rides in the hand (else a piece is moved along).
    pub record: Option<(Hands, bool)>,
    /// The body moves onto the next use's stand pose.
    pub aligning: bool,
    pub holds: bool,
    pub left_handed: bool,
}

/// What they ask for. The body stays where it is under a reaching hand, so a use keeps the pose without moving it, until
/// its clip is over; a plain carry leaves both the pose and the head free.
pub(crate) fn hands_ask(at: HandsAt) -> Option<Ask> {
    if at.run.is_none() && !at.aligning && !at.holds {
        return None;
    }
    let one = |left: bool| if left { Channels::HAND_L } else { Channels::HAND_R };
    let hands = match at.record.map(|(hands, _)| hands) {
        Some(Hands::Both) => Channels::HANDS,
        Some(Hands::Left) => one(true),
        Some(Hands::Right) => one(false),
        Some(Hands::Either) | None => one(at.left_handed),
    };
    let moves = matches!(at.run, Some(UseStage::Works | UseStage::PlaysOn));
    // A clip that lifts a prop to the face has the head too; a piece pushed along is only looked at. A hand on its way back
    // from what it put down needs no look.
    let looks = Channels::GAZE.when(at.run == Some(UseStage::Works) && at.record.is_some());
    let in_hand = at.record.is_some_and(|(_, in_hand)| in_hand);
    Some(displace(
        hands.when(moves || (at.run.is_some() && !at.holds)).and(looks),
        hands.and(Channels::POSE.when(moves || at.aligning)).and(looks.when(in_hand)),
    ))
}

type HandsBody = (
    &'static mut WalkerBody,
    Option<&'static ActiveUse>,
    Option<&'static HeldHost>,
    Has<UseAlign>,
    Option<&'static Holder>,
    Option<&'static ObjectUser>,
    (Option<&'static HeldProps>, Option<&'static CharacterReadiness>),
);

/// What a light in the off hand asks for (the left: the graph's `torch` arm layer).
const LIGHT: Ask = displace(Channels::NONE, Channels::HAND_L);

/// What the hands do now ([`Part::Hands`]) and whether one holds a light up ([`Part::Light`]), in [`crate::performer::HandsAsk`]: before
/// the tick's hosts, and before the heads are turned.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn ask_hands(data: Option<Res<ObjectUseData>>, mut bodies: Query<HandsBody>) {
    let is_carry = |id: &RecordId| id.as_str().rsplit_once('.').is_some_and(|(_, name)| name == CARRY_USE);
    for (mut body, active, host, aligning, holder, user, (props, readiness)) in &mut bodies {
        let readiness = readiness.map_or_else(Readiness::default, |r| r.0);
        let light = props.is_some_and(|h| h.props.iter().any(|p| p.item.shows_off_hand_light(readiness))).then_some(LIGHT);
        if body.asked(Part::Light) != light {
            body.set(Part::Light, light);
        }
        let run = match active {
            Some(a) if is_carry(&a.use_id) => Some((UseStage::Carry, &a.use_id)),
            Some(a) => Some((UseStage::Works, &a.use_id)),
            None => host.and_then(HeldHost::plays_on_for).map(|id| (UseStage::PlaysOn, id)),
        };
        let record = run.and_then(|(_, id)| data.as_deref()?.get(id));
        let ask = hands_ask(HandsAt {
            run: run.map(|(stage, _)| stage),
            record: record.map(|u| (u.hands, matches!(u.prop_motion, PropMotion::FollowHand))),
            aligning,
            holds: holder.is_some_and(|h| h.carrier.held().is_some()),
            left_handed: user.is_some_and(|u| !u.right_handed),
        });
        if body.asked(Part::Hands) != ask {
            body.set(Part::Hands, ask);
        }
    }
}
