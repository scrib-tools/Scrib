//! Bevy glue for the Bevy-free locomotion core (`sf_controller`).
//! Spec: `docs/specs/locomotion.md` "Bevy integration: `sf_controller_bevy` as built".
//!
//! A moving character is an entity with a [`Mover`] (its saved
//! [`Locomotion`] state and [`MoverParams`]), a [`MoveIntent`] that a driver
//! writes (player input, AI, the adapter's path-walk scaffold), and
//! optionally an [`Avoider`] (it takes part in local avoidance as a reactive
//! agent). Other avoidance participants that never react (the player, the
//! camera) carry an [`AvoidObstacle`] the host keeps current.
//!
//! Gameplay runs on the fixed tick (nav.md `NV7a`; the net-ready rule: a fixed
//! tick, presentation never feeds gameplay), drawing is interpolated, the
//! same pattern as the action layer's player (`sf_action_bevy`, Bevy 0.20's
//! `physics_in_fixed_timestep`). The tick rate is the app's `Time<Fixed>`
//! (the action layer and physics set it); this crate adds none.
//!
//! 1. [`ControllerSystems::Drive`] (`FixedUpdate`): host systems write
//!    [`MoveIntent`]s (path followers, AI, scripts). Empty here.
//! 2. [`ControllerSystems::Step`] (`FixedUpdate`): one system, in the industry
//!    order (UE `CharacterMovementComponent` + RVO, Unity `NavMeshAgent`,
//!    Detour crowd: steering → avoidance → movement): ORCA
//!    ([`Avoidance::solve`]) turns every reactive agent's desired velocity
//!    into a collision-free one, then [`KinematicMover::step_batch`] moves
//!    every character with one batched probe call per stage against the
//!    ground resource `G`; each mover's pose before and after the tick is
//!    kept ([`Mover::poses`]). It runs after the physics step of the same tick
//!    (`sf_physics_bevy` orders it, `IN11b`): a character on a moving base reads
//!    the world the base has just moved to (UE based movement, Jolt
//!    `CharacterVirtual`).
//! 3. [`ControllerSystems::Interpolate`] (`RunFixedMainLoop`, after the
//!    fixed loop, once per frame): the drawn root is the previous and current
//!    tick poses blended by `Time<Fixed>::overstep_fraction` ([`TickPose`],
//!    the action layer's type), written to the `Transform`; the drawn motion
//!    since last frame goes to the feed. Dormant movers are snapped to their
//!    state (an outside owner may have moved them) and a [`Held`] one's
//!    `Transform` is left to its owner.
//! 4. [`ControllerSystems::Feed`] (`PostUpdate`, in
//!    [`AnimSystems::Probe`]): each mover's [`Animator`] gets its velocity,
//!    drawn `moved` delta and turn rate in character space, the adapter-named
//!    locomotion parameters ([`AnimParamNames`]), and per-leg ground
//!    samples (one batched probe at the graph's `probe_origins`, under the
//!    drawn root) for foot placement.
//!
//! [`AvoidObstacle`]s are written by the host at frame rate (they follow a
//! camera or the player's body) and read by the next ticks.
//!
//! The ground `G` is any [`GroundProbe`] resource (terrain heights plus the
//! static query world in a game); the host keeps it current.
//!
//! Positions: [`Mover::frame_origin`] is the world position of the
//! entity's parent frame (unrotated, unscaled), so the root `Transform` is
//! `render_position - frame_origin`. This keeps the crate free of the
//! floating-origin and streaming crates; the host sets it at spawn.

use std::marker::PhantomData;
use std::sync::{Arc, Weak};
use std::time::Instant;

use bevy_app::{App, FixedUpdate, Plugin, PostUpdate, RunFixedMainLoop, RunFixedMainLoopSystems};
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec2, Vec3};
use bevy_time::{Fixed, Time};
use bevy_transform::components::Transform;
use sf_anim_bevy::{AnimSystems, Animator};
use sf_anim_graph::{CompiledGraph, GroundSample, NodeKind, ParamId, Params, SlotId};
use sf_controller::{
    AvoidAgent, Avoidance, CharacterFrame, Gait, GroundHit, KinematicMover, MoveInput, ProbeQuery,
    RootDelta, TurnClip, TurnInput, TurnSteps,
};
pub use sf_controller::{
    AvoidParams, AvoidRole, BodyTurn, BodyTurnParams, GroundProbe, Locomotion, LocomotionIntent, MoverMode, MoverParams,
    RootMotion, SWIM_SPEED_SCALE, SurfaceId, SurfaceNames, TickPose, WaterFloor,
};
use sf_coords::WorldPos;
use sf_diag_bevy::DiagCounters;

mod way;
pub use way::{WAY_FAR, Way, WayMeter};

#[cfg(test)]
mod tests;

/// The names of the surfaces in the collision world: whoever makes collision asks it for ids, whoever reads a hit for names.
#[derive(Resource, Clone, Debug, Default)]
pub struct Surfaces(pub SurfaceNames);

/// The sets, chained within their schedules (see the crate docs).
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ControllerSystems {
    /// `FixedUpdate`: intents (host systems: path followers, AI, scripts).
    Drive,
    /// `FixedUpdate`: avoidance and the mover (the tick's gameplay state).
    Step,
    /// `RunFixedMainLoop`, after the fixed loop: interpolated drawn roots to `Transform`.
    Interpolate,
    /// `PostUpdate`, inside `AnimSystems::Probe`: the animation feed.
    Feed,
}

/// Standing or walking bodies another system moves (action-driven ones: the player, fighters): a [`Mover`] that walks into
/// one stops there or slides round, however narrow the way ([`sf_controller::block_by`]); avoidance only steers it round
/// where there is room. The host fills the list each tick before [`ControllerSystems::Step`], with the bodies of the space
/// the awake movers are in. Nobody in it is ever moved.
#[derive(Resource, Clone, Debug, Default)]
pub struct BlockingBodies(pub Vec<BlockingBody>);

/// One of the [`BlockingBodies`].
#[derive(Clone, Copy, Debug)]
pub struct BlockingBody {
    /// The feet.
    pub position: WorldPos,
    pub radius: f32,
}

/// Registers the stage over the ground resource `G`. Gizmos: feature `debug`.
pub struct SfControllerPlugin<G> {
    ground: PhantomData<fn() -> G>,
}

impl<G> Default for SfControllerPlugin<G> {
    fn default() -> Self {
        Self {
            ground: PhantomData,
        }
    }
}

