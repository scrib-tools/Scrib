//! Balance after a push: a body stands, catches itself with steps, or falls (stumble.md "Design").
//!
//! The body is a stick on its foot with its weight at height `h`: with `w = sqrt(g / h)`, the point `p = x + v / w` is where
//! the foot has to be for the weight to come to rest over it. A step lands there, at most [`BalanceParams::step`] long.
//! While it is in the air `p` runs off by `exp(w * step_time)`, so a push whose `p` starts beyond what a step takes back
//! can't be caught: [`Balance::push`] knows at once.

use glam::Vec2;
use sf_tunables::{AnyDef, Def, Net, Source, Unit, def};

// spec: superfargoth/docs/specs/stumble.md
pub const ENABLED: Def<bool> = def!(bool "body.stumble.enabled" = false)
    .help("A pushed body takes steps to catch itself and falls when it can't; off: pushes don't move anybody's feet")
    .source(Source::Guess)
    .net(Net::Gameplay);
pub const MASS_KG: Def<f32> = def!(float "body.stumble.mass_kg" = 75.0)
    .range(20.0, 400.0)
    .help("Weight a push has to move; more: steadier")
    .source(Source::Guess)
    .net(Net::Gameplay);
pub const FOOT_M: Def<f32> = def!(float "body.stumble.foot_m" = 0.12)
    .range(0.0, 0.5)
    .unit(Unit::Meters)
    .help("How far the balance may go off the feet before a step is needed")
    .source(Source::Guess)
    .net(Net::Gameplay);
pub const STEP_M: Def<f32> = def!(float "body.stumble.step_m" = 0.7)
    .range(0.1, 1.5)
    .unit(Unit::Meters)
    .help("The longest step that catches a push")
    .source(Source::Guess)
    .net(Net::Gameplay);
pub const STEP_S: Def<f32> = def!(float "body.stumble.step_s" = 0.25)
    .range(0.1, 0.8)
    .unit(Unit::Seconds)
    .help("How long such a step takes; quicker: harder to knock down")
    .source(Source::Guess)
    .net(Net::Gameplay);
pub const STEPS_MAX: Def<u32> = def!(count "body.stumble.steps_max" = 4)
    .range(0, 20)
    .help("Steps after which a body that is still off balance falls")
    .source(Source::Guess)
    .net(Net::Gameplay);
pub const DOWNHILL: Def<f32> = def!(float "body.stumble.downhill" = 0.6)
    .range(0.0, 2.0)
    .help("Share of a step lost per metre of drop over a metre of way, when pushed downhill")
    .source(Source::Guess)
    .net(Net::Gameplay);
pub const ACTIVE_MAX: Def<u32> = def!(count "body.stumble.active_max" = 4)
    .range(0, 16)
    .help("How many people at once catch themselves with the game's full body physics, where it has one; the others take computed steps")
    .source(Source::Guess);

/// This module's tunables (a game's catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED, &MASS_KG, &FOOT_M, &STEP_M, &STEP_S, &STEPS_MAX, &DOWNHILL, &ACTIVE_MAX];

/// Height of the weight as a share of the body's height.
const WEIGHT_AT: f32 = 0.55; // tunables: const (body measure)
/// Slower than this the weight has come to rest, m/s.
const REST: f32 = 0.08; // tunables: const (below what a gait shows)

/// How well a body catches itself (the tunables above).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BalanceParams {
    pub mass: f32,
    pub foot: f32,
    pub step: f32,
    pub step_time: f32,
    pub steps_max: u32,
    pub downhill: f32,
    pub gravity: f32,
}

impl Default for BalanceParams {
    fn default() -> Self {
        Self {
            mass: MASS_KG.default_value(),
            foot: FOOT_M.default_value(),
            step: STEP_M.default_value(),
            step_time: STEP_S.default_value(),
            steps_max: STEPS_MAX.default_value(),
            downhill: DOWNHILL.default_value(),
            gravity: 9.81, // tunables: const (gravity, as MoverParams)
        }
    }
}

impl BalanceParams {
    fn rate(&self, height: f32) -> f32 {
        (self.gravity / (WEIGHT_AT * height).max(0.05)).sqrt()
    }

