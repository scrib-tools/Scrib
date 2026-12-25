//! **River beds and lake shores in the shown ground** (`scrib-worldgen water-beds`, WG-G2): the guide's samples lie
//! metres apart and the runtime detail ([`crate::filter`]) knows no water, so a brook narrower than a sample has no
//! bed and a slope's gullies bury it. This writes the channels of `water.json` as height stamps (format v1,
//! [`crate::stamps`]), which carry their own 2 m ground and switch the detail off under them.
//!
//! **Ground.** The natural ground `g` is the guide's own surface without detail. Across a river of half width `h` at
//! level `L`: a parabola from `L - depth` to `L` at the bank, then over `bed.bank_m` up (or down) to `g`, never under
//! `L + bed.freeboard_m` so the water stays in its bed; ground at or under the sea keeps `g`. Round a lake: `g`, and
//! outside its edge at least the same freeboard. Several waters near one point mix by the inverse 4th power of the
//! distance to their edge, so a confluence has no step. No bank is raised by more than `bed.dike_m`. The weight is 1 to `bed.bank_m` past the edge and fades out
//! over `bed.blend_m`.
//!
//! **Stamps** `bed:<column>:<row>` are tiles of `bed.tile_m` on one lattice: neighbours share their edge samples with
//! equal values (the one case where stamps touch at weight > 0). They stand after every other stamp and before the
//! pads ([`crate::sites::pads`]); a run drops the old beds and pads first, so run the pads after it.

use std::path::Path;

use rayon::prelude::*;

use crate::filter::{Declared, FilterParams};
use crate::sites::pads::strip_pads;
use crate::stamps::{Stamp, StampSet};
use crate::tiles::GuideTiles;
use crate::water::GuideWater;
use crate::{Error, Result};

#[cfg(test)]
#[path = "tests_water_beds.rs"]
mod tests;

/// Name prefix of a bed stamp.
// tunables: const (format: stamp naming convention)
pub const BED_PREFIX: &str = "bed:";

macro_rules! values {
    ($($name:ident = $v:expr, $unit:expr, $min:expr, $max:expr, $src:expr, $help:expr;)*) => {
        /// The `bed.*` values.
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct BedValues { $(#[doc = $help] pub $name: f64,)* }

        impl Default for BedValues {
            fn default() -> Self { Self { $($name: $v,)* } }
        }

        /// Every value with its unit, range and source.
        #[must_use]
        pub fn declared() -> Vec<Declared> {
            // content: code (the names of the `bed.*` values)
            vec![$(Declared { name: concat!("bed.", stringify!($name)), v: $v, unit: $unit, min: $min, max: $max, source: $src.into(), help: $help },)*]
        }

        impl BedValues {
            /// The values of a declared list, checked against their ranges.
            ///
            /// # Errors
            /// A value that is missing or out of range.
            pub fn from_declared(d: &[Declared]) -> Result<Self> {
                let get = |name: &str| -> Result<f64> {
                    let p = d.iter().find(|p| p.name == name).ok_or_else(|| Error::Invalid(format!("water-beds: value {name} not declared")))?;
                    crate::recipe::check_range(name, p.v, p.min, p.max)?;
                    Ok(p.v)
                };
                // content: code (the names of the `bed.*` values)
                Ok(Self { $($name: get(concat!("bed.", stringify!($name)))?,)* })
            }
        }
    };
}

values! {
    spacing_m = 2.0, "m", 0.5, 8.0, "Guess(quality against memory)", "sample spacing of a bed";
    tile_m = 32.0, "m", 8.0, 256.0, "Guess", "edge of a bed tile: small ones follow a brook with little spare ground";
    depth_min_m = 0.5, "m", 0.1, 5.0, "Guess", "least depth of a river's middle";
    depth_per_width = 0.08, "ratio", 0.0, 1.0, "Guess", "depth of a river's middle per metre of width";
    freeboard_m = 0.15, "m", 0.0, 2.0, "Guess", "a bank stands at least this far over the water";
    dike_m = 2.0, "m", 0.0, 50.0, "Guess", "a bank is raised at most this far over the natural ground (beside a fall it stays low)";
    bank_m = 6.0, "m", 1.0, 50.0, "Guess(the lake edge's own push under the bank)", "from the water's edge to the natural ground";
    blend_m = 8.0, "m", 1.0, 50.0, "Guess(as pad.blend_m)", "band past the bank where the detail comes back";
}

/// What a run wrote.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct BedReport {
    pub tiles: usize,
    pub samples: usize,
    /// Most the ground went down and up under full weight, m.
    pub cut_max_m: f64,
    pub fill_max_m: f64,
}

/// One water near a tile: a river's segments or a lake's rings.
enum Near<'a> {
    River(Vec<[[f64; 4]; 2]>),
    Lake { level: f64, rings: Vec<&'a [[f64; 2]]> },
}

/// Distance from `p` to segment `ab` and where on it (0..1).
fn to_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> (f64, f64) {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 0.0 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0) } else { 0.0 };
    ((p[0] - a[0] - t * d[0]).hypot(p[1] - a[1] - t * d[1]), t)
}

