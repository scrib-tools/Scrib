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
//!    zoom (wheel, or the look stick while the zoom button is held), view toggle and shoulder swap; the player's look (free, first-person limited, or
//!    eased onto a [`LockOn`] target) goes into the sampler as the next commands' `view`, so
//!    gameplay (and a co-op host) sees the limited look the player has, and the move stick is
//!    resolved against the look's yaw (camera-relative movement). Shake, framing and push-in
//!    never reach the look.
//! 3. The fixed ticks and `ActionSystems::Interpolate` draw the body.
//! 4. `PostUpdate`, [`CameraSystems::Rig`] (before transform propagation and `big_space`'s
//!    recentering): the orbit rig on the drawn (interpolated) body, the arm's sphere cast
//!    through the ground probe resource `G` (the mover's statics: same collision as gameplay),
//!    trauma shake from [`CameraShake`] messages, the first-person eye on its [`EyeAnchor`] with
//!    the feel layers ([`PlayerCamera::feel_events`]), and the camera's `Transform`, plus its
//!    `CellCoord` when it sits on a `big_space` grid. A [`CameraFrame`] beside it eases all of that onto a flat rectangle, a
//!    [`CameraTalk`] onto the person talked to.

mod input;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_aim;
#[cfg(test)]
mod tests_frame;
#[cfg(test)]
mod tests_talk;
#[cfg(test)]
mod tests_mantle;

use std::marker::PhantomData;

use bevy_app::{App, Plugin, PostUpdate, RunFixedMainLoop, RunFixedMainLoopSystems};
use bevy_ecs::prelude::*;
use bevy_ecs::relationship::RelationshipTarget;
use bevy_ecs::system::SystemParam;
use bevy_enhanced_input::prelude::{ActionEvents, ActionValue, Actions, EnhancedInputSystems};
use bevy_math::{IVec3, Quat, Vec2, Vec3};
use bevy_time::{Time, Virtual};
use bevy_transform::TransformSystems;
use bevy_transform::components::Transform;
use big_space::prelude::{BigSpaceSystems, CellCoord};
use sf_action::{Mode, ViewDir};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionRules, ActionSystems, PlayerAction, PlayerControls, PlayerInput};
use sf_camera::{
    AimParams, AimRig, AimStage, ArmCollision, BodyPart, CollisionParams, ComfortSettings, EyeParams, EyeRig, FeelEvents, FeelInput, FeelOffset, FeelParams, FeelRig, FirstPersonLook, FrameRect, FrameRig, LockParams, Look, LookLimits, OrbitParams, OrbitRig,
    RecentreParams, RigMode, ShakeParams, Shoulder, TalkParams, TalkRig, TraumaShake, ViewChoice, ViewKick, NearDisc, clear_depth, clear_of_body, enters_body, frame_distance, frame_pose, locked_look, look_point, recentre_behind,
};
use sf_controller::{Gait, GroundHit, GroundProbe, ProbeQuery};
use sf_coords::WorldPos;

/// The aiming camera's tunables (`camera.aim.*`), for the host to register.
pub use sf_camera::aim::TUNABLES as AIM_TUNABLES;
/// The edge cues' tunables (`camera.edges.*`), for the host to register.
pub use sf_camera::edges::TUNABLES as EDGE_TUNABLES;
/// The first-person eye rig's tunables (`camera.fp.*`), for the host to register.
pub use sf_camera::eye::TUNABLES as EYE_TUNABLES;
/// The first-person feel layers' tunables (`camera.fp.feel.*`), for the host to register.
pub use sf_camera::feel::TUNABLES as FEEL_TUNABLES;
/// The player's own view settings (`camera.look.*`, `camera.fov_deg`), for the host to register.
pub use sf_camera::player::TUNABLES as PLAYER_VIEW_TUNABLES;
pub use sf_camera::frame;
/// The talk camera's tunables (`camera.talk.*`), for the host to register.
pub use sf_camera::talk::TUNABLES as TALK_TUNABLES;
pub use input::{CameraAction, CameraLook, CameraSwapShoulder, CameraToggleView, CameraZoom, CameraZoomHold, CameraZoomStick, LookDevice, LookInput, spawn_camera_actions};

