//! Thin Bevy shell for the action layer (`docs/specs/action.md` "As built (A2)"). The decisions
//! live in `sf_action`, the motion in `sf_controller`; this crate only schedules them.
//!
//! An action-driven character is an entity with an [`ActionCharacter`] (chooser state and this
//! tick's [`Command`]) and an [`ActionBody`] (the gameplay capsule, its interpolation poses and
//! the render-body correction spring). A local player also carries [`PlayerInput`] and, with
//! [`ActionInputPlugin`], a [`PlayerControls`] `bevy_enhanced_input` context.
//!
//! Per frame (the `physics_in_fixed_timestep` pattern of Bevy 0.20):
//! 1. `PreUpdate`: `bevy_enhanced_input` evaluates the bindings.
//! 2. `RunFixedMainLoop`, [`ActionSystems::Gather`] (before the fixed loop): every local
//!    player's action values go into its [`sf_action::InputSampler`] at frame rate.
//! 3. `FixedUpdate` at [`TICK_HZ`], zero or more times: [`ActionSystems::Sample`] (one
//!    [`Command`] per local player and tick), [`ActionSystems::Command`] (AI, scripts and the
//!    net layer write theirs), [`ActionSystems::Step`] (`sf_action::step` per character; on a
//!    Jump or Up press the context probe's `ObstacleAhead` fills `Sense::obstacle`),
//!    [`ActionSystems::Move`] (a Warp move's body is placed on its warped root path; the others
//!    launch, then one batched `KinematicMover::step_batch` against the ground resource `G`).
//!    A host on physics orders its physics step before [`ActionSystems::Sample`] (`IN11b`,
//!    `sf_physics_bevy::character`): the body rides a moving base the step has just moved.
//! 4. `RunFixedMainLoop`, [`ActionSystems::Interpolate`] (after the fixed loop): the drawn
//!    root is the previous and current tick poses blended by `Time<Fixed>::overstep_fraction`,
//!    in `WorldPos` space, plus the correction spring's offset, written to the `Transform`
//!    relative to [`ActionBody::frame_origin`]. Cameras run after this set.

mod input;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_freerun;
#[cfg(test)]
mod tests_mantle;
#[cfg(test)]
mod tests_taken;

use std::marker::PhantomData;

use bevy_app::{App, FixedUpdate, Plugin, RunFixedMainLoop, RunFixedMainLoopSystems};
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec2, Vec3};
use bevy_time::{Fixed, Time, Virtual};
use bevy_transform::components::Transform;
use sf_action::{
    ActionClass, ActionOutput, ActionState, CharacterId, CharacterParams, ClassSet, ClipOutput, Command, Focus, LoadClass, Obstacle, ObstacleClass, RuleSet,
    Aliased, MoveKind, Sense, SlotSource, StepCtx, SwimSense, Tick, WallSense, WarpOutput,
};
pub use sf_action::{EventKind, FREERUN_TUNABLES, INPUT_TUNABLES, PlayerId, SWIM_PITCH_BELOW_M, SWIM_VERTICAL_RATIO, SeatSense, SlotAliases, TICK_HZ, VIEW_FACING_TUNABLES};
use sf_controller::{
    Affordance, ContextHit, ContextParams, ContextProbes, ContextQuery, ContextRequest, CorrectionParams, GroundProbe, KinematicMover, Locomotion,
    MoveInput, MoverMode, MoverParams, RenderCorrection, RootMotion, Side,
};
use sf_anim::RootDelta;
use sf_coords::WorldPos;

pub use input::{ActionInputPlugin, InputTaken, PlayerAction, PlayerControls, PlayerDodgeSprint, PlayerInput, spawn_player_actions};

/// The shell's sets, chained in their schedules (see the crate docs).
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActionSystems {
    /// `RunFixedMainLoop`, before the fixed loop: device actions into the samplers.
    Gather,
    /// `FixedUpdate`: local players' commands for this tick.
    Sample,
    /// `FixedUpdate`: other command writers (AI, scripts, remote players).
    Command,
    /// `FixedUpdate`: the chooser.
    Step,
    /// `FixedUpdate`: the batched mover.
    Move,
    /// `RunFixedMainLoop`, after the fixed loop: interpolation and correction to `Transform`.
    Interpolate,
}

/// The fixed tick, the chooser and the mover, with interpolated rendering. `G` is the ground
/// probe resource (the same one `sf_controller_bevy` uses). Sets `Time<Fixed>` to [`TICK_HZ`]
/// (the physics rate too).
pub struct SfActionPlugin<G> {
    _ground: PhantomData<fn() -> G>,
}

impl<G> Default for SfActionPlugin<G> {
    fn default() -> Self {
        Self { _ground: PhantomData }
    }
}

