//! `go_to` without the walk (`travel: Jump`): next to somebody or something in one step, wherever they are. The verb only says where
//! ([`Hands::jump`]); the host takes the player there by the path of its doors.

use glam::DVec3;

use crate::walk::{STOREY_M, THERE_M};
use crate::{GoToArgs, Hands, Place, Progress, Sight};

/// Places tried around a goal, per ring.
const AROUND: u8 = 16; // tunables: const (a body's width apart at arm's length)
/// The rings, as parts of `near`: inside it, so a goal that shifts a little is still near.
const RINGS: [f64; 3] = [0.9, 0.65, 0.4]; // tunables: const (a search order)
/// The floor next to somebody is so much higher or lower at most, m; the floor under a thing on a table comes after.
const LEVEL_M: f64 = 0.4; // tunables: const (a step)
/// The floor at a place on the map, which has no height, is looked for so far above and below the player, storey by storey, m.
const SLOPE_M: f64 = 60.0; // tunables: const (a hill between two places of one part of the world)

/// So often a jump is asked for again after the game took it back (no ground there, or it came too late).
const TRIES: u8 = 3; // tunables: const (the second time the place is mostly in)

/// A place in the world.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    /// The part of the world it is in, as the game names it; `""` in a game with one.
    pub space: String,
    /// The feet, m.
    pub at: DVec3,
    /// To stand exactly there and look that way (behind a door), radians; `None`: something to stand next to.
    pub yaw: Option<f32>,
}

/// What a jump asks of the world.
pub trait Land {
    /// Where this is, near or far, loaded or not.
    fn find(&self, name: &str) -> Option<Spot>;
    /// The part of the world the player is in.
    fn here(&self) -> String;
    /// What an arrival still waits for; `None`: the player stands there and the place is ready.
    fn waits(&self) -> Option<String>;
    /// Whether the ground at a place of the part the player is in can be felt.
    fn loaded(&self, at: DVec3) -> bool;
    /// The free floor for the player's body at a place, from a step above it down.
    fn floor(&self, at: DVec3) -> Option<DVec3>;
    /// Nothing solid between somebody who stands at `from` and what is at `to`.
    fn clear(&self, from: DVec3, to: DVec3) -> bool;
}

/// The verb `go_to` with `travel: Jump`.
#[derive(Clone, Debug)]
pub struct JumpTo {
    to: Place,
    near: f64,
    /// Where it asked to be, and whether that is only the goal itself: its ground must load before a free place is looked for.
    asked: Option<(Spot, bool)>,
    /// Where the player stood as it asked.
    from: (String, DVec3),
    /// The game was seen on the way there: once it waits for nothing more, the jump is over, wherever it ended.
    under_way: bool,
    taken_back: u8,
    waits: String,
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    (a - b).with_y(0.0).length()
}

impl JumpTo {
    /// `by` is for who walks.
    #[must_use]
    pub fn new(args: GoToArgs) -> Self {
        Self { to: args.to, near: f64::from(args.near), asked: None, from: (String::new(), DVec3::ZERO), under_way: false, taken_back: 0, waits: String::new() }
    }

    /// What it waits for.
    #[must_use]
    pub fn waits_for(&self) -> &str {
        &self.waits
    }

