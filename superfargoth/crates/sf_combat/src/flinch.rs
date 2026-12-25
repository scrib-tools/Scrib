//! The flinch of a light hit (`docs/specs/combat-hit-feel.md` "Flinch"): while poise holds, a hit forces no reaction move
//! ([`Tier::Additive`]), so the struck body shows it as an offset pose over whatever it plays, by the side the blow came from.
//! Presentation only: it reads the fight and nothing in the fight reads it. The poses and which clip they come from are the
//! content's graph ([`PARAMS`] weigh them).

use serde::{Deserialize, Serialize};
use sf_tunables::{Def, Net, Source, Unit, def};

use crate::react::{Side, Tier};
use crate::step::GuardResult;

pub const ENABLED: Def<bool> = def!(bool "combat.flinch.enabled" = true)
    .help("A light hit that poise holds against shows: the struck upper body gives, in first person the view tilts too")
    .source(Source::Owner("2026-12-24: a player must know when a blow hit"))
    .net(Net::Presentation);
pub const IN_S: Def<f32> = def!(float "combat.flinch.in_s" = 0.05)
    .range(0.0, 0.3)
    .unit(Unit::Seconds)
    .help("How long a flinch takes to its full pose")
    .net(Net::Presentation);
pub const OUT_S: Def<f32> = def!(float "combat.flinch.out_s" = 0.25)
    .range(0.0, 1.0)
    .unit(Unit::Seconds)
    .help("How long a full flinch takes back")
    .net(Net::Presentation);
pub const STRENGTH: Def<f32> = def!(float "combat.flinch.strength" = 1.0)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("How much of the reaction clip's pose a flinch shows")
    .net(Net::Presentation);
pub const SWING_SHARE: Def<f32> = def!(float "combat.flinch.swing_share" = 0.4)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("How much of a flinch is left in an own swing (the drawn blade leaves the one that hits by as much)")
    .net(Net::Presentation);
pub const VIEW_DEG: Def<f32> = def!(float "combat.flinch.view_deg" = 1.5)
    .range(0.0, 6.0)
    .unit(Unit::Degrees)
    .help("First person: how far a full flinch tilts the view away from the blow; the aim stays (the shake setting scales it)")
    .net(Net::Presentation);

/// The graph parameters that weigh the offset poses, 0 to 1, in the order of [`slot`]. A graph without them shows none.
// content: code (one input of the graph per `Side`; which clip each shows is the graph file's)
pub const PARAMS: [&str; 4] = ["flinch.front", "flinch.back", "flinch.left", "flinch.right"];

/// The place of a side in [`PARAMS`] and [`Flinch::weights`].
#[must_use]
pub const fn slot(side: Side) -> usize {
    match side {
        Side::Front => 0,
        Side::Back => 1,
        Side::Left => 2,
        Side::Right => 3,
    }
}

/// Whether a landed hit is one that flinches: poise held, and no guard met it (a guard has its own answer).
#[must_use]
pub fn flinches(tier: Tier, guard: GuardResult) -> bool {
    tier == Tier::Additive && guard == GuardResult::Unguarded
}

/// The live values of `combat.flinch.*`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlinchTuning {
    pub on: bool,
    pub in_s: f32,
    pub out_s: f32,
    pub strength: f32,
    pub swing_share: f32,
    pub view_deg: f32,
}

impl Default for FlinchTuning {
    fn default() -> Self {
        Self::from_values(ENABLED.default_value(), Def::default_value)
    }
}

impl FlinchTuning {
    /// From the tunables' live values.
    pub fn from_values(on: bool, read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self { on, in_s: read(&IN_S), out_s: read(&OUT_S), strength: read(&STRENGTH), swing_share: read(&SWING_SHARE), view_deg: read(&VIEW_DEG) }
    }
}

/// A running flinch: each side's pose rises to the last blow's strength and goes back, so a second blow, from the same side or
/// another, goes on from what shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flinch {
    side: Side,
    strength: f32,
    /// Seconds of rise left.
    rise: f32,
    weights: [f32; 4],
}

