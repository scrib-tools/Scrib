//! Carry, drag and throw for holder entities (physics.md "Carry and throw", P6).
//!
//! A holder's view is the eye looking along −Z, from one of two sources:
//!
//! - **Camera** (no [`TickView`]): the entity's own `CellCoord + Transform`.
//!   Each frame its final view of the frame is recorded with that frame's
//!   virtual clock (below).
//! - **Tick** ([`TickView`], a character): the host writes the character's
//!   eye at the tick (tick pose + eye height + the command's look) every
//!   fixed step, after its movers (they run after the physics step, `IN11b`:
//!   [`crate::character`]); the next step's [`crate::PhysicsSystems::Hands`]
//!   record it with that step's start time, so the hand follows the
//!   simulation, never a render frame (deterministic, and in third person in
//!   front of the body, not of the camera behind it: S2-b). The pick ray and
//!   the throw use it too, and the item is drawn against the two latest tick
//!   views blended by the fixed overstep, as the character's body is drawn.
//!
//! Before each fixed step the carrier's hand moves to the view at the step's
//! time (for a camera, extrapolated past the newest view), after it the
//! item's pose is recorded relative to the hand. A carried item is drawn in
//! holder space against the view of the frame ([`HeldPoses`], written to its
//! transform), which removes the beat between the frame-rate view and the
//! 60 Hz step. Recording camera views and drawing run in `PostUpdate`,
//! [`crate::PhysicsSystems::HeldPoses`]: the host orders its camera rig
//! before that set, or the item lags the view by a frame (S2-a). Input comes
//! in as [`CarryInput`] messages, results go out as [`CarryFeedback`]. A
//! holder that goes away (a despawned character) lets go of what it held.
//!
//! Limits are the host's: it fills [`Holder::carrier`]`.limits` from its
//! adapter (`HolderLimits` from a strength stat).

use std::collections::HashMap;

use bevy_app::{App, FixedUpdate, PostUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time, Virtual};
use bevy_transform::components::Transform;
use sf_coords::{WorldPos, WorldTransform};
use sf_physics::{BodyId, CarryEnd, Carrier, GrabMode, GrabResult, HolderLimits};
use sf_world::WorldspaceId;
use sf_world_bevy::big_space::prelude::CellCoord;
use sf_world_bevy::from_grid;

use crate::{Physics, PhysicsSystems};

/// Something that can carry, drag and throw.
#[derive(Component)]
pub struct Holder {
    pub carrier: Carrier,
    /// The worldspace of the current grab.
    worldspace: Option<WorldspaceId>,
}

impl Holder {
    pub fn new(limits: HolderLimits) -> Self {
        Self { carrier: Carrier::new(limits), worldspace: None }
    }

    /// The holder's speed factor while dragging (1 otherwise).
    pub fn speed_scale(&self) -> f32 {
        self.carrier.speed_scale()
    }
}

/// A holder's view from the simulation (see the module docs): the eye at the
/// end of the current fixed tick, written by the host every tick after its
/// movers (the next tick's [`crate::PhysicsSystems::Hands`] record it at that
/// step's start). `None` until the first step.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct TickView(pub Option<WorldTransform>);

/// Third person (IN35): the pose the holder's carried body rides this frame (the prop on its hand, from the
/// host's object-use runtime), `None` for the spring (first person). The host writes it every frame before
/// [`crate::PhysicsSystems::HeldPoses`]; the carried body is kinematic on it while it is `Some`
/// ([`sf_physics::Carrier::set_attached`]) and is drawn there.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct HeldAttach(pub Option<WorldTransform>);

