//! A slot entered through an object use first, and left through its undo (`IN9b`, superfargoth
//! `interaction-carry.md` "Chair pull-out", "As built (IN9b)"): the walker host's part ([`crate::slot_use`]).
//!
//! - **Which use.** The slot's object is a listed movable piece (`sf_interaction_bevy::Furniture`, its prop class
//!   from the game's binding); the class's use whose `then` is the slot's verb leads in
//!   (`furniture::lead_in`: `chair.pull_out` → `slot:sit`), its `on_leave` (`chair.push_in`) undoes it after the
//!   exit. Nothing listed, no such use: the walker enters as before.
//! - **Start.** On arrival (the claim occupied), the walker runs the use on the piece through the shared held host
//!   (`sf_people_bevy::held_host`: bones, the use clip on the full-body slot, finger poses): the use space is anchored at
//!   the piece's body, the prop frame turned to the seat's facing (front +Z, interaction-object-use.md "Seat
//!   frame"), its bounds the body's box seen from that frame. The prop is a stand-in entity with a
//!   `FurnitureProp` (`keep_claims`: the walker's own claim is re-anchored, not ended, when the chair rests), so
//!   the framework promotes the piece and slides its body along the use's track, synced to the clip's playhead.
//! - **No clip, no lead.** The body's graph has no clip of the use's family: the walker warns (naming the family)
//!   and enters without it (the chair stays): an untimed slide would jump and never release.
//! - **Wait.** The pose starts once the use ended and the piece rested where the index has it (the slot frame
//!   moved with it); the stand-in is despawned. A refused start (busy, not a user) ends the lead the same way.
//! - **Leave.** After the exit, `on_leave` runs the same way; the exit is reported (and the claim released) once the
//!   piece rested.
//! - **Stand spot** (`IN9b2`): a use with an `approach` (stand point + yaw in the seat frame, data: the chair's is
//!   0.85 m behind the seat, facing +Z, so the pull is toward the body) is started from there. The walker walks
//!   there on its corridor instead of to an entrance, runs the use, then walks to the moved chair's entrance and
//!   sits; after the exit it walks back to the spot (of the moved seat) for the undo. A spot off the navmesh: the lead-in
//!   runs from where the walker stands; the undo is left out (as when the spot is not free, or there is no way to it), the
//!   piece staying out: from elsewhere it would be pushed through the body. The clips are authored in place (no root motion).
//! - **Home** (`sf_interaction_bevy::home`): a piece an earlier user left out is not pulled further ([`LeadPlan::out`]; one
//!   left half-way only the rest), and the undo slides it home, not back by what this user pulled.
//!
//! **Seat users** (the player; `IN9b` player side): the framework's pose-slot default
//! (`sf_interaction_bevy::seat`) does not offer a seat whose object leads in: it puts a [`SeatLead`] on the user
//! and waits for its `done`, and after the exit puts the undo in one and waits again before the release. A host
//! runs those with [`seat_leads`] over its body's [`LeadBody`] (which animator draws it): the same start, poll and
//! no-clip rule as the walker's. A use with a stand spot first aligns the body onto it (feet and facing, at
//! `interact.use.align_mps` and `interact.use.align_turn_dps`, a straight move: UE's motion-warp alignment to an
//! interaction's start pose); the seat is then offered from there (the action layer walks to the moved entrance).

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::warn;
use std::f32::consts::{PI, TAU};

use bevy_math::{Quat, Vec3};
use bevy_time::prelude::*;
use sf_action_bevy::ActionBody;
use sf_controller::Locomotion;
use sf_coords::WorldPos;
use sf_anim_bevy::Animator;
use sf_interaction_bevy::furniture::{bounds_in, frame_of, lead_in};
use sf_interaction_bevy::home::{Homes, travel};
use sf_interaction_bevy::sf_interaction::{SlotRef, TagId};
use sf_interaction_bevy::{
    ActiveUse, Furniture, FurnitureProp, HolderBones, InteractionFrames, ObjectUseData, ObjectUser, PieceState, SeatLead, StartUse,
    StopUse, UseClock, UseProblem, UseWarning,
};
use sf_interaction_bevy::sf_interaction::Frame;
use sf_interaction_bevy::sf_interaction::data::PoseSettle;
use sf_interaction_bevy::sf_interaction::object_use::Approach;
use sf_interaction_bevy::{InteractionIndex, InteractionSettings};
use sf_physics::{BodyId, PhysicsWorld};
use sf_physics_bevy::{HeldAttach, Physics, PhysicsStreaming};
use sf_records::RecordId;
use sf_world::{PlacementId, WorldspaceId};

