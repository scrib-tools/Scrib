//! Moves that keep their own speed (parkour.md): built-up sprint speed, and the two drives a rule
//! may name ([`Drive`]): `Glide` (a slide, a long jump, a roll out of a landing, a jump off a wall)
//! and `WallRun`. A drive needs [`crate::Owner::Sim`]: it writes the mover's intent for as long as
//! the move plays. What a move does is its rule record; [`FreerunParams`] scales it for the player.

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::command::{ActionClass, Command};
use crate::ids::{TICK_HZ, Tick};
use crate::rule::{CompiledRule, Mode};
use crate::step::{ActionOutput, Sense};
use crate::CharacterParams;
use sf_controller::{LocomotionIntent, Side};

// spec: superfargoth/docs/specs/parkour.md
/// The live switch of all of it: rules with a [`Drive`] and the built-up speed.
// spec: superfargoth/docs/specs/parkour.md
pub const FREERUN: Def<bool> = def!(bool "move.freerun.enabled" = false)
    .help("Sprinting builds up speed; crouch at a sprint slides, a sprinting jump goes far, crouch before a landing rolls, a jump along a wall runs on it")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);
pub const BUILD_S: Def<f32> = def!(float "move.freerun.build_s" = 3.0)
    .range(0.2, 10.0)
    .unit(Unit::Seconds)
    .help("Seconds of straight sprint until the top speed is reached")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);
pub const LOSE_S: Def<f32> = def!(float "move.freerun.lose_s" = 0.6)
    .range(0.05, 5.0)
    .unit(Unit::Seconds)
    .help("Seconds without a sprint until all built-up speed is gone")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);
pub const TOP_SPEED: Def<f32> = def!(float "move.freerun.top_speed" = 0.3)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("How much faster than a plain sprint the full built-up speed is, as a share of it")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);
pub const TURN_COST_DEG: Def<f32> = def!(float "move.freerun.turn_cost_deg" = 120.0)
    .range(10.0, 720.0)
    .unit(Unit::Degrees)
    .help("Turning this far costs all built-up speed; less turning costs its share")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);
pub const SLIDE_LENGTH: Def<f32> = def!(float "move.freerun.slide_length" = 1.0)
    .range(0.25, 4.0)
    .unit(Unit::Ratio)
    .help("How far slides go against what their rules say: 2 brakes half as hard")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);
pub const WALL_TIME: Def<f32> = def!(float "move.freerun.wall_time" = 1.0)
    .range(0.25, 4.0)
    .unit(Unit::Ratio)
    .help("How long a wall carries a run against what its rule says")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);
pub const DOWN_BUFFER_S: Def<f32> = def!(float "move.freerun.roll_buffer_s" = 0.35)
    .range(0.0, 1.0)
    .unit(Unit::Seconds)
    .help("How long before touching the ground crouch may be pressed for a roll")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const STUMBLE_MPS: Def<f32> = def!(float "move.freerun.stumble_mps" = 9.0)
    .range(1.0, 50.0)
    .unit(Unit::None)
    .help("A landing this fast or faster, without a roll, costs all built-up speed")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The free run's tunables, for the game catalog.
pub const FREERUN_TUNABLES: &[&dyn AnyDef] = &[&FREERUN, &BUILD_S, &LOSE_S, &TOP_SPEED, &TURN_COST_DEG, &SLIDE_LENGTH, &WALL_TIME, &DOWN_BUFFER_S, &STUMBLE_MPS];

/// The numbers a character free-runs by ([`CharacterParams::freerun`]); the host fills them from
/// [`FREERUN_TUNABLES`]. The default is off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FreerunParams {
    pub enabled: bool,
    pub build_s: f32,
    pub lose_s: f32,
    pub top_speed: f32,
    /// Radians.
    pub turn_cost: f32,
    pub slide_length: f32,
    pub wall_time: f32,
    pub down_buffer_s: f32,
    pub stumble_mps: f32,
}

impl Default for FreerunParams {
    fn default() -> Self {
        Self {
            enabled: FREERUN.default_value(),
            build_s: BUILD_S.default_value(),
            lose_s: LOSE_S.default_value(),
            top_speed: TOP_SPEED.default_value(),
            turn_cost: TURN_COST_DEG.default_value().to_radians(),
            slide_length: SLIDE_LENGTH.default_value(),
            wall_time: WALL_TIME.default_value(),
            down_buffer_s: DOWN_BUFFER_S.default_value(),
            stumble_mps: STUMBLE_MPS.default_value(),
        }
    }
}