impl<G: GroundProbe + Resource> Plugin for SfActionPlugin<G> {
    fn build(&self, app: &mut App) {
        app.insert_resource(Time::<Fixed>::from_hz(f64::from(TICK_HZ)))
            .init_resource::<ActionTick>()
            .init_resource::<OtherBodies>()
            .configure_sets(
                FixedUpdate,
                (ActionSystems::Sample, ActionSystems::Command, ActionSystems::Step, ActionSystems::Move).chain(),
            )
            .configure_sets(RunFixedMainLoop, ActionSystems::Gather.in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop))
            .configure_sets(RunFixedMainLoop, ActionSystems::Interpolate.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop))
            .add_systems(FixedUpdate, (input::sample.in_set(ActionSystems::Sample), step_actions::<G>.in_set(ActionSystems::Step)))
            .add_systems(FixedUpdate, (carry_bodies, move_bodies::<G>).chain().in_set(ActionSystems::Move))
            .add_systems(RunFixedMainLoop, interpolate.in_set(ActionSystems::Interpolate));
    }
}

/// The current gameplay tick: advanced once per fixed step, before sampling.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActionTick(pub Tick);

/// The move rules and slot source every character steps with (the host loads them: base rules
/// plus content packs).
#[derive(Resource)]
pub struct ActionRules {
    pub rules: RuleSet,
    pub slots: Box<dyn SlotSource + Send + Sync>,
}

impl ActionRules {
    /// Whether `c`'s body is down (C2c): its current move is an [`sf_action::Owner::Physics`] one, a knockdown or a
    /// death that a physics layer (or the move's own down clip) holds until the hand-back. The body takes no input
    /// meanwhile (the step latches nothing), and hosts offer it nothing to do (no interaction verbs).
    #[must_use]
    pub fn down(&self, c: &ActionCharacter) -> bool {
        self.rules.get(c.state.mov).is_some_and(|r| r.rule.owner == sf_action::Owner::Physics)
    }

    /// Whether a hit, or another forced move, has `c`'s body.
    #[must_use]
    pub fn forced(&self, c: &ActionCharacter) -> bool {
        self.rules.get(c.state.mov).is_some_and(|r| r.rule.kind == MoveKind::Forced)
    }
}

/// The chooser half of a character.
#[derive(Component, Clone, Debug)]
pub struct ActionCharacter {
    pub id: CharacterId,
    pub state: ActionState,
    pub params: CharacterParams,
    /// This tick's command: sampled for a local player, else written in
    /// [`ActionSystems::Command`].
    pub command: Command,
    /// The interaction query's result (the host's view cone; `sf_interaction` from C1).
    pub focus: Option<Focus>,
    /// The last step's output (presentation reads it).
    pub output: ActionOutput,
}

impl ActionCharacter {
    pub fn new(id: CharacterId, state: ActionState, params: CharacterParams) -> Self {
        Self { id, state, params, command: Command::default(), focus: None, output: ActionOutput::default() }
    }
}

/// An operator writes this body's [`ActionCharacter::command`] in [`ActionSystems::Command`] (crossing a navmesh link, a
/// scripted walk): every other writer (a fight's driver) leaves the command alone while it is there. Whoever inserts it
/// removes it.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Operated;

/// The character's slot aliases (`AN26c`): rule slot -> clip slot, an input of the tick a binder
/// writes before [`ActionSystems::Step`]. The step reads timing and root paths through them; the
/// output's slot stays the rule's, so whoever plays the clip resolves it with the same aliases.
#[derive(Component, Clone, Debug, Default)]
pub struct ActionAliases(pub SlotAliases);

/// A drawn root pose at the end of a tick (moved to `sf_controller` so the NPC movers of
/// `sf_controller_bevy` interpolate with the same type: one mechanism).
pub use sf_controller::TickPose;

/// No-clip (a dev cheat: Bethesda's `ToggleCollision`, Unreal's `ghost`): the body flies
/// (`MoverMode::Fly`, no gravity) and steps against no collision at all. The intent's
/// planar speed climbs or dives along `look` (the host's view direction), so walking
/// forward goes where the camera points. Removing it leaves the body in `Fly`: the host
/// puts it back in `Ground`.
#[derive(Component, Clone, Copy, Debug)]
pub struct NoClip {
    pub look: Vec3,
}

/// The body holds its pose until the host removes this: no gravity, no input motion, no
/// launch (its saved velocity and mode resume afterwards). The host sets it while the
/// collision under the body is still streaming in (a door arrival, a save load) and removes it
/// once the ground there is ready, so the body can't fall through a floor that isn't in yet.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct AwaitingGround;

/// A physics layer holds this body (an active ragdoll's knockdown or death, combat-adapter.md "Ragdoll routing"): the
/// capsule keeps its pose like [`AwaitingGround`] (no gravity, input motion, root motion or launch) and blocks no other
/// actor, while the layer moves the drawn body. The layer removes it at its hand-back, after placing the body where it
/// left it ([`ActionBody::teleport`]).
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct PhysicsHeld;

/// Another system moves this body along a path of its own (a ladder): every tick it is put at `feet`, without gravity,
/// steering or collision, drawn smoothly between ticks, and senses as standing. Whoever inserts it keeps it current in
/// [`ActionSystems::Command`] and removes it: the body then stands on what is under its feet, or falls when the remover
/// cleared `loco.traversing`.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Carried {
    pub feet: WorldPos,
    pub yaw: f32,
    /// Where the body stands (feet, yaw) if nobody carries it any more, as after a save and load ([`ActionBody::resting`]).
    pub rest: (WorldPos, f32),
}