impl<G: GroundProbe + Resource> Plugin for SfControllerPlugin<G> {
    fn build(&self, app: &mut App) {
        app.init_resource::<ControllerSettings>()
            .init_resource::<ControllerStats>()
            .init_resource::<BlockingBodies>()
            .configure_sets(
                FixedUpdate,
                (ControllerSystems::Drive, ControllerSystems::Step).chain(),
            )
            .configure_sets(
                RunFixedMainLoop,
                ControllerSystems::Interpolate.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop),
            )
            .configure_sets(
                PostUpdate,
                ControllerSystems::Feed.in_set(AnimSystems::Probe),
            )
            .add_systems(FixedUpdate, step::<G>.in_set(ControllerSystems::Step))
            .add_systems(
                RunFixedMainLoop,
                interpolate.in_set(ControllerSystems::Interpolate),
            )
            .add_systems(
                PostUpdate,
                feed_animators::<G>.in_set(ControllerSystems::Feed),
            )
            .add_observer(end_turn);
        // Drawn only when the app added Bevy's gizmo plugin (headless apps and
        // tests run without it).
        #[cfg(feature = "debug")]
        app.init_resource::<ControllerGizmos>().add_systems(
            PostUpdate,
            draw_movers
                .after(ControllerSystems::Feed)
                .run_if(resource_exists::<bevy_gizmos::config::GizmoConfigStore>),
        );
    }
}

// --- Components and resources ------------------------------------------------------------

/// A character moved by the kinematic mover.
#[derive(Component, Clone, Debug)]
pub struct Mover {
    pub loco: Locomotion,
    pub params: MoverParams,
    /// World position of the parent frame the entity's `Transform` is
    /// relative to (unrotated and unscaled): the host sets it at spawn.
    pub frame_origin: WorldPos,
    /// Root motion of the animation's last update (capsule-driven: default).
    pub root: RootMotion,
    /// The entity with this character's [`Animator`], if animated.
    pub animator: Option<Entity>,
    /// The intent the mover ran with last step (after avoidance).
    pub applied: LocomotionIntent,
    /// Scale of the animated body under the mover frame (race height and
    /// weight). The graph works in the unscaled skeleton space, so the feed
    /// scales its probe origins up and its samples and motion back down.
    pub body_scale: Vec3,
    /// The drawn body turns with the mover, no turn clip ([`AnimParamNames::turn_clips`]) starts or goes on: the host lines
    /// the body up with something its hands or its seat need (a clip takes longer than the mover, and the hands would reach
    /// from a body still turned away).
    pub turns_at_once: bool,
    /// Nobody steers this body: between standing animations it takes the time it needs ([`sf_anim_graph::join`], the joins
    /// that settle). The host says so; `false` at first: every blend on time.
    pub settles: bool,
    /// Measured horizontal velocity, character space, m/s: the last step's
    /// displacement over its time (after avoidance, collision and step
    /// handling), lightly smoothed. The feed gives the graph this, never the
    /// intent, so playback follows the distance actually travelled.
    pub measured: Vec3,
    /// Measured yaw rate, rad/s, positive to the left.
    pub measured_turn: f32,
    /// What the feed told the graph last (its hysteresis state).
    pub gait: FeedGait,
    /// The pose at the start and at the end of the last tick ([`Mover::poses`]).
    prev: TickPose,
    curr: TickPose,
    /// The root drawn last frame (`None` after a snap or while dormant)…
    drawn: Option<TickPose>,
    /// …and how the drawn root moved from the frame before it, in that frame's
    /// character space: the feed's `moved` (what the eye sees, never the
    /// tick's lump: 0, 1 or 2 ticks land in one frame).
    drawn_moved: RootDelta,
    /// The drawn body's lag behind the yaw while a turn clip plays (in `drawn`, never in the tick state).
    turn: BodyTurn,
    /// Whether a turn without a clip steps round.
    steps: TurnSteps,
    /// The graph parameter's value for the turn clip asked for, 0 none.
    turn_value: f32,
    /// [`Mover::carry`] moved it since the last tick.
    carried: bool,
    /// The animator (and feed generation) the dormant feed was last written to: a dormant
    /// mover's feed is constant, so it is written once, not every frame ([`feed_animators`]).
    fed_dormant: Option<(Entity, u32)>,
    way: WayMeter,
}

/// The feed's locomotion state, kept between frames for hysteresis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FeedGait {
    pub moving: bool,
    pub running: bool,
}

/// Halflife of the measured velocity's smoothing, seconds: removes the
/// spikes of step-ups and collision slides, keeps starts and stops crisp.
pub const MEASURE_HALFLIFE: f32 = 0.05;

impl Mover {
    /// How far the body as drawn is turned off the way it faces, rad about +Y (a turn in place under way).
    #[must_use]
    pub fn drawn_turn(&self) -> f32 {
        self.turn.offset()
    }

    /// Standing at `position` facing `yaw`, in a parent frame at `frame_origin`.
    pub fn new(position: WorldPos, yaw: f32, params: MoverParams, frame_origin: WorldPos) -> Self {
        let loco = Locomotion::new(position, yaw);
        let pose = TickPose::of(&loco);
        Self {
            loco,
            params,
            frame_origin,
            root: RootMotion::default(),
            animator: None,
            applied: LocomotionIntent::IDLE,
            body_scale: Vec3::ONE,
            turns_at_once: false,
            settles: false,
            measured: Vec3::ZERO,
            measured_turn: 0.0,
            gait: FeedGait::default(),
            prev: pose,
            curr: pose,
            drawn: None,
            drawn_moved: RootDelta::ZERO,
            turn: BodyTurn::default(),
            steps: TurnSteps::default(),
            turn_value: 0.0,
            carried: false,
            fed_dormant: None,
            way: WayMeter::default(),
        }
    }

    /// The tick poses the drawn root blends: at the start and at the end of
    /// the last tick that stepped this mover.
    pub fn poses(&self) -> (TickPose, TickPose) {
        (self.prev, self.curr)
    }

    /// Call after moving [`Mover::loco`] outside a tick step without drawing
    /// the way there (a teleport, a fell-out return, a hand-back): both tick
    /// poses become the current state and the feed sees no motion for it.
    pub fn snap(&mut self) {
        self.curr = TickPose::of(&self.loco);
        self.prev = self.curr;
        self.drawn = None;
        self.drawn_moved = RootDelta::ZERO;
        self.turn = BodyTurn::default();
        self.steps = TurnSteps::default();
        self.turn_value = 0.0;
        self.way = WayMeter::default();
    }

    /// The drawn body still turns in place behind the yaw (a turn clip plays, or its rest settles): a host that plays a
    /// clip once the character faces something waits for it.
    pub fn turning(&self) -> bool {
        self.turn.turning()
    }

    /// The turn clip's state ([`AnimParamNames::turn_clips`]).
    pub fn body_turn(&self) -> &BodyTurn {
        &self.turn
    }

