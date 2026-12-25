//! **Fields, pastures and what stands round them** (`landuse.json`, format 1, spec `worldgen-landuse.md`, WG-LU2a):
//! the generic reader of the worked land an offline tool draws round a world's farming places (`worldgen-landuse`).
//!
//! Guide frame metres, x east, y north. [`LandUse::cover_at`] answers what a point is (a pure point query over a bucket
//! grid); [`LandUse::rows`] lays the crops and orchard trees in rows along each area's strips and
//! [`LandUse::pieces`] the walls, hedges and fences round the enclosed ones, with one opening at the nearest road.
//! Which plants, how far apart and how high is the file's own data (`covers`, `boundaries`); a look is a stand-in's
//! ([`crate::standin`]).

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use serde::Deserialize;

use crate::reach::in_ring;
use crate::scatter::{mix, unit};
use crate::standin::StandinLook;
use crate::{Error, Result};

#[cfg(test)]
#[path = "tests_landuse.rs"]
mod tests;

/// The file inside a world folder.
// tunables: const (file name)
pub const FILE: &str = "landuse.json";
/// The format this module reads.
// tunables: const (format version)
pub const FORMAT: u32 = 1;
/// Edge of a bucket of the point query, m.
// tunables: const (layout: index cell, no result depends on it)
const BUCKET_M: f64 = 64.0;
/// Rows keep this share of their gap off an area's edge.
// tunables: const (geometry: a row on the edge would grow in the hedge)
const EDGE_SHARE: f64 = 0.4;

/// What grows on a kind of land (`covers`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cover {
    /// Nothing wild grows here.
    #[serde(default)]
    pub clear: bool,
    /// Share of the wild trees and shrubs left standing.
    pub trees: f64,
    #[serde(default)]
    pub rows: Option<Rows>,
}

/// Plants in rows.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rows {
    pub look: StandinLook,
    pub height_m: f64,
    /// Crown radius.
    pub crown_m: f64,
    /// Between rows, and between plants in a row.
    pub row_m: f64,
    pub step_m: f64,
    pub jitter_m: f64,
}

/// Pieces end to end round an enclosed area (`boundaries`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Boundary {
    pub look: StandinLook,
    pub height_m: f64,
    pub thick_m: f64,
    /// Longest piece.
    pub piece_m: f64,
    /// Opening at the nearest road or way.
    pub gate_m: f64,
}

/// One piece of worked land.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Area {
    pub id: String,
    /// field, meadow, pasture, orchard, garden, commons..: a key of [`LandUse::covers`], or bare land.
    pub kind: String,
    pub ring: Vec<[f64; 2]>,
    #[serde(default)]
    pub holes: Vec<Vec<[f64; 2]>>,
    /// Counter-clockwise from east.
    #[serde(default)]
    pub strip_angle_deg: Option<f64>,
    #[serde(default)]
    pub strips: Vec<Vec<[f64; 2]>>,
    #[serde(default)]
    pub layout: String,
    #[serde(default)]
    pub cultivation: String,
    #[serde(default)]
    pub enclosed: bool,
    /// A key of [`LandUse::boundaries`].
    #[serde(default)]
    pub enclosure: String,
}

impl Area {
    #[must_use]
    pub fn contains(&self, p: [f64; 2]) -> bool {
        in_ring(&self.ring, p) && !self.holes.iter().any(|h| in_ring(h, p))
    }

    fn bbox(&self) -> [f64; 4] {
        self.ring.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| {
            [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]
        })
    }

    /// The way its rows run: its strips', else its longest side's.
    fn angle(&self) -> f64 {
        let sides = (0..self.ring.len()).map(|i| (self.ring[i], self.ring[(i + 1) % self.ring.len()]));
        if let Some(a) = self.strip_angle_deg {
            return a.to_radians();
        }
        let long = sides.max_by(|(a, b), (c, d)| (b[0] - a[0]).hypot(b[1] - a[1]).total_cmp(&(d[0] - c[0]).hypot(d[1] - c[1])));
        long.map_or(0.0, |(a, b)| (b[1] - a[1]).atan2(b[0] - a[0]))
    }

    /// Distance from `p` to its nearest edge.
    fn edge_m(&self, p: [f64; 2]) -> f64 {
        std::iter::once(&self.ring).chain(&self.holes).flat_map(|r| (0..r.len()).map(move |i| seg_m(p, r[i], r[(i + 1) % r.len()]))).fold(f64::INFINITY, f64::min)
    }
}

fn seg_m(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 0.0 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0) } else { 0.0 };
    (p[0] - a[0] - t * d[0]).hypot(p[1] - a[1] - t * d[1])
}

/// A crop plant or orchard tree.
#[derive(Debug, Clone, PartialEq)]
pub struct RowPlant {
    /// Unique in the world, stable while its area is.
    pub id: u64,
    pub at: [f64; 2],
    pub yaw_rad: f64,
}

/// A length of wall, hedge or fence.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub id: u64,
    pub at: [f64; 2],
    /// Counter-clockwise from east.
    pub yaw_rad: f64,
    pub length_m: f64,
}

