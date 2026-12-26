//! The first-person eye on the drawn head (`docs/specs/first-person-eye.md` "Eye rig"): the eye
//! starts from the drawn head joint, so every race, stance, seat and climb is right by
//! construction. While it strides the eye takes only the slow part of the head (its mean over one whole stride, and the furthest it
//! leans ahead in one), so the step of [`crate::FeelRig`] is the view's one rhythm. Any other time the head's height and sideways
//! motion is damped by an amount per move. Looking
//! down moves the eye forward and down, over the chest. Rotation is the player's look alone: no
//! head yaw, pitch or roll enters here. The wall probe comes after ([`crate::ArmCollision`], cast
//! from the body's axis out to the eye).
//!
//! **Sneaking** the eye leaves the head: it sinks to a share of its standing height and goes ahead of
//! the folded body (Doom 3: view height 68 -> 32 units, eased by 0.87 per 16 ms frame both ways,
//! `neo/game/gamesys/SysCvar.cpp:245-250`, `Player.cpp:5970-5985`; formula only). A low eye, sneaking or
//! landing, is kept off the ground and out of the drawn body by [`clear_of_body`].
//!
//! The numbers are live tunables (`camera.fp.*`, [`TUNABLES`]) the host reads into [`EyeParams`];
//! with [`RIG`] off it gives none, and the shell keeps its fixed eye.

use std::collections::VecDeque;

use glam::Vec3;
use sf_controller::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::feel::Pulse;
use crate::{CollisionParams, Look, ease_factor, smoothstep};

