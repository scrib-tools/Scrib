//! Where lightning strikes: the highest of a few places around a random spot. A pure function of the strike's seed and
//! of land that is the same for every peer ([`StrikeLand`]), never of what is loaded or of the frame.

use std::f64::consts::TAU;

use glam::DVec2;
use serde::{Deserialize, Serialize};

use crate::hash;

/// A place lightning can strike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrikePoint {
    /// World X, Z.
    pub pos: DVec2,
    /// Altitude of the ground (or water) there: the bolt's foot. Inside a struck object, which hides it.
    pub ground: f32,
    /// Altitude of what stands highest there: what the pick compares.
    pub top: f32,
}

/// The whole world's land for the pick, from the host. It must answer the same for every peer at any time: the
/// world's data, never the loaded part of it.
pub trait StrikeLand: Send + Sync {
    /// The highest place within `reach_m` of `pos` (a tall object's, else the land at `pos`); `None` outside the land.
    fn highest(&self, pos: DVec2, reach_m: f64) -> Option<StrikePoint>;
}

/// How a strike seeks its target (weather data: every peer must use the same).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StrikeSeek {
    /// Places compared.
    pub candidates: u32,
    /// They lie within this of the strike's random spot, meters.
    pub radius_m: f64,
    /// A tall object this near a place draws the strike, meters (the rolling sphere of lightning protection: 46 m).
    pub reach_m: f64,
}

impl Default for StrikeSeek {
    fn default() -> Self {
        Self { candidates: 8, radius_m: 250.0, reach_m: 46.0 } // tunables: const (default of a weather record field; a weather's `lightning.bolt` sets it)
    }
}

/// The target of the strike `seed` around `spot`: the highest of its candidates whose ground is under `ceiling` (the
/// cloud base: a place inside the cloud shows no bolt). A tie goes to the first. `None`: no land under the cloud there.
#[allow(clippy::similar_names)]
pub fn pick(seek: &StrikeSeek, land: &dyn StrikeLand, seed: u64, spot: DVec2, ceiling: f32) -> Option<StrikePoint> {
    let mut best: Option<StrikePoint> = None;
    for k in 0..u64::from(seek.candidates.max(1)) {
        let h = hash::hash(seed, 0, hash::salt::STRIKE_TARGET, k);
        // Uniform over the disc.
        let r = seek.radius_m * hash::unit(h).sqrt();
        let p = spot + DVec2::from_angle(TAU * hash::unit(hash::mix(h))) * r;
        let Some(at) = land.highest(p, seek.reach_m).filter(|at| at.ground < ceiling) else { continue };
        if best.is_none_or(|b| at.top > b.top) {
            best = Some(at);
        }
    }
    best
}

#[cfg(test)]
#[allow(clippy::similar_names)]
mod tests {
    use super::*;

    /// A slope rising along X, with one tower.
    struct Slope {
        tower: Option<DVec2>,
    }

    impl StrikeLand for Slope {
        #[allow(clippy::cast_possible_truncation)]
        fn highest(&self, pos: DVec2, reach_m: f64) -> Option<StrikePoint> {
            let ground = |p: DVec2| (p.x * 0.1) as f32;
            match self.tower {
                Some(t) if t.distance(pos) <= reach_m => Some(StrikePoint { pos: t, ground: ground(t), top: ground(t) + 500.0 }),
                _ => Some(StrikePoint { pos, ground: ground(pos), top: ground(pos) }),
            }
        }
    }

    #[test]
    fn the_highest_candidate_wins() {
        let (seek, land) = (StrikeSeek::default(), Slope { tower: None });
        for seed in 0..200 {
            let got = pick(&seek, &land, seed, DVec2::ZERO, 1e9).expect("land");
            assert!(got.pos.length() <= seek.radius_m);
            // More candidates of the same seed extend the same list: none of the first eight beats the pick.
            for n in 1..=seek.candidates {
                assert!(pick(&StrikeSeek { candidates: n, ..seek }, &land, seed, DVec2::ZERO, 1e9).expect("land").top <= got.top);
            }
            assert_eq!(Some(got), pick(&seek, &land, seed, DVec2::ZERO, 1e9), "the same for every peer");
        }
    }

    #[test]
    fn a_tower_near_a_candidate_draws_the_strike() {
        let (seek, tower) = (StrikeSeek { reach_m: 200.0, ..StrikeSeek::default() }, DVec2::new(-40.0, 30.0));
        let hits = (0..100).filter(|s| pick(&seek, &Slope { tower: Some(tower) }, *s, DVec2::ZERO, 1e9).is_some_and(|p| p.pos == tower)).count();
        assert!(hits > 90, "{hits} of 100");
    }

    #[test]
    fn land_inside_the_cloud_is_no_target() {
        let (seek, land) = (StrikeSeek::default(), Slope { tower: None });
        for seed in 0..100 {
            assert!(pick(&seek, &land, seed, DVec2::ZERO, 5.0).is_none_or(|p| p.ground < 5.0));
        }
        assert_eq!(pick(&seek, &land, 1, DVec2::ZERO, -100.0), None);
    }
}
