//! Crossing one navmesh link with a body's own moves (`docs/specs/nav.md`, "Links"): a state machine
//! that says, tick by tick, where to push the stick and when to press, and reads back whether the
//! move really began and where the body stands after it. It never moves the body.
//!
//! A mantle or vault: line up on the link's start, press up at the face. A drop: walk off the edge. A
//! jump: step back for a run-up, run and jump at the edge.

use glam::{Vec2, Vec3};
use sf_nav::TraverseKind;

/// How a crossing is timed and measured (bound from `ai.nav.link.*` tunables in `sf_ai_bevy`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrossRules {
    /// Seconds a crossing may take, and more per meter of the link.
    pub timeout_s: f32,
    pub timeout_per_m_s: f32,
    /// Seconds after a press until its move must have begun.
    pub start_s: f32,
    /// Presses before the crossing gives up.
    pub presses: u32,
    /// Lined up this near the link's start (seen from above), meters.
    pub line_up_m: f32,
    /// Run-up before a jump, meters.
    pub run_up_m: f32,
    /// The feet this near the far end have crossed, seen from above and in height, meters.
    pub land_m: f32,
}

/// Why a crossing failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CrossFail {
    /// It took too long.
    Timeout,
    /// The body was stopped on its way, or landed elsewhere.
    Blocked,
    /// The press began no move here.
    NoMove,
    /// The link went away before the move began.
    Lost,
    /// A blow took the body over.
    Interrupted,
}

/// The body and the world this tick; positions in meters from the link's start.
#[allow(clippy::struct_excessive_bools, reason = "independent facts of one tick")]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CrossSense {
    pub feet: Vec3,
    pub grounded: bool,
    /// A traversal move of the body's own rules runs.
    pub in_move: bool,
    /// Another owner holds the body: a reaction, a knockdown, death.
    pub forced: bool,
    /// The link is no longer on the mesh.
    pub lost: bool,
    /// Clear ground behind the link's start, away from its far end, meters.
    pub room_behind: f32,
    pub dt: f32,
}

/// What the body's input is this tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CrossInput {
    /// World XZ, length up to 1.
    pub stick: Vec2,
    pub press: Option<CrossPress>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrossPress {
    /// Up onto or over what stands ahead.
    Up,
    Jump,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    /// To the start, or back from it for a run-up.
    LineUp,
    RunUp,
    /// Pressed; the move must begin.
    Pressed { left_s: f32 },
    /// The move runs, or the body is in the air.
    Under,
    /// A blow took over: until the body stands again.
    Taken,
}

/// One crossing under way.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkCross {
    kind: TraverseKind,
    /// The far end from the start.
    to: Vec3,
    step: Step,
    presses: u32,
    left_s: f32,
    /// Why the crossing is given up as soon as the body stands.
    late: Option<CrossFail>,
}

/// The stick towards a point `off` away, slower over the last half meter.
fn towards(off: Vec2) -> Vec2 {
    // tunables: const (a proportional stop: full stick beyond half a meter)
    (off / 0.5).clamp_length_max(1.0)
}

fn flat(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}

impl LinkCross {
    /// A crossing from the origin to `to`.
    pub fn new(kind: TraverseKind, to: Vec3, rules: &CrossRules) -> Self {
        Self {
            kind,
            to,
            step: Step::LineUp,
            presses: 0,
            left_s: rules.timeout_s + rules.timeout_per_m_s * to.length(),
            late: None,
        }
    }

    /// Whether the body has left the ground or its start for good: the link's end no longer matters,
    /// only where the body lands.
    pub fn under_way(&self) -> bool {
        matches!(self.step, Step::Under | Step::Taken)
    }

    /// The way over, seen from above.
    pub fn dir(&self) -> Vec2 {
        flat(self.to).normalize_or_zero()
    }