use sf_people_bevy::held_host::{HUMANOID_FAMILY, HeldHost, UseSpace, use_clip};

/// A lead-in (or its undo) under way on a walker's slot use.
#[derive(Clone, Debug)]
pub struct Lead {
    placement: PlacementId,
    use_id: RecordId,
    /// The use that undoes it after the exit (`on_leave`), for a lead-in.
    pub(crate) on_leave: Option<RecordId>,
    prop: Entity,
    stage: Stage,
    /// The runtime ran it (a refused start never did).
    ran: bool,
    /// Where the piece's body stood at the start, and the share of its move the user's feet go along with
    /// (`step_with`).
    from: Vec3,
    step_with: f32,
}

impl Lead {
    /// Whether the runtime ran it.
    #[must_use]
    pub fn ran(&self) -> bool {
        self.ran
    }

    /// The piece it moves.
    #[must_use]
    pub fn placement(&self) -> PlacementId {
        self.placement
    }

    /// The entity that stands in for the piece while the use runs.
    pub(crate) fn prop(&self) -> Entity {
        self.prop
    }

    /// The use it runs.
    #[must_use]
    pub fn use_id(&self) -> &RecordId {
        &self.use_id
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// `StartUse` sent.
    Asked,
    /// The runtime runs it.
    Running,
    /// Ended: waiting for the piece to rest where the index has it.
    Settling,
}

/// The use leading into a slot, before it starts ([`LeadIns::plan`]).
#[derive(Clone, Debug)]
pub struct LeadPlan {
    pub use_id: RecordId,
    pub on_leave: Option<RecordId>,
    /// Where the user stands to start it, in the seat frame.
    pub approach: Option<Approach>,
    /// The piece is out already: nothing to run before the slot, only the undo after it.
    pub out: bool,
}

/// What a host reads and writes for lead-ins.
#[derive(SystemParam)]
pub struct LeadIns<'w, 's> {
    data: Option<Res<'w, ObjectUseData>>,
    furniture: Option<Res<'w, Furniture>>,
    physics: Option<Res<'w, Physics>>,
    streaming: Option<Res<'w, PhysicsStreaming>>,
    starts: MessageWriter<'w, StartUse>,
    stops: MessageWriter<'w, StopUse>,
    warnings: MessageReader<'w, 's, UseWarning>,
    active: Query<'w, 's, &'static ActiveUse>,
    users: Query<'w, 's, (), With<ObjectUser>>,
    homes: Homes<'w>,
}

impl LeadIns<'_, '_> {
    /// Walkers whose use start this tick's warnings refused.
    pub fn refused(&mut self) -> Vec<Entity> {
        self.warnings
            .read()
            .filter(|w| matches!(w.problem, UseProblem::Busy | UseProblem::NotAUser | UseProblem::UnknownUse | UseProblem::UnknownClass | UseProblem::NoHandFrame(_)))
            .map(|w| w.holder)
            .collect()
    }

    /// The use leading into `slot` (of verb `verb`, facing `seat`) for a body drawn by `animator`; `None`: enter at once (no
    /// listed piece, no such use, or no clip of its family: warned, the piece stays).
    pub fn plan(&self, animator: Option<&Animator>, slot: SlotRef, verb: TagId, seat: Quat) -> Option<LeadPlan> {
        let (data, furniture) = (self.data.as_deref()?, self.furniture.as_deref()?);
        let piece = furniture.get(slot.placement)?;
        let u = lead_in(data.table(), piece.class.as_ref()?, verb)?;
        let out = travel(u, seat, &piece.placement.transform, self.homes.stored(slot.placement).as_ref()).is_some_and(|m| m <= self.homes.near_m());
        if !out {
            self.playable(animator, &u.id)?;
        }
        Some(LeadPlan { use_id: u.id.clone(), on_leave: u.on_leave.clone(), approach: u.approach, out })
    }

    /// The bases and moves of the loaded records (`sf.interact.*`), when any are loaded.
    #[must_use]
    pub fn life(&self) -> Option<std::sync::Arc<sf_interaction_bevy::sf_interaction::life::LifeTable>> {
        self.data.as_deref().map(|d| d.life().clone())
    }

