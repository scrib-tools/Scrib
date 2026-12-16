//! Thin Bevy shell for the player camera (`docs/specs/camera.md`, slice D1). The rig math lives
//! in `sf_camera`; this crate schedules it and moves the Bevy camera.
//!
//! A player camera is a camera entity with a [`PlayerCamera`] naming the character it follows
//! (an `sf_action_bevy::ActionBody`). Per frame:
//! 1. `PreUpdate`: `bevy_enhanced_input` evaluates the [`CameraAction`]s on the player's
//!    `PlayerControls` context.
//! 2. `RunFixedMainLoop`, [`CameraSystems::Look`] (before the fixed loop, after
//!    `ActionSystems::Gather`): the followed character's move writes its first-person look
//!    limits (`MoveRule.look` while committed, centred on the body's yaw), then look input,
//!    zoom, view toggle and shoulder swap; the player's look (free, first-person limited, or
//!    eased onto a [`LockOn`] target) goes into the sampler as the next commands' `view`, so
//!    gameplay (and a co-op host) sees the limited look the player has, and the move stick is
//!    resolved against the look's yaw (camera-relative movement). Shake, framing and push-in
//!    never reach the look.
//! 3. The fixed ticks and `ActionSystems::Interpolate` draw the body.
//! 4. `PostUpdate`, [`CameraSystems::Rig`] (before transform propagation and `big_space`'s
//!    recentering): the orbit rig on the drawn (interpolated) body, the arm's sphere cast
//!    through the ground probe resource `G` (the mover's statics: same collision as gameplay),
//!    trauma shake from [`CameraShake`] messages, and the camera's `Transform`, plus its
//!    `CellCoord` when it sits on a `big_space` grid.

mod input;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_mantle;

use std::marker::PhantomData;

use bevy_app::{App, Plugin, PostUpdate, RunFixedMainLoop, RunFixedMainLoopSystems};
use bevy_ecs::prelude::*;
use bevy_ecs::relationship::RelationshipTarget;
use bevy_ecs::system::SystemParam;
use bevy_enhanced_input::prelude::{ActionEvents, ActionValue, Actions};
use bevy_math::{IVec3, Quat, Vec2, Vec3};
use bevy_time::{Real, Time, Virtual};
use bevy_transform::TransformSystems;
use bevy_transform::components::Transform;
use big_space::prelude::{BigSpaceSystems, CellCoord};
use sf_action::{Mode, ViewDir};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionRules, ActionSystems, PlayerAction, PlayerControls, PlayerInput};
use sf_camera::{
    ArmCollision, CollisionParams, ComfortSettings, FirstPersonLook, LockParams, Look, LookLimits, OrbitParams, OrbitRig,
    RecentreParams, RigMode, ShakeParams, Shot, Shoulder, TraumaShake, ViewChoice, ViewKick, frame_shot, locked_look, recentre_behind,
};
use sf_controller::{GroundHit, GroundProbe, ProbeQuery};
use sf_coords::WorldPos;

pub use input::{CameraAction, CameraLook, CameraSwapShoulder, CameraToggleView, CameraZoom, spawn_camera_actions};

/// The shell's sets (see the crate docs).
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CameraSystems {
    /// `RunFixedMainLoop`, before the fixed loop: the player's look into the sampler.
    Look,
    /// `PostUpdate`: the rig, collision and shake to the camera's transform.
    Rig,
}

/// The player camera. `G` is the ground probe resource the arm is cast against (the same one
/// `sf_action_bevy::SfActionPlugin<G>` moves characters on). Needs `SfActionPlugin`; with
/// `EnhancedInputPlugin` and `ActionInputPlugin`, look input comes from [`CameraAction`]s.
pub struct SfCameraPlugin<G> {
    _ground: PhantomData<fn() -> G>,
}

impl<G> Default for SfCameraPlugin<G> {
    fn default() -> Self {
        Self { _ground: PhantomData }
    }
}

