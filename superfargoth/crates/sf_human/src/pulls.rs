//! Features no human has, pulled out of the human's own skin (`docs/specs/human-peoples.md`): pointed ears, a heavy brow. A text record
//! names a place, a direction and a reach; it becomes a shape of the model like any other.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use glam::Vec3;
use serde::{Deserialize, Deserializer, Serialize};

use crate::{Deltas, HumanModel, ModelError, Shape, ShapeKind};

/// `sf.human.pull`; its id is the name of the shape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pull {
    /// Groups whose vertices may move; the first that the model has counts.
    pub within: Vec<String>,
    /// They add up.
    pub handles: Vec<Handle>,
    /// Written for the person's left (+X), done on the right as in a mirror.
    #[serde(default = "yes")]
    pub both_sides: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Handle {
    /// Groups it takes hold in, all that the model has; none of them: anywhere it may move.
    #[serde(default)]
    pub on: Vec<String>,
    /// It takes hold of the vertex farthest in this direction (left, up, forward).
    #[serde(deserialize_with = "direction")]
    pub pick: [f32; 3],
    /// Where that vertex goes at weight 1, in metres.
    #[serde(deserialize_with = "offset")]
    pub by: [f32; 3],
    /// How far along the skin the rest follows, less and less, in metres.
    #[serde(deserialize_with = "reach")]
    pub reach: f32,
}

fn yes() -> bool {
    true
}

fn offset<'de, D: Deserializer<'de>>(d: D) -> Result<[f32; 3], D::Error> {
    let v = <[f32; 3]>::deserialize(d)?;
    if v.iter().all(|c| c.is_finite()) { Ok(v) } else { Err(serde::de::Error::custom("three finite numbers")) }
}

fn direction<'de, D: Deserializer<'de>>(d: D) -> Result<[f32; 3], D::Error> {
    let v = offset(d)?;
    if Vec3::from_array(v).try_normalize().is_some() { Ok(v) } else { Err(serde::de::Error::custom("a direction is not 0")) }
}

fn reach<'de, D: Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    let r = f32::deserialize(d)?;
    if r.is_finite() && r > 0.0 { Ok(r) } else { Err(serde::de::Error::custom("a reach is more than 0")) }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PullError {
    #[error("pull {pull:?}: the model has none of the groups {groups:?}")]
    Nowhere { pull: String, groups: Vec<String> },
    #[error("pull {0:?}: the model has a shape of that name of its own")]
    Taken(String),
    #[error("pull {pull:?}: {why}")]
    Model { pull: String, why: ModelError },
}

impl HumanModel {
    /// Gives the model a shape for each pull it has the groups for; the others with the reason. Of a model that passed [`Self::check`].
    pub fn add_pulls(&mut self, pulls: &BTreeMap<String, Pull>) -> Vec<PullError> {
        if pulls.is_empty() {
            return Vec::new();
        }
        let skin = Skin::new(self);
        let mut left_out = Vec::new();
        for (name, pull) in pulls {
            let shape = if self.shape(name).is_some() { Err(PullError::Taken(name.clone())) } else { shape(self, &skin, name, pull) };
            let done = shape.and_then(|s| self.add_shape(s).map_err(|why| PullError::Model { pull: name.clone(), why }));
            left_out.extend(done.err());
        }
        left_out
    }
}

fn shape(model: &HumanModel, skin: &Skin, name: &str, pull: &Pull) -> Result<Shape, PullError> {
    let nowhere = || PullError::Nowhere { pull: name.to_owned(), groups: pull.within.clone() };
    let within = pull.within.iter().map(|g| model.group(g)).find(|g| !g.is_empty()).ok_or_else(nowhere)?;
    let mut free = vec![false; model.positions.len()];
    for &v in within {
        free[v as usize] = true;
    }
    let mut moved = Vec::new();
    for handle in &pull.handles {
        let on: Vec<u32> = handle.on.iter().flat_map(|g| model.group(g)).copied().filter(|&v| free[v as usize]).collect();
        let hold = if on.is_empty() { within } else { &on[..] };
        for side in if pull.both_sides { &[1.0, -1.0][..] } else { &[1.0] } {
            let turned = |v: [f32; 3]| Vec3::new(v[0] * side, v[1], v[2]);
            let (along, by) = (turned(handle.pick), turned(handle.by));
            let far = |v: u32| along.dot(skin.positions[v as usize]);
            let on_side = |v: &u32| !pull.both_sides || skin.positions[*v as usize].x * side >= 0.0;
            // A body that has nothing on this side has nothing to pull there.
            let Some(grip) = hold.iter().copied().filter(on_side).max_by(|&a, &b| far(a).total_cmp(&far(b))) else { continue };
            for (v, distance) in skin.around(grip, handle.reach) {
                if free[v as usize] {
                    moved.push((v, (by * smooth(1.0 - distance / handle.reach)).to_array()));
                }
            }
        }
    }
    Ok(Shape { name: name.to_owned(), kind: ShapeKind::Extra, vertices: Deltas::sparse(moved), joints: Deltas::default() })
}