    /// Call before the tick step, after moving [`Mover::loco`] a tick's way along a scripted path (a sit-down's root
    /// motion): the way there is drawn from the last tick's pose, as a step's own is.
    pub fn carry(&mut self) {
        self.carried = true;
    }

    /// The root as drawn last frame (before the first frame: the current state).
    pub fn drawn(&self) -> TickPose {
        self.drawn.unwrap_or_else(|| TickPose::of(&self.loco))
    }

    /// The drawn root's character-space frame: animation inputs (foot probes,
    /// stride checks) work in what is drawn, never in the tick state.
    pub fn drawn_frame(&self) -> CharacterFrame {
        self.drawn().frame()
    }

    /// How the drawn root moved since the frame before (the feed's `moved`).
    pub fn drawn_moved(&self) -> RootDelta {
        self.drawn_moved
    }

    /// Yaw (about +Y, 0 facing +Z) of a rotation's forward (+Z) axis.
    pub fn yaw_of(rotation: Quat) -> f32 {
        let f = rotation * Vec3::Z;
        f.x.atan2(f.z)
    }

    /// The root `Transform` translation and rotation for the current state.
    pub fn root_transform(&self) -> (Vec3, Quat) {
        (
            self.frame_origin.delta_f32(self.loco.render_position()),
            self.loco.render_rotation(),
        )
    }
}

/// What the character's driver wants this frame (the driver's preference;
/// avoidance changes only what the mover gets, [`Mover::applied`]).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct MoveIntent(pub LocomotionIntent);

/// Takes part in local avoidance as a reactive agent.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Avoider {
    /// Coarse rank: of two opposing agents the lower yields (`AvoidAgent::priority`).
    pub priority: f32,
    /// Direction of travel along the route (the path segment), zero: the intent's.
    pub travel: Vec3,
    /// Fastest speed avoidance may ask for (at least the intent's speed).
    pub max_speed: f32,
    /// It keeps its place while its intent stands still (a shopkeeper, a guard on post): the others go round it, as round a
    /// body without an `Avoider`. Without it a standing body steps aside for those who walk (`AvoidParams::yield_weight`).
    pub holds: bool,
}

/// Outside the host's processing range (locomotion.md "Processing range"):
/// the mover is not stepped, stands still (its velocity is zeroed when the
/// marker arrives), takes no part in avoidance, and its animator gets zero
/// motion and no ground samples. Removing the marker resumes it where it
/// stood. The host decides the range (in a streamed world: only where the
/// colliders around the character are loaded).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dormant;

/// An outside system owns this body (a ragdoll, a physics takeover, death):
/// [`Dormant`] comes with it (required), so no step and no motion or ground
/// samples in the feed, and the host's processing range must leave the mover
/// alone (never wake it, never touch its significance) until the owner
/// removes both. One concept for every owner (UE `DisableMovement` while
/// ragdolled; `PuppetMaster` disables the controller while unpinned).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(Dormant)]
pub struct Held;

/// A dead character, for good: its mover stays [`Held`] (so [`Dormant`]). Whoever lets one die inserts it. The played character's
/// own death is a cycle that ends (`sf_death_bevy::Dead`), not this.
#[derive(Component)]
#[require(Held)]
pub struct Dead;

/// A [`Held`] body whose feet still take ground samples: its owner moves it on the floor and
/// wants foot placement (a test level's clip player), and feeds the animator's `moved` itself
/// (the mover draws nothing while held). Motion inputs stay zero, as for any held body.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeldGrounded;

/// A non-reactive avoidance participant the host updates every frame (the
/// player, a camera): the others avoid it, it never yields.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct AvoidObstacle {
    pub position: WorldPos,
    pub velocity: Vec3,
    pub radius: f32,
}

/// Graph parameter names the feed writes (adapter data; `None` skips one).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnimParamNames {
    /// Bool: moving (measured speed above [`ControllerSettings::moving_speed`],
    /// until it falls below [`ControllerSettings::idle_speed`]).
    pub moving: Option<String>,
    /// Vec2: unit movement direction in the character frame, `x` right, `y` forward.
    pub direction: Option<String>,
    /// Bool: running (measured speed above [`ControllerSettings::run_speed`]
    /// until below [`ControllerSettings::run_exit`]; with no finite run
    /// speed, the applied gait is `Run` or `Sprint`).
    pub running: Option<String>,
    /// Float: yaw rate, rad/s, positive to the left.
    pub turn: Option<String>,
    /// Float: horizontal speed, m/s.
    pub speed: Option<String>,
    /// Bool: the applied intent holds a facing apart from its travel (`desired_facing`), so the graph plays its
    /// directional steps (backward, sideways) instead of the forward gait.
    pub strafing: Option<String>,
    /// Float: metres gone since the body stood, in its unscaled skeleton ([`WayMeter`]).
    pub way_gone: Option<String>,
    /// Float: minus the metres left to where a braking body comes to rest, in its unscaled skeleton; [`WAY_FAR`] while it
    /// does not brake on the ground ([`WayMeter`]).
    pub way_left: Option<String>,
    /// The graph's turn-in-place clips ([`TurnClipNames`]).
    pub turn_clips: Option<TurnClipNames>,
}

/// A graph's one-shot states for turns in place (locomotion.md "Turns, starts, stops and pivots"). A graph that lacks one
/// (no such clip for that body) turns without it; each clip's angle is its own root yaw.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TurnClipNames {
    /// Float: which state to play, 0 none.
    pub param: String,
    /// The state-machine node that holds the states.
    pub machine: String,
    /// State name (its node is one clip) and the `param` value that asks for it.
    pub states: Vec<(String, f32)>,
    /// The states a turn may start from (not a hit or a fall, which end on their own terms).
    pub from: Vec<String>,
    /// Only while this parameter has this value (the stance the clips were made for).
    pub only_while: Option<(String, f32)>,
}

/// Stage tuning.
#[derive(Resource, Clone, Debug)]
pub struct ControllerSettings {
    pub enabled: bool,
    pub avoidance: bool,
    pub avoid: AvoidParams,
    /// Longest step, s: a tick longer than this (a host with a slow fixed
    /// rate) is clamped. The tick itself is the app's `Time<Fixed>`.
    pub max_dt: f32,
    /// Measured speed above which a still character counts as moving for
    /// the graph, m/s…
    pub moving_speed: f32,
    /// …and below which a moving one stops (hysteresis: no idle/walk
    /// flicker while avoidance slows a walker down).
    pub idle_speed: f32,
    /// …or below which a moving one stops while its intent asks for no
    /// motion: it is braking, so the idle blend overlaps the velocity
    /// spring's settle instead of the loop playing at its rate floor (the
    /// stop transition fires on the stop request, as in Lyra). Keep it
    /// under `moving_speed` for hysteresis.
    pub stop_speed: f32,
    /// Measured speed above which the graph is told `running`, m/s (walk or
    /// run by the speed actually travelled; the adapter sets it between its
    /// walk and run cycles' speeds). Infinite: by the applied gait.
    pub run_speed: f32,
    /// Measured speed below which running stops.
    pub run_exit: f32,
    /// Per-leg ground probes start this far above the leg's probe origin…
    pub foot_probe_up: f32,
    /// …and reach this far below it.
    pub foot_probe_down: f32,
    /// Per-leg ground samples for foot placement (off: the graph gets none
    /// and its foot placement holds the animated pose).
    pub foot_probes: bool,
    /// Turn clips (`anim.turn.*`; played where [`AnimParamNames::turn_clips`] names them).
    pub turns: BodyTurnParams,
    pub params: AnimParamNames,
}

