//! Climbing a ladder (`IN43`, `docs/specs/interaction-ladders.md`), pure: where a body is on a ladder's chain and what an
//! input makes of it. Nothing here knows who climbs: the shell (`sf_interaction_bevy::ladder`) gives a player's stick or
//! an operator's.

use glam::Vec3;

use crate::def::{Entrance, LadderDef, Side, SlotDef};
use crate::params::InteractParams;

/// A body on a ladder: how far up the chain it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LadderRide {
    /// Along the chain from its bottom, m.
    pub s_m: f32,
    /// This tick's speed along the chain, up positive, m/s (for whoever draws the climb).
    pub speed_mps: f32,
}

/// Where a step left the rider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LadderAt {
    Between,
    /// At this end and still pushing past it: it steps off there.
    End(Side),
}

impl LadderRide {
    /// On `ladder` at the end on `side` (every side but `Top` is the bottom).
    #[must_use]
    pub fn at_end(ladder: &LadderDef, side: Side) -> Self {
        Self { s_m: if side == Side::Top { length(ladder) } else { 0.0 }, speed_mps: 0.0 }
    }

    /// One tick of `input` in [-1, 1], up positive.
    pub fn step(&mut self, ladder: &LadderDef, input: f32, p: &InteractParams, dt_s: f32) -> LadderAt {
        let input = if input.is_finite() { input.clamp(-1.0, 1.0) } else { 0.0 };
        let mul = if input < 0.0 { p.ladder_down_mul } else { 1.0 };
        let (from, top) = (self.s_m, length(ladder));
        let wish = from + input * p.ladder_speed_mps * mul * dt_s;
        self.s_m = wish.clamp(0.0, top);
        self.speed_mps = if dt_s > 0.0 { (self.s_m - from) / dt_s } else { 0.0 };
        if input > 0.0 && wish >= top {
            LadderAt::End(Side::Top)
        } else if input < 0.0 && wish <= 0.0 {
            LadderAt::End(Side::Bottom)
        } else {
            LadderAt::Between
        }
    }

    /// The end within `reach_m` along the chain, the nearer one first.
    #[must_use]
    pub fn near_end(&self, ladder: &LadderDef, reach_m: f32) -> Option<Side> {
        let up = length(ladder) - self.s_m;
        let (side, left) = if up < self.s_m { (Side::Top, up) } else { (Side::Bottom, self.s_m) };
        (left <= reach_m).then_some(side)
    }
}

/// The chain's length, m.
#[must_use]
pub fn length(ladder: &LadderDef) -> f32 {
    ladder.chain.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// The point `s_m` up the chain (object frame), clamped to its ends.
#[must_use]
pub fn point_at(ladder: &LadderDef, s_m: f32) -> Vec3 {
    let mut left = s_m.max(0.0);
    for w in ladder.chain.windows(2) {
        let len = w[0].distance(w[1]);
        if left <= len {
            return if len > 0.0 { w[0].lerp(w[1], left / len) } else { w[0] };
        }
        left -= len;
    }
    ladder.chain.last().copied().unwrap_or_default()
}

/// The way a climber faces (object frame, horizontal, unit): from the bottom entrance to the chain, else from the chain to
/// the top one, else the slot's own way.
#[must_use]
pub fn facing(slot: &SlotDef, ladder: &LadderDef) -> Vec3 {
    let entrance = |side| slot.entrances.iter().find(|e| e.side == side);
    let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z).try_normalize();
    let first = ladder.chain.first().copied().unwrap_or_default();
    let last = ladder.chain.last().copied().unwrap_or_default();
    entrance(Side::Bottom)
        .and_then(|e| flat(first - e.approach))
        .or_else(|| entrance(Side::Top).and_then(|e| flat(e.approach - last)))
        .or_else(|| flat(slot.local.rotation * Vec3::Z))
        .unwrap_or(Vec3::Z)
}

/// The entrance of `slot` nearest along the chain to a rider at `s_m` that `valid` accepts: where a body put off the
/// ladder stands (a save).
pub fn nearest_end(slot: &SlotDef, ladder: &LadderDef, s_m: f32, valid: impl Fn(&Entrance) -> bool) -> Option<Entrance> {
    let left = |e: &Entrance| if e.side == Side::Top { length(ladder) - s_m } else { s_m };
    slot.entrances.iter().filter(|e| valid(e)).min_by(|a, b| left(a).total_cmp(&left(b))).copied()
}

/// What a climber shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClimbClip {
    #[default]
    Up,
    Down,
    /// At rest where its hands and feet fit: the climb loops' start.
    Idle,
}

/// Slower than this a climber is still, m/s.
// tunables: const (zero of a speed read back, not feel)
const STILL_MPS: f32 = 1e-3;

/// The clip for a climber `s_m` up the chain at `speed_mps`, that showed `was`: its way's loop; still, that loop goes on
/// being held, or [`ClimbClip::Idle`] within `idle_near` (a share of the loop, whose length is `loop_m`) of the loop's start.
#[must_use]
pub fn climb_clip(was: ClimbClip, s_m: f32, speed_mps: f32, loop_m: f32, idle_near: f32) -> ClimbClip {
    if speed_mps > STILL_MPS {
        return ClimbClip::Up;
    }
    if speed_mps < -STILL_MPS {
        return ClimbClip::Down;
    }
    let up = climb_share(ClimbClip::Up, s_m, loop_m);
    match was {
        _ if up.min(1.0 - up) < idle_near => ClimbClip::Idle,
        ClimbClip::Down => ClimbClip::Down,
        ClimbClip::Up | ClimbClip::Idle => ClimbClip::Up,
    }
}

/// How far through its loop `clip` is, in [0, 1), for a climber `s_m` up the chain whose loop climbs `loop_m`. The place
/// alone decides it, so a grip stays on its rung: the way down runs through the loop's poses backwards, and a loop made for
/// it starts where the way up does. 0 for [`ClimbClip::Idle`], which runs on time, and for a loop that climbs nothing.
#[must_use]
pub fn climb_share(clip: ClimbClip, s_m: f32, loop_m: f32) -> f32 {
    let loops = s_m / loop_m;
    if clip == ClimbClip::Idle || loop_m <= 0.0 || !loops.is_finite() {
        return 0.0;
    }
    let share = if clip == ClimbClip::Down { -loops } else { loops }.rem_euclid(1.0);
    // `rem_euclid` rounds a hair below 0 up to 1.
    if share < 1.0 { share } else { 0.0 }
}