impl FreerunParams {
    /// The numbers from the host's store: `f` and `b` read one tunable each.
    #[must_use]
    pub fn tuned(b: impl Fn(&'static Def<bool>) -> bool, f: impl Fn(&'static Def<f32>) -> f32) -> Self {
        Self {
            enabled: b(&FREERUN),
            build_s: f(&BUILD_S),
            lose_s: f(&LOSE_S),
            top_speed: f(&TOP_SPEED),
            turn_cost: f(&TURN_COST_DEG).to_radians(),
            slide_length: f(&SLIDE_LENGTH),
            wall_time: f(&WALL_TIME),
            down_buffer_s: f(&DOWN_BUFFER_S),
            stumble_mps: f(&STUMBLE_MPS),
        }
    }
}

/// How a Sim move keeps going on its own instead of following the stick ([`crate::MoveRule::drive`]).
/// Speeds in m/s, turning in degrees per second.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Drive {
    /// On with the speed it starts with, plus `boost`, less `brake` each second; the stick bends the
    /// way by `steer_deg`. Spent below `end` ([`crate::ExitOn::Spent`]) or after `time` seconds.
    /// `height`: the body's height meanwhile, as a share of its own (a slide fits under a beam; it
    /// goes on at `end` while there is no room to stand up). `off_wall`: speed away from the wall
    /// the move before ran on.
    Glide {
        #[serde(default)]
        boost: f32,
        #[serde(default)]
        brake: f32,
        #[serde(default)]
        steer_deg: f32,
        #[serde(default)]
        end: f32,
        #[serde(default)]
        time: Option<f32>,
        #[serde(default = "whole")]
        height: f32,
        #[serde(default)]
        off_wall: f32,
    },
    /// Along the sensed wall ([`Sense::wall`]) with the speed it starts with, for `time` seconds. It
    /// starts at `rise` m/s up at least; gravity comes in from nothing to `gravity` (a share of the
    /// character's) at the end. Spent when the time is over, the wall ends or the stick lets go.
    /// Its clips may come one per side of the wall ([`FreerunState::wall_side`]): `<slot>.left`, `<slot>.right`.
    /// `gap`: how far the body's centre line keeps from the wall, metres (0: against it), as its clips plant the feet.
    WallRun {
        time: f32,
        rise: f32,
        gravity: f32,
        #[serde(default)]
        gap: f32,
    },
}

fn whole() -> f32 {
    1.0
}

impl Drive {
    pub(crate) fn valid(&self) -> bool {
        let ok = |v: f32| v.is_finite() && v >= 0.0;
        match *self {
            Self::Glide { boost, brake, steer_deg, end, time, height, off_wall } => {
                [boost, brake, steer_deg, end, off_wall].into_iter().all(ok) && time.is_none_or(|t| ok(t) && t > 0.0) && height > 0.0 && height <= 1.0
            }
            Self::WallRun { time, rise, gravity, gap } => ok(time) && time > 0.0 && ok(rise) && ok(gravity) && ok(gap),
        }
    }
}

/// A wall beside the body that may be run on; the shell probes for it ([`Sense::wall`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallSense {
    /// Horizontal, unit, away from the wall.
    pub normal: Vec3,
    /// From the body's centre line, metres.
    pub distance: f32,
}

/// What the free run remembers between ticks. Not saved: a load starts at a plain sprint.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FreerunState {
    /// Built-up speed, 0..=1.
    pub speed: f32,
    /// The way the stick pointed last tick (zero: it did not).
    heading: Vec2,
    crouch: bool,
    /// Crouch pressed in the air.
    down: Option<Tick>,
    run: Option<Run>,
    /// The last wall run on since the ground: it doesn't carry a second run.
    last_wall: Option<Vec3>,
}

/// A running drive.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Run {
    /// Planar.
    velocity: Vec2,
    rise: f32,
    age: f32,
    wall: Option<Vec3>,
    /// Speed toward the wall this tick.
    hold: f32,
    spent: bool,
}

#[allow(clippy::cast_precision_loss)] // the tick rate
const DT: f32 = 1.0 / TICK_HZ as f32;

