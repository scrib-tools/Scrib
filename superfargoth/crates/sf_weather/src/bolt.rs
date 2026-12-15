//! The lightning bolt: its channel polylines and the light of its strokes. Pure and seeded, so every peer draws
//! the same bolt.
//!
//! Ported from `bevy_elements` 0.8.1 (github.com/bevy-coven/bevy_elements, commit 2502eac, MIT OR Apache-2.0),
//! `src/lightning/bolt.rs`: `grow`, `generate` and `Strokes`, after Reed and Wyvill, "Visual Simulation of Lightning"
//! (SIGGRAPH 1994). Ours: the numbers are data ([`BoltShape`], [`StrokeShape`]), the channel ends exactly at the top
//! asked for, a short bolt takes shorter segments, branches fork toward the ground as a descending leader's do (the
//! source forks them upward), an afterglow under the strokes, and the limit on flashes ([`FlashBudget`]).

use std::f32::consts::TAU;

use glam::Vec3;
use serde::{Deserialize, Serialize};
use smallvec::{SmallVec, smallvec};

use crate::hash;

/// Deepest channel level: 0 main, 1 branch, 2 twig.
const MAX_LEVEL: u8 = 2; // tunables: const (the model's tree depth, Reed and Wyvill)
/// A channel stops after this many segments whatever the data says.
const MAX_SEGMENTS: u32 = 2048; // tunables: const (capacity)
/// The strokes' stream, apart from the shape's.
const STROKE_STREAM: u64 = 0x5742_4F4B_4553_5452; // tunables: const (a hash salt)

/// The bolt's shape (weather data). Defaults: Reed and Wyvill's, as `bevy_elements` has them.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BoltShape {
    /// Segment length range, meters.
    pub segment_m: [f32; 2],
    /// The main channel has at least about this many segments: a bolt from a low cloud takes shorter ones.
    pub min_segments: f32,
    /// Mean and standard deviation of a segment's angle to the channel's axis, degrees.
    pub deviation_deg: [f32; 2],
    /// Chance of a branch at each segment of the main channel, and of a twig at each of a branch.
    pub branch_chance: [f32; 2],
    /// Length of a branch, segments.
    pub branch_segments: [u32; 2],
    /// Angle of a branch to the segment it leaves, degrees.
    pub branch_deg: [f32; 2],
    /// Width and light of a branch against its parent's.
    pub branch_ratio: [f32; 2],
}

impl Default for BoltShape {
    fn default() -> Self {
        Self {
            segment_m: [5.0, 15.0], // tunables: const (default of a weather record field; a weather's `lightning.bolt` sets it)
            min_segments: 40.0, // tunables: const (default of a weather record field; a weather's `lightning.bolt` sets it)
            deviation_deg: [16.0, 8.0], // tunables: const (default of a weather record field; a weather's `lightning.bolt` sets it)
            branch_chance: [0.15, 0.025],
            branch_segments: [10, 20],
            branch_deg: [10.3, 43.0], // tunables: const (default of a weather record field; a weather's `lightning.bolt` sets it)
            branch_ratio: [0.45, 0.6], // tunables: const (default of a weather record field; a weather's `lightning.bolt` sets it)
        }
    }
}

/// A small deterministic stream over [`hash::mix`].
struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 = hash::mix(self.0);
        hash::unit(self.0)
    }

    #[allow(clippy::cast_possible_truncation)]
    fn range(&mut self, [lo, hi]: [f32; 2]) -> f32 {
        lo + (hi - lo) * self.unit() as f32
    }

    /// Uniform in `lo..=hi`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn int(&mut self, [lo, hi]: [u32; 2]) -> u32 {
        let hi = hi.max(lo);
        (lo + (self.unit() * f64::from(hi - lo + 1)) as u32).min(hi)
    }

    /// Standard normal (Box-Muller, one value per two draws).
    #[allow(clippy::cast_possible_truncation)]
    fn normal(&mut self) -> f32 {
        let (a, b) = (1.0 - self.unit(), self.unit());
        ((-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos()) as f32
    }
}

/// One channel: its nodes, and its width and light against the main channel's.
#[derive(Clone, Debug, PartialEq)]
pub struct Channel {
    /// 0 main channel, 1 branch, 2 twig.
    pub level: u8,
    pub ratio: f32,
    /// The main channel's run from the foot up; a branch's from its fork on.
    pub points: Vec<Vec3>,
}

