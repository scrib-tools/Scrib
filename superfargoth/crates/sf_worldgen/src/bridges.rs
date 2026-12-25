//! **Bridges of a world folder** (`bridges.toml`, WG-BR1; `docs/specs/worldgen-bridges.md`): what carries a road
//! ([`crate::roads`]) over the stretch its ribbon skips, as plain boxes a game places like any other model. Generic: a
//! kind of bridge is a row of the file, the first that fits a crossing is taken.
//!
//! The deck covers the water on the road's own line and a little dry ground at each end, its ends on the shown ground.
//! Between them it runs straight plus a parabola, as low as clears the water and the ground, never steeper than the row
//! allows. [`Bridge::low_m`] and [`Bridge::grade`] say what could not be had.

use std::path::Path;

use serde::Deserialize;

use crate::landforms::geom::inside_polygon;
use crate::roads::{Centreline, Crossing, CrossingKind, RoadClass, RoadNetwork, Segment};
use crate::standin::{Shape, StandinLook};
use crate::water::GuideWater;
use crate::{Error, Result};

#[cfg(test)]
#[path = "tests_bridges.rs"]
mod tests;

/// The file inside a world folder.
// tunables: const (file name)
pub const FILE: &str = "bridges.toml";
// tunables: const (format version)
const FORMAT: u32 = 1;
/// Spacing of the samples along a crossing.
// tunables: const (maths: sampling of the line)
const STEP_M: f64 = 0.5;
/// How often a deck may reach further onto its banks, one abutment each time, to become flat enough.
// tunables: const (maths: bound of a search)
const REACHES: usize = 12;
/// A post shorter than this is left out: the deck lies on the ground there.
// tunables: const (geometry of a stand-in)
const LEAST_POST_M: f64 = 0.15;
/// Boxes of the ring over one opening.
// tunables: const (tessellation of a stand-in)
const RING: usize = 12;
/// How far the masonry lies behind the face of the ring.
// tunables: const (geometry of a stand-in)
const SET_BACK_M: f64 = 0.05;

/// What a bridge of stone stands on instead of posts.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Arch {
    /// The widest opening.
    pub span_m: f64,
    /// Thickness of the ring over an opening.
    pub ring_m: f64,
    /// Between two openings, along the road.
    pub pier_m: f64,
}

/// One kind of bridge.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kind {
    pub name: String,
    /// Roads it carries; empty: every road.
    #[serde(default)]
    pub classes: Vec<RoadClass>,
    /// The narrowest road it carries.
    #[serde(default)]
    pub min_road_m: f64,
    /// The widest road it carries; none: any.
    #[serde(default)]
    pub max_road_m: Option<f64>,
    /// The shortest water under it.
    #[serde(default)]
    pub min_water_m: f64,
    /// The longest water under it; none: any.
    #[serde(default)]
    pub max_water_m: Option<f64>,
    /// Air between the deck's underside and the middle of the water; none is asked for at the water's edge.
    pub clear_m: f64,
    pub thickness_m: f64,
    /// Wider than the road, each side.
    pub margin_m: f64,
    /// Length of one straight piece of deck.
    pub board_m: f64,
    pub post_every_m: f64,
    /// Thickness of posts and beams.
    pub post_m: f64,
    /// How deep a post stands in the ground.
    pub post_foot_m: f64,
    /// A railing stands on a bridge at least this high over ground or bed somewhere.
    pub rail_from_m: f64,
    pub rail_height_m: f64,
    /// Steepest slope of the deck, rise over run.
    pub grade_max: f64,
    pub deck_color: [f32; 3],
    pub wood_color: [f32; 3],
    /// Stone arches in place of the posts, a wall `post_m` thick in place of the railing.
    #[serde(default)]
    pub arch: Option<Arch>,
}

impl Kind {
    fn fits(&self, road: &Segment, water_m: f64) -> bool {
        (self.classes.is_empty() || self.classes.contains(&road.class))
            && road.width_m >= self.min_road_m
            && self.max_road_m.is_none_or(|m| road.width_m <= m)
            && water_m >= self.min_water_m && self.max_water_m.is_none_or(|m| water_m <= m)
    }

