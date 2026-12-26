//! First-person feel layers (`docs/specs/first-person-eye.md` design point 4): a dip on landing, a
//! roll into turns and strafes, a pitch into a run, a nod at the start of a move, a push on start and
//! stop, a step on an even clock locked to the drawn feet ([`StrideClock`]), a view that widens in a sprint, and arms that trail the look ([`ArmsLag`]). Presentation only: they read the
//! simulation's velocity and events and give an eye offset, a roll and a widening; nothing feeds
//! gameplay. Each state is unitless and its strength multiplies it last, so a strength of 0 is
//! exactly the plain eye.
//!
//! The landing's depths and times are Doom 3's (`neo/game/Player.cpp:4651-4690`, `:4816-4825`: 8, 16, 24 or
//! 32 units by impact) and Quake 3's (`cg_local.h:46`: 150 ms down, 300 ms back);
//! the lean is Doom 3's (`SysCvar.cpp:233-259`); the step is one even curve over both feet, height at twice the sideways
//! rate (the form of Luanti's, LGPL-2.1+, `src/client/camera.cpp:394-407` at `b9f2853b`); the wider view and the nod are
//! Jeheno's controller's (MIT, `camera_script.gd:17-28`, `:150-170`). Formulas
//! and values only, no code.
//!
//! Springs are the closed form of a critically damped one, so the result does not depend on the
//! frame rate. The numbers are live tunables (`camera.fp.feel.*`, [`TUNABLES`]).

use std::f32::consts::{E, FRAC_PI_2, FRAC_PI_4, LN_2, PI};

use glam::{Vec2, Vec3};
use sf_controller::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::eye::knob;
use crate::stride::{Stride, StrideClock};
use crate::{Look, ease_factor, smoothstep, wrap_angle};

knob!(/// Multiplies every layer's strength but the arms' ([`FeelParams::from_values`]).
    STRENGTH, "camera.fp.feel.strength" = 1.0, 0.0..2.0, Ratio, "Camera motion in first person, all layers together (0: a still eye; the sneaking height is not part of it)");
knob!(/// Multiplies what walking and running do to the view, on top of [`STRENGTH`]: the step, the rolls, the lean, the nod, the push
    /// and the run's share of the wider view ([`FeelParams::from_values`]).
    TRAVEL, "camera.fp.feel.travel" = 1.0, 0.0..2.0, Ratio, "Camera motion of walking and running in first person: steps, leans, the nod at a start (0: none; landings and the sprint's wider view keep theirs)");
knob!(/// [`FeelParams::full_speed`].
    FULL_SPEED_MPS, "camera.fp.feel.full_speed_mps" = 7.0, 1.0..20.0, None, "Speed (m/s) at which the push is whole; the step and the lean grow no further past it");
knob!(/// [`FeelParams::run`].
    RUN_MPS, "camera.fp.feel.run_mps" = 5.6, 1.0..20.0, None, "The run (m/s) at which the step, the lean and the nod have the size set for them; they follow the speed");
knob!(/// [`FeelParams::dip`].
    DIP_M, "camera.fp.feel.dip_m" = 0.81, 0.0..1.2, Meters, "How far the eye dips on the hardest landing; the three softer kinds take a quarter, a half and three quarters (0: no dip)");
knob!(/// [`FeelParams::dip_from`].
    DIP_FROM_MPS, "camera.fp.feel.dip_from_mps" = 5.5, 0.0..30.0, None, "Fall speed (m/s) from which a landing dips the eye (a plain jump lands at 6)");
knob!(/// [`FeelParams::dip_second`].
    DIP_SECOND_MPS, "camera.fp.feel.dip_second_mps" = 11.3, 0.0..30.0, None, "Fall speed (m/s) from which it dips half way (a drop of 3.6 m)");
knob!(/// [`FeelParams::dip_third`].
    DIP_THIRD_MPS, "camera.fp.feel.dip_third_mps" = 13.8, 0.0..30.0, None, "Fall speed (m/s) from which it dips three quarters (a drop of 5.3 m)");
