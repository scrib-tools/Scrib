//! The verbs that move the player: `go_to`, `look_at` and `use`. No map and no path: straight on, around what stands in the way,
//! by the places the file names where that is not enough.


use std::collections::VecDeque;

use glam::{DVec3, Vec2};
use serde::Deserialize;
use sf_action::{ActionClass, Tick, ViewDir};

use crate::fight::{ON_IT, PRESS_TICKS};
use crate::skill::around;
use crate::{Eyes, Hands, Progress, Sight, Skill, Words};

/// A place on the way is reached within this, m.
pub(crate) const THERE_M: f64 = 0.75; // tunables: const (a step: nobody aims at it closer)
/// Between two ways the walker weighs, degrees.
const FAN_DEG: f32 = 15.0; // tunables: const (finer than a body's width at arm's length)
/// So many of them to each side.
const FAN: u8 = 9; // tunables: const (up to 135 degrees: farther is walking back)

/// Between two looks at the map, ticks.
const ASK_TICKS: u32 = 30; // tunables: const (who walks on has moved a few steps; a search over the whole map each tick is dear)
/// Between two marks of the trail a failed walk shows, ticks, and how many of them.
const TRAIL_TICKS: u32 = 60; // tunables: const (a page of a report)
const TRAIL: usize = 20; // tunables: const (a page of a report)
/// Another floor: near on the flat is not there, m.
pub(crate) const STOREY_M: f64 = 2.0; // tunables: const (below a room's height, above a stair's few steps)

/// So near a thing on the flat the player walks no further and looks down for it, m.
const ARM_M: f32 = 0.6; // tunables: const (within reach of a hand; what is solid stops the body before)
/// The eyes above the feet, about, m.
const EYES_M: f32 = 1.6; // tunables: const (a grown person; the search goes past it)
/// The search goes so far past the thing, radians.
const PAST_IT: f32 = 0.2; // tunables: const (for eyes that are higher or lower)
/// The view's tilt in a tick, radians.
const TILT: f32 = 0.03; // tunables: const (100 degrees a second, a calm look down)

/// The view is as low as the game lets it when it has not moved for so long, ticks.
/// A step back that gets no farther for so long has something behind it.
const STUCK_TICKS: u32 = 10; // tunables: const (longer than a key's way through the game)
/// What lies below that view is looked at from so far off, m.
const BACK_M: f32 = 1.0; // tunables: const (a step back; from there the floor is 60 degrees down)
/// Who gets no farther than this in a tick stands, m.
const SLIDE_M: f32 = 0.001; // tunables: const (6 cm a second; a slow walk is ten times that)
/// Having stepped back the player goes nearer only from farther than this, m.
const STAYS_M: f32 = 1.6; // tunables: const (BACK_M and what it slides on; still within an arm and a stoop)

/// Where something is.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub enum Place {
    /// Somebody or something in view, by name; of several, the nearest.
    Thing(String),
    /// East and south (x, z) in the world, m.
    At(f64, f64),
}

/// A place the player looks for and then keeps in mind.
#[derive(Clone, Debug)]
struct Goal {
    place: Place,
    known: Option<DVec3>,
}

impl Goal {
    fn new(place: Place) -> Self {
        Self { place, known: None }
    }

    /// The way there on the ground, m; `None` before it was seen.
    #[allow(clippy::cast_possible_truncation)] // near the player
    fn way(&mut self, sight: &Sight, eyes: &dyn Eyes) -> Option<Vec2> {
        let me = sight.me.at;
        match &self.place {
            Place::At(x, z) => self.known = Some(DVec3::new(*x, me.y, *z)),
            Place::Thing(name) => self.known = eyes.find(name).map(|to| me + to.as_dvec3()).or(self.known),
        }
        self.known.map(|at| (at - me).as_vec3()).map(|to| Vec2::new(to.x, to.z))
    }
}

/// Turns towards `way`, or looks round for what was not seen yet; whether the view is on it.
fn look(sight: &Sight, skill: &Skill, way: Option<Vec2>, hands: &mut Hands) -> bool {
    let view = sight.me.view;
    let Some(way) = way else {
        hands.view = Some(skill.turned_round(view));
        return false;
    };
    let yaw = if way == Vec2::ZERO { view.yaw } else { way.x.atan2(way.y) };
    // Level again after a look down.
    let pitch = view.pitch - view.pitch.clamp(-TILT, TILT);
    hands.view = Some(ViewDir { pitch, ..skill.turned(view, yaw) });
    around(yaw - view.yaw).abs() < ON_IT
}

/// Around what stands in the way.
#[derive(Clone, Copy, Debug, Default)]
struct Steering {
    /// The side it goes round on, until the straight way is free again.
    side: Option<f32>,
}

