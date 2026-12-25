//! Water in any shape at any height, and dry rooms under water (`water-volumes.md` V1): the inside of a closed mesh, at
//! any tilt, that may move. Our own maths; the idea (a closed mesh, or a sheet closed by a depth; dry wins; the highest
//! surface wins) is from `StormAtronach/MWSE-water-volumes`, no code of it.
//!
//! A [`Volume`] keeps its points turned into the world's axes, so that every question is one vertical line through the
//! mesh. Seen from above each triangle is tested by the even-odd rule with every edge worked out from its two points in
//! one fixed order: a line through a shared edge counts exactly one of the triangles there, so the crossings of a closed
//! mesh are always even and a point is inside when an odd number lies above it.

use std::collections::HashMap;
use std::sync::Arc;

use glam::{DVec2, DVec3, Quat, Vec3};
use sf_coords::WorldPos;
use sf_records::RecordId;
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::query::{Aabb2, Bvh, DrySpaces};

/// `water.volume.reach`: how far over a volume's surface a point still gets it.
pub const VOLUME_REACH_M: Def<f32> = def!("water.volume.reach" = 2.0_f32)
    .range(0.0, 10.0)
    .unit(Unit::Meters)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Water volumes: metres above a raised pool or channel at which a body still finds its surface below it")
    .source(Source::Guess);

/// `water.volume.enabled`: whether there are any.
// cost: none (nothing runs or is drawn without a level or a mod that names a volume)
pub const VOLUMES: Def<bool> = def!(bool "water.volume.enabled" = true)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Water volumes: raised pools, chutes and dry rooms under water that the content names; off = as if it named none")
    .source(Source::Guess);

/// Points closer than this are one point.
const WELD_M: f32 = 1e-3; // tunables: const (maths: what a mesh file's rounding leaves between equal corners)
/// A point this little under a floor stands on it.
const FLOOR_SLACK_M: f32 = 0.03; // tunables: const (maths: a resting body's own tolerance)

/// A side whose normal rises less than this is a wall, not a surface.
const UPRIGHT: f32 = 0.05; // tunables: const (maths: 87 degrees)

/// Why a mesh is no volume.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VolumeError {
    /// No triangle with an area.
    Empty,
    /// A triangle names a point the mesh does not have.
    MissingPoint(u32),
    /// A point that is not a number.
    NotFinite,
    /// The mesh does not close: so many edges have an open side.
    Open { edges: usize },
    /// A sheet without a rim (it is closed already) or without a depth above 0.
    NoSheet,
}

impl std::fmt::Display for VolumeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => write!(f, "the mesh has no triangle"),
            Self::MissingPoint(i) => write!(f, "a triangle names point {i}, which the mesh does not have"),
            Self::NotFinite => write!(f, "a point of the mesh is not a number"),
            Self::Open { edges } => write!(f, "the mesh is not closed: {edges} open edges (close it, or give a depth)"),
            Self::NoSheet => write!(f, "a depth closes an open sheet; this mesh is closed already, or its depth is not above 0"),
        }
    }
}

impl std::error::Error for VolumeError {}

/// A closed mesh about its own origin, metres.
#[derive(Clone, Debug, PartialEq)]
pub struct VolumeShape {
    points: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
}

impl VolumeShape {
    /// The inside of a closed mesh. Which way its triangles turn does not matter.
    pub fn closed(points: &[Vec3], triangles: &[[u32; 3]]) -> Result<Self, VolumeError> {
        let shape = Self::welded(points, triangles)?;
        match shape.rim().len() {
            0 => Ok(shape),
            edges => Err(VolumeError::Open { edges }),
        }
    }

    /// The water under an open sheet (it may slope), `depth` metres down.
    pub fn sheet(points: &[Vec3], triangles: &[[u32; 3]], depth: f32) -> Result<Self, VolumeError> {
        let mut shape = Self::welded(points, triangles)?;
        let rim = shape.rim();
        if rim.is_empty() || !depth.is_finite() || depth <= 0.0 {
            return Err(VolumeError::NoSheet);
        }
        let below = u32::try_from(shape.points.len()).expect("point count");
        shape.points.extend_from_within(..);
        shape.points[below as usize..].iter_mut().for_each(|p| p.y -= depth);
        let bottom: Vec<_> = shape.triangles.iter().map(|t| [t[0] + below, t[2] + below, t[1] + below]).collect();
        shape.triangles.extend(bottom);
        shape.triangles.extend(rim.into_iter().flat_map(|(a, b)| [[a, b, b + below], [a, b + below, a + below]]));
        Ok(shape)
    }