knob!(/// [`FeelParams::dip_back`].
    DIP_BACK_S, "camera.fp.feel.dip_back_s" = 0.3, 0.02..1.0, Seconds, "Time from the lowest point of the dip back up");
knob!(/// [`FeelParams::dip_full`].
    DIP_FULL_MPS, "camera.fp.feel.dip_full_mps" = 16.7, 1.0..30.0, None, "Landings at this fall speed (m/s) or faster dip it whole");
knob!(/// [`FeelParams::dip_time`].
    DIP_S, "camera.fp.feel.dip_s" = 0.15, 0.02..0.5, Seconds, "Time from the landing to the lowest point of the dip");
knob!(/// [`FeelParams::roll_turn`].
    ROLL_TURN_DEG, "camera.fp.feel.roll_turn_deg" = 1.0, 0.0..6.0, Degrees, "Most roll into a turn taken at speed (0: none)");
knob!(/// [`FeelParams::roll_strafe`].
    ROLL_STRAFE_DEG, "camera.fp.feel.roll_strafe_deg" = 1.1, 0.0..6.0, Degrees, "Roll into a strafe at a run (0: none)");
knob!(/// [`FeelParams::lean_pitch`].
    LEAN_PITCH_DEG, "camera.fp.feel.lean_pitch_deg" = 0.44, 0.0..6.0, Degrees, "How far the view tips forward at a run, and back running backwards (0: none)");
knob!(/// [`FeelParams::roll_halflife`].
    ROLL_S, "camera.fp.feel.roll_s" = 0.1, 0.0..1.0, Seconds, "Half-life of the roll");
knob!(/// [`FeelParams::push`].
    PUSH_M, "camera.fp.feel.push_m" = 0.0, 0.0..0.15, Meters, "How far the eye trails a start, and runs on at a stop, for a change of full speed (0: none)");
knob!(/// [`FeelParams::push_time`].
    PUSH_S, "camera.fp.feel.push_s" = 0.1, 0.02..0.5, Seconds, "Time from the change of speed to the furthest point of the push");
knob!(/// [`FeelParams::start`].
    START_DEG, "camera.fp.feel.start_deg" = 2.0, 0.0..6.0, Degrees, "How far the view nods once when a run starts from standing, forward or back (0: none)");
knob!(/// [`FeelParams::start_time`].
    START_S, "camera.fp.feel.start_s" = 0.19, 0.02..1.0, Seconds, "Time from the start to the lowest point of the nod, and back again");
knob!(/// [`FeelParams::start_from`].
    START_FROM_MPS, "camera.fp.feel.start_from_mps" = 0.5, 0.05..3.0, None, "Speed (m/s) from which the body counts as walking");
knob!(/// [`FeelParams::step`].
    STEP_M, "camera.fp.feel.step_m" = 0.028, 0.0..0.12, Meters, "How far each stride lifts the eye between two planted feet, at a run (0: none)");
knob!(/// [`FeelParams::step_angle`].
    STEP_DEG, "camera.fp.feel.step_deg" = 0.44, 0.0..3.0, Degrees, "How far each stride tips the view forward and to the side of the planted foot, at a run (0: none)");
knob!(/// [`FeelParams::step_least`].
    STEP_LEAST_MPS, "camera.fp.feel.step_least_mps" = 5.1, 0.0..20.0, None, "The step's angles are never smaller than at this speed (m/s), so a walk still shows");
knob!(/// [`FeelParams::step_time`].
    STEP_S, "camera.fp.feel.step_s" = 0.1, 0.0..0.5, Seconds, "Time constant of the step's size: how softly it grows at a start and dies away at a stop");
knob!(/// [`FeelParams::step_lock`].
    STEP_LOCK_S, "camera.fp.feel.step_lock_s" = 0.25, 0.02..1.0, Seconds, "Time constant in which the step's even beat falls in with the drawn feet after a change of pace or clip");
