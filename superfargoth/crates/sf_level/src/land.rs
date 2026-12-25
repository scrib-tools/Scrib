//! A level's land and what its waters need (`land:` in the level file): hollows, courses, mounds and rocks over a flat
//! plain, as one function of place, [`Land::ground`]. The drawn ground, its collider and a water solve all read it, so
//! "one more lake" or "one more rock" is a line in the file. No word here is a kind of water: a lake is a hollow that
//! fills, a river a course that water runs down, an island a mound in either.

use glam::{DVec2, DVec3, Vec3};
use serde::{Deserialize, Serialize};

use crate::{Descent, Material, MeshData, Scatter, descent};

/// The ground falls away from a rock's rim by this share of its height, so the rim is buried on a slope too.
const RIM: f64 = 0.35; // tunables: const (maths: the shape of a half-buried stone)
/// How square a rock is: 2 = an ellipsoid.
const SQUARE: f64 = 2.8; // tunables: const (maths: as above)
/// Rings and sides of a rock's mesh.
const ROCK_RINGS: u32 = 6; // tunables: const (maths: a greybox stone)
const ROCK_SIDES: u32 = 18; // tunables: const (maths: as above)

/// More squares of drawn ground than this is a slip of the pen, not a land: its mesh would only fill the memory.
const MOST_CELLS: f64 = 16_777_216.0; // tunables: const (a limit of the format: 4096 by 4096)

/// The land of a level; heights are world Y, places world (x, z), all metres.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Land {
    /// Middle of the plain.
    #[serde(default)]
    pub at: DVec2,
    /// Its size; no ground beyond.
    pub size: DVec2,
    pub height: f64,
    /// Rolling hills: the plain is `height` plus these, before the shapes.
    #[serde(default)]
    pub waves: Vec<Wave>,
    /// Uneven ground: (how much up and down, how wide the bumps are).
    #[serde(default)]
    pub rough: Option<(f64, f64)>,
    /// Spacing of the drawn ground.
    pub cell: f64,
    #[serde(default)]
    pub material: Material,
    /// Applied in this order, each to the land so far.
    #[serde(default)]
    pub shapes: Vec<LandShape>,
    #[serde(default)]
    pub rock_material: Material,
    /// Terrain layer record name the plain (and any region without its own) draws with when the level's `land_draw` is
    /// `Terrain`; `None`: no layers.
    #[serde(default)]
    pub ground_layer: Option<String>,
    /// Terrain layer record name the rocks draw with; `None`: the ground's layer under them.
    #[serde(default)]
    pub rock_layer: Option<String>,
    #[serde(default)]
    pub rocks: Vec<Rock>,
    /// Trees over the land (see [`Scatter`]); none: bare.
    #[serde(default)]
    pub scatter: Option<Scatter>,
    /// The water the host runs over this land until it rests; none: dry.
    #[serde(default)]
    pub water: Option<LandWater>,
}

/// One set of parallel ridges and valleys.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wave {
    /// Height of a crest over the plain, and depth of a trough under it.
    pub up: f64,
    /// From crest to crest.
    pub length: f64,
    /// The way across the ridges, degrees from +x towards +z.
    pub toward: f64,
    /// Where in the wave world (0, 0) lies, degrees; 90 is a crest.
    #[serde(default)]
    pub phase: f64,
}

impl Wave {
    fn height(&self, p: DVec2) -> f64 {
        self.up * (std::f64::consts::TAU / self.length * p.dot(DVec2::from_angle(self.toward.to_radians())) + self.phase.to_radians()).sin()
    }
}

/// One change to the land. `bank` is the slope of the sides (0.5 = 1 m up per 2 m); the bottom is rounded into it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum LandShape {
    /// Dug down to `floor` around a place.
    Hollow {
        at: DVec2,
        radius: f64,
        floor: f64,
        bank: f64,
        /// Terrain layer record name for this shape's region when it sets the ground there; `None`: unchanged.
        #[serde(default)]
        layer: Option<String>,
    },
    /// Dug along a line.
    Course {
        points: Vec<CoursePoint>,
        bank: f64,
        /// Terrain layer record name for this shape's region when it sets the ground there; `None`: unchanged.
        #[serde(default)]
        layer: Option<String>,
    },
    /// Heaped up to `top` around a place.
    Mound {
        at: DVec2,
        radius: f64,
        top: f64,
        bank: f64,
        /// Terrain layer record name for this shape's region when it sets the ground there; `None`: unchanged.
        #[serde(default)]
        layer: Option<String>,
    },
}

/// Bed height and half width of a course at a place.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoursePoint {
    pub at: DVec2,
    pub bed: f64,
    pub half: f64,
    /// How the bed goes down from here to the next point.
    #[serde(default)]
    pub down: Descent,
}

