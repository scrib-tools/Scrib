//! What pushes the cloth. A thick body shoves the points out of its way; a thin thing passes between them, so the faces it goes
//! through take a share of its motion.

use glam::{Mat3, Vec3};

use super::build::{Face, float};

/// Widest a thing may be, as a share of the grid's spacing, to slip through the middle of a cell without touching a point: half a
/// square's diagonal.
const THIN: f32 = std::f32::consts::FRAC_1_SQRT_2; // tunables: const (maths)
/// The most pieces a body's way in one step is cut into. Beyond it a very fast one may leave points behind.
const MAX_MOVES: usize = 16; // tunables: const (capacity: bounds the work of one body)
/// The most places a thin capsule is looked at along its length.
const MAX_PLACES: usize = 32; // tunables: const (capacity: bounds the work of one thing)

/// A ball or a capsule that pushes, in metres from the cloth's corner (0, 0), world axes. Its whole way in one update counts, so
/// `was` is where it was at the last update.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pusher {
    /// The two ends of its middle line; alike for a ball.
    pub was: [Vec3; 2],
    pub now: [Vec3; 2],
    pub radius_m: f32,
    /// 0-1: how firmly. A body of 1 lets no point in, a thin thing of 1 drags what it flies through the most.
    pub firmness: f32,
}

impl Pusher {
    #[must_use]
    pub fn ball(was: Vec3, now: Vec3, radius_m: f32, firmness: f32) -> Self {
        Self { was: [was; 2], now: [now; 2], radius_m, firmness }
    }

    /// Whether points of a grid this wide can miss it.
    pub(super) fn thin(&self, spacing_m: f32, gap_m: f32) -> bool {
        self.radius_m + gap_m < THIN * spacing_m
    }

    pub(super) fn usable(&self) -> bool {
        self.was.iter().chain(&self.now).all(|p| p.is_finite()) && self.radius_m >= 0.0 && self.firmness > 0.0 && self.radius_m.is_finite()
    }

    /// Its middle line a share of its way on.
    fn at(&self, share: f32) -> [Vec3; 2] {
        [self.was[0].lerp(self.now[0], share), self.was[1].lerp(self.now[1], share)]
    }

    /// Its way in this update.
    fn way(&self) -> [Vec3; 2] {
        [self.now[0] - self.was[0], self.now[1] - self.was[1]]
    }

    /// Whether any of it comes within `far` of the box between the two shares of its way.
    pub(super) fn near(&self, from: f32, to: f32, (low, high): (Vec3, Vec3), far: f32) -> bool {
        let ([a, b], [c, d]) = (self.at(from), self.at(to));
        let far = Vec3::splat(far + self.radius_m);
        (a.min(b).min(c).min(d) - far).cmple(high).all() && (a.max(b).max(c).max(d) + far).cmpge(low).all()
    }
}

/// The box around points.
pub(super) fn bounds(points: &[Vec3]) -> (Vec3, Vec3) {
    points.iter().fold((Vec3::MAX, Vec3::MIN), |(low, high), p| (low.min(*p), high.max(*p)))
}

/// Pushes the points out of a thick body that goes from share `from` to share `to` of its way: `at` moves; `before` moves along as far
/// as the point would else leave the body faster than the body itself goes (`seconds`: of the whole way, `step_s`: of this step).
#[derive(Clone, Copy, Debug)]
pub(super) struct Shove {
    pub from: f32,
    pub to: f32,
    pub gap_m: f32,
    pub seconds: f32,
    pub step_s: f32,
}

impl Shove {
    /// Gives back how much farther than twice the way the body went it had to move a point (m).
    pub fn run(&self, body: &Pusher, at: &mut [Vec3], before: &mut [Vec3], lightness: &[f32]) -> f32 {
        let mut farthest = 0.0f32;
        let reach = body.radius_m + self.gap_m;
        let way = body.way();
        let longest = way[0].length().max(way[1].length()) * (self.to - self.from);
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped to a small count")]
        let moves = (longest / (0.5 * reach)).ceil().clamp(1.0, float(MAX_MOVES)) as usize;
        for step in 1..=moves {
            let [a, b] = body.at(self.from + (self.to - self.from) * float(step) / float(moves));
            let along = b - a;
            let length2 = along.length_squared();
            for ((at, before), _) in at.iter_mut().zip(&mut *before).zip(lightness).filter(|(_, l)| **l > 0.0) {
                let share = if length2 > 1e-12 { ((*at - a).dot(along) / length2).clamp(0.0, 1.0) } else { 0.0 };
                let off = *at - (a + along * share);
                let far2 = off.length_squared();
                if far2 >= reach * reach {
                    continue;
                }
                let speed = way[0].lerp(way[1], share) / self.seconds;
                let far = far2.sqrt();
                // In the very middle: ahead of it.
                let out = if far > 1e-6 { off / far } else { speed.try_normalize().unwrap_or(Vec3::Z) };
                *at += out * ((reach - far) * body.firmness.min(1.0));
                let gained = (*at - *before).dot(out) - speed.dot(out).max(0.0) * self.step_s;
                if gained > 0.0 {
                    *before += out * gained;
                    farthest = farthest.max(gained - longest);
                }
            }
        }
        farthest
    }
}

