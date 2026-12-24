//! A made-up river for the measurements and the tests: a brook of 2-3 m, 150 m long, over a fall of 4 m into a pool, then a
//! winding river of 20 m with bars, pools, rocks and one narrow, down to a sea at 0. No world's data.

use glam::DVec2;

use super::{Area, Inflow, Network, NetworkError, NetworkInput, NetworkSettings, Outlet};

const POOL: f64 = 15.0;
/// The lip of the fall, and how far the brook comes.
const LIP: f64 = -14.0;
const BROOK: f64 = 150.0;
const FALL: f64 = 4.0;
/// Ground beside every water is at least this much higher.
const BANK: f64 = 4.0;
const SLOPE: f64 = 0.003;
/// Metres of river to a rock.
const ROCKS: f64 = 27.0;
/// Half the width of the sea's band at the mouth. The world ends with it: a sea behind it would be water that nothing feeds,
/// there or not by how the solve began.
const MOUTH: f64 = 2.0;

/// Runs along +x from the pool at the origin to the sea at `length`.
#[derive(Clone, Copy, Debug)]
pub(super) struct River {
    pub length: f64,
}

impl River {
    fn course(x: f64) -> f64 {
        12.0 * (x / 22.0).sin() * (x / 30.0).min(1.0)
    }

    /// The river's mean bed.
    fn mean_bed(self, x: f64) -> f64 {
        -0.8 + SLOPE * (self.length - x)
    }

    fn brook_course(x: f64) -> f64 {
        7.0 * ((LIP - x) / 13.0).sin() * ((LIP - x) / 20.0).min(1.0)
    }

    fn lip(self) -> f64 {
        self.mean_bed(0.0) + 0.9 + FALL
    }

    /// Distance to a course at `y = f(x)`, near it.
    fn off(p: DVec2, f: fn(f64) -> f64) -> f64 {
        let grade = (f(p.x + 0.5) - f(p.x - 0.5)).abs();
        (p.y - f(p.x)).abs() / grade.hypot(1.0)
    }

    pub fn ground(self, p: DVec2) -> Option<f64> {
        let rough = 0.05 * (p.x * 1.7).sin() * (p.y * 1.3).cos();
        if p.x < LIP {
            let bed = self.lip() + 0.02 * (LIP - p.x) + if LIP - p.x > BROOK { (LIP - p.x - BROOK) * 1.5 } else { 0.0 };
            let half = 1.25 + 0.25 * (p.x / 9.0).sin();
            return (LIP - p.x < BROOK + 20.0).then(|| bed + ((Self::off(p, Self::brook_course) - half).max(0.0) * 1.2).min(BANK) + rough);
        }
        let (r, head) = (p.length(), self.mean_bed(0.0));
        let pool = head - 1.2 + (r / POOL).powi(2) * 0.8 + (r - POOL).max(0.0) * 1.5;
        let river = if p.x > 0.0 {
            let half = 10.0 - 6.5 * (-((p.x - 0.6 * self.length) / 8.0).powi(2)).exp();
            let bar = 0.6 * (p.x * std::f64::consts::TAU / 60.0).sin();
            self.mean_bed(p.x) + bar + (Self::off(p, Self::course) - half).max(0.0) * 0.9
        } else {
            f64::MAX
        };
        let mut ground = pool.min(river).min(self.mean_bed(p.x.max(0.0)) + BANK + 2.0) + rough;
        for (at, radius, top) in self.rocks(p.x) {
            if p.distance(at) < radius {
                ground = ground.max(top - 0.3 * p.distance_squared(at) / (radius * radius));
            }
        }
        (p.x < self.length + MOUTH).then_some(ground)
    }

    /// The rocks near `x`: where, radius, top. Every fourth stands out of the water.
    fn rocks(self, x: f64) -> impl Iterator<Item = (DVec2, f64, f64)> {
        let near = (x / ROCKS).round();
        [near - 1.0, near, near + 1.0].into_iter().filter(move |k| *k > 0.0 && k * ROCKS < self.length - 10.0).map(move |k| {
            let x = k * ROCKS;
            let at = DVec2::new(x, Self::course(x) + 6.0 * (k * 2.4).sin());
            let fourth = |of: f64| (k.rem_euclid(4.0) - of).abs() < 0.5;
            (at, if fourth(0.0) { 2.0 } else { 1.0 + 0.5 * (k * 1.9).cos() }, self.mean_bed(x) + if fourth(1.0) { 2.6 } else { 0.7 })
        })
    }

    /// Half a cubic metre a second down the brook, the rest into the pool.
    pub fn inflows() -> [Inflow; 2] {
        let top = LIP - BROOK + 3.0;
        [
            Inflow { area: Area::Disc { centre: DVec2::new(top, Self::brook_course(top)), radius: 1.0 }, discharge: 0.5 },
            Inflow { area: Area::Disc { centre: DVec2::new(2.0, -8.0), radius: 4.0 }, discharge: 3.5 },
        ]
    }

    /// The sea, over a mouth whose ends stand on dry ground.
    pub fn outlets(self) -> [Outlet; 1] {
        let y = Self::course(self.length);
        [Outlet { area: Area::Band { from: DVec2::new(self.length, y - 25.0), to: DVec2::new(self.length, y + 25.0), half_width: MOUTH }, level: Some(0.0) }]
    }

    pub fn solve(self, settings: &NetworkSettings) -> Result<Network, NetworkError> {
        let (inflows, outlets) = (Self::inflows(), self.outlets());
        Network::solve(&NetworkInput { ground: &|p| self.ground(p), inflows: &inflows, outlets: &outlets, pools: &[] }, settings)
    }

    /// Five lines across the water from bank to bank, and what must pass each, m³/s.
    pub fn sections(self) -> [(DVec2, DVec2, f64); 5] {
        [(-80.0, 0.5), (0.2 * self.length, 4.0), (0.45 * self.length, 4.0), (0.6 * self.length, 4.0), (0.9 * self.length, 4.0)].map(|(x, q)| {
            let y = if x < 0.0 { Self::brook_course(x) } else { Self::course(x) };
            (DVec2::new(x, y + 22.0), DVec2::new(x, y - 22.0), q)
        })
    }
}
