//! A herd that lives: its plan carried out over the ground, member by member. The caller steps it on its fixed tick.

use glam::DVec2;

use crate::kinds::Kind;
use crate::mind::{Act, Minds, Needs};
use crate::place::Home;
use crate::{mix, unit};

/// The ground under a herd.
pub trait Land {
    /// `None`: no ground here.
    fn height(&self, at: DVec2) -> Option<f64>;
    fn wet(&self, at: DVec2) -> bool;
    /// The nearest place on the bank of water within `within` of `at`: the last dry one on a straight way to it.
    fn water_near(&self, at: DVec2, within: f64) -> Option<DVec2> {
        let ways = (0..BANK_WAYS).map(|n| DVec2::from_angle(f64::from(n) / f64::from(BANK_WAYS) * std::f64::consts::TAU));
        let bank = |way: DVec2| {
            let mut far = 0.0;
            while far + BANK_STEP_M <= within {
                let next = at + way * (far + BANK_STEP_M);
                self.height(next)?;
                if self.wet(next) {
                    return Some((far, at + way * far));
                }
                far += BANK_STEP_M;
            }
            None
        };
        ways.filter_map(bank).min_by(|a, b| a.0.total_cmp(&b.0)).map(|b| b.1)
    }
}

/// Somebody a herd may notice: the player, a person, an animal of another herd.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub at: DVec2,
    pub tags: Vec<String>,
}

/// The feel of every herd.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Manner {
    /// Seconds between two decisions.
    pub think_s: f64,
    /// Seconds a herd stays at the water.
    pub drink_s: f64,
    /// Longest stand between two walks, s.
    pub graze_s: f64,
    /// How fast a member turns, radians a second.
    pub turn_rps: f64,
    /// Wandering on, the last member sets out this long after the first, s.
    pub straggle_s: f64,
}