/// 0 at 0 and 1 at 1, level at both ends.
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The surface to walk over.
struct Skin {
    positions: Vec<Vec3>,
    /// For each vertex the other two of each triangle it is in.
    fans: Vec<Vec<[u32; 2]>>,
}

impl Skin {
    #[expect(clippy::cast_possible_truncation, reason = "a corner names its vertex with 32 bits")]
    fn new(model: &HumanModel) -> Self {
        let mut fans = vec![Vec::new(); model.positions.len()];
        for triangle in model.surfaces.iter().flat_map(|s| &s.triangles) {
            let [a, b, c] = model.vertices_of(*triangle);
            for (v, other) in [(a, [b, c]), (b, [c, a]), (c, [a, b])] {
                fans[v].push(other.map(|o| o as u32));
            }
        }
        Self { positions: model.positions.iter().map(|p| Vec3::from_array(*p)).collect(), fans }
    }

    /// The vertices nearer than `reach` to `from` along the skin, with their distance: outward from the nearest, across each triangle
    /// with two known corners and along edges.
    fn around(&self, from: u32, reach: f32) -> BTreeMap<u32, f32> {
        let mut found = BTreeMap::from([(from, 0.0_f32)]);
        let mut next = BinaryHeap::from([Reverse((Ordered(0.0), from))]);
        while let Some(Reverse((Ordered(distance), v))) = next.pop() {
            if found[&v] < distance {
                continue;
            }
            for &[a, b] in &self.fans[v as usize] {
                for (to, side) in [(a, b), (b, a)] {
                    let mut there = distance + self.positions[v as usize].distance(self.positions[to as usize]);
                    if let Some(&known) = found.get(&side) {
                        there = there.min(self.across([v, side], [distance, known], to));
                    }
                    if there < reach && found.get(&to).is_none_or(|&old| there < old) {
                        found.insert(to, there);
                        next.push(Reverse((Ordered(there), to)));
                    }
                }
            }
        }
        found
    }

    /// How far `to` is through the triangle, given how far its other two corners are: the start is laid into the triangle's plane, on the
    /// far side of the edge between those two. Infinite when the straight way leaves that edge.
    fn across(&self, edge: [u32; 2], known: [f32; 2], to: u32) -> f32 {
        let [a, b, c] = [edge[0], edge[1], to].map(|v| self.positions[v as usize]);
        let length = a.distance(b);
        let Some(along) = (b - a).try_normalize() else { return f32::INFINITY };
        let start_x = (known[0] * known[0] - known[1] * known[1] + length * length) / (2.0 * length);
        let depth = known[0] * known[0] - start_x * start_x;
        if depth < 0.0 {
            return f32::INFINITY;
        }
        let depth = depth.sqrt();
        let x = (c - a).dot(along);
        let height = (c - a - along * x).length();
        // Where the straight way crosses the edge.
        let crossing = if depth + height > 0.0 { start_x + (x - start_x) * depth / (depth + height) } else { return f32::INFINITY };
        if (0.0..=length).contains(&crossing) { (x - start_x).hypot(depth + height) } else { f32::INFINITY }
    }
}

/// A distance in a queue.
#[derive(Clone, Copy, PartialEq)]
struct Ordered(f32);

impl Eq for Ordered {}

impl PartialOrd for Ordered {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Ordered {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}
