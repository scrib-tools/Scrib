//! Reads the measures of a [`Book`] off a body.

use std::collections::BTreeMap;

use glam::{Vec2, Vec3};

use super::book::{Axis, Book, Pick, Point, Reading};
use crate::HumanModel;

/// The measures of a book, looked up once for a model.
#[derive(Clone, Debug)]
pub struct Ruler {
    measures: Vec<(String, Vec<Tape>)>,
    left_out: Vec<String>,
}

/// A point, found in the model.
#[derive(Clone, Debug)]
pub(crate) enum Spot {
    Joint(usize),
    Skin(Vec<(usize, f32)>),
    Between(usize, usize, f32),
}

/// A [`Reading`] with its names found.
#[derive(Clone, Debug)]
enum Tape {
    Path(Vec<Spot>, Option<Vec3>),
    Extent(Vec3),
    Girth {
        from: Spot,
        to: Spot,
        between: (f32, f32),
        pick: Pick,
        triangles: Vec<[usize; 3]>,
    },
    Volume(Vec<[usize; 3]>, f32),
}

// tunables: const (maths: how finely the widest and narrowest place is looked for)
const CUTS: u8 = 12;

impl Ruler {
    #[must_use]
    pub fn new(model: &HumanModel, book: &Book) -> Self {
        let mut out = Self {
            measures: Vec::new(),
            left_out: Vec::new(),
        };
        for (name, measure) in &book.measures {
            match measure
                .of
                .iter()
                .map(|r| tape(model, &book.points, r))
                .collect::<Result<Vec<_>, _>>()
            {
                Ok(tapes) if !tapes.is_empty() => out.measures.push((name.clone(), tapes)),
                Ok(_) => out
                    .left_out
                    .push(format!("measure {name}: it reads nothing")),
                Err(why) => out.left_out.push(format!("measure {name}: {why}")),
            }
        }
        out
    }

    /// The measures it can read, in the order of [`Self::read`].
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.measures.iter().map(|(n, _)| n.as_str())
    }

    /// Measures whose points the model does not have, with the reason.
    #[must_use]
    pub fn left_out(&self) -> &[String] {
        &self.left_out
    }

    /// Every measure of a body, given its vertices and joints ([`EvaluatedHuman`](crate::EvaluatedHuman)).
    #[must_use]
    pub fn read(&self, vertices: &[[f32; 3]], joints: &[[f32; 3]]) -> Vec<f32> {
        let mean = |tapes: &[Tape]| {
            let (sum, count) = tapes.iter().fold((0.0, 0.0), |(s, n), t| {
                (s + t.read(vertices, joints), n + 1.0)
            });
            sum / count
        };
        self.measures.iter().map(|(_, tapes)| mean(tapes)).collect()
    }
}

fn axis(axis: Axis) -> Vec3 {
    match axis {
        Axis::Left => Vec3::X,
        Axis::Up => Vec3::Y,
        Axis::Forward => Vec3::Z,
    }
}

fn tape(
    model: &HumanModel,
    points: &BTreeMap<String, Point>,
    reading: &Reading,
) -> Result<Tape, String> {
    let spot = |name: &String| spot(model, points, name);
    match reading {
        Reading::Path { through, along } if through.len() > 1 => Ok(Tape::Path(
            through.iter().map(spot).collect::<Result<_, _>>()?,
            along.map(axis),
        )),
        Reading::Path { .. } => Err("a path needs two points".to_owned()),
        Reading::Extent(a) => Ok(Tape::Extent(axis(*a))),
        Reading::Girth {
            from,
            to,
            between,
            pick,
            joints,
        } => {
            let on = joints
                .iter()
                .map(|j| joint(model, j))
                .collect::<Result<Vec<_>, _>>()?;
            let held: Vec<bool> = model
                .skin
                .iter()
                .map(|s| on.contains(&main_joint(s)))
                .collect();
            let triangles: Vec<_> = model
                .surfaces
                .iter()
                .flat_map(|s| triangles(model, &s.triangles))
                .filter(|t| t.iter().all(|&v| held[v]))
                .collect();
            if triangles.is_empty() {
                return Err(format!("no skin hangs on {}", joints.join(", ")));
            }
            Ok(Tape::Girth {
                from: spot(from)?,
                to: spot(to)?,
                between: *between,
                pick: *pick,
                triangles,
            })
        }
        Reading::Volume { surface, density } => {
            let s = model
                .surfaces
                .iter()
                .find(|s| s.name == *surface)
                .ok_or_else(|| format!("the model has no surface {surface:?}"))?;
            Ok(Tape::Volume(
                triangles(model, &s.triangles).collect(),
                *density,
            ))
        }
    }
}

fn triangles<'a>(
    model: &'a HumanModel,
    corners: &'a [[u32; 3]],
) -> impl Iterator<Item = [usize; 3]> + 'a {
    corners
        .iter()
        .map(|t| t.map(|c| model.corners[c as usize].vertex as usize))
}

fn main_joint(skin: &sf_model::SkinVertex) -> usize {
    let strongest = (0..4)
        .max_by(|&a, &b| skin.weights[a].total_cmp(&skin.weights[b]))
        .unwrap_or(0);
    usize::from(skin.joints[strongest])
}