    /// From the deck's top to the underside of what carries it, over the middle of the water.
    fn under_m(&self) -> f64 {
        self.thickness_m + self.arch.as_ref().map_or(0.0, |a| a.ring_m)
    }

    /// The looks of its deck and of its posts and railing.
    #[must_use]
    pub fn looks(&self) -> [(Part, StandinLook); 2] {
        let look = |color, trunk_color| StandinLook { shape: Shape::Box, color, trunk_color, trunk: 0.0, crown_from: 0.0 };
        [(Part::Deck, look(self.deck_color, self.wood_color)), (Part::Wood, look(self.wood_color, self.wood_color))]
    }

    fn check(&self) -> Result<()> {
        let over = [self.thickness_m, self.board_m, self.post_every_m, self.post_m, self.rail_height_m, self.grade_max];
        let from = [self.clear_m, self.margin_m, self.post_foot_m, self.rail_from_m, self.min_road_m, self.max_road_m.unwrap_or(0.0), self.min_water_m, self.max_water_m.unwrap_or(0.0)];
        let arch = self.arch.as_ref().is_none_or(|a| [a.span_m, a.ring_m, a.pier_m].iter().all(|v| v.is_finite() && *v > 0.0));
        let ok = arch && !self.name.is_empty() && over.iter().all(|v| v.is_finite() && *v > 0.0) && from.iter().all(|v| v.is_finite() && *v >= 0.0);
        if !ok {
            return Err(Error::Invalid(format!("{FILE}: kind {:?}: a name, sizes over 0 and distances of 0 or more expected", self.name)));
        }
        self.looks().iter().try_for_each(|(_, l)| l.check(&self.name))
    }
}

/// Which look a piece wears.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    Deck,
    Wood,
}

/// One box: `at` is the middle of its underside (guide frame, z up).
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub part: Part,
    pub at: [f64; 3],
    /// Its long side's direction, counter-clockwise from east.
    pub yaw_rad: f64,
    /// Its own up, unit: a deck piece leans with the deck.
    pub up: [f64; 3],
    /// Along, across, up.
    pub size_m: [f64; 3],
}

/// One bridge.
#[derive(Debug, Clone, PartialEq)]
pub struct Bridge {
    /// `<road>#<crossing>`.
    pub id: String,
    /// Index in [`BridgesFile::kind`].
    pub kind: usize,
    pub length_m: f64,
    /// Steepest slope of the deck, rise over run.
    pub grade: f64,
    /// By how much the deck misses the height it needs (0: clear all along).
    pub low_m: f64,
    pub pieces: Vec<Piece>,
}

/// The kinds of bridge of a world.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BridgesFile {
    format: u32,
    pub abutment_m: f64,
    /// Of two decks that lie in each other only one is built when the ends of the other are this near to its ends on both
    /// banks: a walker takes that one. 0: both are built, always.
    #[serde(default)]
    pub share_m: f64,
    pub kind: Vec<Kind>,
}

/// Where a deck lies and on which road, to compare it with the others.
struct Footprint {
    class: RoadClass,
    half_m: f64,
    length_m: f64,
    /// The middle of the deck, end to end.
    line: Vec<[f64; 2]>,
}

impl Footprint {
    fn new(seg: &Segment, kind: &Kind, line: &Centreline, from: f64, to: f64) -> Self {
        let n = ((to - from) / STEP_M).ceil().max(1.0) as usize;
        let line = (0..=n).map(|i| on(line, from + (to - from) * i as f64 / n as f64).0).collect();
        Self { class: seg.class, half_m: 0.5 * seg.width_m + kind.margin_m, length_m: to - from, line }
    }

    fn overlaps(&self, other: &Self) -> bool {
        let near = self.half_m + other.half_m;
        self.line.iter().any(|a| other.line.iter().any(|b| apart(*a, *b) < near))
    }

