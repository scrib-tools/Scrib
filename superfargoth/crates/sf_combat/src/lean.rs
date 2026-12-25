//! Leaning into a swing: a fighter whose target stands lower or higher than itself bends its trunk toward it, and the
//! blade goes with the trunk. Moves are authored against a body of the fighter's own size on level ground, so without
//! this a sword passes over anything knee-high, and under a foe up the slope.
//!
//! The angle is the smallest one with which the move's own blade goes well into the target's hurt shape, so a swing that
//! lands upright (two fighters of one size on level ground) never bends; one that only grazes does. The target is taken where
//! it will be as the blade comes, if it goes on as it goes. It is followed until the move's first hit window opens and the
//! angle is held from there to the end of the last one (as `NoTurn` holds the facing: a target that turns off in the window is
//! not chased), then goes back. Only movesets whose sheet has a `lean` do ([`LeanDef`]): the rig has to be able to show it
//! (an `AimPitch` in its graph).
//!
//! A swing whose command says how high it goes ([`sf_action::Command::swing_pitch`]: a player in first person) takes that
//! instead of a solved angle, and follows it to the end of the last window: the player aims, nothing is held.

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use sf_tunables::{Def, Net, Source, Unit, def};

pub const ENABLED: Def<bool> = def!(bool "combat.lean.enabled" = true)
    .help("A swing at a lower or higher target leans the body and the blade toward it")
    .source(Source::Owner("2026-12-24: on by default"))
    .net(Net::Gameplay);
pub const RATE: Def<f32> = def!(float "combat.lean.rate_deg_s" = 240.0)
    .range(30.0, 1440.0)
    .unit(Unit::Degrees)
    .help("How fast a fighter bends toward a lower or higher target, and back, per second")
    .net(Net::Gameplay);
pub const VIEW_PITCH: Def<bool> = def!(bool "combat.lean.view_pitch.enabled" = false)
    .help("First person: a swing goes up and down with the look, body and blade")
    .net(Net::Gameplay);

/// What makes fighters lean, and how fast (the tunables above).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LeanRules {
    /// Rad/s ([`RATE`]).
    pub rate: f32,
    /// Toward a target ([`ENABLED`]).
    pub to_target: bool,
    /// Where a command points its swing ([`sf_action::Command::swing_pitch`], [`VIEW_PITCH`]).
    pub by_view: bool,
}

/// How a moveset's rig leans into its swings, authored `lean: (pivot: 0.68, down: 40.0, up: 25.0, sink: 0.1, seek: 2.4, cone: 50.0)`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeanDef {
    /// Where the trunk bends, as a share of the body's height.
    pub pivot: f32,
    /// The most it bends down and up, degrees.
    pub down: f32,
    pub up: f32,
    /// How far the body sinks into its knees at the most it bends down, a share of its height.
    #[serde(default)]
    pub sink: f32,
    /// Without a lock-on or soft-aim target the swing leans to the nearest living body at most this far away, m, and this
    /// many degrees to either side of straight ahead (0: only to a chosen target).
    #[serde(default)]
    pub seek: f32,
    #[serde(default)]
    pub cone: f32,
}

/// A fighter's lean, radians: forward and down is positive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Lean {
    pub now: f32,
    /// Before this tick (the sweep goes from one to the other).
    pub prev: f32,
    /// What it goes to.
    pub want: f32,
}

impl Lean {
    /// One tick: toward `want` by at most `step` radians.
    pub fn advance(&mut self, step: f32) {
        self.prev = self.now;
        self.now += (self.want - self.now).clamp(-step, step);
    }

    /// The lean a share `f` of the way through the tick.
    #[must_use]
    pub fn at(&self, f: f32) -> f32 {
        self.prev + (self.now - self.prev) * f
    }
}

impl LeanDef {
    /// The lean of a swing pointed `pitch` radians up, as far as the trunk bends.
    #[must_use]
    pub fn pointed(&self, pitch: f32) -> f32 {
        if pitch.is_finite() { (-pitch).clamp(-self.up.to_radians(), self.down.to_radians()) } else { 0.0 }
    }