/// The worked land of a world.
#[derive(Debug, Clone, Default)]
pub struct LandUse {
    pub covers: BTreeMap<String, Cover>,
    pub boundaries: BTreeMap<String, Boundary>,
    pub areas: Vec<Area>,
    /// Field ways (centre lines).
    pub ways: Vec<Vec<[f64; 2]>>,
    buckets: HashMap<(i64, i64), Vec<u32>>,
}

#[derive(Deserialize)]
struct FileV1 {
    format: u32,
    covers: BTreeMap<String, Cover>,
    boundaries: BTreeMap<String, Boundary>,
    parishes: Vec<Parish>,
}

#[derive(Deserialize)]
struct Parish {
    areas: Vec<Area>,
    #[serde(default)]
    ways: Vec<Vec<[f64; 2]>>,
}

/// 64 bits of a name.
fn name_hash(s: &str) -> u64 {
    u64::from_le_bytes(blake3::hash(s.as_bytes()).as_bytes()[..8].try_into().expect("a hash has 32 bytes"))
}

impl LandUse {
    /// Reads `landuse.json` of a world folder; `None` when it is absent.
    ///
    /// # Errors
    /// A file that does not read, another format, a field it does not know, a size or share out of range.
    pub fn read(dir: &Path) -> Result<Option<Self>> {
        match std::fs::read_to_string(dir.join(FILE)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            t => Self::parse(&t?).map(Some),
        }
    }

    /// # Errors
    /// See [`Self::read`].
    pub fn parse(text: &str) -> Result<Self> {
        let f: FileV1 = serde_json::from_str(text)?;
        if f.format != FORMAT {
            return Err(Error::Invalid(format!("{FILE} format {} (v{FORMAT} expected)", f.format)));
        }
        let over = |v: f64| v.is_finite() && v > 0.0;
        for (k, c) in &f.covers {
            let rows = c.rows.as_ref().is_none_or(|r| [r.height_m, r.crown_m].into_iter().all(over) && r.row_m >= 0.5 && r.step_m >= 0.5 && r.jitter_m >= 0.0);
            if !rows || !(0.0..=1.0).contains(&c.trees) {
                return Err(Error::Invalid(format!("{FILE}: cover {k:?}: sizes over 0, rows and steps from 0.5 m, trees 0 to 1")));
            }
            c.rows.as_ref().map_or(Ok(()), |r| r.look.check(k))?;
        }
        for (k, b) in &f.boundaries {
            if ![b.height_m, b.thick_m, b.piece_m].into_iter().all(over) || b.gate_m.is_nan() || b.gate_m < 0.0 {
                return Err(Error::Invalid(format!("{FILE}: boundary {k:?}: sizes over 0")));
            }
            b.look.check(k)?;
        }
        let mut out = Self { covers: f.covers, boundaries: f.boundaries, ..Self::default() };
        for p in f.parishes {
            out.areas.extend(p.areas);
            out.ways.extend(p.ways);
        }
        for (i, a) in out.areas.iter().enumerate() {
            if a.ring.len() < 3 || a.ring.iter().flatten().any(|v| !v.is_finite()) {
                return Err(Error::Invalid(format!("{FILE}: area {:?} has no ring", a.id)));
            }
            let [x0, y0, x1, y1] = a.bbox().map(|v| (v / BUCKET_M).floor() as i64);
            for by in y0..=y1 {
                for bx in x0..=x1 {
                    out.buckets.entry((bx, by)).or_default().push(i as u32);
                }
            }
        }
        Ok(out)
    }

    /// The worked land at a point: the first area in file order that holds it.
    #[must_use]
    pub fn area_at(&self, x: f64, y: f64) -> Option<&Area> {
        let cell = ((x / BUCKET_M).floor() as i64, (y / BUCKET_M).floor() as i64);
        self.buckets.get(&cell)?.iter().map(|&i| &self.areas[i as usize]).find(|a| a.contains([x, y]))
    }

    /// The cover at a point; `None` on wild land and on kinds without one.
    #[must_use]
    pub fn cover_at(&self, x: f64, y: f64) -> Option<&Cover> {
        self.covers.get(&self.area_at(x, y)?.kind)
    }

