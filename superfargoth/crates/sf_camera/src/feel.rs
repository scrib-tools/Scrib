//! First-person feel layers (`docs/specs/first-person-eye.md` design point 4): a dip on landing, a
//! roll into turns and strafes, a push on start and stop, a pulse per planted foot, a view that
//! widens with speed, and arms that trail the look ([`ArmsLag`]). Presentation only: they read the
//! simulation's velocity and events and give an eye offset, a roll and a widening; nothing feeds
//! gameplay. Each state is unitless and its strength multiplies it last, so a strength of 0 is
//! exactly the plain eye.
//!
//! Springs are the closed form of a critically damped one, so the result does not depend on the
//! frame rate. The numbers are live tunables (`camera.fp.feel.*`, [`TUNABLES`]).

use std::f32::consts::{E, FRAC_PI_4, LN_2};

use glam::Vec3;
use sf_controller::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::eye::knob;
use crate::{Look, ease_factor, smoothstep, wrap_angle};

knob!(/// [`FeelParams::full_speed`].
    FULL_SPEED_MPS, "camera.fp.feel.full_speed_mps" = 7.0, 1.0..20.0, None, "Speed (m/s) at which the strafe roll, the push, the step pulse and the wider view are whole");
knob!(/// [`FeelParams::dip`].
    DIP_M, "camera.fp.feel.dip_m" = 0.12, 0.0..0.4, Meters, "How far the eye dips on the hardest landing (0: no dip)");
knob!(/// [`FeelParams::dip_from`].
    DIP_FROM_MPS, "camera.fp.feel.dip_from_mps" = 2.0, 0.0..10.0, None, "Landings at this fall speed (m/s) or slower do not dip the eye");
knob!(/// [`FeelParams::dip_full`].
    DIP_FULL_MPS, "camera.fp.feel.dip_full_mps" = 10.0, 1.0..30.0, None, "Landings at this fall speed (m/s) or faster dip it whole");
knob!(/// [`FeelParams::dip_time`].
    DIP_S, "camera.fp.feel.dip_s" = 0.09, 0.02..0.5, Seconds, "Time from the landing to the lowest point of the dip");
knob!(/// [`FeelParams::roll_turn`].
    ROLL_TURN_DEG, "camera.fp.feel.roll_turn_deg" = 1.0, 0.0..6.0, Degrees, "Most roll into a turn taken at speed (0: none)");
knob!(/// [`FeelParams::roll_strafe`].
    ROLL_STRAFE_DEG, "camera.fp.feel.roll_strafe_deg" = 1.0, 0.0..6.0, Degrees, "Roll into a strafe at full speed (0: none)");
knob!(/// [`FeelParams::roll_halflife`].
    ROLL_S, "camera.fp.feel.roll_s" = 0.1, 0.0..1.0, Seconds, "Half-life of the roll");
knob!(/// [`FeelParams::push`].
    PUSH_M, "camera.fp.feel.push_m" = 0.04, 0.0..0.15, Meters, "How far the eye trails a start, and runs on at a stop, for a change of full speed (0: none)");
knob!(/// [`FeelParams::push_time`].
    PUSH_S, "camera.fp.feel.push_s" = 0.1, 0.02..0.5, Seconds, "Time from the change of speed to the furthest point of the push");
knob!(/// [`FeelParams::step`].
    STEP_M, "camera.fp.feel.step_m" = 0.01, 0.0..0.05, Meters, "How far each planted foot pulls the eye down at full speed, less when slower (0: none)");
knob!(/// [`FeelParams::step_time`].
    STEP_S, "camera.fp.feel.step_s" = 0.05, 0.02..0.3, Seconds, "Time from the planted foot to the lowest point of its pulse");
knob!(/// [`FeelParams::widen`].
    FOV_WIDEN, "camera.fp.feel.fov_widen" = 0.08, 0.0..0.4, Ratio, "How much wider the first-person view is at full speed, as a share of its width (0: none)");