impl<G: GroundProbe + Resource> Plugin for SfCameraPlugin<G> {
    fn build(&self, app: &mut App) {
        app.add_message::<CameraShake>()
            .configure_sets(
                RunFixedMainLoop,
                CameraSystems::Look.in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop).after(ActionSystems::Gather),
            )
            .configure_sets(
                PostUpdate,
                CameraSystems::Rig.before(TransformSystems::Propagate).before(BigSpaceSystems::RecenterLargeTransforms),
            )
            .add_systems(RunFixedMainLoop, (follow_move_look, update_look).chain().in_set(CameraSystems::Look))
            .add_systems(PostUpdate, update_rig::<G>.in_set(CameraSystems::Rig));
        #[cfg(feature = "projection")]
        app.add_systems(PostUpdate, apply_fov.in_set(CameraSystems::Rig).after(update_rig::<G>));
    }
}

/// Camera shake: every player camera takes `trauma` (0..1, saturating; the comfort settings
/// scale or mute it). Rotation only.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct CameraShake {
    pub trauma: f32,
}

/// The locked target of a character (on the follower, e.g. the player). Its owner writes it: the
/// combat shell's lock-on (`sf_combat_bevy::lock`, mirroring `ActionState::lock`), or the host.
/// The target needs [`Lockable`].
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LockOn(pub Entity);

/// A character the camera can frame when locked on.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Lockable {
    /// Aim point above the entity's root (chest), metres.
    pub aim_height: f32,
}

impl Default for Lockable {
    fn default() -> Self {
        Self { aim_height: 1.3 }
    }
}

/// First-person eye (until D2's baked camera track replaces it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FirstPersonParams {
    /// Eye above the root, and ahead of it along the look's yaw, metres.
    pub eye_height: f32,
    pub eye_forward: f32,
    /// Free-look pitch limits, radians.
    pub pitch_min: f32,
    pub pitch_max: f32,
}

impl Default for FirstPersonParams {
    fn default() -> Self {
        Self { eye_height: 1.62, eye_forward: 0.12, pitch_min: -85f32.to_radians(), pitch_max: 85f32.to_radians() }
    }
}

/// Third-person zoom: a factor on the mode's arm length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZoomParams {
    pub min: f32,
    pub max: f32,
    /// Factor change per zoom step.
    pub step: f32,
}

impl Default for ZoomParams {
    fn default() -> Self {
        Self { min: 0.5, max: 1.5, step: 0.1 }
    }
}

/// All camera tuning.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CameraParams {
    pub orbit: OrbitParams,
    pub collision: CollisionParams,
    pub lock: LockParams,
    pub shake: ShakeParams,
    pub recentre: RecentreParams,
    pub first_person: FirstPersonParams,
    pub zoom: ZoomParams,
}

/// The camera's pose this frame (read it for the body's dither fade, a centre dot, audio).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraPose {
    pub eye: WorldPos,
    /// Final rotation, shake included (camera -Z forward).
    pub rotation: Quat,
    /// The framing look before shake.
    pub look: Look,
    pub view: ViewChoice,
    pub mode: RigMode,
    /// Pivot-to-eye length in use (0 in first person), and whether the cast was blocked.
    pub arm_length: f32,
    pub blocked: bool,
    /// Followed body's collision fade, 0 opaque to 1 hidden; 1 in first person, where the body is
    /// laid out by part roles instead (`first-person.md`).
    pub fade: f32,
    /// The framed lock target, if any.
    pub locked: Option<Entity>,
}

/// A framing the camera blends to (see [`PlayerCamera::begin_framing`]): shots tried in order, a sphere cast of
/// `clearance` metres each. The camera is 99 % of the way to a new shot, or back, after `blend_s` seconds of real time (the
/// world may be paused).
#[derive(Clone, Debug, PartialEq)]
pub struct FramingRequest {
    pub shots: Vec<Shot>,
    pub clearance: f32,
    pub blend_s: f32,
}

/// A framing that runs: its request, how far the blend is (0 the rig, 1 the shot), where it goes, and the view the
/// camera had before (the blend starts from its eye and ends there; restored once the blend is out).
#[derive(Clone, Debug)]
struct FramingRun {
    request: FramingRequest,
    weight: Damped<1>,
    target: f32,
    restore: ViewChoice,
    /// Eye and aim from the body's root (world axes) and the field of view, gliding from shot to shot.
    shown: Option<Damped<7>>,
    /// A shot was clear on the last frame.
    clear: bool,
}

/// Values that go to a goal as a critically damped spring does: they start and stop without a jerk, and a goal that
/// changes on the way keeps their speed.
#[derive(Clone, Copy, Debug)]
struct Damped<const N: usize> {
    at: [f32; N],
    speed: [f32; N],
}

