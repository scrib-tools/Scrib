//! Other people's bodies. The host says some 30 times a second where everybody is ([`Pose`]). They are drawn a moment in the
//! past ([`ViewClock`]), so that there is nearly always a pose behind and one ahead, and a smooth way between ([`PoseTrack`]).

use std::collections::VecDeque;

use glam::Vec3;
use serde::{Deserialize, Serialize};
use sf_action::{RuleKey, TICK_HZ, Tick};
use sf_coords::WorldPos;

use crate::feed::after;
use crate::tunables::Settings;

/// Somebody's body at the end of one tick of the host's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    /// The feet, as they are drawn (steps smoothed out).
    pub feet: WorldPos,
    pub yaw: f32,
    /// How the feet move, m/s, up and down too.
    pub velocity: Vec3,
    pub grounded: bool,
    /// It swims, at the top or under water.
    pub swims: bool,
    /// The move it is in, and since which of the host's ticks: enough to show the move's clip.
    pub mov: RuleKey,
    pub mov_start: Tick,
    /// The newest tick of its own player's that is in it; `None` for the host's own body.
    pub ack: Option<Tick>,
}

/// Weight of a new pose in what the line's delay is taken to be: about half a second of poses.
const LEARN: f64 = 0.07; // tunables: const (a filter's weight; the delay and the speed-up are the tunables)
/// Off by more than this, s, the clock is set, not hurried.
const LOST_S: f64 = 1.0; // tunables: const (a new start, not a drift)
/// An error, s, at which the clock runs at its full extra speed.
const HURRY_S: f64 = 0.05; // tunables: const (the slope of a control loop, whose limit is a tunable)

/// The time that is drawn, in seconds of the host's tick counter. One for everybody the host tells of.
#[derive(Clone, Copy, Debug, Default)]
pub struct ViewClock {
    /// Seconds here since the clock began.
    here: f64,
    /// The host's time minus `here` as the poses arrive.
    ahead: Option<f64>,
    now: Option<f64>,
}

fn secs(tick: Tick) -> f64 {
    f64::from(tick.0) / f64::from(TICK_HZ)
}

impl ViewClock {
    /// Poses of `tick` came in. Each tick once, the newest only.
    pub fn hear(&mut self, tick: Tick) {
        let ahead = secs(tick) - self.here;
        self.ahead = Some(match self.ahead {
            Some(old) if (ahead - old).abs() < LOST_S => old + LEARN * (ahead - old),
            _ => ahead,
        });
    }

    /// A frame of `dt` seconds has passed.
    pub fn advance(&mut self, dt: f32, settings: &Settings) {
        let dt = f64::from(dt);
        self.here += dt;
        let Some(ahead) = self.ahead else { return };
        let goal = self.here + ahead - f64::from(settings.delay);
        self.now = Some(match self.now {
            Some(now) if (goal - (now + dt)).abs() < LOST_S => {
                let hurry = ((goal - (now + dt)) / HURRY_S).clamp(-1.0, 1.0) * f64::from(settings.speed_up);
                now + dt * (1.0 + hurry)
            }
            _ => goal,
        });
    }

    /// The drawn time; `None` until the host was heard.
    #[must_use]
    pub fn now(&self) -> Option<f64> {
        self.now
    }
}

/// How somebody else is drawn now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seen {
    pub feet: WorldPos,
    pub yaw: f32,
    pub velocity: Vec3,
    pub grounded: bool,
    pub swims: bool,
    pub mov: RuleKey,
    /// Seconds since the move began.
    pub mov_age: f32,
}

/// The poses of one body, around the drawn time.
#[derive(Clone, Debug, Default)]
pub struct PoseTrack {
    poses: VecDeque<(Tick, Pose)>,
    /// What is drawn is this far from what the poses say; it dies away.
    error: Vec3,
    /// What the poses said for the last drawn time, and that time.
    drawn: Option<(f64, WorldPos)>,
}

impl PoseTrack {
    /// A pose came in; one that is known or too old is left out.
    pub fn hear(&mut self, tick: Tick, pose: Pose, settings: &Settings) {
        let at = self.poses.iter().rposition(|(t, _)| !after(*t, tick));
        if at.is_some_and(|i| self.poses[i].0 == tick) || (at.is_none() && !self.poses.is_empty()) {
            return;
        }
        // Drawn past the last pose, it went on by a guess; what comes now may say otherwise.
        let before = self.drawn.filter(|(now, _)| self.poses.back().is_some_and(|(t, _)| secs(*t) < *now));
        self.poses.insert(at.map_or(0, |i| i + 1), (tick, pose));
        if let Some((now, guessed)) = before
            && let Some((seen, _)) = self.said(now, settings)
        {
            let off = seen.feet.delta_f32(guessed);
            self.drawn = Some((now, seen.feet));
            // Too far to have been walked: a jump, which is not smoothed.
            self.error = if off.length() > settings.snap { Vec3::ZERO } else { self.error + off };
        }
    }