impl Default for ControllerSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            avoidance: true,
            avoid: AvoidParams::default(),
            max_dt: 0.1,
            moving_speed: 0.3,
            idle_speed: 0.15,
            stop_speed: 0.25,
            run_speed: f32::INFINITY,
            run_exit: f32::INFINITY,
            foot_probe_up: 0.5,
            foot_probe_down: 0.75,
            foot_probes: true,
            turns: BodyTurnParams::default(),
            params: AnimParamNames::default(),
        }
    }
}

/// Last tick's step (`avoid_us`, `move_us`, counts) and last frame's `write_us` (interpolation)
/// and `feed_us` (also counters `controller/...` with `SfDiagPlugin`; the step's add up per frame).
#[derive(Resource, Clone, Debug, Default)]
pub struct ControllerStats {
    pub movers: usize,
    pub reactive: usize,
    pub obstacles: usize,
    pub avoid_us: f32,
    pub move_us: f32,
    pub write_us: f32,
    pub feed_us: f32,
    pub foot_probes: usize,
}

// --- Step ---------------------------------------------------------------------------------

/// Reused buffers of the step system.
#[derive(Default)]
struct StepScratch {
    mover: KinematicMover,
    avoidance: Avoidance,
    agents: Vec<AvoidAgent>,
    out: Vec<Vec3>,
    intents: Vec<LocomotionIntent>,
}

/// One fixed tick of every awake mover (`FixedUpdate`; there the generic
/// clock is the fixed one, so `dt` is the tick). Gameplay state only: the
/// `Transform` is written by [`interpolate`].
#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::needless_pass_by_value
)]
fn step<G: GroundProbe + Resource>(
    time: Res<Time>,
    settings: Res<ControllerSettings>,
    ground: Option<Res<G>>,
    mut stats: ResMut<ControllerStats>,
    counters: Option<Res<DiagCounters>>,
    mut scratch: Local<StepScratch>,
    mut movers: Query<(&mut Mover, &MoveIntent, Option<&Avoider>), Without<Dormant>>,
    mut sleeping: Query<&mut Mover, (With<Dormant>, Added<Dormant>)>,
    obstacles: Query<&AvoidObstacle>,
    blocking: Res<BlockingBodies>,
) {
    // Newly dormant movers stop where they stand.
    for mut m in &mut sleeping {
        m.loco.motion.velocity = Vec3::ZERO;
        m.loco.motion.acceleration = Vec3::ZERO;
        m.loco.motion.angular_velocity = 0.0;
        std::mem::take(&mut m.loco.moved);
        m.applied = LocomotionIntent::IDLE;
        m.measured = Vec3::ZERO;
        m.measured_turn = 0.0;
        m.gait = FeedGait::default();
    }
    let dt = time.delta_secs().min(settings.max_dt);
    let Some(ground) = ground else { return };
    if !settings.enabled || dt <= 0.0 {
        return;
    }
    let StepScratch {
        mover,
        avoidance,
        agents,
        out,
        intents,
    } = &mut *scratch;
    let mut items: Vec<_> = movers.iter_mut().collect();
    intents.clear();
    intents.extend(items.iter().map(|(_, intent, _)| intent.0));

    // Avoidance: every mover is an agent (reactive with an `Avoider`), then the obstacles.
    let t0 = Instant::now();
    let mut reactive = 0;
    if settings.avoidance && !items.is_empty() {
        agents.clear();
        for (m, intent, avoider) in &items {
            let preferred = intent.0.desired_velocity;
            let stands = preferred.with_y(0.0).length() < settings.avoid.idle_speed;
            let (role, priority, travel, max_speed) = match avoider.filter(|a| !(a.holds && stands)) {
                Some(a) => {
                    reactive += 1;
                    (
                        AvoidRole::Reactive,
                        a.priority,
                        a.travel,
                        a.max_speed.max(preferred.length()),
                    )
                }
                None => (AvoidRole::NonReactive, 0.0, Vec3::ZERO, preferred.length()),
            };
            agents.push(AvoidAgent {
                position: m.loco.position,
                velocity: m.loco.motion.velocity,
                preferred,
                radius: m.params.radius,
                max_speed,
                role,
                priority,
                travel,
            });
        }
        for o in &obstacles {
            agents.push(AvoidAgent {
                position: o.position,
                velocity: o.velocity,
                preferred: o.velocity,
                radius: o.radius,
                max_speed: o.velocity.length(),
                role: AvoidRole::NonReactive,
                priority: f32::MAX,
                travel: Vec3::ZERO,
            });
        }
        out.clear();
        out.resize(agents.len(), Vec3::ZERO);
        avoidance.solve(agents, &settings.avoid, dt, out);
        for (i, (_, _, avoider)) in items.iter().enumerate() {
            if avoider.is_some() {
                intents[i].desired_velocity = out[i];
            }
        }
    }
    let avoid_us = micros(t0);

    // The mover: one batch, one probe call per stage. The tick starts from
    // the state as it is (an outside write since the last tick included).
    let t1 = Instant::now();
    for (m, _, _) in &mut items {
        m.prev = if std::mem::take(&mut m.carried) { m.curr } else { TickPose::of(&m.loco) };
    }
    {
        let mut inputs: Vec<MoveInput<'_>> = items
            .iter_mut()
            .zip(intents.iter())
            .map(|((m, _, _), intent)| {
                let Mover {
                    loco,
                    params,
                    root,
                    applied,
                    ..
                } = &mut **m;
                *applied = *intent;
                MoveInput {
                    loco,
                    intent: *intent,
                    params,
                    root: *root,
                }
            })
            .collect();
        mover.step_batch(&mut inputs, &*ground, dt);
    }
    for (m, _, _) in &mut items {
        block(m, &blocking.0);
    }
    let move_us = micros(t1);

    // Measured motion: what the step actually did, in the new frame.
    let keep = 0.5f32.powf(dt / MEASURE_HALFLIFE);
    for (m, _, _) in &mut items {
        let moved = m.loco.moved;
        let raw = Quat::from_rotation_y(-moved.yaw) * moved.translation / dt;
        let raw = if raw.is_finite() {
            raw.with_y(0.0)
        } else {
            Vec3::ZERO
        };
        let turn = if moved.yaw.is_finite() {
            moved.yaw / dt
        } else {
            0.0
        };
        m.measured = raw.lerp(m.measured, keep);
        m.measured_turn = turn + (m.measured_turn - turn) * keep;
        m.curr = TickPose::of(&m.loco);
    }

    *stats = ControllerStats {
        movers: items.len(),
        reactive,
        obstacles: obstacles.iter().len(),
        avoid_us,
        move_us,
        write_us: stats.write_us,
        feed_us: stats.feed_us,
        foot_probes: stats.foot_probes,
    };
    if let Some(c) = counters {
        let ms = sf_diag_bevy::sf_diag::unit::MS;
        c.add_named("controller/avoid/ms", ms, f64::from(avoid_us) / 1000.0);
        c.add_named("controller/move/ms", ms, f64::from(move_us) / 1000.0);
        #[allow(clippy::cast_precision_loss)]
        c.set_named(
            "controller/movers/count",
            sf_diag_bevy::sf_diag::unit::COUNT,
            items.len() as f64,
        );
    }
}