knob!(/// [`FeelParams::widen`].
    FOV_WIDEN, "camera.fp.feel.fov_widen" = 0.19, 0.0..0.4, Ratio, "How much wider the first-person view is in a sprint, as a share of its width (0: none)");
knob!(/// [`FeelParams::widen_run`].
    FOV_RUN, "camera.fp.feel.fov_run" = 0.2, 0.0..1.0, Ratio, "Share of the wider view that a plain run gets");
knob!(/// [`FeelParams::widen_from`].
    FOV_FROM_MPS, "camera.fp.feel.fov_from_mps" = 3.5, 0.0..15.0, None, "Speed (m/s) at which a run without sprinting starts to widen the view");
knob!(/// [`FeelParams::widen_halflife`].
    FOV_S, "camera.fp.feel.fov_s" = 0.045, 0.0..1.0, Seconds, "Half-life of the change of width");
knob!(/// [`FeelParams::arms`].
    ARMS_DEG, "camera.fp.feel.arms_deg" = 3.0, 0.0..15.0, Degrees, "How far the arms trail the view at most (0: none)");
knob!(/// [`FeelParams::arms_halflife`].
    ARMS_S, "camera.fp.feel.arms_s" = 0.05, 0.0..0.5, Seconds, "Half-life of the arms' way back to the view");
knob!(/// [`FeelParams::arms_dip`].
    ARMS_DIP, "camera.fp.feel.arms_dip" = 0.25, 0.0..1.5, Ratio, "Share of the landing's dip that the arms take (0: none)");

/// `camera.fp.motion`: the player's one slider over an eye of its own ([`FeelParams::own_eye`]).
pub const MOTION: Def<f32> = def!(float "camera.fp.motion" = 0.5)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("First person: how much steps and landings move the view and the hands (0: nothing; 0.5: the hands and a little of the view; 1: a full step)")
    .source(Source::Owner("2026-12-26"))
    .scope(Scope::Player)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);
knob!(/// The step's lift with the slider in the middle; [`STEP_M`] at its end.
    MOTION_STEP_M, "camera.fp.feel.motion_step_m" = 0.006, 0.0..0.12, Meters, "Eye of its own: how far a stride lifts it at a run, slider in the middle (at the end: camera.fp.feel.step_m)");
knob!(/// The dip of the hardest landing with the slider in the middle.
    MOTION_DIP_M, "camera.fp.feel.motion_dip_m" = 0.24, 0.0..1.2, Meters, "Eye of its own: dip on the hardest landing, slider in the middle (a plain jump takes a quarter)");
knob!(/// The dip of the hardest landing with the slider at its end.
    MOTION_DIP_FULL_M, "camera.fp.feel.motion_dip_full_m" = 0.48, 0.0..1.2, Meters, "Eye of its own: dip on the hardest landing, slider at its end (a plain jump takes a quarter)");
knob!(/// [`FeelParams::dip_from`] of an eye of its own.
    MOTION_DIP_FROM_MPS, "camera.fp.feel.motion_dip_from_mps" = 4.0, 0.0..30.0, None, "Eye of its own: fall speed (m/s) from which a landing dips it (a jump onto ground half a metre higher lands at 4.2, a stair of 25 cm at 3)");
knob!(/// [`FeelParams::hands_step`] from the middle of the slider on.
    MOTION_HANDS_M, "camera.fp.feel.motion_hands_m" = 0.008, 0.0..0.05, Meters, "Eye of its own: how far a stride sways the hands at a run, from the middle of the slider on (0: none)");