/// `channels[0]` is the main channel; the rest are branches and twigs. Empty when the foot is in the cloud.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bolt {
    pub channels: Vec<Channel>,
}

/// `axis` turned by `theta` at azimuth `phi` about itself (radians).
fn deflect(axis: Vec3, theta: f32, phi: f32) -> Vec3 {
    let (u, v) = axis.any_orthonormal_pair();
    let (s, c) = phi.sin_cos();
    (axis * theta.cos() + (u * c + v * s) * theta.sin()).normalize()
}

/// Grows a channel from `start`, every segment turned from `axis` (not from the last segment, which would wander off),
/// for at most `count` segments. It ends exactly on the height `end` when it crosses it. Returns the nodes and the
/// forks: where, and along which direction.
#[allow(clippy::too_many_arguments)]
fn grow(rng: &mut Rng, shape: &BoltShape, scale: f32, start: Vec3, axis: Vec3, end: f32, count: u32, chance: f32) -> (Vec<Vec3>, Vec<(Vec3, Vec3)>) {
    let (mut points, mut forks, mut p) = (vec![start], Vec::new(), start);
    for _ in 0..count.min(MAX_SEGMENTS) {
        let theta = (shape.deviation_deg[0] + shape.deviation_deg[1] * rng.normal()).abs().to_radians();
        let dir = deflect(axis, theta, rng.range([0.0, TAU]));
        let next = p + dir * rng.range(shape.segment_m) * scale;
        if (next.y >= end) == (axis.y > 0.0) && (next.y - p.y).abs() > 0.0 {
            let mut last = p + (next - p) * ((end - p.y) / (next.y - p.y)).clamp(0.0, 1.0);
            last.y = end;
            points.push(last);
            break;
        }
        p = next;
        points.push(p);
        if chance > 0.0 && rng.unit() < f64::from(chance) {
            forks.push((p, dir));
        }
    }
    (points, forks)
}

/// The bolt of `seed` between `foot` and the height `top_y`: the main channel starts exactly at `foot` and ends exactly
/// at `top_y`, wandering sideways on the way; branches fork from it toward the ground.
pub fn generate(shape: &BoltShape, seed: u64, foot: Vec3, top_y: f32) -> Bolt {
    let height = top_y - foot.y;
    if height <= 0.0 {
        return Bolt::default();
    }
    let mean = f32::midpoint(shape.segment_m[0], shape.segment_m[1]);
    let scale = (height / (shape.min_segments.max(1.0) * mean).max(1e-3)).min(1.0);
    let mut rng = Rng(seed);
    let (points, forks) = grow(&mut rng, shape, scale, foot, Vec3::Y, top_y, MAX_SEGMENTS, shape.branch_chance[0]);
    let mut channels = vec![Channel { level: 0, ratio: 1.0, points }];
    // The nodes run up and the leader comes down: a fork leaves against the node's direction. A twig keeps its branch's.
    let mut pending: std::collections::VecDeque<_> = forks.into_iter().map(|(at, dir)| (0_usize, at, -dir)).collect();
    while let Some((parent, at, dir)) = pending.pop_front() {
        let (level, ratio) = (channels[parent].level + 1, channels[parent].ratio * rng.range(shape.branch_ratio));
        let axis = deflect(dir, rng.range(shape.branch_deg).to_radians(), rng.range([0.0, TAU]));
        let count = rng.int(shape.branch_segments);
        let chance = if level < MAX_LEVEL { shape.branch_chance[1] } else { 0.0 };
        // It stops at the foot's height, or the top's if it turned upward.
        let end = if axis.y > 0.0 { top_y } else { foot.y };
        let (points, forks) = grow(&mut rng, shape, scale, at, axis, end, count, chance);
        pending.extend(forks.into_iter().map(|(at, dir)| (channels.len(), at, dir)));
        channels.push(Channel { level, ratio, points });
    }
    Bolt { channels }
}

/// The strokes of a flash (weather data).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StrokeShape {
    /// Strokes after the first.
    pub restrikes: [u32; 2],
    /// Time between two strokes, seconds.
    pub gap_s: [f32; 2],
    /// Their light against the first's.
    pub level: [f32; 2],
    /// A stroke's light falls to 1/e over this, seconds.
    pub decay_s: f32,
    /// Share of the flash that is the slow afterglow (it fades over `Lightning::fade_s`); the strokes have the rest.
    pub afterglow: f32,
}