    /// How far a body `height` m high sinks at `lean`, m.
    #[must_use]
    pub fn sunk(&self, lean: f32, height: f32) -> f32 {
        let most = self.down.to_radians();
        if lean > 0.0 && most > 0.0 { (lean / most).min(1.0) * self.sink * height } else { 0.0 }
    }

    /// `point` of a body `height` m high, in root space, after it bent by `lean`.
    #[must_use]
    pub fn bend(&self, point: Vec3, lean: f32, height: f32) -> Vec3 {
        leaned(point, lean, self.pivot * height) - Vec3::Y * self.sunk(lean, height)
    }

    /// The smallest lean, radians, whose `gap` (blade to body, m, negative inside) is at least `depth` deep: none when the
    /// upright blade already is. With no lean deep enough, the one that goes deepest or comes closest.
    #[must_use]
    pub fn least(&self, depth: f32, gap: impl Fn(f32) -> f32) -> f32 {
        let mut best = (gap(0.0), 0.0);
        if best.0 <= -depth {
            return 0.0;
        }
        let mut deg = STEP_DEG;
        while deg < self.down.max(self.up) + STEP_DEG {
            for lean in [deg.min(self.down).to_radians(), -deg.min(self.up).to_radians()] {
                let g = gap(lean);
                if g <= -depth {
                    return lean;
                }
                if g < best.0 {
                    best = (g, lean);
                }
            }
            deg += STEP_DEG;
        }
        best.1
    }
}

/// Between two leans [`LeanDef::least`] tries: about half a hand at a sword's reach.
// tunables: const (resolution of a solver)
const STEP_DEG: f32 = 3.0;

/// `point` of a body in root space (feet at the origin, facing +Z) after its trunk bent by `lean` about `pivot` m above
/// the feet.
#[must_use]
pub fn leaned(point: Vec3, lean: f32, pivot: f32) -> Vec3 {
    let about = Vec3::Y * pivot;
    about + Quat::from_rotation_x(lean) * (point - about)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEF: LeanDef = LeanDef { pivot: 0.68, down: 40.0, up: 25.0, sink: 0.1, seek: 2.0, cone: 45.0 };

    #[test]
    fn the_least_lean_that_reaches_is_taken() {
        // A blade's tip at the pivot's height, 1.5 m out; the target a ball of 0.2 m, `y` high.
        let gap = |y: f32| move |a: f32| leaned(Vec3::new(0.0, 1.2, 1.5), a, 1.2).distance(Vec3::new(0.0, y, 1.35)) - 0.2;
        let low = DEF.least(0.05, gap(0.6));
        assert!(gap(0.6)(low) <= -0.05 && gap(0.6)(low - STEP_DEG.to_radians()) > -0.05, "{low}");
        assert!(DEF.least(0.05, gap(1.6)) < 0.0);
        // Deep enough upright: no lean. Only grazed: into the body.
        assert_eq!(DEF.least(0.05, gap(1.2)).to_bits(), 0f32.to_bits());
        let graze = gap(1.33);
        assert!((-0.05..0.0).contains(&graze(0.0)) && graze(DEF.least(0.05, graze)) <= -0.05, "{}", graze(0.0));
        // Out of its bend: as far as it goes.
        assert!((DEF.least(0.05, gap(-1.0)) - 40f32.to_radians()).abs() < 1e-6);
    }

    #[test]
    fn a_body_sinks_as_it_bends_down_and_never_up() {
        let full = 40f32.to_radians();
        let at = Vec3::new(0.0, 0.68 * 1.8, 0.0);
        assert!((DEF.bend(at, full, 1.8).y - (at.y - 0.18)).abs() < 1e-5);
        assert!((DEF.sunk(full * 0.5, 1.8) - 0.09).abs() < 1e-5);
        assert!(DEF.sunk(-full, 1.8).abs() < 1e-6 && DEF.sunk(0.0, 1.8).abs() < 1e-6);
    }

    #[test]
    fn a_lean_moves_at_its_rate_and_stops_there() {
        let mut l = Lean { want: 0.5, ..Lean::default() };
        l.advance(0.2);
        assert_eq!((l.prev, l.now), (0.0, 0.2));
        assert!((l.at(0.5) - 0.1).abs() < 1e-6);
        for _ in 0..3 {
            l.advance(0.2);
        }
        assert!((l.now - 0.5).abs() < 1e-6);
    }
}