impl Steering {
    /// The way to walk for one `far` off along `ahead`.
    fn way(&mut self, ahead: Vec2, far: f32, looks_ahead: f32, eyes: &dyn Eyes) -> Vec2 {
        let wanted = looks_ahead.min(far);
        let room = |degrees: f32| {
            let way = Vec2::from_angle(degrees.to_radians()).rotate(ahead);
            (way, eyes.room(way, wanted))
        };
        let straight = room(0.0);
        if straight.1 >= wanted {
            self.side = None;
            return straight.0;
        }
        let first = self.side.unwrap_or(1.0);
        let side = |side: f32| (1..=FAN).map(move |i| (side, side * f32::from(i) * FAN_DEG));
        let mut ways: Vec<_> = side(first).chain(side(-first)).collect();
        if self.side.is_none() {
            // Not going round anything yet: whichever turns off least.
            ways.sort_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
        }
        let mut best = straight;
        for (side, degrees) in ways {
            let (way, free) = room(degrees);
            if free >= wanted {
                self.side = Some(side);
                return way;
            }
            if free > best.1 {
                best = (way, free);
            }
        }
        best.0
    }
}

/// `with: (to: Thing("<name>"), near: <m>, by: [(x, z), ...])`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoToArgs {
    pub to: Place,
    /// It stops so far from its middle, m.
    pub near: f32,
    /// Places to pass on the way.
    #[serde(default)]
    pub by: Vec<(f64, f64)>,
}

/// The verb `go_to`.
#[derive(Clone, Debug)]
pub struct GoTo {
    near: f32,
    /// The next one first.
    goals: Vec<Goal>,
    skill: Skill,
    steering: Steering,
    /// What is left of the way the map gave, and when it was asked.
    corners: Vec<DVec3>,
    asked: Option<Tick>,
    /// Where it was, second by second, and how many corners were left: for the report.
    trail: VecDeque<(Tick, DVec3, usize)>,
}

impl GoTo {
    #[must_use]
    pub fn new(args: GoToArgs, skill: Skill) -> Self {
        let goals = args.by.into_iter().map(|(x, z)| Place::At(x, z)).chain([args.to]).map(Goal::new).collect();
        Self { near: args.near, goals, skill, steering: Steering::default(), corners: Vec::new(), asked: None, trail: VecDeque::new() }
    }

    /// What it waits for: how far off the goal is, by which way, and where the walk went.
    #[must_use]
    pub fn waits_for(&self) -> String {
        let goal = self.goals[0].known.map_or_else(|| "a place it has not seen".to_owned(), |at| format!("{:.1} {:.1} {:.1}", at.x, at.y, at.z));
        let trail: Vec<_> = self.trail.iter().map(|(_, at, left)| format!("{:.1} {:.1} {:.1} ({left})", at.x, at.y, at.z)).collect();
        let next = self.corners.first().map_or_else(|| "straight on, no way known".to_owned(), |c| format!("by {:.1} {:.1} {:.1}", c.x, c.y, c.z));
        format!("{goal}, {next}; it was at (corners left): {}", trail.join(", "))
    }

    /// The next corner of the map's way to the goal at hand; `None`: straight there.
    #[allow(clippy::cast_possible_truncation)] // near the player
    fn corner(&mut self, sight: &Sight, eyes: &dyn Eyes) -> Option<Vec2> {
        let (me, goal) = (sight.me.at, self.goals[0].known?);
        if self.asked.is_none_or(|at| sight.tick.since(at) >= ASK_TICKS) {
            self.asked = Some(sight.tick);
            self.corners = eyes.way((goal - me).as_vec3()).unwrap_or_default().into_iter().map(|c| me + c.as_dvec3()).collect();
        }
        let flat = |c: &DVec3| { let to = *c - me; Vec2::new(to.x as f32, to.z as f32) };
        while self.corners.first().is_some_and(|c| f64::from(flat(c).length()) < THERE_M) {
            self.corners.remove(0);
        }
        self.corners.first().map(flat)
    }

    pub fn tick(&mut self, sight: &Sight, eyes: &dyn Eyes, hands: &mut Hands) -> Progress {
        if let Some(unable) = sight.me.unable() {
            return unable;
        }
        #[allow(clippy::cast_possible_truncation)] // a step
        while self.goals.len() > 1 && self.goals[0].way(sight, eyes).is_some_and(|w| w.length() < THERE_M as f32) {
            self.goals.remove(0);
            self.asked = None;
        }
        if self.trail.back().is_none_or(|(at, ..)| sight.tick.since(*at) >= TRAIL_TICKS) {
            self.trail.push_back((sight.tick, sight.me.at, self.corners.len()));
            if self.trail.len() > TRAIL {
                self.trail.pop_front();
            }
        }
        let last = self.goals.len() == 1;
        let way = self.goals[0].way(sight, eyes);
        let Some((ahead, far)) = way.map(|w| (w.normalize_or(Vec2::Y), w.length())) else {
            look(sight, &self.skill, None, hands);
            return Progress::Going;
        };
        let level = self.goals[0].known.is_none_or(|at| (at.y - sight.me.at.y).abs() < STOREY_M);
        if last && far <= self.near && level {
            return Progress::Done;
        }
        let corner = self.corner(sight, eyes);
        look(sight, &self.skill, corner.or(way), hands);
        let (ahead, far) = match corner {
            Some(c) => (c.normalize_or(ahead), c.length()),
            None => (ahead, if last && level { far - self.near } else { far }),
        };
        hands.stick = self.steering.way(ahead, far, self.skill.looks_ahead_m, eyes);
        Progress::Going
    }
}