fn joint(model: &HumanModel, name: &str) -> Result<usize, String> {
    model
        .joint(name)
        .map(usize::from)
        .ok_or_else(|| format!("the model has no joint {name:?}"))
}

pub(crate) fn spot(model: &HumanModel, points: &BTreeMap<String, Point>, name: &str) -> Result<Spot, String> {
    match points.get(name) {
        None => joint(model, name)
            .map(Spot::Joint)
            .map_err(|_| format!("neither a point nor a joint is called {name:?}")),
        Some(Point::Between { from, to, at }) => {
            Ok(Spot::Between(joint(model, from)?, joint(model, to)?, *at))
        }
        Some(Point::On { group, at }) => {
            let vertices = model.group(group);
            let one = |&(place, weight): &(u32, f32)| {
                vertices.get(place as usize).map(|&v| (v as usize, weight))
            };
            let found: Option<Vec<_>> = at.iter().map(one).collect();
            found.map(Spot::Skin).ok_or_else(|| {
                format!(
                    "group {group:?} of the model has {} vertices, point {name:?} wants more",
                    vertices.len()
                )
            })
        }
    }
}

impl Spot {
    pub(crate) fn at(&self, vertices: &[[f32; 3]], joints: &[[f32; 3]]) -> Vec3 {
        let joint = |i: usize| Vec3::from_array(joints[i]);
        match self {
            Self::Joint(i) => joint(*i),
            Self::Skin(parts) => parts
                .iter()
                .map(|&(v, w)| Vec3::from_array(vertices[v]) * w)
                .sum(),
            Self::Between(a, b, t) => joint(*a).lerp(joint(*b), *t),
        }
    }
}

impl Tape {
    fn read(&self, vertices: &[[f32; 3]], joints: &[[f32; 3]]) -> f32 {
        let vertex = |i: usize| Vec3::from_array(vertices[i]);
        match self {
            Self::Path(spots, along) => {
                let at: Vec<Vec3> = spots.iter().map(|s| s.at(vertices, joints)).collect();
                match along {
                    Some(axis) => (at[at.len() - 1] - at[0]).dot(*axis),
                    None => at.windows(2).map(|p| p[0].distance(p[1])).sum(),
                }
            }
            Self::Extent(axis) => {
                let along = vertices.iter().map(|v| Vec3::from_array(*v).dot(*axis));
                let (low, high) =
                    along.fold((f32::MAX, f32::MIN), |(l, h), a| (l.min(a), h.max(a)));
                high - low
            }
            Self::Girth {
                from,
                to,
                between,
                pick,
                triangles,
            } => {
                let (from, to) = (from.at(vertices, joints), to.at(vertices, joints));
                let normal = (to - from).normalize_or(Vec3::Y);
                let heights: Vec<[f32; 3]> = triangles
                    .iter()
                    .map(|t| t.map(|v| (vertex(v) - from).dot(normal)))
                    .collect();
                let girths = (0..=CUTS).map(|c| {
                    let share =
                        between.0 + (between.1 - between.0) * f32::from(c) / f32::from(CUTS);
                    let cut = share * from.distance(to);
                    round(triangles, &heights, cut, normal, vertex)
                });
                // A cut that meets no skin of the part says nothing.
                let girths = girths.filter(|g| *g > 0.0);
                match pick {
                    Pick::Widest => girths.reduce(f32::max),
                    Pick::Narrowest => girths.reduce(f32::min),
                }
                .unwrap_or(0.0)
            }
            Self::Volume(triangles, density) => {
                let six: f32 = triangles
                    .iter()
                    .map(|t| t.map(vertex))
                    .map(|[a, b, c]| a.cross(b).dot(c))
                    .sum();
                six / 6.0 * density
            }
        }
    }
}

/// The length of a tight tape round where a plane cuts the triangles.
fn round(
    triangles: &[[usize; 3]],
    heights: &[[f32; 3]],
    cut: f32,
    normal: Vec3,
    vertex: impl Fn(usize) -> Vec3,
) -> f32 {
    let (u, v) = normal.any_orthonormal_pair();
    let mut points = Vec::new();
    for (triangle, height) in triangles.iter().zip(heights) {
        for (a, b) in [(0, 1), (1, 2), (2, 0)] {
            let (ha, hb) = (height[a] - cut, height[b] - cut);
            if (ha < 0.0) != (hb < 0.0) {
                let p = vertex(triangle[a]).lerp(vertex(triangle[b]), ha / (ha - hb));
                points.push(Vec2::new(p.dot(u), p.dot(v)));
            }
        }
    }
    hull_length(points)
}

/// Andrew's monotone chain, its length only.
fn hull_length(mut points: Vec<Vec2>) -> f32 {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let half = |points: &mut dyn Iterator<Item = Vec2>| {
        let mut chain: Vec<Vec2> = Vec::new();
        for p in points {
            while let [.., a, b] = chain[..]
                && (b - a).perp_dot(p - b) <= 0.0
            {
                chain.pop();
            }
            chain.push(p);
        }
        chain.windows(2).map(|s| s[0].distance(s[1])).sum::<f32>()
    };
    half(&mut points.iter().copied()) + half(&mut points.iter().rev().copied())
}