    pub fn tick(&mut self, sight: &Sight, land: &dyn Land, hands: &mut Hands) -> Progress {
        if let Some(what) = land.waits() {
            self.waits = what;
            self.under_way = self.asked.is_some();
            return Progress::Going;
        }
        if sight.typing {
            return Progress::Going;
        }
        if let Some(unable) = sight.me.unable() {
            return unable;
        }
        let (me, here) = (sight.me.at, land.here());
        let mut rough = false;
        if let Some((spot, only_near)) = &self.asked {
            let there = spot.space == here && flat(spot.at, me) <= THERE_M && (spot.at.y - me.y).abs() <= STOREY_M;
            // The game may put a body whose goal has no floor aside: near enough to go on from, once it has moved at all.
            let aside = *only_near && spot.space == here && (self.from.0 != here || flat(self.from.1, me) > THERE_M);
            if !there && !aside && self.under_way {
                self.taken_back += 1;
                if self.taken_back >= TRIES {
                    return Progress::Failed(format!("the game took the jump to {spot:?} back {TRIES} times, to {me} in {here:?}"));
                }
            } else if !there && !aside {
                self.waits = format!("the jump to {spot:?}");
                return Progress::Going;
            }
            if there && spot.yaw.is_some() && !only_near && matches!(&self.to, Place::Thing(n) if land.find(n).is_none_or(|s| s.yaw.is_some())) {
                return Progress::Done;
            }
            rough = *only_near && (there || aside);
        }
        let goal = match &self.to {
            Place::At(x, z) => Some(Spot { space: here.clone(), at: DVec3::new(*x, me.y, *z), yaw: None }),
            Place::Thing(name) => land.find(name),
        };
        let Some(goal) = goal else {
            self.waits = format!("{:?} to be anywhere", self.to);
            return Progress::Going;
        };
        let level = (goal.at.y - me.y).abs() < STOREY_M;
        if goal.yaw.is_none() && goal.space == here {
            if !rough && level && flat(goal.at, me) <= self.near && land.clear(me, goal.at) {
                return Progress::Done;
            }
            if land.loaded(goal.at) {
                let Some(spot) = self.heights().find_map(|up| self.beside(goal.at + DVec3::Y * up, me, here.clone(), land)) else {
                    return Progress::Failed(format!("no free floor within {} m of {:?}", self.near, self.to));
                };
                return self.ask(spot, false, (here, me), hands);
            }
        }
        let rough = goal.yaw.is_none();
        self.ask(goal, rough, (here, me), hands)
    }

    /// What is tried above and below a goal: a thing is where it is, a place on the map is on whatever floor is there, the nearest first.
    fn heights(&self) -> impl Iterator<Item = f64> + use<> {
        let most = if matches!(self.to, Place::At(..)) { SLOPE_M } else { 0.0 };
        std::iter::successors(Some(0.0), |up: &f64| Some(if *up > 0.0 { -up } else { STOREY_M - up })).take_while(move |up| up.abs() <= most)
    }

    fn ask(&mut self, spot: Spot, rough: bool, from: (String, DVec3), hands: &mut Hands) -> Progress {
        (self.from, self.under_way) = (from, false);
        self.waits = format!("the jump to {spot:?}");
        hands.jump = Some(spot.clone());
        self.asked = Some((spot, rough));
        Progress::Going
    }

    /// A free place near `goal` that faces it: on its level first, on the side of `from` first.
    #[allow(clippy::cast_possible_truncation)] // an angle
    fn beside(&self, goal: DVec3, from: DVec3, space: String, land: &dyn Land) -> Option<Spot> {
        let to = from - goal;
        let first = to.x.atan2(to.z);
        let turns = (0..AROUND).map(|i| {
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            first + side * f64::from(i.div_ceil(2)) * std::f64::consts::TAU / f64::from(AROUND)
        });
        let places = RINGS.iter().flat_map(|part| turns.clone().map(move |turn| (self.near * part, turn)));
        let free = |(off, turn): (f64, f64)| {
            let floor = land.floor(goal + DVec3::new(turn.sin(), 0.0, turn.cos()) * off)?;
            land.clear(floor, goal).then_some((floor, turn))
        };
        let mut lower = None;
        for (floor, turn) in places.filter_map(free) {
            // Towards the goal: the other way round.
            let spot = Spot { space: space.clone(), at: floor, yaw: Some((turn + std::f64::consts::PI) as f32) };
            if (floor.y - goal.y).abs() <= LEVEL_M {
                return Some(spot);
            }
            lower = lower.or(Some(spot));
        }
        lower
    }
}
