//! The search for a place, as a job that stops when its rays are used up and goes on the next tick.

use std::f32::consts::TAU;

use glam::Vec3;
use sf_coords::WorldPos;
use sf_ids::ActorKey;

use super::{CoverBook, CoverConfig, CoverPlace, die, flat_m, left_of, passes_m};
use crate::sight::actor_hash;

/// How high over the floor the lower ray ends, m.
// tunables: const (over a voxel of ground and a threshold, below a shin)
const FEET_M: f32 = 0.2;

/// How much of the step to the side may be missing and the shot still flies, m.
// tunables: const (a steer that slows toward its point ends about this short of it)
const SHORT_M: f32 = 0.2;

/// What the search asks the host's world. Heights are in the points already; a ray counts against the tick's rays, a question to
/// the navmesh does not.
pub trait CoverWorld {
    /// It is `who`'s turn: where it stands now. `None`: it needs no place any more. The other questions are about this body.
    fn turn(&mut self, who: ActorKey) -> Option<CoverAsk>;
    /// Where it would stand (feet) near `at`; `None`: nowhere near.
    fn stand(&mut self, at: WorldPos) -> Option<WorldPos>;
    /// Where it stands after a step from `from` to `to`; `None`: something is in its way.
    fn walk(&mut self, from: WorldPos, to: WorldPos) -> Option<WorldPos>;
    /// Ray: nothing between the foe's eye at `eye` and `at`.
    fn sees(&mut self, eye: WorldPos, at: WorldPos) -> bool;
    /// Ray, as thick as its shot: it flies from `muzzle` to `at`.
    fn shoots(&mut self, muzzle: WorldPos, at: WorldPos) -> bool;
}

/// Who searches, and against whom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoverAsk {
    pub who: ActorKey,
    pub feet: WorldPos,
    /// Its eyes and where its shot leaves, over its feet, m.
    pub eye_m: f32,
    pub muzzle_m: f32,
    pub foe: WorldPos,
    /// The foe's eyes and the middle a shot is aimed at, over its feet, m.
    pub foe_eye_m: f32,
    pub foe_core_m: f32,
    /// How near and how far a shot at the foe is let go.
    pub band_m: (f32, f32),
    /// The place it has, and what that cost: another one must be better.
    pub held: Option<(CoverPlace, f32)>,
}

impl CoverAsk {
    /// The two rays that must be blocked at `hide`: from the foe's eye to its eyes and to its feet.
    #[must_use]
    pub fn hides(&self, hide: WorldPos) -> [(WorldPos, WorldPos); 2] {
        let eye = self.foe.offset(Vec3::Y * self.foe_eye_m);
        [(eye, hide.offset(Vec3::Y * self.eye_m)), (eye, hide.offset(Vec3::Y * FEET_M))]
    }
}

/// What a search came to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Searched {
    /// The tick's rays are used up.
    NotYet,
    Nothing,
    /// The place and what it costs.
    Found(CoverPlace, f32),
}

/// The next ray to cast for the candidate under test.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Next {
    /// Whether the candidate is hidden: the eyes, then the feet.
    Hidden { feet: bool },
    /// Along to one side: the `step`th step, from `from`.
    Side { second: bool, step: u32, from: WorldPos },
    /// The shot flies from `out`; whether `hide`, moved along from the candidate, is hidden too.
    Moved { second: bool, hide: WorldPos, out: WorldPos, feet: bool },
}

/// A search under way.
#[derive(Clone, Debug, PartialEq)]
pub struct CoverSearch {
    ask: CoverAsk,
    seed: u64,
    /// The rings still to look at; the ring under test, cheapest last.
    rings: u8,
    ring: Vec<(WorldPos, f32)>,
    next: Next,
}

impl CoverSearch {
    #[must_use]
    pub fn new(ask: CoverAsk) -> Self {
        Self { ask, seed: actor_hash(ask.who), rings: 0, ring: Vec::new(), next: Next::Hidden { feet: false } }
    }

    /// Goes on for at most `rays` rays, which it counts down.
    pub fn go_on(&mut self, cfg: &CoverConfig, now: u64, book: &CoverBook, world: &mut impl CoverWorld, rays: &mut u32) -> Searched {
        loop {
            let Some(&(at, cost)) = self.ring.last() else {
                // tunables: const (the two rings: near, far)
                if self.rings >= 2 {
                    return Searched::Nothing;
                }
                self.fill(cfg, now, book, world);
                self.rings += 1;
                continue;
            };
            if *rays == 0 {
                return Searched::NotYet;
            }
            if let Some((place, extra)) = self.test(cfg, now, at, book, world, rays) {
                return Searched::Found(place, cost + extra);
            }
        }
    }