    /// Whether each end lies within `m` of the other deck's end on the same bank.
    fn ends_near(&self, other: &Self, m: f64) -> bool {
        let ends = |f: &Self| [f.line[0], f.line[f.line.len() - 1]];
        let ([a, b], [c, d]) = (ends(self), ends(other));
        apart(a, c).max(apart(b, d)).min(apart(a, d).max(apart(b, c))) <= m
    }

    /// The one to build of two: the greater road, then the wider deck, then the shorter one.
    fn before(&self, other: &Self) -> std::cmp::Ordering {
        self.class.cmp(&other.class).then(other.half_m.total_cmp(&self.half_m)).then(self.length_m.total_cmp(&other.length_m))
    }
}

fn apart(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// A crossing's deck on its road: from where to where, over how much water, how high the water stands.
struct Reach {
    from: f64,
    to: f64,
    water_m: f64,
    level_m: f64,
}

impl BridgesFile {
    /// The kinds of the world folder `dir`; `None` without the file.
    ///
    /// # Errors
    /// See [`Self::parse_toml`].
    pub fn read(dir: &Path) -> Result<Option<Self>> {
        match std::fs::read_to_string(dir.join(FILE)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            t => Self::parse_toml(&t?).map(Some),
        }
    }

    /// # Errors
    /// A file that does not read, another format, a row without a sound size or colour.
    pub fn parse_toml(text: &str) -> Result<Self> {
        let f: Self = crate::recipe::numbers_toml(text).map_err(|e| Error::Invalid(format!("{FILE}: {e}")))?;
        if f.format != FORMAT || !(f.abutment_m.is_finite() && f.abutment_m > 0.0 && f.share_m.is_finite() && f.share_m >= 0.0) {
            return Err(Error::Invalid(format!("{FILE}: format {FORMAT}, an abutment_m over 0 and a share_m of 0 or more expected")));
        }
        f.kind.iter().try_for_each(Kind::check)?;
        Ok(f)
    }

    /// The bridges of `roads` over `water`, standing on `ground` (guide frame). The deck crossings of `roads` become the
    /// stretches the bridges cover, so a ribbon made afterwards ends where a deck begins; one without water under it is
    /// dropped, and the road lies on the ground there. A crossing no kind fits stays as it is.
    /// Of two decks in each other the lesser road's is left out where [`Self::share_m`] allows it; that road then stops at
    /// the banks.
    pub fn build(&self, roads: &mut RoadNetwork, water: &GuideWater, ground: &dyn Fn(f64, f64) -> f64) -> Vec<Bridge> {
        let mut out = Vec::new();
        let mut prints = Vec::new();
        for seg in &mut roads.segments {
            // The ribbon's own line: the deck lies where the road would.
            let Some(line) = Centreline::new(&seg.points, crate::roads::RibbonParams::default().spacing_m) else { continue };
            let mut kept: Vec<Crossing> = Vec::with_capacity(seg.crossings.len());
            let mut covered = 0.0f64;
            for (k, c) in std::mem::take(&mut seg.crossings).into_iter().enumerate() {
                if c.kind != CrossingKind::Bridge || c.points.is_empty() {
                    kept.push(c);
                    continue;
                }
                let Some(reach) = reach(&line, &c, water, ground) else { continue };
                // Two crossings of one water are one bridge.
                if reach.to <= covered {
                    continue;
                }
                let Some(kind) = self.kind.iter().position(|b| b.fits(seg, reach.water_m)) else {
                    kept.push(c);
                    continue;
                };
                let (bridge, from, to) = self.deck(format!("{}#{k}", seg.id), kind, seg, &line, &reach, ground);
                covered = to;
                prints.push(Footprint::new(seg, &self.kind[kind], &line, from, to));
                kept.push(Crossing { kind: c.kind, points: vec![on(&line, from).0, on(&line, to).0] });
                out.push(bridge);
            }
            seg.crossings = kept;
        }
        self.one_of_two(out, &prints)
    }

    /// `all` without the decks another one serves for; `prints` are theirs, in the same order.
    fn one_of_two(&self, all: Vec<Bridge>, prints: &[Footprint]) -> Vec<Bridge> {
        let mut order: Vec<usize> = (0..all.len()).collect();
        order.sort_by(|&a, &b| prints[a].before(&prints[b]).then(a.cmp(&b)));
        let mut built = vec![false; all.len()];
        for i in order {
            let p = &prints[i];
            built[i] = !(0..all.len()).any(|j| built[j] && p.ends_near(&prints[j], self.share_m) && p.overlaps(&prints[j]));
        }
        all.into_iter().zip(built).filter_map(|(b, built)| built.then_some(b)).collect()
    }

    /// The deck over `reach`, reaching onto its banks until it is flat enough.
    fn deck(&self, id: String, kind: usize, seg: &Segment, line: &Centreline, reach: &Reach, ground: &dyn Fn(f64, f64) -> f64) -> (Bridge, f64, f64) {
        let k = &self.kind[kind];
        let half = 0.5 * seg.width_m + k.margin_m;
        let mut best: Option<Profile> = None;
        for n in 1..=REACHES {
            let more = self.abutment_m * n as f64;
            let p = Profile::new(line, [reach.from - more, reach.to + more], half, k, reach, ground);
            let better = best.as_ref().is_none_or(|b| p.miss() < b.miss() - 1e-6);
            let done = p.miss() <= 0.0;
            if better {
                best = Some(p);
            }
            if done {
                break;
            }
        }
        let p = best.expect("the first reach is always kept");
        let (from, to) = (p.from, p.to);
        (Bridge { id, kind, length_m: to - from, grade: p.grade(), low_m: p.low_m, pieces: p.pieces(line, half, k, reach, ground) }, from, to)
    }
}

/// The road at `s` and its direction; straight on past its ends, for a street that is all bridge has no room for a ramp.
fn on(line: &Centreline, s: f64) -> ([f64; 2], [f64; 2]) {
    let (c, t) = line.eval(s.clamp(0.0, line.length()));
    let past = s - s.clamp(0.0, line.length());
    ([c[0] + t[0] * past, c[1] + t[1] * past], t)
}

/// Where a crossing's line runs over water; `None` when it does not.
fn reach(line: &Centreline, c: &Crossing, water: &GuideWater, ground: &dyn Fn(f64, f64) -> f64) -> Option<Reach> {
    let ends = [line.project(c.points[0]), line.project(c.points[c.points.len() - 1])];
    let (a, b) = (ends[0].min(ends[1]), ends[0].max(ends[1]));
    let steps = ((b - a) / STEP_M).ceil().max(1.0) as usize;
    let at: Vec<(f64, [f64; 2])> = (0..=steps).map(|i| a + (b - a) * i as f64 / steps as f64).map(|s| (s, line.eval(s).0)).collect();
    let near = Near::new(water, &at);
    let wet: Vec<(f64, f64)> = at.iter().filter_map(|&(s, [x, y])| Some((s, near.level(x, y, ground(x, y))?))).collect();
    let (from, to) = (wet.first()?.0, wet.last()?.0);
    Some(Reach { from, to, water_m: to - from, level_m: wet.iter().fold(f64::NEG_INFINITY, |m, w| m.max(w.1)) })
}

/// The water round one crossing.
struct Near<'a> {
    sea_m: f64,
    lakes: Vec<&'a crate::water::Lake>,
    /// Pieces of river: both ends as `[x, y, width, level]`.
    rivers: Vec<[[f64; 4]; 2]>,
}

