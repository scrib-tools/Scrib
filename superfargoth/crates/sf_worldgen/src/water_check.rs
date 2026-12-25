//! **Does the water of a world folder hold together?** (`scrib-worldgen water-check`, WG-G2): reads `water.json`
//! ([`crate::water`]) against the ground the game shows ([`crate::tiles`], runtime detail included) and, when given,
//! the ground from before the water tool ran. No river uphill, none through a hill, every river ends in the sea, a
//! lake, another river or at the map's edge, no shore over open air.

use std::collections::BTreeMap;
use std::path::Path;

use crate::filter::Declared;
use crate::guide::Guide;
use crate::scatter::WaterMask;
use crate::tiles::GuideTiles;
use crate::water::{GuideWater, River};
use crate::{Error, Result};

#[cfg(test)]
#[path = "tests_water_check.rs"]
mod tests;

macro_rules! limits {
    ($($name:ident = $v:expr, $unit:expr, $max:expr, $help:expr;)*) => {
        /// The `water_check.*` limits.
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct Limits { $(#[doc = $help] pub $name: f64,)* }

        impl Default for Limits {
            fn default() -> Self { Self { $($name: $v,)* } }
        }

        /// Every limit with its unit, range and source.
        #[must_use]
        pub fn declared() -> Vec<Declared> {
            vec![$(Declared { name: concat!("water_check.", stringify!($name)), v: $v, unit: $unit, min: 0.0, max: $max, source: "Guess".into(), help: $help },)*]
        }
    };
}

limits! {
    hill_m = 25.0, "m", 1000.0, "highest rise of the old ground along a course that still counts as a sill it cut";
    end_gap_samples = 2.0, "count", 20.0, "farthest a river may end from the water it reaches, guide samples";
    join_step_m = 1.0, "m", 100.0, "highest a receiving river may lie over the end of the one that joins it";
    shore_air_m = 1.0, "m", 50.0, "deepest ground under a lake's edge";
    buried_m = 0.1, "m", 50.0, "ground this far over a river's surface at its middle buries it";
    spill_m = 0.3, "m", 50.0, "ground this far under a river's surface beside it lets it out";
    beside_m = 2.0, "m", 50.0, "how far beside the water's edge a bank is looked for";
    bad_share = 0.02, "ratio", 1.0, "share of river points that may be buried, and that may lack a bank";
}

/// Where a river ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    Sea,
    Lake,
    River,
    /// It leaves the map.
    Edge,
    Nowhere,
}

/// What the check found (`faults` empty = it holds).
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct WaterReport {
    pub rivers: usize,
    pub lakes: usize,
    pub river_km: f64,
    pub ends: BTreeMap<End, usize>,
    /// Highest rise of the old ground along any course, m (0 without the old ground).
    pub worst_hill_m: f64,
    /// Deepest ground under any lake edge, m.
    pub worst_shore_air_m: f64,
    /// Share of river points buried by the shown ground.
    pub buried_share: f64,
    /// Share of river points with open air beside the water.
    pub spill_share: f64,
    pub faults: Vec<String>,
}

/// Bilinear height of `g` at a guide point, clamped to its edge.
fn at(g: &Guide, x: f64, y: f64) -> f64 {
    let (c, r) = (((x - g.origin_m[0]) / g.spacing_m).clamp(0.0, (g.w - 1) as f64), ((g.origin_m[1] - y) / g.spacing_m).clamp(0.0, (g.h - 1) as f64));
    let (c0, r0) = ((c as usize).min(g.w.saturating_sub(2)), (r as usize).min(g.h.saturating_sub(2)));
    let (u, v) = (c - c0 as f64, r - r0 as f64);
    let z = |c: usize, r: usize| f64::from(g.heights[r * g.w + c]);
    (z(c0, r0) * (1.0 - u) + z(c0 + 1, r0) * u) * (1.0 - v) + (z(c0, r0 + 1) * (1.0 - u) + z(c0 + 1, r0 + 1) * u) * v
}

/// Checks the world folder `dir`; `before` is the folder the water tool read.
///
/// # Errors
/// A folder that does not read, or has no `water.json`.
pub fn check(dir: &Path, before: Option<&Path>, limits: &Limits) -> Result<WaterReport> {
    let tiles = GuideTiles::open(dir, sf_world::WorldspaceId::new("worldgen")).map_err(|e| Error::Invalid(format!("{}: {e}", dir.display())))?;
    let water = GuideWater::read(dir)?.ok_or_else(|| Error::Invalid(format!("{}: no water.json", dir.display())))?;
    let before = before.map(Guide::read).transpose()?;
    // Engine z runs south.
    // As the game opens a world: without the sharp operators (`FilterParams::with_sharp_scale`, console `worldgen.sharp`).
    let tiles = tiles.with_params(tiles.params().with_sharp_scale(0.0));
    let shown = |x: f64, y: f64| f64::from(tiles.height(x, -y, 0));
    Ok(check_water(&water, tiles.guide(), before.as_ref(), &shown, limits))
}

/// [`check`] on parts at hand; `shown` is the ground the game draws at a guide point.
#[must_use]
pub fn check_water(water: &GuideWater, g: &Guide, before: Option<&Guide>, shown: &dyn Fn(f64, f64) -> f64, limits: &Limits) -> WaterReport {
    let mask = WaterMask::new(water, 0.0);
    let gap = limits.end_gap_samples * g.spacing_m;
    let mut out = WaterReport { rivers: water.rivers.len(), lakes: water.lakes.len(), river_km: water.river_length_m() / 1e3, ..Default::default() };
    let (mut points, mut buried, mut spilt) = (0usize, 0usize, 0usize);
    for r in &water.rivers {
        let Some(&[ex, ey, _, level]) = r.points.last() else {
            out.faults.push(format!("river {}: no points", r.id));
            continue;
        };
        if let Some(w) = r.points.windows(2).find(|w| w[1][3] > w[0][3] + 1e-6) {
            out.faults.push(format!("river {}: runs uphill at {:.0}, {:.0}", r.id, w[1][0], w[1][1]));
        }
        let on_lake = |p: &[f64; 4]| mask.in_lake(p[0], p[1]);
        for (k, p) in r.points.iter().enumerate().filter(|(_, p)| !on_lake(p)) {
            points += 1;
            buried += usize::from(shown(p[0], p[1]) > p[3] + limits.buried_m);
            let (a, b) = (r.points[k.saturating_sub(1)], r.points[(k + 1).min(r.points.len() - 1)]);
            let len = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
            let out = 0.5 * p[2] + limits.beside_m;
            spilt += usize::from([out, -out].into_iter().any(|o| {
                let q = [p[0] - (b[1] - a[1]) / len * o, p[1] + (b[0] - a[0]) / len * o];
                // Other water beside it is no open air.
                let wet = mask.distance_within_m(q[0], q[1], 0.0).is_some() || at(g, q[0], q[1]) <= g.sea_level_m;
                !wet && shown(q[0], q[1]) < p[3] - limits.spill_m
            }));
        }
        if let Some(b) = before {
            let mut low = f64::INFINITY;
            for p in &r.points {
                if on_lake(p) {
                    // Across a lake the course follows no bed.
                    low = f64::INFINITY;
                    continue;
                }
                let z = at(b, p[0], p[1]);
                low = low.min(z);
                out.worst_hill_m = out.worst_hill_m.max(z - low);
                if z - low > limits.hill_m {
                    out.faults.push(format!("river {}: through a hill {:.0} m high at {:.0}, {:.0}", r.id, z - low, p[0], p[1]));
                    break;
                }
            }
        }
        // A run through a lake ends in it.
        let end = if r.kind == "lake_link" { End::Lake } else { end_of(water, g, &mask, r, [ex, ey], level, gap, limits) };
        *out.ends.entry(end).or_default() += 1;
        if end == End::Nowhere {
            out.faults.push(format!("river {}: ends nowhere at {ex:.0}, {ey:.0}", r.id));
        }
    }
    out.buried_share = buried as f64 / points.max(1) as f64;
    out.spill_share = spilt as f64 / points.max(1) as f64;
    for (share, what) in [(out.buried_share, "is under the ground"), (out.spill_share, "has no bank")] {
        if share > limits.bad_share {
            out.faults.push(format!("{:.1} % of the rivers' length {what}", share * 100.0));
        }
    }
    for l in &water.lakes {
        let deepest = l.outline.iter().chain(l.holes.iter().flatten()).map(|p| (l.level_m - at(g, p[0], p[1]), p)).max_by(|a, b| a.0.total_cmp(&b.0));
        let Some((air, p)) = deepest else { continue };
        out.worst_shore_air_m = out.worst_shore_air_m.max(air);
        if air > limits.shore_air_m {
            out.faults.push(format!("lake {}: its edge hangs {air:.1} m over the ground at {:.0}, {:.0}", l.id, p[0], p[1]));
        }
    }
    out
}

#[allow(clippy::too_many_arguments)] // one question over the whole network
fn end_of(water: &GuideWater, g: &Guide, mask: &WaterMask, r: &River, [x, y]: [f64; 2], level: f64, gap: f64, limits: &Limits) -> End {
    let ring = |d: f64| (0..16).map(move |k| (f64::from(k) * std::f64::consts::TAU / 16.0).sin_cos()).map(move |(s, c)| [x + c * d, y + s * d]);
    let near = || std::iter::once([x, y]).chain(ring(gap * 0.5)).chain(ring(gap));
    if near().any(|p| mask.in_lake(p[0], p[1])) {
        return End::Lake;
    }
    if near().any(|p| at(g, p[0], p[1]) <= g.sea_level_m) {
        return End::Sea;
    }
    let joins = water.rivers.iter().filter(|o| !std::ptr::eq(*o, r)).flat_map(|o| &o.points).any(|p| {
        (p[0] - x).hypot(p[1] - y) <= gap.max(p[2]) && p[3] <= level + limits.join_step_m
    });
    if joins {
        return End::River;
    }
    let (x1, y1) = (g.origin_m[0] + (g.w - 1) as f64 * g.spacing_m, g.origin_m[1] - (g.h - 1) as f64 * g.spacing_m);
    let rim = (x - g.origin_m[0]).min(x1 - x).min(g.origin_m[1] - y).min(y - y1);
    // A course may stop on its last sample inland.
    if rim <= gap + g.spacing_m { End::Edge } else { End::Nowhere }
}