impl<const N: usize> Damped<N> {
    fn new(at: [f32; N]) -> Self {
        Self { at, speed: [0.0; N] }
    }

    /// `dt` seconds toward `goal`, 99 % of the way after `seconds` from rest (exact: the same at every frame rate).
    fn step(&mut self, goal: [f32; N], seconds: f32, dt: f32) {
        if seconds <= 0.0 {
            *self = Self::new(goal);
            return;
        }
        // tunables: const (maths: (1 + x) exp(-x) = 0.01 at x = 6.64)
        let omega = 6.64 / seconds;
        let decay = (-omega * dt).exp();
        for ((at, speed), goal) in self.at.iter_mut().zip(&mut self.speed).zip(goal) {
            let off = *at - goal;
            let push = *speed + omega * off;
            *at = goal + (off + push * dt) * decay;
            *speed = (*speed - omega * push * dt) * decay;
        }
    }
}

/// A player camera, on the camera entity. Presentation state only: nothing here is saved or
/// replicated, and the gameplay sees only the look, through the sampler.
#[derive(Component, Clone, Debug)]
pub struct PlayerCamera {
    /// The character followed: an `ActionBody` (with `PlayerInput`, its commands get the look).
    pub follow: Entity,
    pub params: CameraParams,
    pub settings: ComfortSettings,
    /// World position the `Transform` is relative to when the camera has no `CellCoord` (the
    /// host keeps it current, as `ActionBody::frame_origin`). With a `CellCoord` the camera is
    /// placed on its `big_space` grid exactly and this is unused.
    pub frame_origin: WorldPos,
    /// The first-person look limits in force (`None`: free) and the yaw they are centred on.
    /// Written every frame, before the look, from the followed character's move when it has an
    /// `ActionCharacter` and the app has `ActionRules` ([`follow_move_look`]: `MoveRule.look`
    /// while the move is committed, centred on the body's gameplay yaw); otherwise a host may
    /// write them. Applied in first person only, eased in and out over the limits' `ease`.
    pub look_limits: Option<LookLimits>,
    pub limits_yaw: f32,
    /// The `ignore_look` window (look input dropped); no writer yet.
    pub ignore_look: bool,
    look: Look,
    idle_look: f32,
    zoom: f32,
    locked: Option<Entity>,
    /// A lock press found no target: ease behind the character ([`Self::recentre`]).
    recentring: bool,
    orbit: OrbitRig,
    arm: ArmCollision,
    first_person: FirstPersonLook,
    shake: TraumaShake,
    /// First-person view kick (C29 hit feel); applied in first person only.
    kick: ViewKick,
    pose: Option<CameraPose>,
    framing: Option<FramingRun>,
    /// The field of view the framing asks for now, degrees (blended); `None` outside a framing. The shell writes it
    /// to the projection with the `projection` feature.
    pub framing_fov: Option<f32>,
}

impl PlayerCamera {
    pub fn new(follow: Entity) -> Self {
        Self {
            follow,
            params: CameraParams::default(),
            settings: ComfortSettings::default(),
            frame_origin: WorldPos::ORIGIN,
            look_limits: None,
            limits_yaw: 0.0,
            ignore_look: false,
            look: Look::default(),
            idle_look: 0.0,
            zoom: 1.0,
            locked: None,
            recentring: false,
            orbit: OrbitRig::new(Shoulder::Right),
            arm: ArmCollision::new(),
            first_person: FirstPersonLook::new(),
            shake: TraumaShake::new(0x5f3c_a2b1),
            kick: ViewKick::default(),
            pose: None,
            framing: None,
            framing_fov: None,
        }
    }

    /// Blends the camera to a framing of the followed body (the character screen): third person for its length, the
    /// body fully drawn, the look and the gameplay untouched. Asking again replaces the request without a new blend.
    pub fn begin_framing(&mut self, request: FramingRequest) {
        if let Some(run) = &mut self.framing {
            run.request = request;
            run.target = 1.0;
        } else {
            let restore = self.settings.view;
            // The whole body is laid out from now on; the look stays as it is (first person looks further up and down).
            self.settings.view = ViewChoice::ThirdPerson;
            self.framing = Some(FramingRun { request, weight: Damped::new([0.0]), target: 1.0, restore, shown: None, clear: true });
        }
    }