impl<'a> Near<'a> {
    fn new(water: &'a GuideWater, at: &[(f64, [f64; 2])]) -> Self {
        let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for (_, p) in at {
            b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
        }
        let touches = |lo: [f64; 2], hi: [f64; 2]| lo[0] <= b[2] && hi[0] >= b[0] && lo[1] <= b[3] && hi[1] >= b[1];
        let lakes = water.lakes.iter().filter(|l| {
            let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
            for p in &l.outline {
                (lo, hi) = ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]);
            }
            touches(lo, hi)
        });
        let rivers = water.rivers.iter().flat_map(|r| r.points.windows(2)).map(|w| [w[0], w[1]]).filter(|[p, q]| {
            let m = 0.5 * p[2].max(q[2]);
            touches([p[0].min(q[0]) - m, p[1].min(q[1]) - m], [p[0].max(q[0]) + m, p[1].max(q[1]) + m])
        });
        Self { sea_m: water.sea_level_m, lakes: lakes.collect(), rivers: rivers.collect() }
    }

    /// The highest water standing at `(x, y)` on ground of height `ground_m`.
    fn level(&self, x: f64, y: f64, ground_m: f64) -> Option<f64> {
        let sea = (ground_m < self.sea_m).then_some(self.sea_m);
        let lakes = self.lakes.iter().filter(|l| inside_polygon([x, y], &l.outline) && !l.holes.iter().any(|h| inside_polygon([x, y], h))).map(|l| l.level_m);
        let rivers = self.rivers.iter().filter_map(|[p, q]| {
            let d = [q[0] - p[0], q[1] - p[1]];
            let len2 = d[0] * d[0] + d[1] * d[1];
            let f = if len2 > 0.0 { (((x - p[0]) * d[0] + (y - p[1]) * d[1]) / len2).clamp(0.0, 1.0) } else { 0.0 };
            let off = (x - p[0] - f * d[0]).hypot(y - p[1] - f * d[1]);
            let at = |k: usize| p[k] + (q[k] - p[k]) * f;
            (off <= 0.5 * at(2)).then_some(at(3))
        });
        sea.into_iter().chain(lakes).chain(rivers).reduce(f64::max)
    }
}