/// The physics layer handed this character's body back ([`Sense::handed_back`], C2c): the content's
/// physics shell sets it before [`ActionSystems::Step`] once the layer that took an
/// [`sf_action::Owner::Physics`] move (`ActionOutput::takeover`) lets the body go; the step reads
/// it into its sense and clears it, so the move takes its `ExitOn::HandBack` exit (the get-up).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PhysicsHandBack(pub bool);

/// Request classes the start gate refuses for this character this tick ([`Sense::refused`]):
/// written before [`ActionSystems::Step`] by a gate (combat: `sf_combat::gate`, no stamina).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActionGate(pub ClassSet);

/// The body's load class this tick ([`Sense::load`], combat-load.md C27): written before
/// [`ActionSystems::Step`] by the combat shell from the game's equip-load ratio. Absent = `Light`.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActionLoad(pub LoadClass);

/// The named variant the body's moves are picked by ([`Sense::variant`]): written before
/// [`ActionSystems::Step`] by the host. Absent = none.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActionVariant(pub Option<sf_action::TagId>);

/// What the body's load allows this tick ([`Sense::limit`], inventory.md "Weight", INV7): written before
/// [`ActionSystems::Step`] by the game's adapter from its own rule. Absent = no limit.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct ActionMoveLimit(pub sf_action::MoveLimit);

/// The locked target's aim point relative to the feet, world axes ([`Sense::lock_target`]):
/// written before [`ActionSystems::Step`] by the lock owner (`sf_combat_bevy::lock`).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct LockAim(pub Option<Vec3>);

/// The attack's soft-aim target relative to the feet, world axes ([`Sense::soft_target`]):
/// written before [`ActionSystems::Step`] by the lock owner's shell (`sf_combat_bevy::lock`).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct SoftAim(pub Option<Vec3>);

/// Where the running swing lands with the weapon in the hand ([`Sense::held_stop`]): written before
/// [`ActionSystems::Step`] by the lock owner's shell (`sf_combat_bevy::lock`). Absent = the move's own stop.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct HeldStop(pub Option<f32>);

/// The interaction slot this character holds the claim on ([`Sense::seat`], `IN2b1`): written
/// before [`ActionSystems::Step`] by the interaction shell, only while the claim is this user's. A
/// slot sensed new starts the seat enter with no press; the shell hears `SeatEntered`, `SeatExited`
/// and `SeatRefused` in [`ActionCharacter::output`] events.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct SeatAim(pub Option<SeatSense>);

/// A probe that never hits ([`NoClip`] bodies).
struct NoHits;

impl GroundProbe for NoHits {
    fn probe(&self, _: &[sf_controller::ProbeQuery], out: &mut [Option<sf_controller::GroundHit>]) {
        out.fill(None);
    }
}

/// The vertical speed that moves a planar `velocity` along `look` (zero for a flat or
/// vertical look).
fn no_clip_climb(velocity: Vec3, look: Vec3) -> f32 {
    let flat = Vec2::new(look.x, look.z);
    let len = flat.length();
    if len < 1e-3 {
        return 0.0;
    }
    Vec2::new(velocity.x, velocity.z).dot(flat / len) * look.y / len
}

/// The motion half of a character: the gameplay capsule (truth) and how it is drawn.
#[derive(Component, Clone, Debug)]
pub struct ActionBody {
    pub loco: Locomotion,
    pub params: MoverParams,
    /// Root motion for the next mover step (B1's warp and clip owners fill it).
    pub root: RootMotion,
    /// World position of the parent frame the `Transform` is relative to (unrotated,
    /// unscaled): the host keeps it current, as for `sf_controller_bevy::Mover`.
    pub frame_origin: WorldPos,
    pub correction: RenderCorrection,
    pub correction_params: CorrectionParams,
    prev: TickPose,
    curr: TickPose,
    /// A Warp move's start-tick feet: its root poses are relative to them.
    warp_anchor: Option<WorldPos>,
    /// A traversal's destination feet while it warps: if it is stopped before, the body is put in
    /// the clear between its two ends ([`sf_controller::clear_of_walls`]).
    traversal_to: Option<WorldPos>,
    /// A Warp or Clip move's chain progress at the previous and current tick, beside `prev`/`curr`.
    warp_progress: Option<(f32, f32)>,
}

impl ActionBody {
    pub fn new(loco: Locomotion, params: MoverParams, frame_origin: WorldPos) -> Self {
        let pose = TickPose::of(&loco);
        Self {
            loco,
            params,
            root: RootMotion::default(),
            frame_origin,
            correction: RenderCorrection::default(),
            correction_params: CorrectionParams::default(),
            prev: pose,
            curr: pose,
            warp_anchor: None,
            traversal_to: None,
            warp_progress: None,
        }
    }

    /// A body taken over while it was drawn at `yaw`, behind its own (a turn its last owner drew): it is drawn from there and
    /// settles onto its own ([`RenderCorrection`]). The gameplay yaw is the tick state's.
    #[must_use]
    pub fn drawn_at(mut self, yaw: f32) -> Self {
        self.correction = RenderCorrection::turned(yaw - self.loco.motion.yaw);
        self
    }

    /// Moves the body without drawing the way there (spawn, load, a scripted teleport).
    pub fn teleport(&mut self, position: WorldPos, yaw: f32) {
        self.restore(Locomotion::new(position, yaw));
    }