    /// A box from `-half` to `half`.
    #[must_use]
    pub fn cuboid(half: Vec3) -> Self {
        let points = (0..8u8).map(|i| half * Vec3::new(sign(i & 1), sign(i & 2), sign(i & 4))).collect();
        // Corner bits: 1 = +X, 2 = +Y, 4 = +Z.
        let sides = [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]];
        Self { points, triangles: sides.iter().flat_map(|s| [[s[0], s[1], s[2]], [s[0], s[2], s[3]]]).collect() }
    }

    #[must_use]
    pub fn points(&self) -> &[Vec3] {
        &self.points
    }

    #[must_use]
    pub fn triangles(&self) -> &[[u32; 3]] {
        &self.triangles
    }

    fn welded(points: &[Vec3], triangles: &[[u32; 3]]) -> Result<Self, VolumeError> {
        let mut kept: Vec<Vec3> = Vec::new();
        let mut cells: HashMap<[i64; 3], u32> = HashMap::new();
        let mut index = Vec::with_capacity(points.len());
        for p in points {
            if !p.is_finite() {
                return Err(VolumeError::NotFinite);
            }
            #[allow(clippy::cast_possible_truncation)]
            let cell = (p.as_dvec3() / f64::from(WELD_M)).floor().to_array().map(|v| v as i64);
            // Equal corners can fall on both sides of a cell's edge.
            let near = (0..27).find_map(|n| {
                let c = [cell[0] + n % 3 - 1, cell[1] + n / 3 % 3 - 1, cell[2] + n / 9 - 1];
                cells.get(&c).copied().filter(|i| kept[*i as usize].distance(*p) <= WELD_M)
            });
            index.push(near.unwrap_or_else(|| {
                let i = u32::try_from(kept.len()).expect("point count");
                kept.push(*p);
                cells.insert(cell, i);
                i
            }));
        }
        let mut out = Vec::with_capacity(triangles.len());
        for t in triangles {
            let mut w = [0; 3];
            for (w, i) in w.iter_mut().zip(t) {
                *w = *index.get(*i as usize).ok_or(VolumeError::MissingPoint(*i))?;
            }
            // What the weld drew together to a line has its two long edges on each other: nothing opens without it.
            if w[0] != w[1] && w[1] != w[2] && w[2] != w[0] {
                out.push(w);
            }
        }
        if out.is_empty() {
            return Err(VolumeError::Empty);
        }
        Ok(Self { points: kept, triangles: out })
    }

    /// The edges with an open side: used an odd number of times.
    fn rim(&self) -> Vec<(u32, u32)> {
        let mut uses: HashMap<(u32, u32), usize> = HashMap::new();
        for t in &self.triangles {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                *uses.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        let mut open: Vec<_> = uses.into_iter().filter(|(_, n)| n % 2 == 1).map(|(e, _)| e).collect();
        open.sort_unstable();
        open
    }
}

fn sign(bit: u8) -> f32 {
    if bit == 0 { -1.0 } else { 1.0 }
}

/// Where a volume is: it follows the thing it belongs to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub translation: DVec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Placement {
    #[must_use]
    pub fn at(translation: DVec3) -> Self {
        Self { translation, rotation: Quat::IDENTITY, scale: Vec3::ONE }
    }
}

/// The water of a volume over and under one place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Column {
    /// World Y.
    pub surface: f64,
    /// World Y.
    pub floor: f64,
    /// Of the surface, +Y up.
    pub normal: Vec3,
}

/// A closed shape at a place in the world.
#[derive(Clone, Debug)]
pub struct Volume {
    shape: Arc<VolumeShape>,
    placement: Placement,
    /// The shape's points in the world's axes, about `placement.translation`.
    turned: Vec<Vec3>,
    min: Vec3,
    max: Vec3,
}