/// `with: (at: Thing("<name>"))`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LookAtArgs {
    pub at: Place,
}

/// The verb `look_at`: turns the view until it is on it.
#[derive(Clone, Debug)]
pub struct LookAt {
    goal: Goal,
    skill: Skill,
}

impl LookAt {
    #[must_use]
    pub fn new(args: LookAtArgs, skill: Skill) -> Self {
        Self { goal: Goal::new(args.at), skill }
    }

    pub fn tick(&mut self, sight: &Sight, eyes: &dyn Eyes, hands: &mut Hands) -> Progress {
        let way = self.goal.way(sight, eyes);
        if look(sight, &self.skill, way, hands) { Progress::Done } else { Progress::Going }
    }
}

/// `with: (what: Thing("<name>"), says: ["<key or words>", ...])`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UseArgs {
    pub what: Place,
    /// What the prompt must say, all of it: else another thing beside it would do.
    pub says: Vec<String>,
}

/// The verb `use`: turns to it, goes nearer until the prompt says what it should, and presses the use button once.
#[derive(Clone, Debug)]
pub struct Use {
    goal: Goal,
    says: Vec<String>,
    skill: Skill,
    pressed: u32,
    /// The search is on its way up again.
    up: bool,
    /// The view's tilt at the last look down, and for how many ticks it has stood still.
    tilt: (f32, u32),
    stand: Stand,
}

/// From where the player looks down for a thing.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stand {
    /// Beside it.
    Near,
    /// It lies lower than the game lets one look: a step back. How far off it is by now, m, and for how many ticks that has not grown.
    GoesBack { far: f32, still: u32 },
    Back,
}

impl Use {
    /// # Errors
    /// Nothing the prompt must say.
    pub fn new(args: UseArgs, skill: Skill, words: Words) -> Result<Self, String> {
        if args.says.is_empty() {
            return Err("`says` is empty: any prompt would do".to_owned());
        }
        Ok(Self { goal: Goal::new(args.what), says: args.says.iter().map(|k| words(k)).collect(), skill, pressed: 0, up: false, tilt: (0.0, 0), stand: Stand::Near })
    }

    /// What it waits for.
    #[must_use]
    pub fn waits_for(&self) -> String {
        format!("the prompt to say {:?}", self.says)
    }

    pub fn tick(&mut self, sight: &Sight, eyes: &dyn Eyes, hands: &mut Hands) -> Progress {
        if self.pressed >= PRESS_TICKS {
            return if sight.typing { Progress::Going } else { Progress::Done };
        }
        if let Some(unable) = sight.me.unable() {
            return unable;
        }
        let offered = sight.screen.prompt.as_ref().is_some_and(|p| self.says.iter().all(|w| p.contains(w.as_str())));
        if self.pressed > 0 || offered {
            self.pressed += 1;
            hands.held.insert(ActionClass::Interact);
            return Progress::Going;
        }
        let way = self.goal.way(sight, eyes);
        if look(sight, &self.skill, way, hands) {
            let far = way.unwrap_or_default().length();
            let ahead = way.unwrap_or_default().normalize_or(Vec2::Y);
            if let Stand::GoesBack { far: most, still } = &mut self.stand {
                *still = if far > *most + SLIDE_M { 0 } else { *still + 1 };
                *most = most.max(far);
                if far < BACK_M && *still < STUCK_TICKS {
                    hands.stick = -ahead;
                    return Progress::Going;
                }
                self.stand = Stand::Back;
            }
            if far > if self.stand == Stand::Near { ARM_M } else { STAYS_M } {
                hands.stick = ahead;
            } else {
                self.search(sight, far, hands);
            }
        }
        Progress::Going
    }

    /// It is at hand and nothing is offered: it lies lower than where the view points. Down to it and up again.
    #[allow(clippy::cast_possible_truncation)] // near the player
    fn search(&mut self, sight: &Sight, far: f32, hands: &mut Hands) {
        let height = self.goal.known.map_or(0.0, |at| (at.y - sight.me.at.y) as f32);
        let lowest = ((height - EYES_M).atan2(far.max(0.1)) - PAST_IT).max(-1.5);
        let Some(view) = &mut hands.view else { return };
        let pitch = sight.me.view.pitch;
        let still = if (pitch - self.tilt.0).abs() < TILT * 0.1 { self.tilt.1 + 1 } else { 0 };
        self.tilt = (pitch, still);
        let stuck = !self.up && still >= STUCK_TICKS;
        if stuck {
            self.tilt.1 = 0;
            if self.stand == Stand::Near {
                self.stand = Stand::GoesBack { far, still: 0 };
            }
        }
        self.up = if self.up { pitch < 0.0 } else { pitch <= lowest || stuck };
        view.pitch = (pitch + if self.up { TILT } else { -TILT }).clamp(lowest.min(0.0), 0.0);
    }
}