/// The deck's top along the road.
struct Profile {
    from: f64,
    to: f64,
    /// Heights of both ends.
    ends: [f64; 2],
    rise_m: f64,
    low_m: f64,
    /// Slope beyond what the kind allows.
    steep: f64,
}

impl Profile {
    fn new(line: &Centreline, [from, to]: [f64; 2], half: f64, k: &Kind, reach: &Reach, ground: &dyn Fn(f64, f64) -> f64) -> Self {
        let length = (to - from).max(STEP_M);
        let top = |s: f64| {
            let (c, t) = on(line, s);
            [-half, 0.0, half].map(|o| ground(c[0] - t[1] * o, c[1] + t[0] * o)).into_iter().fold(f64::NEG_INFINITY, f64::max)
        };
        let ends = [top(from), top(to)];
        let most = ((k.grade_max * length - (ends[1] - ends[0]).abs()) / 4.0).max(0.0);
        let mut p = Self { from, to, ends, rise_m: 0.0, low_m: 0.0, steep: ((ends[1] - ends[0]).abs() / length - k.grade_max).max(0.0) };
        let steps = (length / STEP_M).ceil() as usize;
        let needs: Vec<(f64, f64)> = (1..steps)
            .map(|i| from + (to - from) * i as f64 / steps as f64)
            .map(|s| {
                // The air is wanted over the middle of the water; at its edge the deck only stays out of it.
                let u = (s - reach.from) / reach.water_m.max(STEP_M);
                let over = if (0.0..=1.0).contains(&u) { reach.level_m + k.under_m() + k.clear_m * 4.0 * u * (1.0 - u) } else { f64::NEG_INFINITY };
                (s, over.max(top(s)))
            })
            .collect();
        for &(s, need) in &needs {
            let t = (s - from) / (to - from);
            p.rise_m = p.rise_m.max((need - p.height(s)) / (4.0 * t * (1.0 - t)) + p.rise_m);
        }
        p.rise_m = p.rise_m.min(most);
        p.low_m = needs.iter().fold(0.0, |low: f64, &(s, need)| low.max(need - p.height(s)));
        if p.low_m < 1e-6 {
            p.low_m = 0.0;
        }
        p
    }

    fn height(&self, s: f64) -> f64 {
        let t = ((s - self.from) / (self.to - self.from).max(1e-9)).clamp(0.0, 1.0);
        self.ends[0] + (self.ends[1] - self.ends[0]) * t + 4.0 * self.rise_m * t * (1.0 - t)
    }

    fn grade(&self) -> f64 {
        ((self.ends[1] - self.ends[0]).abs() + 4.0 * self.rise_m) / (self.to - self.from).max(1e-9)
    }