/// A stone standing on the land.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rock {
    pub at: DVec2,
    /// How far it stands out of the land under its middle.
    pub up: f64,
    /// Half length and half width.
    pub half: DVec2,
    /// Degrees about +y.
    #[serde(default)]
    pub yaw: f64,
}

/// What a water solve needs beside the ground.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LandWater {
    /// Smallest cell of the solve; none: the host's own.
    #[serde(default)]
    pub cell: Option<f64>,
    pub springs: Vec<Spring>,
    pub drains: Vec<Drain>,
}

/// Water coming up in a circle, m³/s.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spring {
    pub at: DVec2,
    pub radius: f64,
    pub discharge: f64,
}

/// A circle water leaves by: held at `level`, or dropping away.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drain {
    pub at: DVec2,
    pub radius: f64,
    #[serde(default)]
    pub level: Option<f64>,
}

/// Height over the bottom at `d` from the middle of something `half` wide: a parabola that runs into the bank's slope.
fn rise(d: f64, half: f64, bank: f64) -> f64 {
    if d < half { bank * d * d / (2.0 * half) } else { bank * (d - 0.5 * half) }
}

/// Smooth noise in -1..1 with bumps one unit wide.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn noise(p: DVec2) -> f64 {
    let corner = |c: DVec2| {
        let mut h = (c.x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (c.y as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
        h = (h ^ (h >> 32)).wrapping_mul(0xD6E8_FEB8_6659_FD93);
        f64::from((h >> 32) as u32) / f64::from(u32::MAX) * 2.0 - 1.0
    };
    let low = p.floor();
    let t = p - low;
    let s = t * t * (3.0 - 2.0 * t);
    let along = |z: f64| {
        let a = corner(low + DVec2::new(0.0, z));
        a + (corner(low + DVec2::new(1.0, z)) - a) * s.x
    };
    let a = along(0.0);
    a + (along(1.0) - a) * s.y
}

impl LandShape {
    /// Terrain layer record name for this shape's region; `None`: the ground keeps its layer where this shape applies.
    #[must_use]
    pub fn layer(&self) -> Option<&str> {
        match self {
            Self::Hollow { layer, .. } | Self::Course { layer, .. } | Self::Mound { layer, .. } => layer.as_deref(),
        }
    }

    /// The land `h` at `p` after this change, and whether this shape set the ground there.
    fn apply(&self, h: f64, p: DVec2) -> (f64, bool) {
        match self {
            Self::Hollow { at, radius, floor, bank, .. } => {
                let next = floor + rise(p.distance(*at), *radius, *bank);
                (h.min(next), next < h)
            }
            Self::Mound { at, radius, top, bank, .. } => {
                let next = top - rise(p.distance(*at), *radius, *bank);
                (h.max(next), next > h)
            }
            Self::Course { points, bank, .. } => {
                let nearest = points
                    .windows(2)
                    .map(|w| {
                        let along = w[1].at - w[0].at;
                        let t = ((p - w[0].at).dot(along) / along.length_squared().max(1e-12)).clamp(0.0, 1.0);
                        (p.distance(w[0].at + along * t), w[0].down.bed(w[0].bed, w[1].bed, along.length(), t), w[0].half + (w[1].half - w[0].half) * t)
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                match nearest {
                    Some((d, bed, half)) => {
                        let next = bed + rise(d, half, *bank);
                        (h.min(next), next < h)
                    }
                    None => (h, false),
                }
            }
        }
    }

    fn problem(&self) -> Option<String> {
        let good = |v: &[f64], positive: &[f64]| v.iter().all(|v| v.is_finite()) && positive.iter().all(|v| v.is_finite() && *v > 0.0);
        let fine = match self {
            Self::Hollow { at, radius, floor: y, bank, .. } | Self::Mound { at, radius, top: y, bank, .. } => good(&[at.x, at.y, *y], &[*radius, *bank]),
            Self::Course { points, bank, .. } => points.len() >= 2 && points.iter().all(|c| good(&[c.at.x, c.at.y, c.bed], &[c.half, *bank])),
        };
        if !fine {
            return Some(format!("{self:?}: needs finite places, sizes > 0 and a course 2 points"));
        }
        if self.layer().is_some_and(|l| l.trim().is_empty()) {
            return Some(format!("{self:?}: empty layer name"));
        }
        if let Self::Course { points, .. } = self {
            return descent::problem(points).map(|p| format!("{self:?}: {p}"));
        }
        None
    }
}

impl Land {
    /// The corners of the plain (least, most).
    #[must_use]
    pub fn bounds(&self) -> (DVec2, DVec2) {
        (self.at - self.size * 0.5, self.at + self.size * 0.5)
    }

    /// The plain with its waves, before any shape.
    fn plain(&self, p: DVec2) -> f64 {
        self.height + self.waves.iter().map(|w| w.height(p)).sum::<f64>()
    }

    /// How far the waves can leave a flat triangle between samples `spacing` metres apart: their curvature over half the
    /// diagonal, at most crest to trough. 0 without waves; the shapes' and rocks' own share is not in it.
    #[must_use]
    pub fn sag(&self, spacing: f64) -> f64 {
        let bend = |w: &Wave| {
            let turn = std::f64::consts::TAU / w.length * spacing;
            w.up.abs() * (turn * turn / 4.0).min(2.0)
        };
        self.waves.iter().map(bend).sum()
    }

    /// The land without its rocks; goes on beyond the plain's edge.
    #[must_use]
    pub fn height(&self, p: DVec2) -> f64 {
        let h = self.shapes.iter().fold(self.plain(p), |h, s| s.apply(h, p).0);
        // Two sizes of bump, the second half as high and wide, turned so their grids never line up.
        self.rough.map_or(h, |(up, wide)| h + up * (noise(p / wide) + 0.5 * noise(DVec2::new(p.x * 0.8 - p.y * 0.6, p.x * 0.6 + p.y * 0.8) / (0.5 * wide))) / 1.5)
    }

    /// Every terrain layer record name the land names (the plain's, the rocks', the shapes'), in order, with repeats:
    /// what a terrain adapter checks against its layer table.
    pub fn layer_names(&self) -> impl Iterator<Item = &str> {
        self.ground_layer.iter().chain(&self.rock_layer).map(String::as_str).chain(self.shapes.iter().filter_map(LandShape::layer))
    }

    /// Terrain layer record name the ground at `p` draws with: the plain's [`Self::ground_layer`], a shape's own
    /// `layer` where that shape last set the ground, or [`Self::rock_layer`] on a rock; `None` beyond the plain or
    /// with no names.
    #[must_use]
    pub fn layer_name(&self, p: DVec2) -> Option<&str> {
        let (lo, hi) = self.bounds();
        if !(p.cmpge(lo).all() && p.cmple(hi).all()) {
            return None;
        }
        let mut h = self.plain(p);
        let mut layer = self.ground_layer.as_deref();
        for s in &self.shapes {
            let (next, changed) = s.apply(h, p);
            if changed
                && let Some(name) = s.layer()
            {
                layer = Some(name);
            }
            h = next;
        }
        let surface = self.height(p);
        let top = self.rocks.iter().filter_map(|r| r.top(self, p)).fold(surface, f64::max);
        if top > surface + 1e-9 {
            layer = self.rock_layer.as_deref().or(layer);
        }
        layer
    }

    /// What a foot or the water stands on, rocks and all; `None` beyond the plain.
    #[must_use]
    pub fn ground(&self, p: DVec2) -> Option<f64> {
        let (lo, hi) = self.bounds();
        (p.cmpge(lo).all() && p.cmple(hi).all()).then(|| {
            let land = self.height(p);
            self.rocks.iter().filter_map(|r| r.top(self, p)).fold(land, f64::max)
        })
    }

    /// The ground's mesh in world metres, without its rocks ([`Land::rock_mesh`]).
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn mesh(&self) -> MeshData {
        let (lo, _) = self.bounds();
        let count = (self.size / self.cell).ceil().max(DVec2::ONE).as_uvec2();
        let step = self.size / count.as_dvec2();
        let mut out = MeshData::default();
        for z in 0..=count.y {
            for x in 0..=count.x {
                let p = lo + DVec2::new(f64::from(x), f64::from(z)) * step;
                let slope = |d: DVec2| (self.height(p + d) - self.height(p - d)) / (2.0 * self.cell);
                let normal = DVec3::new(-slope(DVec2::X * self.cell), 1.0, -slope(DVec2::Y * self.cell)).normalize();
                out.positions.push(DVec3::new(p.x, self.height(p), p.y).as_vec3().to_array());
                out.normals.push(normal.as_vec3().to_array());
                out.uvs.push(p.as_vec2().to_array());
            }
        }
        let side = count.x + 1;
        for z in 0..count.y {
            for x in 0..count.x {
                let i = z * side + x;
                out.indices.extend([i, i + side, i + side + 1, i, i + side + 1, i + 1]);
            }
        }
        out
    }

    /// A rock's mesh in world metres, flat-shaded, the same surface as [`Land::ground`].
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn rock_mesh(&self, rock: &Rock) -> MeshData {
        let point = |ring: u32, side: u32| {
            // Rings closer together towards the steep rim; the last a hair inside it.
            let r = (f64::from(ring) / f64::from(ROCK_RINGS) * std::f64::consts::FRAC_PI_2).sin() * 0.999;
            let a = f64::from(side % ROCK_SIDES) / f64::from(ROCK_SIDES) * std::f64::consts::TAU;
            let p = rock.at + rock.turn(DVec2::from_angle(a) * r * rock.half);
            DVec3::new(p.x, rock.top(self, p).unwrap_or_else(|| self.height(p)), p.y).as_vec3()
        };
        let mut out = MeshData::default();
        let mut face = |a: Vec3, b: Vec3, c: Vec3| {
            let n = (b - a).cross(c - a).normalize_or(Vec3::Y);
            for p in [a, b, c] {
                out.indices.push(u32::try_from(out.positions.len()).unwrap_or(u32::MAX));
                out.positions.push(p.to_array());
                out.normals.push(n.to_array());
                out.uvs.push(if n.y.abs() > 0.5 { [p.x, p.z] } else { [p.x + p.z, p.y] });
            }
        };
        for side in 0..ROCK_SIDES {
            face(point(0, 0), point(1, side + 1), point(1, side));
            for ring in 1..ROCK_RINGS {
                let [a, b, c, d] = [point(ring, side), point(ring, side + 1), point(ring + 1, side + 1), point(ring + 1, side)];
                face(a, b, c);
                face(a, c, d);
            }
        }
        out
    }

    /// Everything wrong with it.
    pub(crate) fn problems(&self) -> Vec<String> {
        let positive = |v: f64| v.is_finite() && v > 0.0;
        let mut out: Vec<String> = self.shapes.iter().filter_map(LandShape::problem).collect();
        if !(self.at.is_finite() && positive(self.size.x) && positive(self.size.y) && self.height.is_finite() && positive(self.cell)) {
            out.push("needs a finite place and height, size and cell > 0".into());
        }
        let cells = (self.size / self.cell).ceil().max(DVec2::ONE);
        if cells.x * cells.y > MOST_CELLS {
            out.push(format!("size {} over cell {}: {MOST_CELLS} squares at most", self.size, self.cell));
        }
        if self.rough.is_some_and(|(up, wide)| !(up.is_finite() && positive(wide))) {
            out.push("rough needs a finite height and a width > 0".into());
        }
        out.extend(self.waves.iter().filter(|w| !(w.up.is_finite() && positive(w.length) && w.toward.is_finite() && w.phase.is_finite())).map(|w| format!("{w:?}: needs finite numbers and a length > 0")));
        out.extend(self.scatter.iter().flat_map(Scatter::problems));
        out.extend(self.rocks.iter().filter(|r| !(r.at.is_finite() && r.yaw.is_finite() && positive(r.up) && positive(r.half.x) && positive(r.half.y))).map(|r| format!("{r:?}: needs a finite place, sizes > 0")));
        for (name, layer) in [("ground_layer", &self.ground_layer), ("rock_layer", &self.rock_layer)] {
            if layer.as_deref().is_some_and(|l| l.trim().is_empty()) {
                out.push(format!("{name}: empty layer name"));
            }
        }
        if let Some(w) = &self.water {
            let (lo, hi) = self.bounds();
            let inside = |p: DVec2| p.cmpge(lo).all() && p.cmple(hi).all();
            if w.cell.is_some_and(|c| !positive(c)) {
                out.push("water: cell must be > 0".into());
            }
            if w.springs.is_empty() || w.drains.is_empty() {
                out.push("water: needs a spring and a drain".into());
            }
            out.extend(w.springs.iter().filter(|s| !(inside(s.at) && positive(s.radius) && positive(s.discharge))).map(|s| format!("water: {s:?}: must lie on the land, radius and discharge > 0")));
            out.extend(w.drains.iter().filter(|d| !(inside(d.at) && positive(d.radius) && d.level.is_none_or(f64::is_finite))).map(|d| format!("water: {d:?}: must lie on the land, radius > 0")));
        }
        out
    }
}

impl Rock {
    /// From the rock's own axes to the world's (x, z).
    fn turn(&self, p: DVec2) -> DVec2 {
        let (sin, cos) = self.yaw.to_radians().sin_cos();
        DVec2::new(p.x * cos + p.y * sin, p.y * cos - p.x * sin)
    }

    /// Its surface over `p`, `None` beside it.
    fn top(&self, land: &Land, p: DVec2) -> Option<f64> {
        let (sin, cos) = self.yaw.to_radians().sin_cos();
        let d = p - self.at;
        let own = DVec2::new(d.x * cos - d.y * sin, d.x * sin + d.y * cos) / self.half;
        let r = own.length();
        (r < 1.0).then(|| {
            // Uneven, and no two rocks alike: the bumps are the place's.
            let lump = 1.0 + 0.18 * noise(p / self.half.min_element() * 0.9) * (1.0 - r);
            land.height(self.at) + self.up * lump * ((1.0 + RIM) * (1.0 - r.powf(SQUARE)).powf(1.0 / SQUARE) - RIM)
        })
    }
}
