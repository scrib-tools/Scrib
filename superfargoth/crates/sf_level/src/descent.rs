//! How the bed of a course goes down from one of its points to the next (`down:` of a [`CoursePoint`]): evenly, over a fall
//! or as rapids (`docs/specs/water-falls-rapids.md`). The heights of both points hold; a word here only says how the way
//! between them is made. Only ground: what the water does over it is the solve's.

use glam::DVec2;
use serde::{Deserialize, Serialize};

use crate::repeat::chance;
use crate::{CoursePoint, Land, LandShape, Rock};

/// The share of a rapid's step that lies flat before its ramp.
const FLAT: f64 = 0.7; // tunables: const (maths: the shape of a step)
/// How far below the lip a dug pool reaches, in depths of it.
const POOL_REACH: f64 = 8.0; // tunables: const (maths: the shape of a pool: sides no steeper than loose stones lie)
/// Stones of more than one stretch: more is a slip of the pen.
const MOST_STONES: f64 = 2000.0; // tunables: const (a limit of the format)

fn half() -> f64 {
    0.5
}

/// The way down from a point of a course to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Descent {
    /// One slope.
    #[default]
    Even,
    /// Over an edge.
    Fall {
        /// Where the edge is, as a share of the way.
        #[serde(default = "half")]
        at: f64,
        /// Metres the bed drops there; none: the whole way down. The rest is spread evenly over the way.
        #[serde(default)]
        drop: Option<f64>,
        /// Metres from the edge to the foot, seen from above.
        #[serde(default = "half")]
        face: f64,
        /// Metres the foot is dug out below the bed.
        #[serde(default)]
        pool: f64,
    },
    /// Down a stair of flat reaches and short ramps.
    Rapids {
        steps: u32,
        /// Metres dug out below each ramp.
        #[serde(default)]
        pool: f64,
        #[serde(default)]
        stones: Option<Stones>,
    },
}

/// Stones strewn over a stretch of bed; reading the level writes them out as [`Land::rocks`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stones {
    /// Share of the bed they cover, before those that lie on each other.
    pub share: f64,
    /// Smallest and largest half length, metres.
    pub half: (f64, f64),
    /// Another number: other stones.
    #[serde(default)]
    pub seed: u64,
}

/// 0 to 1.
#[allow(clippy::cast_precision_loss)]
fn part(seed: u64, stone: u32, which: u64) -> f64 {
    (chance(seed, stone, which) >> 11) as f64 / (1_u64 << 53) as f64
}

/// A hollow `deep` metres deep, deepest in its first third, that begins at `x` = 0 and has run out after its reach, at most `room`.
fn dug(deep: f64, x: f64, room: f64) -> f64 {
    let reach = (deep * POOL_REACH).min(room);
    if deep <= 0.0 || x <= 0.0 || x >= reach { 0.0 } else { deep * (std::f64::consts::PI * (x / reach).powf(0.6)).sin().powi(2) }
}

impl Descent {
    /// The bed at the share `t` of a way `long` metres long, from height `a` down to `b`.
    #[allow(clippy::many_single_char_names)] // short maths
    pub(crate) fn bed(&self, a: f64, b: f64, long: f64, t: f64) -> f64 {
        match *self {
            Self::Even => a + (b - a) * t,
            Self::Fall { at, drop, face, pool } => {
                let drop = drop.unwrap_or(a - b);
                let past = t * long - at * long;
                a + (b - a + drop) * t - drop * (past / face).clamp(0.0, 1.0) - dug(pool, past - face, (1.0 - at) * long - face)
            }
            Self::Rapids { steps, pool, .. } => {
                let (n, u) = (f64::from(steps), t * f64::from(steps));
                let step = u.floor().min(n - 1.0);
                let on = u - step;
                let ramp = ((on - FLAT) / (1.0 - FLAT)).max(0.0);
                let foot = if step > 0.0 { dug(pool, on * long / n, FLAT * long / n) } else { 0.0 };
                a + (b - a) * (step + ramp * ramp * (3.0 - 2.0 * ramp)) / n - foot
            }
        }
    }