    /// How far it is from what is wanted, m (0: all right).
    fn miss(&self) -> f64 {
        self.low_m + self.steep * (self.to - self.from)
    }

    /// `n + 1` points along the deck's top: middle, and the road's direction there.
    fn points(&self, line: &Centreline, every_m: f64) -> Vec<([f64; 3], [f64; 2])> {
        let n = ((self.to - self.from) / every_m).ceil().max(1.0) as usize;
        let at = |i: usize| self.from + (self.to - self.from) * i as f64 / n as f64;
        (0..=n).map(at).map(|s| (on(line, s), self.height(s))).map(|((c, t), z)| ([c[0], c[1], z], t)).collect()
    }

    fn pieces(&self, line: &Centreline, half: f64, k: &Kind, reach: &Reach, ground: &dyn Fn(f64, f64) -> f64) -> Vec<Piece> {
        let mut out = Vec::new();
        let deck = self.points(line, k.board_m);
        out.extend(deck.windows(2).filter_map(|w| bar(Part::Deck, w[0].0, w[1].0, 2.0 * half, k.thickness_m)));
        let stations = self.points(line, k.post_every_m);
        // Both posts of a station: the deck's top at its edge, and the ground below.
        let inset = (half - 0.5 * k.post_m).max(0.0);
        let sides = |(c, t): &([f64; 3], [f64; 2])| [inset, -inset].map(|o| [c[0] - t[1] * o, c[1] + t[0] * o, c[2]]);
        let fall = stations.iter().flat_map(&sides).fold(0.0f64, |f, p| f.max(p[2] - ground(p[0], p[1])));
        if let Some(arch) = &k.arch {
            self.masonry(line, half, k, arch, reach, ground, &mut out);
            if fall >= k.rail_from_m {
                let lift = |p: [f64; 3]| [p[0], p[1], p[2] + k.rail_height_m];
                for w in stations.windows(2) {
                    let (a, b) = (sides(&w[0]), sides(&w[1]));
                    out.extend((0..2).filter_map(|i| bar(Part::Wood, lift(a[i]), lift(b[i]), k.post_m, k.rail_height_m)));
                }
            }
            return out;
        }
        for st in &stations {
            let yaw_rad = st.1[1].atan2(st.1[0]);
            let under = st.0[2] - k.thickness_m;
            let mut stands = false;
            for p in sides(st) {
                let foot = ground(p[0], p[1]);
                if under - k.post_m - foot < LEAST_POST_M {
                    continue;
                }
                stands = true;
                let height = under - k.post_m - foot + k.post_foot_m;
                out.push(Piece { part: Part::Wood, at: [p[0], p[1], foot - k.post_foot_m], yaw_rad, up: UP, size_m: [k.post_m, k.post_m, height] });
            }
            if stands {
                let at = [st.0[0], st.0[1], under - k.post_m];
                out.push(Piece { part: Part::Wood, at, yaw_rad, up: UP, size_m: [k.post_m, 2.0 * half, k.post_m] });
            }
        }
        if fall >= k.rail_from_m {
            let thin = 0.5 * k.post_m;
            for st in &stations {
                let yaw_rad = st.1[1].atan2(st.1[0]);
                out.extend(sides(st).map(|at| Piece { part: Part::Wood, at, yaw_rad, up: UP, size_m: [thin, thin, k.rail_height_m] }));
            }
            for w in stations.windows(2) {
                let (a, b) = (sides(&w[0]), sides(&w[1]));
                for side in 0..2 {
                    for share in [0.5, 1.0] {
                        let lift = |p: [f64; 3]| [p[0], p[1], p[2] + share * k.rail_height_m];
                        out.extend(bar(Part::Wood, lift(a[side]), lift(b[side]), thin, thin));
                    }
                }
            }
        }
        out
    }

