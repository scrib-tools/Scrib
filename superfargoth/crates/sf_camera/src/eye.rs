//! The first-person eye on the drawn head (`docs/specs/first-person-eye.md` "Eye rig"): the eye
//! starts from the drawn head joint, so every race, stance, seat and climb is right by
//! construction; the head's height and sideways motion is damped by an amount per move; looking
//! down moves the eye forward and down, over the chest. Rotation is the player's look alone: no
//! head yaw, pitch or roll enters here. The wall probe comes after ([`crate::ArmCollision`], cast
//! from the body's axis out to the eye).
//!
//! The numbers are live tunables (`camera.fp.*`, [`TUNABLES`]) the host reads into [`EyeParams`];
//! with [`RIG`] off it gives none, and the shell keeps its fixed eye.

use glam::Vec3;
use sf_controller::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::{CollisionParams, Look, ease_factor, smoothstep};

/// `camera.fp.rig`: the old fixed eye or the new one, live.
pub const RIG: Def<bool> = def!(bool "camera.fp.rig" = true)
    .help("First person: the eye sits on the drawn head (off: the fixed eye 1.62 m above the feet)")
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
knob!(/// [`EyeParams::max_lag`].
    LAG_MAX_M, "camera.fp.lag_max_m" = 0.12, 0.0..1.0, Meters, "The steadied head never trails the drawn one by more");
knob!(/// [`CollisionParams::radius`] of the eye's wall probe.
    PROBE_RADIUS_M, "camera.fp.probe_radius_m" = 0.15, 0.02..0.3, Meters, "Radius kept free round the first-person eye (covers the near plane's corners)");
knob!(/// [`CollisionParams::margin`] of the eye's wall probe.
    PROBE_MARGIN_M, "camera.fp.probe_margin_m" = 0.02, 0.0..0.2, Meters, "Extra gap between that radius and a wall");
knob!(/// [`CollisionParams::out_halflife`] of the eye's wall probe.
    PROBE_OUT_S, "camera.fp.probe_out_s" = 0.1, 0.0..1.0, Seconds, "Half-life of the eye's way back out from a wall");
knob!(/// [`EyeParams::near`].
    NEAR_M, "camera.fp.near_m" = 0.1, 0.01..0.3, Meters, "First-person near plane, looking level");
knob!(/// [`EyeParams::near_down`].
    NEAR_DOWN_M, "camera.fp.near_down_m" = 0.04, 0.01..0.3, Meters, "First-person near plane, looking fully down");

/// The eye's live tunables (`camera.fp.*`).
pub const TUNABLES: &[&dyn AnyDef] = &[
    &RIG,
    &UP_M,
    &FORWARD_M,
    &DOWN_START_DEG,
    &DOWN_FULL_DEG,
    &DOWN_FORWARD_M,
    &DOWN_DROP_M,
    &STEADY_S,
    &FOLLOW,
    &FOLLOW_S,
    &LAG_MAX_M,
    &PROBE_RADIUS_M,
    &PROBE_MARGIN_M,
    &PROBE_OUT_S,
    &NEAR_M,
    &NEAR_DOWN_M,
];

/// The eye rig's numbers (angles in radians, positive down where they say so).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EyeParams {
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
    /// The steady head never trails the drawn one by more than this, metres.
    pub max_lag: f32,
    /// The cast from the body's axis out to the eye.
    pub probe: CollisionParams,
    /// Near plane looking level, and looking fully down, metres.
    pub near: f32,
    pub near_down: f32,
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
}

impl EyeParams {
    /// The numbers as `read` gives them (the live store, or each default).
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self {
            up: read(&UP_M),
            forward: read(&FORWARD_M),
            down_start: read(&DOWN_START_DEG).to_radians(),
            down_full: read(&DOWN_FULL_DEG).to_radians(),
            down_forward: read(&DOWN_FORWARD_M),
            down_drop: read(&DOWN_DROP_M),
            halflife: read(&STEADY_S),
            follow: read(&FOLLOW),
            follow_halflife: read(&FOLLOW_S),
            max_lag: read(&LAG_MAX_M),
            probe: CollisionParams { radius: read(&PROBE_RADIUS_M), margin: read(&PROBE_MARGIN_M), out_halflife: read(&PROBE_OUT_S), ..CollisionParams::default() },
            near: read(&NEAR_M),
            near_down: read(&NEAR_DOWN_M),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct EyeState {
    /// The low-passed head, relative to the root.
    steady: Vec3,
    follow: f32,
}

/// The rig's state (presentation; one per camera).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EyeRig {
    state: Option<EyeState>,
}

impl EyeRig {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts again on the next head given (a view switch).
    pub fn reset(&mut self) {
        self.state = None;
    }

    /// The eye before the wall probe. `head`: the drawn head joint relative to the drawn root, in
    /// world axes; the result is in the same frame. `follow`: the current move's own amount.
    /// Relative to the root, so travel is followed exactly and only the pose is damped. Ahead and
    /// back (along the look) the head is followed whole: damped there, a leaning chest would
    /// catch the eye up.
    pub fn update(&mut self, head: Vec3, look: Look, follow: Option<f32>, p: &EyeParams, dt: f32) -> Vec3 {
        let goal = follow.unwrap_or(p.follow).clamp(0.0, 1.0);
        let state = self.state.get_or_insert(EyeState { steady: head, follow: goal });
        state.follow += (goal - state.follow) * ease_factor(p.follow_halflife, dt);
        state.steady += (head - state.steady) * ease_factor(p.halflife, dt);
        let lag = (head - state.steady).clamp_length_max(p.max_lag.max(0.0));
        state.steady = head - lag;
        let ahead = Vec3::new(look.yaw.sin(), 0.0, look.yaw.cos());
        let damped = lag - ahead * lag.dot(ahead);
        let down = p.down(look.pitch);
        head - damped * (1.0 - state.follow) + Vec3::Y * (p.up - p.down_drop * down) + ahead * (p.forward + p.down_forward * down)
    }
}
