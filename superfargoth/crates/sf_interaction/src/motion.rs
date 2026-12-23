//! An object that is used moves, as data (interaction-outcomes.md "As built (motion)"): the `motions` of an
//! `sf.interact.def`, their validation, and the pose they give an object from its states. Bevy-free; the shell
//! (`sf_interaction_bevy::motion`) applies it to what is drawn.
//!
//! - A motion runs one way while the object's state tags match its `while`, and back when they no longer do: a `move`,
//!   a `turn` about a point, or a `swing` that dies down. Several motions of one object add up, in key order.
//! - [`MotionState::settled_at`] is the pose of a state that was there before anyone looked (a load, a cell entry).

use std::f32::consts::TAU;

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::data::{Checker, FilterData, Problem};
use crate::def::{Frame, TagFilter};

/// A swing under this is at rest, degrees.
// tunables: const (numerical rest of an exponential, below what a pixel shows)
const STILL_DEG: f32 = 0.05;

/// One motion of a def, by name (`motions: { "tilt": Some((while: (all: ["thrown"]), turn: Some(..))) }`). Metres,
/// degrees and seconds, in the object's frame.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MotionData {
    /// The object's states it is out in; at least one tag.
    #[serde(rename = "while")]
    pub during: FilterData,
    /// How far it shifts.
    #[serde(rename = "move")]
    pub shift: Option<Vec3>,
    pub turn: Option<TurnData>,
    pub swing: Option<SwingData>,
    /// The point it turns and swings about.
    pub about: Vec3,
    /// Time out and back; absent: the host's `interact.motion.move_s`. A swing starts at once and has `out_s` only.
    pub in_s: Option<f32>,
    pub out_s: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TurnData {
    pub axis: Vec3,
    pub degrees: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SwingData {
    pub axis: Vec3,
    /// To each side, at the start.
    pub degrees: f32,
    pub hz: f32,
    /// The swing is down to about a third after this long.
    pub fade_s: f32,
}

/// A validated motion.
#[derive(Clone, Debug, PartialEq)]
pub struct Motion {
    pub during: TagFilter,
    shift: Vec3,
    turn: Option<TurnData>,
    swing: Option<SwingData>,
    about: Vec3,
    in_s: Option<f32>,
    out_s: Option<f32>,
}

/// `data` checked; `None` (one issue) when it is not a motion.
pub(crate) fn compile(c: &mut Checker<'_>, field: &str, data: &MotionData) -> Option<Motion> {
    let during = c.filter(&format!("{field}.while"), &data.during)?;
    let axis_ok = |a: Vec3| a.is_finite() && a.length_squared() > 0.0;
    let angle_ok = |d: f32| d.is_finite() && d != 0.0;
    let time_ok = |t: Option<f32>| t.is_none_or(|t| t.is_finite() && t >= 0.0);
    let checks = [
        (during == TagFilter::default(), "while", "names no state: it would never move"),
        (data.shift.is_none() && data.turn.is_none() && data.swing.is_none(), "move", "moves nothing (move, turn, swing)"),
        (data.shift.is_some_and(|m| !m.is_finite()), "move", "not a distance"),
        (data.turn.is_some_and(|t| !axis_ok(t.axis) || !angle_ok(t.degrees)), "turn", "needs an axis and an angle"),
        (
            data.swing.is_some_and(|s| !axis_ok(s.axis) || !angle_ok(s.degrees) || ![s.hz, s.fade_s].iter().all(|v| v.is_finite() && *v > 0.0)),
            "swing",
            "needs an axis, an angle, a rate and a time to fade",
        ),
        (!data.about.is_finite(), "about", "not a point"),
        (!time_ok(data.in_s), "in_s", "not a time"),
        (!time_ok(data.out_s), "out_s", "not a time"),
    ];
    if let Some((_, at, what)) = checks.into_iter().find(|(bad, ..)| *bad) {
        c.issue(Problem::BadValue, &format!("{field}.{at}"), what.into());
        return None;
    }
    Some(Motion {
        during,
        shift: data.shift.unwrap_or_default(),
        turn: data.turn.map(|t| TurnData { axis: t.axis.normalize(), ..t }),
        swing: data.swing.map(|s| SwingData { axis: s.axis.normalize(), ..s }),
        about: data.about,
        in_s: data.in_s,
        out_s: data.out_s,
    })
}

/// Where one motion of one object is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MotionState {
    on: bool,
    /// 0 at rest, 1 out.
    out: f32,
    /// Since the swing began, s; `None`: it has died down.
    swinging: Option<f32>,
    /// The swing's phase at its start, so one begun during another goes on from there.
    phase: f32,
}

impl MotionState {
    /// The state long after `on` became so.
    #[must_use]
    pub fn settled_at(on: bool) -> Self {
        Self { on, out: if on { 1.0 } else { 0.0 }, swinging: None, phase: 0.0 }
    }

    /// The object's states match now, or no longer. Whether that is new.
    pub fn set(&mut self, m: &Motion, on: bool) -> bool {
        if self.on == on {
            return false;
        }
        self.on = on;
        if on && let Some(s) = &m.swing {
            self.phase = (self.swing_deg(s) / s.degrees).clamp(-1.0, 1.0).asin();
            self.swinging = Some(0.0);
        }
        true
    }

    /// `dt` later; `move_s` for the times the record leaves out. Whether it still moves.
    pub fn advance(&mut self, m: &Motion, dt: f32, move_s: f32) -> bool {
        let (end, time) = if self.on { (1.0, m.in_s) } else { (0.0, m.out_s) };
        let step = dt / time.unwrap_or(move_s).max(f32::EPSILON);
        self.out += (end - self.out).clamp(-step, step);
        if let (Some(t), Some(s)) = (&mut self.swinging, &m.swing) {
            *t += dt;
            if s.degrees.abs() * (-*t / s.fade_s).exp() < STILL_DEG || (!self.on && self.out <= 0.0) {
                self.swinging = None;
            }
        }
        (self.out - end).abs() > 0.0 || self.swinging.is_some()
    }

    fn swing_deg(&self, s: &SwingData) -> f32 {
        let Some(t) = self.swinging else { return 0.0 };
        // Going out it swings in full from the first moment; back, it is faded out over `out_s`.
        let share = if self.on { 1.0 } else { smooth(self.out) };
        s.degrees * share * (-t / s.fade_s).exp() * (TAU * s.hz * t + self.phase).sin()
    }
}

fn smooth(x: f32) -> f32 {
    x * x * (3.0 - 2.0 * x)
}

impl Motion {
    /// The object's offset from where it stands, in its own frame.
    #[must_use]
    pub fn offset(&self, s: &MotionState) -> Frame {
        let out = smooth(s.out);
        let turn = self.turn.map_or(Quat::IDENTITY, |t| Quat::from_axis_angle(t.axis, (t.degrees * out).to_radians()));
        let swing = self.swing.map_or(Quat::IDENTITY, |w| Quat::from_axis_angle(w.axis, s.swing_deg(&w).to_radians()));
        let rotation = turn * swing;
        Frame { translation: self.shift * out + self.about - rotation * self.about, rotation }
    }
}

/// The offset of an object with several motions.
#[must_use]
pub fn offset(motions: &[Motion], states: &[MotionState]) -> Frame {
    motions.iter().zip(states).fold(Frame::default(), |at, (m, s)| {
        let o = m.offset(s);
        Frame { translation: at.translation + at.rotation * o.translation, rotation: at.rotation * o.rotation }
    })
}