/// The feel layers' live tunables (`camera.fp.feel.*`) and the slider over them.
pub const TUNABLES: &[&dyn AnyDef] = &[
    &STRENGTH,
    &TRAVEL,
    &FULL_SPEED_MPS,
    &RUN_MPS,
    &DIP_M,
    &DIP_FROM_MPS,
    &DIP_SECOND_MPS,
    &DIP_THIRD_MPS,
    &DIP_BACK_S,
    &DIP_FULL_MPS,
    &DIP_S,
    &ROLL_TURN_DEG,
    &ROLL_STRAFE_DEG,
    &LEAN_PITCH_DEG,
    &ROLL_S,
    &PUSH_M,
    &PUSH_S,
    &START_DEG,
    &START_S,
    &START_FROM_MPS,
    &STEP_M,
    &STEP_DEG,
    &STEP_LEAST_MPS,
    &STEP_S,
    &STEP_LOCK_S,
    &FOV_WIDEN,
    &FOV_RUN,
    &FOV_FROM_MPS,
    &FOV_S,
    &ARMS_DEG,
    &ARMS_S,
    &ARMS_DIP,
    &MOTION,
    &MOTION_STEP_M,
    &MOTION_DIP_M,
    &MOTION_DIP_FULL_M,
    &MOTION_DIP_FROM_MPS,
    &MOTION_HANDS_M,
];

/// Shortest spring time, seconds.
// tunables: const (guards a division)
const MIN_TIME: f32 = 1e-3;
/// Longest frame a spring sees, seconds: by then every one of them is at rest.
// tunables: const (keeps the closed form finite)
const MAX_DT: f32 = 1.0;
/// A step this small (a share of a run's) shows nothing.
// tunables: const (below a tenth of a millimetre)
const UNSEEN: f32 = 2e-3;
/// Gravity, m/s²: a turn rolls by the lean that would balance it.
// tunables: const (physics)
const G: f32 = 9.81;

/// The layers' numbers (angles in radians, speeds in m/s, times in seconds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FeelParams {
    /// The speed at which the push is whole, and past which the step and the lean grow no further.
    pub full_speed: f32,
    /// The speed the step, the lean and the nod are given at.
    pub run: f32,
    /// Landing dip: the hardest one's depth, the impact speeds from which it takes one to four
    /// quarters of it, time to the lowest point and back up.
    pub dip: f32,
    pub dip_from: f32,
    pub dip_second: f32,
    pub dip_third: f32,
    pub dip_full: f32,
    pub dip_time: f32,
    pub dip_back: f32,
    /// Roll into a turn and into a strafe, and its half-life.
    pub roll_turn: f32,
    pub roll_strafe: f32,
    /// Pitch into a run, eased like the rolls.
    pub lean_pitch: f32,
    pub roll_halflife: f32,
    /// Push: how far, metres, and the time to the furthest point.
    pub push: f32,
    pub push_time: f32,
    /// The nod at the start of a move: its angle, the time there (and back), and the speed that
    /// counts as moving.
    pub start: f32,
    pub start_time: f32,
    pub start_from: f32,
    /// A step: the lift in its middle, metres, its pitch and roll, the speed below which those
    /// shrink no further, the time constant of its size and that of its beat falling in with the feet.
    pub step: f32,
    pub step_angle: f32,
    pub step_least: f32,
    pub step_time: f32,
    pub step_lock: f32,
    /// Share of the view's width added in a sprint, the part of it a plain run gets and the speed that
    /// starts at, its half-life.
    pub widen: f32,
    pub widen_run: f32,
    pub widen_from: f32,
    pub widen_halflife: f32,
    /// The arms' largest angle behind the look, and its half-life.
    pub arms: f32,
    pub arms_halflife: f32,
    /// Share of the landing's dip that the arms take.
    pub arms_dip: f32,
    /// How far a stride sways the hands at a run, metres: over to the planted foot, up between two ([`FeelRig::hands`]).
    pub hands_step: f32,
}