impl Volume {
    #[must_use]
    pub fn new(shape: Arc<VolumeShape>, placement: Placement) -> Self {
        let mut volume = Self { shape, placement, turned: Vec::new(), min: Vec3::ZERO, max: Vec3::ZERO };
        volume.turn();
        volume
    }

    #[must_use]
    pub fn placement(&self) -> &Placement {
        &self.placement
    }

    pub fn place(&mut self, placement: Placement) {
        let turned = placement.rotation != self.placement.rotation || placement.scale != self.placement.scale;
        self.placement = placement;
        if turned {
            self.turn();
        }
    }

    fn turn(&mut self) {
        let Placement { rotation, scale, .. } = self.placement;
        self.turned.clear();
        self.turned.extend(self.shape.points.iter().map(|p| rotation * (*p * scale)));
        self.min = self.turned.iter().copied().reduce(Vec3::min).unwrap_or_default();
        self.max = self.turned.iter().copied().reduce(Vec3::max).unwrap_or_default();
    }

    pub(crate) fn bounds(&self) -> Aabb2 {
        let at = |p: Vec3| DVec2::new(self.placement.translation.x + f64::from(p.x), self.placement.translation.z + f64::from(p.z));
        Aabb2 { min: at(self.min), max: at(self.max) }
    }

    /// Whether `at` is in the shape.
    #[must_use]
    pub fn holds(&self, at: DVec3) -> bool {
        self.column(at, 0.0).is_some()
    }

    /// The water `at` is in, or lies at most `reach` metres above; `None` beside it, under its floor or further up. Under a
    /// ceiling the ceiling is the surface.
    #[must_use]
    pub fn column(&self, at: DVec3, reach: f32) -> Option<Column> {
        let p = (at - self.placement.translation).as_vec3();
        let outside = p.x < self.min.x || p.x > self.max.x || p.z < self.min.z || p.z > self.max.z;
        if outside || p.y < self.min.y - FLOOR_SLACK_M || p.y > self.max.y + reach {
            return None;
        }
        // The two crossings next above and next below, the nearest first.
        let mut above = [(f32::INFINITY, Vec3::Y); 2];
        let mut below = [(f32::NEG_INFINITY, Vec3::Y); 2];
        let mut count = 0usize;
        for t in &self.shape.triangles {
            let Some((y, normal)) = self.crossing(t, p) else { continue };
            if y > p.y {
                count += 1;
                if y < above[0].0 {
                    above = [(y, normal), above[0]];
                } else if y < above[1].0 {
                    above[1] = (y, normal);
                }
            } else if y > below[0].0 {
                below = [(y, normal), below[0]];
            } else if y > below[1].0 {
                below[1] = (y, normal);
            }
        }
        let (surface, floor) = if count % 2 == 1 {
            (above[0], below[0].0)
        } else if above[0].0 - p.y <= FLOOR_SLACK_M {
            (above[1], above[0].0)
        } else if p.y - below[0].0 <= reach {
            (below[0], below[1].0)
        } else {
            return None;
        };
        let up = |y: f32| self.placement.translation.y + f64::from(y);
        // Rounding on a wall seen edge-on can leave one side of the pair out: no water rather than a wrong one.
        (surface.0.is_finite() && floor.is_finite()).then(|| Column { surface: up(surface.0), floor: up(floor), normal: surface.1 })
    }