    /// One tick: the input, and the end of the crossing once the body stands on the ground.
    pub fn step(&mut self, s: &CrossSense, r: &CrossRules) -> (CrossInput, Option<Result<(), CrossFail>>) {
        let still = CrossInput::default();
        self.left_s -= s.dt;
        if s.forced {
            self.step = Step::Taken;
            return (still, None);
        }
        let ended = s.grounded && !s.in_move;
        if self.step == Step::Taken {
            return (still, ended.then_some(Err(CrossFail::Interrupted)));
        }
        // A body in the middle of a move is let land first; the reason is kept.
        if self.left_s <= 0.0 {
            self.late.get_or_insert(CrossFail::Timeout);
        }
        if s.lost && !self.under_way() {
            self.late.get_or_insert(CrossFail::Lost);
        }
        if let Some(why) = self.late.filter(|_| ended) {
            return (still, Some(self.landed(s, r).ok_or(why)));
        }
        let to_far = flat(self.to - s.feet);
        let dir = self.dir();
        if matches!(self.step, Step::Pressed { .. }) && !ended {
            self.step = Step::Under;
        }
        match self.step {
            Step::LineUp => (self.line_up(s, r), None),
            Step::RunUp => {
                let jump = flat(s.feet).dot(dir) >= -r.line_up_m;
                let press = jump.then(|| self.press(r, CrossPress::Jump));
                (CrossInput { stick: dir, press }, None)
            }
            Step::Pressed { left_s } if left_s > 0.0 => {
                self.step = Step::Pressed { left_s: left_s - s.dt };
                let stick = if self.kind == TraverseKind::Drop { dir * WALK } else { dir };
                (CrossInput { stick, press: None }, None)
            }
            Step::Pressed { .. } => {
                if self.presses >= r.presses {
                    return (still, Some(Err(CrossFail::NoMove)));
                }
                self.step = Step::LineUp;
                (still, None)
            }
            Step::Under if ended => {
                // Off a step on the way to the edge, or a hop that never left: still this side.
                match self.landed(s, r) {
                    Some(()) => (still, Some(Ok(()))),
                    None => (still, Some(Err(CrossFail::Blocked))),
                }
            }
            // A warp steers itself; in the air the stick holds the line to the landing.
            Step::Under if s.in_move => (still, None),
            Step::Under => (CrossInput { stick: towards(to_far), press: None }, None),
            Step::Taken => (still, None),
        }
    }

    fn landed(&self, s: &CrossSense, r: &CrossRules) -> Option<()> {
        let off = self.to - s.feet;
        (flat(off).length() <= r.land_m && off.y.abs() <= r.land_m).then_some(())
    }

    fn press(&mut self, r: &CrossRules, what: CrossPress) -> CrossPress {
        self.presses += 1;
        self.step = Step::Pressed { left_s: r.start_s };
        what
    }

    fn line_up(&mut self, s: &CrossSense, r: &CrossRules) -> CrossInput {
        let dir = self.dir();
        let back = if self.kind == TraverseKind::Jump { r.run_up_m.min(s.room_behind) } else { 0.0 };
        let off = -dir * back - flat(s.feet);
        if off.length() > r.line_up_m {
            return CrossInput { stick: towards(off), press: None };
        }
        match self.kind {
            TraverseKind::Jump => {
                self.step = Step::RunUp;
                CrossInput { stick: dir, press: None }
            }
            // Off the edge at a walk; it counts as begun once the feet leave the ground.
            TraverseKind::Drop => {
                self.presses += 1;
                self.step = Step::Pressed { left_s: r.timeout_s };
                CrossInput { stick: dir * WALK, press: None }
            }
            _ => {
                let press = self.press(r, CrossPress::Up);
                CrossInput { stick: dir, press: Some(press) }
            }
        }
    }
}

/// The stick of a walk, not a run.
// tunables: const (half stick: under every run threshold, still a brisk walk)
const WALK: f32 = 0.5;

/// Who may use which link. Two bodies never share a link, nor two so near each other that the bodies
/// would touch (the way back among them). First come, first served: a body also waits for one that
/// asked before it and still waits, so neither direction starves the other.
#[derive(Clone, Debug)]
pub struct LinkClaims<K> {
    asked: Vec<Claim<K>>,
}

#[derive(Clone, Debug)]
struct Claim<K> {
    who: K,
    space: sf_world::WorldspaceId,
    from: sf_coords::WorldPos,
    to: sf_coords::WorldPos,
    granted: bool,
}

impl<K> Default for LinkClaims<K> {
    fn default() -> Self {
        Self { asked: Vec::new() }
    }
}