/// The shell's sets (see the crate docs).
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CameraSystems {
    /// `PreUpdate`: [`LookInput`] onto the look bindings, before the input is read. A host that writes it in `PreUpdate`
    /// does it before, so this frame's input is read with it.
    Input,
    /// `RunFixedMainLoop`, before the fixed loop: the player's look into the sampler.
    Look,
    /// `PostUpdate`: the rig, collision and shake to the camera's transform.
    Rig,
    /// `Update` (feature `projection`): the field of view to the camera's projection, which `PostUpdate` reads. A host
    /// that writes [`ComfortSettings::fov_world`] does it before.
    Fov,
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
            .init_resource::<LookInput>()
            .add_systems(bevy_app::PreUpdate, input::apply_look_input.in_set(CameraSystems::Input).before(EnhancedInputSystems::Update))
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
        app.add_systems(bevy_app::Update, (apply_fov, frame_aspect.run_if(any_with_component::<CameraFrame>)).in_set(CameraSystems::Fov)).add_observer(hand_back_fov);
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

impl Lockable {
    /// The chest of a body `height` metres tall: the default's share of a person's 1.8 m.
    pub fn of_height(height: f32) -> Self {
        Self { aim_height: Self::default().aim_height * height / 1.8 }
    }
}

/// The camera looks straight at a flat rectangle (a page held up to be read), beside [`PlayerCamera`]. The host adds it, keeps
/// `rect` on the thing while it moves, and removes it: the camera eases onto the rectangle and back to the rig, which goes on
/// underneath. Look, zoom and view input wait meanwhile, and shake and kick fade with the ease.
///
/// The body is laid out for the eye that looks: within `near` of the framed pose [`CameraPose::view`] says first person in
/// either view, so the own head is not in the picture. [`CameraPose::framed`] lets the host give the hands the world's own
/// projection, or they would not meet what they hold.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct CameraFrame {
    pub rect: FrameRect,
    /// The share of the view's height it fills, or of the width where it is too wide for that.
    pub fill: f32,
    /// The ease onto it and back, seconds.
    pub ease_s: [f32; 2],
    /// Closer than this to the framed pose, metres, the camera counts as the character's own eyes.
    pub near: f32,
    /// The view's width over its height. Feature `projection` keeps it current; else the host does.
    pub aspect: f32,
}

/// The player talks to someone, beside [`PlayerCamera`]: the camera shows them ([`sf_camera::talk`]). The host adds it when the
/// talk begins, keeps both pairs of eyes current, and removes it: the camera eases back to the rig. Look, zoom and view input
/// wait meanwhile. A [`CameraFrame`] goes before it.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct CameraTalk {
    /// The player's eyes and the other person's: steady points over their feet, not the animated heads.
    pub mine: WorldPos,
    pub theirs: WorldPos,
    /// The way they face, if they cannot turn to the player (seated, at work): the camera goes to where their face is seen.
    pub facing: Option<Vec3>,
    /// Where they stand in the picture: -1 at its left edge, 0 in the middle, 1 at the right.
    pub at: f32,
}

/// The turn about the vertical that moves what is in the middle of the picture to `at` of its width.
fn aside(at: f32, fov: f32, aspect: f32) -> f32 {
    (at * (0.5 * fov).tan() * aspect).atan()
}

/// The drawn head joint of a followed character, relative to its drawn root in world axes, metres
/// (on the `ActionBody` entity). The host writes it each frame once the pose is final and before
/// [`CameraSystems::Rig`], so the eye is on this frame's head. `None` (no pose yet) or no
/// component: the fixed eye ([`FirstPersonParams`]).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct EyeAnchor(pub Option<Vec3>);

/// The drawn body round that head, beside [`EyeAnchor`] and in its frame (the host writes both):
/// what a low eye (sneaking, landing) is measured by and kept out of. Without it the eye never
/// leaves the head for sneaking.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct EyeBody {
    /// The head joint's height above the feet in the upright body, metres.
    pub standing: Option<f32>,
    pub parts: Vec<BodyPart>,
    /// The arms, which cross the view on purpose: only a landing's dip stops short of them.
    pub arms: Vec<BodyPart>,
}