    /// Puts back a saved mover state (save load: velocity, stance, airborne state with the
    /// pose), without drawing the way there.
    pub fn restore(&mut self, loco: Locomotion) {
        self.loco = loco;
        self.correction = RenderCorrection::default();
        self.warp_anchor = None;
        self.traversal_to = None;
        self.warp_progress = None;
        self.curr = TickPose::of(&self.loco);
        self.prev = self.curr;
    }

    /// The mover state to save: this tick's, or standing at the resting place of a body that is [`Carried`].
    #[must_use]
    pub fn resting(&self, carried: Option<&Carried>) -> Locomotion {
        carried.map_or_else(|| self.loco.clone(), |c| Locomotion::new(c.rest.0, c.rest.1))
    }

    fn carry(&mut self, to: &Carried) {
        self.prev = self.curr;
        let loco = &mut self.loco;
        loco.position = to.feet;
        loco.motion.velocity = Vec3::ZERO;
        loco.motion.acceleration = Vec3::ZERO;
        loco.motion.yaw = to.yaw;
        loco.motion.facing_goal = to.yaw;
        loco.motion.angular_velocity = 0.0;
        loco.vertical_speed = 0.0;
        loco.grounded = None;
        loco.traversing = true;
        loco.height_offset = 0.0;
        loco.height_offset_velocity = 0.0;
        self.curr = TickPose::of(loco);
    }

    /// Replaces the gameplay state with an authoritative one (co-op reconciliation): the
    /// difference goes into the correction spring, so the drawn body glides instead of popping.
    pub fn reconcile(&mut self, loco: Locomotion) {
        let delta = self.loco.render_position().delta_f32(loco.render_position());
        let yaw = sf_controller::wrap_angle(loco.motion.yaw - self.loco.motion.yaw);
        self.correction.absorb(delta, yaw, &self.correction_params);
        self.loco = loco;
        let pose = TickPose::of(&self.loco);
        let shift = self.curr.position.delta_f32(pose.position);
        self.prev = TickPose { position: self.prev.position.offset(shift), rotation: pose.rotation };
        self.curr = pose;
    }

    /// The body of a traversal that stopped before its end: out of what it was crossing. The warp
    /// moved it without collision, so it may be inside the lip or the wall. The drawn body glides
    /// after it.
    fn let_go(&mut self, from: WorldPos, probe: &dyn GroundProbe) {
        let Some(to) = self.traversal_to.take() else { return };
        let Some(feet) = sf_controller::clear_of_walls(&self.params, self.loco.position, from, to, probe) else { return };
        let shift = self.loco.position.delta_f32(feet);
        self.correction.absorb(shift, 0.0, &self.correction_params);
        self.loco.position = feet;
        self.prev.position = self.prev.position.offset(shift);
        // What carried it on was the move's, into the thing it was crossing.
        self.loco.motion.velocity = Vec3::ZERO;
    }

    /// Whether a traversal moves the body without collision: it may be inside what it is crossing.
    pub fn traversing(&self) -> bool {
        self.traversal_to.is_some()
    }

    /// The previous and current tick poses the interpolation blends.
    pub fn poses(&self) -> (TickPose, TickPose) {
        (self.prev, self.curr)
    }

    /// A Warp or Clip move's chain progress (`WarpOutput::progress`, `ClipOutput::progress`) at the
    /// same two ticks as [`Self::poses`], `None` off those moves. A clip played by it and lerped by the same
    /// `overstep_fraction` stays on the drawn body however many ticks ran this frame. On the
    /// move's first tick the previous one is 0 (its clock's start, where the previous pose is).
    pub fn warp_progress(&self) -> Option<(f32, f32)> {
        self.warp_progress
    }

    /// A Warp move's start-tick feet in the world, `None` off a Warp move: its plan's positions
    /// ([`sf_action::WarpState`], root poses, grip targets) are offsets from it, world axes.
    pub fn warp_anchor(&self) -> Option<WorldPos> {
        self.warp_anchor
    }

    /// A Warp move's destination feet in the world (`state` is this body's character state),
    /// `None` off a Warp move. The camera leads its pivot to it (camera.md).
    pub fn warp_target(&self, state: &ActionState) -> Option<WorldPos> {
        Some(self.warp_anchor?.offset(state.warp?.plan.target.position))
    }
}

/// How far ahead the ledge probe looks, m (the context probe's `ObstacleAhead` range).
const OBSTACLE_RANGE_M: f32 = 1.5;

/// What [`step_actions`] reads per character: the gate, the load class, the lock and soft-aim senses, the seat, the slot aliases and
/// the physics hand-back.
type StepQuery = (
    &'static mut ActionCharacter,
    &'static ActionBody,
    Option<&'static ActionGate>,
    Option<&'static ActionLoad>,
    Option<&'static LockAim>,
    Option<(&'static SoftAim, Option<&'static HeldStop>)>,
    Option<&'static SeatAim>,
    Option<&'static ActionAliases>,
    Option<&'static mut PhysicsHandBack>,
    Option<&'static ActionMoveLimit>,
    Option<&'static ActionVariant>,
);