impl<K: Copy + PartialEq> LinkClaims<K> {
    /// Queues `who` for the way from `from` to `to`; a body asks for one at a time.
    pub fn ask(&mut self, who: K, from: &sf_world::Location, to: &sf_world::Location) {
        self.release(who);
        self.asked.push(Claim { who, space: from.worldspace.clone(), from: from.pos, to: to.pos, granted: false });
    }

    pub fn release(&mut self, who: K) {
        self.retain(|w| w != who);
    }

    pub fn retain(&mut self, keep: impl Fn(K) -> bool) {
        self.asked.retain(|c| keep(c.who));
    }

    /// Grants what is free, in the order it was asked for. `clearance`: how far apart two ways must
    /// be, seen from above, and `height` a body's.
    pub fn grant(&mut self, clearance: f32, height: f32) {
        for i in 0..self.asked.len() {
            let c = &self.asked[i];
            let free = c.granted
                || !self.asked.iter().enumerate().any(|(j, o)| (j < i || o.granted) && j != i && c.meets(o, clearance, height));
            self.asked[i].granted = free;
        }
    }

    pub fn holds(&self, who: K) -> bool {
        self.asked.iter().any(|c| c.granted && c.who == who)
    }

    pub fn is_empty(&self) -> bool {
        self.asked.is_empty()
    }
}

impl<K> Claim<K> {
    fn meets(&self, o: &Self, clearance: f32, height: f32) -> bool {
        if self.space != o.space {
            return false;
        }
        let (b, c, d) = (self.from.delta_f32(self.to), self.from.delta_f32(o.from), self.from.delta_f32(o.to));
        let over = |lo: f32, hi: f32, lo2: f32, hi2: f32| lo < hi2 + height && lo2 < hi + height;
        over(b.y.min(0.0), b.y.max(0.0), c.y.min(d.y), c.y.max(d.y))
            && segments_apart(Vec2::ZERO, flat(b), flat(c), flat(d)) < clearance
    }
}

/// The least distance between the segments `a0 a1` and `b0 b1`.
fn segments_apart(a0: Vec2, a1: Vec2, b0: Vec2, b1: Vec2) -> f32 {
    let side = |from: Vec2, to: Vec2, at: Vec2| (to - from).perp_dot(at - from);
    if side(a0, a1, b0) * side(a0, a1, b1) < 0.0 && side(b0, b1, a0) * side(b0, b1, a1) < 0.0 {
        return 0.0;
    }
    let to_line = |from: Vec2, to: Vec2, at: Vec2| {
        let way = to - from;
        let t = ((at - from).dot(way) / way.length_squared().max(1e-6)).clamp(0.0, 1.0);
        at.distance(from + way * t)
    };
    to_line(a0, a1, b0).min(to_line(a0, a1, b1)).min(to_line(b0, b1, a0)).min(to_line(b0, b1, a1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_coords::WorldPos;
    use sf_world::{Location, WorldspaceId};

    fn at(x: f32, y: f32, z: f32) -> Location {
        Location::new(WorldspaceId::new("yard"), WorldPos::ORIGIN.offset(Vec3::new(x, y, z)))
    }

    #[test]
    fn a_ledge_is_one_bodys_at_a_time_both_ways_and_in_turn() {
        let mut claims = LinkClaims::default();
        let (low, high) = (at(0.0, 0.0, 0.0), at(1.0, 1.0, 0.0));
        claims.ask('a', &low, &high);
        claims.ask('b', &high, &low);
        claims.ask('c', &at(0.0, 0.0, 0.5), &at(1.0, 1.0, 0.5));
        claims.ask('d', &at(0.0, 0.0, 5.0), &at(1.0, 1.0, 5.0));
        claims.grant(1.0, 1.8);
        assert_eq!("abcd".chars().filter(|&w| claims.holds(w)).collect::<String>(), "ad");
        claims.release('a');
        claims.grant(1.0, 1.8);
        assert!(claims.holds('b') && !claims.holds('c'), "in the order they asked");
        claims.retain(|w| w != 'b');
        claims.grant(1.0, 1.8);
        assert!(claims.holds('c'));
    }
}