/// Takes a mover's step back out of the bodies it walked into, and its velocity into them. Feet and measured speed follow.
fn block(m: &mut Mover, bodies: &[BlockingBody]) {
    let before = m.prev;
    for other in bodies {
        let moved = before.position.delta_f32(m.loco.position);
        let fix = sf_controller::block_by(m.loco.position, m.params.radius, moved, other.position, other.radius);
        let len = fix.length();
        if len < 1e-6 {
            continue;
        }
        let n = fix / len;
        m.loco.position = m.loco.position.offset(fix);
        m.loco.motion.velocity -= n * m.loco.motion.velocity.dot(n).min(0.0);
        m.loco.moved.translation += before.rotation.inverse() * fix;
    }
}

fn micros(since: Instant) -> f32 {
    since.elapsed().as_secs_f32() * 1e6
}

// --- Interpolation ------------------------------------------------------------------------

/// Once per frame after the fixed loop: each awake mover is drawn at its tick
/// poses blended by `overstep_fraction` (presentation only: reads the tick
/// state, never writes it). A dormant mover is snapped to its state each frame
/// (an outside owner may move it: a ragdoll get-up, a hand-back), so it wakes
/// without a slide; a [`Held`] one's `Transform` belongs to its owner.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn interpolate(
    fixed: Res<Time<Fixed>>,
    time: Res<Time>,
    settings: Res<ControllerSettings>,
    mut graphs: Local<TurnGraphs>,
    mut stats: ResMut<ControllerStats>,
    counters: Option<Res<DiagCounters>>,
    animators: Query<&Animator>,
    mut movers: Query<(&mut Mover, &mut Transform, Has<Dormant>, Has<Held>)>,
) {
    let t0 = Instant::now();
    let alpha = fixed.overstep_fraction().clamp(0.0, 1.0);
    if settings.is_changed() {
        graphs.0.clear();
    }
    for (mut m, mut t, dormant, held) in &mut movers {
        let m = &mut *m;
        let pose = if dormant {
            m.snap();
            if held {
                continue;
            }
            m.curr
        } else {
            let mut pose = m.prev.lerp(m.curr, alpha);
            turn_body(m, &pose, &settings, &mut graphs, &animators, time.delta_secs());
            if m.turn.offset() != 0.0 {
                pose.rotation = Quat::from_rotation_y(m.turn.offset()) * pose.rotation;
            }
            pose
        };
        m.drawn_moved = m
            .drawn
            .map_or(RootDelta::ZERO, |last| last.frame().delta_to(&pose.frame()));
        m.drawn = (!dormant).then_some(pose);
        let translation = m.frame_origin.delta_f32(pose.position);
        if t.translation != translation || t.rotation != pose.rotation {
            t.translation = translation;
            t.rotation = pose.rotation;
        }
    }
    stats.write_us = micros(t0);
    if let Some(c) = counters {
        c.add_named(
            "controller/write/ms",
            sf_diag_bevy::sf_diag::unit::MS,
            f64::from(stats.write_us) / 1000.0,
        );
    }
}

// --- Turn clips ---------------------------------------------------------------------------

/// One graph's turn clips ([`TurnClipNames`] resolved).
struct TurnGraph {
    graph: Weak<CompiledGraph>,
    param: Option<ParamId>,
    machine: u32,
    only_while: Option<(ParamId, f32)>,
    /// What [`BodyTurn`] chooses from, and beside each its state, player node, clip and parameter value.
    clips: Vec<TurnClip>,
    states: Vec<(usize, u32, usize, f32)>,
    from: Vec<usize>,
}

/// [`TurnGraph`]s by graph, resolved once each (as [`FeedParamIds`]).
#[derive(Default)]
struct TurnGraphs(Vec<TurnGraph>);

impl TurnGraphs {
    fn of(&mut self, a: &Animator, names: &TurnClipNames) -> &TurnGraph {
        let graph = &a.asset.graph;
        let ptr = Arc::as_ptr(graph);
        if let Some(i) = self.0.iter().position(|g| std::ptr::eq(g.graph.as_ptr(), ptr)) {
            return &self.0[i];
        }
        self.0.retain(|g| g.graph.strong_count() > 0);
        let mut out = TurnGraph {
            graph: Arc::downgrade(graph),
            param: graph.param(&names.param),
            machine: 0,
            only_while: names.only_while.as_ref().and_then(|(p, v)| graph.param(p).map(|id| (id, *v))),
            clips: Vec::new(),
            states: Vec::new(),
            from: Vec::new(),
        };
        if let Some(machine) = graph.node(&names.machine)
            && let NodeKind::StateMachine(m) = &graph.nodes[machine as usize].kind
            && out.param.is_some()
        {
            out.machine = machine;
            out.from = m.states.iter().enumerate().filter(|(_, s)| names.from.contains(&s.name)).map(|(i, _)| i).collect();
            for (name, value) in &names.states {
                let Some((i, state)) = m.states.iter().enumerate().find(|(_, s)| s.name == *name) else { continue };
                let NodeKind::Player(def) = &graph.nodes[state.node as usize].kind else { continue };
                let Some(slot) = def.lanes.first().map(|&l| usize::from(l)) else { continue };
                let Some(clip) = a.asset.clips.get(slot) else { continue };
                let yaw = clip.root_at(clip.duration).1;
                // A clip that turns by nothing can't pay an offset back.
                if yaw.abs() > 0.1 {
                    out.clips.push(TurnClip { yaw, duration: clip.duration });
                    out.states.push((i, state.node, slot, *value));
                }
            }
        }
        self.0.push(out);
        self.0.last().expect("pushed")
    }
}