knob!(/// [`FeelParams::widen_from`].
    FOV_FROM_MPS, "camera.fp.feel.fov_from_mps" = 3.5, 0.0..15.0, None, "Speed (m/s) at which the view starts to widen");
knob!(/// [`FeelParams::widen_halflife`].
    FOV_S, "camera.fp.feel.fov_s" = 0.2, 0.0..1.0, Seconds, "Half-life of the change of width");
knob!(/// [`FeelParams::arms`].
    ARMS_DEG, "camera.fp.feel.arms_deg" = 3.0, 0.0..15.0, Degrees, "How far the arms trail the view at most (0: none)");
knob!(/// [`FeelParams::arms_halflife`].
    ARMS_S, "camera.fp.feel.arms_s" = 0.05, 0.0..0.5, Seconds, "Half-life of the arms' way back to the view");

/// The feel layers' live tunables (`camera.fp.feel.*`).
pub const TUNABLES: &[&dyn AnyDef] = &[
    &FULL_SPEED_MPS,
    &DIP_M,
    &DIP_FROM_MPS,
    &DIP_FULL_MPS,
    &DIP_S,
    &ROLL_TURN_DEG,
    &ROLL_STRAFE_DEG,
    &ROLL_S,
    &PUSH_M,
    &PUSH_S,
    &STEP_M,
    &STEP_S,
    &FOV_WIDEN,
    &FOV_FROM_MPS,
    &FOV_S,
    &ARMS_DEG,
    &ARMS_S,
];

/// Shortest spring time, seconds.
// tunables: const (guards a division)
const MIN_TIME: f32 = 1e-3;
/// Longest frame a spring sees, seconds: by then every one of them is at rest.
// tunables: const (keeps the closed form finite)
const MAX_DT: f32 = 1.0;
/// Gravity, m/s²: a turn rolls by the lean that would balance it.
// tunables: const (physics)
const G: f32 = 9.81;

/// The layers' numbers (angles in radians, speeds in m/s, times in seconds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FeelParams {
    /// The speed at which the strafe roll, the push, the step pulse and the widening are whole.
    pub full_speed: f32,
    /// Landing dip: depth, the impact speeds where it starts and is whole, time to the lowest point.
    pub dip: f32,
    pub dip_from: f32,
    pub dip_full: f32,
    pub dip_time: f32,
    /// Roll into a turn and into a strafe, and its half-life.
    pub roll_turn: f32,
    pub roll_strafe: f32,
    pub roll_halflife: f32,
    /// Push: how far, metres, and the time to the furthest point.
    pub push: f32,
    pub push_time: f32,
    /// Step pulse: how far down, metres, and the time to the lowest point.
    pub step: f32,
    pub step_time: f32,
    /// Share of the view's width added at full speed, the speed it starts at, its half-life.
    pub widen: f32,
    pub widen_from: f32,
    pub widen_halflife: f32,
    /// The arms' largest angle behind the look, and its half-life.
    pub arms: f32,
    pub arms_halflife: f32,
}

impl FeelParams {
    /// The numbers as `read` gives them (the live store, or each default).
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self {
            full_speed: read(&FULL_SPEED_MPS),
            dip: read(&DIP_M),
            dip_from: read(&DIP_FROM_MPS),
            dip_full: read(&DIP_FULL_MPS),
            dip_time: read(&DIP_S),
            roll_turn: read(&ROLL_TURN_DEG).to_radians(),
            roll_strafe: read(&ROLL_STRAFE_DEG).to_radians(),
            roll_halflife: read(&ROLL_S),
            push: read(&PUSH_M),
            push_time: read(&PUSH_S),
            step: read(&STEP_M),
            step_time: read(&STEP_S),
            widen: read(&FOV_WIDEN),
            widen_from: read(&FOV_FROM_MPS),
            widen_halflife: read(&FOV_S),
            arms: read(&ARMS_DEG).to_radians(),
            arms_halflife: read(&ARMS_S),
        }
    }
}