    /// Blends back to the rig; the view the camera had returns when the blend is out.
    pub fn end_framing(&mut self) {
        if let Some(run) = &mut self.framing {
            run.target = 0.0;
        }
    }

    /// The framing is on or blending (in or out).
    pub fn is_framing(&self) -> bool {
        self.framing.is_some()
    }

    /// How far the framing blend is, 0 (the rig) to 1 (the shot).
    pub fn framing_weight(&self) -> f32 {
        self.framing.as_ref().map_or(0.0, |r| r.weight.at[0])
    }

    /// A framing runs and none of its shots is clear: the camera stays on (or goes back to) the rig, and the screen shows
    /// something else than the body.
    pub fn framing_blocked(&self) -> bool {
        self.framing.as_ref().is_some_and(|r| !r.clear)
    }

    /// The player's look (aim): what the commands carry.
    pub fn look(&self) -> Look {
        self.look
    }

    /// Sets the look (spawn, load, a scripted turn).
    pub fn set_look(&mut self, look: Look) {
        self.look = look;
    }

    pub fn view(&self) -> ViewChoice {
        self.settings.view
    }

    /// Eases the third-person look behind the followed character at the lock framing's pace (a
    /// lock press with nothing to lock, souls-likes' recentre); look input cancels it.
    pub fn recentre(&mut self) {
        self.recentring = self.settings.view == ViewChoice::ThirdPerson;
    }

    /// Switches first/third person: an instant cut, the rig starts again on the body. Changes no
    /// gameplay state.
    pub fn set_view(&mut self, view: ViewChoice) {
        if view != self.settings.view {
            if view == ViewChoice::ThirdPerson {
                // First person looks further up and down: bring the aim into the orbit's range.
                let o = self.params.orbit;
                self.look.pitch = self.look.pitch.clamp(o.pitch_min, o.pitch_max);
            }
            self.settings.view = view;
            self.orbit.reset();
            self.arm.reset();
        }
    }

    pub fn toggle_view(&mut self) {
        self.set_view(match self.settings.view {
            ViewChoice::FirstPerson => ViewChoice::ThirdPerson,
            ViewChoice::ThirdPerson => ViewChoice::FirstPerson,
        });
    }

    pub fn swap_shoulder(&mut self) {
        self.orbit.swap_shoulder();
    }

    pub fn shoulder(&self) -> Shoulder {
        self.orbit.shoulder()
    }

    /// The zoom factor on the arm length.
    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    /// Zooms by `steps` (positive in), within the zoom limits; the arm eases to it.
    pub fn zoom_by(&mut self, steps: f32) {
        let z = self.params.zoom;
        self.zoom = (self.zoom - steps * z.step).clamp(z.min, z.max);
    }

    /// Adds shake trauma to this camera only.
    pub fn add_trauma(&mut self, trauma: f32) {
        self.shake.add(trauma);
    }

    /// Starts a first-person view kick on this camera (pitch up `deg`, back over `secs`; C29 hit
    /// feel). Shown only while the view is first person; presentation, never in the look.
    pub fn add_kick(&mut self, deg: f32, secs: f32) {
        self.kick.add(deg, secs);
    }

    /// The shake trauma left (0..1).
    pub fn trauma(&self) -> f32 {
        self.shake.trauma()
    }

    /// The view kick's pitch-up offset now, degrees (before the comfort scale; shown in first
    /// person only).
    pub fn kick_deg(&self) -> f32 {
        self.kick.offset_deg()
    }

    /// The last pose written (`None` before the first frame).
    pub fn pose(&self) -> Option<&CameraPose> {
        self.pose.as_ref()
    }
}