impl Flinch {
    /// A blow from `side`; `swinging`: in an own swing.
    pub fn hit(&mut self, side: Side, swinging: bool, t: &FlinchTuning) {
        self.side = side;
        self.strength = t.strength.max(0.0) * if swinging { t.swing_share } else { 1.0 };
        self.rise = t.in_s.max(0.0);
        if self.rise == 0.0 {
            let w = &mut self.weights[slot(side)];
            *w = w.max(self.strength);
        }
    }

    /// Moves on by a frame. The rise takes its part of `dt`, the way back the rest.
    pub fn advance(&mut self, dt: f32, t: &FlinchTuning) {
        let up = dt.clamp(0.0, self.rise);
        let struck = slot(self.side);
        if up > 0.0 {
            let w = &mut self.weights[struck];
            *w += (self.strength - *w).max(0.0) * (up / self.rise).min(1.0);
            self.rise -= up;
        }
        for (i, w) in self.weights.iter_mut().enumerate() {
            let down = if i == struck { dt - up } else { dt };
            if down > 0.0 {
                *w = (*w - down / t.out_s.max(1e-3)).max(0.0);
            }
        }
    }

    /// How much of each side's pose shows ([`PARAMS`]).
    #[must_use]
    pub fn weights(&self) -> [f32; 4] {
        self.weights
    }

    /// Nothing shows any more.
    #[must_use]
    pub fn over(&self) -> bool {
        self.rise <= 0.0 && self.weights.iter().all(|w| *w <= 0.0)
    }

    /// The tilt of a first-person view, radians: (pitch, up positive; roll, counter-clockwise positive), away from the blow.
    #[must_use]
    pub fn view(&self, t: &FlinchTuning) -> (f32, f32) {
        let [front, back, left, right] = self.weights;
        let deg = t.view_deg.to_radians();
        // Struck on the left the head goes over to the right: clockwise.
        ((front - back) * deg, (right - left) * deg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_held_poise_without_a_guard_flinches() {
        assert!(flinches(Tier::Additive, GuardResult::Unguarded));
        assert!(!flinches(Tier::Additive, GuardResult::Held) && !flinches(Tier::Small, GuardResult::Unguarded));
    }

    #[test]
    fn a_flinch_rises_goes_back_and_ends_at_any_frame_rate() {
        let t = FlinchTuning::default();
        for fps in [20.0_f32, 60.0, 240.0] {
            let mut f = Flinch::default();
            assert!(f.over());
            f.hit(Side::Left, false, &t);
            let (mut top, mut secs) = (0.0_f32, 0.0);
            while !f.over() {
                f.advance(1.0 / fps, &t);
                secs += 1.0 / fps;
                let w = f.weights();
                assert!(w.iter().all(|w| (0.0..=1.0).contains(w)) && w[0] + w[1] + w[3] == 0.0, "{w:?}");
                top = top.max(w[2]);
                assert!(secs < 1.0, "it ends");
            }
            assert!(top > 0.8 && secs >= t.in_s + t.out_s - 1e-3, "{fps} fps: {top} for {secs} s");
        }
    }

    /// A second blow from another side, in an own swing: no jump, and the weaker share.
    #[test]
    fn a_second_blow_goes_on_from_what_shows() {
        let t = FlinchTuning::default();
        let mut f = Flinch::default();
        f.hit(Side::Front, false, &t);
        f.advance(t.in_s, &t);
        let full = f.weights()[0];
        assert!((full - 1.0).abs() < 1e-5);
        f.hit(Side::Right, true, &t);
        assert!((f.weights()[0] - full).abs() < 1e-6, "no jump");
        f.advance(t.in_s, &t);
        let w = f.weights();
        assert!((w[3] - t.swing_share).abs() < 1e-5 && w[0] < full && w[0] > 0.5, "{w:?}");
    }

    #[test]
    fn the_view_tilts_away_from_the_blow() {
        let t = FlinchTuning { in_s: 0.0, ..FlinchTuning::default() };
        let tilt = |side| {
            let mut f = Flinch::default();
            f.hit(side, false, &t);
            f.view(&t)
        };
        assert!(tilt(Side::Front).0 > 0.0 && tilt(Side::Back).0 < 0.0);
        assert!(tilt(Side::Left).1 < 0.0 && tilt(Side::Right).1 > 0.0);
        assert!((tilt(Side::Front).0 - t.view_deg.to_radians()).abs() < 1e-6);
    }
}