/// `camera.fp.rig`: the old fixed eye or the new one, live.
pub const RIG: Def<bool> = def!(bool "camera.fp.rig" = true)
    .help("First person: the eye sits on the drawn head (off: the fixed eye 1.62 m above the feet)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `camera.fp.own_eye`: the eye on the drawn head, or one of its own, live.
pub const OWN_EYE: Def<bool> = def!(bool "camera.fp.own_eye" = false)
    .help("First person: an eye of its own, straight above the feet, that no clip moves (off: on the drawn head)")
    .source(Source::Owner("2026-12-26"))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `camera.fp.arms`: first person has arms of its own, live.
pub const ARMS: Def<bool> = def!(bool "camera.fp.arms" = true)
    .help("First person: own arms and held items, seen by these eyes alone (off: the body's own arms)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

macro_rules! knob {
    ($(#[$doc:meta])* $id:ident, $name:literal = $default:literal, $lo:literal..$hi:literal, $unit:ident, $help:literal) => {
        $(#[$doc])*
        pub const $id: Def<f32> = def!(float $name = $default)
            .range($lo, $hi)
            .unit(Unit::$unit)
            .help($help)
            .source(Source::Guess)
            .scope(Scope::Dev)
            .net(Net::Presentation)
            .lifetime(Lifetime::Live);
    };
}
pub(crate) use knob;

knob!(/// Where the arms' own projection starts to give way to the world's, so that the shoulder meets the body.
    ARMS_CLOSE_FROM_DEG, "camera.fp.arms_close_from_deg" = 15.0, 0.0..80.0, Degrees, "Look this far below level and the arms start to close onto the body");
knob!(/// Where they are drawn as the world is.
    ARMS_CLOSE_FULL_DEG, "camera.fp.arms_close_full_deg" = 40.0, 1.0..90.0, Degrees, "Look this far below level and the arms sit on the body's own shoulders");
knob!(/// The arms' own clips from the eye they were made around: up.
    ARMS_UP_M, "camera.fp.arms_up_m" = 0.04, -0.2..0.3, Meters, "First-person arms: their clips above where they were made, from the eye");
knob!(/// And ahead.
    ARMS_AHEAD_M, "camera.fp.arms_ahead_m" = 0.05, -0.2..0.3, Meters, "First-person arms: their clips ahead of where they were made, from the eye");
knob!(/// From the arms' own clips to the body's pose and back.
    ARMS_BLEND_S, "camera.fp.arms_blend_s" = 0.2, 0.0..1.0, Seconds, "First-person arms: time from their own clips to the body's pose and back");
knob!(/// How fast the arms' stride falls in with the body's.
    ARMS_CATCH_UP, "camera.fp.arms_catch_up" = 4.0, 0.0..20.0, None, "First-person arms: steps per second their stride makes up to fall in with the feet");
knob!(/// Strength of the running pose's swing.
    ARMS_RUN_SWING, "camera.fp.arms_run_swing" = 1.0, 0.0..3.0, Ratio, "First-person arms: how much they swing running (1: as in the file)");
knob!(/// Strength of the sprinting pose's lift.
    ARMS_SPRINT_RAISE, "camera.fp.arms_sprint_raise" = 1.0, 0.0..5.0, Ratio, "First-person arms: how much they are raised sprinting (1: as in the file)");
knob!(/// Strength of the sprinting pose's swing.
    ARMS_SPRINT_SWING, "camera.fp.arms_sprint_swing" = 1.0, 0.0..3.0, Ratio, "First-person arms: how much they swing sprinting (1: as in the file)");
knob!(/// [`EyeParams::up`].
    UP_M, "camera.fp.up_m" = 0.09, -0.2..0.4, Meters, "First-person eye above the head joint");
knob!(/// [`EyeParams::forward`].
    FORWARD_M, "camera.fp.forward_m" = 0.14, 0.0..0.5, Meters, "First-person eye ahead of the head joint, along the look");
knob!(/// [`EyeParams::down_start`].
    DOWN_START_DEG, "camera.fp.down_start_deg" = 25.0, 0.0..80.0, Degrees, "Look this far below level and the eye starts to move over the chest");
knob!(/// [`EyeParams::down_full`].
    DOWN_FULL_DEG, "camera.fp.down_full_deg" = 80.0, 5.0..90.0, Degrees, "Look this far below level and the eye is all the way over the chest");
knob!(/// [`EyeParams::down_forward`].
    DOWN_FORWARD_M, "camera.fp.down_forward_m" = 0.1, 0.0..0.4, Meters, "How much further ahead the eye goes looking fully down");
knob!(/// [`EyeParams::down_drop`].
    DOWN_DROP_M, "camera.fp.down_drop_m" = 0.04, 0.0..0.3, Meters, "How much lower the eye goes looking fully down");
knob!(/// [`EyeParams::halflife`].
    STEADY_S, "camera.fp.steady_s" = 0.2, 0.0..1.0, Seconds, "Half-life of the steadied head height and sideways position (0: the head itself)");
knob!(/// [`EyeParams::follow`].
    FOLLOW, "camera.fp.follow" = 0.25, 0.0..1.0, Ratio, "How much of the head's height and sideways motion the eye follows, for moves with no eye_follow of their own");
knob!(/// [`EyeParams::follow_halflife`].
    FOLLOW_S, "camera.fp.follow_s" = 0.08, 0.0..1.0, Seconds, "Half-life of the change to another move's amount");
knob!(/// [`EyeParams::stride_time`].
    STRIDE_S, "camera.fp.stride_s" = 0.12, 0.0..1.0, Seconds, "Time constant of the change between the head itself and its mean place over one stride, at a start and a stop");
knob!(/// [`EyeParams::soft_time`].
    SOFT_S, "camera.fp.soft_s" = 0.05, 0.0..0.5, Seconds, "Time constant that rounds what the eye takes of the body, but for moves with an eye_follow of their own (0: none)");
knob!(/// [`EyeParams::back_time`].
    BACK_S, "camera.fp.back_s" = 0.25, 0.0..1.0, Seconds, "Time constant of the eye's way back when the body leans ahead no more (going ahead it keeps up with the chest)");
knob!(/// [`EyeParams::ahead_least`].
    AHEAD_LEAST_M, "camera.fp.ahead_least_m" = 0.0, 0.0..0.6, Meters, "The eye goes by a head at least this far ahead of the feet, but for moves with an eye_follow of their own: as far as the body leans at a run, stopping does not pull the view back (0: the head itself)");
knob!(/// [`EyeParams::max_lag`].
    LAG_MAX_M, "camera.fp.lag_max_m" = 0.12, 0.0..1.0, Meters, "The steadied head never trails the drawn one by more");
knob!(/// [`CollisionParams::radius`] of the eye's wall probe.
    PROBE_RADIUS_M, "camera.fp.probe_radius_m" = 0.15, 0.02..0.3, Meters, "Radius kept free round the first-person eye (covers the near plane's corners)");
knob!(/// [`CollisionParams::margin`] of the eye's wall probe.
    PROBE_MARGIN_M, "camera.fp.probe_margin_m" = 0.02, 0.0..0.2, Meters, "Extra gap between that radius and a wall");
knob!(/// [`CollisionParams::out_halflife`] of the eye's wall probe.
    PROBE_OUT_S, "camera.fp.probe_out_s" = 0.1, 0.0..1.0, Seconds, "Half-life of the eye's way back out from a wall");
knob!(/// [`CollisionParams::radius`] of [`EyeParams::wall`].
    WALL_RADIUS_M, "camera.fp.wall_radius_m" = 0.05, 0.01..0.3, Meters, "Radius kept free round the first-person eye against a wall: small, so that the wall does not push it back into its own body");
knob!(/// [`EyeParams::wall_near`].
    WALL_NEAR_M, "camera.fp.wall_near_m" = 0.03, 0.01..0.3, Meters, "First-person near plane with the eye against a wall (its corners fit the radius kept free there)");
knob!(/// [`EyeParams::wall_soon`].
    WALL_SOON_M, "camera.fp.wall_soon_m" = 0.15, 0.01..0.5, Meters, "How far before a wall the near plane starts to come closer");
knob!(/// [`EyeParams::hide_time`].
    HIDE_S, "camera.fp.hide_s" = 0.2, 0.0..1.0, Seconds, "Pushed into its own body by a wall, the eye does not draw it; this long after it is out again it does");
knob!(/// [`EyeParams::near`].
    NEAR_M, "camera.fp.near_m" = 0.1, 0.01..0.3, Meters, "First-person near plane, looking level");
knob!(/// [`EyeParams::near_down`].
    NEAR_DOWN_M, "camera.fp.near_down_m" = 0.04, 0.01..0.3, Meters, "First-person near plane, looking fully down");

knob!(/// [`EyeParams::sneak_height`].
    SNEAK_HEIGHT, "camera.fp.sneak_height" = 0.47, 0.2..1.0, Ratio, "Sneaking: the eye's height as a share of its standing height (Doom 3: 32 of 68)");
knob!(/// [`EyeParams::sneak_time`].
    SNEAK_S, "camera.fp.sneak_s" = 0.12, 0.0..1.0, Seconds, "Sneaking: time constant of the eye's way down and back up (Doom 3: 0.87 kept per 16 ms frame)");
knob!(/// [`EyeParams::sneak_forward`].
    SNEAK_FORWARD_M, "camera.fp.sneak_forward_m" = 0.2, 0.0..0.6, Meters, "Sneaking: how much further ahead the low eye sits, in front of the folded body");
knob!(/// [`EyeParams::ground_gap`].
    GROUND_GAP_M, "camera.fp.ground_gap_m" = 0.3, 0.05..1.0, Meters, "The eye is never lower above the feet than this, sneaking or landing");
knob!(/// [`EyeParams::body_gap`].
    BODY_GAP_M, "camera.fp.body_gap_m" = 0.05, 0.0..0.3, Meters, "Gap a low eye keeps from the drawn chest and legs");
knob!(/// [`EyeParams::body_reach`].
    BODY_REACH_M, "camera.fp.body_reach_m" = 0.3, 0.0..0.8, Meters, "A low eye moves ahead at most this far to leave the drawn body; past it, it rises instead");
knob!(/// [`EyeParams::near_radius`].
    NEAR_RADIUS_M, "camera.fp.near_radius_m" = 0.22, 0.0..0.6, Meters, "A landing's dip stops before an arm comes this close to the middle of the near plane (half its diagonal, 0.19 m at the widest view)");

/// The eye's live tunables (`camera.fp.*`).
pub const TUNABLES: &[&dyn AnyDef] = &[
    &RIG,
    &OWN_EYE,
    &ARMS,
    &ARMS_CLOSE_FROM_DEG,
    &ARMS_CLOSE_FULL_DEG,
    &ARMS_UP_M,
    &ARMS_AHEAD_M,
    &ARMS_BLEND_S,
    &ARMS_CATCH_UP,
    &ARMS_RUN_SWING,
    &ARMS_SPRINT_RAISE,
    &ARMS_SPRINT_SWING,
    &UP_M,
    &FORWARD_M,
    &DOWN_START_DEG,
    &DOWN_FULL_DEG,
    &DOWN_FORWARD_M,
    &DOWN_DROP_M,
    &STEADY_S,
    &FOLLOW,
    &FOLLOW_S,
    &STRIDE_S,
    &SOFT_S,
    &BACK_S,
    &AHEAD_LEAST_M,
    &LAG_MAX_M,
    &PROBE_RADIUS_M,
    &PROBE_MARGIN_M,
    &PROBE_OUT_S,
    &WALL_RADIUS_M,
    &WALL_NEAR_M,
    &WALL_SOON_M,
    &HIDE_S,
    &NEAR_M,
    &NEAR_DOWN_M,
    &SNEAK_HEIGHT,
    &SNEAK_S,
    &SNEAK_FORWARD_M,
    &GROUND_GAP_M,
    &BODY_GAP_M,
    &BODY_REACH_M,
    &NEAR_RADIUS_M,
];

/// The eye rig's numbers (angles in radians, positive down where they say so).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EyeParams {
    /// The eye is its own ([`EyeRig::own`]), not the drawn head's ([`OWN_EYE`]).
    pub own: bool,
    /// Eye above the head joint, and ahead of it along the look's yaw, metres.
    pub up: f32,
    pub forward: f32,
    /// Looking down: where the extra offset starts and where it is whole, radians below level.
    pub down_start: f32,
    pub down_full: f32,
    /// The extra offset once whole, metres: ahead, and below.
    pub down_forward: f32,
    pub down_drop: f32,
    /// Half-life of the steady head the damped part is measured from, seconds.
    pub halflife: f32,
    /// How much of the head's height and sideways motion the eye follows when the move names no
    /// amount of its own: 0 steady, 1 on the head.
    pub follow: f32,
    /// Half-life of a change of that amount (another move), seconds.
    pub follow_halflife: f32,
    /// Time constant of the change between the head and its mean place over one stride, seconds.
    pub stride_time: f32,
    /// Time constant that rounds what the eye takes of the body, seconds.
    pub soft_time: f32,
    /// The same for the way back from a lean ahead, never shorter than that, seconds.
    pub back_time: f32,
    /// The head the eye goes by is never less ahead of the root than this, metres.
    pub ahead_least: f32,
    /// The steady head never trails the drawn one by more than this, metres.
    pub max_lag: f32,
    /// The free room the whole near plane needs, cast from the body's axis out to the eye: where it ends, the near plane comes
    /// closer.
    pub probe: CollisionParams,
    /// The cast that stops the eye before a wall, with the room the closest near plane needs.
    pub wall: CollisionParams,
    /// The near plane against a wall, and how long before one it starts to come closer, metres.
    pub wall_near: f32,
    pub wall_soon: f32,
    /// How long the own body stays undrawn after a wall let the eye out of it, seconds.
    pub hide_time: f32,
    /// Near plane looking level, and looking fully down, metres.
    pub near: f32,
    pub near_down: f32,
    /// Sneaking: the eye's height as a share of its standing height, the time constant of the way
    /// there and back, seconds, and how much further ahead it sits, metres.
    pub sneak_height: f32,
    pub sneak_time: f32,
    pub sneak_forward: f32,
    /// A low eye: least height above the feet, gap to the drawn body, and how far ahead it may go
    /// for that gap before it rises instead, metres.
    pub ground_gap: f32,
    pub body_gap: f32,
    pub body_reach: f32,
    /// Half the near plane's diagonal, kept off the arms by a landing, metres.
    pub near_radius: f32,
}

impl EyeParams {
    /// How far the look is down, 0 (level or up) to 1 ([`Self::down_full`] and below), smoothed.
    pub fn down(&self, pitch: f32) -> f32 {
        smoothstep((-pitch - self.down_start) / (self.down_full - self.down_start).max(1e-3))
    }

    /// The near plane at this pitch, metres.
    pub fn near_at(&self, pitch: f32) -> f32 {
        self.near + (self.near_down - self.near) * self.down(pitch)
    }

    /// The near plane at this pitch with `room` before a wall: 1 none near, 0 against it.
    pub fn near_in(&self, pitch: f32, room: f32) -> f32 {
        let near = self.near_at(pitch);
        near + (self.wall_near.min(near) - near) * (1.0 - room.clamp(0.0, 1.0))
    }
}

impl EyeParams {
    /// The numbers as `read` gives them (the live store, or each default), on the drawn head.
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self {
            own: false,
            up: read(&UP_M),
            forward: read(&FORWARD_M),
            down_start: read(&DOWN_START_DEG).to_radians(),
            down_full: read(&DOWN_FULL_DEG).to_radians(),
            down_forward: read(&DOWN_FORWARD_M),
            down_drop: read(&DOWN_DROP_M),
            halflife: read(&STEADY_S),
            follow: read(&FOLLOW),
            follow_halflife: read(&FOLLOW_S),
            stride_time: read(&STRIDE_S),
            soft_time: read(&SOFT_S),
            back_time: read(&BACK_S),
            ahead_least: read(&AHEAD_LEAST_M),
            max_lag: read(&LAG_MAX_M),
            probe: CollisionParams { radius: read(&PROBE_RADIUS_M), margin: read(&PROBE_MARGIN_M), out_halflife: read(&PROBE_OUT_S), ..CollisionParams::default() },
            wall: CollisionParams { radius: read(&WALL_RADIUS_M), margin: read(&PROBE_MARGIN_M), out_halflife: read(&PROBE_OUT_S), ..CollisionParams::default() },
            wall_near: read(&WALL_NEAR_M),
            wall_soon: read(&WALL_SOON_M),
            hide_time: read(&HIDE_S),
            near: read(&NEAR_M),
            near_down: read(&NEAR_DOWN_M),
            sneak_height: read(&SNEAK_HEIGHT),
            sneak_time: read(&SNEAK_S),
            sneak_forward: read(&SNEAK_FORWARD_M),
            ground_gap: read(&GROUND_GAP_M),
            body_gap: read(&BODY_GAP_M),
            body_reach: read(&BODY_REACH_M),
            near_radius: read(&NEAR_RADIUS_M),
        }
    }
}

/// In the look's own frame (right, up, ahead), relative to the root: turning takes the eye along at once.
#[derive(Clone, Copy, Debug, PartialEq)]
struct EyeState {
    /// The low-passed head.
    steady: Vec3,
    follow: f32,
    /// What the eye takes of the head, rounded, and how fast that moves.
    soft: Vec3,
    soft_v: Vec3,
}

/// Longest stride the head is averaged over, seconds (a slow creep: below one step per second the step shows nothing).
// tunables: const (capacity of the history)
const LONGEST_STRIDE: f32 = 2.0;
/// Shortest, seconds.
// tunables: const (guards a division)
const SHORTEST_STRIDE: f32 = 0.2;

/// The head's last places and how long each lasted.
#[derive(Clone, Debug, Default, PartialEq)]
struct Past(VecDeque<(f32, Vec3)>);

impl Past {
    /// What is older than `period` is gone for good: a stride that gets longer does not bring an earlier gait's lean back.
    fn push(&mut self, head: Vec3, dt: f32, period: f32) {
        self.0.push_back((dt, head));
        let mut kept: f32 = self.0.iter().map(|(t, _)| t).sum();
        while let Some(&(t, _)) = self.0.front().filter(|(t, _)| kept - t >= period) {
            kept -= t;
            self.0.pop_front();
        }
    }

    /// Over the last `period` seconds: the mean to the side and in height, and the furthest ahead. A whole stride leaves nothing
    /// of itself in either, and the furthest ahead is never behind the chest below.
    fn over(&self, period: f32) -> Option<Vec3> {
        let (mut sum, mut gone, mut ahead) = (Vec3::ZERO, 0.0, f32::MIN);
        for &(dt, head) in self.0.iter().rev() {
            let t = dt.min(period - gone);
            if t <= 0.0 {
                break;
            }
            (sum, gone, ahead) = (sum + head * t, gone + t, ahead.max(head.z));
        }
        (gone > 0.0).then(|| (sum / gone).with_z(ahead))
    }
}

/// The rig's state (presentation; one per camera).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EyeRig {
    state: Option<EyeState>,
    past: Past,
    /// Seconds of the stride under way; the last one's once it is over.
    period: Option<f32>,
    striding: bool,
    /// 0 on the head, 1 on the head without its stride.
    ride: Pulse,
    /// 1 while a move names its own amount: the head as it is.
    named: f32,
    /// 0 standing, 1 all the way down.
    sneak: f32,
}

impl EyeRig {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts again on the next head given (a view switch).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Before [`Self::update`]: the time the body takes for both steps ([`crate::FeelRig::stride_period`]), `None` when it does not
    /// stride.
    pub fn striding(&mut self, period: Option<f32>) {
        self.striding = period.is_some();
        self.period = period.map(|s| s.clamp(SHORTEST_STRIDE, LONGEST_STRIDE)).or(self.period);
    }

    /// The eye of its own (`docs/specs/first-person-steady-eye.md`), from the root in world axes, before the wall probe: straight
    /// above it at the upright body's head height, lower sneaking. No clip and no turn of the look moves it. A move that names an
    /// amount to follow has the body, and the eye with it: there it goes over to `on_head`, this frame's [`Self::update`].
    pub fn own(&mut self, on_head: Vec3, sneaking: bool, standing: f32, p: &EyeParams, dt: f32) -> Vec3 {
        self.sneak += (f32::from(sneaking) - self.sneak) * ease_factor(p.sneak_time * std::f32::consts::LN_2, dt);
        let share = 1.0 + (p.sneak_height - 1.0) * self.sneak;
        (Vec3::Y * (standing + p.up) * share).lerp(on_head, self.named)
    }

    /// How far a move has the eye on the drawn head, 0..1 ([`Self::own`]).
    pub fn on_head(&self) -> f32 {
        self.named
    }

    /// [`Self::update`]'s eye lowered for sneaking. `standing`: the head joint's height in the
    /// upright body, metres (`None`: unknown, the eye stays on the head).
    pub fn sneak(&mut self, eye: Vec3, look: Look, sneaking: bool, standing: Option<f32>, p: &EyeParams, dt: f32) -> Vec3 {
        let goal = f32::from(sneaking && standing.is_some());
        self.sneak += (goal - self.sneak) * ease_factor(p.sneak_time * std::f32::consts::LN_2, dt);
        let Some(standing) = standing else { return eye };
        let down = p.down(look.pitch);
        let low = (standing + p.up) * p.sneak_height - p.down_drop * down;
        // Never above the head: a body folded lower than that keeps its own eye.
        let sunk = (eye.y - low).max(0.0) * self.sneak;
        eye + Vec3::new(look.yaw.sin(), 0.0, look.yaw.cos()) * (p.sneak_forward * self.sneak) - Vec3::Y * sunk
    }

    /// The eye before the wall probe. `head`: the drawn head joint relative to the drawn root, in
    /// world axes; the result is in the same frame. `follow`: the current move's own amount.
    /// Relative to the root, so travel is followed exactly and only the pose is damped. Ahead and
    /// back (along the look) the head is followed whole: damped there, a leaning chest would
    /// catch the eye up.
    pub fn update(&mut self, head: Vec3, look: Look, follow: Option<f32>, p: &EyeParams, dt: f32) -> Vec3 {
        let goal = follow.unwrap_or(p.follow).clamp(0.0, 1.0);
        let (ahead, right) = (Vec3::new(look.yaw.sin(), 0.0, look.yaw.cos()), look.right());
        let here = Vec3::new(head.dot(right), head.y, head.dot(ahead));
        let named = f32::from(follow.is_some());
        let state = self.state.get_or_insert_with(|| {
            self.named = named;
            EyeState { steady: here, follow: goal, soft: here.with_z(here.z.max(p.ahead_least)), soft_v: Vec3::ZERO }
        });
        self.named += (named - self.named) * ease_factor(p.follow_halflife, dt);
        state.follow += (goal - state.follow) * ease_factor(p.follow_halflife, dt);
        state.steady += (here - state.steady) * ease_factor(p.halflife, dt);
        let lag = (here - state.steady).clamp_length_max(p.max_lag.max(0.0));
        state.steady = here - lag;
        let damped = here - lag.with_z(0.0) * (1.0 - state.follow);

        let period = self.period.unwrap_or(LONGEST_STRIDE);
        if dt > 0.0 {
            self.past.push(here, dt, period);
        }
        let mean = self.past.over(period).unwrap_or(here);
        let dt = dt.max(0.0);
        let ride = self.ride.toward(f32::from(self.striding), p.stride_time, dt).clamp(0.0, 1.0);
        let goal = damped.lerp(mean, ride);
        // One place ahead of the feet standing and running: what a stop takes from the lean would pull the view back.
        let goal = goal.with_z(goal.z.max(p.ahead_least));
        // Critically damped, exact: a clip that starts, ends or snaps puts no corner in the view.
        let off = state.soft - goal;
        let soft = p.soft_time.max(1e-3);
        let w = Vec3::new(soft, soft, if off.z > 0.0 { p.back_time.max(soft) } else { soft }).recip();
        let (j, decay) = (state.soft_v + off * w, (-w * dt).exp());
        state.soft = goal + (off + j * dt) * decay;
        state.soft_v = (state.soft_v - j * (w * dt)) * decay;
        // A move that names its own amount (a climb, a seat) has the head itself.
        let eye = state.soft.lerp(damped, self.named);
        let down = p.down(look.pitch);
        right * eye.x + Vec3::Y * (eye.y + p.up - p.down_drop * down) + ahead * (eye.z + p.forward + p.down_forward * down)
    }
}

/// A round part of the drawn body (a thigh, the chest): a segment with a radius, in the eye's frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BodyPart {
    pub a: Vec3,
    pub b: Vec3,
    pub radius: f32,
}