/// World positions of followed bodies and lock targets: an `ActionBody` is its frame origin
/// plus its (interpolated) `Transform`; a `CellCoord` entity is its grid cell plus its
/// `Transform`; anything else is a `Transform` from the world origin.
type Spatial = (Option<&'static ActionBody>, Option<&'static CellCoord>, &'static Transform);

#[derive(SystemParam)]
struct Positions<'w, 's> {
    spatial: Query<'w, 's, Spatial, Without<PlayerCamera>>,
}

impl Positions<'_, '_> {
    fn get(&self, entity: Entity) -> Option<WorldPos> {
        let (body, cell, transform) = self.spatial.get(entity).ok()?;
        Some(match (body, cell) {
            (Some(b), _) => b.frame_origin.offset(transform.translation),
            (None, Some(c)) => WorldPos::new(IVec3::new(c.x, c.y, c.z), transform.translation),
            (None, None) => WorldPos::ORIGIN.offset(transform.translation),
        })
    }
}

/// The locked target's aim point, if `follower` is locked on a lockable entity and the view
/// allows it (no hard lock in first person: soft aim is gameplay).
fn lock_target(
    view: ViewChoice,
    lock: Option<&LockOn>,
    lockables: &Query<&Lockable>,
    positions: &Positions,
) -> Option<(Entity, WorldPos)> {
    let target = lock?.0;
    if view != ViewChoice::ThirdPerson {
        return None;
    }
    let aim = lockables.get(target).ok()?;
    Some((target, positions.get(target)?.offset(Vec3::Y * aim.aim_height)))
}

/// Screen-relative stick (x right, y forward) to world XZ for a look yaw.
fn stick_to_world(stick: Vec2, yaw: f32) -> Vec2 {
    let (s, c) = yaw.sin_cos();
    Vec2::new(-c * stick.x + s * stick.y, s * stick.x + c * stick.y)
}

/// Frame rate, first in [`CameraSystems::Look`]: each player camera takes its followed
/// character's look limits from the move it plays (`sf_action::CompiledRule::look_at`: the rule's
/// `look` until a `Cancel(Move)` window opens), centred on the body's gameplay yaw, which is where
/// its arms and weapon are: a first-person attack squares up to the view and then turns only in
/// its `Turn` windows (combat.md "C4b"). Presentation reads gameplay here; nothing flows back
/// except through the look the player then has (`Command.view`).
#[allow(clippy::needless_pass_by_value)]
fn follow_move_look(rules: Option<Res<ActionRules>>, mut cameras: Query<&mut PlayerCamera>, characters: Query<(&ActionCharacter, &ActionBody)>) {
    let Some(rules) = rules else { return };
    for mut cam in &mut cameras {
        let Ok((c, body)) = characters.get(cam.follow) else { continue };
        let look = rules.rules.get(c.state.mov).and_then(|r| r.look_at(&*rules.slots, c.state.clock.elapsed));
        cam.look_limits = look.map(|l| LookLimits::from_degrees(l.yaw, l.pitch, l.ease));
        cam.limits_yaw = body.loco.motion.yaw;
    }
}

type Follower<'a> = (
    &'a ActionBody,
    Option<&'a mut PlayerInput>,
    Option<&'a Actions<PlayerControls>>,
);

#[allow(clippy::needless_pass_by_value)]
fn update_look(
    time: Res<Time<Virtual>>,
    mut cameras: Query<&mut PlayerCamera>,
    mut followers: Query<Follower<'_>>,
    camera_actions: Query<(&CameraAction, &ActionValue, &ActionEvents)>,
    player_actions: Query<(&PlayerAction, &ActionValue)>,
) {
    let dt = time.delta_secs();
    for mut cam in &mut cameras {
        let cam = &mut *cam;
        let Ok((body, mut player, actions)) = followers.get_mut(cam.follow) else { continue };

        let mut input = input::CameraInput::default();
        let mut stick = None;
        for entity in actions.into_iter().flat_map(RelationshipTarget::iter) {
            if let Ok((tag, value, events)) = camera_actions.get(entity) {
                input.read(*tag, *value, *events);
            } else if let Ok((PlayerAction::Stick, value)) = player_actions.get(entity) {
                stick = Some(value.as_axis2d());
            }
        }
        if input.toggle_view {
            cam.toggle_view();
        }
        if input.swap_shoulder {
            cam.swap_shoulder();
        }
        if input.zoom != 0.0 && cam.settings.view == ViewChoice::ThirdPerson {
            cam.zoom_by(input.zoom);
        }

        let delta = Look { yaw: -input.look.x, pitch: input.look.y };
        cam.idle_look = if delta == Look::default() { cam.idle_look + dt } else { 0.0 };
        let p = cam.params;
        cam.look = match (cam.settings.view, cam.locked) {
            // A framing leaves the look alone (its view is not the player's).
            _ if cam.framing.is_some() => cam.look,
            (ViewChoice::FirstPerson, _) => {
                cam.first_person.set_limits(cam.look_limits, cam.limits_yaw);
                let fp = p.first_person;
                cam.first_person.update(cam.look, delta, cam.ignore_look, (fp.pitch_min, fp.pitch_max), dt)
            }
            // Locked: the rig eases the look onto the target on the drawn bodies (below); look
            // input waits for the release (switching targets is the lock owner's).
            (ViewChoice::ThirdPerson, Some(_)) => {
                cam.first_person.set_limits(None, 0.0);
                cam.look
            }
            (ViewChoice::ThirdPerson, None) => {
                cam.first_person.set_limits(None, 0.0);
                let look = cam.look.turned(delta, p.orbit.pitch_min, p.orbit.pitch_max);
                cam.recentring &= delta == Look::default();
                if cam.recentring {
                    let goal = Look { yaw: body.loco.motion.yaw, pitch: p.lock.pitch_bias };
                    let eased = look.eased(goal, p.lock.framing_halflife, dt);
                    cam.recentring = sf_camera::wrap_angle(goal.yaw - eased.yaw).abs() > 1f32.to_radians();
                    eased
                } else if cam.settings.auto_camera {
                    recentre_behind(look, body.loco.motion.velocity, cam.idle_look, &p.recentre, dt)
                } else {
                    look
                }
            }
        };

        if let Some(player) = player.as_deref_mut() {
            player.sampler.set_view(ViewDir { yaw: cam.look.yaw, pitch: cam.look.pitch });
            if let Some(stick) = stick {
                player.sampler.set_stick(stick_to_world(stick, cam.look.yaw));
            }
        }
    }
}