/// The character's numbers for one step: `params` with the braking of the body's own mover
/// ([`MoverParams::arrival`], and the velocity half-life it slows down with from `speed`, m/s), so
/// an approach predicts the coast of the body that walks, not of [`CharacterParams`]' defaults.
fn step_params(params: &CharacterParams, mover: &MoverParams, speed: f32) -> CharacterParams {
    CharacterParams { arrival: mover.arrival, halflife_velocity: mover.springs.halflife_for(speed, 0.0), ..*params }
}

#[allow(clippy::needless_pass_by_value)]
fn step_actions<G: GroundProbe + Resource>(
    rules: Option<Res<ActionRules>>,
    ground: Option<Res<G>>,
    mut probes: Local<ContextProbes>,
    mut characters: Query<StepQuery>,
) {
    let Some(rules) = rules else { return };
    for (mut c, body, gate, load, lock, soft, seat, aliases, hand_back, limit, variant) in &mut characters {
        let c = &mut *c;
        let base: &dyn SlotSource = &*rules.slots;
        let aliased = aliases.filter(|a| !a.0.is_empty()).map(|a| Aliased { base, aliases: &a.0 });
        let slots: &dyn SlotSource = match &aliased {
            Some(a) => a,
            None => base,
        };
        let v = body.loco.motion.velocity;
        let params = step_params(&c.params, &body.params, Vec3::new(v.x, 0.0, v.z).length());
        let ctx = StepCtx { rules: &rules.rules, slots, params: &params, source: c.id };
        // Only a jump or up press can start a traversal: probe then, not every tick.
        let wants = [ActionClass::Jump, ActionClass::Up].into_iter().any(|a| c.command.pressed(a) || c.command.held(a));
        let obstacle = match &ground {
            Some(ground) if wants => sense_obstacle(&mut probes, &**ground, body, c.command.stick),
            _ => None,
        };
        let sense = Sense {
            // A warped traversal holds the body off the ground on purpose: not a fall.
            grounded: body.loco.grounded.is_some() || body.loco.traversing,
            vertical_speed: body.loco.vertical_speed,
            planar_speed: Vec3::new(v.x, 0.0, v.z).length(),
            yaw: body.loco.motion.yaw,
            focus: c.focus,
            obstacle,
            refused: gate.map_or(ClassSet::EMPTY, |g| g.0),
            lock_target: lock.and_then(|l| l.0),
            soft_target: soft.and_then(|s| s.0.0),
            held_stop: soft.and_then(|s| s.1?.0),
            seat: seat.and_then(|s| s.0),
            swim: swim_sense(body),
            // The physics hand-back (C2c): the content shell that holds the takeover sets it, once.
            handed_back: hand_back.is_some_and(|mut h| std::mem::take(&mut h.0)),
            load: load.map_or(LoadClass::Light, |l| l.0),
            variant: variant.and_then(|v| v.0),
            limit: limit.map_or_else(sf_action::MoveLimit::default, |l| l.0),
            wall: ground.as_ref().filter(|_| wants_wall(c, body)).and_then(|g| sense_wall(&mut probes, &**g, body)),
            low_ceiling: c.params.freerun.enabled && c.output.body_height.is_some() && ground.as_ref().is_some_and(|g| sense_low_ceiling(&mut probes, &**g, body)),
        };
        sf_action::step(&ctx, &mut c.state, &c.command, &sense, &mut c.output);
        log_traversal_press(&rules.rules, &c.command, obstacle.as_ref(), &c.output);
    }
}

/// A wall is asked for only with the free run on and the body moving through the air ([`Sense::wall`]).
fn wants_wall(c: &ActionCharacter, body: &ActionBody) -> bool {
    c.params.freerun.enabled && body.loco.grounded.is_none() && !body.loco.traversing && swim_sense(body).is_none()
}

/// How far from the body's centre line a wall carries a run, in body radii.
const WALL_REACH_RADII: f32 = 3.0; // tunables: const (an arm's length from the wall, by the body's own size)

/// The nearer wall beside the way the body moves.
fn sense_wall(probes: &mut ContextProbes, ground: &dyn GroundProbe, body: &ActionBody) -> Option<WallSense> {
    let v = body.loco.motion.velocity;
    let dir = Vec3::new(v.x, 0.0, v.z).try_normalize()?;
    let params = ContextParams::from_mover(&body.params);
    let ask = |side| ContextRequest { feet: body.loco.position, dir, params: &params, query: ContextQuery::WallBeside { side, range: WALL_REACH_RADII * body.params.radius } };
    let mut out = [None, None];
    probes.run(&[ask(Side::Left), ask(Side::Right)], ground, &mut out);
    let hit = out.into_iter().flatten().min_by(|a, b| a.depth.total_cmp(&b.depth))?;
    Some(WallSense { normal: hit.normal, distance: hit.depth })
}

/// No room to stand up where the body is ([`Sense::low_ceiling`]).
fn sense_low_ceiling(probes: &mut ContextProbes, ground: &dyn GroundProbe, body: &ActionBody) -> bool {
    let params = ContextParams::from_mover(&body.params);
    let mut out = [None];
    let query = ContextQuery::Ceiling { height: body.params.height };
    probes.run(&[ContextRequest { feet: body.loco.position, dir: sf_controller::forward(body.loco.motion.yaw), params: &params, query }], ground, &mut out);
    out[0].is_some()
}