/// A thin thing's way from share `from` to share `to`, while the points go from `before` to `at`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Pass<'a> {
    pub from: f32,
    pub to: f32,
    pub before: &'a [Vec3],
    pub at: &'a [Vec3],
    pub seconds: f32,
    /// Share of the speed a face takes.
    pub push: f32,
}

impl Pass<'_> {
    /// Every face the thing comes to stick in or passes through as a whole, and did not stick in before, takes its share once.
    pub fn run(&self, thing: &Pusher, faces: &[Face], spacing_m: f32, speeds: &mut [Vec3], lightness: &[f32]) {
        let (old, new) = (thing.at(self.from), thing.at(self.to));
        let way = thing.way();
        let push = self.push * thing.firmness.min(1.0);
        let length = old[0].distance(old[1]).max(new[0].distance(new[1]));
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped to a small count")]
        let places = (2.0 * length / spacing_m).ceil().min(float(MAX_PLACES)) as usize;
        let low = old[0].min(old[1]).min(new[0]).min(new[1]);
        let high = old[0].max(old[1]).max(new[0]).max(new[1]);
        for face in faces {
            let ids = face.at.map(usize::from);
            let (then, now) = (ids.map(|i| self.before[i]), ids.map(|i| self.at[i]));
            let (face_low, face_high) = bounds(&[then[0], then[1], then[2], now[0], now[1], now[2]]);
            if !(low.cmple(face_high).all() && high.cmpge(face_low).all()) {
                continue;
            }
            let (Some(then), Some(now)) = (Local::new(then), Local::new(now)) else {
                continue;
            };
            let stuck = |ends: [Vec3; 2], face: &Local| {
                if places == 0 { None } else { crossing(face.of(ends[0]), face.of(ends[1])) }
            };
            if stuck(old, &then).is_some() {
                continue;
            }
            let share = |place: usize| {
                if places == 0 { 0.0 } else { float(place) / float(places) }
            };
            let through = |place: usize| {
                let on = |ends: [Vec3; 2]| ends[0].lerp(ends[1], share(place));
                crossing(then.of(on(old)), now.of(on(new))).map(|(weights, _)| (weights, share(place)))
            };
            let Some((weights, share)) = stuck(new, &now).or_else(|| (0..=places).find_map(through)) else {
                continue;
            };
            let speed = way[0].lerp(way[1], share) / self.seconds;
            let [a, b, c] = ids.map(|i| speeds[i]);
            let gain = (speed - Mat3::from_cols(a, b, c) * weights) * push;
            for (i, weight) in ids.into_iter().zip(weights.to_array()) {
                if lightness[i] > 0.0 {
                    speeds[i] += gain * weight;
                }
            }
        }
    }
}

/// A face to tell places by: how far along its two sides, and how far off it.
struct Local {
    corner: Vec3,
    sides: [Vec3; 2],
    normal: Vec3,
}

impl Local {
    fn new([a, b, c]: [Vec3; 3]) -> Option<Self> {
        let sides = [b - a, c - a];
        let normal = sides[0].cross(sides[1]);
        let size2 = normal.length_squared();
        (size2 > 1e-14).then(|| Self { corner: a, sides, normal: normal / size2 })
    }

    fn of(&self, place: Vec3) -> Vec3 {
        let off = place - self.corner;
        Vec3::new(off.cross(self.sides[1]).dot(self.normal), self.sides[0].cross(off).dot(self.normal), off.dot(self.normal))
    }
}

/// Where a straight way between two places of a [`Local`] goes through the face: the corners' weights there, and the share of the way.
fn crossing(from: Vec3, to: Vec3) -> Option<(Vec3, f32)> {
    if (from.z >= 0.0) == (to.z >= 0.0) {
        return None;
    }
    let share = from.z / (from.z - to.z);
    let at = from.lerp(to, share);
    let weights = Vec3::new(1.0 - at.x - at.y, at.x, at.y);
    (weights.min_element() >= 0.0).then_some((weights, share))
}