    /// Which joins of the pose clip family `family` settle.
    #[must_use]
    pub fn settle(&self, family: &str) -> PoseSettle {
        self.data.as_deref().map_or_else(PoseSettle::default, |d| d.poses().get(family).settle)
    }

    /// `use_id`'s stand spot ([`LeadPlan::approach`]).
    #[must_use]
    pub fn approach(&self, use_id: &RecordId) -> Option<Approach> {
        self.data.as_deref()?.table().get(use_id)?.approach
    }

    /// Whether the body plays `use_id`'s clip family (warns when not).
    fn playable(&self, animator: Option<&Animator>, use_id: &RecordId) -> Option<()> {
        let family = &self.data.as_deref()?.table().get(use_id)?.clips.0;
        if animator.and_then(|a| use_clip(a, family)).is_none() {
            warn!("object use {}: the body has no {family} clip; entering without it (the piece stays)", use_id.as_str());
            return None;
        }
        Some(())
    }

    /// Runs `use_id` on the piece `placement` from `walker` (prop frame turned to `seat`); `None` when it can't, or the
    /// piece is where it would bring it.
    pub fn start(&mut self, commands: &mut Commands, walker: Entity, animator: Option<&Animator>, placement: PlacementId, use_id: RecordId, seat: Quat) -> Option<Lead> {
        self.playable(animator, &use_id)?;
        self.run(commands, walker, placement, use_id, seat, None)
    }

    /// [`Self::start`] without its clip check (a stand-in runs the use, or the caller checked the clip); `by`: how far it
    /// slides the piece, m (else as far as the record and the piece's home say, [`travel`]).
    pub fn run(&mut self, commands: &mut Commands, walker: Entity, placement: PlacementId, use_id: RecordId, seat: Quat, by: Option<f32>) -> Option<Lead> {
        let piece = self.furniture.as_deref()?.get(placement)?;
        let body = self.streaming.as_deref()?.body(&piece.worldspace, placement)?;
        let world = self.physics.as_deref()?.world(&piece.worldspace)?;
        let (Some(pose), Some((min, max))) = (world.pose(body), world.local_bounds(body)) else { return None };
        let used = self.data.as_deref()?.table().get(&use_id)?;
        let travel = by.or_else(|| travel(used, seat, &pose, self.homes.stored(placement).as_ref()));
        let step_with = used.step_with;
        if travel.is_some_and(|m| m <= self.homes.near_m()) {
            return None;
        }
        let start = Frame { translation: Vec3::ZERO, rotation: seat };
        let prop = commands.spawn(FurnitureProp { placement, start, start_at: pose.pos, keep_claims: true }).id();
        let mut c = commands.entity(walker);
        c.insert((UseSpace::new(pose.pos), HolderBones::default(), UseClock::default()));
        c.insert_if_new((HeldHost::default(), HeldAttach(None)));
        if !self.users.contains(walker) {
            #[allow(clippy::default_trait_access, reason = "the tags' SmallVec is not a dependency here")]
            c.insert(ObjectUser { skeleton: HUMANOID_FAMILY.into(), right_handed: true, tags: Default::default() });
        }
        self.starts.write(StartUse { holder: walker, prop, use_id: use_id.clone(), prop_world: start, bounds: bounds_in(min, max, pose.rotation, seat), place: None, travel });
        Some(Lead { placement, use_id, on_leave: None, prop, stage: Stage::Asked, ran: false, from: pose.pos.to_f64().as_vec3(), step_with })
    }

    /// The use named `name` (after the class) of the listed piece `placement`, when it has one.
    #[must_use]
    pub fn piece_use(&self, placement: PlacementId, name: &str) -> Option<RecordId> {
        let piece = self.furniture.as_deref()?.get(placement)?;
        Some(self.data.as_deref()?.table().use_of(piece.class.as_ref()?, name)?.id.clone())
    }

    /// Whether a body drawn by `animator` has a clip of `use_id`'s family (no warning).
    #[must_use]
    pub fn has_clip(&self, animator: Option<&Animator>, use_id: &RecordId) -> bool {
        let family = self.data.as_deref().and_then(|d| d.table().get(use_id)).map(|u| u.clips.0.as_str());
        family.zip(animator).is_some_and(|(f, a)| use_clip(a, f).is_some())
    }