impl BodyPart {
    /// Distance from `p` to the part's surface, negative inside.
    pub fn distance(&self, p: Vec3) -> f32 {
        let ab = self.b - self.a;
        let t = ((p - self.a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
        p.distance(self.a + ab * t) - self.radius
    }
}

/// March step of [`clear_of_body`], metres, refined by halving.
// tunables: const (search resolution)
const MARCH_M: f32 = 0.02;

/// The smallest of 0..`most` (marched, then halved) that `clear` accepts.
fn least(most: f32, clear: impl Fn(f32) -> bool) -> Option<f32> {
    let mut blocked = 0.0;
    let mut at = 0.0;
    while !clear(at) {
        if at >= most {
            return None;
        }
        blocked = at;
        at = (at + MARCH_M).min(most);
    }
    for _ in 0..5 {
        let mid = f32::midpoint(blocked, at);
        if clear(mid) { at = mid } else { blocked = mid }
    }
    Some(at)
}

/// A low eye out of the drawn body: `gap` off every part, by going ahead (along the look's yaw) up
/// to `reach`, else straight up, never above `top` (the eye on the head, which is clear by itself).
pub fn clear_of_body(eye: Vec3, look: Look, top: f32, parts: &[BodyPart], gap: f32, reach: f32) -> Vec3 {
    let free = |p: Vec3| parts.iter().all(|part| part.distance(p) >= gap);
    // A hair of rounding is not a low eye.
    if eye.y >= top - 1e-3 || !eye.is_finite() || free(eye) {
        return eye;
    }
    let ahead = Vec3::new(look.yaw.sin(), 0.0, look.yaw.cos());
    let up = top - eye.y;
    least(reach, |d| free(eye + ahead * d)).map_or_else(|| eye + Vec3::Y * least(up, |h| free(eye + Vec3::Y * h)).unwrap_or(up), |d| eye + ahead * d)
}

/// An eye held back from `wish` to `at` (a wall, a beam) came into the drawn body, or through it: the way there passes a part closer
/// than `gap` and than the wish itself does.
pub fn enters_body(wish: Vec3, at: Vec3, parts: &[BodyPart], gap: f32) -> bool {
    let way = at - wish;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let steps = (way.length() / MARCH_M).ceil().clamp(0.0, 64.0) as u16;
    parts.iter().any(|part| {
        let own = part.distance(wish) - gap * 0.1;
        (1..=steps).any(|i| part.distance(wish + way * (f32::from(i) / f32::from(steps))) < gap.min(own))
    })
}

/// The near plane as a disc ahead of the eye: what touches it is cut open on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NearDisc {
    /// Distance from the eye and radius (half the plane's diagonal), metres.
    pub near: f32,
    pub radius: f32,
}

/// Points tested along a part by [`NearDisc::distance`].
// tunables: const (search resolution)
const NEAR_SAMPLES: u8 = 8;

impl NearDisc {
    /// Distance from a part to the disc of an eye at `eye` looking along `look`, negative where they touch.
    pub fn distance(&self, eye: Vec3, look: Look, part: &BodyPart) -> f32 {
        let forward = look.rotation() * Vec3::NEG_Z;
        (0..=NEAR_SAMPLES).fold(f32::MAX, |least, i| {
            let v = part.a.lerp(part.b, f32::from(i) / f32::from(NEAR_SAMPLES)) - eye;
            let ahead = v.dot(forward);
            let aside = (v - forward * ahead).length();
            least.min((ahead - self.near).hypot((aside - self.radius).max(0.0)) - part.radius)
        })
    }
}

/// How far down a landing may take the `eye`, of `depth` metres: to the last point before the near
/// plane touches a part (the arms, which a hard landing brings up in front of the view). Never
/// past it, so the view does not pass through an arm to its other side.
pub fn clear_depth(eye: Vec3, look: Look, depth: f32, parts: &[BodyPart], disc: NearDisc) -> f32 {
    let blocked = |d: f32| parts.iter().any(|part| disc.distance(eye - Vec3::Y * d, look, part) < MARCH_M);
    let mut d = 0.0;
    while d < depth && !blocked(d) {
        d += MARCH_M;
    }
    if d >= depth { depth } else { (d - MARCH_M).max(0.0) }
}