    /// The body at the drawn time `now` ([`ViewClock::now`]), `dt` seconds after the last frame; `None` until a pose came.
    pub fn at(&mut self, now: f64, dt: f32, settings: &Settings) -> Option<Seen> {
        let (mut seen, jumped) = self.said(now, settings)?;
        if jumped && self.drawn.is_some_and(|(_, last)| seen.feet.delta_f32(last).length() > settings.snap) {
            self.error = Vec3::ZERO;
        }
        self.error *= if settings.settle > 0.0 { 0.5_f32.powf(dt / settings.settle) } else { 0.0 };
        self.drawn = Some((now, seen.feet));
        seen.feet = seen.feet.offset(self.error);
        // One behind the drawn time is needed, and no more.
        while self.poses.len() > 2 && secs(self.poses[1].0) <= now {
            self.poses.pop_front();
        }
        Some(seen)
    }

    /// What the poses say for `now`, and whether that is right after a jump.
    fn said(&self, now: f64, settings: &Settings) -> Option<(Seen, bool)> {
        let next = self.poses.iter().position(|(t, _)| secs(*t) > now);
        let (from, to) = match next {
            Some(0) => return Some((standing(&self.poses[0], now), false)),
            Some(i) => (&self.poses[i - 1], Some(&self.poses[i])),
            None => (self.poses.back()?, None),
        };
        let mut seen = standing(from, now);
        #[allow(clippy::cast_possible_truncation)] // a moment
        let since = (now - secs(from.0)) as f32;
        let Some(to) = to else {
            if since < settings.run_on {
                seen.feet = from.1.feet.offset(from.1.velocity * since);
            } else {
                // Not heard for too long: it stands where it got to.
                seen.feet = from.1.feet.offset(from.1.velocity * settings.run_on);
                seen.velocity = Vec3::ZERO;
            }
            return Some((seen, false));
        };
        #[allow(clippy::cast_possible_truncation)]
        let span = (secs(to.0) - secs(from.0)) as f32;
        let way = from.1.feet.delta_f32(to.1.feet);
        if way.length() > settings.snap + from.1.velocity.length().max(to.1.velocity.length()) * span {
            seen.velocity = Vec3::ZERO;
            return Some((seen, true));
        }
        let t = since / span;
        let mut along = hermite(way, from.1.velocity * span, to.1.velocity * span, t);
        if from.1.grounded != to.1.grounded {
            // A curve through a landing would dip into the ground.
            along.y = way.y * t;
        }
        seen.feet = from.1.feet.offset(along);
        seen.velocity = from.1.velocity.lerp(to.1.velocity, t);
        seen.yaw = from.1.yaw + turn(from.1.yaw, to.1.yaw) * t;
        Some((seen, self.poses.front().is_none_or(|f| f.0 != from.0)))
    }
}

/// `pose` itself, at `now`.
fn standing((_, pose): &(Tick, Pose), now: f64) -> Seen {
    #[allow(clippy::cast_possible_truncation)] // a moment
    let mov_age = (now - secs(pose.mov_start)).max(0.0) as f32;
    Seen { feet: pose.feet, yaw: pose.yaw, velocity: pose.velocity, grounded: pose.grounded, swims: pose.swims, mov: pose.mov, mov_age }
}

/// The cubic curve from 0 to `way` that leaves along `v0` and arrives along `v1` (both per whole span), at `t` of 0..1.
fn hermite(way: Vec3, v0: Vec3, v1: Vec3, t: f32) -> Vec3 {
    let (t2, t3) = (t * t, t * t * t);
    way * (3.0 * t2 - 2.0 * t3) + v0 * (t3 - 2.0 * t2 + t) + v1 * (t3 - t2)
}