    /// The step's reach on ground that falls by `drop` per metre along the push (negative: uphill, no gain).
    fn reach(&self, drop: f32) -> f32 {
        self.step * (1.0 - self.downhill * drop.max(0.0)).max(0.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Footing {
    /// The feet stay where they are.
    Stands,
    /// It is catching itself.
    Steps,
    /// It can't be caught any more.
    Falls,
}

/// A body off its balance. World x and z.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Balance {
    /// The weight off the foot, m.
    weight: Vec2,
    /// Where the foot has to be, off where it is, m.
    point: Vec2,
    /// Time into the step, s.
    time: f32,
    steps: u32,
    stepping: bool,
}

impl Balance {
    /// A push of `impulse` N·s on a body `height` tall; a second one adds to what the first left.
    #[must_use]
    pub fn push(&mut self, impulse: Vec2, height: f32, drop: f32, p: &BalanceParams) -> Footing {
        let w = p.rate(height);
        self.point += impulse / p.mass.max(1.0) / w;
        let off = self.point.length();
        if off <= p.foot {
            return if self.stepping { Footing::Steps } else { Footing::Stands };
        }
        self.stepping = true;
        // The foot's own pressure takes `foot` off what runs away.
        let k = (w * p.step_time).exp();
        let caught = p.reach(drop) / (k - 1.0).max(1e-3) + p.foot;
        if p.steps_max == 0 || off >= caught { Footing::Falls } else { Footing::Steps }
    }

    /// One tick: how it stands, and the speed the body goes at (m/s, x and z).
    #[must_use]
    pub fn step(&mut self, dt: f32, height: f32, drop: f32, p: &BalanceParams) -> (Footing, Vec2) {
        if !self.stepping {
            return (Footing::Stands, Vec2::ZERO);
        }
        let w = p.rate(height);
        let press = self.point.clamp_length_max(p.foot);
        self.point = press + (self.point - press) * (w * dt).exp();
        let before = self.weight;
        self.weight = self.point + (self.weight - self.point) * (-w * dt).exp();
        let velocity = if dt > 0.0 { (self.weight - before) / dt } else { Vec2::ZERO };
        if self.point.length() > p.foot + 1e-4 || self.time > 0.0 {
            self.time += dt;
            if self.time >= p.step_time {
                self.time = 0.0;
                self.steps += 1;
                let foot = self.point.clamp_length_max(p.reach(drop));
                self.point -= foot;
                self.weight -= foot;
                if self.steps >= p.steps_max && self.point.length() > p.foot {
                    return (Footing::Falls, velocity);
                }
            }
        } else if velocity.length() < REST {
            *self = Self::default();
            return (Footing::Stands, velocity);
        }
        (Footing::Steps, velocity)
    }

    /// Steps taken so far.
    #[must_use]
    pub fn steps(&self) -> u32 {
        self.steps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pushes a 1.8 m body and runs it out: how it ended, the steps, the way it went.
    fn shove(ns: f32, drop: f32, p: &BalanceParams) -> (Footing, u32, f32) {
        let mut b = Balance::default();
        let first = b.push(Vec2::X * ns, 1.8, drop, p);
        if first != Footing::Steps {
            return (first, 0, 0.0);
        }
        let (mut way, mut steps) = (0.0, 0);
        for _ in 0..600 {
            steps = steps.max(b.steps());
            let (f, v) = b.step(1.0 / 60.0, 1.8, drop, p);
            assert!(v.is_finite());
            way += v.x / 60.0;
            if f != Footing::Steps {
                return (f, steps, way);
            }
        }
        panic!("{ns} N·s never ends");
    }

    #[test]
    fn a_nudge_stands_a_shove_steps_a_blow_falls() {
        let p = BalanceParams::default();
        assert_eq!(shove(15.0, 0.0, &p).0, Footing::Stands);
        let (light, hard) = (shove(60.0, 0.0, &p), shove(120.0, 0.0, &p));
        println!("60 N·s: {light:?}, 120 N·s: {hard:?}");
        assert!(light.0 == Footing::Stands && light.1 >= 1 && light.2 > 0.0, "{light:?}");
        assert!(hard.1 >= light.1 && hard.2 > light.2, "{hard:?}");
        assert_eq!(shove(300.0, 0.0, &p).0, Footing::Falls);
    }

    #[test]
    fn downhill_and_out_of_steps_fall_sooner() {
        let p = BalanceParams::default();
        assert_eq!(shove(120.0, 0.0, &p).0, Footing::Stands);
        assert_eq!(shove(120.0, 0.7, &p).0, Footing::Falls);
        assert_eq!(shove(120.0, 0.0, &BalanceParams { steps_max: 1, ..p }).0, Footing::Falls);
    }

    #[test]
    fn a_second_push_adds_up_and_an_opposite_one_helps() {
        let p = BalanceParams::default();
        let mut b = Balance::default();
        assert_eq!(b.push(Vec2::X * 100.0, 1.8, 0.0, &p), Footing::Steps);
        let mut c = b;
        assert_eq!(b.push(Vec2::X * 100.0, 1.8, 0.0, &p), Footing::Falls);
        assert_eq!(c.push(Vec2::X * -95.0, 1.8, 0.0, &p), Footing::Steps);
    }
}
