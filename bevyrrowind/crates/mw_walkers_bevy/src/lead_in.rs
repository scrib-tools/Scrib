//! A slot entered through an object use first, and left through its undo (`IN9b`, superfargoth
//! `interaction-carry.md` "Chair pull-out", "As built (IN9b)"): the walker host's part ([`crate::slot_use`]).
//!
//! - **Which use.** The slot's object is a listed movable piece (`sf_interaction_bevy::Furniture`, its prop class
//!   from the game's binding); the class's use whose `then` is the slot's verb leads in
//!   (`furniture::lead_in`: `chair.pull_out` → `slot:sit`), its `on_leave` (`chair.push_in`) undoes it after the
//!   exit. Nothing listed, no such use: the walker enters as before.
//! - **Start.** On arrival (the claim occupied), the walker runs the use on the piece through the shared held host
//!   (`crate::held_host`: bones, the use clip on the full-body slot, finger poses): the use space is anchored at
//!   the piece's body, the prop frame turned to the seat's facing (front +Z, interaction-object-use.md "Seat
//!   frame"), its bounds the body's box seen from that frame. The prop is a stand-in entity with a
//!   `FurnitureProp` (`keep_claims`: the walker's own claim is re-anchored, not ended, when the chair rests), so
//!   the framework promotes the piece and slides its body along the use's track, synced to the clip's playhead.
//! - **No clip, no lead.** The body's graph has no clip of the use's family: the walker warns (naming the family)
//!   and enters without it (the chair stays): an untimed slide would jump and never release.
//! - **Wait.** The pose starts once the use ended and the piece rested where the index has it (the slot frame
//!   moved with it); the stand-in is despawned. A refused start (busy, not a user) ends the lead the same way.
//! - **Leave.** After the exit, `on_leave` runs the same way from where the walker stands; the exit is reported
//!   (and the claim released) once the piece rested.
//!
//! **Seat users** (the player; `IN9b` player side): the framework's pose-slot default
//! (`sf_interaction_bevy::seat`) does not offer a seat whose object leads in: it puts a [`SeatLead`] on the user
//! and waits for its `done`, and after the exit puts the undo in one and waits again before the release. A host
//! runs those with [`seat_leads`] over its body's [`LeadBody`] (which animator draws it): the same start, poll and
//! no-clip rule as the walker's.

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::warn;
use bevy_math::{Quat, Vec3};
use sf_anim_bevy::Animator;
use sf_interaction_bevy::furniture::{bounds_in, frame_of, lead_in};
use sf_interaction_bevy::sf_interaction::{SlotRef, TagId};
use sf_interaction_bevy::{
    ActiveUse, Furniture, FurnitureProp, HolderBones, InteractionFrames, ObjectUseData, ObjectUser, PieceState, SeatLead, StartUse,
    StopUse, UseClock, UseProblem, UseWarning,
};
use sf_interaction_bevy::sf_interaction::Frame;
use sf_physics_bevy::{HeldAttach, Physics, PhysicsStreaming};
use sf_records::RecordId;
use sf_world::PlacementId;

use crate::held_host::{HUMANOID_FAMILY, HeldHost, UseSpace, use_clip};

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

    /// The use leading into `slot` (of verb `verb`, facing `seat`), started on `walker`; `None`: enter at once.
    pub fn begin(&mut self, commands: &mut Commands, walker: Entity, animator: Option<&Animator>, slot: SlotRef, verb: TagId, seat: Quat) -> Option<Lead> {
        let (data, furniture) = (self.data.as_deref()?, self.furniture.as_deref()?);
        let piece = furniture.get(slot.placement)?;
        let u = lead_in(data.table(), &piece.class, verb)?;
        let (use_id, on_leave) = (u.id.clone(), u.on_leave.clone());
        self.start(commands, walker, animator, slot.placement, use_id, seat).map(|mut lead| {
            lead.on_leave = on_leave;
            lead
        })
    }

    /// Runs `use_id` on the piece `placement` from `walker` (prop frame turned to `seat`); `None` when it can't.
    pub fn start(&mut self, commands: &mut Commands, walker: Entity, animator: Option<&Animator>, placement: PlacementId, use_id: RecordId, seat: Quat) -> Option<Lead> {
        let data = self.data.as_deref()?;
        let piece = self.furniture.as_deref()?.get(placement)?;
        let family = &data.table().get(&use_id)?.clips.0;
        if animator.and_then(|a| use_clip(a, family)).is_none() {
            warn!("object use {}: the body has no {family} clip; entering without it (the piece stays)", use_id.as_str());
            return None;
        }
        let body = self.streaming.as_deref()?.body(&piece.worldspace, placement)?;
        let world = self.physics.as_deref()?.world(&piece.worldspace)?;
        let (Some(pose), Some((min, max))) = (world.pose(body), world.local_bounds(body)) else { return None };
        let start = Frame { translation: Vec3::ZERO, rotation: seat };
        let prop = commands.spawn(FurnitureProp { placement, start, start_at: pose.pos, keep_claims: true }).id();
        let mut c = commands.entity(walker);
        c.insert((UseSpace::new(pose.pos), HolderBones::default(), UseClock::default()));
        c.insert_if_new((HeldHost::default(), HeldAttach(None)));
        if !self.users.contains(walker) {
            #[allow(clippy::default_trait_access, reason = "the tags' SmallVec is not a dependency here")]
            c.insert(ObjectUser { skeleton: HUMANOID_FAMILY.into(), right_handed: true, tags: Default::default() });
        }
        self.starts.write(StartUse { holder: walker, prop, use_id: use_id.clone(), prop_world: start, bounds: bounds_in(min, max, pose.rotation, seat) });
        Some(Lead { placement, use_id, on_leave: None, prop, stage: Stage::Asked, ran: false })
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

/// A body that runs seat lead-ins ([`SeatLead`]) through the held host: the animator that draws it (module docs,
/// "Seat users").
pub trait LeadBody: Component {
    fn animator(&self) -> Option<Entity>;
}

impl LeadBody for sf_controller_bevy::Mover {
    fn animator(&self) -> Option<Entity> {
        self.animator
    }
}

/// The lead a body runs for its [`SeatLead`] ([`seat_leads`]' state).
#[derive(Component, Clone, Debug)]
pub struct SeatLeadRun(pub Lead);

/// `FixedUpdate`, after `SeatSystems::Events`: each body's [`SeatLead`] started through [`LeadIns`], polled until
/// the use ended and the piece rested, then `done` (`Some(ran)`); a lead that cannot start (no clip of the use's
/// family: warned, the piece stays; no listed piece or body) is done at once, not ran. A lead removed or replaced
/// while its use runs is stopped where it is.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn seat_leads<B: LeadBody>(
    mut commands: Commands,
    mut leads: LeadIns,
    frames: Res<InteractionFrames>,
    mut bodies: Query<(Entity, &B, Option<&mut SeatLead>, Option<&mut SeatLeadRun>)>,
    animators: Query<&Animator>,
) {
    let refused = leads.refused();
    for (e, body, want, run) in &mut bodies {
        match (want, run) {
            (Some(mut want), None) if want.done.is_none() => {
                let animator = body.animator().and_then(|a| animators.get(a).ok());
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
            (_, None) => {}
        }
    }
}