impl Default for StrokeShape {
    fn default() -> Self {
        Self { restrikes: [1, 2], gap_s: [0.04, 0.08], level: [0.25, 0.5], decay_s: 0.0434, afterglow: 0.35 } // tunables: const (default of a weather record field; a weather's `lightning.bolt` sets it)
    }
}

/// The strokes of one flash, seconds after it starts: one envelope for the bolt, the land, the clouds, the fog and the rain.
#[derive(Clone, Debug, PartialEq)]
pub struct Strokes {
    /// (time, light) of each, the first (0, 1).
    pub strokes: SmallVec<[(f64, f64); 4]>,
    decay_s: f64,
    fade_s: f64,
    afterglow: f64,
}

/// The mean over `[from, to]` of a light that jumps to 1 at `at` and falls to 1/e over `tau`.
fn mean_decay(at: f64, tau: f64, from: f64, to: f64) -> f64 {
    let (a, b) = (from.max(at) - at, to - at);
    if b < 0.0 || to < from {
        0.0
    } else if to - from < 1e-9 {
        (-b / tau).exp()
    } else {
        tau / (to - from) * ((-a / tau).exp() - (-b / tau).exp())
    }
}

impl Strokes {
    /// The strokes of `seed`; `fade_s` is the afterglow's.
    pub fn new(shape: &StrokeShape, seed: u64, fade_s: f32) -> Self {
        let mut rng = Rng(seed ^ STROKE_STREAM);
        let mut strokes: SmallVec<[(f64, f64); 4]> = smallvec![(0.0, 1.0)];
        let mut t = 0.0;
        for _ in 0..rng.int(shape.restrikes) {
            t += f64::from(rng.range(shape.gap_s));
            strokes.push((t, f64::from(rng.range(shape.level))));
        }
        Self { strokes, decay_s: f64::from(shape.decay_s.max(1e-3)), fade_s: f64::from(fade_s.max(1e-3)), afterglow: f64::from(shape.afterglow.clamp(0.0, 1.0)) }
    }

    /// The main channel's light, mean over the frame `[from, to]`: a stroke between two frames is never lost.
    pub fn channel(&self, from: f64, to: f64) -> f64 {
        self.strokes.iter().map(|(at, level)| level * mean_decay(*at, self.decay_s, from, to)).sum()
    }

    /// The branches' light over the frame: the first stroke's only (later ones run down the main channel).
    pub fn branches(&self, from: f64, to: f64) -> f64 {
        self.strokes.first().map_or(0.0, |(at, level)| level * mean_decay(*at, self.decay_s, from, to))
    }

    /// The light on the land, the clouds, the fog and the rain over the frame: the strokes over the afterglow.
    pub fn flash(&self, from: f64, to: f64) -> f64 {
        if self.strokes.is_empty() {
            return 0.0;
        }
        (1.0 - self.afterglow) * self.channel(from, to) + self.afterglow * mean_decay(0.0, self.fade_s, from, to)
    }
}

/// Seconds any limit on flashes is counted over.
const WINDOW_S: f64 = 1.0; // tunables: const (WCAG 2.3.1: flashes "in any one second period")

/// Admits strokes so that no second holds more than a limit of them (WCAG 2.3.1 "Three Flashes or Below Threshold":
/// a stroke and its fall is one flash). Times are on one clock, seconds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FlashBudget {
    admitted: Vec<f64>,
}

impl FlashBudget {
    fn admit(&mut self, t: f64, limit: usize) -> bool {
        let at = self.admitted.partition_point(|x| *x <= t);
        self.admitted.insert(at, t);
        let over = limit == 0 || self.admitted.windows(limit + 1).any(|w| w[limit] - w[0] < WINDOW_S);
        if over {
            self.admitted.remove(at);
        }
        !over
    }

    /// Keeps of `strokes`, a flash starting at `born`, what fits under `limit` a second. Without its first stroke the
    /// flash does not show at all (`false`; `strokes` is then empty).
    pub fn limit(&mut self, strokes: &mut Strokes, born: f64, limit: usize) -> bool {
        self.admitted.retain(|t| born - t < 2.0 * WINDOW_S);
        if !self.admit(born, limit) {
            strokes.strokes.clear();
            return false;
        }
        strokes.strokes.retain(|(t, _)| *t <= 0.0 || self.admit(born + *t, limit));
        true
    }
}

#[cfg(test)]
#[path = "bolt_tests.rs"]
#[allow(clippy::similar_names)]
mod tests;