/// The fixed first-person eye: without [`CameraParams::eye`] or an [`EyeAnchor`].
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
    /// Zoom steps a second at full stick while the zoom button is held (`camera.zoom.stick_rate`).
    pub stick_rate: f32,
    /// The zoom button let go within this time switches the view, seconds (`camera.zoom.tap_s`).
    pub tap_s: f32,
}

impl Default for ZoomParams {
    fn default() -> Self {
        use sf_camera::player::{ZOOM_STICK_RATE, ZOOM_TAP_S};
        Self { min: 0.5, max: 1.5, step: 0.1, stick_rate: ZOOM_STICK_RATE.default_value(), tap_s: ZOOM_TAP_S.default_value() }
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
    /// The eye on the drawn head ([`EyeAnchor`], first-person-eye.md); `None`: the fixed eye.
    pub eye: Option<EyeParams>,
    /// The feel layers on that eye (design point 4); `None`: the plain eye.
    pub feel: Option<FeelParams>,
    pub zoom: ZoomParams,
    /// Drawing and aiming ([`PlayerCamera::aim`]).
    pub aim: AimParams,
    /// Talking ([`CameraTalk`]).
    pub talk: TalkParams,
}

/// The camera's pose this frame (read it for the body's dither fade, a centre dot, audio).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraPose {
    pub eye: WorldPos,
    /// Final rotation, shake included (camera -Z forward).
    pub rotation: Quat,
    /// The rotation without the tilt of a blow taken ([`PlayerCamera::set_tilt`]): where shots aim.
    pub aim: Quat,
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
    /// A wall holds the first-person eye inside or behind its own drawn body: these eyes leave that out.
    pub in_body: bool,
    /// The framed lock target, if any.
    pub locked: Option<Entity>,
    /// How much of the pose is a [`CameraFrame`]'s, 0 to 1.
    pub framed: f32,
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
    /// How much of the head's motion the current move lets through to the first-person eye
    /// (`MoveRule.eye_follow`, written with [`Self::look_limits`]); `None`: [`EyeParams::follow`].
    pub eye_follow: Option<f32>,
    /// Landings and foot plants of the followed body since the last rig update, which takes them;
    /// the host adds to it.
    pub feel_events: FeelEvents,
    /// How far the followed character aims; the host writes it each frame. The frame blends to it, and while it is
    /// [`AimStage::Aim`] a lock frames nothing: the look is the player's.
    pub aim: AimStage,
    aiming: AimRig,
    look: Look,
    idle_look: f32,
    zoom: f32,
    /// How long the zoom button is held, seconds, while it is.
    zoom_held: Option<f32>,
    locked: Option<Entity>,
    /// A lock press found no target: ease behind the character ([`Self::recentre`]).
    recentring: bool,
    orbit: OrbitRig,
    arm: ArmCollision,
    eye: EyeRig,
    /// The first-person eye's wall probe, from the body's axis.
    eye_arm: ArmCollision,
    /// Room before a wall for the near plane, 1 all to 0 none ([`EyeParams::near_in`]).
    room: f32,
    /// Seconds the own body still stays undrawn after a wall held the eye in it.
    hidden: f32,
    /// The first-person feel layers.
    feel: FeelRig,
    first_person: FirstPersonLook,
    shake: TraumaShake,
    /// First-person view kick (C29 hit feel); applied in first person only.
    kick: ViewKick,
    /// The next frame's tilt of a blow taken, radians: pitch (up), roll ([`Self::set_tilt`]); applied in first person only.
    tilt: (f32, f32),
    /// The ease onto a [`CameraFrame`].
    frame: FrameRig,
    frame_near: f32,
    /// What `frame` last eased onto was a [`CameraTalk`], not a page.
    frame_talk: bool,
    talk: Option<TalkRig>,
    /// The view's width over its height, for a talk. Feature `projection` keeps it current; else the host does.
    pub aspect: f32,
    pose: Option<CameraPose>,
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
            eye_follow: None,
            feel_events: FeelEvents::default(),
            aim: AimStage::Off,
            aiming: AimRig::default(),
            look: Look::default(),
            idle_look: 0.0,
            zoom: 1.0,
            zoom_held: None,
            locked: None,
            recentring: false,
            orbit: OrbitRig::new(Shoulder::Right),
            arm: ArmCollision::new(),
            eye: EyeRig::new(),
            eye_arm: ArmCollision::new(),
            room: 1.0,
            hidden: 0.0,
            feel: FeelRig::new(),
            first_person: FirstPersonLook::new(),
            shake: TraumaShake::new(0x5f3c_a2b1),
            kick: ViewKick::default(),
            tilt: (0.0, 0.0),
            frame: FrameRig::default(),
            frame_near: 0.0,
            frame_talk: false,
            talk: None,
            aspect: 16.0 / 9.0, // tunables: const (until the view is known)
            pose: None,
        }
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
            self.eye.reset();
            self.eye_arm.reset();
            (self.room, self.hidden) = (1.0, 0.0);
            self.feel.reset();
            self.aiming = AimRig::default();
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

    /// One frame of the zoom button (`held`) and the stick that zooms (-1 out to 1 in): a tap switches the view when it is
    /// let go, held longer the stick zooms, in third person as the wheel does. Whether the look holds still meanwhile.
    fn zoom_button(&mut self, held: bool, stick: f32, dt: f32) -> bool {
        let z = self.params.zoom;
        self.zoom_held = match (self.zoom_held, held) {
            (before, true) => Some(before.map_or(0.0, |s| s + dt)),
            (Some(s), false) if s < z.tap_s => {
                self.toggle_view();
                None
            }
            (_, false) => None,
        };
        let third = self.settings.view == ViewChoice::ThirdPerson;
        if third && self.zoom_held.is_some_and(|s| s >= z.tap_s) {
            self.zoom_by(stick * z.stick_rate * dt);
        }
        third && held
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

    /// Tilts the first-person view for its next frame: `pitch` up, `roll` counter-clockwise, radians, scaled by the shake
    /// setting. Presentation: neither the look nor [`CameraPose::aim`] has it.
    pub fn set_tilt(&mut self, pitch: f32, roll: f32) {
        self.tilt = (pitch, roll);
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

    /// How much wider the first-person view is now, as a share of its width (the speed layer; below 0 narrower, aiming); 0
    /// in third person. On the projection with [`ComfortSettings::fov_world`] (feature `projection`).
    pub fn fov_widening(&self) -> f32 {
        self.aiming.widening(self.feel.widening())
    }

    /// The room a wall leaves the first-person near plane, 1 all to 0 none, as of the last rig update.
    pub fn near_room(&self) -> f32 {
        self.room
    }

    /// How far the last landing has the first-person eye down now, metres; 0 in third person.
    pub fn feel_dip(&self) -> f32 {
        self.feel.dipped()
    }

    /// Where the stride has the hands, metres, left and up ([`FeelRig::hands`]).
    pub fn feel_hands(&self) -> Vec2 {
        self.feel.hands()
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
        let rule = rules.rules.get(c.state.mov);
        cam.eye_follow = rule.and_then(|r| r.rule.eye_follow);
        let look = rule.and_then(|r| r.look_at(&*rules.slots, c.state.clock.elapsed));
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
    mut cameras: Query<(&mut PlayerCamera, Has<CameraFrame>, Has<CameraTalk>)>,
    mut followers: Query<Follower<'_>>,
    camera_actions: Query<(&CameraAction, &ActionValue, &ActionEvents)>,
    player_actions: Query<(&PlayerAction, &ActionValue)>,
) {
    let dt = time.delta_secs();
    for (mut cam, framed, talking) in &mut cameras {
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
        if framed || talking {
            // A page before the eyes, or someone who talks: nothing turns the view behind it, and a button held into it is no tap.
            input = input::CameraInput::default();
            cam.zoom_held = None;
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

        let still = cam.zoom_button(input.zoom_hold, input.zoom_stick, dt);
        let delta = if still { Look::default() } else { Look { yaw: -input.look.x, pitch: input.look.y } };
        // The auto camera waits while the zoom button is held, too.
        cam.idle_look = if delta == Look::default() && !still { cam.idle_look + dt } else { 0.0 };
        let p = cam.params;
        cam.look = match (cam.settings.view, cam.locked) {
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
                } else if cam.settings.auto_camera && cam.aim == AimStage::Off {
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

/// What the rig reads of the body it follows.
type Followed<'a> = (&'a ActionBody, Option<&'a LockOn>, Option<&'a EyeAnchor>, Option<&'a EyeBody>);

/// A player camera, where it stands and what it is asked to look at.
type Rigged<'a> = (&'a mut PlayerCamera, &'a mut Transform, Option<&'a mut CellCoord>, Option<&'a CameraFrame>, Option<&'a CameraTalk>);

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
    ground: Option<Res<G>>,
    mut shakes: MessageReader<CameraShake>,
    mut cameras: Query<Rigged<'_>>,
    characters: Query<&ActionCharacter>,
    bodies: Query<Followed<'_>>,
    lockables: Query<&Lockable>,
    positions: Positions,
) {
    let dt = time.delta_secs();
    let trauma: f32 = shakes.read().map(|s| s.trauma.max(0.0)).sum();
    let probe: &dyn GroundProbe = match &ground {
        Some(g) => &**g,
        None => &NoProbe,
    };
    for (mut cam, mut transform, cell, frame, talk) in &mut cameras {
        let cam = &mut *cam;
        let (Ok((body, lock_on, anchor, drawn)), Some(root)) = (bodies.get(cam.follow), positions.get(cam.follow)) else { continue };
        let p = cam.params;
        // Lock framing on this frame's drawn bodies; the look it leaves is the aim the next
        // ticks' commands carry.
        let target = lock_target(cam.settings.view, lock_on, &lockables, &positions).filter(|_| cam.aim != AimStage::Aim);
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

        cam.aiming.update(cam.aim, cam.settings.view == ViewChoice::FirstPerson, &p.aim, dt);

        // The feel layers live on the first-person rig only: anywhere else they rest.
        let events = std::mem::take(&mut cam.feel_events);
        let head = anchor.and_then(|a| a.0);
        let on_rig = cam.settings.view == ViewChoice::FirstPerson && p.eye.is_some() && head.is_some();
        let feel = if let Some(layers) = p.feel.filter(|_| on_rig) {
            // Strokes in the water are no steps.
            let stride = events.stride.filter(|_| loco.grounded.is_some());
            let input = FeelInput {
                velocity: loco.motion.velocity,
                turn_rate: loco.motion.angular_velocity,
                sprinting: character.is_some_and(|c| c.output.intent.gait == Gait::Sprint),
                events: FeelEvents { stride, ..events },
            };
            cam.feel.update(&input, cam.look, &layers, dt)
        } else {
            cam.feel.reset();
            FeelOffset::default()
        };

        let (eye, look, arm_length, blocked, fade) = match cam.settings.view {
            ViewChoice::ThirdPerson => {
                let mut orbit = p.orbit;
                for d in [&mut orbit.distance.normal, &mut orbit.distance.sneak, &mut orbit.distance.free_run, &mut orbit.distance.locked]
                {
                    *d *= cam.zoom;
                }
                cam.orbit.set_lead(lead);
                cam.orbit.set_aim(cam.aiming, p.aim.shoulder);
                let pose = cam.orbit.update(&orbit, root, velocity, cam.look, mode, dt);
                let arm = cam.arm.update(&probe, pose.pivot, pose.arm, &p.collision, dt);
                (arm.eye, pose.look, arm.length, arm.blocked, arm.fade)
            }
            ViewChoice::FirstPerson => {
                if let (Some(rig), Some(head)) = (p.eye, head) {
                    let sneaking = character.is_some_and(|c| c.state.mode.mode == Mode::Sneak);
                    let parts = drawn.map_or(&[][..], |d| &d.parts);
                    cam.eye.striding(cam.feel.stride_period());
                    let on_head = cam.eye.update(head, cam.look, cam.eye_follow, &rig, dt);
                    let standing = drawn.and_then(|d| d.standing);
                    let own = standing.filter(|_| rig.own);
                    // An eye of its own has no body round it: only a move that takes it to the head draws the body.
                    let apart = own.is_some() && cam.eye.on_head() < 0.5;
                    let mut offset = if let Some(standing) = own {
                        cam.eye.own(on_head, sneaking, standing, &rig, dt) + feel.eye
                    } else {
                        let mut offset = cam.eye.sneak(on_head, cam.look, sneaking, standing, &rig, dt) + feel.eye;
                        // A landing stops short of the arms it brings up.
                        let (dip, arms) = (cam.feel.dipped(), drawn.map_or(&[][..], |d| &d.arms));
                        offset.y += dip;
                        offset.y -= clear_depth(offset, cam.look, dip, arms, NearDisc { near: rig.near_at(cam.look.pitch), radius: rig.near_radius });
                        offset
                    };
                    offset.y = offset.y.max(rig.ground_gap.min(on_head.y));
                    let low = offset.y;
                    if !apart {
                        offset = clear_of_body(offset, cam.look, on_head.y, parts, rig.body_gap, rig.body_reach);
                    }
                    let wish = offset;
                    if offset.y > low {
                        // It rose out of its body: no further than what is above it lets it.
                        let reach = rig.wall.radius + rig.wall.margin;
                        let above = ProbeQuery::sphere(root.offset(Vec3::Y * low), Vec3::Y, offset.y - low, reach);
                        offset.y = probe.probe_one(above).map_or(offset.y, |hit| offset.y.min(low + hit.distance));
                    }
                    // Walls last: out from the body's own axis, which its capsule keeps clear.
                    let axis = root.offset(Vec3::Y * offset.y);
                    let out = Vec3::new(offset.x, 0.0, offset.z);
                    let arm = cam.eye_arm.update(&probe, axis, out, &rig.wall, dt);
                    // The whole near plane needs more room than the eye: short of it, it comes closer (a frame later, so early).
                    let soon = rig.wall_soon.max(1e-3);
                    cam.room = out.try_normalize().map_or(1.0, |dir| {
                        let whole = ProbeQuery::sphere(axis, dir, arm.length + soon, rig.probe.radius + rig.probe.margin);
                        probe.probe_one(whole).map_or(1.0, |hit| ((hit.distance - arm.length) / soon).clamp(0.0, 1.0))
                    });
                    // Held back into or behind its own body, these eyes do not draw it.
                    cam.hidden = if apart {
                        f32::MIN_POSITIVE
                    } else if enters_body(wish, root.delta_f32(arm.eye), parts, rig.body_gap) { rig.hide_time.max(f32::MIN_POSITIVE)
                    } else {
                        (cam.hidden - dt).max(0.0)
                    };
                    (arm.eye, cam.look, 0.0, arm.blocked, 1.0)
                } else {
                    let fp = p.first_person;
                    let ahead = Vec3::new(cam.look.yaw.sin(), 0.0, cam.look.yaw.cos()) * fp.eye_forward;
                    (root.offset(Vec3::Y * fp.eye_height + ahead), cam.look, 0.0, false, 1.0)
                }
            }
        };
        if trauma > 0.0 {
            cam.shake.add(trauma);
        }
        let kick = cam.kick.update(&cam.settings, dt);
        let kick = if cam.settings.view == ViewChoice::FirstPerson { kick } else { Quat::IDENTITY };
        let rotation = look.rotation() * Quat::from_rotation_x(feel.pitch) * Quat::from_rotation_z(feel.roll) * cam.shake.update(&p.shake, &cam.settings, dt) * kick;
        let aim = rotation;
        let tilt = std::mem::take(&mut cam.tilt);
        let (pitch, roll) = if cam.settings.view == ViewChoice::FirstPerson { tilt } else { (0.0, 0.0) };
        let by = cam.settings.shake_scale();
        let rotation = if (pitch, roll) == (0.0, 0.0) { rotation } else { rotation * Quat::from_rotation_x(pitch * by) * Quat::from_rotation_z(roll * by) };
        let wanted = frame.map(|f| {
            let fov = sf_camera::feel::widened(cam.settings.fov_world.to_radians(), cam.fov_widening());
            let (eye, rotation) = frame_pose(&f.rect, frame_distance(&f.rect, f.fill, fov, f.aspect));
            cam.frame_near = f.near;
            (eye, rotation, f.ease_s)
        });
        let talk = talk.filter(|t| wanted.is_none() && p.talk.frames(t.mine, t.theirs));
        let fov = sf_camera::feel::widened(cam.settings.fov_world.to_radians(), cam.fov_widening());
        let turn = talk.map_or(0.0, |t| aside(t.at, fov, cam.aspect));
        let shot = talk.filter(|_| cam.settings.view == ViewChoice::ThirdPerson).map(|t| {
            let pose = cam.talk.get_or_insert_default().update(&probe, t.mine, t.theirs, t.facing, &p.talk, &p.collision, dt);
            // Out of the own eyes the body is laid out as for them; beside it, never.
            cam.frame_near = if pose.own_eyes { p.talk.nearest } else { -1.0 };
            (pose.eye, Quat::from_rotation_y(turn) * pose.rotation, p.talk.ease_s)
        });
        if shot.is_none() {
            cam.talk = None;
        }
        if let (Some(t), ViewChoice::FirstPerson) = (talk, cam.settings.view) {
            // The player's own look turns, so arms and body go with it.
            let goal = Look::from_dir(Quat::from_rotation_y(turn) * eye.delta_f32(look_point(t.theirs, &p.talk)));
            let fp = p.first_person;
            let goal = Look { pitch: goal.pitch.clamp(fp.pitch_min, fp.pitch_max), ..goal };
            cam.look = cam.look.eased(goal, p.talk.look_halflife, dt);
        }
        if wanted.is_some() || shot.is_some() {
            cam.frame_talk = shot.is_some();
        }
        let wanted = wanted.or(shot);
        let (eye, rotation) = cam.frame.update((eye, rotation), wanted, dt);
        let at_page = cam.frame.left(eye).is_some_and(|left| left <= cam.frame_near);
        // Beside its own body the camera has room, whatever the rig behind it is pushed into.
        let fade = if cam.frame_talk { fade * (1.0 - cam.frame.weight()) } else { fade };
        let (view, fade) = if at_page { (ViewChoice::FirstPerson, 1.0) } else { (cam.settings.view, fade) };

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
            aim: if cam.frame.weight() > 0.0 { rotation } else { aim },
            look,
            view,
            mode,
            arm_length,
            blocked,
            fade,
            in_body: on_rig && cam.hidden > 0.0,
            locked: cam.locked,
            framed: if cam.frame_talk { 0.0 } else { cam.frame.weight() },
        });
    }
}

/// The one writer of a player camera's field of view: the setting, wider by the speed layer of the last frame's rig
/// and narrower while aiming ([`PlayerCamera::fov_widening`], 0 in third person). A zoom goes in here too, never onto the projection.
#[cfg(feature = "projection")]
fn apply_fov(mut cameras: Query<(&PlayerCamera, &mut bevy_camera::Projection)>) {
    for (cam, mut projection) in &mut cameras {
        set_fov(&mut projection, sf_camera::feel::widened(cam.settings.fov_world.to_radians(), cam.fov_widening()));
    }
}

/// A framed rectangle has to fit the view as wide as it is now.
#[cfg(feature = "projection")]
fn frame_aspect(mut cameras: Query<(&mut CameraFrame, &bevy_camera::Projection)>, mut players: Query<(&mut PlayerCamera, &bevy_camera::Projection)>) {
    for (mut cam, projection) in &mut players {
        if let bevy_camera::Projection::Perspective(p) = projection
            && p.aspect_ratio.to_bits() != cam.aspect.to_bits()
        {
            cam.aspect = p.aspect_ratio;
        }
    }
    for (mut frame, projection) in &mut cameras {
        if let bevy_camera::Projection::Perspective(p) = projection
            && p.aspect_ratio.to_bits() != frame.aspect.to_bits()
        {
            frame.aspect = p.aspect_ratio;
        }
    }
}

/// A camera handed back (no player any more) keeps the setting, without the speed layer.
#[cfg(feature = "projection")]
fn hand_back_fov(removed: On<Remove<PlayerCamera>>, mut cameras: Query<(&PlayerCamera, &mut bevy_camera::Projection)>) {
    if let Ok((cam, mut projection)) = cameras.get_mut(removed.entity) {
        set_fov(&mut projection, cam.settings.fov_world.to_radians());
    }
}

/// Written only where it differs: a changed projection is worked out again.
#[cfg(feature = "projection")]
fn set_fov(projection: &mut Mut<'_, bevy_camera::Projection>, fov: f32) {
    if matches!(&**projection, bevy_camera::Projection::Perspective(p) if p.fov.to_bits() != fov.to_bits())
        && let bevy_camera::Projection::Perspective(p) = &mut **projection
    {
        p.fov = fov;
    }
}