impl FeelParams {
    /// The numbers as `read` gives them (the live store, or each default).
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32) -> Self {
        let all = read(&STRENGTH);
        let travel = all * read(&TRAVEL);
        Self {
            full_speed: read(&FULL_SPEED_MPS),
            run: read(&RUN_MPS),
            dip: all * read(&DIP_M),
            dip_from: read(&DIP_FROM_MPS),
            dip_second: read(&DIP_SECOND_MPS),
            dip_third: read(&DIP_THIRD_MPS),
            dip_back: read(&DIP_BACK_S),
            dip_full: read(&DIP_FULL_MPS),
            dip_time: read(&DIP_S),
            roll_turn: travel * read(&ROLL_TURN_DEG).to_radians(),
            roll_strafe: travel * read(&ROLL_STRAFE_DEG).to_radians(),
            lean_pitch: travel * read(&LEAN_PITCH_DEG).to_radians(),
            roll_halflife: read(&ROLL_S),
            push: travel * read(&PUSH_M),
            push_time: read(&PUSH_S),
            step: travel * read(&STEP_M),
            step_angle: travel * read(&STEP_DEG).to_radians(),
            step_least: read(&STEP_LEAST_MPS),
            step_time: read(&STEP_S),
            step_lock: read(&STEP_LOCK_S),
            start: travel * read(&START_DEG).to_radians(),
            start_time: read(&START_S),
            start_from: read(&START_FROM_MPS),
            widen: all * read(&FOV_WIDEN),
            widen_run: read(&TRAVEL).min(1.0) * read(&FOV_RUN),
            widen_from: read(&FOV_FROM_MPS),
            widen_halflife: read(&FOV_S),
            arms: read(&ARMS_DEG).to_radians(),
            arms_halflife: read(&ARMS_S),
            arms_dip: read(&ARMS_DIP),
            // The eye on the head has the hands swaying with it.
            hands_step: 0.0,
        }
    }
}

impl FeelParams {
    /// The numbers for an eye of its own ([`crate::eye::OWN_EYE`]), by the player's slider [`MOTION`]: at 0 nothing moves the view or
    /// the hands but the sprint's wider view; up to the middle the hands come in whole, and a little of the step and of the landing
    /// in the view; from there to 1 the view's step and landing grow to their full size, with the step's angles and the lean into a strafe.
    pub fn own_eye(read: impl Fn(&Def<f32>) -> f32) -> Self {
        let all = read(&STRENGTH);
        let motion = read(&MOTION).clamp(0.0, 1.0);
        let (first, second) = ((2.0 * motion).min(1.0), (2.0 * motion - 1.0).max(0.0));
        let level = |middle: f32, full: f32| all * (middle * first + (full - middle) * second);
        let none = 0.0;
        Self {
            dip: level(read(&MOTION_DIP_M), read(&MOTION_DIP_FULL_M)),
            dip_from: read(&MOTION_DIP_FROM_MPS),
            step: level(read(&MOTION_STEP_M), read(&STEP_M)),
            step_angle: level(none, read(&STEP_DEG).to_radians()),
            roll_strafe: level(none, read(&ROLL_STRAFE_DEG).to_radians()),
            roll_turn: none,
            lean_pitch: none,
            push: none,
            start: none,
            widen_run: none,
            arms: first * read(&ARMS_DEG).to_radians(),
            hands_step: first * read(&MOTION_HANDS_M),
            ..Self::from_values(&read)
        }
    }
}

/// What happened to the body since the last frame (the host collects it from the simulation's
/// events and the drawn pose).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FeelEvents {
    /// Fall speed of the hardest landing, m/s, positive; 0: none.
    pub landing: f32,
    /// The stride of the pose drawn this frame; `None`: the leading clip plants no feet.
    pub stride: Option<Stride>,
}

/// The body this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FeelInput {
    /// The simulated velocity, world axes, m/s (its horizontal part is read).
    pub velocity: Vec3,
    /// The simulated yaw rate, rad/s, positive turning left.
    pub turn_rate: f32,
    /// The simulation sprints: the view widens from its first frame, ahead of the speed.
    pub sprinting: bool,
    pub events: FeelEvents,
}

