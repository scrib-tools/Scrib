//! A herd that lives: its plan carried out over the ground, member by member. The caller steps it on its fixed tick.

use std::sync::OnceLock;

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

/// Who somebody is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Who {
    /// A member of a herd, by [`Home::id`] and its place in [`Herd::members`].
    Animal { herd: u64, member: usize },
    /// Anybody else, by the host's own number.
    Other(u64),
}

/// Somebody a herd may notice: the player, a person, an animal of another herd. The dead are left out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body<'a> {
    pub who: Who,
    pub at: DVec2,
    pub tags: &'a [String],
}

/// A bite that landed; the host takes it off whoever it met.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strike {
    /// The place of the one who bit in [`Herd::members`].
    pub by: usize,
    pub on: Who,
    pub damage: f64,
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
    /// Seconds it warns whoever stays too near before it charges.
    pub warn_s: f64,
    /// Seconds a struck herd fights back or runs.
    pub grudge_s: f64,
    /// Seconds a hunter stays at its kill.
    pub eat_s: f64,
}

impl Default for Manner {
    fn default() -> Self {
        // tunables: const (the host binds these to `wildlife.*`)
        Self { think_s: 0.5, drink_s: 12.0, graze_s: 60.0, turn_rps: 3.0, straggle_s: 6.0, warn_s: 4.0, grudge_s: 20.0, eat_s: 20.0 }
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
    pub health: f64,
    /// Seconds since it died.
    pub dead: Option<f64>,
    /// Seconds until it can bite again.
    ready: f64,
}

/// Somebody struck the herd.
#[derive(Clone, Copy, Debug)]
struct Grudge {
    on: Who,
    left: f64,
    /// Fit to fight; else it runs.
    fights: bool,
}

#[derive(Clone, Debug)]
pub struct Herd {
    pub home: Home,
    pub act: Act,
    pub members: Vec<Member>,
    goal: DVec2,
    afraid: bool,
    /// Whom it chases, warns or charges.
    target: Option<Who>,
    grudge: Option<Grudge>,
    /// Seconds somebody has been too near; runs down again while they are not.
    crowded_s: f64,
    /// Warned long enough: it charges this one until it has struck.
    provoked: Option<Who>,
    /// Who charges; the others stand and look.
    champion: usize,
    /// Its kill, and the seconds of eating left.
    meal: Option<(DVec2, f64)>,
    /// Hours until it is hungry.
    full_h: f64,
    /// The way to drink from home, searched once.
    water: OnceLock<Option<DVec2>>,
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
/// Biting, it comes this share of its reach near, so that whoever steps back a little is still in it.
// tunables: const (contact slop)
const CLOSE: f64 = 0.7;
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
                Member { at, yaw: unit(id) * std::f64::consts::TAU, speed: 0.0, place, wait: 0.0, health: kind.health, dead: None, ready: 0.0 }
            })
            .collect();
        let dry_h = unit(mix(home.id ^ 7)) * kind.thirst_h;
        Self {
            goal: home.at,
            act: Act::Rest,
            members,
            afraid: false,
            target: None,
            grudge: None,
            crowded_s: 0.0,
            provoked: None,
            champion: 0,
            meal: None,
            full_h: 0.0,
            water: OnceLock::new(),
            dry_h,
            think: 0.0,
            drinking: 0.0,
            stand: 0.0,
            draws: 0,
            home,
        }
    }

    fn alive(&self) -> impl Iterator<Item = &Member> {
        self.members.iter().filter(|m| m.dead.is_none())
    }

    /// The middle of those that live; of a dead herd, its home.
    #[must_use]
    pub fn middle(&self) -> DVec2 {
        let (sum, n) = self.alive().fold((DVec2::ZERO, 0_u32), |(sum, n), m| (sum + m.at, n + 1));
        if n == 0 { self.home.at } else { sum / f64::from(n) }
    }

    /// Takes `damage` off a member; `by`: who did it, if anybody. True if it dies of it.
    pub fn hurt(&mut self, member: usize, damage: f64, by: Option<Who>, kind: &Kind, manner: &Manner) -> bool {
        let Some(m) = self.members.get_mut(member).filter(|m| m.dead.is_none()) else { return false };
        m.health = (m.health - damage).max(0.0);
        let died = m.health <= 0.0;
        if died {
            (m.dead, m.speed) = (Some(0.0), 0.0);
        }
        if let Some(on) = by {
            // One of them down, or badly hurt: the others run.
            let fights = kind.bite.is_some_and(|b| m.health / kind.health > b.flees_below);
            self.grudge = Some(Grudge { on, left: manner.grudge_s, fights });
            self.think = 0.0;
        }
        died
    }

    /// It killed what it hunted, which lies at `at`.
    pub fn feed(&mut self, at: DVec2, manner: &Manner) {
        self.meal = Some((at, manner.eat_s));
        self.think = 0.0;
    }

    /// One tick of `dt` seconds, `hours` of the world's time, at its `hour`; the bites that landed go into `strikes`.
    #[allow(clippy::too_many_arguments)]
    pub fn step(&mut self, dt: f64, hours: f64, hour: f64, kind: &Kind, minds: &Minds, manner: &Manner, others: &[Body<'_>], land: &dyn Land, strikes: &mut Vec<Strike>) {
        self.members.iter_mut().filter_map(|m| m.dead.as_mut()).for_each(|d| *d += dt);
        if self.alive().next().is_none() {
            self.act = Act::Rest;
            return;
        }
        self.dry_h += hours;
        self.full_h = (self.full_h - hours).max(0.0);
        self.think -= dt;
        self.stand -= dt;
        self.grudge = self.grudge.map(|g| Grudge { left: g.left - dt, ..g }).filter(|g| g.left > 0.0);
        let middle = self.middle();
        if self.think <= 0.0 {
            self.think = manner.think_s;
            self.decide(middle, hour, kind, minds, manner, others, land);
        }
        match self.act {
            Act::Drink if middle.distance(self.goal) < kind.spread_m + THERE_M => {
                self.drinking += dt;
                if self.drinking >= manner.drink_s {
                    (self.drinking, self.dry_h) = (0.0, 0.0);
                }
            }
            Act::Eat if middle.distance(self.goal) < kind.spread_m + THERE_M => {
                self.meal = self.meal.map(|(at, left)| (at, left - dt)).filter(|m| m.1 > 0.0);
                if self.meal.is_none() {
                    self.full_h = kind.hunger_h;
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
            Act::Flee | Act::Chase | Act::Charge => kind.run_mps,
            Act::Rest | Act::Warn => 0.0,
            Act::Drink | Act::Wander | Act::Eat => kind.walk_mps,
        };
        let target = self.target.and_then(|t| others.iter().find(|b| b.who == t));
        let mut struck = false;
        for (n, m) in self.members.iter_mut().enumerate().filter(|(_, m)| m.dead.is_none()) {
            m.ready = (m.ready - dt).max(0.0);
            let Some(target) = target else {
                m.walk(self.goal + m.place, THERE_M, pace, dt, kind, manner, land);
                continue;
            };
            let far = target.at - m.at;
            // A kind that chases or charges has a bite: its file is checked.
            let Some(bite) = kind.bite.filter(|_| self.act == Act::Chase || (self.act == Act::Charge && n == self.champion)) else {
                m.speed = 0.0;
                m.turn(far, dt, manner);
                continue;
            };
            m.walk(target.at, bite.reach_m * CLOSE, pace, dt, kind, manner, land);
            if m.ready <= 0.0 && m.at.distance(target.at) <= bite.reach_m {
                m.ready = bite.every_s;
                struck = true;
                strikes.push(Strike { by: n, on: target.who, damage: bite.damage });
            }
        }
        if struck && self.act == Act::Charge {
            // It has made its point: whoever still stays is warned anew.
            (self.provoked, self.crowded_s) = (None, 0.0);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn decide(&mut self, middle: DVec2, hour: f64, kind: &Kind, minds: &Minds, manner: &Manner, others: &[Body<'_>], land: &dyn Land) {
        let own = self.home.id;
        let from = |b: &Body<'_>| self.alive().map(|m| m.at.distance(b.at)).fold(f64::INFINITY, f64::min);
        let nearest = |tags: &[String]| {
            // Nobody notices their own herd.
            let known = others.iter().filter(|b| !matches!(b.who, Who::Animal { herd, .. } if herd == own) && b.tags.iter().any(|t| tags.contains(t)));
            known.map(|b| (from(b), b)).min_by(|a, b| a.0.total_cmp(&b.0))
        };
        // Whom it minds, while they are not yet safely away from it nor from where it lives.
        let still = |who: Who| others.iter().find(|b| b.who == who).filter(|b| from(b) < kind.safe_m);
        let in_leash = |b: &&Body<'_>| b.at.distance(self.home.at) < kind.leash_m;

        let grudge = self.grudge.and_then(|g| Some((g.fights, still(g.on)?)));
        let feared = nearest(&kind.fears).filter(|f| f.0 < if self.afraid { kind.safe_m } else { kind.notice_m }).map(|f| f.1);
        let feared = feared.or(grudge.filter(|g| !g.0).map(|g| g.1));

        let guarded = nearest(&kind.guards);
        let close = guarded.filter(|g| g.0 < kind.guard_m);
        let crowded_s = if close.is_some() { self.crowded_s + manner.think_s } else { (self.crowded_s - manner.think_s).max(0.0) };
        let provoked = self.provoked.or(close.map(|c| c.1.who).filter(|_| self.crowded_s >= manner.warn_s));
        let provoked = provoked.and_then(still).filter(in_leash);
        let foe = grudge.filter(|g| g.0).map(|g| g.1).filter(in_leash).or(provoked);
        let warned = close.or(guarded.filter(|_| crowded_s > 0.0)).map(|g| g.1);

        let hungry = self.full_h <= 0.0 && self.meal.is_none();
        let prey = nearest(&kind.hunts).filter(|p| hungry && p.0 < kind.notice_m && in_leash(&p.1)).map(|p| p.1);
        let thirsty = self.dry_h >= kind.thirst_h;
        let water = if thirsty { *self.water.get_or_init(|| land.water_near(self.home.at, kind.roam_m)) } else { None };
        let needs = Needs {
            afraid: feared.is_some(),
            provoked: foe.is_some(),
            crowded: warned.is_some(),
            fed: self.meal.is_some(),
            prey: prey.is_some(),
            thirsty: water.is_some(),
            asleep: !kind.awake_at(hour),
        };
        let act = minds.decide(&kind.mind, needs);
        let target = match act {
            Act::Charge => foe,
            Act::Warn => warned,
            Act::Chase => prey,
            _ => None,
        };
        let champion = target.and_then(|t| {
            let living = self.members.iter().enumerate().filter(|(_, m)| m.dead.is_none());
            living.min_by(|a, b| a.1.at.distance_squared(t.at).total_cmp(&b.1.at.distance_squared(t.at))).map(|(n, _)| n)
        });
        let away = |from: DVec2| middle + (middle - from).normalize_or(DVec2::X) * kind.safe_m;
        let goal = match act {
            Act::Flee => feared.map(|f| away(f.at)),
            Act::Drink => water,
            Act::Eat => self.meal.map(|m| m.0),
            _ => None,
        };
        (self.afraid, self.provoked, self.crowded_s) = (feared.is_some(), provoked.map(|p| p.who), if foe.is_some() { 0.0 } else { crowded_s });
        self.target = target.map(|t| t.who);
        self.goal = goal.unwrap_or(self.goal);
        // The one that charges goes on; another takes over only for a dead one.
        if act != self.act || self.members.get(self.champion).is_none_or(|m| m.dead.is_some()) {
            self.champion = champion.unwrap_or(0);
        }
        if act != self.act {
            (self.act, self.stand, self.drinking) = (act, 0.0, 0.0);
            // A fright, a hunt and the water move all of them at once.
            self.members.iter_mut().for_each(|m| m.wait = 0.0);
        }
    }
}

impl Member {
    /// Turns towards `d`.
    fn turn(&mut self, d: DVec2, dt: f64, manner: &Manner) {
        // Yaw 0 looks along -z.
        let wanted = f64::atan2(-d.x, -d.y);
        let off = (wanted - self.yaw + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
        self.yaw += off.clamp(-manner.turn_rps * dt, manner.turn_rps * dt);
    }

    /// Goes to `goal` until it is within `near` m of it.
    #[allow(clippy::too_many_arguments)]
    fn walk(&mut self, goal: DVec2, near: f64, pace: f64, dt: f64, kind: &Kind, manner: &Manner, land: &dyn Land) {
        let way = goal - self.at;
        self.speed = 0.0;
        self.wait -= dt;
        if self.wait > 0.0 || pace <= 0.0 || way.length() < near {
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
        self.turn(d, dt, manner);
        self.speed = pace;
        self.at += d * (pace * dt).min(way.length());
    }
}