fn smootherstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (6.0 * t - 15.0) + 10.0)
}

impl Near<'_> {
    /// Distance past the water's edge (0 on it) and the ground this water wants at `p`, natural ground `g`.
    fn ground(&self, p: [f64; 2], g: f64, sea: f64, v: &BedValues) -> (f64, f64) {
        // The least a bank keeps over the water; the sea bed stays as it is.
        let lip = |past: f64, level: f64| level + v.freeboard_m * (past / v.spacing_m).min(1.0);
        match self {
            Self::River(segs) => {
                let mut best = (f64::INFINITY, 0.0, 0.0);
                for [a, b] in segs {
                    let (d, t) = to_segment(p, [a[0], a[1]], [b[0], b[1]]);
                    // A bed under two samples wide would fall between them.
                    let width = a[2] + (b[2] - a[2]) * t;
                    let half = (0.5 * width).max(v.spacing_m);
                    if d - half < best.0 - best.1 {
                        best = (d, half, a[3] + (b[3] - a[3]) * t);
                    }
                }
                let (d, half, level) = best;
                if d <= half {
                    let depth = v.depth_min_m.max(v.depth_per_width * 2.0 * half);
                    return (0.0, g.min(level - depth * (1.0 - (d / half).powi(2))));
                }
                let past = d - half;
                let rise = level + (g - level) * smootherstep(past / v.bank_m);
                (past, if g <= sea { g } else { rise.max(lip(past, level)) })
            }
            Self::Lake { level, rings } => {
                let odd = rings.iter().fold(false, |odd, r| odd ^ crate::reach::in_ring(r, p));
                if odd {
                    return (0.0, g);
                }
                let past = rings
                    .iter()
                    .flat_map(|r| (0..r.len()).map(|i| to_segment(p, r[i], r[(i + 1) % r.len()]).0))
                    .fold(f64::INFINITY, f64::min);
                (past, if g <= sea { g } else { g.max(lip(past, *level)) })
            }
        }
    }
}

