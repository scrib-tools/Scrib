//! What one shape does to a list of points: an offset for each, or only for those that move.

use serde::{Deserialize, Serialize};

// tunables: const (format: the largest step a stored offset can take)
const FULL: f32 = i16::MAX as f32;

/// Offsets of points at weight 1, stored as 16-bit steps of the largest one: a body's shapes in memory are a quarter of what floats
/// take, and the error is at most half a step (1.5 micrometres for a shape that moves a point by 10 cm).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Deltas {
    /// Metres per step.
    step: f32,
    /// The points that move, ascending; `None`: `values` has one entry for each point from the first.
    points: Option<Vec<u32>>,
    values: Vec<[i16; 3]>,
}

impl Deltas {
    /// From one offset per point. Points that move by no more than `epsilon` metres along any axis are left out when that is smaller.
    #[must_use]
    pub fn whole(offsets: &[[f32; 3]], epsilon: f32) -> Self {
        let moving: Vec<(u32, [f32; 3])> = (0..).zip(offsets.iter().copied()).filter(|(_, d)| d.iter().any(|c| c.abs() > epsilon)).collect();
        // A named point costs 10 bytes, one in a full list 6.
        if moving.len() * 10 < offsets.len() * 6 {
            return Self::sparse(moving);
        }
        let step = step_of(offsets.iter());
        Self { step, points: None, values: offsets.iter().map(|d| steps(*d, step)).collect() }
    }

    /// From the points that move. In any order; a point named twice moves by the sum.
    #[must_use]
    pub fn sparse(offsets: impl IntoIterator<Item = (u32, [f32; 3])>) -> Self {
        let mut named: Vec<(u32, [f32; 3])> = offsets.into_iter().collect();
        named.sort_by_key(|(p, _)| *p);
        named.dedup_by(|next, kept| {
            let same = next.0 == kept.0;
            if same {
                (0..3).for_each(|c| kept.1[c] += next.1[c]);
            }
            same
        });
        let step = step_of(named.iter().map(|(_, d)| d));
        let values = named.iter().map(|(_, d)| steps(*d, step)).collect();
        Self { step, points: Some(named.into_iter().map(|(p, _)| p).collect()), values }
    }

    /// How many offsets are stored.
    #[must_use]
    pub fn len(&self) -> usize {
        self.values.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// The stored points with their offsets in metres, ascending.
    pub fn iter(&self) -> impl Iterator<Item = (usize, [f32; 3])> + '_ {
        self.values.iter().enumerate().map(|(i, v)| (self.points.as_ref().map_or(i, |p| p[i] as usize), v.map(|c| f32::from(c) * self.step)))
    }

    /// Adds `weight` times the offsets. Points past the end of `to` are left out.
    pub fn add_to(&self, to: &mut [[f32; 3]], weight: f32) {
        let scale = self.step * weight;
        let add = |p: &mut [f32; 3], v: &[i16; 3]| (0..3).for_each(|c| p[c] += f32::from(v[c]) * scale);
        match &self.points {
            None => to.iter_mut().zip(&self.values).for_each(|(p, v)| add(p, v)),
            Some(points) => {
                for (&i, v) in points.iter().zip(&self.values) {
                    if let Some(p) = to.get_mut(i as usize) {
                        add(p, v);
                    }
                }
            }
        }
    }

    /// Whether it can belong to a list of `count` points (a file may say anything).
    pub(crate) fn fits(&self, count: usize) -> bool {
        self.step.is_finite()
            && match &self.points {
                None => self.values.is_empty() || self.values.len() == count,
                Some(p) => p.len() == self.values.len() && p.windows(2).all(|w| w[0] < w[1]) && p.last().is_none_or(|&l| (l as usize) < count),
            }
    }
}

fn step_of<'a>(offsets: impl Iterator<Item = &'a [f32; 3]>) -> f32 {
    offsets.flatten().fold(0.0_f32, |m, c| m.max(c.abs())) / FULL
}

#[expect(clippy::cast_possible_truncation, reason = "`as` clamps, and no offset is larger than the step times FULL")]
fn steps(offset: [f32; 3], step: f32) -> [i16; 3] {
    if step > 0.0 { offset.map(|c| (c / step).round() as i16) } else { [0; 3] }
}