    /// The triangles water is seen by from above, in the world's axes about [`Placement::translation`]: air over them, water under.
    #[must_use]
    pub fn top(&self) -> Vec<[Vec3; 3]> {
        let corners = self.shape.triangles.iter().map(|t| t.map(|i| self.turned[i as usize]));
        let steep = |t: &[Vec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero().y.abs() < UPRIGHT;
        corners
            .filter(|t| !steep(t))
            .filter(|t| {
                let middle = self.placement.translation + ((t[0] + t[1] + t[2]) / 3.0).as_dvec3();
                let off = DVec3::Y * f64::from(FLOOR_SLACK_M);
                !self.holds(middle + off) && self.column(middle - off, 0.0).is_some_and(|c| c.surface < middle.y + off.y)
            })
            .map(|t| if (t[1] - t[0]).cross(t[2] - t[0]).y < 0.0 { [t[0], t[2], t[1]] } else { t })
            .collect()
    }

    /// Where the vertical line through `p` meets triangle `t`, and the triangle's normal turned upward.
    #[allow(clippy::many_single_char_names)] // a triangle, its normal, its edge
    fn crossing(&self, t: &[u32; 3], p: Vec3) -> Option<(f32, Vec3)> {
        let [a, b, c] = t.map(|i| self.turned[i as usize]);
        let mut inside = false;
        for (i, j) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let (q, r) = (self.turned[i.min(j) as usize], self.turned[i.max(j) as usize]);
            if (q.z > p.z) != (r.z > p.z) && p.x < (r.x - q.x) * (p.z - q.z) / (r.z - q.z) + q.x {
                inside = !inside;
            }
        }
        if !inside {
            return None;
        }
        let n = (b - a).cross(c - a);
        let (low, high) = (a.y.min(b.y).min(c.y), a.y.max(b.y).max(c.y));
        // An upright triangle is hit only by rounding; it still counts, or the crossings would be odd.
        let y = if n.y.abs() > f32::EPSILON * n.length() { a.y - (n.x * (p.x - a.x) + n.z * (p.z - a.z)) / n.y } else { low.midpoint(high) };
        Some((y.clamp(low, high), (n * n.y.signum()).normalize_or(Vec3::Y)))
    }
}

/// Named volumes and the box tree over them.
#[derive(Clone)]
pub(crate) struct VolumeSet<T> {
    entries: Vec<(RecordId, Volume, T)>,
    tree: Arc<Bvh>,
}

impl<T> Default for VolumeSet<T> {
    fn default() -> Self {
        Self { entries: Vec::new(), tree: Arc::default() }
    }
}

impl<T> VolumeSet<T> {
    /// The same name again replaces the volume.
    pub(crate) fn put(&mut self, id: RecordId, volume: Volume, with: T) {
        self.entries.retain(|e| e.0 != id);
        self.entries.push((id, volume, with));
        // In one order whichever came first.
        self.entries.sort_by(|a, b| a.0.cmp(&b.0));
        self.index();
    }

    pub(crate) fn place(&mut self, id: &RecordId, placement: Placement) -> bool {
        let Some(e) = self.entries.iter_mut().find(|e| e.0 == *id) else { return false };
        if e.1.placement != placement {
            e.1.place(placement);
            self.index();
        }
        true
    }

    pub(crate) fn remove(&mut self, id: &RecordId) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.0 != *id);
        let gone = self.entries.len() < before;
        if gone {
            self.index();
        }
        gone
    }

    pub(crate) fn get(&self, id: &RecordId) -> Option<&T> {
        self.entries.iter().find(|e| e.0 == *id).map(|e| &e.2)
    }

    /// Every volume whose box from above holds `p`.
    pub(crate) fn over<'a>(&'a self, p: DVec2, each: &mut impl FnMut(&'a Volume, &'a T)) {
        self.tree.query(p, &mut |i| {
            let e = &self.entries[i as usize];
            each(&e.1, &e.2);
        });
    }

    fn index(&mut self) {
        let boxes: Vec<_> = self.entries.iter().enumerate().map(|(i, e)| (u32::try_from(i).expect("volume count"), e.1.bounds())).collect();
        self.tree = Arc::new(Bvh::build(&boxes));
    }
}

/// Closed shapes that hold no water: a ship's hold, a pipe with air in it. Handed to
/// [`WorldspaceWater::set_dry_spaces`](crate::WorldspaceWater::set_dry_spaces).
#[derive(Clone, Default)]
pub struct DryVolumes(VolumeSet<()>);

impl DryVolumes {
    /// The same name again replaces the space.
    pub fn put(&mut self, id: RecordId, volume: Volume) {
        self.0.put(id, volume, ());
    }

    /// The space `id` moved; `false` if there is none.
    pub fn place(&mut self, id: &RecordId, placement: Placement) -> bool {
        self.0.place(id, placement)
    }

    pub fn remove(&mut self, id: &RecordId) -> bool {
        self.0.remove(id)
    }
}

impl DrySpaces for DryVolumes {
    fn is_dry(&self, at: WorldPos) -> bool {
        let p = at.to_f64();
        let mut dry = false;
        self.0.over(DVec2::new(p.x, p.z), &mut |v, ()| dry = dry || v.holds(p));
        dry
    }
}