    /// How far `use_id` would slide the piece `placement` now (prop frame turned to `seat`) toward its home, m; `None`: it
    /// has no known home or the use is no slide.
    #[must_use]
    pub fn home_travel(&self, placement: PlacementId, use_id: &RecordId, seat: Quat) -> Option<f32> {
        let piece = self.furniture.as_deref()?.get(placement)?;
        let used = self.data.as_deref()?.table().get(use_id)?;
        travel(used, seat, &piece.placement.transform, Some(&self.homes.stored(placement)?))
    }

    /// Under this a piece counts as where it should be, m (`Homes::near_m`).
    #[must_use]
    pub fn near_m(&self) -> f32 {
        self.homes.near_m()
    }

    /// How far `lead`'s piece has moved since its use started, on the ground.
    #[must_use]
    pub fn moved(&self, lead: &Lead) -> Vec3 {
        self.body_at(lead.placement).map_or(Vec3::ZERO, |(at, ..)| (at - lead.from).with_y(0.0))
    }

    /// How far `lead`'s user has stepped along with the piece since the use started (`step_with` of its move).
    pub fn stepped(&self, lead: &Lead) -> Vec3 {
        self.body_at(lead.placement).map_or(Vec3::ZERO, |(at, ..)| (at - lead.from).with_y(0.0) * lead.step_with)
    }

    /// The piece's body: where it is, its turn, its local box.
    fn body_at(&self, placement: PlacementId) -> Option<(Vec3, Quat, Vec3, Vec3)> {
        let piece = self.furniture.as_deref()?.get(placement)?;
        let body = self.streaming.as_deref()?.body(&piece.worldspace, placement)?;
        let world = self.physics.as_deref()?.world(&piece.worldspace)?;
        let (pose, (min, max)) = (world.pose(body)?, world.local_bounds(body)?);
        Some((pose.pos.to_f64().as_vec3(), pose.rotation, min, max))
    }

    /// The physics the pieces are in, for a body's footing beside one ([`crate::footing`]): all of it, and `ws`'s.
    pub(crate) fn physics(&self, ws: &WorldspaceId) -> (Option<&Physics>, Option<&PhysicsWorld>) {
        let physics = self.physics.as_deref();
        (physics, physics.and_then(|p| p.world(ws)))
    }

    /// The body of the object `placement`.
    pub(crate) fn piece(&self, ws: &WorldspaceId, placement: PlacementId) -> Option<BodyId> {
        self.streaming.as_deref()?.body(ws, placement)
    }

    /// The points to walk from `from` to `to` round the piece ([`round`]) for a body of `radius`, and whether each stretch
    /// is `clear`; no points when the straight line misses it (or it has no body).
    pub fn round(&self, placement: PlacementId, seat: Quat, from: Vec3, to: Vec3, (radius, margin): (f32, f32), clear: impl Fn(Vec3, Vec3) -> bool) -> (Vec<Vec3>, bool) {
        let Some((at, turn, min, max)) = self.body_at(placement) else { return (Vec::new(), true) };
        let b = bounds_in(min, max, turn, seat);
        let frame = Frame { translation: at, rotation: seat };
        round((b.min, b.max), &frame, from, to, (radius, margin), clear)
    }

    /// Advances `lead`; true once it is over (the stand-in despawned).
    pub fn poll(&mut self, commands: &mut Commands, walker: Entity, lead: &mut Lead, refused: &[Entity], frames: &InteractionFrames) -> bool {
        let running = self.active.get(walker).is_ok_and(|a| a.use_id == lead.use_id && a.prop == lead.prop);
        match lead.stage {
            Stage::Asked if running => {
                lead.stage = Stage::Running;
                lead.ran = true;
            }
            Stage::Asked if refused.contains(&walker) => lead.stage = Stage::Settling,
            Stage::Running if !running => lead.stage = Stage::Settling,
            _ => {}
        }
        if lead.stage != Stage::Settling {
            return false;
        }
        let rested = self.furniture.as_deref().and_then(|f| f.get(lead.placement)).is_none_or(|p| match p.state {
            PieceState::Promoted { .. } | PieceState::Moving { .. } | PieceState::Loose { .. } => false,
            PieceState::Resident | PieceState::Rested { .. } => frames.current(lead.placement).is_none_or(|f| *f == frame_of(&p.placement.transform)),
        });
        if rested {
            commands.entity(lead.prop).despawn();
        }
        rested
    }