/// The body kept low for this tick ([`ActionOutput::body_height`]), as the mover sees it.
fn low_params(params: &MoverParams, share: f32) -> MoverParams {
    MoverParams { height: (params.height * share).max(2.0 * params.radius).max(params.step_up), ..*params }
}

/// The body swims ([`MoverMode::Swim`], its `surface` above the feet): the feet's depth under the
/// swim top. None while a traversal warp owns the body (it senses as grounded then).
fn swim_sense(body: &ActionBody) -> Option<SwimSense> {
    match body.loco.mode {
        MoverMode::Swim { surface } if !body.loco.traversing => Some(SwimSense { below_top: (surface - body.params.swim_depth).max(0.0) }),
        _ => None,
    }
}

/// Normals within this cosine (~10°) are the same face for the square-on re-probe.
const SAME_FACE_COS: f32 = 0.985;

/// The context probe's obstacle ahead along the stick (else the facing), as the chooser reads it.
/// The chooser gates the stick's angle to the face it finds (`sf_action` traversal input cone).
///
/// A face found at an angle is probed again square-on (along its inward normal from the feet),
/// and that hit is used when it finds the same face: the lip directly ahead of the body, where a
/// move squared up to the face plants its hands (GASP's traversal check takes the ledge point
/// closest to the character the same way). The stick's hit point lies sideways of that line by
/// the distance times the angle's tangent, a correction the vault's short first leg (hand onto the
/// lip, ~0.6 m of baked travel) cannot absorb (AL-12, owner 2026-11-05: "only if I'm looking at
/// it"). Off the face's end (the square-on ray misses it), the stick's hit stands.
fn sense_obstacle(probes: &mut ContextProbes, ground: &dyn GroundProbe, body: &ActionBody, stick: Vec2) -> Option<Obstacle> {
    let dir = if stick.length_squared() > 1e-4 {
        Vec3::new(stick.x, 0.0, stick.y).normalize()
    } else {
        sf_controller::forward(body.loco.motion.yaw)
    };
    let params = ContextParams::from_mover(&body.params);
    let query = ContextQuery::ObstacleAhead { range: OBSTACLE_RANGE_M };
    let feet = body.loco.position;
    let mut out = [None];
    probes.run(&[ContextRequest { feet, dir, params: &params, query }], ground, &mut out);
    let hit = out[0]?;
    let into = Vec3::new(-hit.normal.x, 0.0, -hit.normal.z).normalize_or_zero();
    if into != Vec3::ZERO && into.dot(dir) < SAME_FACE_COS {
        probes.run(&[ContextRequest { feet, dir: into, params: &params, query }], ground, &mut out);
        if let Some(square) = out[0].filter(|s| s.kind == hit.kind && s.normal.dot(hit.normal) >= SAME_FACE_COS) {
            return obstacle(feet, &square);
        }
    }
    obstacle(feet, &hit)
}

/// One line per Jump or Up press at a sensed obstacle (dev log): what the probe saw and why each
/// traversal rule refused, if one did.
fn log_traversal_press(rules: &RuleSet, cmd: &Command, obstacle: Option<&Obstacle>, output: &ActionOutput) {
    let Some(o) = obstacle else { return };
    if ![ActionClass::Jump, ActionClass::Up].into_iter().any(|a| cmd.pressed(a)) {
        return;
    }
    let refused = output
        .refusals
        .iter()
        .map(|r| format!("{}: {:?}", rules.get(r.rule).map_or("?", |c| c.rule.id.as_str()), r.reason))
        .collect::<Vec<_>>()
        .join(", ");
    let ahead = Vec3::new(o.lip.x, 0.0, o.lip.z).dot(-o.normal);
    bevy_log::info!(
        "traversal press: {:?} h {:.2} m, depth {:.2}, room {:.2}, face {ahead:.2} m ahead; refused [{refused}]",
        o.class,
        o.height,
        o.depth,
        o.room
    );
}

/// A context hit as an [`Obstacle`] (positions from `feet`); `None` for kinds no traversal class
/// covers.
fn obstacle(feet: WorldPos, hit: &ContextHit) -> Option<Obstacle> {
    let class = match hit.kind {
        Affordance::Step => ObstacleClass::Step,
        Affordance::Vault => ObstacleClass::Vault,
        Affordance::Mantle => ObstacleClass::Mantle,
        Affordance::Climb => ObstacleClass::Climb,
        _ => return None,
    };
    Some(Obstacle {
        class,
        lip: feet.delta_f32(hit.point),
        normal: hit.normal,
        height: hit.height,
        depth: hit.depth,
        clearance: hit.clearance,
        landing: hit.landing.map(|l| feet.delta_f32(l)),
        room: hit.room,
    })
}