/// The drawn body's turn in place this frame ([`BodyTurn`]): reads the mover's tick state and the graph's playhead, writes
/// only the offset.
fn turn_body(m: &mut Mover, pose: &TickPose, settings: &ControllerSettings, graphs: &mut TurnGraphs, animators: &Query<&Animator>, dt: f32) {
    let Some(names) = &settings.params.turn_clips else { return };
    let (yaw, goal) = (Mover::yaw_of(pose.rotation), m.loco.motion.facing_goal);
    let drawn = m.drawn.map_or(yaw, |d| Mover::yaw_of(d.rotation));
    if m.turn.idle(drawn, goal, &settings.turns) {
        return;
    }
    let Some(a) = m.animator.and_then(|e| animators.get(e).ok()) else {
        // Nothing draws it: nothing is left to turn (a host waiting for the turn's end goes on).
        m.turn = BodyTurn::default();
        m.turn_value = 0.0;
        return;
    };
    let g = graphs.of(a, names);
    let state = a.instance.current_state(g.machine);
    let playing = g.states.iter().position(|s| Some(s.0) == state).and_then(|i| {
        let (lanes, _) = a.instance.player(g.states[i].1)?;
        Some((i, lanes.first()?.0))
    });
    let slots = u16::try_from(a.asset.graph.slots.len()).unwrap_or(0);
    let stands = !m.turns_at_once
        && m.applied.desired_velocity.length_squared() < 1e-6
        && m.measured.length() <= settings.stop_speed
        && m.loco.mode == MoverMode::Ground
        && (playing.is_some() || state.is_some_and(|s| g.from.contains(&s)))
        && g.only_while.is_none_or(|(p, v)| (a.instance.params.get(p)[0] - v).abs() < 0.5)
        // A clip in a slot (a gesture, an attack, a use) owns the body.
        && (0..slots).all(|s| a.instance.montage(SlotId(s)).is_none());
    let input = TurnInput { yaw, drawn, goal, stands, clips: &g.clips, playing, dt };
    m.turn.step(&input, |c, t| a.asset.clips[g.states[c].2].root_at(t).1, &settings.turns);
    m.turn_value = m.turn.clip().map_or(0.0, |c| g.states[c].3);
}

/// A mover taken off a body in the middle of a turn (a fight's action body takes over): nobody feeds the turn parameter from
/// here on, so it goes back to none, and the feet let go. Its joins are the new host's to time.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn end_turn(removed: On<Remove<Mover>>, settings: Res<ControllerSettings>, movers: Query<&Mover>, mut animators: Query<&mut Animator>) {
    let Some(mut a) = movers.get(removed.entity).ok().and_then(|m| m.animator).and_then(|e| animators.get_mut(e).ok()) else { return };
    a.drive.settles = false;
    let Some(names) = &settings.params.turn_clips else { return };
    if a.set_float(&names.param, 0.0) {
        a.drive.clip_yaw = 0.0;
        a.drive.hold_feet = false;
        a.drive.release_feet = true;
    }
}

// --- Animation feed -----------------------------------------------------------------------

/// The graph-facing summary of one mover's last step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FeedValues {
    /// Velocity in character space.
    pub velocity: Vec3,
    pub speed: f32,
    pub moving: bool,
    /// Unit direction, `x` right, `y` forward (forward when still).
    pub direction: Vec2,
    pub running: bool,
    pub turn: f32,
}

impl FeedValues {
    /// From the mover's measured motion ([`Mover::measured`]), with the
    /// moving and running thresholds' hysteresis against `last`.
    pub fn of(mover: &Mover, settings: &ControllerSettings, last: FeedGait) -> Self {
        let braking = mover.applied.desired_velocity.length_squared() < 1e-6;
        Self::measured(
            mover.measured,
            mover.measured_turn,
            braking,
            mover.applied.gait,
            settings,
            last,
        )
    }

    /// From a measured character-space `velocity` and `turn` rate of any
    /// host (an action-layer body measures its drawn root): `braking` when
    /// the intent asks for no motion, `gait` the applied one.
    pub fn measured(
        velocity: Vec3,
        turn: f32,
        braking: bool,
        gait: Gait,
        settings: &ControllerSettings,
        last: FeedGait,
    ) -> Self {
        let flat = Vec2::new(-velocity.x, velocity.z);
        let speed = flat.length();
        let moving = speed
            > match (last.moving, braking) {
                (false, _) => settings.moving_speed,
                (true, false) => settings.idle_speed,
                (true, true) => settings.stop_speed.max(settings.idle_speed),
            };
        let direction = if speed > 1e-3 { flat / speed } else { Vec2::Y };
        let running = moving
            && if settings.run_speed.is_finite() {
                speed
                    > if last.running {
                        settings.run_exit
                    } else {
                        settings.run_speed
                    }
            } else {
                matches!(gait, Gait::Run | Gait::Sprint)
            };
        Self {
            velocity,
            speed,
            moving,
            direction,
            running,
            turn,
        }
    }

    pub fn gait(&self) -> FeedGait {
        FeedGait {
            moving: self.moving,
            running: self.running,
        }
    }
}

/// Where the feet of `a` are, as drawn: for each leg that carries (its place in the graph's list of legs) the world place of its sole,
/// for a character drawn at `frame` with body `scale`. Nothing for one that is far enough away to have no pose.
pub fn drawn_feet(a: &Animator, frame: CharacterFrame, scale: Vec3) -> impl Iterator<Item = (usize, WorldPos)> + '_ {
    let legs = if a.output.posed { a.asset.graph.legs.as_slice() } else { &[] };
    legs.iter().enumerate().filter(|(_, leg)| leg.support).map(move |(i, leg)| {
        let sole = a.output.model.translation(usize::from(leg.effector())) - Vec3::Y * leg.sole;
        (i, frame.to_world(sole * scale))
    })
}

/// One frame's per-leg ground probes for foot placement, batched over every
/// character that queues into it (locomotion.md "Ground probes": one probe
/// call per stage per frame). The walkers' feed and any host feed (the
/// player's) share it, so every animated character's ground samples come
/// from the same probe, origins and frame conversion:
///
/// 1. [`FootProbes::clear`], then per character [`FootProbes::queue`] (or
///    [`FootProbes::drop_samples`] while foot placement must not run);
/// 2. [`FootProbes::probe`] against the ground resource, once;
/// 3. per queued span ([`FootProbes::spans`]), [`FootProbes::write`] into
///    that character's [`Animator`].
///
/// Probes start at the graph's last output `probe_origins` (UE Foot
/// Placement / Leg IK traces from the animated feet), in the frame the
/// character is **drawn** in (a fixed-tick body: its interpolated root), and
/// scaled by the body's scale (the graph works in the unscaled skeleton).
#[derive(Default)]
pub struct FootProbes {
    queries: Vec<ProbeQuery>,
    hits: Vec<Option<GroundHit>>,
    /// Per-leg probe origins of one character, scaled to its frame.
    origins: Vec<Vec3>,
    spans: Vec<ProbeSpan>,
}