    /// Stops `lead`'s use at once (the slot use was pre-empted): the piece rests where it is.
    pub fn stop(&mut self, commands: &mut Commands, walker: Entity, lead: &Lead) {
        if self.active.get(walker).is_ok_and(|a| a.prop == lead.prop) {
            self.stops.write(StopUse { holder: walker });
        }
        commands.entity(lead.prop).despawn();
    }
}

/// The way from `from` to `to` round a box (`min`, `max` in `frame`, upright) for a body of `radius`: past one of its
/// sides, `margin` clear of it, then `to`, and whether all of it is clear. The side whose every stretch is `clear` (from a
/// point to the next), else the shorter one; no points when the straight line misses the box. A moved piece of furniture is not in the navmesh (nor its old place carved back),
/// so the last metres round it are walked on these points, not on a corridor.
pub(crate) fn round(
    (min, max): (Vec3, Vec3),
    frame: &Frame,
    from: Vec3,
    to: Vec3,
    (radius, margin): (f32, f32),
    clear: impl Fn(Vec3, Vec3) -> bool,
) -> (Vec<Vec3>, bool) {
    let local = |p: Vec3| frame.rotation.inverse() * (p - frame.translation);
    let (a, b) = (local(from), local(to));
    // The straight line against the box grown by the radius (slabs in x and z).
    let (mut enter, mut leave) = (0.0_f32, 1.0_f32);
    for (p, d, lo, hi) in [(a.x, b.x - a.x, min.x - radius, max.x + radius), (a.z, b.z - a.z, min.z - radius, max.z + radius)] {
        if d.abs() < 1e-5 {
            if p <= lo || p >= hi {
                return (Vec::new(), true);
            }
            continue;
        }
        let (t0, t1) = ((lo - p) / d, (hi - p) / d);
        enter = enter.max(t0.min(t1));
        leave = leave.min(t0.max(t1));
    }
    if enter >= leave {
        return (Vec::new(), true);
    }
    let world = |x: f32, z: f32| (frame.translation + frame.rotation * Vec3::new(x, 0.0, z)).with_y(from.y);
    let way = |x: f32| [world(x, a.z), world(x, b.z), to];
    let cost = |w: &[Vec3; 3]| {
        let len = from.distance(w[0]) + w[0].distance(w[1]) + w[1].distance(w[2]);
        (!(clear(from, w[0]) && clear(w[0], w[1]) && clear(w[1], w[2])), len)
    };
    let (l, r) = (way(min.x - radius - margin), way(max.x + radius + margin));
    let (cl, cr) = (cost(&l), cost(&r));
    if cl.0.cmp(&cr.0).then(cl.1.total_cmp(&cr.1)).is_le() { (l.to_vec(), !cl.0) } else { (r.to_vec(), !cr.0) }
}

/// A body that runs seat lead-ins ([`SeatLead`]) through the held host: the animator that draws it (module docs,
/// "Seat users"), and its locomotion when it is this component (a walker's mover; otherwise the entity's
/// `ActionBody` is aligned).
pub trait LeadBody: Component<Mutability = bevy_ecs::component::Mutable> {
    fn animator(&self) -> Option<Entity>;
    fn loco_mut(&mut self) -> Option<&mut Locomotion> {
        None
    }
}

impl LeadBody for sf_controller_bevy::Mover {
    fn animator(&self) -> Option<Entity> {
        self.animator
    }