/// What the layers add to the eye before its wall probe, and to the view.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FeelOffset {
    /// World axes, metres.
    pub eye: Vec3,
    /// About the camera's local X, radians, positive up.
    pub pitch: f32,
    /// About the camera's local Z, radians, positive leaning left.
    pub roll: f32,
}

/// A critically damped spring at rest on 0; a push of 1 peaks at 1 after its time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pulse {
    x: f32,
    v: f32,
}

/// A critically damped spring is half way after this many of its time constants.
// tunables: const (maths: the root of (1 + x) e^-x = 1/2)
const HALF_WAY: f32 = 1.678;

impl Pulse {
    /// All of it now.
    fn kick(&mut self, amount: f32, peak_s: f32) {
        self.v += amount * E / peak_s.max(MIN_TIME);
    }

    /// The exact state `dt` later.
    fn advance(&mut self, peak_s: f32, dt: f32) -> f32 {
        let w = peak_s.max(MIN_TIME).recip();
        let j = self.v + w * self.x;
        let decay = (-w * dt).exp();
        let x = (self.x + j * dt) * decay;
        self.v = (self.v - w * j * dt) * decay;
        self.x = x;
        x
    }

    /// Toward `goal` with no corner in its path: `time` is the time constant.
    pub(crate) fn toward(&mut self, goal: f32, time: f32, dt: f32) -> f32 {
        self.x -= goal;
        self.advance(time, dt);
        self.x += goal;
        self.x
    }

    /// [`Self::advance`] with `amount` spread over the `dt`: half before, half after.
    fn advance_pushed(&mut self, amount: f32, peak_s: f32, dt: f32) -> f32 {
        self.kick(amount * 0.5, peak_s);
        let x = self.advance(peak_s, dt);
        self.kick(amount * 0.5, peak_s);
        x
    }
}

/// A landing's dip: down from where the eye was, then back (shares of the deepest one).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Dip {
    from: f32,
    depth: f32,
    /// Seconds since the landing.
    t: f32,
}

impl Dip {
    /// Doom 3's four depths by impact speed, as quarters.
    fn band(speed: f32, p: &FeelParams) -> f32 {
        [p.dip_from, p.dip_second, p.dip_third, p.dip_full].iter().map(|&from| if speed >= from.max(MIN_TIME) { 0.25 } else { 0.0 }).sum()
    }

    /// Where it is now: fast off the impact, soft at the bottom and at the top.
    fn at(&self, p: &FeelParams) -> f32 {
        let down = self.t / p.dip_time.max(MIN_TIME);
        if down < 1.0 {
            self.from + (self.depth - self.from) * (FRAC_PI_2 * down).sin()
        } else {
            self.depth * (1.0 - smoothstep((self.t - p.dip_time) / p.dip_back.max(MIN_TIME)))
        }
    }

    fn update(&mut self, landing: f32, p: &FeelParams, dt: f32) -> f32 {
        let (now, depth) = (self.at(p), Self::band(landing, p));
        if depth > now {
            *self = Self { from: now, depth, t: 0.0 };
        }
        self.t = (self.t + dt).min(p.dip_time + p.dip_back + MAX_DT);
        self.at(p)
    }
}

/// The nod at the start of a move.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Nod {
    /// Seconds since the start; `None`: not nodding.
    t: Option<f32>,
    /// The most speed along the look since then, as a share of a run, -1..1, and the size that follows it.
    most: f32,
    size: Pulse,
    /// The body has moved since it last stood.
    moved: bool,
}

impl Nod {
    /// -1..1, positive for a start along the look: there and back on one curve, level at both ends.
    fn update(&mut self, speed: f32, along: f32, p: &FeelParams, dt: f32) -> f32 {
        if speed >= p.start_from && !self.moved {
            *self = Self { t: Some(0.0), moved: true, ..Self::default() };
        } else if speed < p.start_from * 0.5 {
            self.moved = false;
        }
        let Some(t) = self.t.map(|t| t + dt) else { return 0.0 };
        let share = t / (2.0 * p.start_time.max(MIN_TIME));
        self.t = (share < 1.0).then_some(t);
        let now = (along / p.run.max(MIN_TIME)).clamp(-1.0, 1.0);
        if now.abs() > self.most.abs() {
            self.most = now;
        }
        // The speed comes in ticks, the nod must not: whole well before its lowest point.
        self.size.toward(self.most, p.start_time * 0.2, dt) * (PI * share.min(1.0)).sin().powi(2)
    }
}