    /// Arches over the water, piers between them, and solid banks. The feet of an arch lie as deep under the water as its ring is thick.
    #[allow(clippy::too_many_arguments)]
    fn masonry(&self, line: &Centreline, half: f64, k: &Kind, arch: &Arch, reach: &Reach, ground: &dyn Fn(f64, f64) -> f64, out: &mut Vec<Piece>) {
        let water = reach.water_m.max(STEP_M);
        let count = ((water + arch.pier_m) / (arch.span_m + arch.pier_m)).ceil().max(1.0);
        let open = (water - (count - 1.0) * arch.pier_m) / count;
        let spring = reach.level_m - arch.ring_m;
        let under = |s: f64| self.height(s) - k.thickness_m;
        let inner = half - SET_BACK_M;
        // From `bottom` into the deck, over the road from `a` to `b`.
        let block = |a: f64, b: f64, bottom: f64| {
            let top = under(a).min(under(b)) + 0.5 * k.thickness_m;
            let (c, t) = on(line, a.midpoint(b));
            let (size_m, yaw_rad) = ([b - a, 2.0 * inner, top - bottom], t[1].atan2(t[0]));
            (top - bottom > 1e-3).then_some(Piece { part: Part::Wood, at: [c[0], c[1], bottom], yaw_rad, up: UP, size_m })
        };
        let solid = |a: f64, b: f64, out: &mut Vec<Piece>| {
            let n = ((b - a) / STEP_M).ceil().max(1.0) as usize;
            for i in 0..n {
                let (from, to) = (a + (b - a) * i as f64 / n as f64, a + (b - a) * (i + 1) as f64 / n as f64);
                let (c, t) = on(line, from.midpoint(to));
                let foot = [-inner, 0.0, inner].map(|o| ground(c[0] - t[1] * o, c[1] + t[0] * o)).into_iter().fold(f64::INFINITY, f64::min);
                out.extend(block(from, to, foot - k.post_foot_m));
            }
        };
        let mut done = self.from;
        for i in 0..count as usize {
            let start = reach.from + i as f64 * (open + arch.pier_m);
            solid(done, start, out);
            done = start + open;
            let (mid, wide) = (start + 0.5 * open, 0.5 * open + arch.ring_m);
            // The back of the ring, foot to foot: half an ellipse as high as the deck lets it be.
            let turn = |j: usize| (std::f64::consts::PI * j as f64 / RING as f64).sin_cos();
            let rise = (1..RING).map(turn).fold(f64::INFINITY, |r, (sin, cos)| r.min((under(mid - wide * cos) - spring) / sin)).max(arch.ring_m);
            let back: Vec<[f64; 2]> = (0..=RING).map(turn).map(|(sin, cos)| [mid - wide * cos, spring + rise * sin]).collect();
            let place = |[s, z]: [f64; 2]| {
                let c = on(line, s).0;
                [c[0], c[1], z]
            };
            out.extend(back.windows(2).filter_map(|w| bar(Part::Deck, place(w[0]), place(w[1]), 2.0 * half, arch.ring_m)));
            let height = |s: f64| back.windows(2).find(|w| s <= w[1][0]).map_or(spring, |w| w[0][1] + (w[1][1] - w[0][1]) * (s - w[0][0]) / (w[1][0] - w[0][0]));
            // Thin enough that its lower edge stays inside the ring where that is steep.
            let n = (2.0 * open / arch.ring_m).ceil().max(1.0) as usize;
            for j in 0..n {
                let (a, b) = (start + open * j as f64 / n as f64, start + open * (j + 1) as f64 / n as f64);
                out.extend(block(a, b, height(a).min(height(b))));
            }
        }
        solid(done, self.to, out);
    }
}

const UP: [f64; 3] = [0.0, 0.0, 1.0];

/// A box whose top runs from `a` to `b`.
fn bar(part: Part, a: [f64; 3], b: [f64; 3], across: f64, thick: f64) -> Option<Piece> {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let flat = d[0].hypot(d[1]);
    let length = flat.hypot(d[2]);
    if flat < 1e-6 {
        return None;
    }
    let up = [-d[2] / length * d[0] / flat, -d[2] / length * d[1] / flat, flat / length];
    let mid = |i: usize| a[i].midpoint(b[i]) - up[i] * thick;
    Some(Piece { part, at: [mid(0), mid(1), mid(2)], yaw_rad: d[1].atan2(d[0]), up, size_m: [length, across, thick] })
}