    /// The candidates of the next ring that pass the cheap tests, the cheapest last.
    #[allow(clippy::cast_precision_loss)] // a few dozen candidates
    fn fill(&mut self, cfg: &CoverConfig, now: u64, book: &CoverBook, world: &mut impl CoverWorld) {
        // A third of a ring's candidates lie half way in, where a small thing right beside it hides it.
        let (inner, outer) = if self.rings == 0 { (0.5 * cfg.near_m, cfg.near_m) } else { (cfg.near_m.midpoint(cfg.far_m), cfg.far_m) };
        let third = cfg.candidates / 3;
        // Another turn of the ring each time it searches.
        let turn = die(self.seed, now ^ u64::from(self.rings)) * TAU;
        for i in 0..cfg.candidates {
            let (radius, nth, of) = if i < third { (inner, i, third) } else { (outer, i - third, cfg.candidates - third) };
            let (sin, cos) = (turn + TAU * nth as f32 / of as f32).sin_cos();
            let Some(at) = world.stand(self.ask.feet.offset(Vec3::new(sin, 0.0, cos) * radius)) else { continue };
            if let Some(cost) = self.cost(cfg, now, at, book) {
                self.ring.push((at, cost));
            }
        }
        self.ring.sort_by(|a, b| b.1.total_cmp(&a.1));
        self.next = Next::Hidden { feet: false };
    }

    /// The cheap tests of `at`, and what going there costs, in metres of way.
    fn cost(&self, cfg: &CoverConfig, now: u64, at: WorldPos, book: &CoverBook) -> Option<f32> {
        let ask = &self.ask;
        let (stands, off) = (flat_m(ask.feet, ask.foe), flat_m(at, ask.foe));
        let held = ask.held.is_some_and(|(p, _)| flat_m(p.hide, at) < cfg.spacing_m);
        if held || off < ask.band_m.0 || off > ask.band_m.1 || !book.free(ask.who, at, cfg.spacing_m, now) {
            return None;
        }
        // Neither the place nor the way there much nearer to the foe than it stands.
        if passes_m(ask.feet, at, ask.foe) * cfg.nearer < stands {
            return None;
        }
        let way = flat_m(ask.feet, at);
        let toward = ask.feet.delta_f32(at).with_y(0.0).normalize_or_zero().dot(ask.feet.delta_f32(ask.foe).with_y(0.0).normalize_or_zero()).max(0.0);
        let crowd = (cfg.crowd_m - book.nearest_other(ask.who, at)).max(0.0);
        let cost = way + toward * cfg.toward_m + crowd;
        ask.held.is_none_or(|(_, had)| cost < had * (1.0 - cfg.better)).then_some(cost)
    }

    /// The candidate under test is none.
    fn skip(&mut self) -> Option<(CoverPlace, f32)> {
        self.ring.pop();
        self.next = Next::Hidden { feet: false };
        None
    }

    /// The next ray of the candidate `at`; the place and how much farther it is, once all is asked.
    fn test(&mut self, cfg: &CoverConfig, now: u64, at: WorldPos, book: &CoverBook, world: &mut impl CoverWorld, rays: &mut u32) -> Option<(CoverPlace, f32)> {
        let ask = self.ask;
        let mut sees = |hide: WorldPos, feet: bool| {
            let (from, to) = ask.hides(hide)[usize::from(feet)];
            *rays -= 1;
            world.sees(from, to)
        };
        match self.next {
            Next::Hidden { feet } => {
                if sees(at, feet) {
                    return self.skip();
                }
                self.next = if feet { Next::Side { second: false, step: 1, from: at } } else { Next::Hidden { feet: true } };
            }
            Next::Side { second, step, from } => {
                let other = Next::Side { second: true, step: 1, from: at };
                let side = if second == (self.seed & 1 == 0) { 1.0 } else { -1.0 };
                let to = (step <= cfg.side_steps).then(|| world.walk(from, from.offset(left_of(at, ask.foe) * (side * cfg.side_m)))).flatten();
                let Some(to) = to else {
                    if second {
                        return self.skip();
                    }
                    self.next = other;
                    return None;
                };
                *rays -= 1;
                let short = to.offset(to.delta_f32(from).normalize_or_zero() * SHORT_M);
                let flies = world.shoots(short.offset(Vec3::Y * ask.muzzle_m), ask.foe.offset(Vec3::Y * ask.foe_core_m));
                self.next = match (flies, step) {
                    (true, 1) => return Some((CoverPlace { hide: at, out: to }, 0.0)),
                    (true, _) => Next::Moved { second, hide: from, out: to, feet: false },
                    (false, _) => Next::Side { second, step: step + 1, from: to },
                };
            }
            Next::Moved { second, hide, out, feet } => {
                if sees(hide, feet) || !book.free(ask.who, hide, cfg.spacing_m, now) {
                    if second {
                        return self.skip();
                    }
                    self.next = Next::Side { second: true, step: 1, from: at };
                } else if feet {
                    return Some((CoverPlace { hide, out }, flat_m(at, hide)));
                } else {
                    self.next = Next::Moved { second, hide, out, feet: true };
                }
            }
        }
        None
    }
}