/// `x` as a share of the way from `from` to `full`, 0..1.
fn share(x: f32, from: f32, full: f32) -> f32 {
    ((x - from) / (full - from).max(MIN_TIME)).clamp(0.0, 1.0)
}

/// A frame time the closed forms take: finite, 0..[`MAX_DT`].
fn safe_dt(dt: f32) -> f32 {
    if dt.is_finite() { dt.clamp(0.0, MAX_DT) } else { 0.0 }
}

/// The eye's layers (presentation; one per camera).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FeelRig {
    dip: Dip,
    /// How far the last landing has the eye down now, metres.
    dipped: f32,
    /// The hands' sway with the step ([`Self::hands`]).
    hands: Vec2,
    nod: Nod,
    /// The step's beat, and the sizes of its lift and of its angles, as shares at a run.
    clock: StrideClock,
    lift: Pulse,
    tip: Pulse,
    push: Pulse,
    /// Last frame's horizontal velocity.
    velocity: Option<Vec3>,
    /// Shares of the turn and strafe rolls, -1..1, and of the widening, 0..1.
    turn: Pulse,
    strafe: Pulse,
    /// The run's pitch, 1 at a run.
    lean: Pulse,
    wide: f32,
    widening: f32,
    striding: bool,
}

impl FeelRig {
    pub fn new() -> Self {
        Self::default()
    }

    /// At rest (a view switch, the rig off).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// How much wider the view is now, as a share of its width ([`widened`]).
    pub fn widening(&self) -> f32 {
        self.widening
    }

    /// How far the last landing has the eye down now, metres (the arms take a share of it).
    pub fn dipped(&self) -> f32 {
        self.dipped
    }

    /// Where the stride has the hands now, metres: `x` to the left (over to the planted foot), `y` up.
    pub fn hands(&self) -> Vec2 {
        self.hands
    }

    /// Seconds the body takes for both steps, while it is drawn striding ([`crate::EyeRig::striding`]).
    pub fn stride_period(&self) -> Option<f32> {
        self.striding.then(|| self.clock.period()).flatten()
    }