    fn problem(&self, a: &CoursePoint, b: Option<&CoursePoint>) -> Option<String> {
        if *self == Self::Even {
            return None;
        }
        let Some(b) = b else { return Some("the last point leads nowhere, its `down` must be left out".into()) };
        let (down, long) = (a.bed - b.bed, a.at.distance(b.at));
        if down.is_nan() || down <= 0.0 || long.is_nan() || long <= 0.0 {
            return Some("the next point must lie lower and elsewhere".into());
        }
        let deep = |pool: f64| pool.is_finite() && pool >= 0.0;
        match *self {
            Self::Even => None,
            Self::Fall { at, drop, face, pool } => {
                let fits = face > 0.0 && at >= 0.0 && at * long + face <= long;
                let drops = drop.is_none_or(|d| d > 0.0 && d <= down);
                (!(fits && drops && deep(pool))).then(|| format!("a fall needs its edge and face on the way ({long:.1} m), a drop up to {down:.1} m and a pool >= 0"))
            }
            Self::Rapids { steps, pool, stones } => {
                let good = stones.is_none_or(|s| s.share >= 0.0 && s.share < 1.0 && s.half.0 > 0.0 && s.half.1 >= s.half.0 && s.half.1.is_finite() && s.count(a, b) <= MOST_STONES);
                (!(steps > 0 && deep(pool) && good)).then(|| format!("rapids need a step or more, a pool >= 0 and stones with a share under 1, sizes > 0 and {MOST_STONES} at most"))
            }
        }
    }
}

impl Stones {
    fn count(&self, a: &CoursePoint, b: &CoursePoint) -> f64 {
        let mean = f64::midpoint(self.half.0, self.half.1);
        // A stone is about three quarters as wide as it is long.
        (self.share * a.at.distance(b.at) * (a.half + b.half) / (std::f64::consts::PI * mean * mean * 0.75)).round()
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // checked against `MOST_STONES`
    fn strewn(self, a: &CoursePoint, b: &CoursePoint) -> impl Iterator<Item = Rock> {
        let (from, way) = (a.at, b.at - a.at);
        let (half_a, half_b) = (a.half, b.half);
        (0..self.count(a, b) as u32).map(move |i| {
            let any = |which| part(self.seed, i, which);
            let (t, across) = (any(0), any(1) * 2.0 - 1.0);
            // Many small ones, few large.
            let long = self.half.0 + (self.half.1 - self.half.0) * any(2) * any(2);
            let more = |which| part(self.seed ^ 0x5bd1_e995, i, which); // tunables: const (maths: a second row of chances)
            Rock {
                at: from + way * t + way.perp().normalize() * across * (half_a + (half_b - half_a) * t),
                up: long * (0.5 + 0.7 * more(0)),
                half: DVec2::new(long, long * (0.6 + 0.3 * more(1))),
                yaw: 180.0 * more(2),
            }
        })
    }
}

/// What is wrong with how a course goes down.
pub(crate) fn problem(points: &[CoursePoint]) -> Option<String> {
    points.iter().enumerate().find_map(|(i, p)| p.down.problem(p, points.get(i + 1)))
}

impl Land {
    /// Writes the stones its courses are strewn with out as its own rocks, after those the file names.
    pub(crate) fn strew(&mut self) {
        for shape in &mut self.shapes {
            let LandShape::Course { points, .. } = shape else { continue };
            for i in 1..points.len() {
                let b = points[i];
                let a = &mut points[i - 1];
                if let Descent::Rapids { stones, .. } = &mut a.down
                    && let Some(stones) = stones.take()
                {
                    self.rocks.extend(stones.strewn(a, &b));
                }
            }
        }
    }
}