    /// Every plant that stands in rows on `area`, off the ground `keep_out` names (roads, places, water).
    #[must_use]
    pub fn rows(&self, area: &Area, keep_out: &dyn Fn(f64, f64) -> bool) -> Vec<RowPlant> {
        let Some(r) = self.covers.get(&area.kind).and_then(|c| c.rows.as_ref()) else { return Vec::new() };
        let (sin, cos) = area.angle().sin_cos();
        let to = |p: &[f64; 2]| [p[0] * cos + p[1] * sin, p[1] * cos - p[0] * sin];
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for q in area.ring.iter().map(to) {
            for k in 0..2 {
                (lo[k], hi[k]) = (lo[k].min(q[k]), hi[k].max(q[k]));
            }
        }
        let base = name_hash(&area.id);
        let edge = EDGE_SHARE * r.row_m;
        let mut out = Vec::new();
        // On one lattice for the world, so strips side by side keep their rows.
        for j in (lo[1] / r.row_m).ceil() as i64..=(hi[1] / r.row_m).floor() as i64 {
            for i in (lo[0] / r.step_m).ceil() as i64..=(hi[0] / r.step_m).floor() as i64 {
                let id = mix(base ^ mix(((i as u64) << 32) ^ (j as u64 & 0xffff_ffff)));
                let off = |salt: u64| (2.0 * unit(mix(id ^ salt)) - 1.0) * r.jitter_m;
                let (u, v) = (i as f64 * r.step_m + off(1), j as f64 * r.row_m + off(2));
                let at = [u * cos - v * sin, u * sin + v * cos];
                if area.contains(at) && area.edge_m(at) >= edge && !keep_out(at[0], at[1]) {
                    out.push(RowPlant { id, at, yaw_rad: unit(mix(id ^ 3)) * std::f64::consts::TAU });
                }
            }
        }
        out
    }

    /// The pieces round every enclosed area with their material, none twice where two areas share a side, none where
    /// `keep_out` says (roads, water, houses), and an opening of the boundary's `gate_m` at the point nearest to
    /// `roads` (centre lines) or a way.
    #[must_use]
    pub fn pieces(&self, roads: &[Vec<[f64; 2]>], keep_out: &dyn Fn(f64, f64) -> bool) -> Vec<(&str, Piece)> {
        let mut out: Vec<(&str, Piece)> = Vec::new();
        let mut taken: HashMap<(i64, i64), Vec<[f64; 2]>> = HashMap::new();
        for a in self.areas.iter().filter(|a| a.enclosed) {
            let Some((name, b)) = self.boundaries.get_key_value(&a.enclosure) else { continue };
            let gate = self.gate(a, roads);
            let base = name_hash(&a.id);
            let first = out.len();
            let mut n = 0u64;
            for i in 0..a.ring.len() {
                let (p, q) = (a.ring[i], a.ring[(i + 1) % a.ring.len()]);
                let len = (q[0] - p[0]).hypot(q[1] - p[1]);
                let count = (len / b.piece_m).ceil().max(1.0);
                for k in 0..count as u32 {
                    let t = (f64::from(k) + 0.5) / count;
                    let at = [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
                    n += 1;
                    let length_m = len / count;
                    let open = gate.is_some_and(|g| (g[0] - at[0]).hypot(g[1] - at[1]) < f64::midpoint(b.gate_m, length_m));
                    // A neighbour's wall on this line already: closer than half a piece.
                    let near = 0.5 * b.piece_m;
                    let cell = |v: f64| (v / b.piece_m).floor() as i64;
                    let shared = (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy))).any(|(dx, dy)| {
                        taken.get(&(cell(at[0]) + dx, cell(at[1]) + dy)).is_some_and(|v| v.iter().any(|o| (o[0] - at[0]).hypot(o[1] - at[1]) < near))
                    });
                    if length_m < 0.3 || open || shared || keep_out(at[0], at[1]) {
                        continue;
                    }
                    out.push((name, Piece { id: mix(base ^ mix(n)), at, yaw_rad: (q[1] - p[1]).atan2(q[0] - p[0]), length_m }));
                }
            }
            // Its own corners may lie close together: only a neighbour's pieces are in its way.
            for (_, piece) in &out[first..] {
                taken.entry(((piece.at[0] / b.piece_m).floor() as i64, (piece.at[1] / b.piece_m).floor() as i64)).or_default().push(piece.at);
            }
        }
        out
    }

    /// The point of `a`'s ring nearest to a road or way.
    fn gate(&self, a: &Area, roads: &[Vec<[f64; 2]>]) -> Option<[f64; 2]> {
        let lines = roads.iter().chain(&self.ways);
        let on_ring = (0..a.ring.len()).flat_map(|i| {
            let (p, q) = (a.ring[i], a.ring[(i + 1) % a.ring.len()]);
            let n = ((q[0] - p[0]).hypot(q[1] - p[1]) / 2.0).ceil().max(1.0) as u32;
            (0..n).map(move |k| f64::from(k) / f64::from(n)).map(move |t| [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t])
        });
        let points: Vec<[f64; 2]> = on_ring.collect();
        let [x0, y0, x1, y1] = a.bbox();
        let mid = [f64::midpoint(x0, x1), f64::midpoint(y0, y1)];
        let line = lines.filter(|l| l.len() >= 2).min_by(|l, m| line_m(l, mid).total_cmp(&line_m(m, mid)))?;
        points.into_iter().min_by(|p, q| line_m(line, *p).total_cmp(&line_m(line, *q)))
    }
}

fn line_m(line: &[[f64; 2]], p: [f64; 2]) -> f64 {
    line.windows(2).map(|w| seg_m(p, w[0], w[1])).fold(f64::INFINITY, f64::min)
}