    /// One frame. `dt` 0 (paused) holds everything where it is.
    pub fn update(&mut self, input: &FeelInput, look: Look, p: &FeelParams, dt: f32) -> FeelOffset {
        let dt = safe_dt(dt);
        let velocity = if input.velocity.is_finite() { Vec3::new(input.velocity.x, 0.0, input.velocity.z) } else { Vec3::ZERO };
        let turn_rate = if input.turn_rate.is_finite() { input.turn_rate } else { 0.0 };
        let ahead = Vec3::new(look.yaw.sin(), 0.0, look.yaw.cos());
        let full_speed = p.full_speed.max(MIN_TIME);
        let speed = velocity.length();

        self.dipped = p.dip * self.dip.update(input.events.landing, p, dt);
        let along_look = velocity.dot(ahead);
        // Sizes are given at a run and follow the speed, up to the full one.
        let of_run = |v: f32| v.clamp(-full_speed, full_speed) / p.run.max(MIN_TIME);

        // Lowest as a foot plants, highest half way to the next, over to the planted foot's side: one curve, no corner.
        self.striding = input.events.stride.is_some();
        self.clock.update(input.events.stride, p.step_lock, dt);
        let on = f32::from(self.striding);
        let lift = self.lift.toward(on * of_run(speed), p.step_time, dt);
        let tip = self.tip.toward(on * smoothstep(speed / p.start_from.max(MIN_TIME)) * of_run(speed.max(p.step_least)), p.step_time, dt);
        if !self.striding && lift.abs().max(tip.abs()) < UNSEEN {
            self.clock.reset();
        }
        let side = (PI * self.clock.at()).sin();
        let arc = side * side;
        self.hands = p.hands_step * lift * Vec2::new(side, arc);

        // The eye stays behind what the body gains along the look, and runs on past what it loses.
        let gained = (velocity - self.velocity.replace(velocity).unwrap_or(velocity)).dot(ahead);
        let along = p.push * self.push.advance_pushed(-gained / full_speed, p.push_time, dt).clamp(-1.0, 1.0);

        let nod = self.nod.update(speed, along_look, p, dt);

        let lean = (along_look * turn_rate / G).atan() / FRAC_PI_4;
        let time = p.roll_halflife / HALF_WAY;
        let turn = self.turn.toward(lean.clamp(-1.0, 1.0), time, dt);
        let strafe = self.strafe.toward(of_run(-velocity.dot(look.right())), time, dt);
        let lean = self.lean.toward(of_run(along_look), time, dt);

        let wide = if input.sprinting { 1.0 } else { p.widen_run * smoothstep(share(speed, p.widen_from, p.run)) };
        self.wide += (wide - self.wide) * ease_factor(p.widen_halflife, dt);
        self.widening = p.widen * self.wide;

        FeelOffset {
            eye: ahead * along + Vec3::Y * (p.step * lift * arc - self.dipped),
            pitch: -(p.step_angle * tip * arc + p.lean_pitch * lean + p.start * nod),
            roll: p.step_angle * tip * side + p.roll_turn * turn + p.roll_strafe * strafe,
        }
    }
}

/// A vertical field of view (radians) made wider: `widening` is the share added to the view's
/// width on screen, so a narrow (zoomed) view keeps its zoom; below 0 it is narrower. 0 gives `fov` back exactly.
pub fn widened(fov: f32, widening: f32) -> f32 {
    if widening == 0.0 { fov } else { 2.0 * ((fov * 0.5).tan() * (1.0 + widening).max(0.0)).atan() }
}

/// The arms behind the look (presentation; one per first-person body).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ArmsLag {
    /// Last frame's look.
    look: Option<Look>,
    /// How far the arms are behind, radians, before the limit.
    behind: Look,
    /// 1 while the arms are free to trail, 0 while something else places them.
    free: f32,
}

impl ArmsLag {
    /// On the look again.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The turn to give the arms this frame: yaw about +Y, pitch up, against the look's motion.
    /// `free`: false eases it out (a move that places the hands itself).
    pub fn update(&mut self, look: Look, free: bool, p: &FeelParams, dt: f32) -> Look {
        let dt = safe_dt(dt);
        let last = self.look.replace(look).unwrap_or(look);
        let gone = ease_factor(p.arms_halflife, dt);
        if dt > 0.0 {
            // Exact for a look that turns evenly over the frame.
            let kept = gone * p.arms_halflife.max(0.0) / (LN_2 * dt);
            // Past the bend of the limit below more lag shows nothing, and would only hold it longer.
            let most = 2.0 * p.arms.max(0.0);
            let trail = |behind: f32, turned: f32| (behind * (1.0 - gone) + turned * kept).clamp(-most, most);
            self.behind = Look::new(
                trail(self.behind.yaw, wrap_angle(look.yaw - last.yaw)),
                trail(self.behind.pitch, look.pitch - last.pitch),
            );
        }
        self.free += (f32::from(free) - self.free) * gone;
        let shown = |behind: f32| if p.arms > 0.0 { -p.arms * (behind / p.arms).tanh() * self.free } else { 0.0 };
        Look::new(shown(self.behind.yaw), shown(self.behind.pitch))
    }

    /// How free the arms are after the last update, 0..1.
    pub fn free(&self) -> f32 {
        self.free
    }
}