impl FreerunState {
    /// The running drive is over ([`crate::ExitOn::Spent`]), or gone: switched off, or a save loaded in the middle of it.
    pub(crate) fn spent(&self) -> bool {
        self.run.is_none_or(|r| r.spent)
    }

    /// This wall (by its normal) carried a run already since the feet last touched the ground.
    pub(crate) fn ran_on(&self, normal: Vec3) -> bool {
        self.last_wall.is_some_and(|n| n.dot(normal) > SAME_WALL_COS)
    }

    /// The wall being run on.
    #[must_use]
    pub fn wall(&self) -> Option<Vec3> {
        self.run.and_then(|r| r.wall)
    }

    /// The side of the body the wall being run on is, seen along the run.
    #[must_use]
    pub fn wall_side(&self) -> Option<Side> {
        let run = self.run?;
        let way = Vec3::new(run.velocity.x, 0.0, run.velocity.y);
        Some(if way.cross(Vec3::Y).dot(run.wall?) > 0.0 { Side::Left } else { Side::Right })
    }

    /// A drive runs: the shell senses what it needs ([`Sense::wall`], [`Sense::low_ceiling`]).
    #[must_use]
    pub fn driving(&self) -> bool {
        self.run.is_some()
    }

    /// The command's part, before the buffer: crouch going down at a sprint, or in the air, is a Down
    /// press. True: this tick has a Down press.
    pub(crate) fn command(&mut self, p: &FreerunParams, cmd: &Command, sense: &Sense, mode: Mode) -> bool {
        let crouch = cmd.held(ActionClass::Sneak);
        let down = crouch && !std::mem::replace(&mut self.crouch, crouch);
        if sense.grounded {
            self.last_wall = None;
        }
        if !p.enabled || sense.swim.is_some() {
            self.down = None;
            self.run = None;
            return false;
        }
        if !sense.grounded {
            if down {
                self.down = Some(cmd.tick);
            }
            return false;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a small positive tick count
        let buffer = (p.down_buffer_s / DT).round().max(0.0) as u32;
        let buffered = self.down.take().is_some_and(|t| cmd.tick.since(t) <= buffer);
        buffered || (down && mode == Mode::FreeRun)
    }

    /// Built-up speed for this tick: up in a straight sprint on the ground, kept in the air and in a
    /// drive, lost by turning, by running into something and without the sprint.
    pub(crate) fn build(&mut self, p: &FreerunParams, cmd: &Command, sense: &Sense, mode: Mode, stick_active: bool, plain: f32) {
        if !p.enabled {
            self.speed = 0.0;
            return;
        }
        let heading = if stick_active { cmd.stick.normalize_or_zero() } else { Vec2::ZERO };
        let was = std::mem::replace(&mut self.heading, heading);
        if self.run.is_some() || !sense.grounded {
            return;
        }
        if mode != Mode::FreeRun || heading == Vec2::ZERO {
            self.speed = (self.speed - DT / p.lose_s.max(DT)).max(0.0);
            return;
        }
        // Held up: a wall, a crowd.
        if self.speed > 0.0 && sense.planar_speed < 0.5 * plain {
            self.speed = 0.0;
            return;
        }
        let turned = if was == Vec2::ZERO { 0.0 } else { was.angle_to(heading).abs() };
        self.speed = (self.speed + DT / p.build_s.max(DT) - turned / p.turn_cost.max(1e-3)).clamp(0.0, 1.0);
    }

    /// Everything built up is gone (a hard landing).
    pub(crate) fn stumble(&mut self) {
        self.speed = 0.0;
    }

    /// The sprint intent with the built-up speed.
    pub(crate) fn quicken(&self, p: &FreerunParams, intent: &mut LocomotionIntent) {
        intent.desired_velocity *= 1.0 + self.speed * p.top_speed;
    }

    /// A move starts: its drive takes over the body's speed, or none runs on.
    pub(crate) fn start(&mut self, r: &CompiledRule, sense: &Sense) {
        let before = self.run.take();
        let Some(drive) = r.rule.drive else { return };
        let facing = if self.heading == Vec2::ZERO { Vec2::new(sense.yaw.sin(), sense.yaw.cos()) } else { self.heading };
        let way = before.filter(|b| b.velocity.length_squared() > 1e-6).map_or(facing, |b| b.velocity.normalize());
        self.run = Some(match drive {
            Drive::Glide { boost, off_wall, .. } => {
                let push = before.and_then(|b| b.wall).map_or(Vec2::ZERO, |n| Vec2::new(n.x, n.z) * off_wall);
                Run { velocity: way * (sense.planar_speed + boost) + push, rise: 0.0, age: 0.0, wall: None, hold: 0.0, spent: false }
            }
            Drive::WallRun { rise, .. } => {
                let n = sense.wall.map_or(Vec3::ZERO, |w| w.normal);
                self.last_wall = Some(n);
                let along = way - Vec2::new(n.x, n.z) * way.dot(Vec2::new(n.x, n.z));
                Run { velocity: along.normalize_or_zero() * sense.planar_speed, rise: sense.vertical_speed.max(rise), age: 0.0, wall: Some(n), hold: 0.0, spent: false }
            }
        });
    }

    /// The running drive's tick: the intent, and what the shell does with the body.
    pub(crate) fn drive(&mut self, p: &CharacterParams, r: Option<&CompiledRule>, cmd: &Command, sense: &Sense, out: &mut ActionOutput) {
        let (Some(run), Some(drive)) = (self.run.as_mut(), r.and_then(|r| r.rule.drive)) else { return };
        run.age += DT;
        let stick = if cmd.stick.length() > p.deadzone { cmd.stick.normalize_or_zero() } else { Vec2::ZERO };
        match drive {
            Drive::Glide { brake, steer_deg, end, time, height, .. } => {
                let speed = (run.velocity.length() - brake / p.freerun.slide_length.max(1e-3) * DT).max(end);
                let mut way = run.velocity.normalize_or_zero();
                if stick != Vec2::ZERO && way != Vec2::ZERO {
                    let max = steer_deg.to_radians() * DT;
                    way = Vec2::from_angle(way.angle_to(stick).clamp(-max, max)).rotate(way);
                }
                // Held low at its slowest: the stick picks the way out, or a body against a post would lie there for good.
                if sense.low_ceiling && speed <= end && stick != Vec2::ZERO {
                    way = stick;
                }
                run.velocity = way * speed;
                run.spent = !sense.low_ceiling && ((brake > 0.0 && speed <= end) || time.is_some_and(|t| run.age >= t));
                out.body_height = (height < 1.0).then_some(height);
            }
            Drive::WallRun { time, gravity, gap, .. } => {
                let time = time * p.freerun.wall_time.max(1e-3);
                if let Some(w) = sense.wall {
                    // Round a bend of the wall: the way turns with it, the speed stays.
                    let n = Vec2::new(w.normal.x, w.normal.z);
                    let speed = run.velocity.length();
                    run.velocity = (run.velocity - n * run.velocity.dot(n)).normalize_or_zero() * speed;
                    run.wall = Some(w.normal);
                    run.hold = ((w.distance - gap) / HOLD_S).clamp(-WALL_HOLD_MPS, WALL_HOLD_MPS);
                    self.last_wall = Some(w.normal);
                }
                run.rise -= p.gravity * gravity * (run.age / time).clamp(0.0, 1.0) * DT;
                run.spent = run.age >= time || sense.wall.is_none() || stick.dot(run.velocity.normalize_or_zero()) <= 0.0;
                out.rise = Some(run.rise);
            }
        }
        // Held at its gap from the wall, so a wall that bends away is followed.
        let hold = run.wall.map_or(Vec2::ZERO, |n| Vec2::new(-n.x, -n.z) * run.hold);
        let v = run.velocity + hold;
        out.intent.desired_velocity = Vec3::new(v.x, 0.0, v.y);
        out.intent.desired_facing = (run.velocity.length_squared() > 1e-6).then(|| run.velocity.x.atan2(run.velocity.y));
        out.steers = false;
    }
}

/// Cosine within which two walls are the same one (~25 degrees).
const SAME_WALL_COS: f32 = 0.9; // tunables: const (a facing wall and a corner count as new ones)

/// Highest speed toward or away from the wall while running on it, m/s.
const WALL_HOLD_MPS: f32 = 1.5; // tunables: const (a step to the side within the run)

/// The time in which a body off its gap is back at it, seconds.
const HOLD_S: f32 = 0.1; // tunables: const (a few ticks: no overshoot)