/// What a holder should do.
#[derive(Message, Clone, Copy, Debug)]
pub enum CarryInput {
    /// Grab what is under the crosshair.
    Grab(Entity),
    Drop(Entity),
    /// Put it down on what is below: lowered, not let fall ([`Carrier::put_down`]). Feedback: `Dropped`.
    PutDown(Entity),
    /// Throw a carried item (a dragged one is released).
    Throw(Entity),
    /// Turn the carried item (radians about the view's up and right axes).
    Rotate { holder: Entity, yaw: f32, pitch: f32 },
    /// Let go with this velocity (m/s, world): a use's end decided it (dropped by a stagger with the
    /// hand's velocity, put down by its clip at rest; IN35). Feedback: `Dropped`.
    Release { holder: Entity, velocity: bevy_math::Vec3 },
    /// Grab this body of the holder's active world at its centre, without a pick: an AI holder picking up
    /// what its plan chose (IN9). Feedback as `Grab`.
    GrabBody { holder: Entity, body: BodyId },
    /// As `GrabBody`, at this point of it: the host's own pick chose the body (a third-person camera's ray is not
    /// the holder's, so its small targets would be missed by `Grab`).
    GrabAt { holder: Entity, body: BodyId, at: WorldPos },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CarryOutcome {
    Grabbed { mode: GrabMode, mass: f32 },
    TooHeavy { mass: f32 },
    Nothing,
    Dropped,
    /// The thrown body (in the holder's world) and its launch speed.
    Thrown { body: BodyId, speed: f32 },
    /// Lagged past the break distance (too heavy for the grip, snagged).
    Broke,
    /// The body left the world.
    Lost,
}

/// What happened to a holder's grab.
#[derive(Message, Clone, Copy, Debug)]
pub struct CarryFeedback {
    pub holder: Entity,
    pub outcome: CarryOutcome,
}

/// Holder-space render poses of carried bodies in the active world, this frame.
#[derive(Resource, Default)]
pub struct HeldPoses(pub HashMap<BodyId, WorldTransform>);

pub(crate) fn add(app: &mut App) {
    app.add_message::<CarryInput>()
        .add_message::<CarryFeedback>()
        .init_resource::<HeldPoses>()
        .add_observer(let_go_on_remove)
        .add_systems(FixedUpdate, (drive_hands.in_set(PhysicsSystems::Hands), after_step.after(PhysicsSystems::Step)))
        .add_systems(Update, apply_inputs.in_set(PhysicsSystems::Carry).after(PhysicsSystems::Stream).before(PhysicsSystems::WriteBack))
        .add_systems(
            PostUpdate,
            (apply_attach, record_views, record_tick_views, held_poses, crate::write_held, crate::stream::follow_held)
                .chain()
                .in_set(PhysicsSystems::HeldPoses),
        );
}

fn view_of(cell: &CellCoord, t: &Transform) -> WorldTransform {
    WorldTransform { pos: from_grid(cell, t), rotation: t.rotation, scale: bevy_math::Vec3::ONE }
}

/// The host's [`HeldAttach`] into the holder's carrier (in the grab's own world).
fn apply_attach(mut holders: Query<(&mut Holder, &HeldAttach)>, mut physics: ResMut<Physics>) {
    for (mut h, attach) in &mut holders {
        if h.carrier.held().is_none() || (attach.0.is_none() && !h.carrier.attached()) {
            continue;
        }
        let Some(w) = h.worldspace.clone().and_then(|ws| physics.worlds.get_mut(&ws)) else { continue };
        h.carrier.set_attached(w, attach.0);
    }
}

#[allow(clippy::needless_pass_by_value)]
fn record_views(time: Res<Time<Virtual>>, mut holders: Query<(&mut Holder, &CellCoord, &Transform), Without<TickView>>) {
    let now = time.elapsed_secs_f64();
    for (mut h, cell, t) in &mut holders {
        h.carrier.record_view(now, view_of(cell, t));
    }
}

/// The latest tick views at the last tick's end, so the drawn item blends the last two ticks'
/// views as the body does (the next step's hands record the same one again).
#[allow(clippy::needless_pass_by_value)]
fn record_tick_views(time: Res<Time<Fixed>>, mut holders: Query<(&mut Holder, &TickView)>) {
    let now = time.elapsed().as_secs_f64();
    for (mut h, view) in &mut holders {
        if let Some(view) = view.0 {
            h.carrier.record_view(now, view);
        }
    }
}

#[allow(clippy::needless_pass_by_value)]
fn apply_inputs(
    mut inputs: MessageReader<CarryInput>,
    mut feedback: MessageWriter<CarryFeedback>,
    mut holders: Query<&mut Holder>,
    mut physics: ResMut<Physics>,
) {
    let active = physics.worlds.active().cloned();
    for input in inputs.read() {
        let (CarryInput::Grab(e)
        | CarryInput::Drop(e)
        | CarryInput::PutDown(e)
        | CarryInput::Throw(e)
        | CarryInput::Rotate { holder: e, .. }
        | CarryInput::Release { holder: e, .. }
        | CarryInput::GrabBody { holder: e, .. }
        | CarryInput::GrabAt { holder: e, .. }) = *input;
        let Ok(mut h) = holders.get_mut(e) else { continue };
        let ws = if matches!(input, CarryInput::Grab(_) | CarryInput::GrabBody { .. } | CarryInput::GrabAt { .. }) { active.clone() } else { h.worldspace.clone() };
        let Some(w) = ws.as_ref().and_then(|ws| physics.worlds.get_mut(ws)) else { continue };
        let outcome = match *input {
            CarryInput::Grab(_) | CarryInput::GrabBody { .. } | CarryInput::GrabAt { .. } => match match *input {
                CarryInput::GrabAt { body, at, .. } => h.carrier.grab_body(w, body, at),
                CarryInput::GrabBody { body, .. } => match w.pose(body) {
                    Some(pose) => h.carrier.grab_body(w, body, pose.pos),
                    None => GrabResult::Nothing,
                },
                _ => h.carrier.grab(w),
            } {
                GrabResult::Grabbed { mode, mass, .. } => {
                    h.worldspace = ws;
                    Some(CarryOutcome::Grabbed { mode, mass })
                }
                GrabResult::TooHeavy { mass, .. } => Some(CarryOutcome::TooHeavy { mass }),
                GrabResult::Nothing => Some(CarryOutcome::Nothing),
                GrabResult::Busy => None,
            },
            CarryInput::Drop(_) => h.carrier.drop(w).map(|_| CarryOutcome::Dropped),
            CarryInput::PutDown(_) => h.carrier.put_down(w).map(|_| CarryOutcome::Dropped),
            CarryInput::Release { velocity, .. } => h.carrier.drop(w).map(|body| {
                let spin = w.velocity(body).map_or(bevy_math::Vec3::ZERO, |v| v.1);
                w.set_velocity(body, velocity, spin);
                CarryOutcome::Dropped
            }),
            CarryInput::Throw(_) => h.carrier.throw(w).map(|(body, speed)| CarryOutcome::Thrown { body, speed }),
            CarryInput::Rotate { yaw, pitch, .. } => {
                h.carrier.rotate(w, yaw, pitch);
                None
            }
        };
        if let Some(outcome) = outcome {
            feedback.write(CarryFeedback { holder: e, outcome });
        }
    }
}

#[allow(clippy::needless_pass_by_value)]
fn drive_hands(
    time: Res<Time<Fixed>>,
    mut holders: Query<(Entity, &mut Holder, Option<&TickView>)>,
    mut physics: ResMut<Physics>,
    mut feedback: MessageWriter<CarryFeedback>,
) {
    let now = time.elapsed_secs_f64();
    // The tick view was written after the last tick's movers: the eye at this step's start
    // (the hand is extrapolated from it to the step's end, as for a camera).
    // On the clock's own `Duration`s: the very stamp the frame's draw gave it (`record_tick_views`).
    let start = time.elapsed().saturating_sub(time.timestep()).as_secs_f64();
    let active = physics.worlds.active().cloned();
    for (e, mut h, tick) in &mut holders {
        if let Some(&TickView(Some(view))) = tick {
            h.carrier.record_view(start, view);
        }
        let Some(ws) = h.worldspace.clone() else { continue };
        let Some(w) = physics.worlds.get_mut(&ws) else {
            h.worldspace = None;
            continue;
        };
        // Changing worldspace lets go (the body stays in its own world).
        if active.as_ref() != Some(&ws) {
            if h.carrier.drop(w).is_some() {
                feedback.write(CarryFeedback { holder: e, outcome: CarryOutcome::Dropped });
            }
            h.worldspace = None;
            continue;
        }
        if let Some(end) = h.carrier.before_step(w, now) {
            feedback.write(CarryFeedback { holder: e, outcome: outcome_of(end) });
        }
    }
}

/// A holder removed or despawned (a character leaving) lets go: no orphaned hand body or joint.
fn let_go_on_remove(remove: On<Remove<Holder>>, mut holders: Query<&mut Holder>, physics: Option<ResMut<Physics>>) {
    let (Ok(mut h), Some(mut physics)) = (holders.get_mut(remove.entity), physics) else { return };
    let Some(ws) = h.worldspace.take() else { return };
    if let Some(w) = physics.worlds.get_mut(&ws) {
        h.carrier.drop(w);
    }
}

fn outcome_of(end: CarryEnd) -> CarryOutcome {
    match end {
        CarryEnd::Broke(_) => CarryOutcome::Broke,
        CarryEnd::Lost(_) => CarryOutcome::Lost,
    }
}

fn after_step(mut holders: Query<(Entity, &mut Holder)>, mut physics: ResMut<Physics>, mut feedback: MessageWriter<CarryFeedback>) {
    for (e, mut h) in &mut holders {
        let Some(w) = h.worldspace.clone().and_then(|ws| physics.worlds.get_mut(&ws)) else { continue };
        if let Some(end) = h.carrier.after_step(w) {
            feedback.write(CarryFeedback { holder: e, outcome: outcome_of(end) });
        }
    }
}

/// A camera holder's view: its grid pose.
type CameraView = (&'static CellCoord, &'static Transform);

#[allow(clippy::needless_pass_by_value)]
fn held_poses(
    time: Res<Time<Fixed>>,
    holders: Query<(&Holder, Option<CameraView>, Has<TickView>)>,
    physics: Res<Physics>,
    mut poses: ResMut<HeldPoses>,
) {
    poses.0.clear();
    let alpha = time.overstep_fraction();
    // A tick view is drawn between the last two steps' views, like the character.
    let blended = time.elapsed_secs_f64() - time.timestep().as_secs_f64() * f64::from(1.0 - alpha.clamp(0.0, 1.0));
    for (h, camera, tick) in &holders {
        if h.worldspace.is_none() || h.worldspace.as_ref() != physics.worlds.active() {
            continue;
        }
        let view = match (tick, camera) {
            (true, _) => h.carrier.view_at(blended),
            (false, Some((cell, t))) => Some(view_of(cell, t)),
            (false, None) => None,
        };
        if let Some((body, pose)) = view.and_then(|view| h.carrier.render_pose(&view, alpha)) {
            poses.0.insert(body, pose);
        }
    }
}
