//! Leaning into a swing: a fighter whose target stands lower or higher than itself bends its trunk toward it, and the
//! blade goes with the trunk. Moves are authored against a body of the fighter's own size on level ground, so without
//! this a sword passes over anything knee-high, and under a foe up the slope.
//!
//! The angle comes from the difference between the two bodies' middles, so two fighters of one size on level ground
//! never lean. It follows the target until the move's first hit window opens and is held from there to the end of the
//! last one (as `NoTurn` holds the facing: a target that moves away in the window is not chased), then goes back. Only
//! movesets whose sheet has a `lean` do ([`LeanDef`]): the rig has to be able to show it (an `AimPitch` in its graph).

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use sf_tunables::{Def, Net, Unit, def};

pub const ENABLED: Def<bool> = def!(bool "combat.lean.enabled" = false)
    .help("A swing at a lower or higher target leans the body and the blade toward it")
    .net(Net::Gameplay);
pub const RATE: Def<f32> = def!(float "combat.lean.rate_deg_s" = 240.0)
    .range(30.0, 1440.0)
    .unit(Unit::Degrees)
    .help("How fast a fighter bends toward a lower or higher target, and back, per second")
    .net(Net::Gameplay);

/// How a moveset's rig leans into its swings, authored `lean: (pivot: 0.68, down: 40.0, up: 25.0)`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeanDef {
    /// Where the trunk bends, as a share of the body's height.
    pub pivot: f32,
    /// The most it bends down and up, degrees.
    pub down: f32,
    pub up: f32,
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
    /// The lean that brings a blade meant for a body whose middle is level with the fighter's own down (or up) to one
    /// `rise` m above it, `dist` m away.
    #[must_use]
    pub fn toward(&self, rise: f32, dist: f32) -> f32 {
        let angle = (-rise / dist.max(1e-3)).clamp(-1.0, 1.0).asin();
        angle.clamp(-self.up.to_radians(), self.down.to_radians())
    }
}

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

    const DEF: LeanDef = LeanDef { pivot: 0.68, down: 40.0, up: 25.0 };

    #[test]
    fn a_lean_brings_a_level_blade_to_the_target() {
        // The blade at the pivot's height, 1.5 m out, a target 0.6 m lower.
        let lean = DEF.toward(-0.6, 1.5);
        let tip = leaned(Vec3::new(0.0, 1.2, 1.5), lean, 1.2);
        assert!((tip.y - 0.6).abs() < 1e-4, "{tip}");
        // Higher: up; level: not at all; too steep: as far as the rig bends.
        assert!(DEF.toward(0.3, 1.5) < 0.0);
        assert!(DEF.toward(0.0, 1.5).abs() < 1e-6);
        assert!((DEF.toward(-2.0, 0.5) - 40f32.to_radians()).abs() < 1e-6);
        assert!((DEF.toward(2.0, 0.0) + 25f32.to_radians()).abs() < 1e-6);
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