/// No collision (the app has no ground probe resource yet).
struct NoProbe;

impl GroundProbe for NoProbe {
    fn probe(&self, _queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        out.fill(None);
    }
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::too_many_lines)]
fn update_rig<G: GroundProbe + Resource>(
    time: Res<Time<Virtual>>,
    real: Res<Time<Real>>,
    ground: Option<Res<G>>,
    mut shakes: MessageReader<CameraShake>,
    mut cameras: Query<(&mut PlayerCamera, &mut Transform, Option<&mut CellCoord>)>,
    characters: Query<&ActionCharacter>,
    bodies: Query<(&ActionBody, Option<&LockOn>)>,
    lockables: Query<&Lockable>,
    positions: Positions,
) {
    let dt = time.delta_secs();
    let trauma: f32 = shakes.read().map(|s| s.trauma.max(0.0)).sum();
    let probe: &dyn GroundProbe = match &ground {
        Some(g) => &**g,
        None => &NoProbe,
    };
    for (mut cam, mut transform, cell) in &mut cameras {
        let cam = &mut *cam;
        let (Ok((body, lock_on)), Some(root)) = (bodies.get(cam.follow), positions.get(cam.follow)) else { continue };
        let p = cam.params;
        // Lock framing on this frame's drawn bodies; the look it leaves is the aim the next
        // ticks' commands carry.
        let target = lock_target(cam.settings.view, lock_on, &lockables, &positions);
        cam.locked = target.map(|(e, _)| e);
        if let Some((_, aim)) = target {
            let pivot = root.offset(Vec3::Y * p.orbit.pivot_height);
            cam.look = cam.look.eased(locked_look(pivot, aim, &p.lock), p.lock.framing_halflife, dt);
        }
        let loco = &body.loco;
        let airborne = if loco.grounded.is_none() { loco.vertical_speed } else { 0.0 };
        let velocity = loco.motion.velocity + Vec3::Y * airborne;
        let character = characters.get(cam.follow).ok();
        // A warped traversal: the pivot leads to the destination's height (the drawn root rides
        // the climb through the ledge's corner; a pivot on it would graze the lip).
        let lead = character.and_then(|c| body.warp_target(&c.state)).map_or(0.0, |t| root.delta_f32(t).y);
        let mode = match (cam.locked, character.map(|c| c.state.mode.mode)) {
            (Some(_), _) => RigMode::Locked,
            (None, Some(Mode::Sneak)) => RigMode::Sneak,
            (None, Some(Mode::FreeRun)) => RigMode::FreeRun,
            (None, _) => RigMode::Normal,
        };

        // A framing blends from and to the view it took the camera from.
        let rig_view = cam.framing.as_ref().map_or(cam.settings.view, |r| r.restore);
        let (eye, look, arm_length, blocked, fade) = match rig_view {
            ViewChoice::ThirdPerson => {
                let mut orbit = p.orbit;
                for d in [&mut orbit.distance.normal, &mut orbit.distance.sneak, &mut orbit.distance.free_run, &mut orbit.distance.locked]
                {
                    *d *= cam.zoom;
                }
                cam.orbit.set_lead(lead);
                let pose = cam.orbit.update(&orbit, root, velocity, cam.look, mode, dt);
                let arm = cam.arm.update(&probe, pose.pivot, pose.arm, &p.collision, dt);
                (arm.eye, pose.look, arm.length, arm.blocked, arm.fade)
            }
            ViewChoice::FirstPerson => {
                let fp = p.first_person;
                let ahead = Vec3::new(cam.look.yaw.sin(), 0.0, cam.look.yaw.cos()) * fp.eye_forward;
                (root.offset(Vec3::Y * fp.eye_height + ahead), cam.look, 0.0, false, 1.0)
            }
        };
        if trauma > 0.0 {
            cam.shake.add(trauma);
        }
        let kick = cam.kick.update(&cam.settings, dt);
        let kick = if cam.settings.view == ViewChoice::FirstPerson { kick } else { Quat::IDENTITY };
        let mut rotation = look.rotation() * cam.shake.update(&p.shake, &cam.settings, dt) * kick;
        let mut eye = eye;
        let mut fade = fade;
        cam.framing_fov = None;
        if let Some(run) = &mut cam.framing {
            let (seconds, dt) = (run.request.blend_s, real.delta_secs());
            let shot = frame_shot(&probe, &run.request.shots, root, body.loco.motion.yaw, run.request.clearance);
            run.clear = shot.is_some();
            let goal = if run.clear { run.target } else { 0.0 };
            run.weight.step([goal], seconds, dt);
            if (run.weight.at[0] - goal).abs() < 1e-3 {
                run.weight = Damped::new([goal]);
            }
            if let Some(shot) = shot {
                let (e, a) = (root.delta_f32(shot.eye), root.delta_f32(shot.aim));
                let to = [e.x, e.y, e.z, a.x, a.y, a.z, shot.fov_deg];
                // Nothing of the last shot shows any more: no glide from it.
                if run.weight.at[0] <= 0.0 {
                    run.shown = None;
                }
                run.shown.get_or_insert(Damped::new(to)).step(to, seconds, dt);
            }
            let w = run.weight.at[0].clamp(0.0, 1.0);
            if let Some(shown) = run.shown {
                let [ex, ey, ez, ax, ay, az, fov_deg] = shown.at;
                eye = eye.offset(eye.delta_f32(root.offset(Vec3::new(ex, ey, ez))) * w);
                let aim = eye.delta_f32(root.offset(Vec3::new(ax, ay, az)));
                if aim.length() > 1e-4 {
                    rotation = rotation.slerp(Look::from_dir(aim).rotation(), w);
                }
                fade *= 1.0 - w;
                cam.framing_fov = Some(cam.settings.fov_world + (fov_deg - cam.settings.fov_world) * w);
            }
        }
        if cam.framing.as_ref().is_some_and(|r| r.weight.at[0] <= 0.0 && r.target <= 0.0) {
            let restore = cam.framing.take().map(|r| r.restore);
            if let Some(view) = restore {
                cam.set_view(view);
            }
        }

        match cell {
            Some(mut cell) => {
                let c = IVec3::new(eye.cell.x, eye.cell.y, eye.cell.z);
                if IVec3::new(cell.x, cell.y, cell.z) != c {
                    *cell = CellCoord::new(c.x, c.y, c.z);
                }
                transform.translation = eye.local;
            }
            None => transform.translation = cam.frame_origin.delta_f32(eye),
        }
        transform.rotation = rotation;
        cam.pose = Some(CameraPose {
            eye,
            rotation,
            look,
            view: cam.settings.view,
            mode,
            arm_length,
            blocked,
            fade,
            locked: cam.locked,
        });
    }
}

/// Comfort FOV onto a perspective projection.
#[cfg(feature = "projection")]
fn apply_fov(mut cameras: Query<(&PlayerCamera, &mut bevy_camera::Projection)>) {
    for (cam, mut projection) in &mut cameras {
        if let bevy_camera::Projection::Perspective(p) = &mut *projection {
            let fov = cam.framing_fov.unwrap_or(cam.settings.fov_world).to_radians();
            if (p.fov - fov).abs() > 1e-6 {
                p.fov = fov;
            }
        }
    }
}