/// Puts a Warp move's body where the move says, outside the mover: no gravity, steering or
/// collision (the probe checked the end has room; UE's and ALS's mantles move the capsule the
/// same way). The body stays marked `traversing`, so the first mover step after the move
/// re-grounds it with the step-down probe.
fn place_warped(body: &mut ActionBody, warp: &WarpOutput, started: bool, dt: f32) {
    let anchor = match body.warp_anchor {
        Some(a) if !started => a,
        _ => *body.warp_anchor.insert(body.loco.position),
    };
    // The move's clock starts at 0 on its first tick, where the previous tick pose is the anchor
    // (root path at 0): the drawn body and the clip leave it together.
    body.warp_progress = Some(match body.warp_progress {
        _ if started => (0.0, warp.progress),
        Some((_, curr)) => (curr, warp.progress),
        None => (warp.progress, warp.progress),
    });
    let feet = anchor.offset(warp.root.position);
    let loco = &mut body.loco;
    let moved = loco.position.delta_f32(feet);
    let v = if dt > 0.0 { moved / dt } else { Vec3::ZERO };
    loco.position = feet;
    // Planar momentum carries out of the move, unless it lands standing; the climb never does.
    loco.motion.velocity = if warp.settle { Vec3::ZERO } else { Vec3::new(v.x, 0.0, v.z) };
    loco.motion.acceleration = Vec3::ZERO;
    loco.motion.yaw = warp.root.yaw;
    loco.motion.facing_goal = warp.root.yaw;
    loco.motion.angular_velocity = 0.0;
    loco.vertical_speed = 0.0;
    loco.grounded = None;
    loco.traversing = true;
    loco.height_offset = 0.0;
    loco.height_offset_velocity = 0.0;
}

/// A Clip move's tick as fully driven root motion (combat.md pipeline item 3): the planar delta
/// and the turn to the move's yaw, in the body's frame before the step, through the mover's
/// collide-and-slide with ground snap and gravity on.
fn clip_root(loco: &Locomotion, clip: &ClipOutput) -> RootMotion {
    let yaw0 = loco.motion.yaw;
    let translation = Quat::from_rotation_y(-yaw0) * Vec3::new(clip.delta.x, 0.0, clip.delta.z);
    let yaw = sf_controller::wrap_angle(clip.yaw - yaw0);
    RootMotion { delta: RootDelta { translation, yaw, tilt: Vec2::ZERO }, drive_weight: 1.0, traversal: false }
}

/// Standing or walking bodies another mover owns (townspeople, animals): an [`ActionBody`] doesn't walk through them
/// ([`sf_controller::block_by`]), it slides round. The host fills the list before [`ActionSystems::Move`], every tick, with
/// the bodies of the space the action bodies are in.
/// Who starts the list anew does it in [`ListOthers`]; who adds to it goes after that set.
#[derive(Resource, Clone, Debug, Default)]
pub struct OtherBodies(pub Vec<OtherBody>);

/// `FixedUpdate`, before [`ActionSystems::Move`]: [`OtherBodies`] is filled anew.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ListOthers;

/// One of the [`OtherBodies`].
#[derive(Clone, Copy, Debug)]
pub struct OtherBody {
    /// The feet.
    pub position: WorldPos,
    pub radius: f32,
}

/// Bodies nothing holds in place.
type Unheld = (Without<AwaitingGround>, Without<PhysicsHeld>);

/// Puts each [`Carried`] body where its carrier wants it.
fn carry_bodies(mut carried: Query<(&Carried, &mut ActionBody), Unheld>) {
    for (to, mut body) in &mut carried {
        body.carry(to);
    }
}

/// Bodies the mover steps: none awaits ground, is held by a physics layer or carried.
type Free = (Without<AwaitingGround>, Without<PhysicsHeld>, Without<Carried>);

/// Bodies that keep their pose ([`AwaitingGround`], [`PhysicsHeld`]).
type Holding = Or<(With<AwaitingGround>, With<PhysicsHeld>)>;