impl Default for Manner {
    fn default() -> Self {
        // tunables: const (the host binds these to `wildlife.*`)
        Self { think_s: 0.5, drink_s: 12.0, graze_s: 60.0, turn_rps: 3.0, straggle_s: 6.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Member {
    pub at: DVec2,
    pub yaw: f64,
    pub speed: f64,
    /// Its place in the herd, from the middle.
    place: DVec2,
    /// Seconds until it sets out.
    wait: f64,
}

#[derive(Clone, Debug)]
pub struct Herd {
    pub home: Home,
    pub act: Act,
    pub members: Vec<Member>,
    goal: DVec2,
    afraid: bool,
    /// Hours since it drank.
    dry_h: f64,
    /// Seconds: to the next decision, at the water, until the next walk.
    think: f64,
    drinking: f64,
    stand: f64,
    draws: u64,
}

/// Near enough to where one was going, m.
// tunables: const (arrival tolerance)
const THERE_M: f64 = 1.0;
/// Headings tried when the way ahead is wet or too steep, degrees off it.
// tunables: const (a search pattern)
const AROUND_DEG: [f64; 9] = [0.0, 30.0, -30.0, 60.0, -60.0, 90.0, -90.0, 130.0, -130.0];
/// How far ahead the ground is looked at, m.
// tunables: const (a slope's measuring length)
const LOOK_M: f64 = 1.0;

/// How finely the way to water is searched: directions, and m from one look to the next.
// tunables: const (a search pattern)
const BANK_WAYS: u32 = 32;
const BANK_STEP_M: f64 = 1.0; // tunables: const (as above)

fn in_disc(id: u64, radius: f64) -> DVec2 {
    DVec2::from_angle(unit(mix(id ^ 1)) * std::f64::consts::TAU) * (radius * unit(mix(id ^ 2)).sqrt())
}

impl Herd {
    /// The herd at home, on dry ground; how thirsty it is comes from its number.
    #[must_use]
    pub fn new(home: Home, kind: &Kind, land: &dyn Land) -> Self {
        let members = (0..u64::from(home.count))
            .map(|n| {
                let id = mix(home.id ^ (n + 100));
                let place = in_disc(id, kind.spread_m);
                let dry = |at: &DVec2| land.height(*at).is_some() && !land.wet(*at);
                let at = Some(home.at + place).filter(dry).unwrap_or(home.at);
                Member { at, yaw: unit(id) * std::f64::consts::TAU, speed: 0.0, place, wait: 0.0 }
            })
            .collect();
        let dry_h = unit(mix(home.id ^ 7)) * kind.thirst_h;
        Self { goal: home.at, act: Act::Rest, members, afraid: false, dry_h, think: 0.0, drinking: 0.0, stand: 0.0, draws: 0, home }
    }

    #[must_use]
    #[allow(clippy::cast_precision_loss)] // a herd's size
    pub fn middle(&self) -> DVec2 {
        self.members.iter().map(|m| m.at).sum::<DVec2>() / self.members.len().max(1) as f64
    }

    /// One tick of `dt` seconds, `hours` of the world's time, at its `hour`.
    #[allow(clippy::too_many_arguments)]
    pub fn step(&mut self, dt: f64, hours: f64, hour: f64, kind: &Kind, minds: &Minds, manner: &Manner, others: &[Body], land: &dyn Land) {
        self.dry_h += hours;
        self.think -= dt;
        self.stand -= dt;
        let middle = self.middle();
        if self.think <= 0.0 {
            self.think = manner.think_s;
            self.decide(middle, hour, kind, minds, others, land);
        }
        match self.act {
            Act::Drink if middle.distance(self.goal) < kind.spread_m + THERE_M => {
                self.drinking += dt;
                if self.drinking >= manner.drink_s {
                    (self.drinking, self.dry_h) = (0.0, 0.0);
                }
            }
            Act::Wander if self.stand <= 0.0 => {
                self.draws += 1;
                let id = mix(self.home.id ^ (self.draws << 8));
                self.goal = self.home.at + in_disc(id, kind.roam_m);
                self.stand = self.goal.distance(middle) / kind.walk_mps + unit(id) * manner.graze_s;
                for (n, m) in (0u64..).zip(&mut self.members) {
                    m.wait = unit(mix(id ^ (n + 1))) * manner.straggle_s;
                }
            }
            _ => {}
        }
        let pace = match self.act {
            Act::Flee | Act::Chase => kind.run_mps,
            Act::Rest => 0.0,
            Act::Drink | Act::Wander => kind.walk_mps,
        };
        for m in &mut self.members {
            m.walk(self.goal, pace, dt, kind, manner, land);
        }
    }

    fn decide(&mut self, middle: DVec2, hour: f64, kind: &Kind, minds: &Minds, others: &[Body], land: &dyn Land) {
        let nearest = |tags: &[String]| {
            let known = others.iter().filter(|b| b.tags.iter().any(|t| tags.contains(t)));
            let from = |b: &Body| self.members.iter().map(|m| m.at.distance(b.at)).fold(f64::INFINITY, f64::min);
            known.map(|b| (from(b), b.at)).min_by(|a, b| a.0.total_cmp(&b.0))
        };
        let foe = nearest(&kind.fears).filter(|f| f.0 < if self.afraid { kind.safe_m } else { kind.notice_m });
        let prey = nearest(&kind.hunts).filter(|p| p.0 < kind.notice_m && p.1.distance(self.home.at) < kind.leash_m);
        let water = if self.dry_h >= kind.thirst_h { land.water_near(self.home.at, kind.roam_m) } else { None };
        self.afraid = foe.is_some();
        let needs = Needs { afraid: self.afraid, prey: prey.is_some(), thirsty: water.is_some(), asleep: !kind.awake_at(hour) };
        let act = minds.decide(&kind.mind, needs);
        if act != self.act {
            (self.act, self.stand, self.drinking) = (act, 0.0, 0.0);
            // A fright, a hunt and the water move all of them at once.
            self.members.iter_mut().for_each(|m| m.wait = 0.0);
        }
        let away = |from: DVec2| middle + (middle - from).normalize_or(DVec2::X) * kind.safe_m;
        self.goal = match act {
            Act::Flee => foe.map(|f| away(f.1)),
            Act::Chase => prey.map(|p| p.1),
            Act::Drink => water,
            Act::Rest | Act::Wander => None,
        }
        .unwrap_or(self.goal);
    }
}

impl Member {
    fn walk(&mut self, goal: DVec2, pace: f64, dt: f64, kind: &Kind, manner: &Manner, land: &dyn Land) {
        let way = goal + self.place - self.at;
        self.speed = 0.0;
        self.wait -= dt;
        if self.wait > 0.0 || pace <= 0.0 || way.length() < THERE_M {
            return;
        }
        let Some(here) = land.height(self.at) else { return };
        let steepest = kind.climb_deg.to_radians().tan() * LOOK_M;
        let open = |d: DVec2| {
            let ahead = self.at + d * LOOK_M;
            land.height(ahead).is_some_and(|h| (h - here).abs() <= steepest) && !land.wet(ahead)
        };
        let ahead = way.normalize();
        let Some(d) = AROUND_DEG.iter().map(|a| DVec2::from_angle(a.to_radians()).rotate(ahead)).find(|d| open(*d)) else { return };
        // Yaw 0 looks along -z.
        let wanted = f64::atan2(-d.x, -d.y);
        let off = (wanted - self.yaw + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
        self.yaw += off.clamp(-manner.turn_rps * dt, manner.turn_rps * dt);
        self.speed = pace;
        self.at += d * (pace * dt).min(way.length());
    }
}
