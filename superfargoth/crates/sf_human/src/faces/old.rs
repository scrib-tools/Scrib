//! The head of an older game: a mesh of any density, and its picture.

use std::collections::HashMap;

use glam::{Vec2, Vec3};

/// Red, green, blue, alpha as painted (sRGB), rows from the top.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Picture {
    /// Whether it has all its rows.
    pub(crate) fn whole(&self) -> bool {
        self.width > 0 && self.height > 0 && self.rgba.len() as u64 == u64::from(self.width) * u64::from(self.height) * 4
    }

    /// The texel at a place, linear; the picture repeats past its edges.
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, reason = "inside the picture by then")]
    pub(crate) fn linear(&self, uv: Vec2) -> [f32; 3] {
        let pixel = |t: f32, size: u32| ((t - t.floor()) * size as f32).min(size as f32 - 1.0) as usize;
        let i = (pixel(uv.y, self.height) * self.width as usize + pixel(uv.x, self.width)) * 4;
        [0, 1, 2].map(|c| to_linear(f32::from(self.rgba[i + c]) / 255.0))
    }
}

/// The sRGB curve (IEC 61966-2-1).
pub(super) fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// Y up, facing +Z, in any unit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OldHead {
    pub positions: Vec<[f32; 3]>,
    /// One for each position, or none.
    pub uvs: Vec<[f32; 2]>,
    pub triangles: Vec<[u32; 3]>,
    pub picture: Option<Picture>,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OldHeadError {
    #[error("the old head has no surface")]
    Empty,
    #[error("the old head's {0} do not fit together")]
    Broken(&'static str),
}

impl OldHead {
    /// # Errors
    /// A number names something that is not there, or there is no surface.
    pub fn check(&self) -> Result<(), OldHeadError> {
        let count = self.positions.len();
        if !self.positions.iter().flatten().chain(self.uvs.iter().flatten()).all(|n| n.is_finite()) {
            return Err(OldHeadError::Broken("numbers"));
        }
        if self.triangles.iter().flatten().any(|&i| i as usize >= count) {
            return Err(OldHeadError::Broken("triangles"));
        }
        if !self.uvs.is_empty() && self.uvs.len() != count {
            return Err(OldHeadError::Broken("picture places"));
        }
        if self.picture.as_ref().is_some_and(|p| !p.whole()) {
            return Err(OldHeadError::Broken("picture's rows"));
        }
        let area: f32 = self.triangles.iter().map(|t| cross(&t.map(|i| Vec3::from_array(self.positions[i as usize]))).length()).sum();
        if area > 0.0 && area.is_finite() { Ok(()) } else { Err(OldHeadError::Empty) }
    }
}

fn cross([a, b, c]: &[Vec3; 3]) -> Vec3 {
    (*b - *a).cross(*c - *a)
}

/// An old head ready to be asked: corners that stand in one place are one, normals point outwards.
pub(super) struct Solid {
    pub corners: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    /// Whether a corner stands at an open edge.
    pub open: Vec<bool>,
    pub triangles: Vec<[usize; 3]>,
    /// For each triangle, its places in the picture.
    uvs: Vec<[Vec2; 3]>,
    /// For each triangle, whether the edge across from each corner has no second triangle.
    borders: Vec<[bool; 3]>,
}

/// A place on the surface.
#[derive(Clone, Copy, Debug)]
pub(super) struct Hit {
    pub point: Vec3,
    pub normal: Vec3,
    pub triangle: usize,
    /// Shares of the triangle's corners.
    pub shares: Vec3,
}

impl Solid {
    pub fn new(old: &OldHead) -> Self {
        let mut places: HashMap<[u32; 3], usize> = HashMap::new();
        let mut corners = Vec::new();
        // Adding 0 makes one of the two zeros.
        let index: Vec<usize> = old
            .positions
            .iter()
            .map(|p| {
                *places.entry(p.map(|c| (c + 0.0).to_bits())).or_insert_with(|| {
                    corners.push(Vec3::from_array(*p));
                    corners.len() - 1
                })
            })
            .collect();
        let mut triangles = Vec::new();
        let mut uvs = Vec::new();
        for t in &old.triangles {
            let welded = t.map(|i| index[i as usize]);
            if cross(&welded.map(|i| corners[i])).length() > 0.0 {
                triangles.push(welded);
                uvs.push(t.map(|i| old.uvs.get(i as usize).map_or(Vec2::ZERO, |uv| Vec2::from_array(*uv))));
            }
        }
        // Some files wind the other way round: a head's surface looks away from its middle.
        #[expect(clippy::cast_precision_loss, reason = "a count of corners")]
        let middle = corners.iter().sum::<Vec3>() / corners.len().max(1) as f32;
        let volume: f32 = triangles.iter().map(|t| t.map(|i| corners[i] - middle)).map(|p| cross(&p).dot(p[0])).sum();
        if volume < 0.0 {
            for (t, uv) in triangles.iter_mut().zip(&mut uvs) {
                t.swap(1, 2);
                uv.swap(1, 2);
            }
        }
        let mut normals = vec![Vec3::ZERO; corners.len()];
        let mut edges: HashMap<(usize, usize), u32> = HashMap::new();
        for t in &triangles {
            let n = cross(&t.map(|i| corners[i]));
            for k in 0..3 {
                normals[t[k]] += n;
                *edges.entry(edge(t, k)).or_default() += 1;
            }
        }
        let normals = normals.into_iter().map(|n| n.normalize_or(Vec3::Y)).collect();
        let borders: Vec<[bool; 3]> = triangles.iter().map(|t| [0, 1, 2].map(|k| edges[&edge(t, k)] == 1)).collect();
        let mut open = vec![false; corners.len()];
        for (t, b) in triangles.iter().zip(&borders) {
            for k in 0..3 {
                if b[k] {
                    open[t[(k + 1) % 3]] = true;
                    open[t[(k + 2) % 3]] = true;
                }
            }
        }
        Self { corners, normals, open, triangles, uvs, borders }
    }

    pub fn nearest(&self, p: Vec3) -> Hit {
        let mut best = (f32::MAX, 0, Vec3::X);
        for (i, t) in self.triangles.iter().enumerate() {
            let shares = nearest_shares(p, t.map(|c| self.corners[c]));
            let far = self.blend(i, shares).distance_squared(p);
            if far < best.0 {
                best = (far, i, shares);
            }
        }
        self.hit(best.1, best.2)
    }

    pub fn hit(&self, triangle: usize, shares: Vec3) -> Hit {
        let [a, b, c] = self.triangles[triangle].map(|i| self.normals[i]);
        let normal = (a * shares.x + b * shares.y + c * shares.z).normalize_or(Vec3::Y);
        Hit { point: self.blend(triangle, shares), normal, triangle, shares }
    }

    fn blend(&self, triangle: usize, s: Vec3) -> Vec3 {
        let [a, b, c] = self.triangles[triangle].map(|i| self.corners[i]);
        a * s.x + b * s.y + c * s.z
    }

    /// Whether the surface ends there: what is nearest to a point past the neck.
    pub fn at_open_edge(&self, hit: &Hit) -> bool {
        // tunables: const (maths: rounding of a share that is exactly 0)
        const NONE: f32 = 1e-5;
        let shares = hit.shares.to_array();
        let at_corner = (0..3).any(|k| shares[k] > 1.0 - NONE && self.open[self.triangles[hit.triangle][k]]);
        at_corner || (0..3).any(|k| shares[k] < NONE && self.borders[hit.triangle][k])
    }

    pub fn uv(&self, hit: &Hit) -> Vec2 {
        let [a, b, c] = self.uvs[hit.triangle];
        a * hit.shares.x + b * hit.shares.y + c * hit.shares.z
    }

    /// Where a place of the picture is on the head: the first triangle painted with it.
    pub fn of_uv(&self, uv: Vec2) -> Option<Hit> {
        self.uvs.iter().enumerate().find_map(|(i, &[a, b, c])| {
            let whole = (b - a).perp_dot(c - a);
            let s = Vec3::new((b - uv).perp_dot(c - uv), (c - uv).perp_dot(a - uv), (a - uv).perp_dot(b - uv)) / whole;
            (whole != 0.0 && s.min_element() >= 0.0).then(|| self.hit(i, s))
        })
    }

    /// Lowest and highest corner.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        bounds(self.corners.iter().copied())
    }
}

pub(super) fn bounds(points: impl Iterator<Item = Vec3>) -> (Vec3, Vec3) {
    points.fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(p), h.max(p)))
}

/// The edge across from corner `k`.
fn edge(t: &[usize; 3], k: usize) -> (usize, usize) {
    let (a, b) = (t[(k + 1) % 3], t[(k + 2) % 3]);
    (a.min(b), a.max(b))
}

/// The nearest place of a triangle as shares of its corners (Ericson, "Real-Time Collision Detection", 5.1.5).
#[expect(clippy::many_single_char_names, reason = "the book's own letters")]
pub(super) fn nearest_shares(p: Vec3, [a, b, c]: [Vec3; 3]) -> Vec3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return Vec3::X;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return Vec3::Y;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return Vec3::new(1.0 - v, v, 0.0);
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return Vec3::Z;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return Vec3::new(1.0 - w, 0.0, w);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return Vec3::new(0.0, 1.0 - w, w);
    }
    let whole = va + vb + vc;
    Vec3::new(va, vb, vc) / whole
}