/// What happened to the body since the last frame (the host collects it from the simulation's
/// events and the animation's foot plants).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FeelEvents {
    /// Fall speed of the hardest landing, m/s, positive; 0: none.
    pub landing: f32,
    /// Feet planted.
    pub steps: f32,
}

/// The body this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FeelInput {
    /// The simulated velocity, world axes, m/s (its horizontal part is read).
    pub velocity: Vec3,
    /// The simulated yaw rate, rad/s, positive turning left.
    pub turn_rate: f32,
    pub events: FeelEvents,
}

/// What the layers add to the eye before its wall probe, and to the view.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FeelOffset {
    /// World axes, metres.
    pub eye: Vec3,
    /// About the camera's local Z, radians, positive leaning left.
    pub roll: f32,
}

/// A critically damped spring at rest on 0; a push of 1 peaks at 1 after its time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pulse {
    x: f32,
    v: f32,
}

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

    /// [`Self::advance`] with `amount` spread over the `dt`: half before, half after.
    fn advance_pushed(&mut self, amount: f32, peak_s: f32, dt: f32) -> f32 {
        self.kick(amount * 0.5, peak_s);
        let x = self.advance(peak_s, dt);
        self.kick(amount * 0.5, peak_s);
        x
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
    dip: Pulse,
    step: Pulse,
    push: Pulse,
    /// Last frame's horizontal velocity.
    velocity: Option<Vec3>,
    /// Shares of the turn and strafe rolls, -1..1, and of the widening, 0..1.
    turn: f32,
    strafe: f32,
    wide: f32,
    widening: f32,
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

    /// One frame. `dt` 0 (paused) holds everything where it is.
    pub fn update(&mut self, input: &FeelInput, look: Look, p: &FeelParams, dt: f32) -> FeelOffset {
        let dt = safe_dt(dt);
        let velocity = if input.velocity.is_finite() { Vec3::new(input.velocity.x, 0.0, input.velocity.z) } else { Vec3::ZERO };
        let turn_rate = if input.turn_rate.is_finite() { input.turn_rate } else { 0.0 };
        let ahead = Vec3::new(look.yaw.sin(), 0.0, look.yaw.cos());
        let full_speed = p.full_speed.max(MIN_TIME);
        let speed = velocity.length();

        self.dip.kick(share(input.events.landing, p.dip_from, p.dip_full), p.dip_time);
        self.step.kick(input.events.steps.clamp(0.0, 1.0) * (speed / full_speed).min(1.0), p.step_time);
        let down = p.dip * self.dip.advance(p.dip_time, dt).clamp(0.0, 1.0) + p.step * self.step.advance(p.step_time, dt).clamp(0.0, 1.0);

        // The eye stays behind what the body gains along the look, and runs on past what it loses.
        let gained = (velocity - self.velocity.replace(velocity).unwrap_or(velocity)).dot(ahead);
        let along = p.push * self.push.advance_pushed(-gained / full_speed, p.push_time, dt).clamp(-1.0, 1.0);

        let lean = (velocity.dot(ahead) * turn_rate / G).atan() / FRAC_PI_4;
        let ease = ease_factor(p.roll_halflife, dt);
        self.turn += (lean.clamp(-1.0, 1.0) - self.turn) * ease;
        self.strafe += ((-velocity.dot(look.right()) / full_speed).clamp(-1.0, 1.0) - self.strafe) * ease;

        let wide = smoothstep(share(speed, p.widen_from, full_speed));
        self.wide += (wide - self.wide) * ease_factor(p.widen_halflife, dt);
        self.widening = p.widen * self.wide;

        FeelOffset { eye: ahead * along - Vec3::Y * down, roll: p.roll_turn * self.turn + p.roll_strafe * self.strafe }
    }
}

/// A vertical field of view (radians) made wider: `widening` is the share added to the view's
/// width on screen, so a narrow (zoomed) view keeps its zoom. 0 gives `fov` back exactly.
pub fn widened(fov: f32, widening: f32) -> f32 {
    if widening <= 0.0 { fov } else { 2.0 * ((fov * 0.5).tan() * (1.0 + widening)).atan() }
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
}