/// The short way from yaw `a` to yaw `b`, radians.
fn turn(a: f32, b: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (b - a + PI).rem_euclid(TAU) - PI
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32) -> WorldPos {
        WorldPos::ORIGIN.offset(Vec3::X * x)
    }

    fn x(p: WorldPos) -> f32 {
        WorldPos::ORIGIN.delta_f32(p).x
    }

    /// Walks a circle of radius 5 m at 3 m/s.
    fn round(tick: u32) -> Pose {
        #[allow(clippy::cast_precision_loss)]
        let a = tick as f32 / 60.0 * 3.0 / 5.0;
        let feet = WorldPos::ORIGIN.offset(Vec3::new(a.cos(), 0.0, a.sin()) * 5.0);
        Pose { feet, yaw: turn(0.0, -a), velocity: Vec3::new(-a.sin(), 0.0, a.cos()) * 3.0, grounded: true, ..Pose::default() }
    }

    #[test]
    fn the_curve_goes_through_every_pose_and_stays_near_the_way_between() {
        let settings = Settings::default();
        let mut track = PoseTrack::default();
        for tick in (0..=60).step_by(6) {
            track.hear(Tick(tick), round(tick), &settings);
        }
        for tick in 0..60 {
            let seen = track.clone().at(secs(Tick(tick)), 0.0, &settings).unwrap();
            let off = round(tick).feet.delta_f32(seen.feet).length();
            assert!(off < if tick % 6 == 0 { 1e-5 } else { 1e-3 }, "tick {tick}: {off} m off");
            assert!((seen.velocity.length() - 3.0).abs() < 0.02 && turn(seen.yaw, round(tick).yaw).abs() < 1e-3);
        }
    }

    #[test]
    fn a_far_place_is_a_jump_and_a_long_step_at_speed_is_not() {
        let settings = Settings { snap: 3.0, ..Settings::default() };
        let mut track = PoseTrack::default();
        let still = |x| Pose { feet: at(x), ..Pose::default() };
        track.hear(Tick(0), still(0.0), &settings);
        track.hear(Tick(6), still(20.0), &settings);
        track.hear(Tick(12), still(20.0), &settings);
        for tick in 0..=12 {
            let seen = track.at(secs(Tick(tick)), 1.0 / 60.0, &settings).unwrap();
            assert!((x(seen.feet) - if tick < 6 { 0.0 } else { 20.0 }).abs() < 1e-5, "tick {tick}: {}", x(seen.feet));
        }
        // Half a second lost at 10 m/s.
        let mut track = PoseTrack::default();
        let fast = |x| Pose { feet: at(x), velocity: Vec3::X * 10.0, ..Pose::default() };
        track.hear(Tick(0), fast(0.0), &settings);
        track.hear(Tick(30), fast(5.0), &settings);
        assert!((x(track.at(0.25, 0.01, &settings).unwrap().feet) - 2.5).abs() < 1e-3);
    }

    #[test]
    fn without_news_it_goes_on_for_a_moment_only() {
        let settings = Settings { run_on: 0.15, ..Settings::default() };
        let mut track = PoseTrack::default();
        track.hear(Tick(0), Pose { feet: at(0.0), velocity: Vec3::X * 4.0, ..Pose::default() }, &settings);
        assert!((x(track.at(0.1, 0.1, &settings).unwrap().feet) - 0.4).abs() < 1e-5);
        let seen = track.at(5.0, 0.1, &settings).unwrap();
        assert!((x(seen.feet) - 0.6).abs() < 1e-5 && seen.velocity == Vec3::ZERO);
    }

    #[test]
    fn a_wrong_guess_is_put_right_gently() {
        let settings = Settings { run_on: 0.15, settle: 0.1, ..Settings::default() };
        let mut track = PoseTrack::default();
        track.hear(Tick(0), Pose { feet: at(0.0), velocity: Vec3::X * 4.0, ..Pose::default() }, &settings);
        let guessed = x(track.at(0.1, 0.1, &settings).unwrap().feet);
        // It had stopped at once.
        track.hear(Tick(6), Pose { feet: at(0.0), ..Pose::default() }, &settings);
        track.hear(Tick(60), Pose { feet: at(0.0), ..Pose::default() }, &settings);
        let mut last = guessed;
        for frame in 0..30 {
            let now = x(track.at(0.1 + f64::from(frame) / 60.0, 1.0 / 60.0, &settings).unwrap().feet);
            assert!(now <= last + 1e-6 && last - now < 0.06, "from {last} to {now} in a frame");
            last = now;
        }
        assert!(last < 0.02, "{last}");
    }

    #[test]
    fn the_clock_holds_its_delay_on_a_rough_line() {
        let settings = Settings { delay: 0.1, speed_up: 0.05, ..Settings::default() };
        let mut clock = ViewClock::default();
        assert_eq!(clock.now(), None);
        // Poses every second tick, on their way for 40 to 80 ms; frames of 7 ms.
        let way = |tick: u32| 0.04 + 0.04 * f64::from(tick * 7919 % 13) / 12.0;
        let (mut newest, mut worst, mut slowest, mut fastest) = (None, 0.0_f64, f64::MAX, 0.0_f64);
        for frame in 0..3000 {
            let time = f64::from(frame) * 0.007;
            for tick in (0..1500).step_by(2).filter(|t| secs(Tick(*t)) + way(*t) <= time) {
                if newest.is_none_or(|n| tick > n) {
                    clock.hear(Tick(tick));
                    newest = Some(tick);
                }
            }
            let before = clock.now();
            clock.advance(0.007, &settings);
            if let (Some(before), Some(now)) = (before, clock.now()) {
                let speed = (now - before) / 0.007;
                (slowest, fastest) = (slowest.min(speed), fastest.max(speed));
                if time > 2.0 {
                    worst = worst.max((time - 0.06 - 0.1 - now).abs());
                }
            }
        }
        assert!(worst < 0.02, "{worst} s off its delay");
        assert!(slowest > 0.949 && fastest < 1.051, "{slowest} to {fastest}");
    }

    #[test]
    fn a_clock_far_off_is_set() {
        let settings = Settings::default();
        let mut clock = ViewClock::default();
        clock.hear(Tick(600));
        clock.advance(0.01, &settings);
        assert!((clock.now().unwrap() - (10.01 - f64::from(settings.delay))).abs() < 1e-6);
        clock.hear(Tick(6000));
        clock.advance(0.01, &settings);
        assert!((clock.now().unwrap() - (100.01 - f64::from(settings.delay))).abs() < 1e-6);
    }
}