#[allow(clippy::needless_pass_by_value)]
fn move_bodies<G: GroundProbe + Resource>(
    time: Res<Time>,
    ground: Option<Res<G>>,
    rules: Option<Res<ActionRules>>,
    others: Res<OtherBodies>,
    mut mover: Local<KinematicMover>,
    mut characters: Query<(&ActionCharacter, &mut ActionBody, Option<&NoClip>), Free>,
    mut waiting: Query<&mut ActionBody, Holding>,
) {
    // Held bodies (awaiting ground, or a physics layer's) keep their pose; `prev = curr` so the drawn body doesn't lerp
    // either.
    for mut body in &mut waiting {
        body.prev = body.curr;
        body.warp_progress = body.warp_progress.map(|(_, curr)| (curr, curr));
    }
    let Some(ground) = ground else { return };
    // In `FixedUpdate` the generic clock is the fixed one.
    let dt = time.delta_secs();
    let mut bodies: Vec<_> = characters.iter_mut().collect();
    for (c, body, _) in &mut bodies {
        body.params.springs.straight = c.output.straight;
    }
    // The low bodies' own measures: they outlive the mover's inputs.
    let low: Vec<Option<MoverParams>> = bodies.iter().map(|(c, body, _)| c.output.body_height.map(|h| low_params(&body.params, h))).collect();
    let mut items: Vec<MoveInput<'_>> = Vec::with_capacity(bodies.len());
    let mut ghosts: Vec<MoveInput<'_>> = Vec::new();
    // The colliding bodies (index into `bodies`, feet before the step) for actor separation.
    let mut solid: Vec<(usize, WorldPos)> = Vec::with_capacity(bodies.len());
    for (index, (c, body, no_clip)) in bodies.iter_mut().enumerate() {
        let body = &mut **body;
        body.prev = body.curr;
        if let Some(warp) = &c.output.warp {
            place_warped(body, warp, c.output.started, dt);
            let traverses = rules.as_ref().and_then(|r| r.rules.get(c.state.mov)).is_some_and(|r| r.rule.kind == MoveKind::Traversal);
            body.traversal_to = if traverses { body.warp_target(&c.state) } else { None };
            continue;
        }
        if let Some(from) = body.warp_anchor.take() {
            body.let_go(from, &*ground);
        }
        body.warp_progress = c.output.clip.map(|clip| match body.warp_progress {
            Some((_, curr)) if !c.output.started => (curr, clip.progress),
            _ => (0.0, clip.progress),
        });
        if let Some(v) = c.output.launch {
            body.loco.launch(v);
        }
        if let Some(rise) = c.output.rise {
            // The mover takes this tick's fall off again.
            body.loco.vertical_speed = rise + body.params.gravity * dt;
        }
        let mut intent = c.output.intent;
        let root = c.output.clip.map_or(body.root, |clip| clip_root(&body.loco, &clip));
        if let Some(no_clip) = no_clip {
            body.loco.mode = MoverMode::Fly { hover: None };
            intent.desired_velocity.y = no_clip_climb(intent.desired_velocity, no_clip.look);
            ghosts.push(MoveInput { loco: &mut body.loco, intent, params: &body.params, root });
        } else {
            solid.push((index, body.loco.position));
            items.push(MoveInput { loco: &mut body.loco, intent, params: low[index].as_ref().unwrap_or(&body.params), root });
        }
    }
    mover.step_batch(&mut items, &*ground, dt);
    if !ghosts.is_empty() {
        mover.step_batch(&mut ghosts, &NoHits, dt);
    }
    drop(items);
    drop(ghosts);
    block_actors(&mut bodies, &solid);
    block_by_others(&mut bodies, &solid, &others.0);
    for (_, body, _) in &mut bodies {
        body.curr = TickPose::of(&body.loco);
    }
}

/// Actor-vs-actor blocking after the mover step (physics.md "Controller": characters aren't in
/// the world casts, `sf_physics_bevy::GROUND_LAYERS`): overlapping capsules are separated by
/// whoever walked or root-moved into the other ([`sf_controller::separate_moved`]), and the
/// corrected body loses its velocity into the other, as the mover's wall slide does. Warped and
/// no-clip bodies don't take part.
fn block_actors(bodies: &mut [(&ActionCharacter, Mut<'_, ActionBody>, Option<&NoClip>)], solid: &[(usize, WorldPos)]) {
    if solid.len() < 2 {
        return;
    }
    let positions: Vec<WorldPos> = solid.iter().map(|&(i, _)| bodies[i].1.loco.position).collect();
    let radii: Vec<f32> = solid.iter().map(|&(i, _)| bodies[i].1.params.radius).collect();
    let moved: Vec<Vec3> = solid.iter().zip(&positions).map(|(&(_, before), &after)| before.delta_f32(after)).collect();
    let mut out = vec![Vec3::ZERO; solid.len()];
    sf_controller::separate_moved(&positions, &radii, &moved, &mut out);
    for (&(i, _), fix) in solid.iter().zip(out) {
        move_back(&mut bodies[i].1.loco, fix);
    }
}

/// The same against the [`OtherBodies`], which this step doesn't move: only the action body gives way.
fn block_by_others(bodies: &mut [(&ActionCharacter, Mut<'_, ActionBody>, Option<&NoClip>)], solid: &[(usize, WorldPos)], others: &[OtherBody]) {
    for &(i, before) in solid {
        let body = &mut *bodies[i].1;
        for other in others {
            let loco = &mut body.loco;
            let fix = sf_controller::block_by(loco.position, body.params.radius, before.delta_f32(loco.position), other.position, other.radius);
            move_back(loco, fix);
        }
    }
}

/// Moves a body out of another by `fix` and takes away its velocity into it, as the mover's wall slide does.
fn move_back(loco: &mut Locomotion, fix: Vec3) {
    let len = fix.length();
    if len < 1e-6 {
        return;
    }
    let n = fix / len;
    loco.position = loco.position.offset(fix);
    loco.motion.velocity -= n * loco.motion.velocity.dot(n).min(0.0);
}

#[allow(clippy::needless_pass_by_value)]
fn interpolate(fixed: Res<Time<Fixed>>, frame: Res<Time<Virtual>>, mut bodies: Query<(&mut ActionBody, &mut Transform)>) {
    let alpha = fixed.overstep_fraction().clamp(0.0, 1.0);
    let dt = frame.delta_secs();
    for (mut body, mut transform) in &mut bodies {
        let body = &mut *body;
        let pose = body.prev.lerp(body.curr, alpha);
        let v = body.loco.motion.velocity;
        body.correction.update(&body.correction_params, Vec3::new(v.x, 0.0, v.z).length(), dt);
        transform.translation = body.frame_origin.delta_f32(pose.position) + body.correction.offset;
        transform.rotation = body.correction.rotation() * pose.rotation;
    }
}