/// One character's probes in a [`FootProbes`] batch.
#[derive(Clone, Copy, Debug)]
pub struct ProbeSpan {
    /// The entity carrying the character's [`Animator`].
    pub animator: Entity,
    first: usize,
    count: usize,
    frame: CharacterFrame,
    scale: Vec3,
}

impl FootProbes {
    /// Starts a new frame's batch (keeps the buffers).
    pub fn clear(&mut self) {
        self.queries.clear();
        self.spans.clear();
    }

    /// Probes queued so far.
    pub fn len(&self) -> usize {
        self.queries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queries.is_empty()
    }

    /// Clears `a`'s ground samples: its foot placement fades out and holds
    /// the animated pose (A/B off, a dormant character, a move that owns
    /// the body).
    pub fn drop_samples(a: &mut Animator) {
        a.drive.ground.fill(None);
    }

    /// Queues `a`'s per-leg probes (at its last output's `probe_origins`)
    /// under the character drawn at `frame` with body `scale`, reaching
    /// `settings.foot_probe_up` above and `foot_probe_down` below each
    /// origin (scaled by the body's height). A graph without legs queues
    /// nothing. The samples land at [`FootProbes::write`].
    pub fn queue(
        &mut self,
        animator: Entity,
        a: &Animator,
        frame: CharacterFrame,
        scale: Vec3,
        settings: &ControllerSettings,
    ) {
        let legs = a.output.probe_origins.len().min(a.drive.ground.len());
        if legs == 0 {
            return;
        }
        let first = self.queries.len();
        self.origins.clear();
        self.origins.extend(
            a.output.probe_origins[..legs]
                .iter()
                .map(|&o| o * scale),
        );
        self.queries.extend(frame.foot_queries(
            &self.origins,
            settings.foot_probe_up * scale.y,
            settings.foot_probe_down * scale.y,
        ));
        self.spans.push(ProbeSpan {
            animator,
            first,
            count: legs,
            frame,
            scale,
        });
    }

    /// Runs every queued probe in one batched call.
    pub fn probe(&mut self, ground: &impl GroundProbe) {
        self.hits.clear();
        self.hits.resize(self.queries.len(), None);
        if !self.queries.is_empty() {
            ground.probe(&self.queries, &mut self.hits);
        }
    }

    /// The characters queued this frame.
    pub fn spans(&self) -> &[ProbeSpan] {
        &self.spans
    }

    /// Writes `span`'s hits (after [`FootProbes::probe`]) as `a`'s ground
    /// samples in its unscaled character space; a miss is `None`.
    pub fn write(&self, span: &ProbeSpan, a: &mut Animator) {
        let Some(hits) = self.hits.get(span.first..span.first + span.count) else {
            return;
        };
        let inv = span.scale.recip();
        for (slot, hit) in a.drive.ground.iter_mut().zip(hits) {
            *slot = hit.as_ref().map(|h| {
                let (point, normal) = span.frame.ground_sample(h);
                // Points scale by 1/s; normals by the inverse transpose, s.
                GroundSample {
                    point: point * inv,
                    normal: (normal * span.scale).normalize_or(Vec3::Y),
                }
            });
        }
    }
}

/// The fed parameters' ids in one compiled graph ([`AnimParamNames`] resolved).
#[derive(Clone, Copy, Debug, Default)]
struct FedParams {
    moving: Option<ParamId>,
    direction: Option<ParamId>,
    running: Option<ParamId>,
    turn: Option<ParamId>,
    speed: Option<ParamId>,
    strafing: Option<ParamId>,
    turn_clip: Option<ParamId>,
    way_gone: Option<ParamId>,
    way_left: Option<ParamId>,
}

impl FedParams {
    /// Writes one mover's values to the parameters its graph has.
    fn write(self, params: &mut Params, v: FeedValues, turn_clip: f32, strafing: bool, way: Way) {
        for (id, on) in [(self.moving, v.moving), (self.running, v.running), (self.strafing, strafing)] {
            if let Some(id) = id {
                params.set_bool(id, on);
            }
        }
        if let Some(id) = self.direction {
            params.set_vec2(id, v.direction);
        }
        let floats = [(self.turn, v.turn), (self.turn_clip, turn_clip), (self.speed, v.speed), (self.way_gone, way.gone), (self.way_left, way.left)];
        for (id, value) in floats {
            if let Some(id) = id {
                params.set_float(id, value);
            }
        }
    }
}

/// [`AnimParamNames`] resolved once per compiled graph, not per mover and frame: a name lookup
/// scans the graph's parameter list (50 names in a humanoid graph), and every mover's animator
/// shares one of a few graphs. Graphs are held weakly, so a dropped graph's address is never
/// reused while it is listed (a re-baked graph is a new `Arc`, hence a new entry).
/// `generation` counts settings changes (a dormant mover's feed is rewritten after one).
#[derive(Default)]
struct FeedParamIds {
    graphs: Vec<(Weak<CompiledGraph>, FedParams)>,
    generation: u32,
}

impl FeedParamIds {
    fn of(&mut self, graph: &Arc<CompiledGraph>, names: &AnimParamNames) -> FedParams {
        let ptr = Arc::as_ptr(graph);
        if let Some((_, ids)) = self.graphs.iter().find(|(w, _)| std::ptr::eq(w.as_ptr(), ptr)) {
            return *ids;
        }
        self.graphs.retain(|(w, _)| w.strong_count() > 0);
        let id = |name: &Option<String>| name.as_deref().and_then(|n| graph.param(n));
        let ids = FedParams {
            moving: id(&names.moving),
            direction: id(&names.direction),
            running: id(&names.running),
            turn: id(&names.turn),
            speed: id(&names.speed),
            strafing: id(&names.strafing),
            way_gone: id(&names.way_gone),
            way_left: id(&names.way_left),
            turn_clip: names.turn_clips.as_ref().and_then(|t| graph.param(&t.param)),
        };
        self.graphs.push((Arc::downgrade(graph), ids));
        ids
    }
}

/// Whether a mover stands or walks: a body leans over its feet (`AnimDrive::sway`), not while it falls, swims or flies.
fn on_feet(m: &Mover) -> bool {
    m.loco.mode == MoverMode::Ground && (m.loco.grounded.is_some() || m.loco.traversing)
}