    fn loco_mut(&mut self) -> Option<&mut Locomotion> {
        Some(&mut self.loco)
    }
}

/// A body being aligned onto its lead's stand spot before the use starts ([`seat_leads`]).
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct SeatLeadAlign {
    pub to: Vec3,
    pub yaw: f32,
}

/// An angle wrapped to [-pi, pi).
pub(crate) fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

/// One tick of the move onto `to` facing `yaw` at `mps` and `turn` (rad/s); true once there (exactly).
pub(crate) fn align(loco: &mut Locomotion, to: Vec3, yaw: f32, mps: f32, turn: f32, dt: f32) -> bool {
    let feet = loco.position.to_f64().as_vec3();
    let off = (to - feet).with_y(0.0);
    let dyaw = wrap(yaw - loco.motion.yaw);
    let left = (off.length() / mps.max(1e-3)).max(dyaw.abs() / turn.max(1e-3));
    let k = if left <= dt { 1.0 } else { dt / left };
    let there = k >= 1.0;
    let next = if there { to.with_y(feet.y) } else { feet + off * k };
    loco.position = WorldPos::from_f64(next.as_dvec3());
    loco.motion.yaw = if there { yaw } else { wrap(loco.motion.yaw + dyaw * k) };
    loco.motion.facing_goal = loco.motion.yaw;
    loco.motion.velocity = Vec3::ZERO;
    loco.motion.angular_velocity = 0.0;
    there
}

/// The lead a body runs for its [`SeatLead`] ([`seat_leads`]' state).
#[derive(Component, Clone, Debug)]
pub struct SeatLeadRun(pub Lead);

/// `FixedUpdate`, after `SeatSystems::Events`: each body's [`SeatLead`] started through [`LeadIns`], polled until
/// the use ended and the piece rested, then `done` (`Some(ran)`); a lead that cannot start (no clip of the use's
/// family: warned, the piece stays; no listed piece or body) is done at once, not ran. A use with a stand spot is
/// started once the body was aligned onto it ([`SeatLeadAlign`], module docs "Seat users"). A lead removed or
/// replaced while its use runs is stopped where it is.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub fn seat_leads<B: LeadBody>(
    mut commands: Commands,
    mut leads: LeadIns,
    (frames, index, settings, time): (Res<InteractionFrames>, Res<InteractionIndex>, Res<InteractionSettings>, Res<Time>),
    mut bodies: Query<(Entity, &mut B, Option<&mut ActionBody>, Option<&mut SeatLead>, Option<&mut SeatLeadRun>, Option<&SeatLeadAlign>)>,
    animators: Query<&Animator>,
) {
    let refused = leads.refused();
    let p = &settings.0;
    let (mps, turn, dt) = (p.use_align_mps, p.use_align_turn_dps.to_radians(), time.delta_secs());
    for (e, mut body, action, want, run, aligning) in &mut bodies {
        match (want, run) {
            (Some(mut want), None) if want.done.is_none() => {
                let animator = body.animator().and_then(|a| animators.get(a).ok());
                // No clip of the use's family: done at once (warned), never aligned for nothing.
                if aligning.is_none() && leads.playable(animator, &want.use_id).is_none() {
                    want.done = Some(false);
                    continue;
                }
                // `IN9b2`: onto the use's stand spot first (in the seat's current frame).
                let spot = aligning.map(|a| (a.to, a.yaw)).or_else(|| {
                    let slot_world = index.0.get(want.slot)?.world;
                    leads.approach(&want.use_id).map(|a| a.in_frame(&slot_world))
                });
                if let Some((to, yaw)) = spot {
                    let there = match (body.loco_mut(), action) {
                        (Some(loco), _) => align(loco, to, yaw, mps, turn, dt),
                        (None, Some(mut a)) => align(&mut a.loco, to, yaw, mps, turn, dt),
                        (None, None) => true,
                    };
                    if !there {
                        if aligning.is_none() {
                            commands.entity(e).insert(SeatLeadAlign { to, yaw });
                        }
                        continue;
                    }
                    if aligning.is_some() {
                        commands.entity(e).remove::<SeatLeadAlign>();
                    }
                }
                match leads.start(&mut commands, e, animator, want.slot.placement, want.use_id.clone(), want.seat) {
                    Some(lead) => {
                        commands.entity(e).insert(SeatLeadRun(lead));
                    }
                    None => want.done = Some(false),
                }
            }
            (Some(mut want), Some(mut run)) if want.done.is_none() && run.0.use_id == want.use_id && run.0.placement == want.slot.placement => {
                if leads.poll(&mut commands, e, &mut run.0, &refused, &frames) {
                    want.done = Some(run.0.ran());
                    commands.entity(e).remove::<SeatLeadRun>();
                }
            }
            (_, Some(run)) => {
                leads.stop(&mut commands, e, &run.0);
                commands.entity(e).remove::<SeatLeadRun>();
            }
            (_, None) => {
                if aligning.is_some() {
                    commands.entity(e).remove::<SeatLeadAlign>();
                }
            }
        }
    }
}