/// The bed stamps of `water` on the natural ground `ground(x, y)` (guide frame), over the guide rectangle `rect`
/// (`[x0, y0, x1, y1]`).
#[must_use]
pub fn beds(water: &GuideWater, ground: &(dyn Fn(f64, f64) -> f64 + Sync), rect: [f64; 4], v: &BedValues) -> (StampSet, BedReport) {
    let reach = v.bank_m + v.blend_m;
    let n = (v.tile_m / v.spacing_m).round().max(1.0) as i64;
    let edge = n as f64 * v.spacing_m;
    let mut wanted: std::collections::BTreeMap<(i64, i64), Vec<(usize, usize)>> = std::collections::BTreeMap::new();
    let mut add = |b: [f64; 4], who: (usize, usize)| {
        let t = |q: f64| (q / edge).floor() as i64;
        let (x0, y0, x1, y1) = (b[0].max(rect[0]), b[1].max(rect[1]), b[2].min(rect[2]), b[3].min(rect[3]));
        for ty in t(y0)..=t(y1) {
            for tx in t(x0)..=t(x1) {
                wanted.entry((ty, tx)).or_default().push(who);
            }
        }
    };
    let rivers: Vec<_> = water.rivers.iter().filter(|r| r.kind != "lake_link").collect();
    for (i, r) in rivers.iter().enumerate() {
        for (k, w) in r.points.windows(2).enumerate() {
            let m = reach + 0.5 * w[0][2].max(w[1][2]).max(2.0 * v.spacing_m);
            add([w[0][0].min(w[1][0]) - m, w[0][1].min(w[1][1]) - m, w[0][0].max(w[1][0]) + m, w[0][1].max(w[1][1]) + m], (i, k));
        }
    }
    for (i, l) in water.lakes.iter().enumerate() {
        let b = l.outline.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| {
            [b[0].min(p[0] - reach), b[1].min(p[1] - reach), b[2].max(p[0] + reach), b[3].max(p[1] + reach)]
        });
        add(b, (rivers.len() + i, 0));
    }
    let made: Vec<(Stamp, f64, f64)> = wanted
        .into_par_iter()
        .filter_map(|((ty, tx), mut who)| {
            who.sort_unstable();
            who.dedup();
            let near: Vec<Near<'_>> = who
                .chunk_by(|a, b| a.0 == b.0)
                .map(|c| {
                    if let Some(r) = rivers.get(c[0].0) {
                        return Near::River(c.iter().map(|&(_, k)| [r.points[k], r.points[k + 1]]).collect());
                    }
                    let l = &water.lakes[c[0].0 - rivers.len()];
                    let rings = std::iter::once(&l.outline).chain(&l.holes).filter(|r| r.len() >= 3).map(Vec::as_slice).collect();
                    Near::Lake { level: l.level_m, rings }
                })
                .collect();
            let origin_m = [tx as f64 * edge, (ty + 1) as f64 * edge];
            let side = n as usize + 1;
            let (mut heights, mut weights) = (Vec::with_capacity(side * side), Vec::with_capacity(side * side));
            let (mut cut, mut fill) = (0.0f64, 0.0f64);
            for k in 0..side * side {
                let p = [origin_m[0] + (k % side) as f64 * v.spacing_m, origin_m[1] - (k / side) as f64 * v.spacing_m];
                let g = ground(p[0], p[1]);
                let (mut sum, mut total, mut past) = (0.0, 0.0, f64::INFINITY);
                for w in &near {
                    let (d, z) = w.ground(p, g, water.sea_level_m, v);
                    if d >= reach {
                        continue;
                    }
                    let share = (d + 0.25).powi(-4);
                    (sum, total, past) = (sum + share * z, total + share, past.min(d));
                }
                let z = if total > 0.0 { (sum / total).min(g + v.dike_m) } else { g };
                let weight = if total > 0.0 { smootherstep(1.0 - (past - v.bank_m) / v.blend_m) } else { 0.0 };
                if weight >= 1.0 {
                    (cut, fill) = (cut.max(g - z), fill.max(z - g));
                }
                heights.push(z as f32);
                weights.push(weight as f32);
            }
            weights.iter().any(|&w| w > 0.0).then(|| {
                (Stamp { name: format!("{BED_PREFIX}{tx}:{ty}"), origin_m, dims: [side, side], spacing_m: v.spacing_m, heights, weights }, cut, fill)
            })
        })
        .collect();
    let mut rep = BedReport { tiles: made.len(), ..BedReport::default() };
    let mut set = StampSet::default();
    for (s, cut, fill) in made {
        rep.samples += s.heights.len();
        (rep.cut_max_m, rep.fill_max_m) = (rep.cut_max_m.max(cut), rep.fill_max_m.max(fill));
        set.stamps.push(s);
    }
    (set, rep)
}

/// Whether stamp `s` is a bed: its ground is a river's bank, open to plants (every other stamp keeps them out).
#[must_use]
pub fn is_bed(s: &Stamp) -> bool {
    s.name.starts_with(BED_PREFIX)
}

/// Writes the beds of the guide folder `dir` into its `stamps.json`, after its other stamps; old beds and pads go.
///
/// # Errors
/// A folder that does not read or has no `water.json`, or a value out of range.
pub fn run(dir: &Path, sets: &[(String, f64)]) -> Result<BedReport> {
    let mut d = declared();
    for (k, val) in sets {
        crate::filter::set(&mut d, k, *val, None)?;
    }
    let v = BedValues::from_declared(&d)?;
    let water = GuideWater::read(dir)?.ok_or_else(|| Error::Invalid(format!("{}: no water.json", dir.display())))?;
    let mut set = strip_pads(StampSet::read(dir)?.unwrap_or_default())?;
    set.stamps.retain(|s| !is_bed(s));
    let tiles = GuideTiles::open(dir, sf_world::WorldspaceId::new("water-beds")).map_err(|e| Error::Invalid(format!("{}: {e}", dir.display())))?;
    let plain = FilterParams { octaves: 0, ..*tiles.params() }.with_sharp_scale(0.0);
    let tiles = tiles.with_params(plain).with_stamps(StampSet::default());
    let g = tiles.guide();
    let rect = [g.origin_m[0], g.origin_m[1] - (g.h - 1) as f64 * g.spacing_m, g.origin_m[0] + (g.w - 1) as f64 * g.spacing_m, g.origin_m[1]];
    // Engine z runs south.
    let (beds, rep) = beds(&water, &|x, y| f64::from(tiles.height(x, -y, 0)), rect, &v);
    set.stamps.extend(beds.stamps);
    set.write(dir)?;
    Ok(rep)
}