#[allow(clippy::needless_pass_by_value)]
fn feed_animators<G: GroundProbe + Resource>(
    settings: Res<ControllerSettings>,
    ground: Option<Res<G>>,
    mut stats: ResMut<ControllerStats>,
    counters: Option<Res<DiagCounters>>,
    (mut probes, mut param_ids): (Local<FootProbes>, Local<FeedParamIds>),
    mut movers: Query<(&mut Mover, Has<Dormant>, Has<HeldGrounded>)>,
    mut animators: Query<&mut Animator>,
) {
    let t0 = Instant::now();
    probes.clear();
    if settings.is_changed() {
        param_ids.graphs.clear();
        param_ids.generation = param_ids.generation.wrapping_add(1);
    }
    let names = &settings.params;
    let generation = param_ids.generation;
    for (mut m, dormant, grounded) in &mut movers {
        let Some(entity) = m.animator else { continue };
        // A dormant mover off the ground probes feeds constants (no motion, idle parameters, no
        // ground samples) once its drawn root stopped moving: written to this animator once, they
        // are not rewritten every frame (perf pass 2026-12-06: ~540 of the Balmora walk's ~560
        // movers are dormant; touching each one's animator cost ~0.3 ms a frame).
        let settled = dormant && !grounded && m.drawn_moved == RootDelta::ZERO;
        if settled && m.fed_dormant == Some((entity, generation)) {
            continue;
        }
        let Ok(mut animator) = animators.get_mut(entity) else {
            continue;
        };
        m.fed_dormant = settled.then_some((entity, generation));
        let ids = param_ids.of(&animator.asset.graph, names);
        let mut v = FeedValues::of(&m, &settings, m.gait);
        if dormant {
            v = FeedValues {
                velocity: Vec3::ZERO,
                speed: 0.0,
                moving: false,
                direction: Vec2::Y,
                running: false,
                turn: 0.0,
            };
        }
        // A turn clip turns the drawn body itself: no turn loop for the yaw rate under it.
        if m.turn.clip().is_some() {
            v.turn = 0.0;
        }
        // Nor for what is left of one as the body stops or sets off (the rate still bends the spine).
        let (yaw, goal) = (Mover::yaw_of(m.drawn().rotation), m.loco.motion.facing_goal);
        let stands = !v.moving && m.applied.desired_velocity.length_squared() < 1e-6;
        let steps = m.steps.step(yaw, goal, stands, &settings.turns);
        m.gait = v.gait();
        // Mover space -> the body's unscaled skeleton space.
        let inv = m.body_scale.recip();
        let way = if dormant {
            m.way = WayMeter::default();
            Way::default()
        } else {
            let wants = m.applied.desired_velocity.length_squared() >= 1e-6;
            let m = &mut *m;
            let drawn = (m.drawn().position, m.drawn_moved);
            m.way.step(&m.loco, &m.params, drawn, (wants, v.moving), inv)
        };
        let a = &mut *animator;
        a.drive.velocity = v.velocity * inv;
        let drawn = m.drawn_frame();
        a.drive.acceleration = if dormant {
            Vec3::ZERO
        } else {
            drawn.dir_to_local(m.loco.motion.acceleration) * inv
        };
        a.drive.turn_rate = v.turn;
        // The mover stands up to a tick ahead of the drawn root; the strides are fitted anew each update, so it does not matter.
        let level = f32::midpoint(inv.x, inv.z);
        a.drive.stop = m.applied.stop.filter(|_| !dormant).map(|s| (s.way * level, s.coast * level));
        // The drawn root's motion this frame (smooth at any frame rate, unlike
        // the tick's), composed until the graph's next update consumes it (A2
        // updates every other frame, AN-1); zero while dormant and after a snap.
        let mut moved = m.drawn_moved;
        moved.translation *= inv;
        a.drive.moved = a.drive.moved.then(moved);
        a.drive.clip_yaw += m.turn.clip_yaw();
        a.drive.hold_feet |= m.turn.holds_feet();
        a.drive.release_feet |= m.turn.gave_up();
        a.drive.settles = m.settles;
        a.drive.sway = f32::from(on_feet(&m));
        let turn = if v.moving || steps { v.turn } else { 0.0 };
        let strafing = !dormant && m.applied.desired_facing.is_some();
        ids.write(&mut a.instance.params, FeedValues { turn, ..v }, m.turn_value, strafing, way);
        if (dormant && !grounded) || !settings.foot_probes {
            FootProbes::drop_samples(a);
        } else if ground.is_some() {
            probes.queue(entity, a, drawn, m.body_scale, &settings);
        }
    }
    if let (Some(ground), false) = (ground, probes.is_empty()) {
        probes.probe(&*ground);
        for span in probes.spans() {
            if let Ok(mut animator) = animators.get_mut(span.animator) {
                probes.write(span, &mut animator);
            }
        }
    }
    stats.feed_us = micros(t0);
    stats.foot_probes = probes.len();
    if let Some(c) = counters {
        c.add_named(
            "controller/feed/ms",
            sf_diag_bevy::sf_diag::unit::MS,
            f64::from(stats.feed_us) / 1000.0,
        );
    }
}

// --- Gizmos -------------------------------------------------------------------------------

/// Trajectory and capsule gizmos (feature `debug`), relative to a world
/// position the host sets to the render origin.
#[cfg(feature = "debug")]
#[derive(Resource, Clone, Debug, Default)]
pub struct ControllerGizmos {
    pub enabled: bool,
    /// World position of the render origin (floating origin), so gizmos land
    /// in render space.
    pub origin: WorldPos,
}

#[cfg(feature = "debug")]
#[allow(clippy::needless_pass_by_value)]
fn draw_movers(
    settings: Res<ControllerGizmos>,
    movers: Query<&Mover>,
    mut gizmos: bevy_gizmos::gizmos::Gizmos,
) {
    use bevy_color::Color;
    if !settings.enabled {
        return;
    }
    let walk = Color::srgb(0.2, 0.9, 0.3);
    let path = Color::srgb(0.95, 0.8, 0.2);
    let air = Color::srgb(0.9, 0.2, 0.2);
    for m in &movers {
        let feet = settings.origin.delta_f32(m.drawn().position);
        let color = if m.loco.grounded.is_some() { walk } else { air };
        let iso = bevy_math::Isometry3d::from_translation(feet + Vec3::Y * 0.02);
        gizmos.circle(
            bevy_math::Isometry3d::new(
                iso.translation,
                Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
            ),
            m.params.radius,
            color,
        );
        gizmos.arrow(
            feet + Vec3::Y * 0.05,
            feet + Vec3::Y * 0.05 + m.loco.motion.velocity,
            color,
        );
        let mut prev = feet;
        for p in &m.loco.trajectory {
            let at = feet + p.offset;
            gizmos.line(prev + Vec3::Y * 0.05, at + Vec3::Y * 0.05, path);
            prev = at;
        }
    }
}
